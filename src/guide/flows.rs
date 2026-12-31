// SPDX-License-Identifier: GPL-3.0-only

//! What happens, step by step: starting up, signing in, opening a view,
//! playing, skipping, searching, liking. Documentation only.
//!
//! Each flow names the functions that carry it, in order, so a flow can be
//! followed in the code and a function found from what it is for. The loop
//! they all run in (a message, a handler, a task, another message) is in
//! [`architecture`](crate::guide::architecture#the-loop).
//!
//! 1. [Restoring the session](#restoring-the-session)
//! 2. [Signing in](#signing-in)
//! 3. [Opening a view](#opening-a-view)
//! 4. [Playing a track](#playing-a-track)
//! 5. [Skipping fast](#skipping-fast)
//! 6. [From one track to the next](#from-one-track-to-the-next)
//! 7. [A stream that expires](#a-stream-that-expires)
//! 8. [Seeking, pausing, stopping](#seeking-pausing-stopping)
//! 9. [Playing a music video](#playing-a-music-video)
//! 10. [Searching](#searching)
//! 11. [Liking and following](#liking-and-following)
//! 12. [Pictures](#pictures)
//! 13. [Lyrics](#lyrics)
//! 14. [Counting a play](#counting-a-play)
//! 15. [A media key](#a-media-key)
//! 16. [Signing out](#signing-out)
//!
//! # Restoring the session
//!
//! On the first message after startup,
//! [`AppModel::handle_subscription_channel`] starts
//! [`AppModel::restore_session`], which runs
//! [`TidalAppClient::try_restore_session`].
//!
//! ```mermaid
//! flowchart TB
//!     start(["Startup"]) --> load{"A session in the keyring?"}
//!     load -- "no" --> login["Show the sign-in view"]
//!     load -- "unreadable" --> drop1["Delete it"] --> login
//!     load -- "yes" --> pkce{"Signed in with PKCE?"}
//!     pkce -- "no: an old device-code session" --> drop2["Delete it"] --> login
//!     pkce -- "yes" --> refresh["Refresh the access token"]
//!     refresh -- "network error" --> retry["Retry after 2, 4 and 8 s"]
//!     retry -- "still no network" --> later["Keep the session. Banner, and one more try in 5 s"]
//!     later --> refresh
//!     retry -- "answered" --> refresh
//!     refresh -- "refused" --> drop3["Delete it"] --> login
//!     refresh -- "ok" --> save["Read the profile, save the session back"]
//!     save --> main["Main view: paint from the cache, load the library"]
//! ```
//!
//! - A session from before the PKCE sign-in is thrown away: it is capped at
//!   lossless whatever the account, and nothing lifts that. See
//!   [`tidal`](crate::guide::tidal#the-client-it-signs-in-as).
//! - A network failure is not a failed sign-in. The session is deleted only
//!   when TIDAL refuses it; while there is no network it is kept, so a
//!   laptop opened before its Wi-Fi is up does not sign the user out.
//!   [`AppModel::handle_session_restored`] tries once more after 5 seconds,
//!   and if that fails too shows the sign-in view with the error, the
//!   session still in the keyring for the next start.
//! - On success the model takes a copy of who is signed in
//!   ([`AppModel::user_profile`]), which is what the settings show, and
//!   [`AppModel::enter_main_view`] asks the cache for the library
//!   as it was last seen and TIDAL for it as it is now, both at once: five
//!   cache reads ([`AppModel::restore_cached_api_data`]) and five loads
//!   (playlists, albums, favourite tracks, followed artists, mixes).
//!
//! # Signing in
//!
//! TIDAL signs users in on its own web page. The app's part is to open that
//! page, receive the code the page ends with, and exchange it for tokens.
//!
//! ```mermaid
//! sequenceDiagram
//!     actor U as User
//!     participant A as Maré
//!     participant B as Browser
//!     participant T as TIDAL
//!     participant P as A second Maré process
//!     U->>A: Sign in with TIDAL
//!     A->>A: start_login: a PKCE verifier and challenge, kept in the client
//!     A-->>U: the view with "Open Browser"
//!     U->>A: Open Browser
//!     A->>B: the authorize URL, with the challenge
//!     U->>B: signs in, by email, Google or Apple
//!     B->>T: credentials
//!     T-->>B: redirect to tidal://login/auth?code=...
//!     B->>P: the desktop starts the handler of tidal://
//!     P->>A: the URI, over the session bus
//!     P->>P: exit
//!     A->>T: complete_login: the code and the verifier
//!     T-->>A: tokens
//!     A->>A: save the session in the keyring, read the profile
//!     A-->>U: the main view
//! ```
//!
//! - [`AppModel::handle_start_login`] runs [`TidalAppClient::start_login`],
//!   which builds the authorize URL and parks the half-made client, with
//!   the verifier in it, for the exchange. The browser is opened by a second
//!   click ([`AppModel::handle_open_login_url`]), not at once: in the applet
//!   the popup closes the moment the browser takes the keyboard, and the
//!   user should have read what to do first.
//! - TIDAL redirects to one of two addresses, chosen before the page is
//!   opened by whether this desktop sends `tidal://` links to Maré
//!   ([`redirect_uri`](crate::tidal::login_uri::redirect_uri)), which is
//!   read from the desktop's own lists of what opens what. If it does,
//!   the browser starts `cosmic-ext-applet-mare tidal://...`, by the desktop
//!   entry Maré has for the links
//!   ([`HANDLER_ENTRY`](crate::tidal::login_uri::HANDLER_ENTRY)). It is a second
//!   process: `main` sees the URI, hands it to the running one over D-Bus
//!   ([`forward_to_running_instance`](crate::tidal::login_uri::forward_to_running_instance))
//!   and exits. It arrives as [`Message::LoginCallbackUri`].
//! - If it does not, TIDAL redirects to a page of its own that fails to
//!   load, and the view asks the user to paste that page's address
//!   ([`AppModel::handle_submit_login_redirect_url`]).
//! - Either way [`TidalAppClient::complete_login`] exchanges the code,
//!   stores the session ([`AuthManager::store_credentials`]) and reads the
//!   profile, and [`AppModel::handle_login_complete`] enters the main view.
//!   A failed exchange keeps the view and the client: a code works once and
//!   for minutes, so the cure is another trip through the browser with the
//!   same URL.
//!
//! # Opening a view
//!
//! Every view that shows something of TIDAL's is opened the same way: paint
//! what was there last time, at once, and replace it when TIDAL answers.
//!
//! ```mermaid
//! sequenceDiagram
//!     participant H as the view's show handler
//!     participant D as cache.db
//!     participant T as TIDAL
//!     participant L as the view's Loaded handler
//!     H->>H: push or clear the way back, switch the view, mark it loading
//!     par
//!         H->>D: read_view_cache(key)
//!         D-->>L: Loaded(Ok(last answer)), if there was one
//!         L->>L: fill the model, rebuild the rows
//!     and
//!         H->>T: the request
//!         T-->>L: Loaded(Ok(fresh answer))
//!         L->>L: fill the model again, rebuild the rows
//!         H->>D: cache_put(key, fresh answer), not waited for
//!     end
//! ```
//!
//! - The cached answer travels as the very message a fresh one does
//!   ([`AppModel::read_view_cache`] is given the `Loaded` constructor), so a
//!   view has one way of being filled, and no code that knows whether what
//!   it shows is old.
//! - The cache is written by the task that asked TIDAL, never by the read
//!   ([`cache_put`](crate::handlers::view_cache::cache_put)), and the write
//!   is not waited for: the answer is on its way to the screen and must not
//!   queue behind the database.
//! - A root view that already has its data asks for nothing
//!   ([`AppModel::handle_show_albums`]). A detail view asks every time it is
//!   opened, and not at all on the way back
//!   ([`AppModel::handle_navigate_back`]).
//! - A view made of several requests paints as each arrives. An artist's
//!   page is four (the artist, top tracks, albums, videos), each cached and
//!   read under its own key ([`AppModel::handle_show_artist_detail`]).
//!
//! # Playing a track
//!
//! A click on a track row sends [`Message::PlayTrackList`] with the whole
//! list the row is in, the row's index, and where the list came from (an
//! album, a playlist, a mix: a [`PlaybackSource`]).
//!
//! ```mermaid
//! sequenceDiagram
//!     participant H as handlers
//!     participant T as TIDAL
//!     participant G as MediaPlayer
//!     participant B as session bus
//!     H->>H: handle_play_track_list: the list becomes the queue
//!     H->>H: play_track_at_index: drop the old pipeline, show Loading
//!     H->>H: wait 150 ms: ResolvePlaybackDebounced
//!     H->>T: get_track_playback_url(track, quality)
//!     T-->>H: PlaybackUrlReceived: a manifest, its gain, what tier it is
//!     H->>G: start_gst_audio: new_audio(URI, analyzer, gain)
//!     G-->>H: playing
//!     H->>H: now playing, the start written, a play session
//!     H->>B: update_mpris_state
//!     H->>T: PreloadNextTrack: get_track_playback_url(next)
//!     T-->>H: PreloadUrlReceived
//!     H->>G: set_next(URI, gain)
//! ```
//!
//! 1. [`AppModel::handle_play_track_list`] copies the list into
//!    [`AppModel::playback_queue`], and in the applet closes the popup.
//!    [`AppModel::handle_shuffle_play`] does the same with the list
//!    shuffled.
//! 2. [`AppModel::play_track_at_index`] does what is seen at once: the
//!    position goes to zero, the old pipeline is dropped, the state becomes
//!    [`PlaybackState::Loading`]. Asking TIDAL waits
//!    [`PLAYBACK_RESOLVE_DEBOUNCE_MS`](crate::handlers::playback::PLAYBACK_RESOLVE_DEBOUNCE_MS).
//! 3. [`AppModel::handle_resolve_playback_debounced`] asks for the stream:
//!    [`TidalAppClient::get_track_playback_url`] for a track,
//!    [`TidalAppClient::get_video_hls_url`] for a video.
//! 4. [`AppModel::handle_playback_url_received`] checks the answer is still
//!    wanted, and [`AppModel::start_gst_audio`] starts a
//!    [`MediaPlayer`]. What TIDAL said it served becomes the badge by the
//!    visualizer ([`AppModel::now_playing_quality`]).
//! 5. With the track playing: its start is written to the database, a
//!    listen is opened for reporting, MPRIS is told, the cover is asked for
//!    if it is not loaded, and a check starts for whether the track has
//!    lyrics. It goes into the play history once it has played long enough
//!    to count.
//! 6. [`AppModel::handle_preload_next_track`] resolves the track after it,
//!    for the transition to be gapless.
//!
//! If TIDAL says the track cannot be played, what happens depends on why
//! ([`AppModel::handle_playback_failure`], [`PlaybackFailure`]): only when
//! TIDAL says the asset is not available does the queue move on to the next
//! one, and never around the end of the queue. Anything else stops playback
//! and says so. See [`tidal`](crate::guide::tidal#when-tidal-says-no).
//!
//! # Skipping fast
//!
//! Pressing "next" five times should play the fifth track, ask TIDAL once,
//! and never let the second track's answer start the second track.
//!
//! ```mermaid
//! sequenceDiagram
//!     actor U as User
//!     participant H as handlers
//!     participant T as TIDAL
//!     U->>H: next: index 2, version 7
//!     H->>H: timer for version 7
//!     U->>H: next: index 3, version 8
//!     H->>H: timer for version 8
//!     H->>H: timer 7 fires: 7 is not 8, dropped
//!     H->>T: timer 8 fires: resolve the track at index 3
//!     U->>H: next: index 4, version 9
//!     T-->>H: answer for version 8: 8 is not 9, dropped
//!     H->>T: timer 9 fires: resolve the track at index 4
//!     T-->>H: answer for version 9, state is Loading, the track matches: play
//! ```
//!
//! Three guards, each for a case the others miss:
//!
//! - **The version** ([`AppModel::playback_resolve_version`]) is raised by
//!   every [`AppModel::play_track_at_index`] and by a stop. A timer or an
//!   answer with an older one is dropped.
//! - **The state**: an answer is only taken while playback is loading.
//! - **The track** ([`AppModel::is_stale_resolution`]): the answer must be
//!   for the track the queue is on. The request does not carry an index; it
//!   reads [`AppModel::playback_queue_index`] when its timer fires, so what
//!   is asked for and what the answer is judged against cannot disagree.
//!
//! # From one track to the next
//!
//! There are two ways a track follows another, and the tick
//! ([`AppModel::handle_playback_tick`], every 500 ms) tells them apart.
//! This is the tick while a track plays; a video's is simpler, having no
//! gapless and no minting again.
//!
//! ```mermaid
//! flowchart TB
//!     tick(["PlaybackTick"]) --> poll["Drain the pipeline's bus"]
//!     poll --> gapless{"More stream starts than seen?"}
//!     gapless -- "yes" --> advance["handle_gapless_advance: the queue and the bar catch up"]
//!     gapless -- "no" --> pos["Take the position: the slider, the listen, the lyric line"]
//!     pos --> ended{"End of stream, or an error?"}
//!     ended -- "no" --> done(["Done"])
//!     ended -- "an error, not the end" --> remint{"Can the stream be minted again?"}
//!     remint -- "yes" --> again["Same track, from where it stopped"]
//!     remint -- "no" --> next
//!     ended -- "the end" --> next{"Repeat?"}
//!     next -- "this track" --> same["play_track_at_index: the same index"]
//!     next -- "more in the queue" --> nt["NextTrack"]
//!     next -- "the queue, at its end" --> first["play_track_at_index: 0"]
//!     next -- "no, at its end" --> stop["Stopped"]
//! ```
//!
//! - **Gapless.** If the next track's stream was staged in time
//!   ([`MediaPlayer::set_next`]), GStreamer moves into it by itself, in the
//!   same pipeline, without a gap. The app learns of it afterwards: the
//!   pipeline counts stream starts ([`MediaPlayer::transitions`]), and when
//!   the count is ahead of [`AppModel::gst_transitions_seen`],
//!   [`AppModel::handle_gapless_advance`] moves the queue index, the
//!   now-playing bar and the listen on, writes the start, and stages the
//!   track after. More in [`playback`](crate::guide::playback#gapless).
//! - **Not gapless.** If nothing was staged (the preload failed or came too
//!   late, or the next entry is a video), the stream ends, the tick sees it,
//!   and the next track starts as any track does, with a new pipeline.
//!
//! What "next" means follows [`AppModel::loop_status`] in both: the same
//! track again, the next, the first again at the queue's end, or nothing.
//! The one button that changes it cycles through off, shuffle, repeat all
//! and repeat one ([`Message::CyclePlaybackMode`]).
//!
//! # A stream that expires
//!
//! TIDAL's stream URLs work for an hour
//! ([`STREAM_LIFETIME`](crate::handlers::playback::STREAM_LIFETIME)), and a
//! track paused over lunch outlives its URL. That is not the end of the
//! track, so the queue must not move on.
//!
//! - **On resume.** If the stream is within
//!   [`STREAM_REFRESH_MARGIN`](crate::handlers::playback::STREAM_REFRESH_MARGIN)
//!   of its hour, [`AppModel::handle_toggle_play_pause`] does not resume it.
//! - **In mid-track.** If the pipeline reports an error that is not the end
//!   of the stream, the tick tries the same before giving up on the track.
//!
//! Both call [`AppModel::remint_current_stream`]: resolve the same track
//! again and start the new pipeline at the old position
//! ([`MediaPlayer::new_audio_at`]). It is the same play: no second start
//! written, no second listen. A stream that fails again within
//! [`STREAM_REMINT_COOLDOWN`](crate::handlers::playback::STREAM_REMINT_COOLDOWN)
//! is broken for some other reason and is treated as ended, so a broken
//! track cannot loop.
//!
//! # Seeking, pausing, stopping
//!
//! Each of the three first asks who is playing, in this order: the video
//! window, the inline video pipeline, the audio pipeline.
//!
//! - **Seeking** ([`AppModel::handle_seek_to`]): the slider moves at once,
//!   and the pipeline seeks 50 ms after the slider last moved
//!   ([`AppModel::handle_seek_debounced`]), so a drag is one seek.
//! - **Pausing** ([`AppModel::handle_toggle_play_pause`]) pauses the
//!   pipeline, or tells the video window to, and settles the visualizer.
//! - **Stopping** ([`AppModel::handle_stop_playback`]) ends the listen, to
//!   be reported if it counts, raises the resolve version so that an answer on its way
//!   cannot start anything, closes the video window, drops both pipelines
//!   and clears what the bar shows.
//!
//! The volume is the same for whoever plays
//! ([`AppModel::handle_adjust_volume`]): it is set on each of the three
//! that exists, saved to the settings, and, in the applet, shown for a
//! second as a bar beside the panel button.
//!
//! # Playing a music video
//!
//! A video is a [`Track`] with [`is_video`](Track::is_video) set, in the
//! same queue as tracks. It takes the same path as far as the resolve, then
//! its own.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Inline: VideoUrlReceived
//!     Inline --> PoppedOut: the pop-out button
//!     PoppedOut --> Inline: the button again, or the window closed
//!     Inline --> [*]: the end, a stop, or an audio track next
//!     PoppedOut --> PoppedOut: the next video: play 0 url
//!     PoppedOut --> [*]: the queue's end, a stop, or an audio track next
//! ```
//!
//! - **Inline** ([`AppModel::handle_video_url_received`]): a
//!   [`MediaPlayer`] of the video kind, held in [`AppModel::video_player`].
//!   The now-playing bar gives way to the picture with the controls over
//!   it; the tick runs every 33 ms to show frames, and ends the video as it
//!   does a track. A video is never staged gaplessly.
//! - **Popped out** (applet only, [`AppModel::handle_toggle_video_window`]):
//!   the inline pipeline is dropped and `mare-video-window` is started with
//!   the same URL, the position and the volume
//!   ([`VideoWindowChild::spawn`](crate::playback::VideoWindowChild::spawn)).
//!   From then on the transport controls write commands to its stdin, and
//!   its stdout says where it is ([`AppModel::handle_video_window_event`]):
//!   `position`, `eos`, `closed`.
//! - **Back in** ([`AppModel::resume_inline_video`]): a new inline pipeline
//!   that starts paused, seeks to where the window was, then plays. Until
//!   the seek lands the slider is held at the target
//!   ([`AppModel::video_resume_target`]).
//!
//! The protocol and the companion are in
//! [`playback`](crate::guide::playback#the-video-window).
//!
//! # Searching
//!
//! ```mermaid
//! sequenceDiagram
//!     actor U as User
//!     participant H as handlers
//!     participant D as cache.db
//!     participant T as TIDAL
//!     U->>H: types: SearchQueryChanged, once a key
//!     H->>H: raise the version, timer of 300 ms
//!     H->>H: PerformSearchDebounced(version): the latest?
//!     par
//!         H->>D: read "search:<query>"
//!     and
//!         H->>T: search(query, all five categories, 20 each)
//!     end
//!     T-->>H: SearchComplete: results and totals
//!     U->>H: a category chip: SelectSearchCategory
//!     U->>H: "load more": LoadMoreSearchResults
//!     H->>T: search(query, that category, 50, from the count loaded)
//!     T-->>H: MoreSearchResultsLoaded: appended, if it still fits
//! ```
//!
//! - One request answers all five categories
//!   ([`AppModel::perform_search`]), with
//!   [`SEARCH_LIMIT`](crate::handlers::data::search::SEARCH_LIMIT) of each.
//!   The "Top" view shows the first few of each
//!   ([`SearchCategory::preview_len`]); a chip shows one category in full,
//!   and "load more" fetches
//!   [`SEARCH_PAGE_LIMIT`](crate::handlers::data::search::SEARCH_PAGE_LIMIT)
//!   more of it.
//! - TIDAL says how many matches each category has
//!   ([`SearchResults::totals`]), which is what offers "load more"
//!   ([`SearchResults::has_more`]).
//! - A page is appended in place ([`AppModel::rebuild_search_rows`] with
//!   `new_identity` false), so the list keeps its scroll position; a new
//!   query or category replaces the rows and starts at the top.
//!
//! # Liking and following
//!
//! The heart on a track, the heart on an album and "follow" on an artist
//! work alike ([`AppModel::handle_toggle_favorite`],
//! [`AppModel::handle_toggle_favorite_album`],
//! [`AppModel::handle_toggle_follow_artist`]).
//!
//! 1. The handler looks up whether the id is in the model's set
//!    ([`AppModel::favorite_track_ids`]) and asks TIDAL for the opposite.
//! 2. When TIDAL has answered ([`AppModel::handle_favorite_toggled`]), the
//!    set and the list change: a new favourite goes into the list dated
//!    now, a removed one comes out. The heart changes then, not before: a
//!    refusal leaves it as it was and shows the error.
//! 3. If the list is on show it is put in order again, by the order the
//!    user chose ([`ListSort`](crate::config::ListSort),
//!    [`sort_favorites`](crate::handlers::data::favorites::sort_favorites)).
//!
//! Videos have no heart: asked to make a video a favourite track, TIDAL
//! answers that there is no such track.
//!
//! # Pictures
//!
//! No view loads its pictures. A row asks for its cover when it is drawn
//! without one, and only rows that are drawn ask. It asks once, and again
//! only when some load has ended.
//!
//! ```mermaid
//! flowchart TB
//!     row["A row is drawn"] --> have{"HandleCache has it?"}
//!     have -- "yes" --> draw["Draw the cover"]
//!     have -- "no" --> icon["Draw the placeholder icon"]
//!     icon --> may{"Failed within the minute, or already asked for?"}
//!     may -- "yes" --> wait["Nothing, until a load ends"]
//!     may -- "no" --> ask["get_or_request: try_send the URL"]
//!     ask -- "queue full" --> lost["Dropped. A row still in view asks again when next drawn"]
//!     ask --> msg["LoadImage(url)"]
//!     msg --> dedupe{"Loaded, on its way, or 24 on their way?"}
//!     dedupe -- "yes" --> wait
//!     dedupe -- "no" --> mem{"In memory?"}
//!     mem -- "no" --> disk{"In cache.db?"}
//!     disk -- "no" --> net["Download, https only"]
//!     net --> store["Into memory now, into cache.db in the background"]
//!     mem -- "yes" --> circle
//!     disk -- "yes" --> circle
//!     store --> circle["Decode, scale to 160 px, round off"]
//!     circle --> loaded["ImageLoaded: into HandleCache"]
//!     loaded --> draw
//!     net -- "refused" --> failed["ImageLoadFailed: left alone for a minute"]
//!     circle -- "not a picture" --> failed
//! ```
//!
//! - [`HandleCache::get_or_request`](crate::state::HandleCache::get_or_request)
//!   is called by the row builders while drawing. The channel it sends on
//!   holds [`THUMBNAIL_REQUEST_QUEUE`](crate::app::THUMBNAIL_REQUEST_QUEUE)
//!   URLs and no more: a layout pass can ask for every row of a long list,
//!   and the bound turns that into a window.
//! - **A row asks once.** An ask is a message, and a message makes the view
//!   be built again. A row that asked every time it was built would
//!   therefore have the view built on every frame until its cover arrived,
//!   and a virtual list passes no clicks to its rows between its view being
//!   built and its next draw: the list would be dead to the mouse for as
//!   long as one cover in view was missing. So the cache remembers what was
//!   asked for, and forgets when a load ends
//!   ([`Message::ImageLoaded`], [`Message::ImageLoadFailed`]), which is when
//!   an ask that was turned away can be taken.
//! - **A cover that cannot be had is left alone** for
//!   [`IMAGE_RETRY_AFTER`](crate::state::IMAGE_RETRY_AFTER)
//!   ([`HandleCache::note_failed`](crate::state::HandleCache::note_failed)):
//!   TIDAL refuses some (403), and asking again at once would only be
//!   refused again.
//! - [`AppModel::handle_load_image`] lets
//!   [`MAX_IMAGE_LOADS_IN_FLIGHT`](crate::handlers::misc::MAX_IMAGE_LOADS_IN_FLIGHT)
//!   loads run at once.
//! - [`ImageCache::get_or_load`](crate::image_cache::ImageCache::get_or_load)
//!   is the three tiers, and
//!   [`make_circular`](crate::image_cache::make_circular) the decoding, both
//!   off the UI thread.
//! - Decoded handles are kept for the
//!   [`HandleCache`](crate::state::HandleCache)'s 1024 most recently drawn.
//!   A handle that is drawn is touched, so what is on screen is never the
//!   one evicted.
//!
//! A playlist the user made has no cover of its own: its picture is a 2×2
//! grid of its first tracks' covers, made once and kept in the database
//! ([`AppModel::handle_generate_playlist_thumbnails`],
//! [`make_grid_thumbnail`](crate::image_cache::make_grid_thumbnail)). A
//! favourite playlist is someone else's and keeps the cover it came with.
//!
//! # Lyrics
//!
//! - **Whether there are any.** When a track starts,
//!   [`AppModel::refresh_now_playing_lyrics`] looks in the cache, then asks
//!   TIDAL, and keeps the answer either way, "none" included. The lyrics
//!   button in the now-playing bar shows only once the answer is yes.
//! - **Showing them** ([`AppModel::handle_show_lyrics`]): the cached answer
//!   and a fresh one, as for [any view](#opening-a-view).
//! - **Following along.** Synced lyrics are LRC lines
//!   ([`parse_lrc`](crate::tidal::models::parse_lrc)). While the lyrics view
//!   shows the track that is playing, each tick finds the line for the
//!   position ([`TrackLyrics::line_index_at`](crate::tidal::models::TrackLyrics::line_index_at))
//!   and the view draws that line larger.
//!
//! # Counting a play
//!
//! TIDAL learns of a listen only if the player says so. Maré says so when a
//! listen is over and was long enough to count.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Open: a track starts: open_play_session
//!     Open --> Open: each tick: observe_position
//!     Open --> Counted: over, and 30 s or half of it was heard
//!     Open --> Dropped: over, and less was heard
//!     Counted --> [*]: queued on tidlers' reporter
//!     Dropped --> [*]
//! ```
//!
//! - [`AppModel::open_play_session`] closes the listen before it, then opens
//!   one for the new track: what tier was asked for, and the source, which
//!   is the album, playlist or mix the queue came from, or the track itself
//!   when it came from nowhere TIDAL knows (the favourites, the history,
//!   the stats).
//! - [`AppModel::finalize_and_report_play_session`] ends the listen there
//!   and then, decides whether it counts
//!   ([`InProgressPlay::meets_threshold`](crate::tidal::play_reporter::InProgressPlay::meets_threshold)),
//!   and returns a task that queues it ([`TidalAppClient::report_play`]).
//!   It is a task because queuing needs the client, which a request may be
//!   using; the stop or the next track does not wait. Sending is tidlers',
//!   in the background.
//! - Why the source matters, and what TIDAL does with it, is in
//!   [`tidal`](crate::guide::tidal#what-is-reported-back).
//!
//! What is kept here is separate and local ([`AppModel::log_play_start`]):
//! every track or video that starts is written to the database, at once,
//! however briefly it plays. A music video opens no listen: only tracks
//! are reported.
//!
//! A start is written at two moments. First with what is known as it
//! starts: the time and the time zone, the source of the queue if that
//! is a container (the same source the listen is reported with, kept under
//! names of the database's own,
//! [`PlaybackSourceKind::log_name`](crate::tidal::models::PlaybackSourceKind::log_name)),
//! the quality TIDAL served, and whether the listener chose this very
//! track or the queue brought it ([`AppModel::picked_track_id`]). Then the
//! end of the listen, counted or not, writes how long it lasted
//! ([`AppModel::finish_logged_play`]). A start with no listen to end it
//! keeps no length: a video, or a track that was playing when the player
//! quit.
//!
//! The history is of plays, and a start is one by the rule that decides
//! what TIDAL is told: thirty seconds or half the track
//! ([`InProgressPlay::meets_threshold`](crate::tidal::play_reporter::InProgressPlay::meets_threshold)).
//! So a track is put in the history when its listen comes to that mark,
//! while it still plays, or as the listen ends
//! ([`AppModel::count_listen_in_history`]); one skipped before it is not
//! put there, though its start stays in the database. A video, which
//! nothing times, goes in as it starts. The model keeps the list
//! ([`PlayHistory::record`](crate::tidal::play_history::PlayHistory::record))
//! and reads it from the database when that opens, by the same rule said
//! in SQL ([`Db::get_history`](crate::cache::Db::get_history)).
//!
//! # A media key
//!
//! ```mermaid
//! sequenceDiagram
//!     participant K as a media key, playerctl
//!     participant S as the MPRIS service
//!     participant H as handlers
//!     K->>S: org.mpris.MediaPlayer2.Player.Next
//!     S->>H: MprisCommand::Next, over a channel
//!     H->>H: handle_mpris_command: the same NextTrack a click sends
//!     H->>S: update_mpris_state: status, metadata, what can be done
//!     S-->>K: PropertiesChanged
//! ```
//!
//! [`AppModel::handle_mpris_command`] turns every MPRIS call into the
//! message the UI would send, so a key and a click cannot behave
//! differently. The other direction is [`AppModel::update_mpris_state`],
//! called wherever what MPRIS shows has changed: the whole state, the queue
//! as a track list included, from which the service works out what changed.
//! `OpenUri` takes `tidal://` and `https://tidal.com/` links to a track, an
//! album, a playlist, an artist or a mix
//! ([`AppModel::handle_mpris_open_uri`]).
//!
//! # Signing out
//!
//! [`AppModel::handle_logout`] forgets who was signed in, drops the
//! client's session, deletes it from the keyring
//! ([`TidalAppClient::logout`]), and starts a new sign-in. What
//! is known of which tracks have no radio is forgotten, and a radio on its
//! way is disowned. The library in the model and the cache database are
//! left as they are; the next account's loads replace them.

#[allow(unused_imports)] // For the links above.
use crate::{
    messages::Message,
    playback::MediaPlayer,
    state::AppModel,
    tidal::{
        auth::AuthManager,
        client::{PlaybackFailure, TidalAppClient},
        models::{PlaybackSource, SearchCategory, SearchResults, Track},
        player::PlaybackState,
    },
};
