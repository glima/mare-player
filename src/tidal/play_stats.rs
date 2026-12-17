// SPDX-License-Identifier: GPL-3.0-only

//! Listening stats, counted on this machine from the plays kept here.
//!
//! A streaming service counts these on its servers. Here they are counted
//! by the cache database from its own two tables
//! ([`crate::cache::plays`]), each time the stats view asks, and nothing is
//! sent anywhere to do it, but the ids of the tracks whose genre is not
//! known yet ([the genres](#the-genres)). This module is what the view is given: the
//! counts as the player's own types, and the one list the database cannot
//! make, because the favourites are TIDAL's and not in it.
//!
//! # What the numbers mean
//!
//! - A **play** is a start that was not seen to be a skip
//!   ([`listen_counts`](crate::tidal::play_reporter::listen_counts), the
//!   rule by which a listen is reported to TIDAL). A play whose end was
//!   not seen, such as a video's, counts. The history is of plays, and so
//!   is everything here but the time.
//! - The **time listened** is of every start whose length is known, skips
//!   included, and so leaves videos out.
//! - Hours and days are those of the time zone each play was heard in.
//! - A **forgotten favourite** ([`forgotten_favorites`]) is one not played
//!   *in this player* for a while. What was played in TIDAL's own apps is
//!   not known here.
//! - Three lists are of the plays set against the collection, which is
//!   TIDAL's: the forgotten favourites, the tracks played often that are
//!   no favourites ([`not_favorites`]) and the artists played often that
//!   are not followed ([`not_followed`]). They are made here, from what
//!   the database counted and what the player has of the collection.
//! - All of it begins with the database: one that was started afresh
//!   ([`crate::cache`]) has no plays from before.
//!
//! # The genres
//!
//! The one thing here that is not counted from the database alone. A track
//! comes from TIDAL without its genre, so the genres of the tracks played
//! are asked for by their ids, twenty to a request, and kept
//! ([`TrackGenres`]): a track is asked for once. TIDAL names up to a
//! dozen genres for some tracks, and those after the first stray far
//! ("Take Five" is Jazz, and then also New Wave and Pub Rock); a track
//! counts for the first one only ([`top_genres`]). That the first is the
//! one the track is filed under is what the answers look like, not
//! something TIDAL says.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::NaiveDate;

use crate::tidal::models::{PlaybackSourceKind, Track};
use crate::tidal::play_history::HistoryEntry;

/// How many rows a list of the stats has at most. The forgotten
/// favourites are all listed.
pub const LIST_ROWS: usize = 50;

/// How many of the most played tracks and artists the database is asked
/// for: those that are no favourites, or not followed, are picked from
/// them.
pub const CANDIDATES: u32 = 200;

/// How many dives are listed.
pub const DIVES_LIMIT: u32 = 20;

/// Fewest tracks of one artist in one day that count as a dive.
pub const DIVE_MIN_TRACKS: u32 = 5;

/// Fewest plays that put a track among the most played, and fewest skips
/// that put one among the most skipped: a list of tracks played once each
/// ranks nothing.
pub const RANKED_MIN: u32 = 2;

/// Fewest plays of a track that is no favourite for it to be said so.
pub const NOT_FAVORITE_MIN_PLAYS: u32 = 3;

/// Fewest plays of an artist who is not followed for it to be said so.
pub const NOT_FOLLOWED_MIN_PLAYS: u32 = 5;

/// Days without being played here after which a favourite counts as
/// forgotten.
pub const FORGOTTEN_AFTER_DAYS: i64 = 30;

/// The lists of the stats. Each is a page of its own, reached from a row
/// of the stats view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatsList {
    /// The tracks played most often.
    MostPlayed,
    /// The artists played most often.
    TopArtists,
    /// The albums played most often.
    TopAlbums,
    /// The genres played most often.
    Genres,
    /// The artists with the most different tracks played.
    Explored,
    /// The days most given to one artist.
    Dives,
    /// The albums, playlists, mixes and artists most played from.
    Sources,
    /// The tracks skipped most often.
    Skipped,
    /// The tracks played often that are no favourites.
    NotFavorites,
    /// The artists played often that are not followed.
    NotFollowed,
    /// The favourites not played here for a while.
    Forgotten,
}

impl StatsList {
    /// Every list, in the order the stats view has them.
    pub const ALL: [Self; 11] = [
        Self::MostPlayed,
        Self::TopArtists,
        Self::TopAlbums,
        Self::Genres,
        Self::Sources,
        Self::Explored,
        Self::Dives,
        Self::Skipped,
        Self::NotFavorites,
        Self::NotFollowed,
        Self::Forgotten,
    ];
}

/// Tracks in the order of a ranking, and what each was ranked by: its
/// plays, or its skips.
#[derive(Debug, Clone)]
pub struct RankedTracks {
    /// The tracks, first of the ranking first.
    pub tracks: Arc<[Track]>,
    /// The count of each, in the same order.
    pub counts: Arc<[u32]>,
}

impl Default for RankedTracks {
    fn default() -> Self {
        Self { tracks: Arc::from([]), counts: Arc::from([]) }
    }
}

impl RankedTracks {
    /// A ranking of these tracks with their counts, in the order given.
    pub fn new(ranked: impl IntoIterator<Item = (Track, u32)>) -> Self {
        let (tracks, counts): (Vec<Track>, Vec<u32>) = ranked.into_iter().unzip();
        Self { tracks: tracks.into(), counts: counts.into() }
    }

    /// The first `rows` of the ranking.
    pub fn first(&self, rows: usize) -> Self {
        Self::new(self.tracks.iter().cloned().zip(self.counts.iter().copied()).take(rows))
    }
}

/// An artist, how many of their tracks were played, and how often.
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
    /// How many plays of them.
    pub plays: u32,
}

/// An album, and how often its tracks were played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumTally {
    /// TIDAL's id of the album, to open its page.
    pub album_id: String,
    /// Its title.
    pub title: String,
    /// The artist of one of its tracks that were played.
    pub artist_name: String,
    /// Its cover.
    pub cover_url: Option<String>,
    /// How many plays of its tracks.
    pub plays: u32,
}

/// A genre, how many tracks of it were played, and how often.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenreTally {
    /// The genre, as TIDAL names it.
    pub name: String,
    /// How many different tracks.
    pub tracks: u32,
    /// How many plays of them.
    pub plays: u32,
}

/// The genre of each track TIDAL was asked about, by the track's id: the
/// first of those TIDAL names for it, or `None` for a track it names none
/// for. A track that is not here has not been asked about yet.
pub type TrackGenres = HashMap<String, Option<String>>;

/// Something tracks were played from, and how many were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTally {
    /// What kind of thing it is: an album, a playlist, a mix or an artist.
    pub kind: PlaybackSourceKind,
    /// TIDAL's id of it, to open its page.
    pub id: String,
    /// Its name, as the now-playing bar had it.
    pub name: String,
    /// The cover of one of the tracks played from it.
    pub cover_url: Option<String>,
    /// How many plays started from it.
    pub plays: u32,
}

/// A day spent on one artist: at least [`DIVE_MIN_TRACKS`] of their tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dive {
    /// The day, where it was heard.
    pub day: NaiveDate,
    /// The artist, with their tracks and plays of that day.
    pub artist: ArtistTally,
}

/// What the stats view shows. See the [module](self) for what each number
/// means. No list is longer than [`LIST_ROWS`], but the forgotten
/// favourites.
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
    /// The day of the first play. `None` when nothing was ever played.
    pub since: Option<NaiveDate>,
    /// Plays in each hour of the day, midnight first.
    pub by_hour: [u32; 24],
    /// The tracks played most often, at least [`RANKED_MIN`] times, most
    /// first, and of equals the one played latest.
    pub most_played: RankedTracks,
    /// The tracks skipped most often, at least [`RANKED_MIN`] times.
    pub most_skipped: RankedTracks,
    /// The artists played most often, most first.
    pub top_artists: Vec<ArtistTally>,
    /// The artists with the most different tracks played, most first.
    pub explored: Vec<ArtistTally>,
    /// The albums whose tracks were played most often, most first.
    pub top_albums: Vec<AlbumTally>,
    /// The genres played most often ([`top_genres`]), of the tracks whose
    /// genre is known so far.
    pub top_genres: Vec<GenreTally>,
    /// Every track played, by its id, with its plays: what
    /// [`top_genres`] counts, whenever more genres are known.
    pub track_plays: Arc<[(String, u32)]>,
    /// What the most plays were started from, most first.
    pub sources: Vec<SourceTally>,
    /// The deepest dives, deepest first.
    pub dives: Vec<Dive>,
    /// The tracks played often that are no favourites ([`not_favorites`]).
    pub not_favorites: RankedTracks,
    /// The artists played often that are not followed ([`not_followed`]).
    pub not_followed: Vec<ArtistTally>,
    /// The forgotten favourites ([`forgotten_favorites`]).
    pub forgotten: Arc<[Track]>,
    /// The most played tracks and artists, [`CANDIDATES`] of each at most:
    /// what [`not_favorites`] and [`not_followed`] pick from, whenever the
    /// collection changes.
    pub candidates: Candidates,
}

/// The tracks of one of the lists that are of tracks.
#[derive(Debug, Clone, Copy)]
pub struct ListTracks<'a> {
    /// The tracks, in the list's order.
    pub tracks: &'a Arc<[Track]>,
    /// What ranked each, if the list is a ranking: its plays, or its skips.
    pub counts: Option<&'a Arc<[u32]>>,
}

/// The most played tracks and artists, more of them than are listed.
#[derive(Debug, Clone, Default)]
pub struct Candidates {
    /// The tracks, with their plays.
    pub tracks: RankedTracks,
    /// The artists.
    pub artists: Vec<ArtistTally>,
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

    /// How many rows a list has.
    pub fn len(&self, list: StatsList) -> usize {
        match list {
            StatsList::MostPlayed => self.most_played.tracks.len(),
            StatsList::TopArtists => self.top_artists.len(),
            StatsList::TopAlbums => self.top_albums.len(),
            StatsList::Genres => self.top_genres.len(),
            StatsList::Explored => self.explored.len(),
            StatsList::Dives => self.dives.len(),
            StatsList::Sources => self.sources.len(),
            StatsList::Skipped => self.most_skipped.tracks.len(),
            StatsList::NotFavorites => self.not_favorites.tracks.len(),
            StatsList::NotFollowed => self.not_followed.len(),
            StatsList::Forgotten => self.forgotten.len(),
        }
    }

    /// The tracks of a list that is of tracks; `None` for a list of
    /// something else.
    pub fn tracks(&self, list: StatsList) -> Option<ListTracks<'_>> {
        let ranked = match list {
            StatsList::MostPlayed => &self.most_played,
            StatsList::Skipped => &self.most_skipped,
            StatsList::NotFavorites => &self.not_favorites,
            StatsList::Forgotten => return Some(ListTracks { tracks: &self.forgotten, counts: None }),
            _ => return None,
        };
        Some(ListTracks { tracks: &ranked.tracks, counts: Some(&ranked.counts) })
    }
}

/// The most played tracks that are no favourites, played at least
/// [`NOT_FAVORITE_MIN_PLAYS`] times: the first [`LIST_ROWS`] of them.
///
/// With no favourites at all there is nothing to set the plays against:
/// the list would be the most played over again, and is empty instead.
pub fn not_favorites(candidates: &RankedTracks, favorite_ids: &HashSet<String>) -> RankedTracks {
    if favorite_ids.is_empty() {
        return RankedTracks::default();
    }
    let played_often = candidates.tracks.iter().zip(candidates.counts.iter().copied());
    RankedTracks::new(
        played_often
            .filter(|(track, plays)| *plays >= NOT_FAVORITE_MIN_PLAYS && !favorite_ids.contains(&track.id))
            .map(|(track, plays)| (track.clone(), plays))
            .take(LIST_ROWS),
    )
}

/// The most played artists who are not followed, played at least
/// [`NOT_FOLLOWED_MIN_PLAYS`] times: the first [`LIST_ROWS`] of them.
/// Empty when nobody is followed, as [`not_favorites`] is.
pub fn not_followed(candidates: &[ArtistTally], followed_ids: &HashSet<String>) -> Vec<ArtistTally> {
    if followed_ids.is_empty() {
        return Vec::new();
    }
    candidates
        .iter()
        .filter(|artist| artist.plays >= NOT_FOLLOWED_MIN_PLAYS && !followed_ids.contains(&artist.artist_id))
        .take(LIST_ROWS)
        .cloned()
        .collect()
}

/// The genres played most often, most first, then the one of more tracks,
/// then by name: the first [`LIST_ROWS`] of them. A track whose genre is
/// not known, or that has none, counts for no genre.
pub fn top_genres(track_plays: &[(String, u32)], genres: &TrackGenres) -> Vec<GenreTally> {
    let mut tallies: HashMap<&str, (u32, u32)> = HashMap::new();
    for (track_id, plays) in track_plays {
        if let Some(Some(genre)) = genres.get(track_id) {
            let (tracks, played) = tallies.entry(genre).or_default();
            *tracks += 1;
            *played += plays;
        }
    }
    let mut ranked: Vec<GenreTally> =
        tallies.into_iter().map(|(name, (tracks, plays))| GenreTally { name: name.to_string(), tracks, plays }).collect();
    ranked.sort_by(|a, b| (b.plays, b.tracks).cmp(&(a.plays, a.tracks)).then_with(|| a.name.cmp(&b.name)));
    ranked.truncate(LIST_ROWS);
    ranked
}

/// The tracks played that TIDAL has not been asked about: those to ask
/// for next.
pub fn tracks_without_genre(track_plays: &[(String, u32)], genres: &TrackGenres) -> Vec<String> {
    track_plays.iter().filter(|(track_id, _)| !genres.contains_key(track_id)).map(|(track_id, _)| track_id.clone()).collect()
}

/// The date `day` days after 1970-01-01, as the database counts days.
pub fn date_of_day(day: i64) -> Option<NaiveDate> {
    /// 1970-01-01, in chrono's days since the day before 0001-01-01.
    const EPOCH_DAYS_FROM_CE: i64 = 719_163;
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(day.checked_add(EPOCH_DAYS_FROM_CE)?).ok()?)
}

/// The favourite tracks not played here for [`FORGOTTEN_AFTER_DAYS`], as of
/// `now_ms`: those never played here first, the longest hearted leading,
/// then the rest, the longest unheard leading.
///
/// `history` says when each track was last played, which is all that is
/// asked. A skip is not in it, so a favourite that was only skipped since
/// is as forgotten as it was.
pub fn forgotten_favorites(history: &[HistoryEntry], favorites: &[Track], now_ms: i64) -> Arc<[Track]> {
    let cutoff = now_ms - FORGOTTEN_AFTER_DAYS * 86_400_000;
    let last_played: std::collections::HashMap<&str, i64> =
        history.iter().map(|entry| (entry.track.id.as_str(), entry.played_at_ms)).collect();

    // Never played sorts before any time, and a favourite of no known
    // date after those that have one.
    let mut forgotten: Vec<(Option<i64>, &Track)> = favorites
        .iter()
        .filter_map(|track| match last_played.get(track.id.as_str()) {
            None => Some((None, track)),
            Some(played) if *played < cutoff => Some((Some(*played), track)),
            Some(_) => None,
        })
        .collect();
    forgotten.sort_by_key(|(played, track)| (*played, track.added_at.is_none(), track.added_at));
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

    fn played(id: &str, played_at_ms: i64) -> HistoryEntry {
        HistoryEntry { track: track(id, None), played_at_ms }
    }

    fn ids(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|track| track.id.as_str()).collect()
    }

    #[test]
    fn forgotten_favourites_are_the_never_played_then_the_longest_unheard() {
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
            played("recent", now - DAY_MS),
            // A millisecond more than thirty days ago, and exactly thirty.
            played("last-month", now - FORGOTTEN_AFTER_DAYS * DAY_MS - 1),
            played("not-a-favourite", now - FORGOTTEN_AFTER_DAYS * DAY_MS),
            played("long-ago", now - 200 * DAY_MS),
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
    fn what_is_played_often_and_not_in_the_collection_is_picked_from_the_most_played() {
        let played = RankedTracks::new(
            [("a", 9), ("fav", 8), ("b", NOT_FAVORITE_MIN_PLAYS), ("c", NOT_FAVORITE_MIN_PLAYS - 1)]
                .map(|(id, plays)| (track(id, None), plays)),
        );
        let favorites: HashSet<String> = ["fav".to_string()].into();
        let picked = not_favorites(&played, &favorites);
        assert_eq!(ids(&picked.tracks), ["a", "b"], "in the order of the plays, those with enough of them");
        assert_eq!(picked.counts.as_ref(), [9, NOT_FAVORITE_MIN_PLAYS]);
        // With no favourites it would be the most played over again.
        assert!(not_favorites(&played, &HashSet::new()).tracks.is_empty());

        let many = RankedTracks::new((0..LIST_ROWS + 9).map(|n| (track(&n.to_string(), None), 5)));
        assert_eq!(not_favorites(&many, &favorites).tracks.len(), LIST_ROWS);
        assert_eq!(many.first(3).tracks.len(), 3);

        let artist = |id: &str, plays| ArtistTally { artist_id: id.into(), name: id.into(), cover_url: None, tracks: 1, plays };
        let artists = [artist("a", 30), artist("followed", 20), artist("b", NOT_FOLLOWED_MIN_PLAYS), artist("c", 1)];
        let followed: HashSet<String> = ["followed".to_string()].into();
        let picked: Vec<String> = not_followed(&artists, &followed).into_iter().map(|artist| artist.artist_id).collect();
        assert_eq!(picked, ["a", "b"]);
        assert!(not_followed(&artists, &HashSet::new()).is_empty());
    }

    #[test]
    fn every_list_says_how_long_it_is_and_those_of_tracks_have_them() {
        let mut stats = ListeningStats::default();
        assert!(StatsList::ALL.iter().all(|list| stats.len(*list) == 0));
        stats.most_played = RankedTracks::new([(track("a", None), 3)]);
        stats.forgotten = vec![track("b", None), track("c", None)].into();
        assert_eq!((stats.len(StatsList::MostPlayed), stats.len(StatsList::Forgotten), stats.len(StatsList::Skipped)), (1, 2, 0));
        let of = |list| stats.tracks(list).map(|of| (of.tracks.len(), of.counts.map(|counts| counts.to_vec())));
        assert_eq!(of(StatsList::MostPlayed), Some((1, Some(vec![3]))));
        assert_eq!(of(StatsList::Forgotten), Some((2, None)), "not a ranking");
        assert_eq!(of(StatsList::TopArtists), None);
        let of_tracks = StatsList::ALL.iter().filter(|list| stats.tracks(**list).is_some()).count();
        assert_eq!(of_tracks, 4);
    }

    #[test]
    fn genres_are_ranked_by_the_plays_of_the_tracks_whose_genre_is_known() {
        let plays: Vec<(String, u32)> =
            [("jazz1", 2), ("jazz2", 1), ("rock", 3), ("pop1", 1), ("pop2", 1), ("none", 9), ("unasked", 9)]
                .map(|(id, plays)| (id.to_string(), plays))
                .into();
        let mut genres: TrackGenres =
            [("jazz1", "Jazz"), ("jazz2", "Jazz"), ("rock", "Rock"), ("pop1", "Pop"), ("pop2", "Pop"), ("unplayed", "Folk")]
                .map(|(id, genre)| (id.to_string(), Some(genre.to_string())))
                .into();
        genres.insert("none".into(), None);

        let ranked: Vec<(String, u32, u32)> =
            top_genres(&plays, &genres).into_iter().map(|genre| (genre.name, genre.plays, genre.tracks)).collect();
        // Three plays each: the one of two tracks leads, then by name.
        assert_eq!(ranked, [("Jazz".to_string(), 3, 2), ("Rock".to_string(), 3, 1), ("Pop".to_string(), 2, 2)]);
        assert_eq!(tracks_without_genre(&plays, &genres), ["unasked"], "one with no genre was asked about");

        assert!(top_genres(&plays, &TrackGenres::new()).is_empty());
        assert_eq!(tracks_without_genre(&plays, &TrackGenres::new()).len(), plays.len());
        let many: Vec<(String, u32)> = (0..LIST_ROWS + 3).map(|n| (n.to_string(), 1)).collect();
        let each_its_own: TrackGenres = many.iter().map(|(id, _)| (id.clone(), Some(format!("Genre {id}")))).collect();
        assert_eq!(top_genres(&many, &each_its_own).len(), LIST_ROWS);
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
