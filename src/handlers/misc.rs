// SPDX-License-Identifier: GPL-3.0-only

//! Miscellaneous message handlers for Maré Player.
//!
//! This module handles configuration updates, error management,
//! image loading, sharing (song.link), MPRIS integration, and
//! in-app screenshot capture (**Ctrl+Shift+S**).

use std::sync::Arc;

use crate::config::{AudioQuality, Config, LogLevel};
use crate::image_cache::{IMAGE_RENDER_MAX_PX, make_circular};
use crate::messages::{Message, MprisStartResult};
use crate::state::{AppModel, ViewState};
use crate::tidal::models::Track;
use crate::tidal::mpris::{
    LoopStatus, MprisCommand, MprisMetadata, MprisPlaybackStatus, MprisState, MprisTrackEntry, track_object_path,
};
use crate::tidal::player::PlaybackState;
use cosmic::cosmic_config::CosmicConfigEntry;

use cosmic::prelude::*;

/// Load the play history from the cache database, most-recent first. Run
/// when the database finishes opening.
pub(crate) async fn load_play_history(db: &crate::cache::Db) -> Vec<crate::tidal::play_history::HistoryEntry> {
    use crate::tidal::play_history::HistoryEntry;
    let rows = db.get_history().await;
    rows.into_iter().map(|(row, played_at_ms)| HistoryEntry { track: track_from_row(row), played_at_ms }).collect()
}

/// A track as the database keeps one that was played.
pub(crate) fn track_row(track: &Track) -> crate::cache::plays::TrackRow {
    crate::cache::plays::TrackRow {
        id: track.id.clone(),
        title: track.title.clone(),
        duration_s: track.duration,
        track_number: track.track_number,
        artist_id: track.artist_id.clone(),
        artist_name: track.artist_name.clone(),
        album_id: track.album_id.clone(),
        album_name: track.album_name.clone(),
        cover_url: track.cover_url.clone(),
        explicit: track.explicit,
        audio_quality: track.audio_quality.clone(),
        is_video: track.is_video,
    }
}

/// A track read back from the database. When it was hearted is not kept
/// there: that is the favourites' to say.
pub(crate) fn track_from_row(row: crate::cache::plays::TrackRow) -> Track {
    Track {
        id: row.id,
        title: row.title,
        duration: row.duration_s,
        track_number: row.track_number,
        artist_name: row.artist_name,
        artist_id: row.artist_id,
        album_name: row.album_name,
        album_id: row.album_id,
        cover_url: row.cover_url,
        explicit: row.explicit,
        audio_quality: row.audio_quality,
        is_video: row.is_video,
        added_at: None,
    }
}

/// A play's source as the database keeps it: the kind under its
/// [`log_name`](crate::tidal::models::PlaybackSourceKind::log_name). `None`
/// for a source that is no container (the favourites, the history, search).
pub(crate) fn source_row(source: &crate::tidal::models::PlaybackSource) -> Option<crate::cache::plays::PlaySource> {
    let kind = source.kind.log_name()?.to_string();
    Some(crate::cache::plays::PlaySource { kind, id: source.id.clone(), name: source.display_name.clone() })
}

/// How much of each of the stats' lists the database is asked for.
pub(crate) fn stats_limits() -> crate::cache::plays::StatsLimits {
    use crate::tidal::play_stats::{CANDIDATES, DIVE_MIN_TRACKS, DIVES_LIMIT, LIST_ROWS, RANKED_MIN};
    crate::cache::plays::StatsLimits {
        rows: u32::try_from(LIST_ROWS).unwrap_or(u32::MAX),
        candidates: CANDIDATES,
        dives: DIVES_LIMIT,
        dive_min_tracks: DIVE_MIN_TRACKS,
        ranked_min: RANKED_MIN,
    }
}

/// The stats as the view is given them: what the database counted, as the
/// player's types, each list cut to the rows it has
/// ([`LIST_ROWS`](crate::tidal::play_stats::LIST_ROWS)). The lists that
/// set the plays against the collection are not the database's to make,
/// and are left empty; so are the genres, which are TIDAL's to name.
pub(crate) fn stats_from_rows(rows: crate::cache::plays::PlayStats) -> crate::tidal::play_stats::ListeningStats {
    use crate::tidal::models::PlaybackSourceKind;
    use crate::tidal::play_stats::{
        AlbumTally, ArtistTally, Candidates, Dive, LIST_ROWS, ListeningStats, RankedTracks, SourceTally, date_of_day,
    };
    let tally = |artist: crate::cache::plays::ArtistCount| ArtistTally {
        artist_id: artist.artist_id,
        name: artist.name,
        cover_url: artist.cover_url,
        tracks: artist.tracks,
        plays: artist.plays,
    };
    let ranked = |tracks: Vec<crate::cache::plays::TrackCount>| {
        RankedTracks::new(tracks.into_iter().map(|counted| (track_from_row(counted.track), counted.count)))
    };
    let candidates =
        Candidates { tracks: ranked(rows.most_played), artists: rows.most_played_artists.into_iter().map(tally).collect() };
    ListeningStats {
        tracks: rows.tracks,
        artists: rows.artists,
        albums: rows.albums,
        listened_ms: rows.listened_ms,
        since: rows.first_day.and_then(date_of_day),
        by_hour: rows.by_hour,
        most_played: candidates.tracks.first(LIST_ROWS),
        most_skipped: ranked(rows.most_skipped),
        top_artists: candidates.artists.iter().take(LIST_ROWS).cloned().collect(),
        explored: rows.most_explored_artists.into_iter().map(tally).collect(),
        top_albums: rows
            .top_albums
            .into_iter()
            .map(|album| AlbumTally {
                album_id: album.album_id,
                title: album.title,
                artist_name: album.artist_name,
                cover_url: album.cover_url,
                plays: album.plays,
            })
            .collect(),
        // What was played from a track's radio has no page to open by its
        // id alone, and is left out; so is a kind this version does not
        // know.
        sources: rows
            .sources
            .into_iter()
            .filter_map(|counted| {
                let kind = PlaybackSourceKind::from_log_name(&counted.source.kind)
                    .filter(|kind| *kind != PlaybackSourceKind::TrackRadio)?;
                Some(SourceTally {
                    kind,
                    id: counted.source.id,
                    name: counted.source.name,
                    cover_url: counted.cover_url,
                    plays: counted.plays,
                })
            })
            .collect(),
        dives: rows
            .dives
            .into_iter()
            .filter_map(|dive| Some(Dive { day: date_of_day(dive.day)?, artist: tally(dive.artist) }))
            .collect(),
        candidates,
        track_plays: rows.track_plays.into(),
        ..ListeningStats::default()
    }
}

/// How many image loads may be in flight at once.
pub(crate) const MAX_IMAGE_LOADS_IN_FLIGHT: usize = 24;

impl AppModel {
    /// Handle subscription channel event (startup)
    pub fn handle_subscription_channel(&mut self) -> Task<cosmic::Action<Message>> {
        // Try to restore session on startup
        if !self.session_restore_attempted {
            self.session_restore_attempted = true;
            return self.restore_session();
        }
        Task::none()
    }

    /// Handle config update
    pub fn handle_update_config(&mut self, config: Config) {
        self.config = config;
    }

    /// Handle clear error message
    pub fn handle_clear_error(&mut self) {
        self.error_message = None;
    }

    /// Handle load image request
    pub fn handle_load_image(&mut self, url: String) -> Task<cosmic::Action<Message>> {
        // Skip if already loaded or pending
        if self.loaded_images.contains_key(&url) || self.pending_image_loads.contains(&url) {
            return Task::none();
        }
        // Every load holds the cache connection for a read and then lands a
        // decoded handle on the update loop, so the number in flight is the
        // number of frames the user waits. A row that is turned away here
        // asks again when a load ends (`HandleCache::get_or_request`), and
        // there is one to end: the limit is only reached with loads in
        // flight. So refusing costs a wait, not an image.
        if self.pending_image_loads.len() >= MAX_IMAGE_LOADS_IN_FLIGHT {
            return Task::none();
        }
        self.pending_image_loads.insert(url.clone());
        let cache = self.image_cache.clone();
        let url_clone = url.clone();
        Task::perform(
            async move {
                // `get_or_load` has logged why, if it could not be fetched.
                let Some(cached) = cache.get_or_load(&url_clone).await else {
                    return Err(url_clone);
                };
                let raw = cached.data.to_vec();
                // Heavy image processing (decode + circular mask) runs here,
                // off the main thread.
                match make_circular(&raw, IMAGE_RENDER_MAX_PX) {
                    Ok(rgba) => Ok((url_clone, rgba.width, rgba.height, rgba.pixels)),
                    Err(e) => {
                        tracing::warn!("Failed to decode image {url_clone}: {e}");
                        Err(url_clone)
                    }
                }
            },
            |result| {
                cosmic::Action::App(match result {
                    Ok((url, width, height, pixels)) => Message::ImageLoaded(url, width, height, pixels),
                    Err(url) => Message::ImageLoadFailed(url),
                })
            },
        )
    }

    /// Handle image loaded (data is already circular-masked from the async task)
    pub fn handle_image_loaded(&mut self, url: String, width: u32, height: u32, pixels: Vec<u8>) {
        self.pending_image_loads.remove(&url);
        let handle = cosmic::widget::image::Handle::from_rgba(width, height, pixels);
        self.loaded_images.insert(url, handle);
    }

    /// An image could not be loaded. It is no longer on its way, and the rows
    /// that show it stop asking for it for a while: left as pending, it
    /// would be asked for on every frame and never answered (see
    /// [`HandleCache::note_failed`](crate::state::HandleCache::note_failed)).
    pub fn handle_image_load_failed(&mut self, url: String) {
        self.pending_image_loads.remove(&url);
        self.loaded_images.note_failed(url, std::time::Instant::now());
    }

    /// The cache database finished opening, or failed to. Open, it is
    /// given to the image cache and the play history it holds is read;
    /// failed, the error banner says what is not saved this session.
    pub fn handle_cache_db_ready(&mut self, result: Result<crate::cache::Db, String>) -> Task<cosmic::Action<Message>> {
        match result {
            Ok(db) => {
                tracing::info!("cache database ready");
                self.image_cache.set_db(db.clone());
                self.cache_db = Some(db.clone());
                // Load the play history the database holds.
                Task::perform(async move { load_play_history(&db).await }, |entries| {
                    cosmic::Action::App(Message::PlayHistoryLoaded(entries))
                })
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
                Task::none()
            }
        }
    }

    /// The play history the cache database holds was read. The view that
    /// waited for the database is shown what it has.
    pub fn handle_play_history_loaded(
        &mut self,
        entries: Vec<crate::tidal::play_history::HistoryEntry>,
    ) -> Task<cosmic::Action<Message>> {
        // Adopt the persisted history only if nothing has been recorded
        // yet this session, so we never clobber an in-session play that
        // happened during the brief window before the DB opened.
        if self.play_history.is_empty() && !entries.is_empty() {
            self.play_history.set_entries(entries);
        }
        // The database is open now: what waited for it can be shown.
        match self.view_state {
            ViewState::History => {
                self.rebuild_history_track_list();
                Task::none()
            }
            ViewState::Stats | ViewState::StatsList(_) => self.load_stats(),
            _ => Task::none(),
        }
    }

    /// Handle clear play history
    pub fn handle_clear_history(&mut self) {
        tracing::info!("Clearing play history");
        self.play_history.clear();
        self.clear_persisted_play_history();
        // Clear virtual list if currently on history view
        self.set_track_list(Vec::new());
    }

    /// Handle a console log-level change from Settings: persist it and apply it
    /// to the live tracing subscriber immediately (no restart needed).
    pub fn handle_set_log_level(&mut self, level: LogLevel) {
        tracing::info!("Setting console log level to {}", level.as_filter_str());
        self.config.log_level = level;
        self.save_config("log level");
        crate::logging::set_console_level(level);
    }

    /// Write the whole config to COSMIC's config store, logging (not
    /// failing) if that doesn't work. `what` names the change, for the log.
    pub(crate) fn save_config(&self, what: &str) {
        if let Ok(config_context) = cosmic::cosmic_config::Config::new(crate::config::SETTINGS_ID, Config::VERSION)
            && let Err(e) = self.config.write_entry(&config_context)
        {
            tracing::error!("Failed to save {what} config: {e}");
        }
    }

    /// A track or video has started, now: write the play. Says when it
    /// started, which with the track is the play's name.
    pub(crate) fn log_play_start(&mut self, track: &Track) -> i64 {
        let now = chrono::Local::now();
        let started_at_ms = now.timestamp_millis();
        self.log_play_start_at(track, started_at_ms, now.offset().local_minus_utc());
        started_at_ms
    }

    /// [`Self::log_play_start`], with the time it is and the time zone's
    /// seconds east of UTC.
    ///
    /// The play is written with what is known of it as it starts: the
    /// container the queue came from, the quality TIDAL served (which a
    /// video has none of), and whether this very track was picked
    /// ([`AppModel::picked_track_id`]). Writing is fire-and-forget, and a
    /// no-op while the database is not open or outside a tokio runtime.
    ///
    /// A start is not yet a play: a track goes into the history when its
    /// listen comes to count ([`AppModel::count_listen_in_history`]), and a
    /// skip never does. A video has no listen to time it, and goes in here.
    pub(crate) fn log_play_start_at(&mut self, track: &Track, started_at_ms: i64, utc_offset_s: i32) {
        if track.is_video {
            self.play_history.record(track, started_at_ms);
        }
        let picked = self.picked_track_id.take().is_some_and(|id| id == track.id);
        let play = crate::cache::plays::PlayStart {
            started_at_ms,
            utc_offset_s,
            source: self.playback_source.as_ref().and_then(source_row),
            quality: self.now_playing_quality.as_ref().filter(|_| !track.is_video).map(|served| served.quality.clone()),
            picked,
        };
        let Some(db) = self.cache_db.clone() else {
            return;
        };
        let row = track_row(track);
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move {
                    db.put_play_start(&row, &play).await;
                });
            }
            Err(_) => tracing::debug!("no tokio runtime; play not persisted"),
        }
    }

    /// The play of `track_id` that started at `started_at_ms` is over after
    /// `listened_ms`: write that (fire-and-forget, as
    /// [`Self::log_play_start`]).
    pub(crate) fn finish_logged_play(&self, track_id: &str, started_at_ms: i64, listened_ms: i64) {
        let Some(db) = self.cache_db.clone() else {
            return;
        };
        let track_id = track_id.to_string();
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move {
                    db.put_play_length(&track_id, started_at_ms, listened_ms).await;
                });
            }
            Err(_) => tracing::debug!("no tokio runtime; play length not persisted"),
        }
    }

    /// Delete all persisted plays (fire-and-forget). Pairs with
    /// [`PlayHistory::clear`](crate::tidal::play_history::PlayHistory::clear).
    pub(crate) fn clear_persisted_play_history(&self) {
        let Some(db) = self.cache_db.clone() else {
            return;
        };
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move {
                    db.clear_plays().await;
                });
            }
            Err(_) => tracing::debug!("no tokio runtime; play history not cleared"),
        }
    }

    /// Handle set audio quality
    pub fn handle_set_audio_quality(&mut self, quality: AudioQuality) -> Task<cosmic::Action<Message>> {
        // Update local config
        self.config.audio_quality = quality;
        self.save_config("audio quality");

        // Apply to the TIDAL client
        let client = self.tidal_client.clone();

        Task::perform(
            async move {
                let mut client = client.lock().await;
                client.set_audio_quality(quality).await;
            },
            |_| cosmic::Action::App(Message::ClearError), // No-op on completion
        )
    }

    /// Handle show share prompt
    pub fn handle_show_share_prompt(&mut self, track: crate::tidal::models::Track) {
        let track_id = track.id.clone();
        let track_title = track.title.clone();
        let album_id = track.album_id.clone();
        let album_title = track.album_name.clone();
        self.view_state = ViewState::SharePrompt(track_id, track_title, album_id, album_title, track.is_video);
    }

    /// Handle share track
    pub fn handle_share_track(&mut self, track_id: String, track_title: String, is_video: bool) -> Task<cosmic::Action<Message>> {
        // Return to previous view
        self.view_state = ViewState::Main;

        if is_video {
            // song.link (Odesli) indexes songs/albums, not music videos, so a
            // `/track/<video_id>` lookup 400s. Share the direct TIDAL video
            // link instead (copied + opened, no cross-platform resolution).
            let url = format!("https://tidal.com/browse/video/{}", track_id);
            tracing::info!("Sharing TIDAL video link for: {}", track_title);
            return self.copy_and_open_share(url);
        }

        let url = crate::helpers::songlink_url(&format!("https://tidal.com/browse/track/{track_id}"));
        tracing::info!("Sharing song.link for track: {}", track_title);
        self.copy_and_open_share(url)
    }

    /// Handle share album
    pub fn handle_share_album(&mut self, album_id: String, album_title: String) -> Task<cosmic::Action<Message>> {
        let url = crate::helpers::songlink_url(&format!("https://tidal.com/browse/album/{album_id}"));
        tracing::info!("Sharing song.link for album: {}", album_title);
        // Return to previous view
        self.view_state = ViewState::Main;
        self.copy_and_open_share(url)
    }

    /// Handle cancel share
    pub fn handle_cancel_share(&mut self) {
        self.view_state = ViewState::Main;
    }

    /// Copy `url` to the clipboard, open it in the browser, and show a brief
    /// confirmation. Shared by the song.link result handler and the direct
    /// video-link share path.
    ///
    /// The clipboard is the player's own, as the desktop gives one to each
    /// program with a window: what is copied is there for as long as the
    /// player runs, or until something else is copied.
    fn copy_and_open_share(&mut self, url: String) -> Task<cosmic::Action<Message>> {
        let url_for_browser = url.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::helpers::open_in_browser(&url_for_browser).await {
                tracing::warn!("Failed to open in browser: {}", e);
            }
        });
        let note = self.show_note(format!("Link copied & opened: {}", url));
        Task::batch([cosmic::iced::clipboard::write(url), note])
    }

    /// Show `note` in the green banner for three seconds. Notes have their
    /// own banner, so the timer never clears an error that came meanwhile.
    pub(crate) fn show_note(&mut self, note: String) -> Task<cosmic::Action<Message>> {
        self.note = Some(note);
        Task::perform(
            async {
                tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
            },
            |_| cosmic::Action::App(Message::ClearNote),
        )
    }

    /// Ask whether a newer release is out, unless this run already has.
    pub(crate) fn start_update_check(&mut self) -> Task<cosmic::Action<Message>> {
        if self.update_check_started {
            return Task::none();
        }
        self.update_check_started = true;
        Task::perform(crate::update_check::check(), |result| cosmic::Action::App(Message::UpdateChecked(result)))
    }

    /// Turn the update check on or off, remembering the choice.
    pub fn handle_set_check_for_updates(&mut self, on: bool) -> Task<cosmic::Action<Message>> {
        let task = self.set_check_for_updates(on);
        self.save_config("update check");
        task
    }

    /// Turn the update check on or off, without saving the choice. Off hides
    /// the banner; on checks now if this run hasn't yet.
    pub(crate) fn set_check_for_updates(&mut self, on: bool) -> Task<cosmic::Action<Message>> {
        self.config.check_for_updates = on;
        if on {
            self.start_update_check()
        } else {
            self.available_update = None;
            Task::none()
        }
    }

    /// Keep a newer release to announce. A failed check is no news: it is
    /// logged, and shows nothing. Nor does a result that arrives after the
    /// check was turned off.
    pub fn handle_update_checked(&mut self, result: Result<Option<crate::update_check::AvailableUpdate>, String>) {
        if !self.config.check_for_updates {
            return;
        }
        match result {
            Ok(Some(update)) => {
                tracing::info!("Maré Player {} is available: {}", update.version, update.url);
                self.available_update = Some(update);
            }
            Ok(None) => tracing::debug!("Maré Player is up to date"),
            Err(e) => tracing::debug!("Couldn't check for a newer Maré Player: {e}"),
        }
    }

    /// Open the available update's release notes in the browser.
    pub fn handle_open_release_notes(&mut self) -> Task<cosmic::Action<Message>> {
        let Some(url) = self.available_update.as_ref().map(|update| update.url.clone()) else {
            return Task::none();
        };
        tokio::spawn(async move {
            if let Err(e) = crate::helpers::open_in_browser(&url).await {
                tracing::warn!("Failed to open the release notes: {}", e);
            }
        });
        Task::none()
    }

    /// Handle MPRIS service started
    pub fn handle_mpris_service_started(&mut self, result: MprisStartResult) -> Task<cosmic::Action<Message>> {
        match result {
            Ok((handle, rx)) => {
                tracing::info!("MPRIS D-Bus service started successfully");
                self.mpris_handle = Some(handle);
                self.mpris_command_rx = Some(rx);
                // Update MPRIS with current state
                self.update_mpris_state()
            }
            Err(e) => {
                tracing::warn!("Failed to start MPRIS service: {}", e);
                Task::none()
            }
        }
    }

    /// Handle MPRIS command
    pub fn handle_mpris_command(&mut self, cmd: MprisCommand) -> Task<cosmic::Action<Message>> {
        tracing::debug!("Received MPRIS command: {:?}", cmd);
        match cmd {
            MprisCommand::Play => self.mpris_toggle_when(PlaybackState::Paused),
            MprisCommand::Pause => self.mpris_toggle_when(PlaybackState::Playing),
            MprisCommand::PlayPause => Task::done(cosmic::Action::App(Message::TogglePlayPause)),
            MprisCommand::Stop => Task::done(cosmic::Action::App(Message::StopPlayback)),
            MprisCommand::Next => Task::done(cosmic::Action::App(Message::NextTrack)),
            MprisCommand::Previous => Task::done(cosmic::Action::App(Message::PreviousTrack)),
            MprisCommand::Seek(position_us) => self.mpris_seek(None, position_us),
            MprisCommand::SetPosition(track_id, position_us) => self.mpris_seek(Some(track_id), position_us),
            // Panel-applet mode: toggles the popup window.
            // Standalone mode: no-op (the window is already visible).
            MprisCommand::Raise => Task::done(cosmic::Action::App(Message::TogglePopup)),
            MprisCommand::Quit => {
                // Request application quit
                tracing::info!("MPRIS quit requested");
                // For now, just stop playback
                Task::done(cosmic::Action::App(Message::StopPlayback))
            }
            MprisCommand::OpenUri(uri) => self.handle_mpris_open_uri(uri),
            MprisCommand::SetVolume(volume) => self.mpris_set_volume(volume),
            MprisCommand::SetShuffle(enabled) => self.mpris_set_shuffle(enabled),
            MprisCommand::SetLoopStatus(status) => self.handle_set_loop_status(status),
            MprisCommand::GoTo(track_path) => self.mpris_go_to(track_path),
        }
    }

    /// MPRIS `Play` and `Pause`: toggle when playback is in `state`, the one
    /// the command leaves, and do nothing otherwise.
    fn mpris_toggle_when(&self, state: PlaybackState) -> Task<cosmic::Action<Message>> {
        if self.playback_state == state {
            return Task::done(cosmic::Action::App(Message::TogglePlayPause));
        }
        Task::none()
    }

    /// MPRIS `Seek` and `SetPosition`: go to `position_us` microseconds
    /// into what is playing. `SetPosition` names the track it means, and
    /// is dropped when another one is playing.
    fn mpris_seek(&self, track_id: Option<String>, position_us: i64) -> Task<cosmic::Action<Message>> {
        if let Some(np) = &self.now_playing
            && track_id.is_none_or(|id| np.track_id == id)
            && np.duration > 0.0
        {
            // Convert microseconds to percentage
            let position_secs = position_us as f64 / 1_000_000.0;
            let percent = (position_secs / np.duration) * 100.0;
            return Task::done(cosmic::Action::App(Message::SeekTo(percent)));
        }
        Task::none()
    }

    /// MPRIS `Volume`: set the volume to `volume`, if that changes it.
    fn mpris_set_volume(&mut self, volume: f64) -> Task<cosmic::Action<Message>> {
        let delta = (volume as f32) - self.volume_level;
        if delta.abs() > f32::EPSILON {
            return self.handle_adjust_volume(delta);
        }
        Task::none()
    }

    /// MPRIS `Shuffle`: turn shuffle on or off, if that changes it.
    fn mpris_set_shuffle(&self, enabled: bool) -> Task<cosmic::Action<Message>> {
        if enabled != self.shuffle_enabled {
            return Task::done(cosmic::Action::App(Message::ToggleShuffle));
        }
        Task::none()
    }

    /// MPRIS `GoTo`: play the track of the queue that `track_path` names.
    fn mpris_go_to(&mut self, track_path: String) -> Task<cosmic::Action<Message>> {
        // The object path encodes the queue index as a suffix:
        //   /org/mpris/MediaPlayer2/track/{track_id}_{queue_index}
        // Parse the index out and jump to it.
        if let Some(suffix) = track_path.rsplit('/').next()
            && let Some(idx_str) = suffix.rsplit('_').next()
            && let Ok(index) = idx_str.parse::<usize>()
            && index < self.playback_queue.len()
        {
            tracing::info!("MPRIS GoTo: jumping to queue index {} (path: {})", index, track_path);
            self.playback_queue_index = index;
            return self.play_track_at_index(index);
        }
        tracing::warn!("MPRIS GoTo: unrecognised track path: {}", track_path);
        Task::none()
    }

    // =========================================================================
    // MPRIS OpenUri
    // =========================================================================

    /// Parse and handle a URI received via MPRIS `OpenUri`.
    ///
    /// Supported formats:
    /// - `tidal://track/{id}`
    /// - `tidal://album/{id}`
    /// - `tidal://playlist/{uuid}`
    /// - `tidal://artist/{id}`
    /// - `tidal://mix/{id}`
    /// - `https://tidal.com/browse/track/{id}`
    /// - `https://listen.tidal.com/track/{id}` (and album/playlist/artist/mix)
    /// - `https://tidal.com/track/{id}` (short form)
    fn handle_mpris_open_uri(&mut self, uri: String) -> Task<cosmic::Action<Message>> {
        tracing::info!("MPRIS OpenUri requested: {}", uri);

        // Normalise: strip the scheme/host prefix down to "{type}/{id}"
        let path = uri
            .strip_prefix("tidal://")
            .or_else(|| uri.strip_prefix("https://tidal.com/browse/"))
            .or_else(|| uri.strip_prefix("https://listen.tidal.com/"))
            .or_else(|| uri.strip_prefix("https://tidal.com/"))
            .unwrap_or("");

        // Split into (resource_type, id).  Handle optional trailing slashes
        // or query strings: "track/12345?foo=bar" → ("track", "12345")
        let (resource_type, raw_id) = match path.split_once('/') {
            Some((t, rest)) => (t, rest.split(['?', '#', '/']).next().unwrap_or("")),
            None => {
                tracing::warn!("MPRIS OpenUri: cannot parse path from: {}", uri);
                return Task::none();
            }
        };

        let id = raw_id.to_string();
        if id.is_empty() {
            tracing::warn!("MPRIS OpenUri: empty ID in: {}", uri);
            return Task::none();
        }

        match resource_type {
            "track" => {
                // Fetch track metadata, then play it as a single-track queue
                let client = self.tidal_client.clone();
                return Task::perform(
                    async move {
                        let client = client.lock().await;
                        client.get_track_by_id(&id).await.map_err(|e| e.to_string())
                    },
                    |result| match result {
                        Ok(track) => cosmic::Action::App(Message::PlayTrackList(
                            Arc::from(vec![track]),
                            0,
                            Some(crate::tidal::models::PlaybackSource::ad_hoc("MPRIS OpenUri".to_string())),
                        )),
                        Err(e) => {
                            tracing::error!("MPRIS OpenUri: failed to fetch track: {}", e);
                            cosmic::Action::App(Message::ClearError)
                        }
                    },
                );
            }
            "album" => {
                return Task::done(cosmic::Action::App(Message::ShowAlbumDetailById(id)));
            }
            "playlist" => {
                return Task::done(cosmic::Action::App(Message::ShowPlaylistDetail(id, "MPRIS OpenUri".to_string())));
            }
            "artist" => {
                return Task::done(cosmic::Action::App(Message::ShowArtistDetail(id)));
            }
            "mix" => {
                return Task::done(cosmic::Action::App(Message::ShowMixDetail(id, "MPRIS OpenUri".to_string())));
            }
            _ => {
                tracing::warn!("MPRIS OpenUri: unsupported resource type '{}' in: {}", resource_type, uri);
            }
        }

        Task::none()
    }

    // =========================================================================
    // Task Helper Methods
    // =========================================================================

    /// Load images for a list of URLs (call when navigating to views with images)
    pub(crate) fn load_images_for_urls(&self, urls: Vec<String>) -> Task<cosmic::Action<Message>> {
        let tasks: Vec<_> = urls
            .into_iter()
            .filter(|url| !self.loaded_images.contains_key(url) && !self.pending_image_loads.contains(url))
            .map(|url| Task::done(cosmic::Action::App(Message::LoadImage(url))))
            .collect();

        if tasks.is_empty() { Task::none() } else { Task::batch(tasks) }
    }

    /// Update MPRIS D-Bus state with current playback info
    pub(crate) fn update_mpris_state(&self) -> Task<cosmic::Action<Message>> {
        if let Some(handle) = &self.mpris_handle {
            let handle = handle.clone();

            // Build current state
            let playback_status = match self.playback_state {
                PlaybackState::Playing => MprisPlaybackStatus::Playing,
                PlaybackState::Paused => MprisPlaybackStatus::Paused,
                PlaybackState::Stopped | PlaybackState::Loading => MprisPlaybackStatus::Stopped,
            };

            let metadata = if let Some(np) = &self.now_playing {
                MprisMetadata {
                    track_id: np.track_id.clone(),
                    title: np.title.clone(),
                    artists: vec![np.artist.clone()],
                    album: np.album.clone(),
                    album_artists: vec![np.artist.clone()],
                    length_us: (np.duration * 1_000_000.0) as i64,
                    art_url: np.cover_url.clone(),
                    track_number: None,
                    disc_number: None,
                }
            } else {
                MprisMetadata::default()
            };

            let position_us = (self.playback_position * 1_000_000.0) as i64;
            let can_go_next = !self.playback_queue.is_empty()
                && (self.playback_queue_index + 1 < self.playback_queue.len()
                    || self.loop_status == LoopStatus::Playlist
                    || self.loop_status == LoopStatus::Track);
            let can_go_previous = !self.playback_queue.is_empty();
            let can_play = self.now_playing.is_some() || !self.playback_queue.is_empty();
            let can_pause = self.playback_state == PlaybackState::Playing;
            let can_seek = self.now_playing.is_some();

            // Build the MPRIS tracklist from the playback queue.
            // Each entry gets a unique object path (track ID + queue index)
            // so duplicate tracks in the queue are distinguishable.
            let tracklist: Vec<MprisTrackEntry> = self
                .playback_queue
                .iter()
                .enumerate()
                .map(|(i, track)| MprisTrackEntry {
                    object_path: track_object_path(&track.id, i),
                    metadata: MprisMetadata::from_track(track),
                })
                .collect();

            let current_track_path = if !self.playback_queue.is_empty() {
                let idx = self.playback_queue_index;
                if let Some(track) = self.playback_queue.get(idx) { track_object_path(&track.id, idx) } else { String::new() }
            } else {
                String::new()
            };

            let state = MprisState {
                playback_status,
                metadata,
                position_us,
                volume: self.volume_level as f64,
                shuffle: self.shuffle_enabled,
                loop_status: self.loop_status,
                can_go_next,
                can_go_previous,
                can_play,
                can_pause,
                can_seek,
                tracklist,
                current_track_path,
            };

            return Task::perform(
                async move {
                    handle.update_state(state).await;
                },
                |_| cosmic::Action::App(Message::ClearError), // No-op
            );
        }
        Task::none()
    }

    // =========================================================================
    // Screenshot
    // =========================================================================

    /// Initiate a screenshot capture of the applet window.
    ///
    /// In panel-applet mode this captures the popup window (if open).
    /// In standalone mode it captures the main application window.
    /// The framebuffer already includes the compositor's rounded-corner
    /// alpha, so the saved PNG has transparent corners out of the box.
    pub fn handle_take_screenshot(&mut self) -> Task<cosmic::Action<Message>> {
        // Determine which window ID to capture.
        #[cfg(feature = "panel-applet")]
        let window_id = self.popup;

        #[cfg(not(feature = "panel-applet"))]
        let window_id = self.core.main_window_id();

        let Some(id) = window_id else {
            tracing::warn!("Screenshot requested but no target window is open");
            return Task::none();
        };

        tracing::info!("Capturing screenshot of window {:?}", id);

        cosmic::iced::runtime::window::screenshot(id).map(|s| cosmic::Action::App(Message::ScreenshotCaptured(s)))
    }

    /// Encode a captured screenshot as PNG (preserving alpha) and save it
    /// to `~/Pictures/` with a timestamped filename.
    pub fn handle_screenshot_captured(&mut self, screenshot: cosmic::iced::core::window::Screenshot) {
        // Spawn the (potentially slow) PNG encoding on a background thread
        // so we never block the UI.
        if let Err(e) = std::thread::Builder::new().name("screenshot-save".into()).spawn(move || {
            Self::save_screenshot_png(&screenshot);
        }) {
            tracing::error!("Failed to spawn screenshot-save thread: {e}");
        }
    }

    /// Encode `screenshot` as a PNG file and write it to disk.
    ///
    /// The RGBA bytes from iced's GPU read-back already contain the
    /// compositor's rounded-corner alpha, so the saved PNG faithfully
    /// preserves transparent corners with no extra processing needed.
    fn save_screenshot_png(screenshot: &cosmic::iced::core::window::Screenshot) {
        use image::{ImageBuffer, Rgba};

        let width = screenshot.size.width;
        let height = screenshot.size.height;

        let Some(buf) = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, screenshot.rgba.to_vec()) else {
            tracing::error!(
                "Screenshot RGBA buffer size mismatch: expected {}×{}×4 = {}, got {}",
                width,
                height,
                (width as usize) * (height as usize) * 4,
                screenshot.rgba.len(),
            );
            return;
        };

        // Build output path: ~/Pictures/mare-player-<timestamp>.png
        let pictures_dir = dirs::picture_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/tmp")).join("Pictures"));

        if let Err(e) = std::fs::create_dir_all(&pictures_dir) {
            tracing::error!("Cannot create Pictures directory {}: {e}", pictures_dir.display());
            return;
        }

        let timestamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let filename = format!("mare-player-{timestamp}.png");
        let path = pictures_dir.join(&filename);

        match buf.save(&path) {
            Ok(()) => {
                tracing::info!(
                    "Screenshot saved: {} ({}×{}, {:.1} KB)",
                    path.display(),
                    width,
                    height,
                    screenshot.rgba.len() as f64 / 1024.0,
                );
            }
            Err(e) => {
                tracing::error!("Failed to save screenshot to {}: {e}", path.display());
            }
        }
    }
}

#[cfg(test)]
mod mpris_command_tests {
    use super::{AppModel, LoopStatus, MprisCommand, PlaybackState, Track};
    use crate::tidal::player::NowPlaying;
    use cosmic::Application;

    /// A model playing the first of a queue of two, a track of 200 seconds.
    fn playing() -> AppModel {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        app.playback_queue = ["1", "2"].map(|id| Track { id: id.into(), duration: 200, ..Track::default() }).to_vec();
        app.playback_queue_index = 0;
        app.loop_status = LoopStatus::None;
        app.shuffle_enabled = false;
        app.playback_state = PlaybackState::Playing;
        app.now_playing = Some(NowPlaying { track_id: "1".into(), duration: 200.0, ..NowPlaying::default() });
        app
    }

    /// Whether `command` comes to anything being done.
    fn acts(app: &mut AppModel, command: MprisCommand) -> bool {
        app.handle_mpris_command(command).units() > 0
    }

    #[tokio::test]
    async fn play_and_pause_act_only_where_they_change_something() {
        let mut app = playing();
        assert!(!acts(&mut app, MprisCommand::Play), "it is playing");
        assert!(acts(&mut app, MprisCommand::Pause));
        assert!(acts(&mut app, MprisCommand::PlayPause));
        app.playback_state = PlaybackState::Paused;
        assert!(acts(&mut app, MprisCommand::Play));
        assert!(!acts(&mut app, MprisCommand::Pause), "it is paused");
        assert!(acts(&mut app, MprisCommand::PlayPause));
    }

    #[tokio::test]
    async fn a_position_is_gone_to_in_the_track_it_names_and_in_no_other() {
        let mut app = playing();
        assert!(acts(&mut app, MprisCommand::Seek(60_000_000)));
        assert!(acts(&mut app, MprisCommand::SetPosition("1".into(), 60_000_000)));
        assert!(!acts(&mut app, MprisCommand::SetPosition("2".into(), 60_000_000)), "another track is playing");

        // A track whose length is not known has no position to go to.
        if let Some(np) = app.now_playing.as_mut() {
            np.duration = 0.0;
        }
        assert!(!acts(&mut app, MprisCommand::Seek(60_000_000)));
        assert!(!acts(&mut app, MprisCommand::SetPosition("1".into(), 60_000_000)));

        app.now_playing = None;
        assert!(!acts(&mut app, MprisCommand::Seek(60_000_000)), "nothing is playing");
    }

    #[tokio::test]
    async fn a_setting_that_is_already_so_is_left_alone() {
        let mut app = playing();
        assert!(!acts(&mut app, MprisCommand::SetShuffle(false)));
        assert!(acts(&mut app, MprisCommand::SetShuffle(true)));
        assert!(!acts(&mut app, MprisCommand::SetLoopStatus(LoopStatus::None)));
        drop(app.handle_mpris_command(MprisCommand::SetLoopStatus(LoopStatus::Playlist)));
        assert_eq!(app.loop_status, LoopStatus::Playlist);
        let level = f64::from(app.volume_level);
        assert!(!acts(&mut app, MprisCommand::SetVolume(level)));
    }

    #[tokio::test]
    async fn go_to_plays_the_track_of_the_queue_its_path_ends_in() {
        let mut app = playing();
        assert!(acts(&mut app, MprisCommand::GoTo("/org/mpris/MediaPlayer2/track/2_1".into())));
        assert_eq!(app.playback_queue_index, 1);

        for unknown in ["/org/mpris/MediaPlayer2/track/9_7", "/org/mpris/MediaPlayer2/track/NoTrack", ""] {
            assert!(!acts(&mut app, MprisCommand::GoTo(unknown.into())), "{unknown}");
            assert_eq!(app.playback_queue_index, 1, "{unknown}");
        }
    }
}

#[cfg(test)]
mod play_row_tests {
    use super::{source_row, stats_from_rows, track_from_row, track_row};
    use crate::cache::plays::{ArtistCount, DiveRow, PlaySource, PlayStats};
    use crate::tidal::models::{PlaybackSource, Track};

    #[test]
    fn a_track_reads_back_from_the_database_as_it_was_written_but_for_its_heart() {
        let track = Track {
            id: "1".into(),
            title: "Halleluhwah".into(),
            duration: 1_112,
            track_number: 4,
            artist_name: "Can".into(),
            artist_id: Some("9".into()),
            album_name: Some("Tago Mago".into()),
            album_id: Some("77".into()),
            cover_url: Some("https://covers.example/77.jpg".into()),
            explicit: true,
            audio_quality: Some("HI_RES_LOSSLESS".into()),
            is_video: true,
            added_at: Some(5),
        };
        let back = track_from_row(track_row(&track));
        let unhearted = Track { added_at: None, ..track };
        assert_eq!(serde_json::to_value(&back).ok(), serde_json::to_value(&unhearted).ok());
        assert!(serde_json::to_value(&back).is_ok());
    }

    #[test]
    fn a_container_is_kept_under_the_logs_own_name_and_a_label_is_not_kept() {
        let kept = |source: PlaybackSource| source_row(&source).map(|row| (row.kind, row.id, row.name));
        let row = |kind: &str, id: &str, name: &str| Some((kind.to_string(), id.to_string(), name.to_string()));
        assert_eq!(kept(PlaybackSource::album("1", "An album")), row("album", "1", "An album"));
        assert_eq!(kept(PlaybackSource::playlist("2", "A playlist")), row("playlist", "2", "A playlist"));
        assert_eq!(kept(PlaybackSource::mix("3", "A mix")), row("mix", "3", "A mix"));
        assert_eq!(kept(PlaybackSource::artist("4", "An artist")), row("artist", "4", "An artist"));
        assert_eq!(kept(PlaybackSource::track_radio("5", "A radio")), row("track_radio", "5", "A radio"));
        // The favourites, the history, search: a label, not a container.
        assert_eq!(kept(PlaybackSource::ad_hoc("Favorites")), None);
        assert_eq!(kept(PlaybackSource::track("9", "A track")), None);
        assert_eq!(
            source_row(&PlaybackSource::album("1", "An album")),
            Some(PlaySource { kind: "album".into(), id: "1".into(), name: "An album".into() })
        );
    }

    #[test]
    fn the_databases_counts_become_the_views_stats() {
        use crate::cache::plays::{AlbumCount, SourceCount, TrackCount, TrackRow};
        use crate::tidal::models::PlaybackSourceKind;
        use crate::tidal::play_stats::LIST_ROWS;
        let artist =
            |tracks| ArtistCount { artist_id: "9".into(), name: "Can".into(), cover_url: None, tracks, plays: tracks + 1 };
        let counted = |id: String, count| TrackCount { track: TrackRow { id, title: "T".into(), ..Default::default() }, count };
        let from = |kind: &str, plays| SourceCount {
            source: PlaySource { kind: kind.into(), id: "7".into(), name: "From".into() },
            cover_url: None,
            plays,
        };
        let rows = PlayStats {
            tracks: 3,
            artists: 2,
            albums: 1,
            listened_ms: 7_200_000,
            first_day: Some(20_794),
            by_hour: [1; 24],
            // More than a list has rows: those past them are candidates only.
            most_played: (0..LIST_ROWS as u32 + 5).map(|n| counted(n.to_string(), 100 - n)).collect(),
            most_skipped: vec![counted("skipped".into(), 4)],
            most_played_artists: vec![artist(3)],
            most_explored_artists: vec![artist(8)],
            top_albums: vec![AlbumCount {
                album_id: "5".into(),
                title: "Tago Mago".into(),
                artist_name: "Can".into(),
                cover_url: None,
                plays: 6,
                tracks: 2,
            }],
            // A track's radio has no page to open, and a kind this version
            // does not know has none either.
            sources: vec![from("playlist", 9), from("track_radio", 8), from("album", 7), from("hologram", 6), from("mix", 5)],
            // A day no calendar has is left out, not shown as another.
            dives: vec![DiveRow { day: 20_793, artist: artist(5) }, DiveRow { day: i64::MAX, artist: artist(6) }],
            track_plays: vec![("0".into(), 100)],
        };
        let stats = stats_from_rows(rows);
        assert_eq!((stats.tracks, stats.artists, stats.albums, stats.hours()), (3, 2, 1, 2));
        assert_eq!(stats.since, "2026-12-07".parse().ok());
        assert_eq!(stats.by_hour, [1; 24]);
        assert_eq!((stats.most_played.tracks.len(), stats.most_played.counts.len()), (LIST_ROWS, LIST_ROWS));
        assert_eq!(stats.most_played.tracks.first().map(|track| track.id.as_str()), Some("0"));
        assert_eq!(stats.most_played.counts.first(), Some(&100));
        assert_eq!(stats.candidates.tracks.tracks.len(), LIST_ROWS + 5);
        assert_eq!(stats.most_skipped.tracks.iter().map(|track| track.id.as_str()).collect::<Vec<_>>(), ["skipped"]);
        assert_eq!(stats.most_skipped.counts.as_ref(), [4]);
        let tallies = |artists: &[crate::tidal::play_stats::ArtistTally]| {
            artists.iter().map(|artist| (artist.name.clone(), artist.tracks, artist.plays)).collect::<Vec<_>>()
        };
        assert_eq!(tallies(&stats.top_artists), [("Can".to_string(), 3, 4)]);
        assert_eq!(tallies(&stats.candidates.artists), tallies(&stats.top_artists));
        assert_eq!(tallies(&stats.explored), [("Can".to_string(), 8, 9)]);
        assert_eq!(
            stats.top_albums.iter().map(|album| (album.album_id.as_str(), album.title.as_str(), album.plays)).collect::<Vec<_>>(),
            [("5", "Tago Mago", 6)]
        );
        assert_eq!(
            stats.sources.iter().map(|source| (source.kind.clone(), source.plays)).collect::<Vec<_>>(),
            [(PlaybackSourceKind::Playlist, 9), (PlaybackSourceKind::Album, 7), (PlaybackSourceKind::Mix, 5)]
        );
        assert_eq!(
            stats.dives.iter().map(|dive| (dive.day.to_string(), dive.artist.tracks)).collect::<Vec<_>>(),
            [("2026-12-06".to_string(), 5)]
        );
        assert!(stats.forgotten.is_empty(), "not the database's to say");
        assert!(stats.not_favorites.tracks.is_empty() && stats.not_followed.is_empty(), "nor these");
        assert_eq!(stats.track_plays.as_ref(), [("0".to_string(), 100)]);
        assert!(stats.top_genres.is_empty(), "nor the genres, which TIDAL names");
    }
}
