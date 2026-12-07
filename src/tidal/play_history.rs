// SPDX-License-Identifier: GPL-3.0-only

//! Local play history for Maré Player.
//!
//! TIDAL's API does not expose a per-track "recently played" endpoint, so we
//! maintain one locally.  Each time a track starts playing successfully its
//! metadata is prepended to an ordered in-memory list and upserted as a single
//! row into the cache database's `play_history` table.  Duplicates are
//! collapsed: if the same track is played again it is moved to the front
//! rather than appearing twice.
//!
//! The history is unbounded — every track ever played is retained.
//!
//! Beside it is the **play log**: one [`Play`] for every time a track
//! started, with how long it was listened to once that is known. Where the
//! history says *what* was played and when last, the log says how often,
//! for how long, and from which album, playlist, mix or artist. It is kept
//! the same way, in the `play_log` table, and is cleared with the history.
//! It begins when this player began to keep it: tracks played before then
//! are in the history only.

use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::tidal::models::{PlaybackSource, PlaybackSourceKind, Track};

/// A timestamped history entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// The track that was played.
    pub track: Track,
    /// UTC timestamp (ISO-8601) of when playback started.
    pub played_at: String,
}

/// One play of a track: an entry of the play log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Play {
    /// The track or video played.
    pub track_id: String,
    /// When it started, in Unix milliseconds. With the track, this names
    /// the play.
    pub started_at_ms: i64,
    /// How much of it was heard, in milliseconds. `None` while it plays, and
    /// for good where the end was not seen: a video, or a track that was
    /// playing when the player quit.
    pub listened_ms: Option<i64>,
    /// What it was played from: an album, a playlist, a mix, an artist's
    /// top tracks or a track's radio, with the name the now-playing bar gave
    /// it. `None` for a play from no such thing: the favourites, the
    /// history, search, a link.
    pub source: Option<PlaybackSource>,
}

impl HistoryEntry {
    /// Parse [`played_at`](Self::played_at) (RFC-3339) into epoch milliseconds
    /// for the `play_history` table's ordering column, falling back to the
    /// current time if the stored string can't be parsed.
    pub fn played_at_millis(&self) -> i64 {
        chrono::DateTime::parse_from_rfc3339(&self.played_at)
            .map(|dt| dt.timestamp_millis())
            .unwrap_or_else(|_| chrono::Utc::now().timestamp_millis())
    }

    /// Serialise this entry to JSON bytes, or `None` on failure.
    ///
    /// Used to persist one row into the cache database's `play_history` table.
    pub fn to_json(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self)
            .map_err(|e| {
                warn!("Failed to serialise play history entry: {}", e);
                e
            })
            .ok()
    }
}

/// Local play history backed by the API disk cache.
#[derive(Debug, Clone, Default)]
pub struct PlayHistory {
    /// Ordered list of history entries, most-recent first.
    entries: Vec<HistoryEntry>,
    /// The play log, oldest first.
    plays: Vec<Play>,
}

impl PlayHistory {
    /// Create an empty history.
    pub fn new() -> Self {
        Self { entries: Vec::new(), plays: Vec::new() }
    }

    /// Replace all entries (used after the database loads them at startup).
    pub fn set_entries(&mut self, entries: Vec<HistoryEntry>) {
        self.entries = entries;
    }

    /// Put the play log loaded from the database before whatever was
    /// played since the player started.
    pub fn set_plays(&mut self, mut loaded: Vec<Play>) {
        loaded.append(&mut self.plays);
        self.plays = loaded;
    }

    /// Record a track as just-played.
    ///
    /// The track is prepended to the list.  If the same track ID already
    /// exists anywhere in the list it is removed first (dedup / move-to-front).
    /// A [`Play`] starting at the same moment is added to the play log, with
    /// `source` if that is a container (see [`Play::source`]); the same
    /// track twice in one millisecond is one play, as it is one row in the
    /// database.
    ///
    /// **Does not** persist automatically — hand the entry to
    /// [`Db::put_play_history`](crate::cache::Db::put_play_history) and the
    /// play to [`Db::put_play_start`](crate::cache::Db::put_play_start)
    /// afterwards when you have access to the cache.
    pub fn record(&mut self, track: &Track, source: Option<&PlaybackSource>) {
        // Remove any previous occurrence of this track.
        self.entries.retain(|e| e.track.id != track.id);

        let now = chrono::Utc::now();
        let entry = HistoryEntry { track: track.clone(), played_at: now.to_rfc3339() };

        self.entries.insert(0, entry);
        let play = Play {
            track_id: track.id.clone(),
            started_at_ms: now.timestamp_millis(),
            listened_ms: None,
            source: source.filter(|source| source.kind != PlaybackSourceKind::Track).cloned(),
        };
        if self.plays.last().is_none_or(|last| (last.started_at_ms, &last.track_id) != (play.started_at_ms, &play.track_id)) {
            self.plays.push(play);
        }
    }

    /// Note how long the play of `track_id` that started at `started_at_ms`
    /// lasted. Says whether there was such a play.
    ///
    /// **Does not** persist: see
    /// [`Db::put_play_length`](crate::cache::Db::put_play_length).
    pub fn finish_play(&mut self, track_id: &str, started_at_ms: i64, listened_ms: i64) -> bool {
        // The play that ends is nearly always the last, or the one before.
        let play = self.plays.iter_mut().rev().find(|play| play.started_at_ms == started_at_ms && play.track_id == track_id);
        play.map(|play| play.listened_ms = Some(listened_ms)).is_some()
    }

    /// The play log, oldest first.
    pub fn plays(&self) -> &[Play] {
        &self.plays
    }

    /// The full ordered list of history entries (most-recent first).
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Extract just the tracks (most-recent first), without timestamps.
    pub fn tracks(&self) -> Vec<Track> {
        self.entries.iter().map(|e| e.track.clone()).collect()
    }

    /// Number of entries in the history.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the history is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Remove all entries, and the play log with them.
    ///
    /// Call [`Db::clear_play_history`](crate::cache::Db::clear_play_history)
    /// afterwards to persist the change.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.plays.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_track(id: &str, title: &str) -> Track {
        Track {
            id: id.to_string(),
            title: title.to_string(),
            artist_name: "Test Artist".to_string(),
            duration: 180,
            ..Default::default()
        }
    }

    #[test]
    fn new_history_is_empty() {
        let h = PlayHistory::new();
        assert!(h.is_empty());
        assert_eq!(h.len(), 0);
        assert!(h.tracks().is_empty());
        assert!(h.entries().is_empty());
    }

    #[test]
    fn default_history_is_empty() {
        let h = PlayHistory::default();
        assert!(h.is_empty());
    }

    #[test]
    fn record_adds_to_front() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), None);
        h.record(&make_track("2", "Second"), None);
        h.record(&make_track("3", "Third"), None);

        let tracks = h.tracks();
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].id, "3");
        assert_eq!(tracks[1].id, "2");
        assert_eq!(tracks[2].id, "1");
    }

    #[test]
    fn record_deduplicates_by_moving_to_front() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), None);
        h.record(&make_track("2", "Second"), None);
        h.record(&make_track("3", "Third"), None);

        // Play track "1" again — it should move to the front.
        h.record(&make_track("1", "First (replayed)"), None);

        let tracks = h.tracks();
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].id, "1");
        assert_eq!(tracks[0].title, "First (replayed)");
        assert_eq!(tracks[1].id, "3");
        assert_eq!(tracks[2].id, "2");
    }

    #[test]
    fn record_does_not_cap_entries() {
        let mut h = PlayHistory::new();
        for i in 0..500 {
            h.record(&make_track(&i.to_string(), &format!("Track {}", i)), None);
        }
        assert_eq!(h.len(), 500);

        // Most recent should be the last one recorded.
        assert_eq!(h.tracks()[0].id, "499");
    }

    #[test]
    fn clear_empties_the_history() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), None);
        h.record(&make_track("2", "Second"), None);
        assert_eq!(h.len(), 2);

        h.clear();
        assert!(h.is_empty());
        assert_eq!(h.len(), 0);
    }

    #[test]
    fn entries_have_timestamps() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), None);

        let entry = &h.entries()[0];
        assert!(!entry.played_at.is_empty());
        // Should be a valid RFC-3339 / ISO-8601 timestamp.
        assert!(entry.played_at.contains('T'), "expected ISO-8601 timestamp, got: {}", entry.played_at);
    }

    #[test]
    fn tracks_returns_cloned_vec() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), None);
        h.record(&make_track("2", "Second"), None);

        let tracks = h.tracks();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].id, "2");
        assert_eq!(tracks[1].id, "1");
    }

    #[test]
    fn serde_roundtrip() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), None);
        h.record(&make_track("2", "Second"), None);

        let json = serde_json::to_vec(&h.entries).expect("serialise");
        let restored: Vec<HistoryEntry> = serde_json::from_slice(&json).expect("deserialise");

        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].track.id, "2");
        assert_eq!(restored[1].track.id, "1");
    }

    #[test]
    fn deserialise_empty_array() {
        let json = b"[]";
        let entries: Vec<HistoryEntry> = serde_json::from_slice(json).expect("deserialise empty");
        assert!(entries.is_empty());
    }

    #[test]
    fn deserialise_corrupt_data_falls_back() {
        let bad = b"not valid json!!!";
        let result: Result<Vec<HistoryEntry>, _> = serde_json::from_slice(bad);
        assert!(result.is_err());
    }

    #[test]
    fn record_same_track_many_times_keeps_one() {
        let mut h = PlayHistory::new();
        for i in 0..50 {
            h.record(&make_track("same", &format!("Attempt {}", i)), None);
        }
        assert_eq!(h.len(), 1);
        assert_eq!(h.tracks()[0].title, "Attempt 49");
    }

    #[test]
    fn interleaved_record_and_dedup() {
        let mut h = PlayHistory::new();
        h.record(&make_track("a", "A"), None);
        h.record(&make_track("b", "B"), None);
        h.record(&make_track("a", "A2"), None);
        h.record(&make_track("c", "C"), None);
        h.record(&make_track("b", "B2"), None);

        let tracks = h.tracks();
        let ids: Vec<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["b", "c", "a"]);
        assert_eq!(h.tracks()[0].title, "B2");
        assert_eq!(h.tracks()[2].title, "A2");
    }

    #[test]
    fn entry_to_json_round_trips() {
        let mut h = PlayHistory::new();
        h.record(&make_track("a", "A"), None);
        let entry = &h.entries()[0];

        let bytes = entry.to_json().expect("serialise");
        let restored: HistoryEntry = serde_json::from_slice(&bytes).expect("deserialise");
        assert_eq!(restored.track.id, "a");
        assert_eq!(restored.played_at, entry.played_at);
    }

    #[test]
    fn played_at_millis_parses_rfc3339() {
        let entry = HistoryEntry { track: make_track("a", "A"), played_at: "2021-02-26T00:00:00+00:00".to_string() };
        // 2021-02-26T00:00:00Z == 1614297600 s == 1614297600000 ms.
        assert_eq!(entry.played_at_millis(), 1_614_297_600_000);
    }

    #[test]
    fn played_at_millis_falls_back_on_garbage() {
        let entry = HistoryEntry { track: make_track("a", "A"), played_at: "not-a-timestamp".to_string() };
        // Falls back to "now" rather than panicking; just assert it's positive.
        assert!(entry.played_at_millis() > 0);
    }

    fn play(track_id: &str, started_at_ms: i64, listened_ms: Option<i64>) -> Play {
        Play { track_id: track_id.into(), started_at_ms, listened_ms, source: None }
    }

    #[test]
    fn every_record_is_a_play_in_the_log_at_the_entrys_time() {
        let mut h = PlayHistory::new();
        h.record(&make_track("a", "A"), None);
        h.record(&make_track("b", "B"), None);
        // Where the history keeps one entry for "b", the log keeps each play.
        while h.plays().last().is_some_and(|last| last.started_at_ms == chrono::Utc::now().timestamp_millis()) {
            std::hint::spin_loop();
        }
        h.record(&make_track("b", "B"), None);
        assert_eq!(h.len(), 2);
        let played: Vec<&str> = h.plays().iter().map(|play| play.track_id.as_str()).collect();
        assert_eq!(played, ["a", "b", "b"], "oldest first");
        assert!(h.plays().iter().all(|play| play.listened_ms.is_none()));
        // The play and the entry are the same moment: one names the other.
        assert_eq!(h.plays().last().map(|play| play.started_at_ms), h.entries().first().map(HistoryEntry::played_at_millis));
    }

    #[test]
    fn a_play_keeps_the_container_it_was_played_from_and_nothing_else() {
        let mut h = PlayHistory::new();
        let sources = [
            PlaybackSource::album("1", "An album"),
            PlaybackSource::playlist("2", "A playlist"),
            PlaybackSource::mix("3", "A mix"),
            PlaybackSource::artist("4", "An artist"),
            PlaybackSource::track_radio("5", "A radio"),
        ];
        for (n, source) in sources.iter().enumerate() {
            h.record(&make_track(&n.to_string(), "T"), Some(source));
        }
        // The favourites, the history, search: a label, not a container.
        h.record(&make_track("ad-hoc", "T"), Some(&PlaybackSource::ad_hoc("Favorites")));
        h.record(&make_track("track", "T"), Some(&PlaybackSource::track("9", "A track")));
        h.record(&make_track("none", "T"), None);

        let kept: Vec<Option<PlaybackSource>> = h.plays().iter().map(|play| play.source.clone()).collect();
        let mut want: Vec<Option<PlaybackSource>> = sources.iter().cloned().map(Some).collect();
        want.extend([None, None, None]);
        assert_eq!(kept, want);
    }

    #[test]
    fn a_plays_length_goes_to_that_play_and_no_other() {
        let mut h = PlayHistory::new();
        h.set_plays(vec![play("a", 100, None), play("b", 200, None), play("a", 300, None)]);
        assert!(h.finish_play("a", 100, 45_000));
        assert!(!h.finish_play("a", 200, 1), "no such play");
        assert!(!h.finish_play("c", 300, 1));
        assert_eq!(h.plays(), [play("a", 100, Some(45_000)), play("b", 200, None), play("a", 300, None)]);
    }

    #[test]
    fn the_loaded_log_goes_before_what_was_played_since_and_clearing_empties_it() {
        let mut h = PlayHistory::new();
        h.record(&make_track("now", "Now"), None);
        h.set_plays(vec![play("a", 100, Some(1)), play("b", 200, None)]);
        let played: Vec<&str> = h.plays().iter().map(|play| play.track_id.as_str()).collect();
        assert_eq!(played, ["a", "b", "now"]);

        h.clear();
        assert!(h.is_empty());
        assert!(h.plays().is_empty());
    }

    #[test]
    fn set_entries_replaces_contents() {
        let mut h = PlayHistory::new();
        h.record(&make_track("x", "X"), None);
        h.set_entries(Vec::new());
        assert!(h.is_empty());
    }
}
