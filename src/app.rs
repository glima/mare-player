// SPDX-License-Identifier: GPL-3.0-only

//! COSMIC application implementation for Maré Player.
//!
//! This module wires up the [`cosmic::Application`] trait — defining the
//! init, update, view, and subscription lifecycle — and re-exports the
//! core types ([`AppModel`], [`Message`], [`ViewState`]) that the rest
//! of the crate depends on.

use crate::config::Config;
use crate::image_cache::ImageCache;
#[cfg(not(feature = "panel-applet"))]
use crate::menu;
use crate::tidal::{client::TidalAppClient, player::PlaybackState};
use crate::views::visualizer::VisualizerState;
use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::iced::keyboard::Key;
use cosmic::iced::window::Id;
use cosmic::iced::{Subscription, time};
use cosmic::prelude::*;
use futures_util::SinkExt;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::Mutex;

// Re-export types from state and messages modules
pub use crate::messages::Message;
pub use crate::state::{AppModel, ViewState};

/// How many thumbnail requests may be waiting to be dispatched at once.
/// Roughly two screenfuls of rows.
pub(crate) const THUMBNAIL_REQUEST_QUEUE: usize = 24;

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;

    type Flags = ();

    type Message = Message;

    /// Unique identifier in RDNN (reverse domain name notation) format.
    #[cfg(feature = "panel-applet")]
    const APP_ID: &'static str = "io.github.glima.CosmicExtAppletMare";
    #[cfg(not(feature = "panel-applet"))]
    const APP_ID: &'static str = "io.github.mare-player";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    /// Initializes the application with any given flags and startup commands.
    fn init(
        // `core` is only mutated in standalone mode (`core.set_header_title`);
        // in panel-applet mode the binding is never written.
        #[allow(unused_mut)] mut core: cosmic::Core,
        _flags: Self::Flags,
    ) -> (Self, Task<cosmic::Action<Self::Message>>) {
        // In standalone mode, set the CSD header bar title early on core.
        #[cfg(not(feature = "panel-applet"))]
        core.set_header_title("Maré Player".to_string());

        let config = cosmic_config::Config::new(crate::config::SETTINGS_ID, Config::VERSION)
            .map(|context| match Config::get_entry(&context) {
                Ok(config) => config,
                Err((_errors, config)) => config,
            })
            .unwrap_or_default();

        // Apply the persisted console log level to the live subscriber, unless
        // RUST_LOG is set (in which case the environment keeps precedence, as
        // it does at startup in `main`).
        if std::env::var_os("RUST_LOG").is_none() {
            crate::logging::set_console_level(config.log_level);
        }

        // Initialize the spectrum analyzer that the now-playing visualizer
        // reads. The playback pipeline's PCM tap feeds it; created at 44.1 kHz
        // with one band per visualizer bar (no oversampling).
        let mut visualizer_state = VisualizerState::new();
        visualizer_state.set_analyzer(crate::audio::spectrum::SharedSpectrumAnalyzer::with_bands(44100, 12));

        let image_cache_max_mb = config.image_cache_max_mb;
        let saved_volume = config.volume_level.clamp(0.0, 1.0);

        // The TidalAppClient is built up-front and shared via an Arc. Play
        // history is loaded from the
        // cache database asynchronously once it opens (see
        // `Message::CacheDbReady`); it starts empty here.
        let client = TidalAppClient::new();
        let play_history = crate::tidal::play_history::PlayHistory::new();

        // Channel for events streamed back from the popped-out video child
        // process (`mare-video-window`); drained by a subscription.
        let (video_window_tx, video_window_rx) = tokio::sync::mpsc::unbounded_channel::<String>();

        // `app` is only mutated in standalone mode (`app.set_window_title`);
        // in panel-applet mode the binding is never written.
        #[allow(unused_mut)]
        let mut app = AppModel {
            core,
            config,
            popup: None,
            configured_popup: None,
            tidal_client: Arc::new(Mutex::new(client)),
            user_profile: None,
            play_history,
            listening_stats: None,
            track_genres: Default::default(),
            track_genres_loading: false,
            stats_list_notes: None,
            picked_track_id: None,
            track_list_arc: Arc::from([]),
            history_filter_visible: false,
            history_filter_query: String::new(),
            favorite_tracks_filter_visible: false,
            favorite_tracks_filter_query: String::new(),
            view_state: ViewState::Loading,
            login_request: None,
            login_redirect_url: String::new(),
            login_uri_rx: None,
            search_query: String::new(),
            search_results: None,
            search_category: None,
            search_rows: cosmic::iced::widget::list::Content::default(),
            search_rows_revision: 0,
            search_loading_more: false,
            search_tracks_arc: Arc::from([]),
            search_videos_arc: Arc::from([]),
            user_playlists: Vec::new(),
            playlist_thumbnails: HashMap::new(),
            user_albums: Vec::new(),
            albums_content: cosmic::iced::widget::list::Content::default(),
            user_favorite_tracks: Vec::new(),
            user_mixes: Vec::new(),
            mixes_content: cosmic::iced::widget::list::Content::default(),
            user_followed_artists: Vec::new(),
            profiles_content: cosmic::iced::widget::list::Content::default(),
            feed_activities: Vec::new(),
            feed_content: cosmic::iced::widget::list::Content::default(),
            artist_rows: cosmic::iced::widget::list::Content::default(),
            explore_page: None,
            explore_rows: cosmic::iced::widget::list::Content::default(),
            explore_rows_revision: 0,
            explore_loading: false,
            explore_stack: Vec::new(),
            selected_mix_tracks: Vec::new(),
            selected_mix_name: None,
            selected_mix_id: None,
            selected_radio_tracks: Vec::new(),
            selected_radio_source_track: None,
            selected_radio_mix_id: None,
            unavailable_radio_tracks: Arc::default(),
            track_radio_loading: false,
            track_radio_request_version: 0,
            selected_lyrics_track: None,
            selected_track_lyrics: None,
            current_lyric_index: None,
            now_playing_lyrics: None,
            now_playing_quality: None,
            next_stream_quality: None,
            selected_credits_track: None,
            selected_track_credits: None,
            selected_detail_track: None,
            track_detail_artist_albums: Vec::new(),
            track_detail_related_artists: Vec::new(),
            track_detail_related_albums: Vec::new(),
            track_detail_rows: cosmic::iced::widget::list::Content::default(),
            selected_playlist_tracks: Vec::new(),
            selected_album_tracks: Vec::new(),
            selected_playlist_name: None,
            selected_playlist_uuid: None,
            selected_album: None,
            selected_artist: None,
            selected_artist_top_tracks: Vec::new(),
            selected_artist_albums: Vec::new(),
            selected_artist_videos: Vec::new(),
            favorite_album_ids: HashSet::new(),
            followed_artist_ids: HashSet::new(),
            nav_stack: Vec::new(),
            list_offset: 0.0,
            add_to_playlist: None,
            confirm_delete_playlist: None,
            is_loading: true,
            error_message: None,
            note: None,
            available_update: None,
            update_check_started: false,
            session_restore_attempted: false,
            video_player: None,
            video_window: None,
            current_video_url: None,
            video_window_rx: Some(Arc::new(Mutex::new(video_window_rx))),
            video_window_tx,
            media_player: None,
            gst_transitions_seen: 0,
            video_controls_shown_at: None,
            video_resume_target: None,
            stream_minted_at: None,
            stream_reminted_at: None,
            audio_resume_target: None,
            playback_state: PlaybackState::Stopped,
            now_playing: None,
            playback_position: 0.0,
            playback_queue: Vec::new(),
            playback_queue_index: 0,
            shuffle_enabled: false,
            loop_status: crate::tidal::mpris::LoopStatus::None,
            playback_source: None,
            image_cache: ImageCache::new(image_cache_max_mb),
            cache_db: None,
            loaded_images: crate::state::HandleCache::new(1024),
            pending_image_loads: HashSet::new(),
            thumbnail_request_rx: None,
            favorite_track_ids: HashSet::new(),
            mpris_handle: None,
            mpris_command_rx: None,
            search_debounce_version: 0,
            visualizer_state,
            pending_seek: None,
            seek_debounce_version: 0,
            playback_resolve_version: 0,
            volume_level: saved_volume,
            wheel_volume: crate::state::WheelVolume::default(),
            show_volume_bar: false,
            volume_bar_shown_at: None,
            #[cfg(not(feature = "panel-applet"))]
            show_volume_popup: false,
            window_width: 0.0,
            play_reporter: tidlers::client::api::events::PlaybackReporter::spawn(
                tidlers::client::models::events::EventClient::tidal_android(),
            ),
            current_play: None,
            #[cfg(not(feature = "panel-applet"))]
            menu_key_binds: HashMap::new(),
        };

        // Wire up the lazy thumbnail-request channel: renderers ping the
        // sender on cache miss (via `HandleCache::get_or_request`), and a
        // subscription drains the receiver, dispatching `LoadImage` per URL.
        // Bounded on purpose. A layout pass measures every row in a list, not
        // just the visible ones, so this channel's producer is unbounded by
        // design; the bound turns that into a window. A dropped request costs
        // nothing: a row that is actually visible is rebuilt on the next frame
        // and asks again.
        let (thumb_tx, thumb_rx) = tokio::sync::mpsc::channel::<String>(THUMBNAIL_REQUEST_QUEUE);
        app.loaded_images.set_request_tx(thumb_tx);
        app.thumbnail_request_rx = Some(Arc::new(Mutex::new(thumb_rx)));

        // In standalone mode, set the Wayland/compositor window title so the
        // SSD header bar displays "Maré Player".
        #[cfg(not(feature = "panel-applet"))]
        let title_task: Task<cosmic::Action<Self::Message>> = {
            let main_id = app.core().main_window_id();
            tracing::info!("Standalone title setup: main_window_id = {:?}", main_id);
            if let Some(id) = main_id {
                app.set_window_title("Maré Player".to_string(), id)
            } else {
                tracing::warn!("main_window_id() returned None — cannot set window title during init");
                Task::none()
            }
        };
        #[cfg(feature = "panel-applet")]
        let title_task: Task<cosmic::Action<Self::Message>> = Task::none();

        // Start the sign-in callback service, so a browser that opens
        // `tidal://login/auth?code=…` can hand the code to us directly.
        let login_uri_task = Task::perform(
            async { crate::tidal::login_uri::start_login_uri_service().await.map(|rx| Arc::new(Mutex::new(rx))) },
            |result| cosmic::Action::App(Message::LoginUriServiceStarted(result)),
        );

        // Start MPRIS service
        let mpris_task = Task::perform(
            async { crate::tidal::mpris::start_mpris_service().await.map(|(handle, rx)| (handle, Arc::new(Mutex::new(rx)))) },
            |result| match result {
                Ok((handle, rx)) => cosmic::Action::App(Message::MprisServiceStarted(Ok((handle, rx)))),
                Err(e) => cosmic::Action::App(Message::MprisServiceStarted(Err(e))),
            },
        );

        // Open the embedded cache database (turso) off the main thread. On
        // success the handle is delivered via `CacheDbReady` and wired into the
        // image cache + view cache; on failure the error is surfaced as a
        // banner (most often a stale second instance holding turso's exclusive
        // file lock) and caching stays disabled for the session.
        let cache_db_task = Task::perform(
            async {
                let path = crate::config::UserDir::Cache
                    .on_the_desktop()
                    .unwrap_or_else(|| std::path::PathBuf::from("."))
                    .join(crate::config::DATA_NAME)
                    .join("cache.db");
                if let Some(parent) = path.parent() {
                    let _ = tokio::fs::create_dir_all(parent).await;
                }
                match crate::cache::Db::open(&path).await {
                    Ok(db) => Ok(db),
                    Err(e) => {
                        tracing::warn!("cache db open failed; caching disabled: {e}");
                        Err(e.to_string())
                    }
                }
            },
            |result| cosmic::Action::App(Message::CacheDbReady(result)),
        );

        // Once per run, unless turned off: is there a newer release?
        let update_task = if app.config.check_for_updates { app.start_update_check() } else { Task::none() };

        (app, Task::batch([mpris_task, login_uri_task, title_task, cache_db_task, update_task]))
    }

    /// Track the current window size so views can scale text limits, etc.
    fn on_window_resize(&mut self, _id: Id, width: f32, _height: f32) {
        self.window_width = width;
    }

    #[cfg(feature = "panel-applet")]
    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    /// Place the responsive menu bar (Navigate, Playback, Account) on the
    /// left side of the CSD header bar in standalone mode.
    ///
    /// In panel-applet mode there is no header bar, so this returns nothing.
    fn header_start(&self) -> Vec<Element<'_, Self::Message>> {
        #[cfg(not(feature = "panel-applet"))]
        {
            vec![menu::menu_bar(self.core(), self, &self.menu_key_binds)]
        }
        #[cfg(feature = "panel-applet")]
        {
            vec![]
        }
    }

    /// Place a search button on the right side of the CSD header bar in
    /// standalone mode.
    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        #[cfg(not(feature = "panel-applet"))]
        {
            vec![
                cosmic::widget::button::icon(cosmic::widget::icon::from_name("system-search-symbolic"))
                    .on_press(Message::ShowSearch)
                    .padding(8)
                    .into(),
            ]
        }
        #[cfg(feature = "panel-applet")]
        {
            vec![]
        }
    }

    /// Describes the interface based on the current state of the application model.
    ///
    /// In **panel-applet** mode this renders the small panel button (delegating
    /// to [`AppModel::view_panel`]).  In **standalone** mode the full content
    /// view is shown directly inside the application window.
    fn view(&self) -> Element<'_, Self::Message> {
        #[cfg(feature = "panel-applet")]
        {
            self.view_panel()
        }
        #[cfg(not(feature = "panel-applet"))]
        {
            self.view_standalone()
        }
    }

    /// The applet's popup window will be drawn using this view method.
    /// Delegates to the popup view module.
    #[cfg(feature = "panel-applet")]
    fn view_window(&self, id: Id) -> Element<'_, Self::Message> {
        self.view_popup(id)
    }

    /// Register subscriptions for this application.
    fn subscription(&self) -> Subscription<Self::Message> {
        struct MySubscription;

        let mut subs = vec![
            // Create a subscription which emits updates through a channel.
            Subscription::run_with(std::any::TypeId::of::<MySubscription>(), |_| {
                cosmic::iced::stream::channel(4, async move |mut channel| {
                    _ = channel.send(Message::SubscriptionChannel).await;
                    futures_util::future::pending().await
                })
            }),
            // Watch for application configuration changes.
            self.core().watch_config::<Config>(crate::config::SETTINGS_ID).map(|update| Message::UpdateConfig(update.config)),
        ];

        // Only tick when something needs it: active playback, visualizer
        // fade-out in progress, or volume bar auto-hide pending.
        //
        // The visualizer widget self-animates via `shell.request_redraw()`
        // and never emits a Message, so the tick only needs to:
        //   • update the seek-slider position (~1 Hz visual change)
        //   • poll engine events (track-ended, errors, state transitions)
        //   • auto-hide the volume bar after ~1 s
        // 500 ms is more than enough for all of these.
        let video_active = self.video_player.is_some();
        let needs_tick = video_active
            || self.playback_state == PlaybackState::Playing
            || self.playback_state == PlaybackState::Loading
            || self.visualizer_state.needs_tick()
            || self.show_volume_bar;

        if needs_tick {
            // Video needs frequent redraws to present new frames (~30 Hz);
            // audio only needs ~2 Hz for the position slider.
            let interval = if video_active { 33 } else { 500 };
            subs.push(time::every(std::time::Duration::from_millis(interval)).map(|_| Message::PlaybackTick));
        }

        // When the popup's surface is configured: see `list_reports_scroll`.
        #[cfg(feature = "panel-applet")]
        subs.push(cosmic::iced::window::open_events().map(Message::PopupOpened));

        // Screenshot hotkey: Ctrl+Shift+S
        subs.push(cosmic::iced::keyboard::listen().filter_map(|event| match event {
            cosmic::iced::keyboard::Event::KeyPressed { key, modifiers, .. } if modifiers.control() && modifiers.shift() => {
                match key.as_ref() {
                    Key::Character("s" | "S") => Some(Message::TakeScreenshot),
                    _ => None,
                }
            }
            _ => None,
        }));

        // Add MPRIS command subscription.
        // We wrap the Arc receiver in a newtype that implements Hash (by
        // pointer identity) so it can be passed as `data` to `run_with`.
        // The `fn(&D) -> S` builder dereferences and clones the Arc from
        // the wrapper without capturing any external state.
        if let Some(rx) = &self.mpris_command_rx {
            /// Newtype wrapper around the MPRIS command receiver that
            /// implements [`Hash`] via the [`Arc`] pointer address, allowing
            /// it to be used as `run_with` subscription data.
            struct MprisRx(Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<crate::tidal::mpris::MprisCommand>>>);

            impl std::hash::Hash for MprisRx {
                fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
                    Arc::as_ptr(&self.0).hash(state);
                }
            }

            subs.push(Subscription::run_with(MprisRx(rx.clone()), |data: &MprisRx| {
                let rx = data.0.clone();
                cosmic::iced::stream::channel(4, async move |mut channel| {
                    let mut rx = rx.lock().await;
                    while let Some(cmd) = rx.recv().await {
                        if channel.send(Message::MprisCommand(cmd)).await.is_err() {
                            break;
                        }
                    }
                    futures_util::future::pending().await
                })
            }));
        }

        // Sign-in callbacks handed over by a browser through `tidal://`.
        if let Some(rx) = &self.login_uri_rx {
            /// Newtype wrapper around the callback-URI receiver, hashed by
            /// [`Arc`] pointer address so it can key a `run_with` subscription.
            struct LoginUriRx(Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<String>>>);

            impl std::hash::Hash for LoginUriRx {
                fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
                    Arc::as_ptr(&self.0).hash(state);
                }
            }

            subs.push(Subscription::run_with(LoginUriRx(rx.clone()), |data: &LoginUriRx| {
                let rx = data.0.clone();
                cosmic::iced::stream::channel(4, async move |mut channel| {
                    let mut rx = rx.lock().await;
                    while let Some(uri) = rx.recv().await {
                        if channel.send(Message::LoginCallbackUri(uri)).await.is_err() {
                            break;
                        }
                    }
                    futures_util::future::pending().await
                })
            }));
        }

        // Lazy thumbnail-load subscription: drain the bounded channel that
        // `HandleCache::get_or_request` fills and dispatch `LoadImage` per URL.
        // `handle_load_image` dedupes against `pending_image_loads` and
        // `loaded_images` and caps how many run at once. Each `LoadImage`
        // rebuilds the view all the same, which is why a row asks once and
        // not on every build (`HandleCache::get_or_request`).
        if let Some(rx) = &self.thumbnail_request_rx {
            struct ThumbRx(Arc<Mutex<tokio::sync::mpsc::Receiver<String>>>);

            impl std::hash::Hash for ThumbRx {
                fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
                    Arc::as_ptr(&self.0).hash(state);
                }
            }

            subs.push(Subscription::run_with(ThumbRx(rx.clone()), |data: &ThumbRx| {
                let rx = data.0.clone();
                cosmic::iced::stream::channel(64, async move |mut channel| {
                    let mut rx = rx.lock().await;
                    while let Some(url) = rx.recv().await {
                        if channel.send(Message::LoadImage(url)).await.is_err() {
                            break;
                        }
                    }
                    futures_util::future::pending().await
                })
            }));
        }

        // Popped-out video child events: drain the channel fed by the child's
        // stdout reader thread and dispatch `VideoWindowEvent` per line.
        if let Some(rx) = &self.video_window_rx {
            struct VideoRx(Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<String>>>);

            impl std::hash::Hash for VideoRx {
                fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
                    Arc::as_ptr(&self.0).hash(state);
                }
            }

            subs.push(Subscription::run_with(VideoRx(rx.clone()), |data: &VideoRx| {
                let rx = data.0.clone();
                cosmic::iced::stream::channel(16, async move |mut channel| {
                    let mut rx = rx.lock().await;
                    while let Some(line) = rx.recv().await {
                        if channel.send(Message::VideoWindowEvent(line)).await.is_err() {
                            break;
                        }
                    }
                    futures_util::future::pending().await
                })
            }));
        }

        Subscription::batch(subs)
    }

    /// Handles messages emitted by the application and its widgets.
    ///
    /// This function dispatches messages to the appropriate handler modules:
    /// - `handlers::auth` - Authentication (login, OAuth, logout)
    /// - `handlers::navigation` - View state transitions
    /// - `handlers::data` - Data loading, further split into:
    ///   - `data::library` - Playlists, albums, mixes, profiles, artist/album/track detail
    ///   - `data::search` - Search query debouncing and result handling
    ///   - `data::favorites` - Favorite track/album toggle and follow/unfollow artist
    ///   - `data::thumbnails` - 2×2 playlist grid thumbnail generation
    /// - `handlers::playback` - Playback control (play, pause, seek, queue)
    /// - `handlers::misc` - Config, images, sharing, MPRIS
    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        // Log all incoming messages for debugging
        match &message {
            // Skip logging for very frequent messages
            Message::SubscriptionChannel
            | Message::PlaybackTick
            | Message::ClearError
            | Message::MprisCommand(_)
            | Message::PerformSearchDebounced(_)
            | Message::SearchQueryChanged(_)
            | Message::HistoryFilterChanged(_)
            | Message::FavoriteTracksFilterChanged(_)
            | Message::AdjustVolume(_)
            | Message::VolumeScroll(_)
            | Message::SetVolume(_)
            | Message::VideoWindowEvent(_)
            | Message::ArtistTopTracksLoaded(_)
            | Message::ArtistAlbumsLoaded(_)
            | Message::ArtistVideosLoaded(_)
            | Message::ToggleVolumePopup
            | Message::CloseVolumePopup
            | Message::Surface(_) => {}
            // Log image loads at trace level (too frequent, dumps huge byte arrays)
            Message::LoadImage(_)
            | Message::ImageLoaded(_, _, _, _)
            | Message::ImageLoadFailed(_)
            | Message::PlaylistThumbnailGenerated(_, _, _, _)
            | Message::GeneratePlaylistThumbnails
            | Message::ScreenshotCaptured(_) => {
                tracing::trace!("update() received: {:?}", message);
            }
            // Log data loads at debug level
            Message::PlaylistsLoaded(_)
            | Message::AlbumsLoaded(_)
            | Message::PlaylistTracksLoaded(_)
            | Message::AlbumTracksLoaded(_)
            | Message::AlbumInfoLoaded(_)
            | Message::AlbumReviewLoaded(_)
            | Message::ArtistInfoLoaded(_)
            | Message::FavoriteTracksLoaded(_)
            | Message::SearchComplete(_)
            | Message::MoreSearchResultsLoaded(..)
            | Message::MixesLoaded(_)
            | Message::MixTracksLoaded(_)
            | Message::TrackRadioLoaded(_, _, _)
            | Message::TrackLyricsLoaded(_)
            | Message::TrackCreditsLoaded(_)
            | Message::TrackDetailArtistAlbumsLoaded(_)
            | Message::TrackDetailRelatedArtistsLoaded(_)
            | Message::TrackDetailRelatedAlbumsLoaded(_)
            | Message::ProfilesLoaded(_)
            | Message::FeedLoaded(_)
            | Message::ExploreLoaded(_)
            | Message::FollowArtistToggled(_) => {
                tracing::debug!("update() received: {:?}", message);
            }
            // URL-resolution results carry a full Track plus a signed URL whose
            // query string holds a short-lived auth token. Log a concise,
            // token-free summary (Track + redacted PlaybackUrl Display) rather
            // than dumping the raw Debug.
            Message::PlaybackUrlReceived(_, res) => match res {
                Ok((track, url)) => {
                    tracing::info!("update() received: PlaybackUrlReceived(Ok({track}, {url}))")
                }
                Err(e) => tracing::info!("update() received: PlaybackUrlReceived(Err: {e})"),
            },
            Message::PreloadUrlReceived(res) => match res {
                Ok((track, url)) => {
                    tracing::info!("update() received: PreloadUrlReceived(Ok({track}, {url}))")
                }
                Err(e) => tracing::info!("update() received: PreloadUrlReceived(Err: {e})"),
            },
            Message::VideoUrlReceived(_, res) => match res {
                Ok((track, _url)) => {
                    tracing::info!("update() received: VideoUrlReceived(Ok({track}, HLS))")
                }
                Err(e) => tracing::info!("update() received: VideoUrlReceived(Err: {e})"),
            },
            // These carry the signed-in user's profile (name, email), which
            // has no place in a log that ends up in bug reports.
            Message::SessionRestored(res) => match res {
                Ok(Some(_)) => tracing::info!("update() received: SessionRestored(Ok(restored))"),
                Ok(None) => tracing::info!("update() received: SessionRestored(Ok(no session))"),
                Err(e) => tracing::info!("update() received: SessionRestored(Err: {e})"),
            },
            Message::LoginComplete(res) => match res {
                Ok(_) => tracing::info!("update() received: LoginComplete(Ok)"),
                Err(e) => tracing::info!("update() received: LoginComplete(Err: {e})"),
            },
            // Log important messages at info level
            msg => tracing::info!("update() received: {:?}", msg),
        }

        // Dispatch to handler modules
        match message {
            // Misc handlers - startup and config
            Message::SubscriptionChannel => self.handle_subscription_channel(),
            Message::UpdateConfig(config) => {
                self.handle_update_config(config);
                Task::none()
            }

            // Navigation handlers
            Message::TogglePopup => self.handle_toggle_popup(),
            Message::PopupClosed(id) => {
                self.handle_popup_closed(id);
                Task::none()
            }
            Message::PopupOpened(id) => {
                self.handle_popup_opened(id);
                Task::none()
            }
            Message::ShowMain => {
                self.handle_show_main();
                Task::none()
            }
            Message::ShowSearch => self.handle_show_search(),
            Message::ShowSettings => self.handle_show_settings(),
            Message::ShowHistory => self.handle_show_history(),
            Message::ShowStats => self.handle_show_stats(),
            Message::ShowStatsList(list) => {
                self.handle_show_stats_list(list);
                Task::none()
            }
            Message::ToggleHistoryFilter => {
                self.history_filter_visible = !self.history_filter_visible;
                if self.history_filter_visible {
                    cosmic::widget::text_input::focus(cosmic::widget::Id::new("history-filter-input"))
                } else {
                    self.history_filter_query.clear();
                    self.rebuild_history_track_list();
                    Task::none()
                }
            }
            Message::HistoryFilterChanged(query) => {
                self.history_filter_query = query;
                self.rebuild_history_track_list();
                Task::none()
            }
            Message::ToggleFavoriteTracksFilter => {
                self.favorite_tracks_filter_visible = !self.favorite_tracks_filter_visible;
                if self.favorite_tracks_filter_visible {
                    cosmic::widget::text_input::focus(cosmic::widget::Id::new("favorite-tracks-filter-input"))
                } else {
                    self.favorite_tracks_filter_query.clear();
                    self.rebuild_favorites_track_list();
                    Task::none()
                }
            }
            Message::FavoriteTracksFilterChanged(query) => {
                self.favorite_tracks_filter_query = query;
                self.rebuild_favorites_track_list();
                Task::none()
            }
            Message::ShowMixes => self.handle_show_mixes(),
            Message::ShowFeed => self.handle_show_feed(),
            Message::ShowExplore => self.handle_show_explore(),
            Message::ShowPlaylists => self.handle_show_playlists(),
            Message::ShowAlbums => self.handle_show_albums(),
            Message::ShowFavoriteTracks => self.handle_show_favorite_tracks(),
            Message::ShowProfiles => self.handle_show_profiles(),
            Message::ShowMixDetail(mix_id, mix_name) => self.handle_show_mix_detail(mix_id, mix_name),
            Message::ShowPlaylistDetail(uuid, name) => self.handle_show_playlist_detail(uuid, name),
            Message::ShowAlbumDetail(album) => self.handle_show_album_detail(album),
            Message::ShowAlbumDetailById(album_id) => self.handle_show_album_detail_by_id(album_id),
            Message::ShowArtistDetail(artist_id) => self.handle_show_artist_detail(artist_id),
            Message::NavigateBack => self.handle_navigate_back(),

            // Auth handlers
            Message::StartLogin => self.handle_start_login(),
            Message::LoginUrlReceived(result) => self.handle_login_url_received(result),
            Message::OpenLoginUrl => {
                self.handle_open_login_url();
                Task::none()
            }
            Message::LoginRedirectUrlChanged(url) => {
                self.login_redirect_url = url;
                Task::none()
            }
            Message::SubmitLoginRedirectUrl => self.handle_submit_login_redirect_url(),
            Message::LoginUriServiceStarted(result) => self.handle_login_uri_service_started(result),
            Message::LoginCallbackUri(uri) => self.handle_login_callback_uri(uri),
            Message::LoginComplete(result) => self.handle_login_complete(result),
            Message::SessionRestored(result) => self.handle_session_restored(result),
            Message::Logout => self.handle_logout(),

            // Data handlers - mixes
            Message::LoadMixes => self.handle_load_mixes(),
            Message::MixesLoaded(result) => self.handle_mixes_loaded(result),
            Message::MixTracksLoaded(result) => self.handle_mix_tracks_loaded(result),

            // Data handlers - track radio
            Message::ShowTrackRadio(track) => self.handle_show_track_radio(track),
            Message::TrackRadioLoaded(version, track_id, result) => self.handle_track_radio_loaded(version, track_id, result),

            // Data handlers - track lyrics
            Message::ShowLyrics(track) => self.handle_show_lyrics(track),
            Message::TrackLyricsLoaded(result) => self.handle_track_lyrics_loaded(result),
            Message::NowPlayingLyricsChecked(track_id, has) => {
                self.handle_now_playing_lyrics_checked(track_id, has);
                Task::none()
            }

            // Data handlers - track credits
            Message::ShowCredits(track) => self.handle_show_credits(track),
            Message::TrackCreditsLoaded(result) => {
                self.handle_track_credits_loaded(result);
                Task::none()
            }

            // Data handlers - track detail (recommendations)
            Message::ShowTrackDetail(track) => self.handle_show_track_detail(track),
            Message::TrackDetailArtistAlbumsLoaded(result) => self.handle_track_detail_artist_albums_loaded(result),
            Message::TrackDetailRelatedArtistsLoaded(result) => self.handle_track_detail_related_artists_loaded(result),
            Message::TrackDetailRelatedAlbumsLoaded(result) => self.handle_track_detail_related_albums_loaded(result),

            // Data handlers - profiles
            Message::LoadProfiles => self.handle_load_profiles(),
            Message::ProfilesLoaded(result) => self.handle_profiles_loaded(result),

            // Data handlers - feed
            Message::LoadFeed => self.handle_load_feed(),
            Message::FeedLoaded(result) => self.handle_feed_loaded(result),
            Message::LoadExplorePage(slug) => self.handle_load_explore_page(slug),
            Message::ExploreLoaded(result) => self.handle_explore_loaded(result),
            Message::OpenExploreTarget(target) => self.handle_open_explore_target(target),
            Message::ExploreBack => self.handle_explore_back(),

            // Data handlers - search
            Message::SearchQueryChanged(query) => self.handle_search_query_changed(query),
            Message::PerformSearchDebounced(version) => self.handle_perform_search_debounced(version),
            Message::PerformSearch => self.handle_perform_search(),
            Message::SearchComplete(result) => self.handle_search_complete(result),
            Message::SelectSearchCategory(category) => self.handle_select_search_category(category),
            Message::LoadMoreSearchResults(category) => self.handle_load_more_search_results(category),
            Message::MoreSearchResultsLoaded(query, category, offset, result) => {
                self.handle_more_search_results_loaded(query, category, offset, result)
            }

            // Data handlers - playlists
            Message::LoadPlaylists => self.handle_load_playlists(),
            Message::PlaylistsLoaded(result) => self.handle_playlists_loaded(result),
            Message::PlaylistTracksLoaded(result) => self.handle_playlist_tracks_loaded(result),
            Message::GeneratePlaylistThumbnails => self.handle_generate_playlist_thumbnails(),
            Message::PlaylistThumbnailGenerated(uuid, width, height, pixels) => {
                self.handle_playlist_thumbnail_generated(uuid, width, height, pixels);
                Task::none()
            }

            // Data handlers - albums
            Message::LoadAlbums => self.handle_load_albums(),
            Message::AlbumsLoaded(result) => self.handle_albums_loaded(result),
            Message::AlbumTracksLoaded(result) => self.handle_album_tracks_loaded(result),
            Message::AlbumInfoLoaded(result) => self.handle_album_info_loaded(result),
            Message::AlbumReviewLoaded(result) => {
                self.handle_album_review_loaded(result);
                Task::none()
            }

            // Data handlers - artist detail
            Message::ArtistInfoLoaded(result) => self.handle_artist_info_loaded(result),
            Message::ArtistTopTracksLoaded(result) => self.handle_artist_top_tracks_loaded(result),
            Message::ArtistAlbumsLoaded(result) => self.handle_artist_albums_loaded(result),
            Message::ArtistVideosLoaded(result) => self.handle_artist_videos_loaded(result),

            // Data handlers - favorites
            Message::LoadFavoriteTracks => self.handle_load_favorite_tracks(),
            Message::FavoriteTracksLoaded(result) => self.handle_favorite_tracks_loaded(result),
            Message::ToggleFavorite(track) => self.handle_toggle_favorite(track),
            Message::SortFavoriteTracks(key) => {
                self.handle_sort_favorite_tracks(key);
                Task::none()
            }
            Message::SortFavoriteAlbums(key) => {
                self.handle_sort_favorite_albums(key);
                Task::none()
            }
            Message::SortFollowedArtists(key) => {
                self.handle_sort_followed_artists(key);
                Task::none()
            }
            Message::SortPlaylists(key) => {
                self.handle_sort_playlists(key);
                Task::none()
            }
            Message::SortMixes(key) => {
                self.handle_sort_mixes(key);
                Task::none()
            }
            Message::FavoriteToggled(result) => {
                self.handle_favorite_toggled(result);
                Task::none()
            }
            Message::ToggleFavoritePlaylist(uuid, title) => self.handle_toggle_favorite_playlist(uuid, title),
            Message::FavoritePlaylistToggled(result) => self.handle_favorite_playlist_toggled(result),
            Message::ToggleFavoriteAlbum(album) => self.handle_toggle_favorite_album(album),
            Message::FavoriteAlbumToggled(result) => {
                self.handle_favorite_album_toggled(result);
                Task::none()
            }
            Message::ToggleFollowArtist(artist) => self.handle_toggle_follow_artist(artist),
            Message::FollowArtistToggled(result) => {
                self.handle_follow_artist_toggled(result);
                Task::none()
            }

            // Playback handlers
            Message::PlayTrackList(tracks, index, context) => self.handle_play_track_list(tracks, index, context),
            Message::ShufflePlay(tracks, context) => self.handle_shuffle_play(tracks, context),
            Message::NextTrack => self.handle_next_track(),
            Message::PreviousTrack => self.handle_previous_track(),
            Message::ToggleShuffle => {
                self.handle_toggle_shuffle();
                Task::none()
            }
            Message::CyclePlaybackMode => {
                use crate::tidal::mpris::LoopStatus;
                // Cycle: Off → Shuffle → Repeat All → Repeat Track → Off
                if !self.shuffle_enabled && self.loop_status == LoopStatus::None {
                    // Off → Shuffle
                    self.handle_toggle_shuffle();
                } else if self.shuffle_enabled {
                    // Shuffle → Repeat All (disable shuffle, enable playlist loop)
                    self.handle_toggle_shuffle(); // turns shuffle off
                    self.loop_status = LoopStatus::Playlist;
                } else if self.loop_status == LoopStatus::Playlist {
                    // Repeat All → Repeat Track
                    self.loop_status = LoopStatus::Track;
                } else {
                    // Repeat Track → Off
                    self.loop_status = LoopStatus::None;
                }
                self.update_mpris_state()
            }
            Message::SetLoopStatus(status) => {
                if status != self.loop_status {
                    self.loop_status = status;
                    self.update_mpris_state()
                } else {
                    Task::none()
                }
            }
            Message::PlaybackUrlReceived(version, result) => self.handle_playback_url_received(version, result),
            Message::VideoUrlReceived(version, result) => self.handle_video_url_received(version, result),
            Message::VideoInteraction => {
                self.video_controls_shown_at = Some(std::time::Instant::now());
                Task::none()
            }
            Message::PreloadNextTrack => self.handle_preload_next_track(),
            Message::ResolvePlaybackDebounced(v) => self.handle_resolve_playback_debounced(v),
            Message::PreloadUrlReceived(result) => self.handle_preload_url_received(result),
            Message::SeekTo(percent) => self.handle_seek_to(percent),
            Message::SeekDebounced(version) => self.handle_seek_debounced(version),
            Message::TogglePlayPause => self.handle_toggle_play_pause(),
            Message::StopPlayback => self.handle_stop_playback(),
            Message::ToggleVideoWindow => self.handle_toggle_video_window(),
            Message::VideoWindowEvent(line) => self.handle_video_window_event(line),
            Message::PlaybackTick => self.handle_playback_tick(),

            // Misc handlers - errors and images
            Message::ClearError => {
                self.handle_clear_error();
                Task::none()
            }
            Message::ListScrolled(offset) => {
                self.list_offset = offset;
                Task::none()
            }
            Message::ClearNote => {
                self.note = None;
                Task::none()
            }
            Message::UpdateChecked(result) => {
                self.handle_update_checked(result);
                Task::none()
            }
            Message::OpenReleaseNotes => self.handle_open_release_notes(),
            Message::DismissUpdate => {
                self.available_update = None;
                Task::none()
            }
            Message::SetCheckForUpdates(on) => self.handle_set_check_for_updates(on),
            Message::LoadImage(url) => self.handle_load_image(url),
            Message::ImageLoaded(url, width, height, pixels) => {
                self.handle_image_loaded(url, width, height, pixels);
                Task::none()
            }
            Message::ImageLoadFailed(url) => {
                self.handle_image_load_failed(url);
                Task::none()
            }

            // Misc handlers - settings
            Message::SetAudioQuality(quality) => self.handle_set_audio_quality(quality),
            Message::SetLogLevel(level) => {
                self.handle_set_log_level(level);
                Task::none()
            }
            Message::ClearHistory => {
                self.handle_clear_history();
                Task::none()
            }

            // Misc handlers - sharing
            Message::ShowSharePrompt(track) => {
                self.handle_show_share_prompt(track);
                Task::none()
            }
            Message::ShareTrack(track_id, track_title, is_video) => self.handle_share_track(track_id, track_title, is_video),
            Message::ShareAlbum(album_id, album_title) => self.handle_share_album(album_id, album_title),
            Message::CancelShare => {
                self.handle_cancel_share();
                Task::none()
            }

            // Adding to playlists
            Message::ShowAddToPlaylist(track) => self.handle_show_add_to_playlist(track),
            Message::NewPlaylistNameChanged(name) => {
                if let Some(picker) = &mut self.add_to_playlist {
                    picker.new_name = name;
                }
                Task::none()
            }
            Message::NewPlaylistPublicChanged(public) => {
                if let Some(picker) = &mut self.add_to_playlist {
                    picker.new_public = public;
                }
                Task::none()
            }
            Message::AddToPlaylist(uuid) => self.handle_add_to_playlist(uuid),
            Message::CreatePlaylistWithTrack => self.handle_create_playlist_with_track(),
            Message::AddedToPlaylist(result) => self.handle_added_to_playlist(result),
            Message::AskDeletePlaylist => {
                self.confirm_delete_playlist = self.selected_playlist_uuid.clone();
                Task::none()
            }
            Message::CancelDeletePlaylist => {
                self.confirm_delete_playlist = None;
                Task::none()
            }
            Message::DeletePlaylist => self.handle_delete_playlist(),
            Message::PlaylistDeleted(result) => self.handle_playlist_deleted(result),

            // Misc handlers - MPRIS
            Message::MprisServiceStarted(result) => self.handle_mpris_service_started(result),
            Message::MprisCommand(cmd) => self.handle_mpris_command(cmd),

            // Cache database finished opening at startup
            Message::CacheDbReady(result) => {
                match result {
                    Ok(db) => {
                        tracing::info!("cache database ready");
                        self.image_cache.set_db(db.clone());
                        self.cache_db = Some(db.clone());
                        // Load the play history the database holds.
                        return Task::perform(async move { crate::handlers::misc::load_play_history(&db).await }, |entries| {
                            cosmic::Action::App(Message::PlayHistoryLoaded(entries))
                        });
                    }
                    Err(e) => {
                        // Surface the failure instead of silently losing data.
                        // By far the most common cause is a stale second Maré
                        // instance still holding turso's exclusive file lock
                        // (e.g. after removing + re-adding the applet, which
                        // doesn't reliably kill the old process).
                        self.error_message = Some(if e.to_lowercase().contains("lock") {
                            "Cache locked by another Maré instance — history & images won't be \
                             saved. Close the duplicate applet and reopen."
                                .to_string()
                        } else {
                            "Cache unavailable — history and images won't be saved this session.".to_string()
                        });
                    }
                }
                Task::none()
            }

            // Persisted play history loaded from the cache database
            Message::PlayHistoryLoaded(entries) => {
                // Adopt the persisted history only if nothing has been recorded
                // yet this session, so we never clobber an in-session play that
                // happened during the brief window before the DB opened.
                if self.play_history.is_empty() && !entries.is_empty() {
                    self.play_history.set_entries(entries);
                }
                // The database is open now: what waited for it can be shown.
                match self.view_state {
                    crate::state::ViewState::History => {
                        self.rebuild_history_track_list();
                        Task::none()
                    }
                    crate::state::ViewState::Stats | crate::state::ViewState::StatsList(_) => self.load_stats(),
                    _ => Task::none(),
                }
            }
            Message::StatsLoaded(rows) => {
                self.handle_stats_loaded(rows);
                self.load_track_genres()
            }
            Message::TrackGenresLoaded(genres) => {
                self.handle_track_genres_loaded(genres);
                Task::none()
            }

            // Fire-and-forget / cache-miss no-op
            Message::Noop => Task::none(),

            // Volume control
            Message::AdjustVolume(delta) => self.handle_adjust_volume(delta),
            Message::VolumeScroll(delta) => self.handle_volume_scroll(delta),
            Message::SetVolume(level) => {
                let delta = level.clamp(0.0, 1.0) - self.volume_level;
                self.handle_adjust_volume(delta)
            }
            Message::ToggleVolumePopup => {
                #[cfg(not(feature = "panel-applet"))]
                {
                    self.show_volume_popup = !self.show_volume_popup;
                }
                Task::none()
            }
            Message::CloseVolumePopup => {
                #[cfg(not(feature = "panel-applet"))]
                {
                    self.show_volume_popup = false;
                }
                Task::none()
            }

            // Screenshot
            Message::TakeScreenshot => self.handle_take_screenshot(),
            Message::ScreenshotCaptured(screenshot) => {
                self.handle_screenshot_captured(screenshot);
                Task::none()
            }

            // Debug / API discovery
            Message::ProbeFeedPage => {
                tracing::debug!("ProbeFeedPage message received but probe_feed_page is not implemented");
                Task::none()
            }
            Message::FeedProbeResult(result) => {
                match &result {
                    Ok(json) => {
                        tracing::info!("=== FEED PROBE RESULT ===\n{}", json);
                    }
                    Err(e) => {
                        tracing::error!("Feed probe failed: {}", e);
                    }
                }
                Task::none()
            }

            // Wayland surface action forwarding (responsive menu bar popups)
            Message::Surface(action) => cosmic::task::message(cosmic::Action::Surface(action)),
        }
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        #[cfg(feature = "panel-applet")]
        {
            Some(cosmic::applet::style())
        }
        #[cfg(not(feature = "panel-applet"))]
        {
            None
        }
    }
}
