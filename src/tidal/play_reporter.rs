// SPDX-License-Identifier: GPL-3.0-only

//! Decide which listens to report to TIDAL, so they count for the user's
//! Recently Played, recommendations and artist royalties.
//!
//! Sending is tidlers' job: [`PlaybackReporter`](tidlers::client::api::events::PlaybackReporter)
//! queues finished listens and posts them to TIDAL's event producer from a
//! background task, so playback never waits on the network. This module
//! keeps what is Maré's policy rather than TIDAL's protocol: tracking the
//! listen in progress and only reporting it once it counts as a play.
//!
//! ## Recently Played vs aggregate counters
//!
//! `source_type` / `source_id` decide where a play shows up:
//! * `ALBUM` / `PLAYLIST` / `MIX` / `ARTIST` container listens surface in
//!   Recently Played and credit royalties.
//! * `TRACK` listens count toward "Most Listened" aggregates but **don't**
//!   surface in Recently Played.

use std::time::{SystemTime, UNIX_EPOCH};

use tidlers::client::models::events::PlaybackSession;
use uuid::Uuid;

/// Bookkeeping for the currently-playing track's listen.
///
/// The playback handler opens one of these when a track starts, updates
/// `last_position_s` on every tick, and turns it into a [`PlaybackSession`]
/// via [`InProgressPlay::finalize`] when the track ends.
#[derive(Debug, Clone)]
pub struct InProgressPlay {
    /// A fresh UUID for this listen, sent as the event's `playbackSessionId`.
    pub session_id: String,
    /// The track listened to.
    pub track_id: String,
    /// e.g. `"HI_RES_LOSSLESS"`, `"LOSSLESS"`, `"HIGH"`, `"LOW"`.
    pub quality: String,
    /// Container that started this listen: `"ALBUM"`, `"PLAYLIST"`,
    /// `"MIX"`, `"ARTIST"`, or `"TRACK"` when there is no container.
    pub source_type: Option<String>,
    /// The id of that container; the track's own id when there is none.
    pub source_id: Option<String>,
    /// When the listen began, in Unix milliseconds.
    pub start_ts_ms: u64,
    /// Where in the track the listen began, in seconds.
    pub start_position_s: f64,
    /// High-water mark of the position seen during this listen.  Track
    /// position can drop briefly at end-of-track when the engine resets
    /// before the next-track transition; using the max preserves the
    /// real listened duration.
    pub last_position_s: f64,
    /// Total track duration in seconds (for the 50%-listened threshold).
    pub duration_s: f64,
    /// When this listen's play started, as the database has it: with the
    /// track, the name of the play its length is written to when it ends.
    /// `None` for a listen whose play was not written.
    pub logged_at_ms: Option<i64>,
    /// The track, until the listen counts: then it is put in the history
    /// and this is `None`. A listen that never counts takes it along, so
    /// a skip leaves no trace there.
    pub uncounted: Option<crate::tidal::models::Track>,
}

/// Whether a listen of `listened_s` seconds to a track `duration_s` long
/// counts as a play: 30 seconds, or half the track, whichever comes first.
/// Matches the threshold Spotify and Apple Music use — short skips don't
/// generate spurious plays.
pub fn listen_counts(listened_s: f64, duration_s: f64) -> bool {
    listened_s >= 30.0 || (duration_s > 0.0 && listened_s >= duration_s / 2.0)
}

impl InProgressPlay {
    /// Open a new listen of `track_id`.
    pub fn open(
        track_id: String,
        quality: String,
        source_type: Option<String>,
        source_id: Option<String>,
        start_position_s: f64,
        duration_s: f64,
    ) -> Self {
        Self {
            session_id: Uuid::new_v4().to_string(),
            track_id,
            quality,
            source_type,
            source_id,
            start_ts_ms: now_ms(),
            start_position_s,
            last_position_s: start_position_s,
            duration_s,
            logged_at_ms: None,
            uncounted: None,
        }
    }

    /// How much of the track was heard in this listen, in seconds: from
    /// where it began to the furthest position seen.
    pub fn listened_s(&self) -> f64 {
        (self.last_position_s - self.start_position_s).max(0.0)
    }

    /// Bump `last_position_s` to `pos_s` if it's higher than the current
    /// high-water mark.  Cheap to call on every playback tick.
    pub fn observe_position(&mut self, pos_s: f64) {
        if pos_s > self.last_position_s {
            self.last_position_s = pos_s;
        }
    }

    /// True if the listen counts as a play ([`listen_counts`]).
    pub fn meets_threshold(&self) -> bool {
        listen_counts(self.listened_s(), self.duration_s)
    }

    /// Consume `self` and produce the finished listen, ending now.
    pub fn finalize(self) -> PlaybackSession {
        PlaybackSession {
            playback_session_id: self.session_id,
            track_id: self.track_id,
            quality: self.quality,
            source_type: self.source_type,
            source_id: self.source_id,
            start_timestamp_ms: self.start_ts_ms,
            end_timestamp_ms: now_ms(),
            start_position_s: self.start_position_s,
            end_position_s: self.last_position_s,
        }
    }
}

/// Now, in Unix milliseconds.
fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_progress_threshold_30s_listen() {
        let mut p = InProgressPlay::open("42".into(), "LOSSLESS".into(), None, None, 0.0, 300.0);
        assert!(!p.meets_threshold());
        p.observe_position(29.5);
        assert!(!p.meets_threshold());
        p.observe_position(30.0);
        assert!(p.meets_threshold());
    }

    #[test]
    fn in_progress_threshold_half_duration() {
        // Short track: 50% = 10s, less than the 30s cutoff.
        let mut p = InProgressPlay::open("42".into(), "LOSSLESS".into(), None, None, 0.0, 20.0);
        p.observe_position(9.0);
        assert!(!p.meets_threshold());
        p.observe_position(10.0);
        assert!(p.meets_threshold());
    }

    #[test]
    fn in_progress_observe_is_high_water_mark() {
        // Engine may briefly snap position back to 0 right before a track
        // switch.  observe_position must not regress.
        let mut p = InProgressPlay::open("42".into(), "LOSSLESS".into(), None, None, 0.0, 300.0);
        p.observe_position(200.0);
        p.observe_position(0.0);
        assert_eq!(p.last_position_s, 200.0);
    }

    #[test]
    fn finalize_reports_the_listened_span_and_source() {
        let mut p = InProgressPlay::open("42".into(), "LOSSLESS".into(), Some("ALBUM".into()), Some("999".into()), 5.0, 300.0);
        p.observe_position(185.0);
        let session_id = p.session_id.clone();
        let start_ts_ms = p.start_ts_ms;
        let s = p.finalize();
        assert_eq!(s.playback_session_id, session_id);
        assert_eq!(s.track_id, "42");
        assert_eq!(s.quality, "LOSSLESS");
        assert_eq!(s.source_type.as_deref(), Some("ALBUM"));
        assert_eq!(s.source_id.as_deref(), Some("999"));
        assert_eq!(s.start_timestamp_ms, start_ts_ms);
        assert!(s.end_timestamp_ms >= start_ts_ms);
        assert_eq!(s.start_position_s, 5.0);
        assert_eq!(s.end_position_s, 185.0);
    }
}
