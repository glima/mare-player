// SPDX-License-Identifier: GPL-3.0-only

//! Listening stats, counted on this machine from the plays kept here.
//!
//! A streaming service counts these on its servers. Here they are counted
//! by the cache database from its own two tables
//! ([`crate::cache::plays`]), each time the stats view asks, and nothing is
//! sent anywhere to do it. This module is what the view is given: the
//! counts as the player's own types, and the one list the database cannot
//! make, because the favourites are TIDAL's and not in it.
//!
//! # What the numbers mean
//!
//! - A **play** is a start that was not seen to be a skip
//!   ([`listen_counts`](crate::tidal::play_reporter::listen_counts), the
//!   rule by which a listen is reported to TIDAL). A play whose end was
//!   not seen, such as a video's, counts. Tracks, artists, albums, the
//!   hours of the day, the most played and the dives count plays.
//! - The **time listened** is of every start whose length is known, skips
//!   included, and so leaves videos out.
//! - Hours and days are those of the time zone each play was heard in.
//! - A **forgotten favourite** ([`forgotten_favorites`]) is one not
//!   started *in this player* for a while, skipped or not. What was played
//!   in TIDAL's own apps is not known here.
//! - All of it begins with the database: one that was started afresh
//!   ([`crate::cache`]) has no plays from before.

use std::sync::Arc;

use chrono::NaiveDate;

use crate::tidal::models::Track;
use crate::tidal::play_history::HistoryEntry;

/// How many artists and how many dives are listed.
pub const TOP_LIMIT: u32 = 5;

/// Fewest tracks of one artist in one day that count as a dive.
pub const DIVE_MIN_TRACKS: u32 = 5;

/// How many of the most played tracks are listed.
pub const MOST_PLAYED_LIMIT: u32 = 10;

/// Fewest plays that put a track among the most played: a list of tracks
/// played once each ranks nothing.
pub const MOST_PLAYED_MIN: u32 = 2;

/// Days without being started here after which a favourite counts as
/// forgotten.
pub const FORGOTTEN_AFTER_DAYS: i64 = 30;

/// An artist and how many of their tracks were played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistTally {
    /// TIDAL's id of the artist, to open their page.
    pub artist_id: String,
    /// The artist's name.
    pub name: String,
    /// The cover of one of those tracks, to draw beside the name.
    pub cover_url: Option<String>,
    /// How many different tracks.
    pub tracks: u32,
}

/// A day spent on one artist: at least [`DIVE_MIN_TRACKS`] of their tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dive {
    /// The day, where it was heard.
    pub day: NaiveDate,
    /// The artist, and how many of their tracks that day.
    pub artist: ArtistTally,
}

/// What the stats view shows. See the [module](self) for what each number
/// means.
#[derive(Debug, Clone, Default)]
pub struct ListeningStats {
    /// Different tracks and videos played.
    pub tracks: u64,
    /// Different artists among them.
    pub artists: u64,
    /// Different albums among them.
    pub albums: u64,
    /// The time listened, in milliseconds.
    pub listened_ms: u64,
    /// The day of the first start. `None` when nothing was ever started.
    pub since: Option<NaiveDate>,
    /// Plays in each hour of the day, midnight first.
    pub by_hour: [u32; 24],
    /// The tracks played most often, at least [`MOST_PLAYED_MIN`] times,
    /// most first, and of equals the one played latest.
    pub most_played: Arc<[Track]>,
    /// The artists with the most tracks played, most first.
    pub top_artists: Vec<ArtistTally>,
    /// The deepest dives, deepest first.
    pub dives: Vec<Dive>,
    /// The forgotten favourites ([`forgotten_favorites`]).
    pub forgotten: Arc<[Track]>,
}

impl ListeningStats {
    /// Whether nothing has been played yet.
    pub fn is_empty(&self) -> bool {
        self.since.is_none()
    }

    /// The time listened, in whole hours.
    pub fn hours(&self) -> u64 {
        self.listened_ms / 3_600_000
    }

    /// The hour of the day with the most plays, the earliest of equals;
    /// `None` when there are none.
    pub fn peak_hour(&self) -> Option<usize> {
        let most = self.by_hour.iter().copied().max().filter(|most| *most > 0)?;
        self.by_hour.iter().position(|count| *count == most)
    }
}

/// The date `day` days after 1970-01-01, as the database counts days.
pub fn date_of_day(day: i64) -> Option<NaiveDate> {
    /// 1970-01-01, in chrono's days since the day before 0001-01-01.
    const EPOCH_DAYS_FROM_CE: i64 = 719_163;
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(day.checked_add(EPOCH_DAYS_FROM_CE)?).ok()?)
}

/// The favourite tracks not started here for [`FORGOTTEN_AFTER_DAYS`], as of
/// `now_ms`: those never started here first, the longest hearted leading,
/// then the rest, the longest unheard leading.
///
/// `history` says when each track last started, which is all that is asked:
/// a favourite that was skipped last week was met, and is not forgotten.
pub fn forgotten_favorites(history: &[HistoryEntry], favorites: &[Track], now_ms: i64) -> Arc<[Track]> {
    let cutoff = now_ms - FORGOTTEN_AFTER_DAYS * 86_400_000;
    let last_started: std::collections::HashMap<&str, i64> =
        history.iter().map(|entry| (entry.track.id.as_str(), entry.played_at_ms)).collect();

    // Never started sorts before any time, and a favourite of no known
    // date after those that have one.
    let mut forgotten: Vec<(Option<i64>, &Track)> = favorites
        .iter()
        .filter_map(|track| match last_started.get(track.id.as_str()) {
            None => Some((None, track)),
            Some(started) if *started < cutoff => Some((Some(*started), track)),
            Some(_) => None,
        })
        .collect();
    forgotten.sort_by_key(|(started, track)| (*started, track.added_at.is_none(), track.added_at));
    forgotten.into_iter().map(|(_, track)| track.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A day, in milliseconds.
    const DAY_MS: i64 = 86_400_000;

    fn track(id: &str, added_at: Option<i64>) -> Track {
        Track { id: id.into(), added_at, ..Default::default() }
    }

    fn started(id: &str, played_at_ms: i64) -> HistoryEntry {
        HistoryEntry { track: track(id, None), played_at_ms }
    }

    fn ids(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|track| track.id.as_str()).collect()
    }

    #[test]
    fn forgotten_favourites_are_the_never_started_then_the_longest_unheard() {
        let now = 1_000 * DAY_MS;
        let favorites = [
            track("recent", Some(1)),
            track("last-month", Some(2)),
            track("never-new", Some(900)),
            track("never-undated", None),
            track("long-ago", Some(3)),
            track("never-old", Some(100)),
        ];
        let history = [
            started("recent", now - DAY_MS),
            // A millisecond more than thirty days ago, and exactly thirty.
            started("last-month", now - FORGOTTEN_AFTER_DAYS * DAY_MS - 1),
            started("not-a-favourite", now - FORGOTTEN_AFTER_DAYS * DAY_MS),
            started("long-ago", now - 200 * DAY_MS),
        ];
        let forgotten = forgotten_favorites(&history, &favorites, now);
        assert_eq!(ids(&forgotten), ["never-old", "never-new", "never-undated", "long-ago", "last-month"]);

        // A millisecond earlier, the one of a month ago was not forgotten yet.
        let earlier = forgotten_favorites(&history, &favorites, now - 1);
        assert_eq!(ids(&earlier), ["never-old", "never-new", "never-undated", "long-ago"]);

        assert!(forgotten_favorites(&history, &[], now).is_empty());
        assert_eq!(forgotten_favorites(&[], &favorites, now).len(), favorites.len(), "with no history, all of them");
    }

    #[test]
    fn the_databases_days_are_dates() {
        assert_eq!(date_of_day(0), "1970-01-01".parse().ok());
        assert_eq!(date_of_day(20_794), "2026-12-07".parse().ok());
        assert_eq!(date_of_day(-1), "1969-12-31".parse().ok());
        assert_eq!(date_of_day(i64::MAX), None);
    }

    #[test]
    fn the_hours_are_whole_and_the_peak_is_the_earliest_of_the_busiest() {
        let mut stats = ListeningStats::default();
        assert!(stats.is_empty());
        assert_eq!(stats.peak_hour(), None);

        stats.since = date_of_day(1);
        stats.listened_ms = 2 * 3_600_000 + 3_599_999;
        stats.by_hour[9] = 4;
        stats.by_hour[21] = 4;
        stats.by_hour[3] = 1;
        assert!(!stats.is_empty());
        assert_eq!(stats.hours(), 2);
        assert_eq!(stats.peak_hour(), Some(9));
    }
}
