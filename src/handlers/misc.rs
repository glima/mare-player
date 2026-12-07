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
use crate::tidal::mpris::{
    LoopStatus, MprisCommand, MprisMetadata, MprisPlaybackStatus, MprisState, MprisTrackEntry, track_object_path,
};
use crate::tidal::player::PlaybackState;
use cosmic::Application;
use cosmic::cosmic_config::CosmicConfigEntry;

use cosmic::prelude::*;

/// Load play history from the cache database's `play_history` table,
/// most-recent first. Run when the database finishes opening.
pub(crate) async fn load_play_history(db: &crate::cache::Db) -> Vec<crate::tidal::play_history::HistoryEntry> {
    use crate::tidal::play_history::HistoryEntry;
    db.get_play_history().await.iter().filter_map(|b| serde_json::from_slice::<HistoryEntry>(b).ok()).collect()
}

/// Load the play log from the cache database's `play_log` table, oldest
/// first. Run with [`load_play_history`].
pub(crate) async fn load_play_log(db: &crate::cache::Db) -> Vec<crate::tidal::play_history::Play> {
    db.get_play_log().await.into_iter().map(play_from_log).collect()
}

/// A play as it is read back from the play log. A source of a kind this
/// version does not know is read as none.
fn play_from_log(row: crate::cache::LoggedPlay) -> crate::tidal::play_history::Play {
    use crate::tidal::models::{PlaybackSource, PlaybackSourceKind};
    let source = row.source.and_then(|source| {
        let kind = PlaybackSourceKind::from_log_name(&source.kind)?;
        Some(PlaybackSource { kind, id: source.id, display_name: source.name })
    });
    crate::tidal::play_history::Play {
        track_id: row.track_id,
        started_at_ms: row.started_at_ms,
        listened_ms: row.listened_ms,
        source,
    }
}

/// A play's source as the play log keeps it: the kind under its
/// [`log_name`](crate::tidal::models::PlaybackSourceKind::log_name).
fn source_for_log(play: &crate::tidal::play_history::Play) -> Option<crate::cache::PlaySource> {
    let source = play.source.as_ref()?;
    let kind = source.kind.log_name()?.to_string();
    Some(crate::cache::PlaySource { kind, id: source.id.clone(), name: source.display_name.clone() })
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
        if let Ok(config_context) = cosmic::cosmic_config::Config::new(Self::APP_ID, Config::VERSION)
            && let Err(e) = self.config.write_entry(&config_context)
        {
            tracing::error!("Failed to save {what} config: {e}");
        }
    }

    /// Persist the most-recently-recorded play-history entry, and the play
    /// that was logged with it (fire-and-forget).
    ///
    /// Call this straight after [`PlayHistory::record`](crate::tidal::play_history::PlayHistory::record),
    /// which puts the new entry at the front. Upserts that single row into the
    /// `play_history` table (dedup + move-to-front by track id) rather than
    /// rewriting the whole history, and adds the play to `play_log`. A no-op
    /// when the database isn't open yet, or when called outside a tokio
    /// runtime.
    pub(crate) fn persist_play_history(&self) {
        let Some(db) = self.cache_db.clone() else {
            return;
        };
        let Some(entry) = self.play_history.entries().first().cloned() else {
            return;
        };
        let Some(bytes) = entry.to_json() else {
            return;
        };
        let track_id = entry.track.id.clone();
        let played_at_ms = entry.played_at_millis();
        let play = self.play_history.plays().last().filter(|play| play.track_id == track_id).cloned();
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move {
                    db.put_play_history(&track_id, played_at_ms, &bytes).await;
                    if let Some(play) = play {
                        db.put_play_start(&play.track_id, play.started_at_ms, source_for_log(&play).as_ref()).await;
                    }
                });
            }
            Err(_) => tracing::debug!("no tokio runtime; play history not persisted"),
        }
    }

    /// The play of `track_id` that started at `started_at_ms` is over after
    /// `listened_ms`: note it in the play log, and persist that
    /// (fire-and-forget, as [`Self::persist_play_history`]).
    pub(crate) fn finish_logged_play(&mut self, track_id: &str, started_at_ms: i64, listened_ms: i64) {
        if !self.play_history.finish_play(track_id, started_at_ms, listened_ms) {
            return;
        }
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

    /// Delete all persisted play history (fire-and-forget). Pairs with
    /// [`PlayHistory::clear`](crate::tidal::play_history::PlayHistory::clear).
    pub(crate) fn clear_persisted_play_history(&self) {
        let Some(db) = self.cache_db.clone() else {
            return;
        };
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move {
                    db.clear_play_history().await;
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
    fn copy_and_open_share(&mut self, url: String) -> Task<cosmic::Action<Message>> {
        let url_for_clipboard = url.clone();
        let url_for_browser = url.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::helpers::copy_to_clipboard(&url_for_clipboard).await {
                tracing::warn!("Failed to copy to clipboard: {}", e);
            }
        });
        tokio::spawn(async move {
            if let Err(e) = crate::helpers::open_in_browser(&url_for_browser).await {
                tracing::warn!("Failed to open in browser: {}", e);
            }
        });
        self.show_note(format!("Link copied & opened: {}", url))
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
            MprisCommand::Play => {
                if self.playback_state == crate::tidal::player::PlaybackState::Paused {
                    return Task::done(cosmic::Action::App(Message::TogglePlayPause));
                }
            }
            MprisCommand::Pause => {
                if self.playback_state == crate::tidal::player::PlaybackState::Playing {
                    return Task::done(cosmic::Action::App(Message::TogglePlayPause));
                }
            }
            MprisCommand::PlayPause => {
                return Task::done(cosmic::Action::App(Message::TogglePlayPause));
            }
            MprisCommand::Stop => {
                return Task::done(cosmic::Action::App(Message::StopPlayback));
            }
            MprisCommand::Next => {
                return Task::done(cosmic::Action::App(Message::NextTrack));
            }
            MprisCommand::Previous => {
                return Task::done(cosmic::Action::App(Message::PreviousTrack));
            }
            MprisCommand::Seek(position_us) => {
                // Convert microseconds to percentage
                if let Some(np) = &self.now_playing
                    && np.duration > 0.0
                {
                    let position_secs = position_us as f64 / 1_000_000.0;
                    let percent = (position_secs / np.duration) * 100.0;
                    return Task::done(cosmic::Action::App(Message::SeekTo(percent)));
                }
            }
            MprisCommand::SetPosition(track_id, position_us) => {
                // Verify track ID matches current track
                if let Some(np) = &self.now_playing
                    && np.track_id == track_id
                    && np.duration > 0.0
                {
                    let position_secs = position_us as f64 / 1_000_000.0;
                    let percent = (position_secs / np.duration) * 100.0;
                    return Task::done(cosmic::Action::App(Message::SeekTo(percent)));
                }
            }
            MprisCommand::Raise => {
                // Panel-applet mode: toggles the popup window.
                // Standalone mode: no-op (the window is already visible).
                return Task::done(cosmic::Action::App(Message::TogglePopup));
            }
            MprisCommand::Quit => {
                // Request application quit
                tracing::info!("MPRIS quit requested");
                // For now, just stop playback
                return Task::done(cosmic::Action::App(Message::StopPlayback));
            }
            MprisCommand::OpenUri(uri) => {
                return self.handle_mpris_open_uri(uri);
            }
            MprisCommand::SetVolume(volume) => {
                let delta = (volume as f32) - self.volume_level;
                if delta.abs() > f32::EPSILON {
                    return self.handle_adjust_volume(delta);
                }
            }
            MprisCommand::SetShuffle(enabled) => {
                if enabled != self.shuffle_enabled {
                    return Task::done(cosmic::Action::App(Message::ToggleShuffle));
                }
            }
            MprisCommand::SetLoopStatus(status) => {
                if status != self.loop_status {
                    self.loop_status = status;
                    return self.update_mpris_state();
                }
            }
            MprisCommand::GoTo(track_path) => {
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
            }
        }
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
mod play_log_tests {
    use super::{play_from_log, source_for_log};
    use crate::cache::{LoggedPlay, PlaySource};
    use crate::tidal::models::PlaybackSource;
    use crate::tidal::play_history::Play;

    fn play(source: Option<PlaybackSource>) -> Play {
        Play { track_id: "a".into(), started_at_ms: 1, listened_ms: Some(2), source }
    }

    fn row(source: Option<PlaySource>) -> LoggedPlay {
        LoggedPlay { started_at_ms: 1, track_id: "a".into(), listened_ms: Some(2), source }
    }

    #[test]
    fn a_play_reads_back_from_the_log_as_it_was_written_whatever_it_was_from() {
        let sources = [
            None,
            Some(PlaybackSource::album("1", "An album")),
            Some(PlaybackSource::playlist("2", "A playlist")),
            Some(PlaybackSource::mix("3", "A mix")),
            Some(PlaybackSource::artist("4", "An artist")),
            Some(PlaybackSource::track_radio("5", "A radio")),
        ];
        for source in sources {
            let play = play(source);
            assert_eq!(play_from_log(row(source_for_log(&play))), play);
        }
        // The names on disk are the log's own, and stay as they are.
        let album = source_for_log(&play(Some(PlaybackSource::album("1", "An album"))));
        assert_eq!(album, Some(PlaySource { kind: "album".into(), id: "1".into(), name: "An album".into() }));
    }

    #[test]
    fn a_source_of_an_unknown_kind_is_read_as_none() {
        let later = PlaySource { kind: "hologram".into(), id: "1".into(), name: "Later".into() };
        assert_eq!(play_from_log(row(Some(later))), play(None));
    }
}
