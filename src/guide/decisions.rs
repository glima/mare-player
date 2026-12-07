// SPDX-License-Identifier: GPL-3.0-only

//! What was decided and why, the rules the code keeps to, and what is not
//! there. Documentation only.
//!
//! A rule is here because breaking it once caused something that took time
//! to find, or because the code only makes sense with it in mind. Each says
//! where it is held, so a change that needs to break one can find every
//! place that relies on it. The measurements behind them are in the code
//! and the commit messages they came with.
//!
//! 1. [The rules, at a glance](#the-rules-at-a-glance)
//! 2. [One place changes the model](#one-place-changes-the-model)
//! 3. [The cache first, TIDAL after](#the-cache-first-tidal-after)
//! 4. [The database can be lost, and has no migrations](#the-database-can-be-lost-and-has-no-migrations)
//! 5. [Music is not written to disk](#music-is-not-written-to-disk)
//! 6. [The session is in the keyring, and in no log](#the-session-is-in-the-keyring-and-in-no-log)
//! 7. [An answer is judged against what is wanted now](#an-answer-is-judged-against-what-is-wanted-now)
//! 8. [A list builds the rows in view](#a-list-builds-the-rows-in-view)
//! 9. [One engine for tracks and videos](#one-engine-for-tracks-and-videos)
//! 10. [What is shown is what was served](#what-is-shown-is-what-was-served)
//! 11. [Only "unavailable" skips a track](#only-unavailable-skips-a-track)
//! 12. [The applet draws on the CPU](#the-applet-draws-on-the-cpu)
//! 13. [The video window is another program](#the-video-window-is-another-program)
//! 14. [It signs in as TIDAL's phone app](#it-signs-in-as-tidals-phone-app)
//! 15. [Production code does not panic](#production-code-does-not-panic)
//! 16. [What may be linked](#what-may-be-linked)
//! 17. [Workarounds, and what would let them go](#workarounds-and-what-would-let-them-go)
//! 18. [How the code is written](#how-the-code-is-written)
//! 19. [What is not there](#what-is-not-there)
//!
//! # The rules, at a glance
//!
//! ```mermaid
//! mindmap
//!   root((The rules))
//!     The loop
//!       Views read and handlers change
//!       A handler does not wait
//!       The UI thread never locks the client
//!       A late answer is dropped
//!     What is kept
//!       The cache first and TIDAL after
//!       The database can be lost and is never migrated
//!       No music on disk
//!     What is told
//!       The session in the keyring only
//!       No token in a log
//!       Pictures over https only
//!     What plays
//!       One engine for tracks and videos
//!       The badge shows what was served
//!       Only unavailable skips a track
//!     How it is built
//!       No panic in src
//!       Every item documented
//!       Every string in every language
//!       Dependencies compatible with GPL 3.0
//! ```
//!
//! | Rule | Held by |
//! |---|---|
//! | Views read the model; only handlers change it | `view` takes `&self`; [`crate::views`] imports nothing from [`crate::handlers`] |
//! | A handler does not wait | It returns a `Task`; the result is a [`Message`] |
//! | The UI thread never takes the client's lock | A view reads the model ([`AppModel::user_profile`]); a handler returns a task ([`AppModel::finalize_and_report_play_session`]) |
//! | A view paints from the cache, then from TIDAL | [`AppModel::read_view_cache`], [`cache_put`](crate::handlers::view_cache::cache_put) |
//! | The database can be thrown away, and a changed schema starts it afresh | [`schema_version`](crate::cache::schema_version), [`Db::init_schema`](crate::cache::Db::init_schema) |
//! | No music on disk | [`PlaybackUrl::as_url`] |
//! | The session is in the keyring only; no token in a log | [`AuthManager`](crate::tidal::auth::AuthManager); `Display` for [`PlaybackUrl`]; [`TidalAppClient::request_error`] |
//! | Pictures over `https://` only | [`ImageCache::is_fetchable`](crate::image_cache::ImageCache::is_fetchable) |
//! | A late answer is dropped | The `*_version` counters, [`AppModel::is_stale_resolution`] |
//! | Only rows in view are built, and only they ask for covers | [`FixedHeightList`](crate::views::components::FixedHeightList), [`HandleCache::get_or_request`](crate::state::HandleCache::get_or_request) |
//! | The badge shows what TIDAL served | [`StreamQuality`](crate::tidal::models::StreamQuality) |
//! | Only an explicit "unavailable" moves the queue on | [`classify_playback_error`](crate::tidal::client::classify_playback_error), [`AppModel::handle_playback_failure`] |
//! | No `unwrap`, `expect`, `panic!` or indexing in `src/` | `[lints.clippy]` in `Cargo.toml`, denied |
//! | Every string in every language | `just i18n-check` |
//! | Every item has a doc comment, private ones included | `missing_docs` and `clippy::missing_docs_in_private_items`, in both crates' `Cargo.toml` |
//! | Dependencies are GPL-3.0-compatible | `deny.toml`, `cargo deny` |
//!
//! # One place changes the model
//!
//! Everything that happens is a [`Message`], and every message passes
//! through `update` in [`crate::app`]. So there is one place to log what
//! the player did, one place to look when the model is wrong, and the
//! views can be read as pure functions of the model.
//!
//! The cost is that `AppModel` is large and flat, and that state a widget
//! could keep to itself sometimes has to go through a message. Where that
//! would mean a message per frame, the widget keeps its own: the
//! visualizer animates without the loop
//! ([`crate::views::visualizer`]), and a video's frames are read from a
//! shared slot while drawing.
//!
//! # The cache first, TIDAL after
//!
//! A view that shows what it showed last time, at once, and corrects itself
//! a moment later is better than a spinner, almost always: a library barely
//! changes between two openings of the popup. So every view is filled
//! twice, by the same message, from the cache and from TIDAL
//! ([`flows`](crate::guide::flows#opening-a-view)).
//!
//! Two things keep this honest:
//!
//! - **The cache never answers instead of TIDAL.** It answers *before*.
//!   There is no expiry to tune and no stale view that stays stale: every
//!   read comes with a request. (The one exception is whether a track has
//!   lyrics, which does not change and is asked once.)
//! - **The cache is written only with what TIDAL said**, by the task that
//!   asked, so a view painted from the cache does not write the cache.
//!
//! # The database can be lost, and has no migrations
//!
//! ```mermaid
//! flowchart LR
//!     subgraph gone["Gone for good if the database is"]
//!         plays[("track, play")]
//!     end
//!     subgraph back["Comes back by itself"]
//!         views[("view_cache")]
//!         images[("image")]
//!     end
//!     subgraph again["Asked of the user again"]
//!         session[("The session, in the keyring")]
//!         config[("The settings")]
//!     end
//!     tidal(["TIDAL"]) --> views
//!     tidal --> images
//!     user(["The user"]) --> session
//!     user --> config
//!     played(["What was played here"]) --> plays
//! ```
//!
//! The database is one file with one rule: it holds the schema this
//! version of the player makes, or it is emptied and made anew. There are
//! no migrations. The schema is a list of statements
//! ([`crate::cache`]), a database is stamped with a number made from them
//! ([`schema_version`](crate::cache::schema_version)), and one with another
//! stamp has every table dropped at the next start
//! ([`Db::init_schema`](crate::cache::Db::init_schema)). Nothing has to be
//! remembered when the schema changes, and a database that cannot be opened
//! costs a slower start. That also takes the risk out of building on a
//! young database engine.
//!
//! What it costs is the plays. The views and the covers come back from
//! TIDAL by themselves, but TIDAL has nothing to give the history and the
//! stats back from, so a change to the schema ends them and they begin
//! again. This was chosen over keeping them: a migration is code that runs
//! once, on data no test has. So the schema is changed seldom, and several
//! things at once when it is.
//!
//! Because every operation shares one connection
//! ([`Db`](crate::cache::Db)), each stays cheap: the size of a table is
//! counted once per session and kept in memory
//! ([`Db::enforce_budget`](crate::cache::Db::enforce_budget)), since
//! summing it on every cover written held up the read that the next view
//! was waiting on.
//!
//! # Music is not written to disk
//!
//! A stream goes from TIDAL to the speakers. A lossless track's manifest is
//! handed to GStreamer inside the URI itself, not as a file, and neither
//! audio nor video is saved. There is nothing to clean up, nothing to
//! leak, and no offline listening.
//!
//! # The session is in the keyring, and in no log
//!
//! The session is all it takes to be the user at TIDAL. It is stored by
//! the desktop's secret service and nowhere else: not in the config, not
//! in the cache database.
//!
//! The log is read by other people, in bug reports. So what is logged is
//! chosen, not derived: a stream URL prints without its query string, a
//! manifest as its size, and a failed request as its status, never as its
//! URL or its body ([`TidalAppClient::request_error`],
//! [`classify_playback_error`](crate::tidal::client::classify_playback_error)).
//! `update` logs the messages it handles, and the ones that carry a stream
//! are the ones it does not log with `Debug`.
//!
//! # An answer is judged against what is wanted now
//!
//! Requests do not finish in the order they were made. Any handler that
//! takes an answer without checking whether it is still wanted will, one
//! day, play a track the user skipped past or fill a view with another
//! view's rows. The pattern is always the same: a counter in the model,
//! raised when the wish changes, carried by the request, compared on
//! arrival ([`architecture`](crate::guide::architecture#answers-that-come-too-late)).
//! A new kind of request that can be overtaken needs one.
//!
//! # A list builds the rows in view
//!
//! A play history holds thousands of tracks, and a row costs a layout and a
//! cover. Three things keep a long list as cheap as a short one:
//!
//! - **Virtual lists.** Every list of any length builds only the rows on
//!   screen. Track rows are all the same height, so their list need not
//!   measure them: [`FixedHeightList`](crate::views::components::FixedHeightList)
//!   exists because iced's list measures every row before drawing any,
//!   which took about three seconds on a history of 5,910 tracks.
//! - **Covers are asked for by drawing.** No view loads its covers. A row
//!   drawn without one asks, through a queue that holds a screen or two of
//!   requests and drops the rest
//!   ([`flows`](crate::guide::flows#pictures)).
//! - **Covers are kept small.** A cover is decoded once, to
//!   [`IMAGE_RENDER_MAX_PX`](crate::image_cache::IMAGE_RENDER_MAX_PX), and
//!   the decoded ones are bounded in number.
//!
//! # One engine for tracks and videos
//!
//! A video is played by the same [`MediaPlayer`](crate::playback::MediaPlayer)
//! as a track, with a video sink added. Volume, normalisation, seeking,
//! pausing, the position and the visualizer exist once. What differs is in
//! the handlers, which keep the two pipelines in separate fields because
//! what follows from each differs (gapless and reporting for tracks, the
//! picture and its window for videos).
//!
//! # What is shown is what was served
//!
//! Three things claim to know a track's quality: the setting, the
//! catalogue's tags and the subscription. None of them says what is coming
//! out of the speakers, because TIDAL answers a request it will not meet
//! with a lower tier and no error. Only the playback answer says, so only
//! it feeds the badge. The same reasoning is why the tier is asked for by
//! the name TIDAL uses now and not by the one the library offers
//! ([`tidal`](crate::guide::tidal#what-quality-is-asked-for-and-what-is-served)).
//!
//! # Only "unavailable" skips a track
//!
//! When a track cannot be played, the queue could move on, or stop. Moving
//! on is right for a track TIDAL no longer has, and wrong for everything
//! else: with a lapsed session or no network, every track fails, and a
//! player that skips on failure runs through the queue in seconds, asking
//! TIDAL for a stream each time. So the queue moves on only when TIDAL
//! says, in so many words, that the item is not available, and even then
//! does not wrap around the queue's end.
//!
//! # The applet draws on the CPU
//!
//! The standalone build draws with wgpu; the applet does not have the
//! feature at all. On a panel's layer-shell surface wgpu could not get the
//! GPU and fell back to software OpenGL, at a cost measured in dozens of
//! threads and hundreds of megabytes, for lists, covers and a few bars.
//! iced's CPU renderer, which the stock COSMIC applets use, draws the same
//! content for far less. The reasoning is beside the `wgpu` feature in
//! `Cargo.toml`. The applet is also the smaller for it, by some 6 MiB
//! ([`architecture`](crate::guide::architecture#what-the-program-weighs)).
//!
//! It has a consequence for the tests: the ones that lay out real widgets
//! need a renderer, and run only in the build whose renderer is the CPU
//! one ([`testing`](crate::guide::testing#the-two-builds)).
//!
//! # The video window is another program
//!
//! An applet cannot own an ordinary window, so the popped-out video is a
//! second process ([`playback`](crate::guide::playback#the-video-window)).
//! It was made as small as it could be: a GStreamer pipeline, a pipe in
//! each direction, and lines of text. It links no UI toolkit and knows
//! nothing of TIDAL, so it cannot disagree with the applet about the
//! account, the queue or the session; all it is told is a URL to play.
//!
//! # It signs in as TIDAL's phone app
//!
//! The quality a session may stream is a property of the client it signed
//! in with, and only the client of TIDAL's phone app, which signs in with
//! PKCE, is given hi-res. So Maré signs in that way, although it means a
//! browser, a redirect and a registered URL scheme, where the device-code
//! flow needed none of them
//! ([`tidal`](crate::guide::tidal#the-client-it-signs-in-as)).
//!
//! # Production code does not panic
//!
//! A panic in an applet takes the button out of the panel. So `src/` is
//! compiled with `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`
//! and `manual_assert` denied: a missing value is handled where it is
//! found, and an index is a `get`. Tests may allow them back, file by file.
//! An exception in `src/` wants a comment saying why it cannot fail.
//!
//! A dependency can still panic, and one does
//! ([Workarounds](#workarounds-and-what-would-let-them-go)).
//!
//! # What may be linked
//!
//! The project is GPL-3.0-only, and what a release binary links must be
//! compatible with that. `just check` runs `cargo deny` against the list
//! in `deny.toml`, so a dependency that brings in something else fails the
//! build when it is added, not when someone notices. An exception is
//! scoped and explained there (the profiler's flame graph crate, which is
//! compiled into debug builds only).
//!
//! GStreamer is used through its Rust bindings, with its plugins loaded
//! from the system at run time, so none of them is linked.
//!
//! A new dependency also wants a reason in its commit: what it does that
//! the standard library or a crate already here does not.
//!
//! # Workarounds, and what would let them go
//!
//! Each of these is odd on its face and right in its place. Each says, where
//! it is, what it works around.
//!
//! | What | Works around | Can go when |
//! |---|---|---|
//! | [`AppModel::list_reports_scroll`]: a popup's list reports no scrolling until the popup is configured | libcosmic's CPU renderer panics when a popup is redrawn before its first configure (pop-os/libcosmic#1491) | A libcosmic with a fix is in use |
//! | [`WheelVolume`](crate::state::WheelVolume): the duplicate of each wheel event is discarded | libcosmic's iced publishes one wheel notch over a `mouse_area` twice | One notch arrives once |
//! | [`AppModel::rebuild_virtual_list_for`]: a view's rows are made anew on the way back | iced's virtual list keeps its rows' state across views of different row kinds, and panics on the mismatch | The list's state follows its content |
//! | [`AudioQuality::tidlers_quality`](crate::config::AudioQuality::tidlers_quality): hi-res is asked for as tidlers' `HiResLossless` | tidlers' `HiRes` names a tier TIDAL retired | Never, likely: the two are different tiers |
//! | [`perceptual_to_gst_volume`](crate::playback::perceptual_to_gst_volume): the volume is cubed | The sound servers show playbin's linear gain on a cubic scale | Never: it is a conversion, not a bug |
//! | [`TidalAppClient::add_to_playlist`]: the playlist is read before it is added to | tidlers cannot ask TIDAL to skip duplicates | tidlers can |
//!
//! # How the code is written
//!
//! - **Names say what a function is for.** `view_*` draws, `handle_*`
//!   answers a message, `load_*` starts a request and returns its task,
//!   `rebuild_*` makes a view's rows again from the model.
//! - **Everything is documented**: every module, type, field, variant,
//!   function and constant, private ones included, says what it is for.
//!   Test code is the exception.
//! - **A comment says why**, and where a number was measured, what was
//!   measured. "Debounce 150 ms" is a guess; "TIDAL takes 180 to 400 ms to
//!   answer, so 150 disappears under it" can be checked.
//! - **Commits are Conventional Commits**, checked, and their bodies carry
//!   the evidence: what the behaviour was, what it is now, how it is known.
//! - **A test is named for what it holds**, and a fix comes with the test
//!   that would have caught it ([`testing`](crate::guide::testing)).
//! - **Both builds are kept working.** What only one has is marked with
//!   `cfg`, and `just test-matrix` runs the tests of each.
//!
//! # What is not there
//!
//! Known gaps, so that nobody looks for them or assumes them.
//!
//! - **Offline listening.** Nothing is downloaded to be played later.
//! - **A view of the queue.** The queue is whatever list was played from.
//!   MPRIS clients can see it and jump within it, but not edit it, and the
//!   player has no view that shows it.
//! - **Editing a playlist** beyond making one, adding to one and deleting
//!   one: no reordering, no removing an entry.
//! - **For videos:** no heart, no radio, no gapless, and no report to
//!   TIDAL that one was watched. The window that pops out exists in the
//!   applet only.
//! - **Playback speed.** MPRIS reports a rate of 1 and ignores a change.
//! - **Quitting over MPRIS.** `Quit` stops playback; the applet lives as
//!   long as the panel does.
//! - **A clean slate on signing out.** The library in memory and the cache
//!   database are left as they are, to be replaced by the next account's.
//! - **A second instance with a cache.** The database belongs to one
//!   process; the second of two runs without it and says so.

#[allow(unused_imports)] // For the links above.
use crate::{
    messages::Message,
    state::AppModel,
    tidal::client::{PlaybackUrl, TidalAppClient},
};
