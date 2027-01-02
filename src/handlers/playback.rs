// SPDX-License-Identifier: GPL-3.0-only

//! Playback control message handlers for Maré Player.
//!
//! This module handles play, pause, stop, seek, queue management, shuffle, and volume control.

#[cfg(feature = "panel-applet")]
use cosmic::iced::platform_specific::shell::commands::popup::destroy_popup;
use cosmic::prelude::*;

use crate::messages::Message;
use crate::state::AppModel;
use crate::tidal::client::{PlaybackFailure, PlaybackUrl};
use crate::tidal::models::Track;
use crate::tidal::mpris::LoopStatus;
use crate::tidal::player::{NowPlaying, PlaybackState};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long to wait after the last skip before resolving a playback URL.
///
/// Long enough to swallow a burst of rapid skips into one request, short enough
/// to disappear under the resolution itself (TIDAL takes ~180–400 ms to answer
/// `playbackinfopostpaywall`).
pub(crate) const PLAYBACK_RESOLVE_DEBOUNCE_MS: u64 = 150;

/// How long TIDAL's stream URLs last.
///
/// The segment URLs inside a DASH manifest stop working exactly an hour after
/// the manifest is issued — measured to the second: a manifest minted at
/// 10:44:55.666 died at 11:44:55.507, mid-track, as
/// `GstDashDemux2: Couldn't download fragments`.
pub(crate) const STREAM_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// How long before that hour is up a stream is re-minted rather than used.
/// Covers the rest of a track playing out after the check.
pub(crate) const STREAM_REFRESH_MARGIN: Duration = Duration::from_secs(5 * 60);

/// How long after re-minting a stream a second failure is taken at face value.
/// A stream that dies twice this quickly is broken for some other reason, and
/// the queue should move on rather than retry forever.
pub(crate) const STREAM_REMINT_COOLDOWN: Duration = Duration::from_secs(15);

/// Whether a stream this old should be re-minted before it is used.
fn stream_expiring(age: Duration) -> bool {
    age + STREAM_REFRESH_MARGIN >= STREAM_LIFETIME
}

// =============================================================================
// Task Helper Methods
// =============================================================================

impl AppModel {
    /// Start playback of a track at the given index in the queue.
    ///
    /// The visible state changes (rewind the slider, tear down the old
    /// pipeline, switch to `Loading`) happen immediately so the UI stays
    /// responsive, while the URL resolution is debounced by
    /// [`PLAYBACK_RESOLVE_DEBOUNCE_MS`] — a burst of rapid skips costs one TIDAL
    /// request for whatever the user settles on rather than one per skip, each
    /// of which mints a stream token. Mirrors `seek_debounce_version`.
    ///
    /// This owns `playback_queue_index`: the debounced resolve reads it back as
    /// the authority for "what should be playing", so setting it here is what
    /// keeps the two in agreement.
    pub(crate) fn play_track_at_index(&mut self, index: usize) -> Task<cosmic::Action<Message>> {
        if index >= self.playback_queue.len() {
            return Task::none();
        }
        self.playback_queue_index = index;

        // Reset position and switch to Loading immediately so the slider
        // rewinds to 0:00 before the new track starts buffering.  Setting
        // the state here prevents the tick handler from overwriting the
        // position with the *old* track's value while the URL is being
        // fetched (race between async fetch and the 50 ms tick).
        // Tear down any in-flight video before (re)starting playback.
        self.stop_video();
        // Tear down any in-flight GStreamer audio pipeline (dropping it sets
        // the pipeline to Null). The next track builds a fresh one. What was
        // staged to follow goes with the pipeline.
        self.media_player = None;
        self.next_stream_quality = None;

        self.playback_position = 0.0;
        self.video_resume_target = None;
        self.audio_resume_target = None;
        self.playback_state = PlaybackState::Loading;

        self.playback_resolve_version = self.playback_resolve_version.wrapping_add(1);
        let version = self.playback_resolve_version;
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(PLAYBACK_RESOLVE_DEBOUNCE_MS)).await;
                version
            },
            |v| cosmic::Action::App(Message::ResolvePlaybackDebounced(v)),
        )
    }

    /// Re-resolve the playing track's stream and pick up where it stopped.
    ///
    /// A track whose stream URL expires has not ended — only its URL has, and
    /// the fix is a new one plus a seek, not the next track. Returns `None`
    /// when there is nothing to resume (no queue, nothing played yet) or when
    /// a re-mint has just been tried, leaving the caller to treat the failure
    /// as the end of the track.
    fn remint_current_stream(&mut self, position: f64) -> Option<Task<cosmic::Action<Message>>> {
        if position <= 0.0 || self.playback_queue.get(self.playback_queue_index).is_none() {
            return None;
        }
        if self.stream_reminted_at.is_some_and(|at| at.elapsed() < STREAM_REMINT_COOLDOWN) {
            return None;
        }

        let age = self.stream_minted_at.map(|at| at.elapsed());
        tracing::info!("Re-minting stream at {position:.0}s (issued {age:?} ago)");

        self.stream_reminted_at = Some(Instant::now());
        // `play_track_at_index` rewinds the position and kicks off the
        // resolve, so the target is set after it, for `start_gst_audio` to
        // consume when the new URL lands.
        let task = self.play_track_at_index(self.playback_queue_index);
        self.audio_resume_target = Some(position);
        Some(task)
    }

    /// Resolve the playback URL for the track the queue has settled on.
    ///
    /// Superseded by a newer skip → drop it; the newer request has its own
    /// timer running. Reads the track from `playback_queue_index` rather than
    /// carrying an index through the message, so it can't disagree with the
    /// staleness guard that judges the response.
    pub fn handle_resolve_playback_debounced(&mut self, version: u64) -> Task<cosmic::Action<Message>> {
        if version != self.playback_resolve_version {
            return Task::none();
        }
        let Some(track) = self.playback_queue.get(self.playback_queue_index).cloned() else {
            return Task::none();
        };

        // Music videos play through a video pipeline; the audio pipeline was
        // already torn down above, so the two never overlap.
        if track.is_video {
            self.visualizer_state.set_active(false);
            let video_id = track.id.clone();
            let client = self.tidal_client.clone();
            return Task::perform(
                async move {
                    let client = client.lock().await;
                    client.get_video_hls_url(&video_id).await.map(|url| (track, url)).map_err(PlaybackFailure::from)
                },
                move |result| cosmic::Action::App(Message::VideoUrlReceived(version, result)),
            );
        }

        let track_id = track.id.clone();
        let client = self.tidal_client.clone();
        // Switching to an audio track: if a video was popped out into its own
        // window, kill it — there's no video to show anymore.
        self.close_video_window_if_open();
        Task::perform(
            async move {
                let client = client.lock().await;
                client.get_track_playback_url(&track_id).await.map(|url| (track, url)).map_err(PlaybackFailure::from)
            },
            move |result| cosmic::Action::App(Message::PlaybackUrlReceived(version, result)),
        )
    }

    /// Tear down any active video pipeline (dropping the GStreamer pipeline
    /// sets it to `Null`).  Safe to call when no video is active.
    pub(crate) fn stop_video(&mut self) {
        if self.video_player.take().is_some() {
            tracing::info!("Video pipeline stopped");
        }
    }
}

// =============================================================================
// Message Handlers
// =============================================================================

impl AppModel {
    /// Handle play single track
    pub fn handle_play_track(
        &mut self,
        track: Track,
        source: Option<crate::tidal::models::PlaybackSource>,
    ) -> Task<cosmic::Action<Message>> {
        tracing::info!("Play single track requested: {} (source: {:?})", track, source.as_ref().map(|s| (&s.kind, &s.id)));
        self.playback_source = source;
        // Clear queue and play just this track
        self.playback_queue = vec![track.clone()];
        self.playback_queue_index = 0;
        let play_task = self.play_track_at_index(0);
        // Dismiss popup (panel-applet mode only)
        #[cfg(feature = "panel-applet")]
        if let Some(p) = self.popup.take() {
            return Task::batch(vec![play_task, destroy_popup(p)]);
        }
        play_task
    }

    /// Handle play track list starting at index
    pub fn handle_play_track_list(
        &mut self,
        tracks: Arc<[Track]>,
        start_index: usize,
        source: Option<crate::tidal::models::PlaybackSource>,
    ) -> Task<cosmic::Action<Message>> {
        tracing::info!(
            "Play track list requested: {} tracks, starting at index {} (source: {:?})",
            tracks.len(),
            start_index,
            source.as_ref().map(|s| (&s.kind, &s.id))
        );
        self.playback_source = source;
        // This very track was chosen; what follows it comes from the queue.
        self.picked_track_id = tracks.get(start_index).map(|track| track.id.clone());
        self.playback_queue = tracks.to_vec();
        self.playback_queue_index = start_index;
        self.shuffle_enabled = false;
        let play_task = self.play_track_at_index(start_index);
        // Dismiss popup (panel-applet mode only)
        #[cfg(feature = "panel-applet")]
        if let Some(p) = self.popup.take() {
            return Task::batch(vec![play_task, destroy_popup(p)]);
        }
        play_task
    }

    /// Handle shuffle play tracks
    pub fn handle_shuffle_play(
        &mut self,
        tracks: Arc<[Track]>,
        source: Option<crate::tidal::models::PlaybackSource>,
    ) -> Task<cosmic::Action<Message>> {
        tracing::info!(
            "Shuffle play requested: {} tracks (source: {:?})",
            tracks.len(),
            source.as_ref().map(|s| (&s.kind, &s.id))
        );
        self.playback_source = source;
        // A shuffle picks no track: chance does.
        self.picked_track_id = None;
        use rand::seq::SliceRandom;
        let mut rng = rand::rng();
        let mut shuffled = tracks.to_vec();
        shuffled.shuffle(&mut rng);
        self.playback_queue = shuffled;
        self.playback_queue_index = 0;
        self.shuffle_enabled = true;
        let play_task = self.play_track_at_index(0);
        // Dismiss popup (panel-applet mode only)
        #[cfg(feature = "panel-applet")]
        if let Some(p) = self.popup.take() {
            return Task::batch(vec![play_task, destroy_popup(p)]);
        }
        play_task
    }

    /// Handle next track
    pub fn handle_next_track(&mut self) -> Task<cosmic::Action<Message>> {
        if self.playback_queue.is_empty() {
            return Task::none();
        }
        let next_index = self.playback_queue_index + 1;
        if next_index < self.playback_queue.len() {
            self.playback_queue_index = next_index;
            self.play_track_at_index(next_index)
        } else {
            // End of queue — behaviour depends on loop status
            match self.loop_status {
                LoopStatus::Track => {
                    // Repeat the current track
                    self.play_track_at_index(self.playback_queue_index)
                }
                LoopStatus::Playlist => {
                    // Wrap around to the beginning
                    self.playback_queue_index = 0;
                    self.play_track_at_index(0)
                }
                LoopStatus::None => {
                    // Stop playback
                    self.playback_state = PlaybackState::Stopped;
                    self.now_playing = None;
                    self.update_mpris_state()
                }
            }
        }
    }

    /// Handle previous track
    pub fn handle_previous_track(&mut self) -> Task<cosmic::Action<Message>> {
        if self.playback_queue.is_empty() {
            return Task::none();
        }
        // If we're more than 3 seconds in, restart the current track
        if self.playback_position > 3.0 {
            return self.play_track_at_index(self.playback_queue_index);
        }
        // Otherwise go to previous track
        if self.playback_queue_index > 0 {
            self.playback_queue_index -= 1;
            self.play_track_at_index(self.playback_queue_index)
        } else {
            // At the beginning, just restart
            self.play_track_at_index(0)
        }
    }

    /// Handle toggle shuffle
    pub fn handle_toggle_shuffle(&mut self) {
        self.shuffle_enabled = !self.shuffle_enabled;
        if self.shuffle_enabled && !self.playback_queue.is_empty() {
            // Shuffle the remaining tracks (keep current track in place)
            use rand::seq::SliceRandom;
            let mut rng = rand::rng();
            if let Some(current_track) = self.playback_queue.get(self.playback_queue_index).cloned() {
                let mut remaining: Vec<_> = self
                    .playback_queue
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.playback_queue_index)
                    .map(|(_, t)| t.clone())
                    .collect();
                remaining.shuffle(&mut rng);
                self.playback_queue = vec![current_track];
                self.playback_queue.extend(remaining);
                self.playback_queue_index = 0;
            }
        }
    }

    /// Go to the next playback mode: off, shuffle, repeat all, repeat
    /// track, and off again.
    pub fn handle_cycle_playback_mode(&mut self) -> Task<cosmic::Action<Message>> {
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

    /// Set the repeat mode to `status`, and tell MPRIS if that changes it.
    pub fn handle_set_loop_status(&mut self, status: LoopStatus) -> Task<cosmic::Action<Message>> {
        if status != self.loop_status {
            self.loop_status = status;
            self.update_mpris_state()
        } else {
            Task::none()
        }
    }

    /// Handle playback URL received
    pub fn handle_playback_url_received(
        &mut self,
        version: u64,
        result: Result<(Track, PlaybackUrl), PlaybackFailure>,
    ) -> Task<cosmic::Action<Message>> {
        if version != self.playback_resolve_version || self.playback_state != PlaybackState::Loading {
            return Task::none();
        }
        match result {
            Ok((track, playback_url)) => {
                if self.is_stale_resolution(&track) {
                    return Task::none();
                }
                self.start_gst_audio(track, playback_url)
            }
            Err(failure) => self.handle_playback_failure(failure),
        }
    }

    /// Only an explicit asset-unavailable response advances the queue. All
    /// other failures stop and clear loading state without blaming the login.
    fn handle_playback_failure(&mut self, failure: PlaybackFailure) -> Task<cosmic::Action<Message>> {
        let title = self.playback_queue.get(self.playback_queue_index).map_or("This item", |track| track.title.as_str());
        tracing::warn!("Playback resolution for {title}: {failure}");
        self.error_message = Some(format!("{title}: {failure}"));
        if failure == PlaybackFailure::Unavailable {
            // Walk the remaining queue once, regardless of repeat mode. Never
            // wrap automatically through a queue of unavailable items.
            let next_index = self.playback_queue_index + 1;
            if next_index < self.playback_queue.len() {
                return self.play_track_at_index(next_index);
            }
        }
        self.handle_stop_playback()
    }

    /// True when a resolved URL belongs to a track the user has already moved
    /// past, so the caller should drop it.
    ///
    /// Every play kicks off an async URL fetch, and skipping leaves several in
    /// flight at once; they do **not** complete in order. Accepting a late one
    /// would start playing a track the user has left, and seed its gapless
    /// preload from a `playback_queue_index` belonging to a different track.
    ///
    /// The queue position is the user's latest intent, so it is the authority a
    /// late response is judged against. An empty queue means ad-hoc playback
    /// with nothing to compare, and is always accepted.
    fn is_stale_resolution(&self, track: &Track) -> bool {
        let Some(current) = self.playback_queue.get(self.playback_queue_index) else {
            return false;
        };
        if current.id == track.id {
            return false;
        }
        tracing::debug!("Dropping stale URL resolution for {track}; queue is now on {current}");
        true
    }

    /// Start an audio track through the GStreamer [`MediaPlayer`](crate::playback::MediaPlayer).
    ///
    /// Builds a GStreamer URI from the
    /// resolved [`PlaybackUrl`], starts the pipeline with the track's album
    /// replay gain feeding the `rg` volume element and the shared spectrum
    /// analyzer driving the visualizer, then updates now-playing, history,
    /// the play-attribution session, and MPRIS.
    ///
    /// Song disk-caching is intentionally skipped here: capturing the encoded
    /// stream (multi-segment DASH especially) is hard and is deferred.
    /// Previously-cached files still play instantly via a `file://` URI.
    fn start_gst_audio(&mut self, track: Track, playback_url: PlaybackUrl) -> Task<cosmic::Action<Message>> {
        let now_playing = NowPlaying {
            track_id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artist_name.clone(),
            album: track.album_name.clone(),
            cover_url: track.cover_url.clone(),
            duration: track.duration as f64,
            playlist_name: self.playback_source.as_ref().map(|s| s.display_name.clone()),
        };

        // Tracks carry TIDAL's authored album replay gain; unity (0 dB) when
        // the API didn't provide one.
        let replay_gain_db = playback_url.replay_gain_db().unwrap_or(0.0);

        // Badge what TIDAL actually served, not what we asked for. Whatever
        // was staged to follow the stream before this one went with it.
        self.now_playing_quality = playback_url.stream_quality();
        self.next_stream_quality = None;

        // `as_url()` returns a ready-to-use GStreamer URI: an http(s) URL for
        // direct qualities, or an inline `data:application/dash+xml` URI for
        // DASH (HiRes) — nothing is written to disk.
        let uri = playback_url.as_url();

        tracing::info!("GStreamer audio: {} ({})", track, if playback_url.is_dash() { "DASH" } else { "direct" },);

        let analyzer = self.visualizer_state.analyzer();
        // A re-minted stream carries on from where its predecessor died, and
        // is the same play: no new history entry, no second play session.
        let resume_at = self.audio_resume_target.take();
        let player = match resume_at {
            Some(position) => crate::playback::MediaPlayer::new_audio_at(&uri, analyzer, replay_gain_db, position),
            None => crate::playback::MediaPlayer::new_audio(&uri, analyzer, replay_gain_db),
        };
        match player {
            Ok(mp) => {
                mp.set_volume(self.volume_level as f64);
                self.media_player = Some(mp);
                self.gst_transitions_seen = 0;
                self.playback_state = PlaybackState::Playing;
                self.now_playing = Some(now_playing);
                self.playback_position = resume_at.unwrap_or(0.0);
                self.stream_minted_at = Some(Instant::now());
                self.visualizer_state.set_active(true);

                let report_task = if resume_at.is_none() {
                    // Write the play, and open a TIDAL play-attribution
                    // session for it, which finalises the previous one and
                    // returns the task that reports it.
                    let started_at_ms = self.log_play_start(&track);
                    self.open_play_session(&track, Some(started_at_ms))
                } else {
                    Task::none()
                };

                // Stage the next track for gapless playback.
                let preload_task = Task::done(cosmic::Action::App(Message::PreloadNextTrack));
                let mpris_task = self.update_mpris_state();
                let mut tasks = vec![report_task, preload_task, mpris_task];
                if let Some(cover_url) = &track.cover_url
                    && !self.loaded_images.contains_key(cover_url)
                    && !self.pending_image_loads.contains(cover_url)
                {
                    tasks.push(self.load_images_for_urls(vec![cover_url.clone()]));
                }
                tasks.push(self.refresh_now_playing_lyrics(&track));
                Task::batch(tasks)
            }
            Err(e) => {
                tracing::error!("GStreamer audio playback failed: {}", e);
                self.error_message = Some(format!("Playback failed: {}", e));
                self.playback_state = PlaybackState::Stopped;
                self.now_playing = None;
                Task::none()
            }
        }
    }

    /// Advance the queue and now-playing metadata after a gapless transition
    /// into the preloaded next track, which `handle_playback_tick` observes as
    /// a new GStreamer stream-start. Determines the new index per loop mode,
    /// updates now-playing/history/session, and stages the following track's
    /// preload.
    fn handle_gapless_advance(&mut self) -> Task<cosmic::Action<Message>> {
        use crate::tidal::mpris::LoopStatus;
        let new_index = match self.loop_status {
            LoopStatus::Track => Some(self.playback_queue_index),
            LoopStatus::Playlist => {
                let next = self.playback_queue_index + 1;
                if next < self.playback_queue.len() { Some(next) } else { Some(0) }
            }
            LoopStatus::None => {
                let next = self.playback_queue_index + 1;
                if next < self.playback_queue.len() { Some(next) } else { None }
            }
        };

        if let Some(idx) = new_index
            && let Some(track) = self.playback_queue.get(idx).cloned()
        {
            self.playback_queue_index = idx;
            self.now_playing = Some(NowPlaying {
                track_id: track.id.clone(),
                title: track.title.clone(),
                artist: track.artist_name.clone(),
                album: track.album_name.clone(),
                duration: track.duration as f64,
                cover_url: track.cover_url.clone(),
                playlist_name: self.now_playing.as_ref().and_then(|np| np.playlist_name.clone()),
            });
            // The badge follows the stream: what was served for the track
            // that was staged, which is the one now playing.
            self.now_playing_quality = self.next_stream_quality.take();
            self.playback_position = 0.0;
            self.playback_state = PlaybackState::Playing;

            let started_at_ms = self.log_play_start(&track);
            let report_task = self.open_play_session(&track, Some(started_at_ms));

            let preload_task = Task::done(cosmic::Action::App(Message::PreloadNextTrack));
            let mpris_task = self.update_mpris_state();
            let mut tasks = vec![report_task, preload_task, mpris_task];
            if let Some(cover_url) = &track.cover_url
                && !self.loaded_images.contains_key(cover_url)
                && !self.pending_image_loads.contains(cover_url)
            {
                tasks.push(self.load_images_for_urls(vec![cover_url.clone()]));
            }
            tasks.push(self.refresh_now_playing_lyrics(&track));
            return Task::batch(tasks);
        }
        Task::none()
    }

    /// Handle the resolved HLS URL for a music video: start the GStreamer
    /// pipeline and surface it in the now-playing pane.
    pub fn handle_video_url_received(
        &mut self,
        version: u64,
        result: Result<(Track, String), PlaybackFailure>,
    ) -> Task<cosmic::Action<Message>> {
        if version != self.playback_resolve_version || self.playback_state != PlaybackState::Loading {
            return Task::none();
        }
        match result {
            Ok((track, url)) => {
                // Same staleness guard as the audio path: rapid skipping leaves
                // several HLS resolutions in flight and they finish out of order.
                if self.is_stale_resolution(&track) {
                    return Task::none();
                }
                self.current_video_url = Some(url.clone());

                // If the video is popped out, hand the new stream to the child
                // window instead of building an inline pipeline. A failed write
                // means the child died without us having processed its `closed`
                // event yet, so drop the stale handle and fall through to
                // inline playback rather than pretending the track is playing.
                if self.video_window.is_some() {
                    let delivered = self.video_window.as_mut().is_some_and(|child| child.send(&format!("play 0 {url}")));
                    if delivered {
                        self.playback_state = PlaybackState::Playing;
                        self.playback_position = 0.0;
                        self.now_playing = Some(NowPlaying {
                            track_id: track.id.clone(),
                            title: track.title.clone(),
                            artist: track.artist_name.clone(),
                            album: track.album_name.clone(),
                            cover_url: track.cover_url.clone(),
                            duration: track.duration as f64,
                            playlist_name: self.playback_source.as_ref().map(|s| s.display_name.clone()),
                        });
                        self.log_play_start(&track);
                        tracing::info!("Video handed to pop-out window: {}", track);
                        return Task::batch([self.update_mpris_state(), self.refresh_now_playing_lyrics(&track)]);
                    }
                    tracing::warn!("Pop-out window is gone (broken pipe); playing {} inline instead", track);
                    self.video_window = None;
                }

                match crate::playback::MediaPlayer::new_video(&url, self.visualizer_state.analyzer(), self.config.video_preamp_db)
                {
                    Ok(video) => {
                        video.set_volume(self.volume_level as f64);
                        self.video_player = Some(video);
                        // Show the overlay controls briefly when playback starts.
                        self.video_controls_shown_at = Some(std::time::Instant::now());
                        self.playback_state = PlaybackState::Playing;
                        // The video pipeline taps its decoded audio into the shared
                        // spectrum analyzer, so the now-playing visualizer animates
                        // to the music video just as it does for audio tracks.
                        self.visualizer_state.set_active(true);
                        self.now_playing = Some(NowPlaying {
                            track_id: track.id.clone(),
                            title: track.title.clone(),
                            artist: track.artist_name.clone(),
                            album: track.album_name.clone(),
                            cover_url: track.cover_url.clone(),
                            duration: track.duration as f64,
                            playlist_name: self.playback_source.as_ref().map(|s| s.display_name.clone()),
                        });
                        self.playback_position = 0.0;
                        self.log_play_start(&track);
                        tracing::info!("Video playback started: {}", track);
                        return Task::batch([self.update_mpris_state(), self.refresh_now_playing_lyrics(&track)]);
                    }
                    Err(e) => {
                        tracing::error!("Failed to start video pipeline: {}", e);
                        self.error_message = Some(format!("Failed to play video: {}", e));
                        self.playback_state = PlaybackState::Stopped;
                        self.now_playing = None;
                    }
                }
            }
            Err(failure) => return self.handle_playback_failure(failure),
        }
        Task::none()
    }

    /// Handle seek to position (percentage)
    pub fn handle_seek_to(&mut self, percent: f64) -> Task<cosmic::Action<Message>> {
        if let Some(np) = &self.now_playing
            && np.duration > 0.0
        {
            let target_pos = (percent / 100.0) * np.duration;
            tracing::info!("SeekTo: {}% -> {:.2}s (duration: {:.2}s)", percent, target_pos, np.duration);
            // Update UI position immediately for responsiveness
            self.playback_position = target_pos;
            // Store pending seek and increment version for debouncing
            self.pending_seek = Some(target_pos);
            self.seek_debounce_version = self.seek_debounce_version.wrapping_add(1);
            let version = self.seek_debounce_version;
            // Debounce: wait 50ms before actually seeking (reduced for snappier response)
            return Task::perform(
                async move {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    version
                },
                |v| cosmic::Action::App(Message::SeekDebounced(v)),
            );
        }
        Task::none()
    }

    /// Handle debounced seek execution
    pub fn handle_seek_debounced(&mut self, version: u64) -> Task<cosmic::Action<Message>> {
        // Only execute if this is the latest seek request
        if version == self.seek_debounce_version
            && let Some(target_pos) = self.pending_seek.take()
        {
            tracing::info!("SeekDebounced: executing seek to {:.2}s", target_pos);
            // Popped-out video: forward the seek to the child window.
            if self.video_window.is_some() {
                if let Some(child) = self.video_window.as_mut() {
                    // A dead pipe is handled by the `closed` event; nothing
                    // useful to do with a failed seek here.
                    let _ = child.send(&format!("seek {target_pos:.3}"));
                }
                return self.update_mpris_state();
            }
            if let Some(video) = &self.video_player {
                video.seek_secs(target_pos);
                return self.update_mpris_state();
            }
            if let Some(mp) = &self.media_player {
                mp.seek_secs(target_pos);
                return self.update_mpris_state();
            }
        }
        Task::none()
    }

    /// Handle toggle play/pause
    pub fn handle_toggle_play_pause(&mut self) -> Task<cosmic::Action<Message>> {
        // Popped-out video: drive the child over its stdin pipe.
        if self.video_window.is_some() {
            return self.toggle_video_window_playback();
        }

        // Video path: drive the GStreamer pipeline directly.
        if let Some(video) = &self.video_player {
            let new_state = match self.playback_state {
                PlaybackState::Playing => {
                    video.pause();
                    PlaybackState::Paused
                }
                PlaybackState::Paused => {
                    video.resume();
                    PlaybackState::Playing
                }
                other => other,
            };
            self.playback_state = new_state;
            // Mirror the audio path: settle the visualizer when paused (no PCM
            // flows while the pipeline is stopped), re-arm it when resuming.
            self.visualizer_state.set_active(new_state == PlaybackState::Playing);
            return self.update_mpris_state();
        }

        // GStreamer audio path: same direct pipeline control as video.
        // Resuming onto a stream near the end of its hour would play for a
        // few minutes and then fail mid-track, so re-mint it instead.
        if self.playback_state == PlaybackState::Paused
            && self.media_player.is_some()
            && self.stream_minted_at.is_some_and(|at| stream_expiring(at.elapsed()))
            && let Some(task) = self.remint_current_stream(self.playback_position)
        {
            return task;
        }
        if let Some(mp) = &self.media_player {
            let new_state = match self.playback_state {
                PlaybackState::Playing => {
                    mp.pause();
                    PlaybackState::Paused
                }
                PlaybackState::Paused => {
                    mp.resume();
                    PlaybackState::Playing
                }
                other => other,
            };
            self.playback_state = new_state;
            self.visualizer_state.set_active(new_state == PlaybackState::Playing);
            return self.update_mpris_state();
        }

        Task::none()
    }

    /// Pause or resume the video that plays in its own window, by telling
    /// the window to.
    fn toggle_video_window_playback(&mut self) -> Task<cosmic::Action<Message>> {
        let new_state = match self.playback_state {
            PlaybackState::Playing => PlaybackState::Paused,
            PlaybackState::Paused => PlaybackState::Playing,
            other => other,
        };
        if let Some(child) = self.video_window.as_mut() {
            match new_state {
                PlaybackState::Paused => {
                    let _ = child.send("pause");
                }
                PlaybackState::Playing => {
                    let _ = child.send("resume");
                }
                _ => {}
            }
        }
        self.playback_state = new_state;
        self.update_mpris_state()
    }

    /// Handle stop playback
    pub fn handle_stop_playback(&mut self) -> Task<cosmic::Action<Message>> {
        // Finalise the in-progress TIDAL play-attribution session, if any,
        // before tearing down playback state.  Reports the listen if it
        // crossed the threshold.
        let report_task = self.finalize_and_report_play_session();
        // Invalidate pending resolutions even while Loading, when no pipeline
        // exists yet. A late success or failure must not undo the user's Stop.
        self.playback_resolve_version = self.playback_resolve_version.wrapping_add(1);
        self.close_video_window_if_open();
        self.stop_video();
        self.media_player = None;
        self.playback_state = PlaybackState::Stopped;
        self.now_playing = None;
        self.now_playing_quality = None;
        self.next_stream_quality = None;
        self.playback_position = 0.0;
        self.audio_resume_target = None;
        self.video_resume_target = None;
        self.current_video_url = None;
        self.stream_minted_at = None;
        self.stream_reminted_at = None;
        self.pending_seek = None;
        self.seek_debounce_version = self.seek_debounce_version.wrapping_add(1);
        self.visualizer_state.set_active(false);
        Task::batch([report_task, self.update_mpris_state()])
    }

    /// Toggle the video pop-out: hand the current video to a separate child
    /// window (`mare-video-window`) and tear down inline playback, or kill the
    /// child and resume the video inline.
    pub fn handle_toggle_video_window(&mut self) -> Task<cosmic::Action<Message>> {
        // Already popped out → kill the child and resume inline from the last
        // reported position.
        if self.video_window.is_some() {
            let pos = self.playback_position;
            self.close_video_window_if_open();
            if let Some(url) = self.current_video_url.clone() {
                return self.resume_inline_video(&url, pos);
            }
            return Task::none();
        }

        // Pop out: only meaningful while a video is playing inline and we know
        // its URL.
        if self.video_player.is_none() {
            return Task::none();
        }
        let Some(url) = self.current_video_url.clone() else {
            return Task::none();
        };
        let pos = self.playback_position;
        let vol = self.volume_level;
        let preamp = self.config.video_preamp_db;

        // Tear down the inline pipeline first: the child owns audio+video while
        // popped out, so the parent must not also decode (echo + drift).
        self.stop_video();

        match crate::playback::VideoWindowChild::spawn(&url, pos, vol, preamp, self.video_window_tx.clone()) {
            Some(child) => {
                self.video_window = Some(child);
                tracing::info!("Video popped out into child window at {:.1}s", pos);
                Task::none()
            }
            None => {
                // Couldn't launch the companion — stay inline.
                tracing::error!("could not launch mare-video-window; staying inline");
                self.resume_inline_video(&url, pos)
            }
        }
    }

    /// Rebuild the inline video [`MediaPlayer`](crate::playback::MediaPlayer) for
    /// `url`, seeking to `pos`.
    /// Used when popping a video back in (button, window-closed, or failed
    /// spawn).
    pub(crate) fn resume_inline_video(&mut self, url: &str, pos: f64) -> Task<cosmic::Action<Message>> {
        match crate::playback::MediaPlayer::new_video_at(url, self.visualizer_state.analyzer(), self.config.video_preamp_db, pos)
        {
            Ok(video) => {
                tracing::info!("Resuming video inline at {:.1}s", pos);
                video.set_volume(self.volume_level as f64);
                self.video_player = Some(video);
                self.video_controls_shown_at = Some(std::time::Instant::now());
                self.playback_state = PlaybackState::Playing;
                self.playback_position = pos;
                // Hold the slider at `pos` until the deferred seek lands, so the
                // fresh pipeline's pre-seek 0:00 doesn't flash on the bar.
                self.video_resume_target = Some((pos, std::time::Instant::now()));
                self.visualizer_state.set_active(true);
                self.update_mpris_state()
            }
            Err(e) => {
                tracing::error!("Failed to resume inline video: {}", e);
                self.error_message = Some(format!("Failed to play video: {}", e));
                self.playback_state = PlaybackState::Stopped;
                self.now_playing = None;
                Task::none()
            }
        }
    }

    /// Handle a raw event line from the popped-out video child's stdout.
    /// Lines are `position <secs>`, `eos`, or `closed`.
    pub fn handle_video_window_event(&mut self, line: String) -> Task<cosmic::Action<Message>> {
        // Ignore late events after the child was already torn down.
        if self.video_window.is_none() {
            return Task::none();
        }
        let (kind, rest) = match line.split_once(' ') {
            Some((k, r)) => (k, r.trim()),
            None => (line.as_str(), ""),
        };
        match kind {
            "position" => {
                if let Ok(pos) = rest.parse::<f64>() {
                    self.playback_position = pos;
                    // Keep the play-attribution session's high-water mark fresh.
                    if let Some(p) = &mut self.current_play {
                        p.observe_position(pos);
                    }
                    self.count_listen_in_history();
                    // Drive the karaoke-style highlight in the lyrics view.
                    if matches!(self.view_state, crate::state::ViewState::Lyrics)
                        && let (Some(track), Some(lyrics)) =
                            (self.playback_queue.get(self.playback_queue_index), self.selected_track_lyrics.as_ref())
                        && self.selected_lyrics_track.as_ref().is_some_and(|t| t.id == track.id)
                    {
                        let next = lyrics.line_index_at(pos);
                        if next != self.current_lyric_index {
                            self.current_lyric_index = next;
                        }
                    }
                }
                Task::none()
            }
            "eos" => self.handle_video_window_eos(),
            "closed" => {
                // The user closed the child window → pop back in and resume
                // inline from the last reported position.
                let pos = self.playback_position;
                self.video_window = None;
                tracing::info!("Video window closed by user; resuming inline");
                if let Some(url) = self.current_video_url.clone() { self.resume_inline_video(&url, pos) } else { Task::none() }
            }
            _ => Task::none(),
        }
    }

    /// Advance the queue when the popped-out video reaches its end, mirroring
    /// the inline video tick's end-of-stream handling. The child stays alive
    /// for video→video transitions (the new URL is sent via `play`); it is
    /// killed when the next track is audio or the queue ends.
    fn handle_video_window_eos(&mut self) -> Task<cosmic::Action<Message>> {
        match self.loop_status {
            LoopStatus::Track => self.play_track_at_index(self.playback_queue_index),
            _ => {
                let next_index = self.playback_queue_index + 1;
                if next_index < self.playback_queue.len() {
                    self.playback_queue_index = next_index;
                    self.play_track_at_index(next_index)
                } else if self.loop_status == LoopStatus::Playlist {
                    self.playback_queue_index = 0;
                    self.play_track_at_index(0)
                } else {
                    // End of a video playlist: stop and dismiss the child window.
                    self.close_video_window_if_open();
                    self.playback_state = PlaybackState::Stopped;
                    self.now_playing = None;
                    self.playback_position = 0.0;
                    self.visualizer_state.set_active(false);
                    self.update_mpris_state()
                }
            }
        }
    }

    /// Kill the popped-out video child if one is running. No-op otherwise.
    /// Used when video playback ends, switches to audio, or stops.
    pub(crate) fn close_video_window_if_open(&mut self) {
        if let Some(mut child) = self.video_window.take() {
            // Best-effort graceful quit; `kill` is the guarantee.
            let _ = child.send("quit");
            child.kill();
            tracing::info!("Video child window closed");
        }
    }

    /// Handle playback tick — updates position, processes engine events, and
    /// hides the volume bar after a timeout.
    ///
    /// The visualizer does not need updating here: it is a self-animating
    /// widget that reads spectrum data directly from the shared
    /// `SharedSpectrumAnalyzer` and drives its own redraws via
    /// `shell.request_redraw()`.
    pub fn handle_playback_tick(&mut self) -> Task<cosmic::Action<Message>> {
        if self.video_player.is_some() {
            return self.tick_video();
        }
        if self.media_player.is_some() {
            return self.tick_audio();
        }

        // Check if volume bar should be hidden (after ~1 second)
        if self.show_volume_bar {
            self.hide_volume_bar_when_due();
        }

        Task::none()
    }

    /// A tick while a video plays inline: the position comes from the
    /// GStreamer pipeline, and the queue moves on when the stream ends.
    fn tick_video(&mut self) -> Task<cosmic::Action<Message>> {
        self.follow_video_position();
        let ended = self.video_player.as_ref().is_some_and(|v| v.is_eos() || v.poll());
        if ended {
            self.stop_video();
            if let Some(task) = self.move_on_after_the_end() {
                return task;
            }
            // Video playlist ended: close the pop-out window if it's open.
            self.close_video_window_if_open();
            return Task::none();
        }
        self.hide_volume_bar_when_due();
        Task::none()
    }

    /// Take the playback position from the playing video.
    fn follow_video_position(&mut self) {
        if self.playback_state == PlaybackState::Playing
            && let Some(video) = &self.video_player
            && let Some(pos) = video.position_secs()
        {
            // After a pop-in we hold the slider at the resume target until
            // the deferred seek lands (the pipeline reports ~0 until then),
            // with a timeout fallback so a failed seek can't freeze it.
            match self.video_resume_target {
                Some((target, since)) if pos + 1.0 < target && since.elapsed() < Duration::from_secs(6) => {
                    self.playback_position = target;
                }
                Some(_) => {
                    self.video_resume_target = None;
                    self.playback_position = pos;
                }
                None => {
                    self.playback_position = pos;
                }
            }
        }
    }

    /// A tick while audio plays: the position comes from the GStreamer
    /// pipeline, and the queue moves on when the stream ends.
    fn tick_audio(&mut self) -> Task<cosmic::Action<Message>> {
        // Drain the bus first so EOS/errors/transitions are observed.
        let errored = self.media_player.as_ref().is_some_and(|mp| mp.poll());
        let eos = self.media_player.as_ref().is_some_and(|mp| mp.is_eos());
        let ended = errored || eos;

        // Gapless transition: a staged next track started playing without
        // a pipeline rebuild. Advance the queue + metadata to match.
        let transitions = self.media_player.as_ref().map_or(0, |mp| mp.transitions());
        if transitions > self.gst_transitions_seen {
            self.gst_transitions_seen = transitions;
            tracing::info!("GStreamer gapless transition observed");
            return self.handle_gapless_advance();
        }

        self.follow_audio_position();

        if ended {
            tracing::info!("GStreamer audio ended (errored={errored}, eos={eos}, state={:?})", self.playback_state);
            // A download failure mid-track is usually an expired stream
            // rather than a finished one, so try a fresh URL before
            // treating it as the end and moving the queue on.
            if errored
                && !eos
                && let Some(task) = self.remint_current_stream(self.playback_position)
            {
                return task;
            }
            self.media_player = None;
            if let Some(task) = self.move_on_after_the_end() {
                return task;
            }
        }

        self.hide_volume_bar_when_due();
        Task::none()
    }

    /// Take the playback position from the playing audio, and with it
    /// what follows the position: the listen being counted and the line
    /// of the lyrics that is sung.
    fn follow_audio_position(&mut self) {
        if self.playback_state == PlaybackState::Playing
            && let Some(pos) = self.media_player.as_ref().and_then(|mp| mp.position_secs())
        {
            self.playback_position = pos;
            // Keep the play-attribution session's high-water mark fresh.
            if let Some(p) = &mut self.current_play {
                p.observe_position(pos);
            }
            self.count_listen_in_history();
            // Drive the karaoke-style highlight in the lyrics view.
            if matches!(self.view_state, crate::state::ViewState::Lyrics)
                && let (Some(track), Some(lyrics)) =
                    (self.playback_queue.get(self.playback_queue_index), self.selected_track_lyrics.as_ref())
                && self.selected_lyrics_track.as_ref().is_some_and(|t| t.id == track.id)
            {
                let next = lyrics.line_index_at(pos);
                if next != self.current_lyric_index {
                    self.current_lyric_index = next;
                }
            }
        }
    }

    /// What follows the end of what was playing, by the repeat mode: the
    /// same track again, the next of the queue, or the queue from its
    /// start. `None` when the queue is at its end and nothing follows:
    /// playback is then stopped.
    fn move_on_after_the_end(&mut self) -> Option<Task<cosmic::Action<Message>>> {
        if self.loop_status == LoopStatus::Track {
            return Some(self.play_track_at_index(self.playback_queue_index));
        }
        let next_index = self.playback_queue_index + 1;
        if next_index < self.playback_queue.len() {
            return Some(Task::done(cosmic::Action::App(Message::NextTrack)));
        }
        if self.loop_status == LoopStatus::Playlist {
            self.playback_queue_index = 0;
            return Some(self.play_track_at_index(0));
        }
        self.playback_state = PlaybackState::Stopped;
        self.now_playing = None;
        self.visualizer_state.set_active(false);
        None
    }

    /// Hide the volume bar a second after it was last shown.
    fn hide_volume_bar_when_due(&mut self) {
        if let Some(shown_at) = self.volume_bar_shown_at
            && shown_at.elapsed() > Duration::from_millis(1000)
        {
            self.show_volume_bar = false;
            self.volume_bar_shown_at = None;
        }
    }

    /// Handle volume adjustment from mouse wheel on panel button
    /// Handle a scroll event over a volume control.
    ///
    /// The raw delta arrives here rather than a ready-made adjustment because
    /// deciding what a scroll event is worth needs state that a view function
    /// cannot hold — see [`WheelVolume`](crate::state::WheelVolume).
    pub fn handle_volume_scroll(&mut self, delta: cosmic::iced::mouse::ScrollDelta) -> Task<cosmic::Action<Message>> {
        tracing::debug!("volume scroll: {:?}", delta);
        let change = self.wheel_volume.steps(delta, Instant::now());
        if change == 0.0 {
            return Task::none();
        }
        self.handle_adjust_volume(change)
    }

    /// Change the volume by `delta` (a step is ±0.05), clamped to 0..=1. The
    /// new level is set on whichever of the audio pipeline, the inline video
    /// pipeline and the video window exists, saved to the settings, and shown
    /// for a moment in the volume bar.
    pub fn handle_adjust_volume(&mut self, delta: f32) -> Task<cosmic::Action<Message>> {
        // Adjust volume by delta (typically ±0.05 per scroll step)
        let new_volume = (self.volume_level + delta).clamp(0.0, 1.0);
        self.volume_level = new_volume;

        // Apply to the video pipeline too, if one is active.
        if let Some(video) = &self.video_player {
            video.set_volume(new_volume as f64);
        }
        // Apply to the popped-out video child, if one is running.
        if let Some(child) = self.video_window.as_mut() {
            let _ = child.send(&format!("volume {new_volume}"));
        }
        // Apply to the audio pipeline too, if one is active.
        if let Some(mp) = &self.media_player {
            mp.set_volume(new_volume as f64);
        }

        // Persist volume to config
        self.config.volume_level = new_volume;
        self.save_config("volume");

        // Show volume bar and reset timeout
        self.show_volume_bar = true;
        self.volume_bar_shown_at = Some(Instant::now());

        tracing::info!("Volume adjusted to {:.0}% (delta: {:.2}, show_bar: {})", new_volume * 100.0, delta, self.show_volume_bar);
        Task::none()
    }

    /// Preload the next track in the queue for gapless playback.
    ///
    /// This is triggered after a track starts playing (or after a gapless
    /// transition) so the engine has the next track's audio data ready
    /// before the current one ends.
    ///
    /// Respects loop modes:
    /// - `LoopStatus::Track`: preloads the *same* track for seamless repeat.
    /// - `LoopStatus::Playlist`: wraps around to track 0 at end of queue.
    /// - `LoopStatus::None`: no preload at end of queue.
    pub fn handle_preload_next_track(&mut self) -> Task<cosmic::Action<Message>> {
        use crate::tidal::mpris::LoopStatus;

        let preload_index = match self.loop_status {
            LoopStatus::Track => {
                // Repeat-track: preload the same track for gapless repeat
                Some(self.playback_queue_index)
            }
            LoopStatus::Playlist => {
                let next = self.playback_queue_index + 1;
                if next < self.playback_queue.len() {
                    Some(next)
                } else if !self.playback_queue.is_empty() {
                    // Wrap around to the start
                    Some(0)
                } else {
                    None
                }
            }
            LoopStatus::None => {
                let next = self.playback_queue_index + 1;
                if next < self.playback_queue.len() { Some(next) } else { None }
            }
        };

        let Some(next_index) = preload_index else {
            tracing::debug!("No next track to preload (end of queue, no loop)");
            return Task::none();
        };

        let Some(track) = self.playback_queue.get(next_index).cloned() else {
            tracing::debug!("No track at preload index {}", next_index);
            return Task::none();
        };

        tracing::info!(
            "Preloading next track [{}/{}]: {} (loop: {:?})",
            next_index + 1,
            self.playback_queue.len(),
            track,
            self.loop_status,
        );

        let track_id = track.id.clone();
        let client = self.tidal_client.clone();

        Task::perform(
            async move {
                let client = client.lock().await;
                client.get_track_playback_url(&track_id).await.map(|url| (track, url)).map_err(PlaybackFailure::from)
            },
            |result| cosmic::Action::App(Message::PreloadUrlReceived(result)),
        )
    }

    /// Handle a preload URL response — stage it into the pipeline for gapless
    /// playback (consumed by about-to-finish).
    pub fn handle_preload_url_received(
        &mut self,
        result: Result<(Track, PlaybackUrl), PlaybackFailure>,
    ) -> Task<cosmic::Action<Message>> {
        match result {
            Ok((track, playback_url)) => {
                if let Some(mp) = &self.media_player {
                    let rg = playback_url.replay_gain_db().unwrap_or(0.0);
                    // Ready-to-use GStreamer URI (http(s) or inline data: DASH).
                    let uri = playback_url.as_url();
                    mp.set_next(uri, rg);
                    self.next_stream_quality = playback_url.stream_quality();
                    tracing::info!("Gapless: staged next track: {}", track);
                }
            }
            Err(e) => {
                tracing::warn!("Failed to get preload URL (gapless won't work for next transition): {}", e);
            }
        }
        Task::none()
    }

    // ═══ TIDAL play attribution helpers ════════════════════════════════════

    /// Open a new in-progress play session for `track`.
    ///
    /// Closes the previous session first (if any) so a quick track switch
    /// still finalizes the prior listen — a play that crossed the 30s /
    /// 50% threshold gets reported even if the user skips to the next one.
    /// Returns the task that reports that prior listen, to be run by the
    /// caller.
    ///
    /// `logged_at_ms` is when the track's play started, as it was written
    /// to the database ([`AppModel::log_play_start`]): the listen times
    /// that play, and puts the track in the history once it counts. With
    /// `None` the listen is reported to TIDAL and nothing else.
    pub(crate) fn open_play_session(&mut self, track: &Track, logged_at_ms: Option<i64>) -> Task<cosmic::Action<Message>> {
        // Finalize whatever was playing before (skip/replace case).
        let report_task = self.finalize_and_report_play_session();

        // The tier the setting asks for, which the event carries by the
        // name TIDAL's API gives it.
        let quality = self.config.audio_quality.to_tidlers();

        // Use the threaded container source (ALBUM / PLAYLIST / MIX /
        // ARTIST) when available so TIDAL's play_log consumer surfaces
        // the play in Recently Played.  Falls back to TRACK/track_id
        // for ad-hoc plays (favorites list, history view, MPRIS OpenUri
        // single-track playback) — those still credit royalties and
        // count toward 'Most Listened' aggregates but won't appear in
        // Recently Played per TIDAL's own SDK source.
        let (source_type, source_id) = match &self.playback_source {
            Some(s) => {
                // For Track-kind ad-hoc sources, prefer the live track's id
                // so each listen attributes individually; the source.id is
                // a placeholder in that case.
                let id = if matches!(s.kind, crate::tidal::models::PlaybackSourceKind::Track) {
                    track.id.clone()
                } else {
                    s.id.clone()
                };
                (Some(s.kind.as_tidal_str().to_string()), Some(id))
            }
            None => (Some("TRACK".to_string()), Some(track.id.clone())),
        };

        let mut play = crate::tidal::play_reporter::InProgressPlay::open(
            track.id.clone(),
            quality.to_string(),
            source_type,
            source_id,
            0.0,
            track.duration as f64,
        );
        play.logged_at_ms = logged_at_ms;
        play.uncounted = logged_at_ms.map(|_| track.clone());
        self.current_play = Some(play);
        report_task
    }

    /// Put the track of the listen in progress into the history, once that
    /// listen counts and if it is not there yet.
    ///
    /// What counts is what is reported to TIDAL
    /// ([`InProgressPlay::meets_threshold`](crate::tidal::play_reporter::InProgressPlay::meets_threshold)):
    /// a track skipped too soon is no more in the history than it is a
    /// listen there. Called as the position moves, so that a track is in
    /// the history while it still plays, and once more as the listen ends.
    pub(crate) fn count_listen_in_history(&mut self) {
        let Some(play) = self.current_play.as_mut() else {
            return;
        };
        if !play.meets_threshold() {
            return;
        }
        if let (Some(track), Some(started_at_ms)) = (play.uncounted.take(), play.logged_at_ms) {
            self.play_history.record(&track, started_at_ms);
        }
    }

    /// Finalize the current in-progress session: write its length to its
    /// play in the database and, if the listen exceeded the threshold (30s
    /// OR 50%), see that its track is in the history and return the task
    /// that hands it to the reporter.
    ///
    /// The listen ends now, on the UI thread: its end time is taken here.
    /// Handing it over needs the client, whose lock a request to TIDAL may
    /// hold for as long as it takes, so that part is a task: a stop or a
    /// change of track does not wait for it.
    ///
    /// Safe to call when no session is open (no task).  Drops the session
    /// either way, so callers should `open_play_session` before the next
    /// listen if they want it tracked.
    pub(crate) fn finalize_and_report_play_session(&mut self) -> Task<cosmic::Action<Message>> {
        // The listen is over: if it counts, and the position's last move
        // did not say so yet, the track goes into the history now.
        self.count_listen_in_history();
        let Some(in_progress) = self.current_play.take() else {
            return Task::none();
        };
        // The play is told how long every listen lasted, a skip's too.
        if let Some(started_at_ms) = in_progress.logged_at_ms {
            let listened_ms = (in_progress.listened_s() * 1000.0).round() as i64;
            self.finish_logged_play(&in_progress.track_id, started_at_ms, listened_ms);
        }
        if !in_progress.meets_threshold() {
            tracing::debug!(
                track = %in_progress.track_id,
                listened = in_progress.listened_s(),
                duration = in_progress.duration_s,
                "play below threshold; skipping report",
            );
            return Task::none();
        }
        let track_id = in_progress.track_id.clone();
        let session = in_progress.finalize();
        let client = self.tidal_client.clone();
        let reporter = self.play_reporter.clone();
        Task::future(async move {
            if client.lock().await.report_play(&reporter, session).await {
                tracing::info!(track = %track_id, "play reported");
            } else {
                tracing::debug!(track = %track_id, "no session available; skipping report");
            }
        })
        .discard()
    }
}

#[cfg(test)]
mod stream_lifetime_tests {
    use super::{STREAM_LIFETIME, STREAM_REFRESH_MARGIN, stream_expiring};
    use std::time::Duration;

    #[test]
    fn a_fresh_stream_is_used_as_is() {
        assert!(!stream_expiring(Duration::ZERO));
        assert!(!stream_expiring(Duration::from_secs(30 * 60)));
    }

    #[test]
    fn a_stream_inside_the_margin_is_reminted() {
        // The margin exists so a track resumed at 56 minutes does not play
        // for four minutes and then die mid-song.
        assert!(!stream_expiring(STREAM_LIFETIME - STREAM_REFRESH_MARGIN - Duration::from_secs(1)));
        assert!(stream_expiring(STREAM_LIFETIME - STREAM_REFRESH_MARGIN));
        assert!(stream_expiring(Duration::from_secs(56 * 60)));
    }

    #[test]
    fn a_stream_past_its_hour_is_reminted() {
        assert!(stream_expiring(STREAM_LIFETIME));
        assert!(stream_expiring(Duration::from_secs(3 * 60 * 60)));
    }
}

#[cfg(test)]
mod resolution_tests {
    use super::{AppModel, LoopStatus, PlaybackFailure, PlaybackState, PlaybackUrl, Track};
    use cosmic::Application;

    fn app() -> AppModel {
        // Do not execute startup tasks: these tests exercise synchronous state
        // transitions, without authentication, D-Bus services or media pipelines.
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        app.playback_queue =
            ["A", "B", "A"].into_iter().map(|id| Track { id: id.into(), title: id.into(), ..Track::default() }).collect();
        app.playback_state = PlaybackState::Loading;
        app.playback_resolve_version = 10;
        app
    }

    #[tokio::test]
    async fn stale_audio_and_video_failures_leave_the_current_request_alone() {
        let mut app = app();
        app.playback_queue_index = 1;
        for failure in [PlaybackFailure::Unavailable, PlaybackFailure::Rejected, PlaybackFailure::Failed("offline".into())] {
            drop(app.handle_playback_url_received(9, Err(failure.clone())));
            drop(app.handle_video_url_received(9, Err(failure)));
            assert_eq!(app.playback_queue_index, 1);
            assert_eq!(app.playback_state, PlaybackState::Loading);
            assert!(app.error_message.is_none());
        }
    }

    #[tokio::test]
    async fn revisiting_the_same_track_does_not_accept_an_old_success() {
        let mut app = app();
        let first = app.playback_queue[0].clone();
        drop(app.play_track_at_index(1));
        drop(app.play_track_at_index(2));
        drop(app.handle_playback_url_received(
            10,
            Ok((first.clone(), PlaybackUrl::Direct("invalid://must-not-play".into(), None, None))),
        ));
        drop(app.handle_video_url_received(10, Ok((first, "invalid://must-not-play".into()))));
        assert_eq!(app.playback_queue_index, 2);
        assert_eq!(app.playback_state, PlaybackState::Loading);
        assert!(app.media_player.is_none());
        assert!(app.video_player.is_none());
        assert!(app.now_playing.is_none());
    }

    #[tokio::test]
    async fn stop_during_loading_invalidates_all_pending_resolutions() {
        let mut app = app();
        let track = app.playback_queue[0].clone();
        app.audio_resume_target = Some(90.0);
        drop(app.handle_stop_playback());
        assert_ne!(app.playback_resolve_version, 10);
        drop(app.handle_playback_url_received(
            10,
            Ok((track.clone(), PlaybackUrl::Direct("invalid://must-not-play".into(), None, None))),
        ));
        drop(app.handle_video_url_received(10, Ok((track, "invalid://must-not-play".into()))));
        drop(app.handle_playback_url_received(10, Err(PlaybackFailure::Unavailable)));
        drop(app.handle_video_url_received(10, Err(PlaybackFailure::Rejected)));
        assert_eq!(app.playback_state, PlaybackState::Stopped);
        assert_eq!(app.playback_queue_index, 0);
        assert!(app.error_message.is_none());
        assert!(app.audio_resume_target.is_none());
    }

    #[tokio::test]
    async fn unavailable_queue_terminates_in_every_repeat_mode() {
        for mode in [LoopStatus::None, LoopStatus::Track, LoopStatus::Playlist] {
            for shuffled in [false, true] {
                let mut app = app();
                app.loop_status = mode;
                app.shuffle_enabled = shuffled;
                for index in 0..app.playback_queue.len() {
                    app.audio_resume_target = Some(90.0);
                    let version = app.playback_resolve_version;
                    drop(app.handle_playback_url_received(version, Err(PlaybackFailure::Unavailable)));
                    assert!(app.audio_resume_target.is_none());
                    if index + 1 < app.playback_queue.len() {
                        assert_eq!(app.playback_queue_index, index + 1);
                        assert_eq!(app.playback_state, PlaybackState::Loading);
                    } else {
                        assert_eq!(app.playback_state, PlaybackState::Stopped);
                    }
                }
                // The last completion cannot restart a stopped queue.
                let version = app.playback_resolve_version;
                drop(app.handle_playback_url_received(version, Err(PlaybackFailure::Unavailable)));
                assert_eq!(app.playback_state, PlaybackState::Stopped);
            }
        }
    }

    #[tokio::test]
    async fn an_unavailable_video_uses_the_same_skip_policy() {
        let mut app = app();
        app.playback_queue[0].is_video = true;
        drop(app.handle_video_url_received(10, Err(PlaybackFailure::Unavailable)));
        assert_eq!(app.playback_queue_index, 1);
        assert_eq!(app.playback_state, PlaybackState::Loading);
    }

    #[tokio::test]
    async fn a_single_unavailable_item_does_not_repeat_forever() {
        let mut app = app();
        app.playback_queue.truncate(1);
        app.loop_status = LoopStatus::Playlist;
        drop(app.handle_playback_url_received(10, Err(PlaybackFailure::Unavailable)));
        assert_eq!(app.playback_queue_index, 0);
        assert_eq!(app.playback_state, PlaybackState::Stopped);
    }

    #[tokio::test]
    async fn other_failures_stop_without_advancing_or_retaining_resume_state() {
        for failure in [PlaybackFailure::Rejected, PlaybackFailure::Failed("offline".into())] {
            let mut app = app();
            app.audio_resume_target = Some(90.0);
            app.playback_position = 90.0;
            drop(app.handle_playback_url_received(10, Err(failure)));
            assert_eq!(app.playback_state, PlaybackState::Stopped);
            assert_eq!(app.playback_queue_index, 0);
            assert_eq!(app.playback_position, 0.0);
            assert!(app.now_playing.is_none());
            assert!(app.now_playing_quality.is_none());
            assert!(app.audio_resume_target.is_none());
            assert!(app.error_message.is_some());
        }
    }
}

#[cfg(test)]
mod gapless_tests {
    use super::{AppModel, PlaybackState, Track};
    use crate::tidal::models::StreamQuality;
    use cosmic::Application;

    fn served(quality: &str) -> Option<StreamQuality> {
        Some(StreamQuality { quality: quality.into(), sample_rate: None, bit_depth: None })
    }

    /// The badge is of the stream that plays. A gapless transition changes
    /// the stream without a new request, so what was served for the staged
    /// track is kept with it, and shown when it starts.
    #[tokio::test]
    async fn the_quality_badge_follows_a_gapless_transition() {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        app.playback_queue = ["A", "B", "C"].into_iter().map(|id| Track { id: id.into(), ..Track::default() }).collect();
        app.playback_queue_index = 0;
        app.playback_state = PlaybackState::Playing;
        app.now_playing_quality = served("HI_RES_LOSSLESS");
        app.next_stream_quality = served("LOSSLESS");

        drop(app.handle_gapless_advance());
        assert_eq!(app.playback_queue_index, 1);
        assert_eq!(app.now_playing_quality, served("LOSSLESS"));
        assert_eq!(app.next_stream_quality, None, "used once");

        // A transition into a track of which nothing is known does not keep
        // the badge of the one before.
        drop(app.handle_gapless_advance());
        assert_eq!(app.playback_queue_index, 2);
        assert_eq!(app.now_playing_quality, None);

        // What was staged goes with the pipeline it was staged in.
        app.next_stream_quality = served("LOW");
        drop(app.play_track_at_index(0));
        assert_eq!(app.next_stream_quality, None);
        app.next_stream_quality = served("LOW");
        drop(app.handle_stop_playback());
        assert_eq!(app.next_stream_quality, None);
    }
}

#[cfg(test)]
mod end_of_track_tests {
    use super::{AppModel, LoopStatus, NowPlaying, PlaybackState, Track};
    use cosmic::Application;

    /// A model playing the track at `index` of a queue of three.
    fn playing(index: usize, repeat: LoopStatus) -> AppModel {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        app.playback_queue = ["1", "2", "3"].map(|id| Track { id: id.into(), duration: 200, ..Track::default() }).to_vec();
        app.playback_queue_index = index;
        app.loop_status = repeat;
        app.shuffle_enabled = false;
        app.playback_state = PlaybackState::Playing;
        app.now_playing = Some(NowPlaying::default());
        app
    }

    #[tokio::test]
    async fn what_follows_the_end_of_a_track_is_by_the_repeat_mode() {
        let mut again = playing(1, LoopStatus::Track);
        assert!(again.move_on_after_the_end().is_some(), "the same track again");
        assert_eq!(again.playback_queue_index, 1);

        let mut next = playing(1, LoopStatus::None);
        assert!(next.move_on_after_the_end().is_some(), "the next of the queue");
        assert_eq!(next.playback_queue_index, 1, "which the message it sends moves to");

        let mut round = playing(2, LoopStatus::Playlist);
        assert!(round.move_on_after_the_end().is_some(), "the queue from its start");
        assert_eq!(round.playback_queue_index, 0);
    }

    #[tokio::test]
    async fn at_the_end_of_the_queue_nothing_follows_and_playback_is_stopped() {
        let mut app = playing(2, LoopStatus::None);
        assert!(app.move_on_after_the_end().is_none());
        assert_eq!(app.playback_state, PlaybackState::Stopped);
        assert!(app.now_playing.is_none());
        assert_eq!(app.playback_queue_index, 2);
    }

    #[tokio::test]
    async fn the_playback_mode_goes_round_from_off_to_shuffle_to_repeat_all_to_repeat_track() {
        let mut app = playing(0, LoopStatus::None);
        let mut seen = Vec::new();
        for _ in 0..4 {
            drop(app.handle_cycle_playback_mode());
            seen.push((app.shuffle_enabled, app.loop_status));
        }
        assert_eq!(
            seen,
            [(true, LoopStatus::None), (false, LoopStatus::Playlist), (false, LoopStatus::Track), (false, LoopStatus::None)]
        );
    }

    #[tokio::test]
    async fn a_repeat_mode_that_is_already_set_tells_nobody() {
        let mut app = playing(0, LoopStatus::Track);
        assert_eq!(app.handle_set_loop_status(LoopStatus::Track).units(), 0);
        drop(app.handle_set_loop_status(LoopStatus::Playlist));
        assert_eq!(app.loop_status, LoopStatus::Playlist);
    }
}

#[cfg(test)]
mod play_report_tests {
    use super::{AppModel, Track};
    use crate::tidal::models::PlaybackSource;
    use cosmic::Application;

    /// A model with a listen of a 200 s track open, `heard` seconds into it.
    fn listening(heard: f64) -> AppModel {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        drop(app.open_play_session(&Track { id: "1".into(), duration: 200, ..Track::default() }, None));
        if let Some(play) = app.current_play.as_mut() {
            play.observe_position(heard);
        }
        app
    }

    #[tokio::test]
    async fn only_a_listen_that_counts_is_handed_to_the_reporter() {
        let mut skipped = listening(10.0);
        assert_eq!(skipped.finalize_and_report_play_session().units(), 0, "ten seconds is a skip");
        assert!(skipped.current_play.is_none());

        let mut heard = listening(45.0);
        assert!(heard.finalize_and_report_play_session().units() > 0);
        assert!(heard.current_play.is_none(), "the listen is over either way");
        assert_eq!(heard.finalize_and_report_play_session().units(), 0, "and is reported once");
    }

    /// A task holds the client's lock for as long as its request to TIDAL
    /// takes. Ending a listen must not wait for it: the report is a task.
    #[tokio::test]
    async fn stopping_and_changing_track_do_not_wait_for_a_request_in_flight() {
        let mut app = listening(45.0);
        let client = app.tidal_client.clone();
        let _request_in_flight = client.lock().await;

        assert!(app.open_play_session(&Track { id: "2".into(), duration: 200, ..Track::default() }, None).units() > 0);
        assert_eq!(app.current_play.as_ref().map(|play| play.track_id.as_str()), Some("2"), "the next listen is open");

        if let Some(play) = app.current_play.as_mut() {
            play.observe_position(120.0);
        }
        assert!(app.handle_stop_playback().units() > 0);
        assert!(app.current_play.is_none());
    }

    /// A model writing its plays to a database in memory.
    async fn logging() -> (AppModel, crate::cache::Db) {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        let Ok(db) = crate::cache::Db::open(std::path::Path::new(":memory:")).await else {
            panic!("no database");
        };
        app.play_history.clear();
        app.cache_db = Some(db.clone());
        (app, db)
    }

    fn track(id: &str) -> Track {
        Track { id: id.into(), title: format!("Track {id}"), duration: 200, ..Track::default() }
    }

    /// Start a track at `started_at_ms`, eight hours west of UTC, as the
    /// playback handlers do: the play, then a listen.
    fn start(app: &mut AppModel, track: &Track, started_at_ms: i64) {
        app.log_play_start_at(track, started_at_ms, -28_800);
        if !track.is_video {
            drop(app.open_play_session(track, Some(started_at_ms)));
        }
    }

    fn hear(app: &mut AppModel, seconds: f64) {
        if let Some(play) = app.current_play.as_mut() {
            play.observe_position(seconds);
        }
    }

    fn served(quality: &str) -> Option<crate::tidal::models::StreamQuality> {
        Some(crate::tidal::models::StreamQuality { quality: quality.into(), sample_rate: None, bit_depth: None })
    }

    /// The plays in the database, once `want` of them are there, and those
    /// of them that `ended` have their length: the writes are tasks, which
    /// run when the test lets them.
    async fn saved(db: &crate::cache::Db, want: usize, ended: usize) -> Vec<String> {
        let mut rows = Vec::new();
        for _ in 0..1000 {
            tokio::task::yield_now().await;
            rows = db.play_rows().await;
            let timed = rows.iter().filter(|row| row.split(' ').nth(2).is_some_and(|length| length != "-")).count();
            if rows.len() == want && timed == ended {
                break;
            }
        }
        rows
    }

    #[tokio::test]
    async fn every_start_is_a_play_in_the_database_with_what_is_known_of_it_and_how_long_it_lasted() {
        let (mut app, db) = logging().await;

        // An album's track is picked: the queue is the album from there on.
        let album: std::sync::Arc<[Track]> = [track("1"), track("2")].into();
        drop(app.handle_play_track_list(album, 0, Some(PlaybackSource::album("77", "Tago Mago"))));
        app.now_playing_quality = served("HI_RES_LOSSLESS");
        start(&mut app, &track("1"), 1_000);
        hear(&mut app, 10.0);
        // The queue brings the next one, served in another quality. The
        // first was skipped: its ten seconds are kept, and it is not in
        // the history.
        app.now_playing_quality = served("LOSSLESS");
        start(&mut app, &track("2"), 2_000);
        assert!(app.play_history.is_empty());
        hear(&mut app, 45.5);
        // The same track again, as on repeat: another play, with its own length.
        start(&mut app, &track("2"), 3_000);
        hear(&mut app, 200.0);
        // Then a shuffle of the favourites, which are no container and in
        // which nothing is picked; and a video, which has no listen to time
        // it, and no quality of its own.
        drop(app.handle_shuffle_play([track("3")].into(), Some(PlaybackSource::ad_hoc("Favorites"))));
        start(&mut app, &track("3"), 4_000);
        hear(&mut app, 61.0);
        drop(app.handle_stop_playback());
        app.now_playing_quality = served("LOSSLESS");
        start(&mut app, &Track { is_video: true, ..track("video") }, 5_000);

        assert_eq!(
            saved(&db, 5, 4).await,
            [
                "1000 1 10000 -28800 album 77 Tago Mago HI_RES_LOSSLESS 1",
                "2000 2 45500 -28800 album 77 Tago Mago LOSSLESS 0",
                "3000 2 200000 -28800 album 77 Tago Mago LOSSLESS 0",
                "4000 3 61000 -28800 - - - LOSSLESS 0",
                "5000 video - -28800 - - - - 0",
            ]
        );

        // The history in memory is what the database would give at the next
        // start: each track once, the latest first.
        let in_memory: Vec<(String, i64)> =
            app.play_history.entries().iter().map(|entry| (entry.track.id.clone(), entry.played_at_ms)).collect();
        let loaded: Vec<(String, i64)> = crate::handlers::misc::load_play_history(&db)
            .await
            .into_iter()
            .map(|entry| (entry.track.id, entry.played_at_ms))
            .collect();
        assert_eq!(in_memory, [("video".to_string(), 5_000), ("3".to_string(), 4_000), ("2".to_string(), 3_000)]);
        assert_eq!(loaded, in_memory, "the skipped track is in neither");

        app.handle_clear_history();
        assert!(app.play_history.is_empty());
        assert!(saved(&db, 0, 0).await.is_empty());
        assert!(db.get_history().await.is_empty());
    }

    /// The history has what TIDAL is told of: a track is in it once its
    /// listen counts, while it still plays, and a skip never is. A video,
    /// which nothing times, is in it as it starts.
    #[tokio::test]
    async fn a_track_is_in_the_history_once_its_listen_counts_and_a_skip_never_is() {
        let (mut app, _db) = logging().await;
        let history = |app: &AppModel| -> Vec<(String, i64)> {
            app.play_history.entries().iter().map(|entry| (entry.track.id.clone(), entry.played_at_ms)).collect()
        };

        start(&mut app, &track("1"), 1_000);
        hear(&mut app, 29.9);
        app.count_listen_in_history();
        assert!(history(&app).is_empty(), "not yet");
        hear(&mut app, 30.0);
        app.count_listen_in_history();
        assert_eq!(history(&app), [("1".to_string(), 1_000)], "as soon as it counts, at the time it started");
        assert!(app.current_play.is_some(), "and it plays on");

        // The next one is skipped: nothing is added, then or when it ends.
        start(&mut app, &track("2"), 2_000);
        hear(&mut app, 12.0);
        app.count_listen_in_history();
        start(&mut app, &track("3"), 3_000);
        assert_eq!(history(&app), [("1".to_string(), 1_000)]);

        // One whose position was last seen under the mark, and that ends
        // over it, goes in as it ends.
        hear(&mut app, 100.0);
        drop(app.handle_stop_playback());
        assert_eq!(history(&app), [("3".to_string(), 3_000), ("1".to_string(), 1_000)]);

        // The first again, skipped this time, stays where its play put it.
        start(&mut app, &track("1"), 4_000);
        hear(&mut app, 3.0);
        drop(app.handle_stop_playback());
        assert_eq!(history(&app), [("3".to_string(), 3_000), ("1".to_string(), 1_000)]);

        start(&mut app, &Track { is_video: true, ..track("video") }, 5_000);
        assert_eq!(history(&app).first(), Some(&("video".to_string(), 5_000)));

        // A listen that is no play in the database is TIDAL's business only.
        drop(app.open_play_session(&track("unlogged"), None));
        hear(&mut app, 100.0);
        drop(app.handle_stop_playback());
        assert_eq!(history(&app).len(), 3);
    }

    /// A picked track that never starts, because the user moved on before
    /// it did, does not make the next play a picked one.
    #[tokio::test]
    async fn only_the_very_track_that_was_chosen_is_a_picked_play() {
        let (mut app, db) = logging().await;
        let queue: std::sync::Arc<[Track]> = [track("1"), track("2")].into();
        drop(app.handle_play_track_list(queue.clone(), 0, None));
        start(&mut app, &track("2"), 1_000);
        start(&mut app, &track("1"), 2_000);
        drop(app.handle_play_track_list(queue, 1, None));
        start(&mut app, &track("2"), 3_000);
        let picked: Vec<String> =
            saved(&db, 3, 2).await.iter().map(|row| row.rsplit(' ').next().unwrap_or_default().to_string()).collect();
        assert_eq!(picked, ["0", "0", "1"]);
    }

    /// The stats leave out skips by a rule said twice: in SQL, for the
    /// database to count by, and in Rust, for the reports to TIDAL. They
    /// must say the same of every listen.
    #[tokio::test]
    async fn the_database_and_the_reports_agree_on_what_a_skip_is() {
        use crate::cache::plays::{PlayStart, StatsLimits};
        use crate::handlers::misc::track_row;
        use crate::tidal::play_reporter::listen_counts;
        let (_app, db) = logging().await;

        let mut want = Vec::new();
        let mut case = 0;
        for duration_s in [0u32, 1, 40, 59, 60, 61, 200, 4_000] {
            let half_ms = i64::from(duration_s) * 500;
            for listened_ms in [0, 1, half_ms - 1, half_ms, half_ms + 1, 29_999, 30_000, 30_001, 3_000_000] {
                if listened_ms < 0 {
                    continue;
                }
                case += 1;
                let one = Track { duration: duration_s, ..track(&format!("{duration_s}s-{listened_ms}ms")) };
                // Twice, to be among the most played if it counts.
                for started_at_ms in [case, case + 1_000_000] {
                    db.put_play_start(&track_row(&one), &PlayStart { started_at_ms, ..PlayStart::default() }).await;
                    db.put_play_length(&one.id, started_at_ms, listened_ms).await;
                }
                if listen_counts(listened_ms as f64 / 1000.0, f64::from(duration_s)) {
                    want.push(one.id);
                }
            }
        }
        let limits = StatsLimits { candidates: 1_000, rows: 1_000, ..crate::handlers::misc::stats_limits() };
        let stats = db.play_stats(limits).await;
        let mut counted: Vec<String> = stats.most_played.into_iter().map(|played| played.track.id).collect();
        counted.sort();
        // Some lengths are two of the cases at once (half of a minute is
        // thirty seconds).
        want.sort();
        want.dedup();
        assert!(want.len() > 20 && want.len() < case as usize, "some of each");
        assert_eq!(counted, want);
    }

    #[tokio::test]
    async fn nothing_is_queued_when_nobody_is_signed_in() {
        let app = listening(45.0);
        let session = app.current_play.clone().map(|play| play.finalize());
        let queued = match session {
            Some(session) => app.tidal_client.lock().await.report_play(&app.play_reporter, session).await,
            None => true,
        };
        assert!(!queued);
    }
}
