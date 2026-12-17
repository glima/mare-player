// SPDX-License-Identifier: GPL-3.0-only

//! Application state for Maré Player.
//!
//! This module defines the main application model and view state types.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cosmic::iced::mouse::ScrollDelta;
use cosmic::iced::widget::list;
use cosmic::iced::window::Id;
#[cfg(not(feature = "panel-applet"))]
use cosmic::widget::menu::key_bind::KeyBind;
use tokio::sync::Mutex;

use crate::config::Config;
use crate::image_cache::ImageCache;
#[cfg(not(feature = "panel-applet"))]
use crate::menu::TidalMenuAction;
use crate::tidal::auth::{LoginRequest, UserProfile};
use crate::tidal::client::TidalAppClient;
use crate::tidal::models::{
    Album, Artist, ArtistRow, ExplorePage, ExploreRow, FeedActivity, FeedRow, Mix, Playlist, SearchCategory, SearchResults,
    SearchRow, Track, TrackDetailRow,
};
use crate::tidal::mpris::{MprisCommand, MprisHandle};
use crate::tidal::play_history::PlayHistory;
use crate::tidal::play_reporter::InProgressPlay;
use crate::tidal::play_stats::ListeningStats;
use crate::tidal::player::{NowPlaying, PlaybackState};
use crate::views::visualizer::VisualizerState;
use cosmic::widget::image::Handle;

/// Fixed-capacity LRU cache for decoded RGBA image handles.
///
/// Each [`HandleCache::get`](Self::get) call records the access timestamp on the
/// returned entry, so handles that the view repeatedly fetches (i.e.
/// items currently visible on screen) become the *most recently used*.
/// When the cache is full, [`insert`](Self::insert) evicts the entry
/// with the oldest access timestamp — guaranteeing that visible items
/// are never evicted, regardless of cache size.
///
/// Evicted images are cheap to re-decode from the on-disk
/// [`ImageCache`], so eviction is practically free.
///
/// Interior mutability ([`Cell`]) is used so that `get(&self, …)` can
/// mutate the access counter without requiring `&mut self` — this lets
/// view functions look up handles through a shared reference.
pub(crate) struct HandleCache {
    /// URL → (handle, last-access counter)
    map: HashMap<String, (cosmic::widget::image::Handle, Cell<u64>)>,
    /// How many handles are kept before the least recently used is evicted.
    capacity: usize,
    /// Monotonic access counter, bumped on every `get` and `insert`.
    counter: Cell<u64>,
    /// Outgoing channel used by [`HandleCache::get_or_request`] to ask the app to fetch
    /// a missing thumbnail.  Set late (after the channel is created in
    /// `AppModel::init`).  When `None`, [`HandleCache::get_or_request`] behaves exactly
    /// like [`Self::get`].
    request_tx: Option<tokio::sync::mpsc::Sender<String>>,
    /// The URLs that could not be loaded, and when that was found out. One
    /// of these is not asked for again until [`IMAGE_RETRY_AFTER`] has
    /// passed: see [`Self::note_failed`].
    failed: HashMap<String, Instant>,
    /// The URLs asked for since a load last ended, so that a row asks once
    /// and not once a frame: see [`Self::get_or_request`].
    asked: RefCell<HashSet<String>>,
}

/// How long a picture that could not be loaded is left alone before a row
/// that shows it may ask for it again. Long enough that a picture the server
/// refuses costs one request a minute and not one a frame; short enough that
/// pictures come back by themselves after the network does.
pub(crate) const IMAGE_RETRY_AFTER: Duration = Duration::from_secs(60);

impl HandleCache {
    /// Create a new cache that holds at most `capacity` entries.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            map: HashMap::with_capacity(capacity),
            capacity,
            counter: Cell::new(0),
            request_tx: None,
            failed: HashMap::new(),
            asked: RefCell::default(),
        }
    }

    /// Record that `key` could not be loaded, at `now`.
    ///
    /// Rows may ask again once a load has ended ([`Self::get_or_request`]),
    /// and a picture that cannot be had would be asked for, fetched and
    /// refused over and over. So a failure is remembered, and the picture
    /// is left alone for [`IMAGE_RETRY_AFTER`].
    pub(crate) fn note_failed(&mut self, key: String, now: Instant) {
        self.failed.retain(|_, at| now.saturating_duration_since(*at) < IMAGE_RETRY_AFTER);
        self.failed.insert(key, now);
        self.asked.get_mut().clear();
    }

    /// Whether `key` failed to load less than [`IMAGE_RETRY_AFTER`] before
    /// `now`.
    fn failed_recently(&self, key: &str, now: Instant) -> bool {
        self.failed.get(key).is_some_and(|at| now.saturating_duration_since(*at) < IMAGE_RETRY_AFTER)
    }

    /// Install the channel that [`Self::get_or_request`] uses to request lazy
    /// loads of missing thumbnails.  Called once at app init.
    pub(crate) fn set_request_tx(&mut self, tx: tokio::sync::mpsc::Sender<String>) {
        self.request_tx = Some(tx);
    }

    /// Number of cached entries.
    #[allow(dead_code)]
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    /// Look up a handle by URL, marking it as the *most recently used*.
    ///
    /// Visible items are touched on every render, so they always sit at
    /// the top of the LRU and are never evicted.
    pub(crate) fn get(&self, key: &str) -> Option<&cosmic::widget::image::Handle> {
        let entry = self.map.get(key)?;
        let new = self.counter.get().wrapping_add(1);
        self.counter.set(new);
        entry.1.set(new);
        Some(&entry.0)
    }

    /// Like [`Self::get`], but on a cache miss with a non-empty `key`, fire off
    /// a lazy load request through the channel installed by
    /// [`Self::set_request_tx`].
    ///
    /// Renderers should call this instead of [`Self::get`] for any thumbnail
    /// they want lazy-loaded.
    ///
    /// A row is built again whenever the view is, and so calls this again
    /// while its picture is on its way. It must not ask each time: an ask
    /// is a message, a message makes the view be built again, and the row
    /// would ask again, a frame at a time, for as long as the picture takes.
    /// That is a busy loop, and worse than wasteful: a virtual list passes
    /// no clicks to its rows between its view being rebuilt and its next
    /// draw, so while the loop runs the rows cannot be clicked.
    ///
    /// So a URL is asked for once, and again only after some load has ended
    /// ([`Self::insert`], [`Self::note_failed`]): that is when an ask that
    /// was turned away for want of a free slot can be taken, and the
    /// message that ends a load rebuilds the view, so the rows are there to
    /// ask. A picture that recently failed to load is not asked for at all.
    pub(crate) fn get_or_request(&self, key: &str) -> Option<&cosmic::widget::image::Handle> {
        self.get_or_request_at(key, Instant::now())
    }

    /// [`Self::get_or_request`], with the time it is.
    pub(crate) fn get_or_request_at(&self, key: &str, now: Instant) -> Option<&cosmic::widget::image::Handle> {
        if let Some(handle) = self.get(key) {
            return Some(handle);
        }
        if !key.is_empty()
            && !self.failed_recently(key, now)
            && !self.asked.borrow().contains(key)
            && let Some(tx) = &self.request_tx
        {
            // Fails when the queue is full, which is the point: a layout pass
            // asks for every row in the list, and only the visible ones will ask
            // again (an ask that was not taken is not remembered). Also fails if
            // the receiver was dropped, which does not happen in normal
            // operation. Either way there is nothing to do.
            if tx.try_send(key.to_string()).is_ok() {
                self.asked.borrow_mut().insert(key.to_string());
            }
        }
        None
    }

    /// Check whether a URL is cached, without affecting LRU order.
    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    /// Insert a handle, evicting the least-recently-used entry if at capacity.
    pub(crate) fn insert(&mut self, key: String, value: cosmic::widget::image::Handle) {
        let new_counter = self.counter.get().wrapping_add(1);
        self.counter.set(new_counter);
        self.failed.remove(&key);
        // A load has ended: whoever is still without a picture may ask again.
        self.asked.get_mut().clear();

        // Update existing entry in place — also counts as a touch.
        if let Some(entry) = self.map.get_mut(&key) {
            entry.0 = value;
            entry.1.set(new_counter);
            return;
        }

        // Evict LRU entries until there is room.  Eviction is O(n) but
        // only happens when the cache is full; per-access cost is O(1).
        while self.map.len() >= self.capacity {
            let oldest = self.map.iter().min_by_key(|(_, (_, last))| last.get()).map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    self.map.remove(&k);
                }
                None => break,
            }
        }
        self.map.insert(key, (value, Cell::new(new_counter)));
    }
}

/// Scroll travel worth one volume step, in the units libinput reports for a
/// wheel detent.
const PIXELS_PER_STEP: f32 = 15.0;

/// How long after a discrete scroll event its duplicate is discarded.
///
/// The pair arrives 9-16 ms apart, and a hand on a wheel cannot produce two
/// notches that fast, so the window separates them cleanly.
const DISCRETE_REPEAT_WINDOW: Duration = Duration::from_millis(25);

/// A discrete scroll event, kept to recognise the duplicate that follows it.
struct Discrete {
    /// When it arrived.
    at: Instant,
    /// The line count it carried; a duplicate carries the same one.
    y: f32,
    /// Whether the duplicate has already been discarded.
    duplicate_seen: bool,
}

/// Turns scroll events into volume steps.
///
/// Each wheel notch reaches the applet **twice**. `mouse_area::update` in
/// libcosmic's iced fork publishes `on_scroll` from the `WheelScrolled` arm of
/// its event match, then again from an `if let` below the match that the arm
/// falls through to, so one event becomes two messages 9-16 ms apart. Taking
/// both moves the volume two steps per notch, so the duplicate is discarded —
/// at most one per event, leaving two real notches worth two steps however
/// they are doubled.
///
/// Trackpads send `Pixels` rather than notches, and those scale straight to a
/// fraction of a step: volume is continuous, so a small drag is a small change.
#[derive(Default)]
pub(crate) struct WheelVolume {
    /// The last discrete event applied.
    last_discrete: Option<Discrete>,
}

impl WheelVolume {
    /// The volume change this scroll event is worth, as a multiple of
    /// [`VOLUME_STEP`](crate::views::components::VOLUME_STEP). Zero when the
    /// event is the duplicate of the one before it.
    pub(crate) fn steps(&mut self, delta: ScrollDelta, now: Instant) -> f32 {
        let step = crate::views::components::VOLUME_STEP;
        match delta {
            ScrollDelta::Lines { y, .. } => {
                if let Some(last) = &mut self.last_discrete
                    && !last.duplicate_seen
                    && last.y == y
                    && now.saturating_duration_since(last.at) < DISCRETE_REPEAT_WINDOW
                {
                    last.duplicate_seen = true;
                    return 0.0;
                }
                self.last_discrete = Some(Discrete { at: now, y, duplicate_seen: false });
                y * step
            }
            ScrollDelta::Pixels { y, .. } => (y / PIXELS_PER_STEP) * step,
        }
    }
}

/// Main application model holding all state
pub struct AppModel {
    /// Application state which is managed by the COSMIC runtime.
    pub(crate) core: cosmic::Core,
    /// The popup id (only used in `panel-applet` mode; always `None` in standalone).
    #[cfg_attr(not(feature = "panel-applet"), allow(dead_code))]
    pub(crate) popup: Option<Id>,
    /// The popup the compositor has configured: `popup`, once its first
    /// configure has arrived. Until then its list reports no scrolling (see
    /// [`AppModel::list_reports_scroll`]).
    #[cfg_attr(not(feature = "panel-applet"), allow(dead_code))]
    pub(crate) configured_popup: Option<Id>,
    /// Configuration data that persists between application runs.
    pub(crate) config: Config,
    /// The TIDAL client
    pub(crate) tidal_client: Arc<Mutex<TidalAppClient>>,
    /// Who is signed in, if anyone is: a copy of the profile the client
    /// holds, taken when a session is restored or a login completes and
    /// dropped on logout. The settings read it from here, because reading it
    /// from the client means taking the client's lock on the UI thread, which
    /// waits for whatever request is in flight.
    pub(crate) user_profile: Option<UserProfile>,
    /// Current view state
    pub(crate) view_state: ViewState,
    /// Pending PKCE login (during the login flow)
    pub(crate) login_request: Option<LoginRequest>,
    /// The redirect URL the user pasted back from the browser
    pub(crate) login_redirect_url: String,
    /// Sign-in callbacks delivered by the browser through `tidal://`
    pub(crate) login_uri_rx: Option<Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<String>>>>,
    /// Current search query
    pub(crate) search_query: String,
    /// Search results
    pub(crate) search_results: Option<SearchResults>,
    /// Search category being viewed in full; `None` is the Top overview.
    pub(crate) search_category: Option<SearchCategory>,
    /// Flattened rows of the search view (see [`SearchResults::rows`]),
    /// rendered via the virtual `List`. Rebuilt from `search_results`.
    pub(crate) search_rows: list::Content<SearchRow>,
    /// Widget identity for the current search row set. Changes when the
    /// results or category are replaced (so a new list starts at the top),
    /// but not when a page is appended (so "load more" keeps your place).
    pub(crate) search_rows_revision: u64,
    /// Whether a "load more" page fetch for the current category is in flight.
    pub(crate) search_loading_more: bool,
    /// Loaded search tracks / videos as shared playback queues for their
    /// rows (clicking one plays the category from there). Rebuilt with
    /// `search_rows` so rendering doesn't clone them every frame.
    pub(crate) search_tracks_arc: Arc<[Track]>,
    /// The loaded search videos, likewise.
    pub(crate) search_videos_arc: Arc<[Track]>,
    /// User playlists
    pub(crate) user_playlists: Vec<Playlist>,
    /// Cached 2×2 album-art grid thumbnails for playlists (UUID -> image handle)
    pub(crate) playlist_thumbnails: HashMap<String, Handle>,
    /// The "Add to playlist" picker's track and new-playlist form. Set when
    /// the picker opens; picking a playlist or creating one takes it.
    pub(crate) add_to_playlist: Option<AddToPlaylist>,
    /// The playlist whose page asks "Delete it?", until the user answers.
    pub(crate) confirm_delete_playlist: Option<String>,
    /// User favorite albums
    pub(crate) user_albums: Vec<Album>,
    /// Favorite albums as virtual-`List` content (only visible cards render, so
    /// covers load lazily on scroll). Rebuilt from `user_albums`.
    pub(crate) albums_content: list::Content<Album>,
    /// User favorite tracks
    pub(crate) user_favorite_tracks: Vec<Track>,
    /// User's personalized mixes (from home feed)
    pub(crate) user_mixes: Vec<Mix>,
    /// Mixes as virtual-`List` content. Rebuilt from `user_mixes`.
    pub(crate) mixes_content: list::Content<Mix>,
    /// User's followed artists (profiles)
    pub(crate) user_followed_artists: Vec<Artist>,
    /// Followed artists as virtual-`List` content. Rebuilt from
    /// `user_followed_artists`.
    pub(crate) profiles_content: list::Content<Artist>,
    /// Feed activities (new releases from followed artists)
    pub(crate) feed_activities: Vec<FeedActivity>,
    /// Feed as time-grouped virtual-`List` content. Rebuilt from
    /// `feed_activities`.
    pub(crate) feed_content: list::Content<FeedRow>,
    /// Flattened rows of the artist-detail view, rendered via the virtual
    /// `List` widget so only visible rows materialise and covers load lazily.
    pub(crate) artist_rows: list::Content<ArtistRow>,
    /// Currently loaded Explore (TIDAL browse) page, if any (kept for its title).
    pub(crate) explore_page: Option<ExplorePage>,
    /// Flattened rows of the current Explore page, rendered via the virtual
    /// `List` widget so long browse pages scroll smoothly.
    pub(crate) explore_rows: list::Content<ExploreRow>,
    /// Widget identity for the current row set. Changes whenever rows are
    /// replaced, so a new page cannot inherit another page's list offsets.
    pub(crate) explore_rows_revision: u64,
    /// Whether an Explore page fetch is in flight.
    pub(crate) explore_loading: bool,
    /// Back-stack of Explore page slugs, so the in-view back button can
    /// pop from a sub-page (genre/mood) to its parent.
    pub(crate) explore_stack: Vec<String>,
    /// Tracks for the currently selected mix
    pub(crate) selected_mix_tracks: Vec<Track>,
    /// Name of the currently selected mix
    pub(crate) selected_mix_name: Option<String>,
    /// TIDAL id of the currently selected mix (for play attribution).
    pub(crate) selected_mix_id: Option<String>,
    /// Tracks for the currently selected track radio
    pub(crate) selected_radio_tracks: Vec<Track>,
    /// The seed track that the radio is based on
    pub(crate) selected_radio_source_track: Option<Track>,
    /// TIDAL mix id backing the current track radio (from
    /// `/v1/tracks/{seed}/mix`).  Track radio is internally a Mix;
    /// reporting plays as `MIX:<mix_id>` is the only attribution that
    /// surfaces them in TIDAL's Recently Played (as a "Track Radio"
    /// tile, via the mix's `mixType=TRACK_MIX`).
    pub(crate) selected_radio_mix_id: Option<String>,
    /// Track ids whose radio lookup returned 404 during this login session.
    /// Shared with row builders so every radio control uses the same knowledge.
    pub(crate) unavailable_radio_tracks: Arc<HashSet<String>>,
    /// Whether the selected track's radio is being fetched, independent of
    /// loading state in the view the user navigates back to.
    pub(crate) track_radio_loading: bool,
    /// Identifies the latest radio request, including failures and logout.
    pub(crate) track_radio_request_version: u64,
    /// The track whose lyrics view is currently open.
    pub(crate) selected_lyrics_track: Option<Track>,
    /// Lyrics loaded for `selected_lyrics_track`.  `None` while loading;
    /// `Some` with `is_empty() == true` when TIDAL has no lyrics.
    pub(crate) selected_track_lyrics: Option<crate::tidal::models::TrackLyrics>,
    /// Index of the currently-active synced lyric line, updated each
    /// tick from `playback_position`.  `None` before the first line
    /// fires or when the lyrics view isn't synced.
    pub(crate) current_lyric_index: Option<usize>,
    /// Lyrics availability for the currently-playing track, as
    /// `(track_id, has_lyrics)`. `None` until the background check for the
    /// current track returns. Drives whether the now-playing bar shows the
    /// lyrics icon at all. Backed by the DB lyrics cache.
    pub(crate) now_playing_lyrics: Option<(String, bool)>,
    /// What TIDAL actually served for the current stream — quality label, sample
    /// rate and bit depth from `playbackinfopostpaywall`. Shown as a badge under
    /// the now-playing title. `None` for videos and before the first track.
    ///
    /// Sourced from the playback response rather than the catalogue metadata or
    /// the subscription, both of which only advertise capability — see
    /// [`StreamQuality`](crate::tidal::models::StreamQuality).
    pub(crate) now_playing_quality: Option<crate::tidal::models::StreamQuality>,
    /// What TIDAL served for the track staged for the next gapless
    /// transition: it becomes [`Self::now_playing_quality`] when that track
    /// starts. `None` when nothing is staged.
    pub(crate) next_stream_quality: Option<crate::tidal::models::StreamQuality>,
    /// The track whose credits view is currently open.
    pub(crate) selected_credits_track: Option<Track>,
    /// Credits loaded for `selected_credits_track`.  `None` while loading;
    /// `Some` with `is_empty() == true` when TIDAL has no credits.
    pub(crate) selected_track_credits: Option<crate::tidal::models::TrackCredits>,
    /// The track whose detail/recommendations view is open
    pub(crate) selected_detail_track: Option<Track>,
    /// "More Albums by {Artist}" for the track detail view
    pub(crate) track_detail_artist_albums: Vec<Album>,
    /// Related/similar artists for the track detail view
    pub(crate) track_detail_related_artists: Vec<Artist>,
    /// Related albums (one per similar artist) for the track detail view
    pub(crate) track_detail_related_albums: Vec<Album>,
    /// Track-detail recommendations flattened into virtual-`List` content
    /// (header + sections). Rebuilt as each section loads.
    pub(crate) track_detail_rows: list::Content<TrackDetailRow>,
    /// Currently selected playlist tracks
    pub(crate) selected_playlist_tracks: Vec<Track>,
    /// Currently selected album tracks
    pub(crate) selected_album_tracks: Vec<Track>,
    /// Selected playlist name
    pub(crate) selected_playlist_name: Option<String>,
    /// TIDAL uuid of the currently selected playlist (for play attribution).
    pub(crate) selected_playlist_uuid: Option<String>,
    /// Selected album info
    pub(crate) selected_album: Option<Album>,
    /// Selected artist info (for artist detail view)
    pub(crate) selected_artist: Option<Artist>,
    /// Selected artist's top tracks
    pub(crate) selected_artist_top_tracks: Vec<Track>,
    /// Selected artist's albums (discography)
    pub(crate) selected_artist_albums: Vec<Album>,
    /// The selected artist's music videos (playable tracks with `is_video`).
    pub(crate) selected_artist_videos: Vec<Track>,
    /// Set of album IDs that are in user's favorites
    pub(crate) favorite_album_ids: HashSet<String>,
    /// Set of artist IDs that the user follows
    pub(crate) followed_artist_ids: HashSet<String>,
    /// Navigation stack for back navigation (push current state before entering detail pages)
    pub(crate) nav_stack: Vec<NavEntry>,
    /// How far the current view's list is scrolled, as it reports it. Kept
    /// in the view's [`NavEntry`] when another view replaces it.
    pub(crate) list_offset: f32,
    /// Loading state
    pub(crate) is_loading: bool,
    /// Error message to display, in the red banner
    pub(crate) error_message: Option<String>,
    /// A passing note ("Added to …"), in the green banner for a few seconds
    pub(crate) note: Option<String>,
    /// A newer release, in the green banner until dismissed. Checked once
    /// per run, at startup.
    pub(crate) available_update: Option<crate::update_check::AvailableUpdate>,
    /// Whether this run has asked for a newer release yet (it asks once).
    pub(crate) update_check_started: bool,
    /// Whether we've attempted to restore the session
    pub(crate) session_restore_attempted: bool,
    /// Active video pipeline, when a music video is playing. Holds a
    /// video-kind [`MediaPlayer`](crate::playback::MediaPlayer) (same unified
    /// GStreamer engine as audio, with a video sink attached).
    /// `Some` ⇒ the now-playing pane shows live video instead of the spectrum.
    pub(crate) video_player: Option<crate::playback::MediaPlayer>,
    /// When a video is "popped out" into its own child window, the handle to
    /// that `mare-video-window` process. `Some` ⇒ the now-playing panel shows
    /// the audio-style bar and the video plays in the separate window; panel
    /// transport delegates to the child over its stdin pipe. Panel-applet only.
    pub(crate) video_window: Option<crate::playback::VideoWindowChild>,
    /// Resolved HLS URL of the current music video. Stored so we can (a) hand it
    /// to the child on pop-out and (b) rebuild the inline player on pop-in.
    /// Set in `handle_video_url_received`.
    pub(crate) current_video_url: Option<String>,
    /// Receiver half of the child's stdout-event channel, drained by a
    /// subscription (mirrors the MPRIS pattern). Wired at init.
    pub(crate) video_window_rx: Option<Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<String>>>>,
    /// Sender half of the child's stdout-event channel, cloned into each child
    /// at spawn time so its reader thread can forward lines back to the app.
    pub(crate) video_window_tx: tokio::sync::mpsc::UnboundedSender<String>,
    /// Active GStreamer audio pipeline. `Some` ⇒ an audio track is streaming
    /// through `MediaPlayer`.
    pub(crate) media_player: Option<crate::playback::MediaPlayer>,
    /// Number of gapless transitions already reflected in the queue/metadata
    /// for the current `media_player`. Compared against `MediaPlayer::transitions`
    /// to detect when a preloaded track has started playing.
    pub(crate) gst_transitions_seen: u64,
    /// When the video-mode overlay controls were last shown (by interaction).
    /// They fade out a few seconds after the last pointer movement.
    pub(crate) video_controls_shown_at: Option<std::time::Instant>,
    /// Resume target after a video pop-in: `(position_secs, set_at)`. While set,
    /// the tick holds the displayed position here instead of letting the fresh
    /// pipeline's pre-seek `0:00` flash on the slider; cleared once the deferred
    /// seek lands (or after a short timeout fallback).
    pub(crate) video_resume_target: Option<(f64, std::time::Instant)>,
    /// Current playback state
    pub(crate) playback_state: PlaybackState,
    /// Currently playing track info
    pub(crate) now_playing: Option<NowPlaying>,
    /// Current playback position in seconds
    pub(crate) playback_position: f64,
    /// Playback queue (list of tracks to play)
    pub(crate) playback_queue: Vec<Track>,
    /// Current index in the playback queue
    pub(crate) playback_queue_index: usize,
    /// Shuffle mode enabled
    pub(crate) shuffle_enabled: bool,
    /// Loop/repeat mode (None, Track, Playlist)
    pub(crate) loop_status: crate::tidal::mpris::LoopStatus,
    /// Container that started the current playback session.  Threaded
    /// from the view that initiated playback (album detail → Album,
    /// playlist detail → Playlist, etc.); fed to both the now-playing
    /// bar's display label and `play_reporter` for TIDAL attribution.
    pub(crate) playback_source: Option<crate::tidal::models::PlaybackSource>,
    /// Image cache for album art
    pub(crate) image_cache: ImageCache,
    /// Embedded cache database (turso): view-state snapshots, images, play
    /// history.
    /// `None` until it finishes opening at startup, or if opening failed; all
    /// cache reads/writes degrade gracefully to the network in that case.
    pub(crate) cache_db: Option<crate::cache::Db>,
    /// Decoded RGBA image handles, LRU-evicted at 1024 entries.
    /// Visible items are touched on every render, so they are never evicted.
    pub(crate) loaded_images: HandleCache,
    /// URLs currently being loaded (to avoid duplicate requests)
    pub(crate) pending_image_loads: HashSet<String>,
    /// Receiver half of the lazy-thumbnail-request channel.  Renderers call
    /// [`HandleCache::get_or_request`] which pushes onto the sender side;
    /// the subscription drains this receiver and dispatches
    /// [`Message::LoadImage`](crate::messages::Message::LoadImage) for each URL.
    pub(crate) thumbnail_request_rx: Option<Arc<Mutex<tokio::sync::mpsc::Receiver<String>>>>,
    /// Set of track IDs that are in user's favorites
    pub(crate) favorite_track_ids: HashSet<String>,
    /// MPRIS D-Bus handle for external media control
    pub(crate) mpris_handle: Option<MprisHandle>,
    /// Receiver for MPRIS commands (wrapped in `Arc<Mutex>` for sharing)
    pub(crate) mpris_command_rx: Option<Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<MprisCommand>>>>,
    /// Search debounce version counter (incremented on each keystroke)
    pub(crate) search_debounce_version: u64,
    /// Audio visualizer state
    pub(crate) visualizer_state: VisualizerState,
    /// Pending seek position (for debouncing slider drags)
    pub(crate) pending_seek: Option<f64>,
    /// Seek debounce version counter
    pub(crate) seek_debounce_version: u64,
    /// Monotonic version for debouncing playback-URL resolution, so a burst of
    /// rapid skips only resolves the track the user settles on.
    pub(crate) playback_resolve_version: u64,
    /// When the playing track's stream URL was issued. TIDAL's segment URLs
    /// stop working an hour later, so this is what says a stream is too old to
    /// resume or has just died of age.
    pub(crate) stream_minted_at: Option<Instant>,
    /// When a stream was last re-minted after a failure, so a stream that is
    /// broken for some other reason cannot loop.
    pub(crate) stream_reminted_at: Option<Instant>,
    /// Where to pick up once a re-minted stream starts, in seconds.
    pub(crate) audio_resume_target: Option<f64>,
    /// Current volume level (0.0 to 1.0)
    pub(crate) volume_level: f32,
    /// Turns scroll events into volume steps. See [`WheelVolume`].
    pub(crate) wheel_volume: WheelVolume,
    /// Whether to show the volume bar overlay (panel-applet scroll-wheel indicator)
    pub(crate) show_volume_bar: bool,
    /// When the volume bar was last shown (for auto-hide)
    pub(crate) volume_bar_shown_at: Option<Instant>,
    /// Whether the volume popup (vertical slider) is open (standalone mode only)
    #[cfg(not(feature = "panel-applet"))]
    pub(crate) show_volume_popup: bool,
    /// Local play history (most-recently-played tracks, persisted to disk)
    pub(crate) play_history: PlayHistory,
    /// What the stats view shows: counted by the database each time that
    /// view or one of its lists is opened or come back to
    /// ([`AppModel::load_stats`]), with the lists that set the plays
    /// against the collection added. `None` until the first answer.
    pub(crate) listening_stats: Option<ListeningStats>,
    /// The genres of the tracks played, as far as TIDAL was asked: what
    /// the stats' genres are counted from. Empty until the stats are
    /// first opened ([`AppModel::load_track_genres`]).
    pub(crate) track_genres: crate::tidal::play_stats::TrackGenres,
    /// Whether the genres are being asked for, so that they are not
    /// asked for twice at once.
    pub(crate) track_genres_loading: bool,
    /// For the list of the stats on show, if it ranks tracks: what is said
    /// under each track's title, its artist and what ranked it, in the
    /// order of [`track_list_arc`](Self::track_list_arc).
    pub(crate) stats_list_notes: Option<Arc<[String]>>,
    /// The track the user last chose to play, by clicking it, until a play
    /// starts: that play was picked if it is of this track, and brought by
    /// the queue otherwise.
    pub(crate) picked_track_id: Option<String>,
    /// The tracks of the active track-list view, rendered by
    /// [`AppModel::track_list`] (only the rows in view are built) and shared
    /// with `PlayTrackList`/`ShufflePlay` messages.
    pub(crate) track_list_arc: Arc<[Track]>,
    /// Whether the history search/filter bar is visible
    pub(crate) history_filter_visible: bool,
    /// Current filter query for the history view (local, client-side only)
    pub(crate) history_filter_query: String,
    /// Whether the favorite tracks search/filter bar is visible
    pub(crate) favorite_tracks_filter_visible: bool,
    /// Current filter query for the favorite tracks view (local, client-side only)
    pub(crate) favorite_tracks_filter_query: String,
    /// Current window width in logical pixels (updated on resize).
    /// Used to scale text truncation limits proportionally.
    pub(crate) window_width: f32,
    /// tidlers' background worker that reports finished listens to TIDAL,
    /// so plays show up in Recently Played and count for recommendations
    /// and royalties.  Queuing never blocks playback.
    pub(crate) play_reporter: tidlers::client::api::events::PlaybackReporter,
    /// Bookkeeping for the currently-playing track's TIDAL play session.
    /// Opened when a track starts, updated on every tick, finalised and
    /// sent to `play_reporter` when the track ends or is replaced.
    pub(crate) current_play: Option<InProgressPlay>,
    /// Keyboard shortcut bindings for the header menu bar (standalone mode only).
    #[cfg(not(feature = "panel-applet"))]
    pub(crate) menu_key_binds: HashMap<KeyBind, TidalMenuAction>,
}

impl AppModel {
    /// Set the tracks of the active track-list view. Call when entering a
    /// track-list view or when its data changes; a new list also resets the
    /// rows [`FixedHeightList`](crate::views::components::FixedHeightList)
    /// kept for the previous one.
    pub(crate) fn set_track_list(&mut self, tracks: Vec<Track>) {
        self.track_list_arc = tracks.into();
    }
}

/// A view to go back to, and where its list was scrolled.
///
/// Leaving a view drops its list from the widget tree, and iced forgets
/// the list's scroll position with it, so going back would land at the
/// top. The offset is kept here instead and asked for again on the way
/// back (see `AppModel::handle_navigate_back`).
#[derive(Debug, Clone, PartialEq)]
pub struct NavEntry {
    /// The view to go back to.
    pub view: ViewState,
    /// How far its list was scrolled when it was left, in pixels from the top.
    pub list_offset: f32,
}

/// What the "Add to playlist" picker is adding, and its new-playlist form.
#[derive(Debug, Clone, Default)]
pub struct AddToPlaylist {
    /// The track or video to add.
    pub track: Track,
    /// The playlist the picker was opened from, which it doesn't offer.
    pub exclude: Option<String>,
    /// The new playlist's name, as typed.
    pub new_name: String,
    /// Whether the new playlist is public. Private until the user says so.
    pub new_public: bool,
}

/// Current view state for the popup
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewState {
    /// Initial loading state
    Loading,
    /// Login required - show auth prompt
    Login,
    /// Waiting for OAuth completion
    AwaitingOAuth,
    /// Main collection view with categories
    Main,
    /// Search view
    Search,
    /// Mixes & Radio list view
    Mixes,
    /// Mix detail view (showing tracks in a mix)
    MixDetail,
    /// Playlists list view
    Playlists,
    /// Playlist detail view
    PlaylistDetail,
    /// Albums list view
    Albums,
    /// Album detail view
    AlbumDetail,
    /// Artist detail view
    ArtistDetail,
    /// Track radio view (similar tracks based on a seed track)
    TrackRadio,
    /// Lyrics view for a specific track (synced or plain).
    Lyrics,
    /// Credits view for a specific track (per-role contributors + catalog info).
    Credits,
    /// Track detail view (recommendations: more albums by artist, related albums, related artists)
    TrackDetail,
    /// Explore (TIDAL browse pages: featured, genres, moods, decades)
    Explore,
    /// Favorite tracks view
    FavoriteTracks,
    /// Feed view (new releases from followed artists)
    Feed,
    /// Play history view (locally tracked recently played tracks)
    History,
    /// Followed artists (Profiles) view
    Profiles,
    /// Listening stats view (counted locally from the play history)
    Stats,
    /// One of the lists of the stats, a page of its own under the stats view
    StatsList(crate::tidal::play_stats::StatsList),
    /// Settings view
    Settings,
    /// Share prompt dialog (track_id, track_title, album_id, album_title, is_video)
    SharePrompt(String, String, Option<String>, Option<String>, bool),
    /// "Add to playlist" picker for the track in `AppModel::add_to_playlist`
    AddToPlaylist,
}

#[cfg(test)]
mod handle_cache_tests {
    use super::{HandleCache, IMAGE_RETRY_AFTER};
    use cosmic::widget::image::Handle;
    use std::time::{Duration, Instant};
    use tokio::sync::mpsc::{Receiver, channel};

    fn cache(queue: usize) -> (HandleCache, Receiver<String>) {
        let (tx, rx) = channel(queue);
        let mut cache = HandleCache::new(8);
        cache.set_request_tx(tx);
        (cache, rx)
    }

    fn asked(rx: &mut Receiver<String>) -> Vec<String> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn pixel() -> Handle {
        Handle::from_rgba(1, 1, vec![0; 4])
    }

    #[test]
    fn a_missing_picture_is_asked_for_once_however_often_its_row_is_built() {
        let (cache, mut rx) = cache(8);
        for _ in 0..5 {
            assert!(cache.get_or_request("a").is_none());
        }
        assert_eq!(asked(&mut rx), ["a"]);
    }

    #[test]
    fn rows_ask_again_once_a_load_has_ended() {
        let (mut cache, mut rx) = cache(8);
        cache.get_or_request("a");
        cache.get_or_request("b");
        assert_eq!(asked(&mut rx), ["a", "b"]);

        // "a" arrives. "b" may have been turned away, so it asks again;
        // "a" is there and does not.
        cache.insert("a".into(), pixel());
        assert!(cache.get_or_request("a").is_some());
        cache.get_or_request("b");
        cache.get_or_request("b");
        assert_eq!(asked(&mut rx), ["b"]);
    }

    #[test]
    fn an_ask_the_queue_had_no_room_for_is_made_again() {
        let (cache, mut rx) = cache(1);
        cache.get_or_request("a");
        cache.get_or_request("b");
        assert_eq!(asked(&mut rx), ["a"]);
        cache.get_or_request("b");
        assert_eq!(asked(&mut rx), ["b"]);
    }

    #[test]
    fn a_picture_that_failed_is_left_alone_for_a_while_and_then_asked_for() {
        let (mut cache, mut rx) = cache(8);
        let failed_at = Instant::now();
        cache.get_or_request_at("a", failed_at);
        assert_eq!(asked(&mut rx), ["a"]);
        cache.note_failed("a".into(), failed_at);

        let soon = failed_at + IMAGE_RETRY_AFTER - Duration::from_secs(1);
        cache.get_or_request_at("a", soon);
        // Its failing lets the others ask, as any load ending does.
        cache.get_or_request_at("b", soon);
        assert_eq!(asked(&mut rx), ["b"]);

        cache.get_or_request_at("a", failed_at + IMAGE_RETRY_AFTER);
        assert_eq!(asked(&mut rx), ["a"]);
    }

    #[test]
    fn a_picture_that_arrives_after_failing_is_no_longer_failed() {
        let (mut cache, mut rx) = cache(8);
        let now = Instant::now();
        cache.note_failed("a".into(), now);
        cache.insert("a".into(), pixel());
        assert!(cache.get_or_request_at("a", now).is_some());
        // Evicted later, it is asked for like any other.
        for i in 0..8 {
            cache.insert(format!("other{i}"), pixel());
        }
        assert!(cache.get_or_request_at("a", now).is_none());
        assert_eq!(asked(&mut rx), ["a"]);
    }
}

#[cfg(test)]
mod wheel_volume_tests {
    use super::{DISCRETE_REPEAT_WINDOW, WheelVolume};
    use crate::views::components::VOLUME_STEP;
    use cosmic::iced::mouse::ScrollDelta;
    use std::time::{Duration, Instant};

    fn lines(y: f32) -> ScrollDelta {
        ScrollDelta::Lines { x: 0.0, y }
    }

    #[test]
    fn a_notch_is_one_step() {
        let mut w = WheelVolume::default();
        assert_eq!(w.steps(lines(1.0), Instant::now()), VOLUME_STEP);
    }

    #[test]
    fn a_notch_is_signed_and_scales() {
        let mut w = WheelVolume::default();
        assert_eq!(w.steps(lines(-2.0), Instant::now()), -2.0 * VOLUME_STEP);
    }

    #[test]
    fn the_duplicate_of_a_notch_is_discarded() {
        // The pair `mouse_area` publishes, at the spacing the journal shows.
        let mut w = WheelVolume::default();
        let now = Instant::now();
        assert_eq!(w.steps(lines(1.0), now), VOLUME_STEP);
        assert_eq!(w.steps(lines(1.0), now + Duration::from_millis(15)), 0.0);
    }

    #[test]
    fn two_notches_are_two_steps_even_though_each_arrives_twice() {
        let mut w = WheelVolume::default();
        let now = Instant::now();
        let applied: f32 = [
            w.steps(lines(1.0), now),
            w.steps(lines(1.0), now + Duration::from_millis(15)),
            w.steps(lines(1.0), now + Duration::from_millis(600)),
            w.steps(lines(1.0), now + Duration::from_millis(612)),
        ]
        .iter()
        .sum();
        assert_eq!(applied, 2.0 * VOLUME_STEP);
    }

    #[test]
    fn a_deliberate_notch_after_the_window_still_counts() {
        let mut w = WheelVolume::default();
        let now = Instant::now();
        assert_eq!(w.steps(lines(1.0), now), VOLUME_STEP);
        assert_eq!(w.steps(lines(1.0), now + DISCRETE_REPEAT_WINDOW), VOLUME_STEP);
    }

    #[test]
    fn reversing_direction_is_never_a_duplicate() {
        let mut w = WheelVolume::default();
        let now = Instant::now();
        assert_eq!(w.steps(lines(1.0), now), VOLUME_STEP);
        assert_eq!(w.steps(lines(-1.0), now + Duration::from_millis(5)), -VOLUME_STEP);
    }

    #[test]
    fn a_trackpad_scales_pixels_to_a_fraction_of_a_step() {
        let mut w = WheelVolume::default();
        let now = Instant::now();
        assert_eq!(w.steps(ScrollDelta::Pixels { x: 0.0, y: 15.0 }, now), VOLUME_STEP);
        assert_eq!(w.steps(ScrollDelta::Pixels { x: 0.0, y: 7.5 }, now), VOLUME_STEP / 2.0);
    }

    #[test]
    fn horizontal_scrolling_leaves_the_volume_alone() {
        let mut w = WheelVolume::default();
        let now = Instant::now();
        assert_eq!(w.steps(ScrollDelta::Pixels { x: 999.0, y: 0.0 }, now), 0.0);
        assert_eq!(w.steps(ScrollDelta::Lines { x: 999.0, y: 0.0 }, now), 0.0);
    }
}
