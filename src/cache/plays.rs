// SPDX-License-Identifier: GPL-3.0-only

//! The plays: what was played in this player, kept in two tables and read
//! back by queries.
//!
//! - `track` has a row for every track or video that was played, with what
//!   was known of it when it last started.
//! - `play` has a row for every start: when, of which track, for how long
//!   once that is known, from which container, at what quality, and whether
//!   the listener picked it.
//!
//! Nothing else is kept. A start that was not a skip is a play
//! ([`COUNTED`]). The history is the tracks by their latest play
//! ([`Db::get_history`]), and the stats are counted from the two tables
//! when they are asked for ([`Db::play_stats`]): there is no list of the
//! history to keep in step with the plays, and no count to keep in step
//! with either. The skips are kept as what they are, starts with their
//! few seconds, and one of the stats is of them.
//!
//! This module knows the tables, not the player: its rows are texts and
//! numbers, and what they mean is the business of who writes them
//! ([`crate::handlers::misc`]).
//!
//! # What it costs
//!
//! Measured on 60,000 plays of 8,000 tracks, some years of listening, in
//! a release build: a start is written in a millisecond or two, the
//! history is read in about 20 ms, and each of the stats' queries takes 40
//! to 90 ms, some 330 ms for them all (a tenth of that on 5,000 plays).
//! The stats are asked for by a task, so the view does not wait, and each
//! query takes the connection for itself and gives it back, so a cover
//! that is wanted meanwhile waits for one query, not for all.

use super::Db;

/// A row of `track`: a track or video as it was when last played.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackRow {
    /// TIDAL's id of the track.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its length, in seconds.
    pub duration_s: u32,
    /// Its number on its album.
    pub track_number: u32,
    /// TIDAL's id of its artist.
    pub artist_id: Option<String>,
    /// Its artist's name.
    pub artist_name: String,
    /// TIDAL's id of its album.
    pub album_id: Option<String>,
    /// Its album's title.
    pub album_name: Option<String>,
    /// Where its cover is.
    pub cover_url: Option<String>,
    /// Whether it is marked explicit.
    pub explicit: bool,
    /// The best quality TIDAL has it in.
    pub audio_quality: Option<String>,
    /// Whether it is a music video.
    pub is_video: bool,
}

/// What a play was played from, as the three texts it is kept as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaySource {
    /// The kind of container.
    pub kind: String,
    /// The container's id.
    pub id: String,
    /// The container's name.
    pub name: String,
}

/// What is known of a play as it starts. With the track, `started_at_ms`
/// names the play.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayStart {
    /// When it started, in Unix milliseconds.
    pub started_at_ms: i64,
    /// The listener's time zone then, in seconds east of UTC.
    pub utc_offset_s: i32,
    /// What it was played from, if that was a container.
    pub source: Option<PlaySource>,
    /// The quality TIDAL served it in, if that is known.
    pub quality: Option<String>,
    /// Whether the listener chose this very track, rather than the queue
    /// bringing it.
    pub picked: bool,
}

/// A track and a count of it: of its plays, or of its skips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackCount {
    /// The track.
    pub track: TrackRow,
    /// How many.
    pub count: u32,
}

/// An artist, how many of their tracks were played, and how often.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistCount {
    /// TIDAL's id of the artist.
    pub artist_id: String,
    /// The artist's name.
    pub name: String,
    /// The cover of one of those tracks.
    pub cover_url: Option<String>,
    /// How many different tracks.
    pub tracks: u32,
    /// How many plays of them.
    pub plays: u32,
}

/// An album, and how often its tracks were played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumCount {
    /// TIDAL's id of the album.
    pub album_id: String,
    /// Its title.
    pub title: String,
    /// The artist of one of its tracks that were played: an album of many
    /// artists has no one name here.
    pub artist_name: String,
    /// Its cover.
    pub cover_url: Option<String>,
    /// How many plays of its tracks.
    pub plays: u32,
    /// How many different tracks of it.
    pub tracks: u32,
}

/// Something tracks were played from, and how many were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCount {
    /// The container.
    pub source: PlaySource,
    /// The cover of one of the tracks played from it.
    pub cover_url: Option<String>,
    /// How many plays started from it.
    pub plays: u32,
}

/// A day on which many tracks of one artist were played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiveRow {
    /// The day, in days since 1970-01-01, in the time zone the plays were
    /// heard in.
    pub day: i64,
    /// The artist, with their tracks and plays of that day.
    pub artist: ArtistCount,
}

/// How much of each list [`Db::play_stats`] is asked for.
#[derive(Debug, Clone, Copy)]
pub struct StatsLimits {
    /// How many albums, sources, skipped tracks and most explored
    /// artists.
    pub rows: u32,
    /// How many of the most played tracks and of the most played artists:
    /// more than are listed, since those not among the favourites or the
    /// followed are picked from them.
    pub candidates: u32,
    /// How many dives.
    pub dives: u32,
    /// Fewest tracks of one artist in one day that make a dive.
    pub dive_min_tracks: u32,
    /// Fewest plays that put a track among the most played, and fewest
    /// skips that put one among the most skipped.
    pub ranked_min: u32,
}

/// What the plays add up to: the answer of [`Db::play_stats`].
///
/// All but [`listened_ms`](Self::listened_ms) and
/// [`most_skipped`](Self::most_skipped) count the starts that were not
/// skips ([`COUNTED`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayStats {
    /// Different tracks and videos played.
    pub tracks: u64,
    /// Different artists among them.
    pub artists: u64,
    /// Different albums among them.
    pub albums: u64,
    /// The time listened, in milliseconds: of every play whose length is
    /// known, skips too.
    pub listened_ms: u64,
    /// The day of the first play, in days since 1970-01-01 where it was
    /// heard. `None` when nothing was played, whatever was skipped.
    pub first_day: Option<i64>,
    /// Plays in each hour of the day they were heard in, midnight first.
    pub by_hour: [u32; 24],
    /// The tracks played most often, with their plays, most first, and of
    /// equals the one played latest.
    pub most_played: Vec<TrackCount>,
    /// The tracks skipped most often, with their skips, most first, and
    /// of equals the one started latest.
    pub most_skipped: Vec<TrackCount>,
    /// The artists played most often, most first.
    pub most_played_artists: Vec<ArtistCount>,
    /// The artists with the most different tracks played, most first.
    pub most_explored_artists: Vec<ArtistCount>,
    /// The albums whose tracks were played most often, most first.
    pub top_albums: Vec<AlbumCount>,
    /// What the most plays were started from, most first, and of equals
    /// the one played from latest. Plays from no container are not here.
    pub sources: Vec<SourceCount>,
    /// The days with the most tracks of one artist, most first, and of
    /// equals the latest.
    pub dives: Vec<DiveRow>,
    /// Every track that was played, by its id, with its plays: what the
    /// genres are counted from, which TIDAL is asked for by these ids.
    /// Videos are not here: theirs are other ids, and have no genres.
    pub track_plays: Vec<(String, u32)>,
}

/// The columns of `track`, in the order [`track_row`] reads them, for a
/// query that names the table `t`.
const TRACK_COLUMNS: &str = "t.id, t.title, t.duration_s, t.track_number, t.artist_id, t.artist_name, \
     t.album_id, t.album_name, t.cover_url, t.explicit, t.audio_quality, t.is_video";

/// The condition under which a play (`p`, of track `t`) counts: it was not
/// seen to be a skip. A skip is a listen of under 30 seconds and under
/// half the track; a play whose length was never known counts.
///
/// This is the rule by which a listen is reported to TIDAL
/// ([`listen_counts`](crate::tidal::play_reporter::listen_counts)), said
/// again in SQL; a test holds the two together.
const COUNTED: &str = "(p.listened_ms IS NULL OR p.listened_ms >= 30000 \
     OR (t.duration_s > 0 AND p.listened_ms * 2 >= t.duration_s * 1000))";

/// Plays joined to their tracks: what every count is counted from.
const PLAYS: &str = "play p JOIN track t ON t.id = p.track_id";

/// What is asked of each artist of a query grouped by `t.artist_id`: the
/// columns [`artist_count`] reads.
const ARTIST_COLUMNS: &str =
    "t.artist_id, MAX(t.artist_name) AS name, MAX(t.cover_url), COUNT(DISTINCT p.track_id) AS tracks, COUNT(*) AS plays";

/// The day a play was heard on, in days since 1970-01-01.
const DAY: &str = "(p.started_at / 1000 + COALESCE(p.utc_offset_s, 0)) / 86400";

/// A text of a row, or `None` for NULL.
fn text(row: &[turso::Value], column: usize) -> Option<String> {
    row.get(column).and_then(|value| value.as_text().cloned())
}

/// A whole number of a row, or `None` for NULL. A sum comes back as a real
/// number from some engines; it is taken as the whole number it is.
fn integer(row: &[turso::Value], column: usize) -> Option<i64> {
    let value = row.get(column)?;
    value.as_integer().copied().or_else(|| value.as_real().map(|real| *real as i64))
}

/// A count of a row, which is never negative; 0 for NULL.
fn count(row: &[turso::Value], column: usize) -> u64 {
    integer(row, column).and_then(|n| u64::try_from(n).ok()).unwrap_or(0)
}

/// A count of a row that fits 32 bits, as every count of tracks does.
fn small_count(row: &[turso::Value], column: usize) -> u32 {
    u32::try_from(count(row, column)).unwrap_or(u32::MAX)
}

/// The track in the [`TRACK_COLUMNS`] of a row, which start at `first`.
/// `None` if the row has no id or title there.
fn track_row(row: &[turso::Value], first: usize) -> Option<TrackRow> {
    Some(TrackRow {
        id: text(row, first)?,
        title: text(row, first + 1)?,
        duration_s: small_count(row, first + 2),
        track_number: small_count(row, first + 3),
        artist_id: text(row, first + 4),
        artist_name: text(row, first + 5).unwrap_or_default(),
        album_id: text(row, first + 6),
        album_name: text(row, first + 7),
        cover_url: text(row, first + 8),
        explicit: integer(row, first + 9) == Some(1),
        audio_quality: text(row, first + 10),
        is_video: integer(row, first + 11) == Some(1),
    })
}

/// The artist in a row whose columns from `first` are those of
/// [`ARTIST_COLUMNS`].
fn artist_count(row: &[turso::Value], first: usize) -> Option<ArtistCount> {
    Some(ArtistCount {
        artist_id: text(row, first)?,
        name: text(row, first + 1).unwrap_or_default(),
        cover_url: text(row, first + 2),
        tracks: small_count(row, first + 3),
        plays: small_count(row, first + 4),
    })
}

/// The track and its count in a row: the [`TRACK_COLUMNS`], then the count.
fn track_count(row: &[turso::Value]) -> Option<TrackCount> {
    Some(TrackCount { track: track_row(row, 0)?, count: small_count(row, 12) })
}

impl Db {
    /// Run a query and take all its rows. The connection is held for this
    /// query only. A query that fails is logged as `what` and answers
    /// nothing.
    async fn select(&self, what: &str, sql: &str, params: impl turso::IntoParams) -> Vec<Vec<turso::Value>> {
        let conn = self.conn.lock().await;
        let mut out = Vec::new();
        let mut rows = match conn.query(sql, params).await {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!("cache {what} failed: {e}");
                return out;
            }
        };
        loop {
            match rows.next().await {
                Ok(Some(row)) => out.push((0..row.column_count()).filter_map(|column| row.get_value(column).ok()).collect()),
                Ok(None) => break,
                Err(e) => {
                    tracing::warn!("cache {what} failed part way: {e}");
                    break;
                }
            }
        }
        out
    }

    /// A track or video has started: keep the track as it is now, and add
    /// the play.
    ///
    /// A play already there, because its length was written first
    /// ([`Self::put_play_length`]), keeps that length and takes the rest.
    pub async fn put_play_start(&self, track: &TrackRow, play: &PlayStart) {
        let conn = self.conn.lock().await;
        let kept = conn
            .execute(
                "INSERT INTO track (id, title, duration_s, track_number, artist_id, artist_name,
                                    album_id, album_name, cover_url, explicit, audio_quality, is_video)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(id) DO UPDATE SET
                    title = excluded.title,
                    duration_s = excluded.duration_s,
                    track_number = excluded.track_number,
                    artist_id = excluded.artist_id,
                    artist_name = excluded.artist_name,
                    album_id = excluded.album_id,
                    album_name = excluded.album_name,
                    cover_url = excluded.cover_url,
                    explicit = excluded.explicit,
                    audio_quality = excluded.audio_quality,
                    is_video = excluded.is_video",
                (
                    track.id.clone(),
                    track.title.clone(),
                    track.duration_s,
                    track.track_number,
                    track.artist_id.clone(),
                    track.artist_name.clone(),
                    track.album_id.clone(),
                    track.album_name.clone(),
                    track.cover_url.clone(),
                    track.explicit,
                    track.audio_quality.clone(),
                    track.is_video,
                ),
            )
            .await;
        if let Err(e) = kept {
            tracing::warn!("cache put_play_start failed on the track: {e}");
            return;
        }
        let source = play.source.as_ref();
        let added = conn
            .execute(
                "INSERT INTO play (started_at, track_id, utc_offset_s, source_kind, source_id, source_name, quality, picked)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(started_at, track_id) DO UPDATE SET
                    utc_offset_s = excluded.utc_offset_s,
                    source_kind = excluded.source_kind,
                    source_id = excluded.source_id,
                    source_name = excluded.source_name,
                    quality = excluded.quality,
                    picked = excluded.picked",
                (
                    play.started_at_ms,
                    track.id.clone(),
                    play.utc_offset_s,
                    source.map(|source| source.kind.clone()),
                    source.map(|source| source.id.clone()),
                    source.map(|source| source.name.clone()),
                    play.quality.clone(),
                    play.picked,
                ),
            )
            .await;
        if let Err(e) = added {
            tracing::warn!("cache put_play_start failed on the play: {e}");
        }
    }

    /// Note that the play of `track_id` that started at `started_at_ms`
    /// lasted `listened_ms`. If its start is not written yet, the length
    /// waits for it in a row of its own.
    pub async fn put_play_length(&self, track_id: &str, started_at_ms: i64, listened_ms: i64) {
        let conn = self.conn.lock().await;
        let res = conn
            .execute(
                "INSERT INTO play (started_at, track_id, listened_ms) VALUES (?1, ?2, ?3)
                 ON CONFLICT(started_at, track_id) DO UPDATE SET listened_ms = excluded.listened_ms",
                (started_at_ms, track_id, listened_ms),
            )
            .await;
        if let Err(e) = res {
            tracing::warn!("cache put_play_length failed: {e}");
        }
    }

    /// The history: every track that was played, each once, with when its
    /// latest play started, the latest first. A track that was only ever
    /// skipped is not in it, and one skipped since it was last played is
    /// where that play put it.
    pub async fn get_history(&self) -> Vec<(TrackRow, i64)> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS}, latest.started_at
             FROM (SELECT p.track_id, MAX(p.started_at) AS started_at FROM {PLAYS} WHERE {COUNTED} GROUP BY p.track_id) latest
             JOIN track t ON t.id = latest.track_id
             ORDER BY latest.started_at DESC"
        );
        let rows = self.select("get_history", &sql, ()).await;
        rows.iter().filter_map(|row| Some((track_row(row, 0)?, integer(row, 12)?))).collect()
    }

    /// Forget every play, and every track with them.
    pub async fn clear_plays(&self) {
        let conn = self.conn.lock().await;
        for table in ["play", "track"] {
            if let Err(e) = conn.execute(&format!("DELETE FROM {table}"), ()).await {
                tracing::warn!("cache clear_plays failed on {table}: {e}");
            }
        }
    }

    /// Every column of every play, oldest first, a line each, with `-` for
    /// NULL: what a test reads to see what was written.
    #[cfg(test)]
    pub(crate) async fn play_rows(&self) -> Vec<String> {
        let sql = "SELECT started_at, track_id, listened_ms, utc_offset_s, source_kind, source_id, source_name, quality, picked
                   FROM play ORDER BY started_at";
        let rows = self.select("play_rows", sql, ()).await;
        rows.iter()
            .map(|row| {
                let cells: Vec<String> = row
                    .iter()
                    .map(|value| match value {
                        turso::Value::Null => "-".to_string(),
                        turso::Value::Integer(n) => n.to_string(),
                        turso::Value::Text(text) => text.clone(),
                        other => format!("{other:?}"),
                    })
                    .collect();
                cells.join(" ")
            })
            .collect()
    }

    /// Count the stats: see [`PlayStats`] for what each is.
    pub async fn play_stats(&self, limits: StatsLimits) -> PlayStats {
        let mut stats = PlayStats::default();

        let sql = format!(
            "SELECT COUNT(DISTINCT p.track_id), COUNT(DISTINCT COALESCE(t.artist_id, t.artist_name)), COUNT(DISTINCT t.album_id)
             FROM {PLAYS} WHERE {COUNTED}"
        );
        if let Some(row) = self.select("play_stats totals", &sql, ()).await.first() {
            stats.tracks = count(row, 0);
            stats.artists = count(row, 1);
            stats.albums = count(row, 2);
        }

        if let Some(row) = self.select("play_stats time", "SELECT SUM(listened_ms) FROM play", ()).await.first() {
            stats.listened_ms = count(row, 0);
        }
        let sql = format!("SELECT {DAY} FROM {PLAYS} WHERE {COUNTED} ORDER BY p.started_at LIMIT 1");
        stats.first_day = self.select("play_stats first day", &sql, ()).await.first().and_then(|row| integer(row, 0));

        let sql = format!(
            "SELECT ((p.started_at / 1000 + COALESCE(p.utc_offset_s, 0)) / 3600) % 24 AS hour, COUNT(*)
             FROM {PLAYS} WHERE {COUNTED} GROUP BY hour"
        );
        for row in self.select("play_stats hours", &sql, ()).await {
            let hour = integer(&row, 0).and_then(|hour| usize::try_from(hour).ok());
            if let Some(plays) = hour.and_then(|hour| stats.by_hour.get_mut(hour)) {
                *plays = small_count(&row, 1);
            }
        }

        let sql = format!(
            "SELECT {TRACK_COLUMNS}, COUNT(*) AS plays, MAX(p.started_at) AS latest
             FROM {PLAYS} WHERE {COUNTED}
             GROUP BY p.track_id HAVING COUNT(*) >= ?1
             ORDER BY plays DESC, latest DESC, t.id LIMIT ?2"
        );
        let rows = self.select("play_stats most played", &sql, (limits.ranked_min, limits.candidates)).await;
        stats.most_played = rows.iter().filter_map(|row| track_count(row)).collect();

        // A skip is a start that does not count.
        let sql = format!(
            "SELECT {TRACK_COLUMNS}, COUNT(*) AS skips, MAX(p.started_at) AS latest
             FROM {PLAYS} WHERE NOT {COUNTED}
             GROUP BY p.track_id HAVING COUNT(*) >= ?1
             ORDER BY skips DESC, latest DESC, t.id LIMIT ?2"
        );
        let rows = self.select("play_stats most skipped", &sql, (limits.ranked_min, limits.rows)).await;
        stats.most_skipped = rows.iter().filter_map(|row| track_count(row)).collect();

        let artists =
            format!("SELECT {ARTIST_COLUMNS} FROM {PLAYS} WHERE {COUNTED} AND t.artist_id IS NOT NULL GROUP BY t.artist_id");
        let sql = format!("{artists} ORDER BY plays DESC, tracks DESC, name LIMIT ?1");
        let rows = self.select("play_stats artists by plays", &sql, [limits.candidates]).await;
        stats.most_played_artists = rows.iter().filter_map(|row| artist_count(row, 0)).collect();
        let sql = format!("{artists} ORDER BY tracks DESC, plays DESC, name LIMIT ?1");
        let rows = self.select("play_stats artists by tracks", &sql, [limits.rows]).await;
        stats.most_explored_artists = rows.iter().filter_map(|row| artist_count(row, 0)).collect();

        let sql = format!(
            "SELECT t.album_id, MAX(t.album_name) AS title, MAX(t.artist_name), MAX(t.cover_url),
                    COUNT(*) AS plays, COUNT(DISTINCT p.track_id) AS tracks
             FROM {PLAYS} WHERE {COUNTED} AND t.album_id IS NOT NULL
             GROUP BY t.album_id
             ORDER BY plays DESC, tracks DESC, title LIMIT ?1"
        );
        stats.top_albums = self
            .select("play_stats albums", &sql, [limits.rows])
            .await
            .iter()
            .filter_map(|row| {
                Some(AlbumCount {
                    album_id: text(row, 0)?,
                    title: text(row, 1).unwrap_or_default(),
                    artist_name: text(row, 2).unwrap_or_default(),
                    cover_url: text(row, 3),
                    plays: small_count(row, 4),
                    tracks: small_count(row, 5),
                })
            })
            .collect();

        let sql = format!(
            "SELECT p.source_kind, p.source_id, MAX(p.source_name), MAX(t.cover_url), COUNT(*) AS plays, MAX(p.started_at) AS latest
             FROM {PLAYS} WHERE {COUNTED} AND p.source_kind IS NOT NULL AND p.source_id IS NOT NULL
             GROUP BY p.source_kind, p.source_id
             ORDER BY plays DESC, latest DESC LIMIT ?1"
        );
        stats.sources = self
            .select("play_stats sources", &sql, [limits.rows])
            .await
            .iter()
            .filter_map(|row| {
                Some(SourceCount {
                    source: PlaySource { kind: text(row, 0)?, id: text(row, 1)?, name: text(row, 2).unwrap_or_default() },
                    cover_url: text(row, 3),
                    plays: small_count(row, 4),
                })
            })
            .collect();

        let sql = format!(
            "SELECT {DAY} AS day, {ARTIST_COLUMNS}
             FROM {PLAYS} WHERE {COUNTED} AND t.artist_id IS NOT NULL
             GROUP BY day, t.artist_id HAVING COUNT(DISTINCT p.track_id) >= ?1
             ORDER BY tracks DESC, day DESC, name LIMIT ?2"
        );
        let rows = self.select("play_stats dives", &sql, (limits.dive_min_tracks, limits.dives)).await;
        stats.dives =
            rows.iter().filter_map(|row| Some(DiveRow { day: integer(row, 0)?, artist: artist_count(row, 1)? })).collect();

        let sql = format!(
            "SELECT p.track_id, COUNT(*) FROM {PLAYS} WHERE {COUNTED} AND t.is_video = 0 GROUP BY p.track_id ORDER BY p.track_id"
        );
        let rows = self.select("play_stats plays of each track", &sql, ()).await;
        stats.track_plays = rows.iter().filter_map(|row| Some((text(row, 0)?, small_count(row, 1)))).collect();

        stats
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AlbumCount, ArtistCount, Db, DiveRow, PlaySource, PlayStart, PlayStats, SourceCount, StatsLimits, TrackCount, TrackRow,
    };

    const LIMITS: StatsLimits = StatsLimits { rows: 5, candidates: 10, dives: 5, dive_min_tracks: 5, ranked_min: 2 };

    /// A day, in milliseconds.
    const DAY_MS: i64 = 86_400_000;

    async fn mem_db() -> Db {
        Db::open(std::path::Path::new(":memory:")).await.expect("open in-memory cache db")
    }

    /// A 200 s track by `artist` (whose id is the name in lower case), on
    /// the album `album`.
    fn track(id: &str, artist: &str, album: &str) -> TrackRow {
        TrackRow {
            id: id.into(),
            title: format!("Track {id}"),
            duration_s: 200,
            track_number: 3,
            artist_id: Some(artist.to_lowercase()),
            artist_name: artist.into(),
            album_id: Some(album.into()),
            album_name: Some(format!("Album {album}")),
            cover_url: Some(format!("https://covers.example/{id}.jpg")),
            explicit: true,
            audio_quality: Some("LOSSLESS".into()),
            is_video: false,
        }
    }

    fn at(started_at_ms: i64) -> PlayStart {
        PlayStart { started_at_ms, ..PlayStart::default() }
    }

    /// A play of `track` at `started_at_ms` that lasted `listened_ms`.
    async fn play(db: &Db, track: &TrackRow, started_at_ms: i64, listened_ms: i64) {
        db.put_play_start(track, &at(started_at_ms)).await;
        db.put_play_length(&track.id, started_at_ms, listened_ms).await;
    }

    #[tokio::test]
    async fn the_history_is_every_track_played_once_each_the_latest_first() {
        let db = mem_db().await;
        let (a, b, c) = (track("a", "Can", "x"), track("b", "Can", "x"), track("c", "Air", "y"));
        db.put_play_start(&a, &at(100)).await;
        db.put_play_start(&b, &at(300)).await;
        db.put_play_start(&c, &at(200)).await;
        assert_eq!(db.get_history().await, [(b.clone(), 300), (c.clone(), 200), (a.clone(), 100)]);

        // Played again, "a" moves to the front; it is still there once, and
        // as it is now.
        let renamed = TrackRow { title: "A, remastered".into(), cover_url: None, is_video: true, ..a.clone() };
        db.put_play_start(&renamed, &at(400)).await;
        assert_eq!(db.get_history().await, [(renamed.clone(), 400), (b.clone(), 300), (c.clone(), 200)]);
        assert_eq!(db.play_rows().await.len(), 4, "and each play is kept");

        // A skip is not a play. A track skipped after it was played stays
        // where its play put it, and one only ever skipped is not there,
        // though both skips are kept.
        play(&db, &b, 500, 5_000).await;
        play(&db, &track("d", "Low", "z"), 600, 29_999).await;
        assert_eq!(db.get_history().await, [(renamed, 400), (b, 300), (c, 200)]);
        assert_eq!(db.play_rows().await.len(), 6);
    }

    #[tokio::test]
    async fn a_play_keeps_all_that_is_known_of_it_whichever_of_its_start_and_length_comes_first() {
        let db = mem_db().await;
        let a = track("a", "Can", "x");
        let start = PlayStart {
            started_at_ms: 100,
            utc_offset_s: -28_800,
            source: Some(PlaySource { kind: "album".into(), id: "77".into(), name: "Tago Mago".into() }),
            quality: Some("HI_RES_LOSSLESS".into()),
            picked: true,
        };
        db.put_play_start(&a, &start).await;
        assert_eq!(db.play_rows().await, ["100 a - -28800 album 77 Tago Mago HI_RES_LOSSLESS 1"]);
        db.put_play_length("a", 100, 45_000).await;
        assert_eq!(db.play_rows().await, ["100 a 45000 -28800 album 77 Tago Mago HI_RES_LOSSLESS 1"]);

        // The length before the start: neither undoes the other.
        db.put_play_length("a", 200, 7_000).await;
        assert_eq!(db.play_rows().await.last().map(String::as_str), Some("200 a 7000 - - - - - -"));
        db.put_play_start(&a, &PlayStart { started_at_ms: 200, ..PlayStart::default() }).await;
        assert_eq!(db.play_rows().await.last().map(String::as_str), Some("200 a 7000 0 - - - - 0"));

        // And a start told twice is one play.
        db.put_play_start(&a, &start).await;
        assert_eq!(db.play_rows().await.len(), 2);
    }

    #[tokio::test]
    async fn clearing_forgets_the_plays_and_the_tracks() {
        let db = mem_db().await;
        play(&db, &track("a", "Can", "x"), 100, 200_000).await;
        db.clear_plays().await;
        assert!(db.get_history().await.is_empty());
        assert!(db.play_rows().await.is_empty());
        assert_eq!(db.play_stats(LIMITS).await, PlayStats::default());
    }

    #[tokio::test]
    async fn with_nothing_played_the_stats_are_empty() {
        assert_eq!(mem_db().await.play_stats(LIMITS).await, PlayStats::default());
    }

    #[tokio::test]
    async fn the_totals_count_what_was_not_skipped_and_the_time_counts_it_all() {
        let db = mem_db().await;
        let nameless = TrackRow { artist_id: None, artist_name: "Nameless".into(), album_id: None, ..track("n", "", "") };
        play(&db, &track("a", "Can", "x"), 3 * DAY_MS, 200_000).await;
        play(&db, &track("a", "Can", "x"), 4 * DAY_MS, 100_000).await;
        play(&db, &track("b", "Can", "x"), 5 * DAY_MS, 60_000).await;
        play(&db, &track("c", "Air", "y"), 6 * DAY_MS, 30_000).await;
        play(&db, &nameless, 7 * DAY_MS, 40_000).await;
        // A skip: its ten seconds were listened to, but nothing was played.
        play(&db, &track("skipped", "Low", "z"), 2 * DAY_MS + 5, 10_000).await;
        // A video's length is not known: it counts, for no time.
        db.put_play_start(&track("video", "Air", "y"), &at(8 * DAY_MS)).await;

        let stats = db.play_stats(LIMITS).await;
        assert_eq!((stats.tracks, stats.artists, stats.albums), (5, 3, 2));
        assert_eq!(stats.listened_ms, 440_000);
        assert_eq!(stats.first_day, Some(3), "the first play, not the skip the day before");

        // With nothing but skips, nothing was played yet.
        db.clear_plays().await;
        play(&db, &track("skipped", "Low", "z"), 2 * DAY_MS, 10_000).await;
        let skips = db.play_stats(LIMITS).await;
        assert_eq!((skips.tracks, skips.first_day, skips.listened_ms), (0, None, 10_000));
    }

    #[tokio::test]
    async fn hours_and_days_are_those_the_play_was_heard_in() {
        let db = mem_db().await;
        let a = track("a", "Can", "x");
        // 23:30 UTC on the first day is 01:30 on the second, two hours east.
        let late = 23 * 3_600_000 + 1_800_000;
        db.put_play_start(&a, &PlayStart { started_at_ms: late, utc_offset_s: 7_200, ..PlayStart::default() }).await;
        db.put_play_start(&a, &PlayStart { started_at_ms: late + 60_000, utc_offset_s: 7_200, ..PlayStart::default() }).await;
        // And the same moment a day later, heard eight hours west: 15:30.
        let west = PlayStart { started_at_ms: late + DAY_MS, utc_offset_s: -28_800, ..PlayStart::default() };
        db.put_play_start(&a, &west).await;

        let stats = db.play_stats(LIMITS).await;
        let heard: Vec<(usize, u32)> = stats.by_hour.iter().copied().enumerate().filter(|(_, plays)| *plays > 0).collect();
        assert_eq!(heard, [(1, 2), (15, 1)]);
        assert_eq!(stats.first_day, Some(1));
    }

    #[tokio::test]
    async fn the_most_played_are_ranked_by_plays_that_were_not_skips() {
        let db = mem_db().await;
        let short = TrackRow { duration_s: 40, ..track("short", "Can", "x") };
        let (twice, thrice, unknown) = (track("twice", "Can", "x"), track("thrice", "Can", "x"), track("unknown", "Can", "x"));
        play(&db, &twice, 1, 200_000).await;
        play(&db, &thrice, 2, 30_000).await;
        play(&db, &track("once", "Can", "x"), 3, 200_000).await;
        play(&db, &track("skipped", "Can", "x"), 4, 29_999).await;
        play(&db, &track("skipped", "Can", "x"), 5, 0).await;
        play(&db, &track("skipped", "Can", "x"), 6, 200_000).await;
        // Forty seconds long: half of it is a play, though under 30 seconds.
        play(&db, &short, 7, 20_000).await;
        play(&db, &short, 8, 20_000).await;
        play(&db, &thrice, 9, 100_000).await;
        play(&db, &twice, 10, 200_000).await;
        // A play whose end was not seen counts.
        db.put_play_start(&unknown, &at(11)).await;
        db.put_play_start(&unknown, &at(12)).await;
        db.put_play_start(&thrice, &at(13)).await;

        let stats = db.play_stats(LIMITS).await;
        let want = [(thrice, 3), (unknown, 2), (twice, 2), (short, 2)].map(|(track, count)| TrackCount { track, count });
        assert_eq!(stats.most_played, want, "most first, then the latest played");
        // What was skipped twice is the other list, which counts skips only.
        let skipped: Vec<(String, u32)> =
            stats.most_skipped.into_iter().map(|skipped| (skipped.track.id, skipped.count)).collect();
        assert_eq!(skipped, [("skipped".to_string(), 2)]);

        for n in 0..12 {
            let one = track(&format!("t{n}"), "Can", "x");
            play(&db, &one, 100 + n, 200_000).await;
            play(&db, &one, 200 + n, 200_000).await;
        }
        let limited = db.play_stats(StatsLimits { candidates: 3, ranked_min: 3, ..LIMITS }).await;
        assert_eq!(limited.most_played.len(), 1, "only one was played three times");
        assert_eq!(db.play_stats(LIMITS).await.most_played.len(), 10);
    }

    #[tokio::test]
    async fn every_track_played_is_counted_for_its_genre_and_no_video_is() {
        let db = mem_db().await;
        let (a, b) = (track("a", "Can", "x"), track("b", "Air", "y"));
        let video = TrackRow { is_video: true, ..track("v", "Can", "x") };
        play(&db, &b, 1, 200_000).await;
        play(&db, &a, 2, 200_000).await;
        play(&db, &b, 3, 200_000).await;
        play(&db, &a, 4, 1_000).await;
        play(&db, &track("skipped", "Can", "x"), 5, 1_000).await;
        play(&db, &video, 6, 200_000).await;
        let stats = db.play_stats(LIMITS).await;
        assert_eq!(stats.track_plays, [("a".to_string(), 1), ("b".to_string(), 2)], "by id, skips not counted");
    }

    #[tokio::test]
    async fn artists_are_ranked_by_plays_and_by_tracks_played() {
        let db = mem_db().await;
        let mut at_ms = 0;
        for (artist, tracks) in [("Can", 3), ("Air", 3), ("Björk", 7), ("Low", 1), ("Neu!", 2), ("Wire", 2), ("Yes", 1)] {
            for n in 0..tracks {
                at_ms += 1;
                play(&db, &track(&format!("{artist}{n}"), artist, "x"), at_ms, 200_000).await;
            }
        }
        // The same track again is another play and no other track, and a
        // skip is neither.
        play(&db, &track("Can0", "Can", "x"), 1_000, 200_000).await;
        for again in 0..9 {
            play(&db, &track("Low0", "Low", "x"), 2_000 + again, 200_000).await;
        }
        play(&db, &track("Yes-skipped", "Yes", "x"), 1_001, 1_000).await;
        // A track of nobody known is under no artist.
        play(&db, &TrackRow { artist_id: None, ..track("n", "Nameless", "x") }, 1_002, 200_000).await;

        let stats = db.play_stats(LIMITS).await;
        let ranked = |artists: Vec<ArtistCount>| -> Vec<(String, u32, u32)> {
            artists.into_iter().map(|artist| (artist.name, artist.tracks, artist.plays)).collect()
        };
        let named = |rows: [(&str, u32, u32); 5]| rows.map(|(name, tracks, plays)| (name.to_string(), tracks, plays));
        assert_eq!(
            ranked(stats.most_explored_artists.clone()),
            named([("Björk", 7, 7), ("Can", 3, 4), ("Air", 3, 3), ("Neu!", 2, 2), ("Wire", 2, 2)]),
            "by tracks, then plays, then name"
        );
        let by_plays = ranked(stats.most_played_artists);
        assert_eq!(by_plays.len(), 7, "the candidates are more than the rows");
        assert_eq!(
            by_plays.get(..3),
            Some(named([("Low", 1, 10), ("Björk", 7, 7), ("Can", 3, 4), ("", 0, 0), ("", 0, 0)]).get(..3)).flatten()
        );
        assert_eq!(
            stats.most_explored_artists.first(),
            Some(&ArtistCount {
                artist_id: "björk".into(),
                name: "Björk".into(),
                cover_url: Some("https://covers.example/Björk6.jpg".into()),
                tracks: 7,
                plays: 7,
            }),
            "with a cover of one of the tracks"
        );
    }

    #[tokio::test]
    async fn albums_and_sources_are_ranked_by_the_plays_of_them() {
        let db = mem_db().await;
        let from = |kind: &str, id: &str, name: &str| Some(PlaySource { kind: kind.into(), id: id.into(), name: name.into() });
        let mut at_ms = 0;
        let mut heard = async |track: &TrackRow, source: Option<PlaySource>, listened_ms: i64| {
            at_ms += 1;
            db.put_play_start(track, &PlayStart { started_at_ms: at_ms, source, ..PlayStart::default() }).await;
            db.put_play_length(&track.id, at_ms, listened_ms).await;
        };
        let (a, b, c) = (track("a", "Can", "tago"), track("b", "Can", "tago"), track("c", "Air", "moon"));
        heard(&a, from("album", "tago", "Tago Mago"), 200_000).await;
        heard(&b, from("album", "tago", "Tago Mago"), 200_000).await;
        heard(&a, from("playlist", "p1", "Mornings"), 200_000).await;
        heard(&c, from("playlist", "p1", "Mornings"), 200_000).await;
        heard(&c, from("playlist", "p1", "Mornings"), 200_000).await;
        heard(&c, from("mix", "m1", "My Mix"), 200_000).await;
        // From no container, and a skip: neither is played from anything.
        heard(&c, None, 200_000).await;
        heard(&b, from("mix", "m1", "My Mix"), 1_000).await;
        // A track of no album is under none.
        heard(&TrackRow { album_id: None, ..track("loose", "Low", "") }, None, 200_000).await;

        let stats = db.play_stats(LIMITS).await;
        let albums: Vec<(String, String, u32, u32)> = stats
            .top_albums
            .iter()
            .map(|album| (album.album_id.clone(), album.title.clone(), album.plays, album.tracks))
            .collect();
        assert_eq!(albums, [("moon".into(), "Album moon".into(), 4, 1), ("tago".into(), "Album tago".into(), 3, 2)]);
        assert_eq!(
            stats.top_albums.first(),
            Some(&AlbumCount {
                album_id: "moon".into(),
                title: "Album moon".into(),
                artist_name: "Air".into(),
                cover_url: Some("https://covers.example/c.jpg".into()),
                plays: 4,
                tracks: 1,
            })
        );
        let sources: Vec<(String, String, String, u32)> = stats
            .sources
            .iter()
            .map(|SourceCount { source, plays, .. }| (source.kind.clone(), source.id.clone(), source.name.clone(), *plays))
            .collect();
        let want = [("playlist", "p1", "Mornings", 3), ("album", "tago", "Tago Mago", 2), ("mix", "m1", "My Mix", 1)];
        assert_eq!(sources, want.map(|(kind, id, name, plays)| (kind.to_string(), id.to_string(), name.to_string(), plays)));
        assert!(stats.sources.iter().all(|source| source.cover_url.is_some()), "with a cover of one of the tracks");
    }

    #[tokio::test]
    async fn a_dive_is_enough_tracks_of_one_artist_in_one_day() {
        let db = mem_db().await;
        let mut at_ms = 0;
        let mut plays = Vec::new();
        let mut day_of = |artist: &'static str, day: i64, tracks: i64| {
            for n in 0..tracks {
                at_ms += 1;
                plays.push((track(&format!("{artist}{day}-{n}"), artist, "x"), day * DAY_MS + at_ms));
            }
        };
        day_of("Can", 30, 6);
        day_of("Can", 20, 9);
        day_of("Air", 20, 6);
        // Four a day is not a dive, however many days.
        day_of("Low", 1, 4);
        day_of("Low", 2, 4);
        for (track, started_at_ms) in &plays {
            play(&db, track, *started_at_ms, 200_000).await;
        }

        let dives: Vec<(String, i64, u32)> =
            db.play_stats(LIMITS).await.dives.into_iter().map(|dive| (dive.artist.name, dive.day, dive.artist.tracks)).collect();
        let want = [("Can", 20, 9), ("Can", 30, 6), ("Air", 20, 6)].map(|(name, day, tracks)| (name.to_string(), day, tracks));
        assert_eq!(dives, want, "deepest first, then the more recent");

        let one = db.play_stats(StatsLimits { dives: 1, dive_min_tracks: 9, ..LIMITS }).await.dives;
        assert_eq!(one.iter().map(|DiveRow { day, .. }| *day).collect::<Vec<_>>(), [20]);
    }
}
