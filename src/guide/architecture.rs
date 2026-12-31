// SPDX-License-Identifier: GPL-3.0-only

//! What the parts are, the loop that connects them, what each may know of
//! the others, where each runs, and where things are kept. Documentation
//! only.
//!
//! 1. [In one picture](#in-one-picture)
//! 2. [Two builds from one source](#two-builds-from-one-source)
//! 3. [The loop](#the-loop)
//! 4. [The layers, and what each may know](#the-layers-and-what-each-may-know)
//! 5. [The model](#the-model)
//! 6. [Which view is on show](#which-view-is-on-show)
//! 7. [Starting up](#starting-up)
//! 8. [The popup's life](#the-popups-life)
//! 9. [Where things run](#where-things-run)
//! 10. [Where things are kept](#where-things-are-kept)
//! 11. [What leaves the machine](#what-leaves-the-machine)
//! 12. [The modules](#the-modules)
//! 13. [What the program weighs](#what-the-program-weighs)
//!
//! # In one picture
//!
//! Maré Player is one process with one model. Everything the user sees is
//! drawn from the model, and everything that happens changes the model in
//! one place, `update`. Around that sit four things that do the work: the
//! TIDAL client, the playback engine, the cache database and the desktop's
//! session bus.
//!
//! ```mermaid
//! flowchart TB
//!     user(["The user"]) -- "clicks, scrolls, types" --> views["views: what is drawn"]
//!     views -- "a Message" --> update["app: update"]
//!     update --> handlers["handlers: one per concern"]
//!     handlers -- "change" --> model[("state: AppModel")]
//!     model -- "is drawn by" --> views
//!     handlers -- "ask" --> client["tidal: TidalAppClient"]
//!     client -- "tidlers, HTTPS" --> tidal(["TIDAL"])
//!     client -- "session" --> keyring[("The system keyring")]
//!     handlers -- "a stream URL" --> engine["playback: MediaPlayer"]
//!     engine -- "GStreamer" --> speakers(["PipeWire or PulseAudio"])
//!     engine -- "PCM" --> analyzer["audio: spectrum analyzer"]
//!     analyzer -- "bands" --> views
//!     handlers <--> db[("cache: cache.db")]
//!     handlers -- "cover URLs" --> images["image_cache"]
//!     images <--> db
//!     images -- "HTTPS" --> cdn(["TIDAL's image CDN"])
//!     handlers <--> bus(["The session bus: MPRIS, sign-in callback"])
//!     handlers -- "pipe" --> window["mare-video-window: its own process"]
//! ```
//!
//! # Two builds from one source
//!
//! The `panel-applet` cargo feature, on by default, decides what the same
//! sources become. Nothing is decided at run time: a binary is one or the
//! other.
//!
//! | | Panel applet | Standalone window |
//! |---|---|---|
//! | Built with | default features | `--no-default-features --features wgpu` |
//! | Binary | `cosmic-ext-applet-mare` | `mare-player` |
//! | Application id | `io.github.glima.CosmicExtAppletMare` | `io.github.mare-player` |
//! | Shows as | a button in the panel ([`AppModel::view_panel`]) and a popup ([`AppModel::view_popup`]) | an ordinary window (`view_standalone`), with a header menu (`src/menu.rs`) |
//! | Drawn by | iced's CPU renderer, tiny_skia | wgpu, falling back to tiny_skia |
//! | Volume | the wheel over the panel button | a button with a slider beside the transport controls, and the wheel over it |
//! | A music video | inline, or popped out into `mare-video-window` | inline |
//! | Its content | [`AppModel::view_content`]: the page, then the now-playing bar | the same page, with the bar pinned to the window's foot |
//!
//! Why the applet draws on the CPU is in
//! [`decisions`](crate::guide::decisions#the-applet-draws-on-the-cpu). Both
//! builds are tested (`just test-matrix`), and code that only one of them has
//! is marked with `#[cfg(feature = "panel-applet")]` or its negation, down to
//! single functions: [`AppModel::handle_toggle_popup`] exists twice, and the
//! standalone one does nothing.
//!
//! # The loop
//!
//! The application is libcosmic's, which is iced's: the Elm architecture.
//! [`AppModel`] implements `cosmic::Application` in [`crate::app`], and four
//! of its functions are the whole loop.
//!
//! ```mermaid
//! sequenceDiagram
//!     participant V as view
//!     participant U as update
//!     participant H as a handler
//!     participant T as a task
//!     V->>U: Message, from a click
//!     U->>H: the arm of the match for it
//!     H->>H: change the model
//!     H-->>U: a Task, or none
//!     U-->>V: the model changed, draw again
//!     U->>T: run the task, off the UI thread
//!     T-->>U: another Message, with the result
//!     U->>H: its arm
//!     H->>H: change the model
//!     U-->>V: draw again
//! ```
//!
//! - **`view`** and **`view_window`** build what is drawn from `&AppModel`.
//!   They cannot change it. What a widget does when pressed is a
//!   [`Message`] it carries.
//! - **`update`** takes each `Message`, logs it at a level that fits how
//!   often it comes (the most frequent, such as a tick, a keystroke or a
//!   step of the volume, not at all; an image load at `trace`; a data load
//!   at `debug`; the rest at `info`; a stream URL never whole), and hands
//!   it to its handler. It is one `match` over every `Message`,
//!   with no logic of its own beyond a few two-line arms.
//! - A **handler** is a method on `AppModel` in [`crate::handlers`]. It
//!   changes the model and returns a `Task`: nothing, or something to do off
//!   the UI thread whose result comes back as another `Message`. Nothing
//!   that waits on the network or the disk happens in a handler itself.
//! - **`subscription`** names the streams of messages that come from outside
//!   a click:
//!
//! | Subscription | Message | When it runs |
//! |---|---|---|
//! | A channel that speaks once | [`Message::SubscriptionChannel`] | At startup: the cue to restore the session |
//! | COSMIC's config watch | [`Message::UpdateConfig`] | When the settings change on disk |
//! | A timer | [`Message::PlaybackTick`] | Every 500 ms while something plays or loads, the visualizer settles, or the volume bar shows; every 33 ms while a video plays inline. Not at all otherwise |
//! | Windows opening | [`Message::PopupOpened`] | Applet only: the popup's first configure |
//! | The keyboard | [`Message::TakeScreenshot`] | Ctrl+Shift+S |
//! | The MPRIS service's channel | [`Message::MprisCommand`] | A media key, `playerctl`, any MPRIS client |
//! | The sign-in service's channel | [`Message::LoginCallbackUri`] | The browser returning from TIDAL's sign-in |
//! | The thumbnail request channel | [`Message::LoadImage`] | A row drawn without its cover asks for it |
//! | The video window's channel | [`Message::VideoWindowEvent`] | A line from `mare-video-window`'s stdout |
//!
//! ## Answers that come too late
//!
//! A task's answer arrives whenever it arrives, and by then the user may
//! have moved on: typed more, skipped again, opened another view. A handler
//! therefore never assumes that an answer is for what is on show now. Each
//! kind of request that can be overtaken carries what it takes to tell.
//!
//! | Request | What it carries | Dropped when |
//! |---|---|---|
//! | A search, 300 ms after the last keystroke | [`AppModel::search_debounce_version`] | A later keystroke raised the version ([`AppModel::handle_perform_search_debounced`]) |
//! | A further page of search results | the query, the category and the offset | Any of the three no longer matches what is loaded ([`AppModel::handle_more_search_results_loaded`]) |
//! | A seek, 50 ms after the slider last moved | [`AppModel::seek_debounce_version`] | The slider moved again ([`AppModel::handle_seek_debounced`]) |
//! | A stream URL | [`AppModel::playback_resolve_version`], and the track | A later skip or a stop raised the version, playback is no longer loading, or the queue is on another track ([`AppModel::handle_playback_url_received`]) |
//! | A track's radio | [`AppModel::track_radio_request_version`], and the seed track | Another radio was asked for, or the user signed out ([`AppModel::handle_track_radio_loaded`]) |
//!
//! The stream URL case is walked through in
//! [`flows`](crate::guide::flows#skipping-fast).
//!
//! # The layers, and what each may know
//!
//! ```mermaid
//! flowchart TB
//!     subgraph ui["Knows the model"]
//!         views["views"]
//!         handlers["handlers"]
//!         app["app, state, messages"]
//!     end
//!     subgraph domain["Knows nothing of the UI"]
//!         tidal["tidal: client, models, auth, MPRIS, history, stats, play reports"]
//!         playback["playback: the engine, the video window's handle"]
//!         images["image_cache"]
//!         update_check["update_check"]
//!     end
//!     subgraph base["Knows nothing of the rest"]
//!         cache["cache: keys and bytes, and the plays"]
//!         audio["audio: the spectrum analyzer"]
//!         config["config, helpers, logging, i18n"]
//!     end
//!     views --> app
//!     handlers --> app
//!     handlers --> views
//!     handlers --> tidal
//!     handlers --> playback
//!     handlers --> images
//!     handlers --> cache
//!     playback --> audio
//!     images --> cache
//!     tidal --> config
//! ```
//!
//! The arrows are `use` statements, and the absent ones are held to:
//!
//! - **[`crate::views`]** read the model and never write it. They import
//!   nothing from [`crate::handlers`]; the handlers import one thing from
//!   them, the id of the list to scroll back
//!   ([`LIST_SCROLL_ID`](crate::views::components::LIST_SCROLL_ID)).
//! - **[`crate::tidal`]** imports nothing from the views, the handlers, the
//!   model or the messages. It could be lifted out as a library. What its
//!   client returns is its own models ([`crate::tidal::models`]), not
//!   tidlers' types, so a change in tidlers stops at
//!   [`crate::tidal::client`] and the `From` impls beside the models. Outside
//!   it, tidlers is named in two places: the quality tiers'
//!   mapping in [`crate::config`], and the worker that reports plays, which
//!   the model holds ([`AppModel::play_reporter`]).
//! - **[`crate::playback`]** knows nothing of TIDAL. It is given a URI, a
//!   gain in decibels and an analyzer to feed, and plays.
//! - **[`crate::cache`]** knows nothing of the rest. It stores bytes under
//!   keys, which its callers serialise ([`crate::handlers::view_cache`]),
//!   and it keeps the plays in two tables of its own, which it counts the
//!   stats from ([`crate::cache::plays`]). What goes in and comes out of
//!   those is texts and numbers: the handlers turn the player's types into
//!   them and back ([`crate::handlers::misc`]).
//!
//! # The model
//!
//! [`AppModel`] is one struct with everything in it, about 125 fields. It
//! is flat on purpose: a handler borrows the whole of it, so there are no
//! borrow puzzles between parts. What it holds that has a life of its own:
//!
//! ```mermaid
//! classDiagram
//!     class AppModel {
//!         view_state ViewState
//!         nav_stack Vec~NavEntry~
//!         config Config
//!         user_profile Option~UserProfile~
//!         playback_queue Vec~Track~
//!         playback_state PlaybackState
//!         now_playing Option~NowPlaying~
//!         current_play Option~InProgressPlay~
//!     }
//!     AppModel o-- TidalAppClient : tidal_client
//!     AppModel *-- MediaPlayer : media_player or video_player
//!     AppModel *-- VideoWindowChild : video_window
//!     AppModel *-- PlayHistory : play_history
//!     AppModel *-- HandleCache : loaded_images
//!     AppModel o-- ImageCache : image_cache
//!     AppModel o-- Db : cache_db
//!     AppModel *-- VisualizerState : visualizer_state
//!     AppModel o-- MprisHandle : mpris_handle
//!     TidalAppClient *-- AuthManager
//!     ImageCache o-- Db
//!     MediaPlayer ..> SharedSpectrumAnalyzer : feeds
//!     VisualizerState o-- SharedSpectrumAnalyzer : reads
//! ```
//!
//! A filled diamond is owned outright and goes when the model lets go of it:
//! dropping a [`MediaPlayer`](crate::playback::MediaPlayer) stops the sound,
//! dropping a [`VideoWindowChild`](crate::playback::VideoWindowChild) kills
//! the window. A hollow one is a handle that tasks hold clones of.
//!
//! The fields fall into groups.
//!
//! | Group | Fields, for example | What it is |
//! |---|---|---|
//! | The session | [`tidal_client`](AppModel::tidal_client), [`user_profile`](AppModel::user_profile), [`login_request`](AppModel::login_request), [`session_restore_attempted`](AppModel::session_restore_attempted) | The one TIDAL client, behind a mutex, who is signed in, and where a sign-in stands |
//! | Where the user is | [`view_state`](AppModel::view_state), [`nav_stack`](AppModel::nav_stack), [`list_offset`](AppModel::list_offset), [`explore_stack`](AppModel::explore_stack) | The view on show, the way back, and how far its list is scrolled |
//! | The library | [`user_playlists`](AppModel::user_playlists), [`user_albums`](AppModel::user_albums), [`user_favorite_tracks`](AppModel::user_favorite_tracks), [`user_followed_artists`](AppModel::user_followed_artists), [`user_mixes`](AppModel::user_mixes) | What was loaded of the account's collection, and the id sets ([`favorite_track_ids`](AppModel::favorite_track_ids)) that say what a heart shows |
//! | What a detail view shows | `selected_*`, [`search_results`](AppModel::search_results), [`explore_page`](AppModel::explore_page), [`feed_activities`](AppModel::feed_activities) | The album, artist, playlist, mix, radio, lyrics or credits last opened. Kept when the view is left, so going back needs no request |
//! | What a list draws from | [`track_list_arc`](AppModel::track_list_arc), and a `list::Content` per view (`albums_content`, `artist_rows`, `search_rows`, ...) | The rows of the view on show, rebuilt from the group above. See [`rebuild_virtual_list_for`](AppModel::rebuild_virtual_list_for) for why they are rebuilt on the way back too |
//! | Playback | [`media_player`](AppModel::media_player), [`video_player`](AppModel::video_player), [`playback_queue`](AppModel::playback_queue), [`playback_queue_index`](AppModel::playback_queue_index), [`now_playing`](AppModel::now_playing), [`playback_state`](AppModel::playback_state), [`loop_status`](AppModel::loop_status), [`playback_source`](AppModel::playback_source) | The running pipeline, if any, the queue and where it is, and what the now-playing bar says |
//! | Pictures | [`loaded_images`](AppModel::loaded_images), [`pending_image_loads`](AppModel::pending_image_loads), [`image_cache`](AppModel::image_cache), [`playlist_thumbnails`](AppModel::playlist_thumbnails) | Decoded covers ready to draw, the ones on their way, and the cache behind them |
//! | What is told to the user | [`error_message`](AppModel::error_message), [`note`](AppModel::note), [`available_update`](AppModel::available_update), [`is_loading`](AppModel::is_loading) | The red banner, the green ones, and the spinner |
//! | Plumbing | [`cache_db`](AppModel::cache_db), [`mpris_handle`](AppModel::mpris_handle), the `*_rx` receivers, the `*_version` counters | Handles to what runs beside the loop, and the counters of [answers that come too late](#answers-that-come-too-late) |
//!
//! Two things the model does **not** hold: the user's settings as separate
//! state (they are [`AppModel::config`], a [`Config`](crate::config::Config),
//! written whole on every change), and anything of the popup beyond its id.
//! The popup is drawn from the model each time it opens.
//!
//! # Which view is on show
//!
//! [`ViewState`] names the view. [`AppModel::view_page_content`] is the one
//! `match` that turns it into a page. Views come in two kinds, told apart by
//! what their handler does to the way back:
//!
//! - a **root** forgets it ([`AppModel::clear_nav`]): the main menu and what
//!   it lists, search, settings;
//! - a **detail** view remembers where it was opened from
//!   ([`AppModel::push_nav`]): an album, an artist, a playlist, a mix, a
//!   track's page, its radio, its lyrics, its credits.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Loading
//!     Loading --> Login: no session
//!     Loading --> Main: session restored
//!     Login --> AwaitingOAuth: sign in
//!     AwaitingOAuth --> Main: signed in
//!     Main --> Root: a menu row
//!     Root --> Main: back
//!     Root --> Detail: a row
//!     Detail --> Detail: an artist, an album, a radio
//!     Detail --> Root: back, as often as it took
//!     state Root {
//!         Albums
//!         Profiles
//!         Explore
//!         Feed
//!         History
//!         Mixes
//!         Playlists
//!         Stats
//!         FavoriteTracks
//!         Search
//!         Settings
//!     }
//!     state Detail {
//!         AlbumDetail
//!         ArtistDetail
//!         PlaylistDetail
//!         MixDetail
//!         TrackDetail
//!         TrackRadio
//!         Lyrics
//!         Credits
//!     }
//! ```
//!
//! The way back is [`AppModel::nav_stack`], a stack of [`NavEntry`]: a view
//! and how far its list was scrolled. Chains are as deep as the user makes
//! them (an album, its artist, another album, a track's radio), and
//! [`AppModel::handle_navigate_back`] pops one entry, rebuilds that view's
//! rows from what the model still holds, and scrolls its list back. Nothing
//! is asked of TIDAL on the way back.
//!
//! Three views stand outside this. Explore drills into TIDAL's browse pages
//! with a stack of its own ([`AppModel::explore_stack`]), since its pages
//! are one view with changing content. The share prompt and the "Add to
//! playlist" picker ([`ViewState::SharePrompt`], [`ViewState::AddToPlaylist`])
//! are dialogs drawn as views.
//!
//! # Starting up
//!
//! ```mermaid
//! sequenceDiagram
//!     participant M as main
//!     participant A as AppModel
//!     participant K as Keyring
//!     participant D as cache.db
//!     participant T as TIDAL
//!     M->>M: tidal URI as argument? forward it and exit
//!     M->>M: logging to stderr, translations
//!     M->>A: run: init
//!     A->>A: read the config, build the model, empty
//!     par at once
//!         A->>A: start the MPRIS service
//!     and
//!         A->>A: start the sign-in callback service
//!     and
//!         A->>D: open
//!     and
//!         A->>A: ask GitHub for a newer release, if allowed
//!     end
//!     A->>K: SubscriptionChannel: load the session
//!     K-->>A: the session, or none
//!     A->>T: refresh the token, read the profile
//!     D-->>A: CacheDbReady: load the play history
//!     T-->>A: SessionRestored
//!     A->>D: read the last-seen library
//!     A->>T: load playlists, albums, tracks, artists, mixes
//!     D-->>A: paint from the cache
//!     T-->>A: paint again, fresh
//! ```
//!
//! `init` builds the model with
//! nothing in it and [`ViewState::Loading`] on show, and starts the four
//! things above at once. None of them waits for another, and the model
//! copes with each answer in whichever order it comes:
//!
//! - until [`Message::CacheDbReady`], [`AppModel::cache_db`] is `None`, cache
//!   reads and writes do nothing, and pictures come from memory or the
//!   network. If the database cannot be opened, that stays so for the
//!   session and a banner says it;
//! - the play history arrives with the database. It is taken only if nothing
//!   was played in the meantime ([`Message::PlayHistoryLoaded`]). The stats
//!   are not read then: the database counts them when their view asks
//!   ([`Message::StatsLoaded`]);
//! - until [`Message::MprisServiceStarted`], there is no MPRIS handle and
//!   [`AppModel::update_mpris_state`] does nothing.
//!
//! The session is restored on the first message from the startup channel
//! ([`AppModel::handle_subscription_channel`]), not in `init`, and once
//! ([`AppModel::session_restore_attempted`]). What happens then is in
//! [`flows`](crate::guide::flows#restoring-the-session).
//!
//! # The popup's life
//!
//! In the applet, the process lives as long as the panel does and the popup
//! comes and goes. The model outlives it, which is the point: music plays
//! with the popup closed, and the popup opens on the view it was closed on.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Closed
//!     Closed --> Requested: the panel button, or MPRIS Raise
//!     Requested --> Open: the compositor's first configure
//!     Open --> Closed: the button again, dismissed from outside, or a track started
//!     Requested --> Closed: closed before it was configured
//! ```
//!
//! - [`AppModel::handle_toggle_popup`] asks the compositor for a popup 350
//!   to 400 points wide and 300 to 600 high, and keeps its id in
//!   [`AppModel::popup`].
//! - Between the request and the compositor's first configure the popup is
//!   drawn but not yet sized. [`AppModel::configured_popup`] says when that
//!   is over, and until then the view's list reports no scrolling
//!   ([`AppModel::list_reports_scroll`]): a workaround for a crash in
//!   libcosmic, explained where it is.
//! - Starting playback from a list closes the popup
//!   ([`AppModel::handle_play_track_list`]): the click was the last thing
//!   wanted from it.
//! - When the popup is dismissed from outside, as by a click elsewhere,
//!   libcosmic says so through `on_close_requested`, which becomes
//!   [`Message::PopupClosed`].
//!
//! The panel button itself ([`AppModel::view_panel`]) is always there: the
//! icon, or the cover with "Title · Artist · Album" while something plays.
//! A right click on it skips to the next track, and the wheel over it
//! changes the volume.
//!
//! # Where things run
//!
//! | Where | What | What it must not do |
//! |---|---|---|
//! | The UI thread | `update`, the handlers, `view`, the widgets' `draw` | Wait. A handler that needs the network returns a task |
//! | libcosmic's tokio runtime | Every `Task::perform`: requests to TIDAL, cache reads and writes, image downloads and decoding, the debounce timers | Touch the model. It sends a `Message` |
//! | GStreamer's streaming threads | Demuxing, decoding, output. The PCM tap's callback, which feeds the [`SharedSpectrumAnalyzer`](crate::audio::spectrum::SharedSpectrumAnalyzer), and the video sink's, which keeps the latest frame | Block: both sinks drop what a slow callback cannot take |
//! | A thread per resume | `resume_seek_then_play` in [`crate::playback`]: waiting until a stream can be sought, seeking, then starting it | |
//! | tidlers' reporter task | Posting finished listens to TIDAL | Hold up playback: listens are queued |
//! | zbus's tasks | The MPRIS and sign-in D-Bus services | Touch the model. They send over channels |
//! | A thread per video window | Reading `mare-video-window`'s stdout, a line at a time | |
//! | `mare-video-window` | Another process: decodes and shows a popped-out video | Know anything of TIDAL |
//!
//! Three things connect these to the loop, and each is a kind of
//! subscription in [the loop](#the-loop): channels (MPRIS commands, sign-in
//! callbacks, thumbnail requests, video window events), the tick, which
//! polls the pipeline's bus ([`MediaPlayer::poll`](crate::playback::MediaPlayer::poll)),
//! and shared handles read while drawing (the analyzer, the latest video
//! frame).
//!
//! **One request to TIDAL at a time.** [`AppModel::tidal_client`] is one
//! client behind one async mutex, and a task holds it for the length of its
//! request. Four requests started together, as an artist's page does, are
//! answered one after the other. The session inside is behind a second
//! mutex, which is what lets a token be refreshed in the middle of a call.
//!
//! **The UI thread never takes that lock.** It would wait for whatever
//! request is under way. What a view needs of the client is copied into
//! the model when it changes, as the signed-in profile is
//! ([`AppModel::user_profile`]), and what a handler needs done with the
//! client is a task, as handing over a finished listen is
//! ([`AppModel::finalize_and_report_play_session`]).
//!
//! # Where things are kept
//!
//! ```mermaid
//! flowchart LR
//!     client["tidal: the client"] <--> keyring[("The keyring: the session")]
//!     settings["handlers: save_config"] <--> config[("COSMIC config: the settings")]
//!     views["handlers: view_cache"] <--> vc[("cache.db: view_cache")]
//!     images["image_cache"] <--> img[("cache.db: image")]
//!     history["handlers: log_play_start"] <--> ph[("cache.db: track, play")]
//!     images --> encoded[("Memory: covers as downloaded")]
//!     loaded["handlers: ImageLoaded"] --> handles[("Memory: covers ready to draw")]
//!     shot["handlers: screenshot"] --> pictures[("The Pictures folder")]
//! ```
//!
//! | What | Where | Lost if deleted |
//! |---|---|---|
//! | The TIDAL session: tokens and who they are for | The system keyring, service `cosmic-applet-mare`, key `tidal_session` ([`AuthManager`](crate::tidal::auth::AuthManager)) | The sign-in. Nothing else |
//! | The settings: quality, cache size, log level, volume, each list's order, the update check | COSMIC's config, under [`SETTINGS_ID`](crate::config::SETTINGS_ID), version 2 ([`Config`](crate::config::Config)) | The settings |
//! | Last-seen views, covers, and the plays | `~/.cache/cosmic-applet-mare/cache.db`, one embedded database ([`crate::cache`]) | The plays, and with them the history and the stats, which TIDAL cannot give back. The rest is fetched again |
//! | Decoded covers | Memory: at most 1024 handles ([`AppModel::loaded_images`]), over the encoded bytes of a tenth of the disk budget ([`ImageCache`](crate::image_cache::ImageCache)) | Nothing |
//! | Screenshots (Ctrl+Shift+S) | `~/Pictures/mare-player-<time>.png` | |
//!
//! The keyring's service, the database's directory and the applet's
//! settings go by `cosmic-applet-mare`, which is not the applet's name:
//! [`crate::config`] says why.
//!
//! What is in the database, and its budgets:
//!
//! | Table | Holds | Limit |
//! |---|---|---|
//! | `view_cache` | A view's last answer from TIDAL, as JSON, under keys such as `library:playlists`, `album:<id>:tracks`, `search:<query>`; and the genres of the tracks played, under [`TRACK_GENRES_KEY`](crate::handlers::navigation::TRACK_GENRES_KEY) | [`VIEW_CACHE_BUDGET_BYTES`](crate::handlers::view_cache::VIEW_CACHE_BUDGET_BYTES) in all, [`MAX_VIEW_ENTRY_BYTES`](crate::handlers::view_cache::MAX_VIEW_ENTRY_BYTES) each; the least recently read goes first |
//! | `image` | Covers as downloaded, by URL, and the 2×2 playlist covers made from them | The "image cache" setting, 200 MB unless changed; the least recently read goes first |
//! | `track` | One row per track or video ever played, as it was when last played | None |
//! | `play` | One row per start, skips included: when it started and in which time zone, of which track, how long it lasted once that is known, the album, playlist, mix or artist it was played from, the quality served, and whether the track was picked | None |
//!
//! The history is not a table: it is a query, the tracks by their latest
//! start that was not a skip
//! ([`Db::get_history`](crate::cache::Db::get_history)). A
//! database whose tables are not these is emptied and made anew
//! ([`decisions`](crate::guide::decisions#the-database-can-be-lost-and-has-no-migrations)).
//!
//! Songs and videos are **not** kept anywhere: GStreamer streams them and
//! nothing of them is written to disk.
//!
//! Both builds use the same keyring entry and the same database file. The
//! database is opened exclusively, so the second of two instances runs
//! without a cache and says so in a banner. The settings are kept apart,
//! since they are filed under the application id.
//!
//! # What leaves the machine
//!
//! | To | What | By |
//! |---|---|---|
//! | TIDAL's API | Everything in [`tidal`](crate::guide::tidal): sign-in, the library, search, playback info, favourites, play reports | tidlers, over HTTPS |
//! | TIDAL's CDNs | Covers, by URLs taken from the API's answers, `https://` only ([`ImageCache`](crate::image_cache::ImageCache)). Audio and video segments | reqwest for covers; GStreamer for media |
//! | GitHub's API | "What is the latest release?", once per run, unless turned off ([`crate::update_check`]) | reqwest |
//! | The browser | TIDAL's sign-in page, a song.link page, a release's notes. Opened, not fetched | The `open` crate for the sign-in page; for the rest the desktop portal, or `xdg-open` ([`open_in_browser`](crate::helpers::open_in_browser)) |
//! | The session bus | An MPRIS player, `org.mpris.MediaPlayer2.Mare` ([`crate::tidal::mpris`]), and the sign-in callback service ([`crate::tidal::login_uri`]) | zbus |
//!
//! Nothing listens on a network port. What the session bus can ask of the
//! player is what MPRIS defines, plus handing over a sign-in callback.
//!
//! # The modules
//!
//! ```mermaid
//! flowchart LR
//!     main --> app
//!     app --> handlers
//!     app --> views
//!     app --> state
//!     app --> messages
//!     handlers --> state
//!     handlers --> messages
//!     handlers --> tidal
//!     handlers --> playback
//!     handlers --> image_cache
//!     handlers --> cache
//!     handlers --> update_check
//!     handlers --> views
//!     views --> state
//!     views --> messages
//!     views --> tidal
//!     views --> playback
//!     views --> audio
//!     state --> tidal
//!     state --> playback
//!     state --> image_cache
//!     state --> cache
//!     state --> views
//!     state --> update_check
//!     messages --> tidal
//!     messages --> cache
//!     messages --> update_check
//!     messages --> handlers
//!     playback --> audio
//!     image_cache --> cache
//! ```
//!
//! An arrow is a `use`. Left out, to keep it readable: `config`, `helpers`,
//! `logging` and `i18n`, which most modules use and which use nothing of
//! the rest; what `app` names only to build the model at startup; and
//! `menu`, which the standalone build alone has. Three arrows point up, and
//! each is one type: `state` holds the visualizer's handles, which live
//! with its widget in `views`; `messages` carries a finished playlist add,
//! defined beside its handler; and `handlers` name the id of the list a
//! view scrolls.
//!
//! | Module | What it is |
//! |---|---|
//! | [`crate::app`] | `cosmic::Application` for the model: `init`, `subscription`, `update`, `view` |
//! | [`crate::state`] | [`AppModel`], [`ViewState`], and the two small types that need state a view cannot hold: [`HandleCache`](crate::state::HandleCache) and [`WheelVolume`](crate::state::WheelVolume) |
//! | [`crate::messages`] | [`Message`]: everything that can happen |
//! | [`crate::handlers`] | What happens on each message: [`auth`](crate::handlers::auth), [`navigation`](crate::handlers::navigation), [`playback`](crate::handlers::playback), [`data`](crate::handlers::data), [`misc`](crate::handlers::misc), and the view cache's helpers ([`view_cache`](crate::handlers::view_cache)) |
//! | [`crate::views`] | What each view looks like, the shared [`components`](crate::views::components), and the [`visualizer`](crate::views::visualizer) |
//! | [`crate::tidal`] | Everything that speaks TIDAL, and what goes with a player: [`client`](crate::tidal::client), [`models`](crate::tidal::models), [`auth`](crate::tidal::auth), [`client_identity`](crate::tidal::client_identity), [`login_uri`](crate::tidal::login_uri), [`mpris`](crate::tidal::mpris), [`play_history`](crate::tidal::play_history), [`play_stats`](crate::tidal::play_stats), [`play_reporter`](crate::tidal::play_reporter), [`player`](crate::tidal::player) |
//! | [`crate::playback`] | The GStreamer engine ([`MediaPlayer`](crate::playback::MediaPlayer)) and the handle to the video window ([`VideoWindowChild`](crate::playback::VideoWindowChild)) |
//! | [`crate::audio`] | The spectrum analyzer the visualizer reads |
//! | [`crate::cache`] | The embedded database |
//! | [`crate::image_cache`] | Covers: memory, then the database, then the network, and the circles and grids made of them |
//! | [`crate::config`] | The settings |
//! | [`crate::update_check`] | Whether a newer release is out |
//! | [`crate::logging`], [`crate::helpers`], [`crate::i18n`] | The log level changed while running; the clipboard, the browser, small formatting; translations |
//! | `mare_video_window` | The companion process, a crate of its own in these pages |
//!
//! The crates underneath, and what each is for:
//!
//! | Crate | What for |
//! |---|---|
//! | `libcosmic` | The application framework (iced underneath), the widgets, the theme, the panel applet |
//! | `tidlers` | TIDAL's API: every request, the OAuth exchanges, the play reporter |
//! | `gstreamer`, `gstreamer-app`, `gstreamer-video` | Playback: fetching, decoding, output; the PCM tap and the video frames |
//! | `zbus` | The session bus: the MPRIS player, the sign-in callback, the desktop portal that opens links |
//! | `keyring` | The system keyring (Secret Service), where the session is |
//! | `turso` | The embedded database behind the cache |
//! | `reqwest` (with `rustls`) | Covers, and the update check |
//! | `image` | Decoding covers, rounding them, the playlist grids, the screenshot |
//! | `rustfft` | The spectrum the visualizer shows |
//! | `tokio`, `futures-util` | Tasks, timers, channels, the async mutexes |
//! | `serde`, `serde_json` | The models as JSON in the cache, the session in the keyring |
//! | `i18n-embed`, `i18n-embed-fl`, `rust-embed` | Translations, compiled in |
//! | `tracing`, `tracing-subscriber` | The log |
//! | `chrono` | Dates: when something was added, played, released |
//! | `unicode-normalization` | A–Z order that ignores accents |
//! | `rand` | Shuffle |
//! | `uuid` | An id for each listen reported |
//! | `base64`, `serde_urlencoded` | A manifest as a `data:` URI; the authorize URL |
//! | `dirs`, `open` | Where the cache and the pictures go; opening the sign-in page |
//! | `parking_lot` | The lock around the spectrum analyzer |
//! | `pprof`, `signal-hook` | The profiler: one samples and draws the flame graph, the other hears the `SIGUSR1` that starts it. Only with the `profiling` feature; not in a release |
//!
//! `mare-video-window` depends on `gstreamer` alone.
//!
//! # What the program weighs
//!
//! The applet as installed is 58.7 MiB, of which 42.8 MiB is code (its
//! `.text` section) and most of the rest is what the code reads rather
//! than runs: tables, text, and other data that does not change. That was
//! measured in December 2026, a few changes after version 0.4.0, and is a
//! picture of that day: `just bloat-check` measures it as it is now, from a
//! build that keeps the names `cargo bloat` tells one crate's code from
//! another's by.
//!
//! The code comes from some three hundred and sixty crates. Taken by what
//! they are for:
//!
//! ```mermaid
//! pie showData title The applet's code, by what it is for (% of .text)
//!     "The cache database" : 23.2
//!     "Maré itself" : 11.7
//!     "Rust's standard library" : 9.1
//!     "The web" : 9.0
//!     "D-Bus" : 8.3
//!     "Windows, Wayland and X11" : 7.8
//!     "The toolkit" : 6.1
//!     "Text" : 5.9
//!     "Pictures" : 5.1
//!     "Accessibility" : 2.4
//!     "TIDAL" : 1.5
//!     "Everything else" : 9.9
//! ```
//!
//! | What for | Share | The crates that are most of it, and the share of each |
//! |---|---|---|
//! | The cache database | 23.2% | `turso_core` 20.9, `turso_parser` 1.5, `icu_collator` 0.3 (which only it uses) |
//! | Maré itself | 11.7% | `cosmic_ext_applet_mare` |
//! | Rust's standard library | 9.1% | `std` |
//! | The web: TLS, HTTP, and what runs the tasks | 9.0% | `aws_lc_sys` 3.0, `rustls` 1.1, `reqwest` 1.1, `h2` 0.8, `tokio` 0.8, `futures_util` 0.3, `hyper_util` 0.3 |
//! | D-Bus: MPRIS, the keyring, the desktop's portals | 8.3% | `zbus` 6.7, `dbus` 0.5, `zvariant` 0.4 |
//! | Windows, Wayland and X11 | 7.8% | `iced_winit` 1.6, `winit_wayland` 1.1, `winit_x11` 1.0, `wayland_client` 0.8, `clipboard_wayland` 0.5, `wayland_protocols` 0.5, `x11rb_protocol` 0.3 |
//! | The toolkit: libcosmic and iced | 6.1% | `cosmic_theme` 1.3, `cosmic` 1.3, `taffy` 0.7, `cosmic_config` 0.5, `ron` 0.5, `iced_widget` 0.4, `iced_graphics` 0.3 |
//! | Text: fonts, shaping, translations | 5.9% | `harfrust` 1.0, `skrifa` 0.8, `read_fonts` 0.7, `rustybuzz` 0.7, `cosmic_text` 0.5, `zeno` 0.4, `ttf_parser` 0.3, `swash` 0.3 |
//! | Pictures: decoding them, and drawing SVG | 5.1% | `usvg` 0.9, `tiny_skia` 0.9, `image` 0.9, `zune_jpeg` 0.4, `resvg` 0.4, `image_webp` 0.3 |
//! | Accessibility | 2.4% | `accesskit_unix` 1.8, `accesskit_consumer` 0.3 |
//! | TIDAL | 1.5% | `tidlers` |
//! | Everything else | 9.9% | The regex engine 2.2 (`regex_automata`, `regex_syntax`, `aho_corasick`), small crates none over 0.6, and the 2.4 that `cargo bloat` gives to no crate |
//!
//! `just bloat-check` names the thirty largest crates, and `just
//! bloat-shares` adds all of them up into the parts above: which crate is
//! counted under which part is written down in `tools/bloat-shares`, so
//! that the table can be measured again and not guessed at. The shares are
//! `cargo bloat`'s best guess, as it says itself: code made from one
//! crate's generics for another's types has no one owner.
//!
//! What stands out:
//!
//! - **The cache database is the largest single part**, more than a fifth
//!   of the code and twice what Maré itself adds. It is a whole SQL engine.
//!   The views and the covers ask little of it, two tables of bytes under
//!   keys ([`crate::cache`]). The plays ask what it is for: two tables
//!   that are joined, grouped and counted for the history and the stats
//!   ([`crate::cache::plays`]).
//! - **Playing music is next to nothing**, 0.1%: GStreamer is the system's,
//!   loaded when the program runs, and no part of it. The spectrum
//!   analyzer's FFT is another 0.6%.
//! - **About 2% is for X11** (`winit_x11`, `x11rb`, `x11_dl`), which an
//!   applet in COSMIC's panel never uses.
//!
//! The standalone window is 64.6 MiB installed, with 47.2 MiB of code. The
//! difference is drawing on the GPU, which only that build has: 8.3% of its
//! code (`naga` 3.9, `wgpu_core` 2.1, `wgpu_hal` 1.0, `iced_wgpu` 0.5,
//! `wgpu` 0.3), about 4 MiB. Everything else is the same code in both, so
//! each of the other shares is a little smaller there.

#[allow(unused_imports)] // For the links above.
use crate::messages::Message;
#[allow(unused_imports)]
use crate::state::{AppModel, NavEntry, ViewState};
