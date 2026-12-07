// SPDX-License-Identifier: GPL-3.0-only

//! Listening stats, counted on this machine from the local play history.
//!
//! A streaming service counts these on its servers. Here they are counted
//! from what the player already keeps ([`super::play_history`]) and from the
//! favourite tracks, and nothing is sent anywhere to do it.
//!
//! # What the history can say
//!
//! The history keeps each track **once**, at the time it was last started:
//! a track played again moves, it is not counted twice. So everything here
//! counts *tracks*, never plays, and there is no "most played":
//!
//! - how many tracks, artists and albums were heard, and how long those
//!   tracks are when added up, are exact. The length is of the music, not of
//!   the listening: a skipped track counts whole, a repeated one once;
//! - the hours of the day ([`ListeningStats::by_hour`]) are counted from one
//!   time per track, its latest, which is a fair sample of when the player
//!   is used but not a count of plays;
//! - a dive ([`Dive`]) is at least as deep as shown: tracks of that day
//!   that were played again later are counted on the later day;
//! - a forgotten favourite ([`ListeningStats::forgotten`]) is one not played
//!   *in this player*. What was played in TIDAL's own apps is not known here.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Timelike, Utc};

use crate::tidal::models::Track;
use crate::tidal::play_history::HistoryEntry;

/// How many artists and how many dives are listed.
pub const TOP_LIMIT: usize = 5;

/// Fewest tracks of one artist in one day that count as a dive.
pub const DIVE_MIN_TRACKS: u32 = 5;

/// Days without being played here after which a favourite counts as forgotten.
pub const FORGOTTEN_AFTER_DAYS: i64 = 30;

/// An artist and how many of their tracks were heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistTally {
    /// TIDAL's id of the artist, to open their page.
    pub artist_id: String,
    /// The artist's name.
    pub name: String,
    /// The cover of the latest of those tracks, to draw beside the name.
    pub cover_url: Option<String>,
    /// How many different tracks.
    pub tracks: u32,
}

/// A day spent on one artist: at least [`DIVE_MIN_TRACKS`] of their tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dive {
    /// The day, in the listener's time zone.
    pub day: NaiveDate,
    /// The artist, and how many of their tracks that day.
    pub artist: ArtistTally,
}

/// What the play history and the favourites say, counted by
/// [`ListeningStats::compute`]. See the [module](self) for what each number
/// can and cannot mean.
#[derive(Debug, Clone, Default)]
pub struct ListeningStats {
    /// Different tracks and videos played.
    pub tracks: usize,
    /// Different artists among them.
    pub artists: usize,
    /// Different albums among them.
    pub albums: usize,
    /// The length of those tracks, added up.
    pub seconds: u64,
    /// The day of the oldest entry, in the listener's time zone.
    pub since: Option<NaiveDate>,
    /// Tracks last started in each hour of the day, midnight first.
    pub by_hour: [u32; 24],
    /// The artists with the most tracks heard, most first.
    pub top_artists: Vec<ArtistTally>,
    /// The deepest dives, deepest first.
    pub dives: Vec<Dive>,
    /// Favourite tracks not played here for [`FORGOTTEN_AFTER_DAYS`]: those
    /// never played here first, the longest hearted leading, then the rest,
    /// the longest unheard leading.
    pub forgotten: Arc<[Track]>,
}

/// The artist a track is counted under: TIDAL's id, or failing that the name.
fn artist_key(track: &Track) -> &str {
    track.artist_id.as_deref().unwrap_or(&track.artist_name)
}

/// Count one more track for the artist under `key`. The first track seen
/// names the tally and lends its cover; the history is newest first, so that
/// is the latest one.
fn tally<K: std::hash::Hash + Eq>(tallies: &mut HashMap<K, ArtistTally>, key: K, artist_id: &str, track: &Track) {
    tallies
        .entry(key)
        .or_insert_with(|| ArtistTally {
            artist_id: artist_id.to_string(),
            name: track.artist_name.clone(),
            cover_url: track.cover_url.clone(),
            tracks: 0,
        })
        .tracks += 1;
}

impl ListeningStats {
    /// Count the stats of `entries` (the play history, newest first) and
    /// `favorites`, as of `now`, with days and hours read in `tz`.
    ///
    /// An entry whose time cannot be read still counts as a track heard, but
    /// is in no hour, day or dive, and its track is not called forgotten.
    pub fn compute<Tz: TimeZone>(entries: &[HistoryEntry], favorites: &[Track], now: DateTime<Utc>, tz: &Tz) -> Self {
        let mut stats = Self { tracks: entries.len(), ..Self::default() };
        let mut artists = HashSet::new();
        let mut albums = HashSet::new();
        let mut by_artist: HashMap<&str, ArtistTally> = HashMap::new();
        let mut by_day: HashMap<(NaiveDate, &str), ArtistTally> = HashMap::new();
        let mut last_played: HashMap<&str, Option<DateTime<Utc>>> = HashMap::new();

        for entry in entries {
            let track = &entry.track;
            stats.seconds += u64::from(track.duration);
            artists.insert(artist_key(track));
            if let Some(album) = track.album_id.as_deref() {
                albums.insert(album);
            }
            if let Some(id) = track.artist_id.as_deref() {
                tally(&mut by_artist, id, id, track);
            }

            let played = DateTime::parse_from_rfc3339(&entry.played_at).ok().map(|at| at.with_timezone(&Utc));
            last_played.insert(&track.id, played);
            let Some(played) = played else { continue };
            let local = played.with_timezone(tz);
            let day = local.date_naive();
            stats.since = Some(stats.since.map_or(day, |since| since.min(day)));
            if let Some(count) = usize::try_from(local.hour()).ok().and_then(|hour| stats.by_hour.get_mut(hour)) {
                *count += 1;
            }
            if let Some(id) = track.artist_id.as_deref() {
                tally(&mut by_day, (day, id), id, track);
            }
        }
        stats.artists = artists.len();
        stats.albums = albums.len();

        let mut top_artists: Vec<ArtistTally> = by_artist.into_values().collect();
        top_artists.sort_by(|a, b| b.tracks.cmp(&a.tracks).then_with(|| a.name.cmp(&b.name)));
        top_artists.truncate(TOP_LIMIT);
        stats.top_artists = top_artists;

        let mut dives: Vec<Dive> = by_day
            .into_iter()
            .filter(|(_, artist)| artist.tracks >= DIVE_MIN_TRACKS)
            .map(|((day, _), artist)| Dive { day, artist })
            .collect();
        dives.sort_by(|a, b| {
            (b.artist.tracks.cmp(&a.artist.tracks))
                .then_with(|| b.day.cmp(&a.day))
                .then_with(|| a.artist.name.cmp(&b.artist.name))
        });
        dives.truncate(TOP_LIMIT);
        stats.dives = dives;

        // Never played sorts before any time, and a favourite of no known
        // date after those that have one.
        let cutoff = now - Duration::days(FORGOTTEN_AFTER_DAYS);
        let mut forgotten: Vec<(Option<DateTime<Utc>>, &Track)> = favorites
            .iter()
            .filter_map(|track| match last_played.get(track.id.as_str()) {
                None => Some((None, track)),
                Some(Some(played)) if *played < cutoff => Some((Some(*played), track)),
                Some(_) => None,
            })
            .collect();
        forgotten.sort_by_key(|(played, track)| (*played, track.added_at.is_none(), track.added_at));
        stats.forgotten = forgotten.into_iter().map(|(_, track)| track.clone()).collect();

        stats
    }

    /// Whether nothing has been played yet.
    pub fn is_empty(&self) -> bool {
        self.tracks == 0
    }

    /// The length of the tracks heard, in whole hours.
    pub fn hours(&self) -> u64 {
        self.seconds / 3600
    }

    /// The hour of the day with the most tracks, the earliest of equals;
    /// `None` when no entry has a time.
    pub fn peak_hour(&self) -> Option<usize> {
        let most = self.by_hour.iter().copied().max().filter(|most| *most > 0)?;
        self.by_hour.iter().position(|count| *count == most)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    /// A track by artist `artist` (whose id is the name in lower case).
    fn track(id: &str, artist: &str, album: &str, duration: u32) -> Track {
        Track {
            id: id.into(),
            title: format!("Track {id}"),
            artist_name: artist.into(),
            artist_id: Some(artist.to_lowercase()),
            album_id: Some(album.into()),
            cover_url: Some(format!("https://covers.example/{id}.jpg")),
            duration,
            ..Default::default()
        }
    }

    fn played(track: Track, at: &str) -> HistoryEntry {
        HistoryEntry { track, played_at: at.into() }
    }

    fn now() -> DateTime<Utc> {
        "2026-12-07T12:00:00Z".parse().unwrap()
    }

    fn day(date: &str) -> NaiveDate {
        date.parse().unwrap()
    }

    fn ids(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|track| track.id.as_str()).collect()
    }

    #[test]
    fn no_history_is_no_stats() {
        let stats = ListeningStats::compute(&[], &[], now(), &Utc);
        assert!(stats.is_empty());
        assert_eq!(stats.since, None);
        assert_eq!(stats.peak_hour(), None);
        assert!(stats.top_artists.is_empty() && stats.dives.is_empty() && stats.forgotten.is_empty());
    }

    #[test]
    fn tracks_artists_albums_and_their_length_are_counted_once_each() {
        let mut nameless = track("4", "Nameless", "z", 100);
        nameless.artist_id = None;
        nameless.album_id = None;
        let history = [
            played(track("1", "Björk", "a", 3000), "2026-12-01T10:00:00Z"),
            played(track("2", "Björk", "a", 3000), "2026-11-30T10:00:00Z"),
            played(track("3", "Can", "b", 1200), "2026-11-02T10:00:00Z"),
            played(nameless, "not a time"),
        ];
        let stats = ListeningStats::compute(&history, &[], now(), &Utc);
        assert_eq!((stats.tracks, stats.artists, stats.albums), (4, 3, 2));
        assert_eq!(stats.seconds, 7300);
        assert_eq!(stats.hours(), 2);
        assert_eq!(stats.since, Some(day("2026-11-02")), "the entry with no time is in no day");
    }

    #[test]
    fn hours_and_days_are_the_listeners_not_utc() {
        // 23:30 UTC on the 1st is 01:30 on the 2nd, two hours east.
        let history = [
            played(track("1", "Can", "a", 60), "2026-12-01T23:30:00Z"),
            played(track("2", "Can", "a", 60), "2026-12-01T23:45:00+00:00"),
            played(track("3", "Can", "a", 60), "2026-12-01T08:00:00Z"),
        ];
        let east = FixedOffset::east_opt(2 * 3600).unwrap();
        let stats = ListeningStats::compute(&history, &[], now(), &east);
        assert_eq!(stats.by_hour[1], 2);
        assert_eq!(stats.by_hour[10], 1);
        assert_eq!(stats.by_hour.iter().sum::<u32>(), 3);
        assert_eq!(stats.peak_hour(), Some(1));
        assert_eq!(stats.since, Some(day("2026-12-01")));

        let utc = ListeningStats::compute(&history, &[], now(), &Utc);
        assert_eq!(utc.peak_hour(), Some(23));
    }

    #[test]
    fn artists_are_ranked_by_tracks_heard_then_by_name() {
        let mut history = Vec::new();
        for (artist, tracks) in [("Can", 3), ("Air", 3), ("Björk", 7), ("Low", 1), ("Neu!", 2), ("Wire", 2), ("Yes", 1)] {
            for n in 0..tracks {
                history.push(played(track(&format!("{artist}{n}"), artist, "a", 60), "2026-12-01T10:00:00Z"));
            }
        }
        let stats = ListeningStats::compute(&history, &[], now(), &Utc);
        let ranked: Vec<(&str, u32)> = stats.top_artists.iter().map(|a| (a.name.as_str(), a.tracks)).collect();
        assert_eq!(ranked, [("Björk", 7), ("Air", 3), ("Can", 3), ("Neu!", 2), ("Wire", 2)]);
        let first = &stats.top_artists[0];
        assert_eq!(first.artist_id, "björk");
        assert_eq!(first.cover_url.as_deref(), Some("https://covers.example/Björk0.jpg"), "the latest track's cover");
    }

    #[test]
    fn a_dive_is_enough_tracks_of_one_artist_in_one_day() {
        let mut history = Vec::new();
        let mut play = |artist: &str, date: &str, tracks: u32| {
            for n in 0..tracks {
                history.push(played(track(&format!("{artist}{date}{n}"), artist, "a", 60), &format!("{date}T10:00:00Z")));
            }
        };
        play("Can", "2026-12-01", 6);
        play("Can", "2026-11-20", 9);
        play("Air", "2026-11-20", 6);
        // Four a day is not a dive, however many days.
        play("Low", "2026-11-01", DIVE_MIN_TRACKS - 1);
        play("Low", "2026-11-02", DIVE_MIN_TRACKS - 1);

        let stats = ListeningStats::compute(&history, &[], now(), &Utc);
        let dives: Vec<(&str, NaiveDate, u32)> =
            stats.dives.iter().map(|dive| (dive.artist.name.as_str(), dive.day, dive.artist.tracks)).collect();
        assert_eq!(
            dives,
            [("Can", day("2026-11-20"), 9), ("Can", day("2026-12-01"), 6), ("Air", day("2026-11-20"), 6)],
            "deepest first, then the more recent"
        );
    }

    #[test]
    fn forgotten_favourites_are_the_never_played_then_the_longest_unheard() {
        let favourite = |id: &str, added_at: Option<i64>| Track { added_at, ..track(id, "Can", "a", 60) };
        let favorites = [
            favourite("recent", Some(1)),
            favourite("last-month", Some(2)),
            favourite("never-new", Some(900)),
            favourite("never-undated", None),
            favourite("long-ago", Some(3)),
            favourite("never-old", Some(100)),
            favourite("unreadable", Some(4)),
        ];
        let history = [
            played(track("recent", "Can", "a", 60), "2026-12-06T10:00:00Z"),
            // Thirty days and a second before `now`, and a second short of it.
            played(track("last-month", "Can", "a", 60), "2026-11-07T11:59:59Z"),
            played(track("not-a-favourite", "Can", "a", 60), "2026-11-07T12:00:01Z"),
            played(track("long-ago", "Can", "a", 60), "2026-08-01T10:00:00Z"),
            played(track("unreadable", "Can", "a", 60), ""),
        ];
        let stats = ListeningStats::compute(&history, &favorites, now(), &Utc);
        assert_eq!(ids(&stats.forgotten), ["never-old", "never-new", "never-undated", "long-ago", "last-month"]);

        // A day earlier, the one played on 7 November was not forgotten yet.
        let earlier = ListeningStats::compute(&history, &favorites, now() - Duration::days(1), &Utc);
        assert_eq!(ids(&earlier.forgotten), ["never-old", "never-new", "never-undated", "long-ago"]);
    }
}
