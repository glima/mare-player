// SPDX-License-Identifier: GPL-3.0-only

//! Application messages for Maré Player.
//!
//! This module defines all the messages that can be sent to update the application state.

use std::sync::Arc;

use cosmic::iced::core::window::Screenshot;
use cosmic::iced::window::Id;
use cosmic::surface;
use tokio::sync::Mutex;

use crate::config::{AudioQuality, Config, LogLevel, SortKey};
use crate::handlers::data::playlists::PlaylistAdd;
use crate::tidal::auth::{LoginRequest, UserProfile};
use crate::tidal::client::{PlaybackFailure, PlaybackUrl};
use crate::tidal::models::{
    Album, Artist, ExplorePage, ExploreTarget, FeedActivity, Mix, PlaybackSource, Playlist, SearchCategory, SearchResults, Track,
};
use crate::tidal::mpris::{MprisCommand, MprisHandle};

/// Result type for MPRIS service initialization.
///
/// Carries the handle for updating MPRIS metadata/state and a receiver
/// for playback commands sent by external media controllers.
pub type MprisStartResult = Result<(MprisHandle, Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<MprisCommand>>>), String>;

/// Application messages for state updates
#[derive(Debug, Clone)]
pub enum Message {
    // Popup management (panel-applet mode) / window lifecycle (standalone mode)
    /// Toggle the popup window visibility (applet) or raise the window (standalone).
    TogglePopup,
    /// Popup window was closed (applet only; no-op in standalone mode).
    PopupClosed(Id),
    /// A window got its first configure from the compositor (applet: the
    /// popup, if it is this one; no-op in standalone mode).
    PopupOpened(Id),

    // Subscription/background events
    /// Subscription channel event (used for startup)
    SubscriptionChannel,
    /// A no-op. Used by fire-and-forget cache writes and by view-cache reads
    /// that miss, which have no UI effect.
    Noop,
    /// Persisted play history finished loading from the cache database.
    PlayHistoryLoaded(Vec<crate::tidal::play_history::HistoryEntry>),
    /// The database has counted the stats the stats view asked for.
    StatsLoaded(crate::cache::plays::PlayStats),
    /// The genres of the tracks played, as far as they are known now:
    /// those kept from before, and those TIDAL was just asked for.
    TrackGenresLoaded(crate::tidal::play_stats::TrackGenres),
    /// Configuration was updated
    UpdateConfig(Config),

    // Authentication
    /// Start the login flow
    StartLogin,
    /// The PKCE authorize URL is ready (or the flow failed to start)
    LoginUrlReceived(Result<LoginRequest, String>),
    /// Open the TIDAL authorize URL in the browser
    OpenLoginUrl,
    /// The user edited the pasted redirect URL
    LoginRedirectUrlChanged(String),
    /// Exchange the pasted redirect URL for tokens
    SubmitLoginRedirectUrl,
    /// The login callback service started (or failed to)
    LoginUriServiceStarted(Result<Arc<Mutex<tokio::sync::mpsc::UnboundedReceiver<String>>>, String>),
    /// The browser handed us a `tidal://login/auth?code=…` URI
    LoginCallbackUri(String),
    /// The login flow completed: who signed in, or why it failed.
    LoginComplete(Result<UserProfile, String>),
    /// A session restore was attempted: who the restored session is for,
    /// `None` if there was no session to restore, or why it failed.
    SessionRestored(Result<Option<UserProfile>, String>),
    /// Log out the user
    Logout,

    // Navigation
    /// Show the main collection view
    ShowMain,
    /// Show the search view
    ShowSearch,
    /// Show the settings view
    ShowSettings,
    /// Show the play history view
    ShowHistory,
    /// Show the listening stats view
    ShowStats,
    /// Open one of the lists of the stats, from the stats view
    ShowStatsList(crate::tidal::play_stats::StatsList),
    /// Toggle the history search/filter bar visibility
    ToggleHistoryFilter,
    /// History filter query text changed (local client-side filter)
    HistoryFilterChanged(String),
    /// Toggle the favorite tracks search/filter bar visibility
    ToggleFavoriteTracksFilter,
    /// Favorite tracks filter query text changed (local client-side filter)
    FavoriteTracksFilterChanged(String),
    /// A favourite tracks sort button was pressed (see `ListSort::pressed`)
    SortFavoriteTracks(SortKey),
    /// A favourite albums sort button was pressed (see `ListSort::pressed`)
    SortFavoriteAlbums(SortKey),
    /// A followed artists sort button was pressed (see `ListSort::pressed`)
    SortFollowedArtists(SortKey),
    /// A playlists sort button was pressed (see `ListSort::pressed`)
    SortPlaylists(SortKey),
    /// A mixes sort button was pressed (see `ListSort::pressed`)
    SortMixes(SortKey),
    /// Show the mixes & radio view
    ShowMixes,
    /// Show the feed view (new releases from followed artists)
    ShowFeed,
    /// Show the Explore view (TIDAL browse: featured/genres/moods/decades)
    ShowExplore,
    /// Show the playlists list
    ShowPlaylists,
    /// Show the albums list
    ShowAlbums,
    /// Show favorite tracks
    ShowFavoriteTracks,
    /// Show the followed artists (profiles) view
    ShowProfiles,
    /// Show mix detail (mix_id, mix_name)
    ShowMixDetail(String, String),
    /// Show playlist detail (playlist_uuid, playlist_name)
    ShowPlaylistDetail(String, String),
    /// Show album detail (from favorites list where we already have the Album)
    ShowAlbumDetail(Album),
    /// Show album detail by ID (from now-playing bar or artist view)
    ShowAlbumDetailById(String),
    /// Show artist detail by ID (from now-playing bar or track list)
    ShowArtistDetail(String),
    /// Navigate back by popping the navigation stack
    NavigateBack,

    // Feed (new releases from followed artists)
    /// Load feed activities
    LoadFeed,
    /// Feed activities loaded
    FeedLoaded(Result<Vec<FeedActivity>, String>),

    // Explore (TIDAL browse pages)
    /// Load an Explore page by slug, pushing the current one onto the
    /// in-view back stack (genres/moods/decades drill down recursively).
    LoadExplorePage(String),
    /// An Explore page finished loading.
    ExploreLoaded(Result<ExplorePage, String>),
    /// Activate an Explore card/promo target (album/playlist/artist/mix/page).
    OpenExploreTarget(ExploreTarget),
    /// Pop one level off the Explore back stack (in-view back button).
    ExploreBack,

    // Mixes & Radio
    /// Load user mixes from home feed
    LoadMixes,
    /// Mixes loaded from home feed
    MixesLoaded(Result<Vec<Mix>, String>),
    /// Mix tracks loaded
    MixTracksLoaded(Result<Vec<Track>, String>),

    // Track Radio
    /// Show track radio view for a specific track
    ShowTrackRadio(Track),
    /// Radio request generation, seed id and result. `Ok(None)` means TIDAL
    /// has no mix for the seed; a present `(mix_id, tracks)` carries attribution.
    TrackRadioLoaded(u64, String, Result<Option<(String, Vec<Track>)>, String>),

    // Track Lyrics
    /// Open the lyrics view for a specific track and kick off the fetch.
    ShowLyrics(Track),
    /// Lyrics fetch completed (`Ok(TrackLyrics::default())` for tracks
    /// with no lyrics; only `Err` for genuine network/parse failures).
    TrackLyricsLoaded(Result<crate::tidal::models::TrackLyrics, String>),
    /// Background availability check for the now-playing track finished:
    /// `(track_id, has_lyrics)`. Drives whether the now-playing bar shows the
    /// lyrics icon.
    NowPlayingLyricsChecked(String, bool),

    // Track Credits
    /// Open the credits view for a specific track and kick off the fetch.
    ShowCredits(Track),
    /// Credits fetch completed (`Ok(TrackCredits::default())` for tracks with
    /// no credits; only `Err` for genuine network/parse failures).
    TrackCreditsLoaded(Result<crate::tidal::models::TrackCredits, String>),

    // Track Detail (recommendations from a track)
    /// Show track detail view (more albums by artist, related albums, related artists)
    ShowTrackDetail(Track),
    /// More albums by the track's artist loaded
    TrackDetailArtistAlbumsLoaded(Result<Vec<Album>, String>),
    /// Similar/related artists loaded
    TrackDetailRelatedArtistsLoaded(Result<Vec<Artist>, String>),
    /// Related albums (one per similar artist) loaded
    TrackDetailRelatedAlbumsLoaded(Result<Vec<Album>, String>),

    // Profiles (followed artists)
    /// Load followed artists
    LoadProfiles,
    /// Followed artists loaded
    ProfilesLoaded(Result<Vec<Artist>, String>),

    // Search
    /// Search query text changed
    SearchQueryChanged(String),
    /// Perform search immediately
    PerformSearch,
    /// Perform search after debounce (version number for debouncing)
    PerformSearchDebounced(u64),
    /// Search completed with results
    SearchComplete(Result<SearchResults, String>),
    /// Show one search category in full (`Some`) or the Top overview (`None`)
    SelectSearchCategory(Option<SearchCategory>),
    /// Fetch the next page of a search category
    LoadMoreSearchResults(SearchCategory),
    /// A search category page loaded: (query, category, offset, page)
    MoreSearchResultsLoaded(String, SearchCategory, usize, Result<SearchResults, String>),

    // Playlists
    /// Load user playlists
    LoadPlaylists,
    /// Playlists loaded
    PlaylistsLoaded(Result<Vec<Playlist>, String>),
    /// Playlist tracks loaded
    PlaylistTracksLoaded(Result<Vec<Track>, String>),
    /// Kick off background generation of 2×2 album-art grid thumbnails for all playlists
    GeneratePlaylistThumbnails,
    /// A playlist's composite grid thumbnail has been generated (uuid, width, height, rgba_pixels)
    PlaylistThumbnailGenerated(String, u32, u32, Vec<u8>),

    // Albums
    /// Load user albums
    LoadAlbums,
    /// Albums loaded
    AlbumsLoaded(Result<Vec<Album>, String>),
    /// Album tracks loaded
    AlbumTracksLoaded(Result<Vec<Track>, String>),
    /// Album info loaded (when navigating by ID)
    AlbumInfoLoaded(Result<Album, String>),
    /// Album review text loaded (fetched separately; many albums have none)
    AlbumReviewLoaded(Result<String, String>),

    // Artist detail
    /// Artist info loaded (full detail with bio, picture, etc.)
    ArtistInfoLoaded(Result<Artist, String>),
    /// Artist top tracks loaded
    ArtistTopTracksLoaded(Result<Vec<Track>, String>),
    /// Artist albums (discography) loaded
    ArtistAlbumsLoaded(Result<Vec<Album>, String>),
    /// Artist music videos loaded (playable tracks with `is_video`)
    ArtistVideosLoaded(Result<Vec<Track>, String>),

    // Favorite tracks
    /// Load favorite tracks
    LoadFavoriteTracks,
    /// Favorite tracks loaded
    FavoriteTracksLoaded(Result<Vec<Track>, String>),
    /// Toggle favorite status for a track
    ToggleFavorite(Track),
    /// Result of toggling favorite (track, is_now_favorite)
    FavoriteToggled(Result<(Track, bool), String>),
    /// Make someone else's playlist a favourite, or stop it being one
    /// (uuid, title)
    ToggleFavoritePlaylist(String, String),
    /// Result of toggling a playlist favourite (uuid, title, is_now_favorite)
    FavoritePlaylistToggled(Result<(String, String, bool), String>),
    /// Toggle favorite status for an album
    ToggleFavoriteAlbum(Album),
    /// Result of toggling album favorite (album, is_now_favorite)
    FavoriteAlbumToggled(Result<(Album, bool), String>),
    /// Toggle follow status for an artist
    ToggleFollowArtist(Artist),
    /// Result of toggling artist follow (artist, is_now_followed)
    FollowArtistToggled(Result<(Artist, bool), String>),

    // Track actions
    /// Play a list of tracks starting from a specific index, with optional
    /// container source (album/playlist/mix/etc.).  The source feeds both
    /// the now-playing bar's display label and TIDAL play attribution.
    PlayTrackList(Arc<[Track]>, usize, Option<PlaybackSource>),
    /// Shuffle and play a list of tracks, with optional container source.
    ShufflePlay(Arc<[Track]>, Option<PlaybackSource>),
    /// Play next track in queue
    NextTrack,
    /// Play previous track in queue
    PreviousTrack,
    /// Toggle shuffle mode (used by MPRIS SetShuffle; not directly used in UI)
    ToggleShuffle,
    /// Set loop/repeat mode to a specific value (used by MPRIS SetLoopStatus)
    SetLoopStatus(crate::tidal::mpris::LoopStatus),
    /// Cycle through playback modes: Off → Shuffle → Repeat All → Repeat Track → Off.
    /// This is the single UI-facing action that manages both shuffle and loop status.
    CyclePlaybackMode,

    // Playback control
    /// Toggle play/pause
    TogglePlayPause,
    /// Stop playback
    StopPlayback,
    /// Toggle the video pop-out: play the video in a separate child window
    /// (panel-applet only), or close it and return to inline theater mode.
    ToggleVideoWindow,
    /// A raw event line from the popped-out video child's stdout
    /// (`position <s>`, `eos`, or `closed`).
    VideoWindowEvent(String),
    /// Seek to position (0.0 to 100.0 percent) - debounced
    SeekTo(f64),
    /// Execute debounced seek (version)
    SeekDebounced(u64),
    /// Playback resolution generation and result for an audio track.
    PlaybackUrlReceived(u64, Result<(Track, PlaybackUrl), PlaybackFailure>),
    /// Playback resolution generation and HLS result for a music video.
    VideoUrlReceived(u64, Result<(Track, String), PlaybackFailure>),
    /// Pointer interaction over the video surface — reveals the overlay
    /// controls (which auto-hide again after a few idle seconds).
    VideoInteraction,
    /// Preload the next track for gapless playback
    PreloadNextTrack,
    /// Debounced playback-URL resolution: carries the request version so a
    /// burst of rapid skips collapses into one TIDAL request.
    ResolvePlaybackDebounced(u64),
    /// Preload URL received for gapless playback
    PreloadUrlReceived(Result<(Track, PlaybackUrl), PlaybackFailure>),
    /// Periodic playback tick — updates position, processes engine events,
    /// and hides the volume bar after a timeout.
    PlaybackTick,

    // Error handling
    /// Clear the current error message
    ClearError,
    /// The current view's list scrolled to this offset
    ListScrolled(f32),
    /// Clear the green note banner
    ClearNote,
    /// The startup check for a newer release finished
    UpdateChecked(Result<Option<crate::update_check::AvailableUpdate>, String>),
    /// Open the available update's release notes
    OpenReleaseNotes,
    /// Hide the update banner for the rest of this run
    DismissUpdate,
    /// Turn the check for a newer release on or off
    SetCheckForUpdates(bool),

    // Image loading
    /// Image loaded (url, width, height, rgba_pixels)
    ImageLoaded(String, u32, u32, Vec<u8>),
    /// The image at this URL could not be loaded: fetched, or decoded.
    ImageLoadFailed(String),
    /// Request to load an image (url)
    LoadImage(String),

    // Sharing (song.link integration)
    /// Show share prompt for current track
    ShowSharePrompt(Track),
    /// Share a track: audio via song.link, a music video via a direct TIDAL
    /// video link (song.link doesn't index videos). (track_id, track_title, is_video)
    ShareTrack(String, String, bool),
    /// Share an album via song.link (album_id, album_title)
    ShareAlbum(String, String),
    /// Cancel share dialog
    CancelShare,

    // Adding to playlists
    /// Open the "Add to playlist" picker for a track or video
    ShowAddToPlaylist(Track),
    /// The picker's new-playlist name was edited
    NewPlaylistNameChanged(String),
    /// The picker's new playlist was made public (`true`) or private
    NewPlaylistPublicChanged(bool),
    /// Add the picker's track to one of the user's playlists (uuid)
    AddToPlaylist(String),
    /// Create the picker's new playlist with its track in it
    CreatePlaylistWithTrack,
    /// Adding to a playlist finished
    AddedToPlaylist(Result<PlaylistAdd, String>),
    /// Ask to confirm deleting the open playlist
    AskDeletePlaylist,
    /// Keep the open playlist after all
    CancelDeletePlaylist,
    /// Delete the playlist awaiting confirmation
    DeletePlaylist,
    /// Deleting a playlist finished: its (uuid, title), or why not
    PlaylistDeleted(Result<(String, String), String>),

    // Settings
    /// Set audio quality preference
    SetAudioQuality(AudioQuality),
    /// Set the console/journal log verbosity
    SetLogLevel(LogLevel),
    /// Clear the local play history
    ClearHistory,

    // MPRIS D-Bus integration
    /// MPRIS service started
    MprisServiceStarted(MprisStartResult),
    /// The embedded cache database finished opening at startup (`None` if it
    /// failed to open, in which case caching is disabled for the session).
    CacheDbReady(Result<crate::cache::Db, String>),
    /// MPRIS command received
    MprisCommand(MprisCommand),

    // Volume control
    /// Adjust volume by delta (positive = up, negative = down)
    AdjustVolume(f32),
    /// A scroll event over a volume control, before it becomes a step.
    /// See [`WheelVolume`](crate::state::WheelVolume) for why the raw delta
    /// travels rather than a ready-made adjustment.
    VolumeScroll(cosmic::iced::mouse::ScrollDelta),
    /// Set volume to an absolute level (0.0 to 1.0)
    SetVolume(f32),
    /// Toggle the volume popup (standalone mode only)
    ToggleVolumePopup,
    /// Close the volume popup (standalone mode only, e.g. click-away)
    CloseVolumePopup,

    // Screenshot
    /// Capture a screenshot of the applet window (Ctrl+Shift+S).
    TakeScreenshot,
    /// A screenshot has been captured; encode it to PNG and save to disk.
    ScreenshotCaptured(Screenshot),

    // Debug / API discovery
    /// Probe the TIDAL Feed page endpoint and dump the raw JSON structure.
    ProbeFeedPage,
    /// Result of the feed page probe.
    FeedProbeResult(Result<String, String>),

    // Wayland surface actions (used by responsive_menu_bar for popup menus)
    /// Forward a surface action to the COSMIC runtime (menu popups on Wayland).
    /// The action is generic over the message type a popup's view produces,
    /// which for our popups is this enum.
    Surface(surface::Action<Message>),
}
