// SPDX-License-Identifier: GPL-3.0-only

//! Local play history for Maré Player.
//!
//! TIDAL's API does not expose a per-track "recently played" endpoint, so we
//! maintain one locally. Every track or video that starts is kept in the
//! cache database ([`crate::cache::plays`]); the history is the tracks of
//! those starts that were plays and not skips, each once, the latest
//! played first.
//!
//! A skip is what is not reported to TIDAL as a listen either
//! ([`listen_counts`](crate::tidal::play_reporter::listen_counts)): under
//! thirty seconds and under half the track. So a track goes into the
//! history when its listen comes to count, not when it starts, and one
//! that is skipped is not in it. A video has no listen to time it, and
//! goes in as it starts.
//!
//! [`PlayHistory`] is that list in memory, for the history view and the
//! main menu's count: read from the database when it opens, and kept in
//! step as tracks are played, so the view never waits for a query. It
//! holds nothing the database does not. Duplicates are collapsed: a track
//! played again moves to the front rather than appearing twice.
//!
//! The history is unbounded — every track ever played is retained.

use crate::tidal::models::Track;

/// A track of the history, and when it was last played.
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    /// The track that was played.
    pub track: Track,
    /// When it last started, in Unix milliseconds. With the track, this
    /// names that play in the database.
    pub played_at_ms: i64,
}

/// The play history, in memory.
#[derive(Debug, Clone, Default)]
pub struct PlayHistory {
    /// Ordered list of history entries, most-recent first.
    entries: Vec<HistoryEntry>,
}

impl PlayHistory {
    /// Create an empty history.
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    /// Replace all entries (used after the database loads them at startup).
    pub fn set_entries(&mut self, entries: Vec<HistoryEntry>) {
        self.entries = entries;
    }

    /// Record a track as played, in a play that started at `played_at_ms`.
    ///
    /// If the same track ID already exists anywhere in the list it is
    /// removed first (dedup / move-to-front). The track goes where its play
    /// belongs by its time, which is the front, but for a play that came to
    /// count after a later one had (a track left for a video and finished
    /// with after it).
    ///
    /// **Does not** persist: the play is written by
    /// [`Db::put_play_start`](crate::cache::Db::put_play_start).
    pub fn record(&mut self, track: &Track, played_at_ms: i64) {
        // Remove any previous occurrence of this track.
        self.entries.retain(|e| e.track.id != track.id);
        let at = self.entries.iter().position(|e| e.played_at_ms <= played_at_ms).unwrap_or(self.entries.len());
        self.entries.insert(at, HistoryEntry { track: track.clone(), played_at_ms });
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

    /// Remove all entries.
    ///
    /// Call [`Db::clear_plays`](crate::cache::Db::clear_plays) afterwards to
    /// persist the change.
    pub fn clear(&mut self) {
        self.entries.clear();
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

    /// The ids in the history, most recent first.
    fn ids(h: &PlayHistory) -> Vec<&str> {
        h.entries().iter().map(|e| e.track.id.as_str()).collect()
    }

    #[test]
    fn new_history_is_empty() {
        for h in [PlayHistory::new(), PlayHistory::default()] {
            assert!(h.is_empty());
            assert_eq!(h.len(), 0);
            assert!(h.tracks().is_empty());
            assert!(h.entries().is_empty());
        }
    }

    #[test]
    fn record_adds_to_front_with_its_time() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), 100);
        h.record(&make_track("2", "Second"), 200);

        assert_eq!(h.len(), 2);
        assert_eq!(ids(&h), ["2", "1"]);
        assert_eq!(h.entries().iter().map(|e| e.played_at_ms).collect::<Vec<_>>(), [200, 100]);
        assert_eq!(h.tracks().iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Second", "First"]);
    }

    #[test]
    fn record_deduplicates_by_moving_to_front() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "First"), 100);
        h.record(&make_track("2", "Second"), 200);
        h.record(&make_track("3", "Third"), 300);

        // Play track 1 again — should move to front, as it is now.
        h.record(&make_track("1", "First, remastered"), 400);

        assert_eq!(ids(&h), ["1", "3", "2"]);
        let front = h.entries().first();
        assert_eq!(front.map(|e| (e.track.title.as_str(), e.played_at_ms)), Some(("First, remastered", 400)));
    }

    #[test]
    fn a_play_that_counts_late_goes_where_its_time_puts_it() {
        let mut h = PlayHistory::new();
        h.record(&make_track("first", "A"), 100);
        h.record(&make_track("video", "V"), 300);
        // Started before the video, and counted after it.
        h.record(&make_track("track", "T"), 200);
        assert_eq!(ids(&h), ["video", "track", "first"]);
        // Older than all of them.
        h.record(&make_track("oldest", "O"), 50);
        assert_eq!(ids(&h), ["video", "track", "first", "oldest"]);
    }

    #[test]
    fn record_same_track_many_times_keeps_one() {
        let mut h = PlayHistory::new();
        for at in 0..10 {
            h.record(&make_track("same", "Same Track"), at);
        }
        assert_eq!(ids(&h), ["same"]);
    }

    #[test]
    fn interleaved_record_and_dedup() {
        let mut h = PlayHistory::new();
        for (at, id) in ["a", "b", "c", "b", "a"].into_iter().enumerate() {
            h.record(&make_track(id, id), at as i64);
        }
        assert_eq!(ids(&h), ["a", "b", "c"]);
    }

    #[test]
    fn record_does_not_cap_entries() {
        let mut h = PlayHistory::new();
        // No upper bound — recording many tracks should keep them all.
        for i in 0..5_000 {
            h.record(&make_track(&i.to_string(), &format!("Track {}", i)), i);
        }
        assert_eq!(h.len(), 5_000);
        assert_eq!(ids(&h).first(), Some(&"4999"));
        assert_eq!(ids(&h).last(), Some(&"0"));
    }

    #[test]
    fn clear_empties_the_history() {
        let mut h = PlayHistory::new();
        h.record(&make_track("1", "A"), 1);
        h.record(&make_track("2", "B"), 2);
        h.clear();
        assert!(h.is_empty());
    }

    #[test]
    fn set_entries_replaces_contents() {
        let mut h = PlayHistory::new();
        h.record(&make_track("x", "X"), 1);
        h.set_entries(vec![HistoryEntry { track: make_track("y", "Y"), played_at_ms: 9 }]);
        assert_eq!(ids(&h), ["y"]);
        h.set_entries(Vec::new());
        assert!(h.is_empty());
    }
}
