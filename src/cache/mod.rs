// SPDX-License-Identifier: GPL-3.0-only

//! Turso-backed cache database.
//!
//! A single embedded SQLite-compatible database (pure-Rust `turso`) that backs:
//!
//! * **view-state cache** — the last-seen row model of each view, so navigation
//!   paints instantly from cache and then upserts when the network responds
//!   (stale-while-revalidate); and, under a key of their own, the genres of
//!   the tracks played, which TIDAL is asked for once
//!   ([`crate::tidal::play_stats`]);
//! * **image cache** — artwork blobs (replacing the on-disk image partition);
//! * **the plays** — what was played in this player: a row per track and a
//!   row per play, from which the history and the stats are read
//!   ([`plays`]).
//!
//! Songs and videos are deliberately **not** stored here: GStreamer streams
//! them straight from TIDAL, and nothing is written to disk for playback.
//!
//! ## Concurrency
//!
//! All access goes through a single [`turso::Connection`] behind a
//! `tokio::Mutex`. The cache is not a high-throughput hot path (a handful of
//! ops per navigation / image), so serialising keeps the model simple and
//! avoids relying on the young engine's concurrent-writer behaviour.
//!
//! The price of that choice is that every operation queues behind every other
//! one: a screen of album art landing at once is enough to delay the view-cache
//! read that gates the next navigation's paint. So each operation here stays
//! O(1)-ish — no full-table scans on the write path — and callers whose result
//! drives a paint hand their cache writes to a detached task rather than
//! awaiting them.
//!
//! ## Disposability
//!
//! There are no migrations. The schema is the list of statements in
//! [`SCHEMA`], and a database is stamped (`PRAGMA user_version`) with a
//! number made from them ([`schema_version`]). One stamped with another
//! number was made by other statements: every table in it is dropped and
//! the schema is made anew. So a change to [`SCHEMA`] needs nothing else
//! written, and cannot be forgotten: the next start begins afresh.
//!
//! Most of what is lost then comes back by itself, fetched again from
//! TIDAL. The plays do not: TIDAL has no "what did I play" to read back, so
//! a change to the schema ends the history and the stats, and they begin
//! again. That is the price of having no migration to write or get wrong,
//! and the reason to change the schema seldom, and several things at once.
//! It also de-risks running a young database engine: a file that cannot be
//! read costs a cold start, like any other.

pub mod plays;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::Mutex;
use turso::Builder;

/// The schema: every table and index, as the statements that make them.
///
/// Changing anything here makes [`schema_version`] another number, and so
/// starts every existing database afresh at its next start: see the
/// [module](self). Times are Unix time; `accessed_at` and `updated_at` in
/// seconds, `started_at` in milliseconds.
const SCHEMA: &[&str] = &[
    // A view's last answer from TIDAL, as JSON under a key.
    "CREATE TABLE view_cache (
        key         TEXT PRIMARY KEY,
        payload     BLOB NOT NULL,
        etag        TEXT,
        bytes       INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL,
        accessed_at INTEGER NOT NULL
    )",
    // Covers as downloaded, by URL.
    "CREATE TABLE image (
        url         TEXT PRIMARY KEY,
        data        BLOB NOT NULL,
        bytes       INTEGER NOT NULL,
        accessed_at INTEGER NOT NULL
    )",
    // Eviction picks the least-recently-accessed row; without these it is a
    // full table scan plus a sort of every cached blob, on every write.
    "CREATE INDEX idx_view_cache_accessed_at ON view_cache (accessed_at)",
    "CREATE INDEX idx_image_accessed_at ON image (accessed_at)",
    // A track or video that was played, as it was when last played.
    "CREATE TABLE track (
        id            TEXT PRIMARY KEY,
        title         TEXT NOT NULL,
        duration_s    INTEGER NOT NULL,
        track_number  INTEGER NOT NULL,
        artist_id     TEXT,
        artist_name   TEXT NOT NULL,
        album_id      TEXT,
        album_name    TEXT,
        cover_url     TEXT,
        explicit      INTEGER NOT NULL,
        audio_quality TEXT,
        is_video      INTEGER NOT NULL
    )",
    // One play: `track_id` is a `track.id`. All but the two that name the
    // play may be NULL: `listened_ms` until the play ends, and for good if
    // its end was not seen; the rest for the moment between a length that
    // was written before its start, and that start. `utc_offset_s` is the
    // listener's time zone when it started, so that the hour and the day of
    // a play are those it was heard in. The `source_*` are NULL together
    // for a play from no container. `quality` is what TIDAL served.
    // `picked` is 1 if the user chose this very track, 0 if the queue
    // brought it.
    "CREATE TABLE play (
        started_at    INTEGER NOT NULL,
        track_id      TEXT NOT NULL,
        listened_ms   INTEGER,
        utc_offset_s  INTEGER,
        source_kind   TEXT,
        source_id     TEXT,
        source_name   TEXT,
        quality       TEXT,
        picked        INTEGER,
        PRIMARY KEY (started_at, track_id)
    )",
    // The plays of a track: the history's "when last", the most played.
    "CREATE INDEX idx_play_track ON play (track_id, started_at)",
];

/// The number a database made by [`SCHEMA`] is stamped with: a hash of the
/// statements (FNV-1a, 31 bits), in which any run of white space is one
/// space, so that only a change to what they say changes it.
pub(crate) fn schema_version() -> i64 {
    let mut hash: u32 = 0x811c_9dc5;
    let mut feed = |byte: u8| hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    for statement in SCHEMA {
        for word in statement.split_whitespace() {
            word.bytes().for_each(&mut feed);
            feed(b' ');
        }
        feed(b';');
    }
    i64::from(hash & 0x7fff_ffff)
}

/// Sentinel for "this table's live byte total hasn't been measured yet".
const UNKNOWN_TOTAL: i64 = -1;

/// A cache table kept under a byte budget by evicting its
/// least-recently-accessed rows. (The plays have no budget.)
#[derive(Clone, Copy)]
enum Evicted {
    /// The `image` table: covers, by URL.
    Image,
    /// The `view_cache` table: a view's last answer from TIDAL.
    ViewCache,
}

impl Evicted {
    /// SQL table name.
    fn table(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::ViewCache => "view_cache",
        }
    }

    /// Primary-key column, used to size the row a write replaces.
    fn key_column(self) -> &'static str {
        match self {
            Self::Image => "url",
            Self::ViewCache => "key",
        }
    }
}

/// Live `SUM(bytes)` of each evicted table, maintained in memory so the byte
/// budget can be enforced without scanning the table on every write.
///
/// Both cells start at [`UNKNOWN_TOTAL`] and are measured once, on the first
/// write of the session. They are only ever touched with the connection mutex
/// held, which is what orders the updates — the atomics exist so that the
/// shared handle stays `Sync` without a second lock.
struct Totals {
    /// Bytes in the `image` table.
    image: AtomicI64,
    /// Bytes in the `view_cache` table.
    view_cache: AtomicI64,
}

impl Totals {
    /// Both totals unmeasured.
    fn new() -> Self {
        Self { image: AtomicI64::new(UNKNOWN_TOTAL), view_cache: AtomicI64::new(UNKNOWN_TOTAL) }
    }

    /// The total of `table`.
    fn cell(&self, table: Evicted) -> &AtomicI64 {
        match table {
            Evicted::Image => &self.image,
            Evicted::ViewCache => &self.view_cache,
        }
    }
}

/// Handle to the cache database. Cheap to clone (shared connection).
#[derive(Clone)]
pub struct Db {
    /// The one connection, shared by every clone. Holding its mutex is what
    /// serialises the operations.
    conn: Arc<Mutex<turso::Connection>>,
    /// The evicted tables' sizes, kept in memory.
    totals: Arc<Totals>,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `turso::Connection` isn't `Debug`; the handle has no useful fields to
        // print anyway. This impl exists so `Db` can ride inside `Message`.
        f.debug_struct("Db").finish_non_exhaustive()
    }
}

/// Seconds since the Unix epoch, used for LRU `accessed_at` / `updated_at`.
fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Db {
    /// Open (or create) the cache database at `path`.
    ///
    /// A database with another schema is emptied and made anew
    /// ([`Self::init_schema`]). Pass `:memory:` for an ephemeral database
    /// (used in tests).
    pub async fn open(path: &Path) -> turso::Result<Self> {
        let path_str = path.to_str().unwrap_or(":memory:");
        let db = Builder::new_local(path_str).build().await?;
        let conn = db.connect()?;
        let me = Self { conn: Arc::new(Mutex::new(conn)), totals: Arc::new(Totals::new()) };
        me.init_schema().await?;
        Ok(me)
    }

    /// Make the tables, unless the database already has this schema.
    ///
    /// A database stamped with another [`schema_version`], or with none, is
    /// started afresh: every table found in it is dropped, whatever it is
    /// called, and [`SCHEMA`] is made. The stamp is written last, so a start
    /// that was cut short is done again at the next.
    async fn init_schema(&self) -> turso::Result<()> {
        let conn = self.conn.lock().await;

        let mut stamped: i64 = 0;
        {
            let mut rows = conn.query("PRAGMA user_version", ()).await?;
            if let Some(row) = rows.next().await? {
                stamped = row.get_value(0)?.as_integer().copied().unwrap_or(0);
            }
        }
        let version = schema_version();
        if stamped == version {
            return Ok(());
        }

        let mut tables = Vec::new();
        {
            let listed = "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'";
            let mut rows = conn.query(listed, ()).await?;
            while let Some(row) = rows.next().await? {
                if let Some(name) = row.get_value(0)?.as_text() {
                    tables.push(name.clone());
                }
            }
        }
        if !tables.is_empty() {
            tracing::info!("cache database has another schema ({stamped}, not {version}); starting it afresh");
        }
        for table in tables {
            conn.execute(&format!("DROP TABLE \"{table}\""), ()).await?;
        }
        for statement in SCHEMA {
            conn.execute(statement, ()).await?;
        }
        conn.execute(&format!("PRAGMA user_version = {version}"), ()).await?;
        Ok(())
    }

    // ── view-state cache ────────────────────────────────────────────────

    /// Fetch a cached view payload by key, bumping its LRU timestamp.
    pub async fn get_view(&self, key: &str) -> Option<Vec<u8>> {
        let conn = self.conn.lock().await;
        let mut rows = conn.query("SELECT payload FROM view_cache WHERE key = ?1", [key]).await.ok()?;
        let row = rows.next().await.ok()??;
        let data = row.get_value(0).ok()?.as_blob().cloned()?;
        let _ = conn.execute("UPDATE view_cache SET accessed_at = ?1 WHERE key = ?2", (now_secs(), key)).await;
        Some(data)
    }

    /// Upsert a view payload, then evict oldest entries past `budget_bytes`.
    pub async fn put_view(&self, key: &str, payload: &[u8], etag: Option<&str>, budget_bytes: i64) {
        let now = now_secs();
        let conn = self.conn.lock().await;
        let etag = etag.map(|s| s.to_string());
        // Sized before the write: the row this replaces (if any) stops
        // counting toward the table's live total.
        let replaced = Self::row_bytes(&conn, Evicted::ViewCache, key).await;
        let res = conn
            .execute(
                "INSERT INTO view_cache (key, payload, etag, bytes, updated_at, accessed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 ON CONFLICT(key) DO UPDATE SET
                    payload = excluded.payload,
                    etag = excluded.etag,
                    bytes = excluded.bytes,
                    updated_at = excluded.updated_at,
                    accessed_at = excluded.accessed_at",
                (key, payload.to_vec(), etag, payload.len() as i64, now),
            )
            .await;
        if let Err(e) = res {
            tracing::warn!("cache put_view failed: {e}");
            return;
        }
        self.enforce_budget(&conn, Evicted::ViewCache, payload.len() as i64 - replaced, budget_bytes).await;
    }

    // ── image cache ─────────────────────────────────────────────────────

    /// Fetch a cached image by URL, bumping its LRU timestamp.
    pub async fn get_image(&self, url: &str) -> Option<Vec<u8>> {
        let conn = self.conn.lock().await;
        let mut rows = conn.query("SELECT data FROM image WHERE url = ?1", [url]).await.ok()?;
        let row = rows.next().await.ok()??;
        let data = row.get_value(0).ok()?.as_blob().cloned()?;
        let _ = conn.execute("UPDATE image SET accessed_at = ?1 WHERE url = ?2", (now_secs(), url)).await;
        Some(data)
    }

    /// Upsert an image blob, then evict oldest entries past `budget_bytes`.
    pub async fn put_image(&self, url: &str, data: &[u8], budget_bytes: i64) {
        let now = now_secs();
        let conn = self.conn.lock().await;
        let replaced = Self::row_bytes(&conn, Evicted::Image, url).await;
        let res = conn
            .execute(
                "INSERT INTO image (url, data, bytes, accessed_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(url) DO UPDATE SET
                    data = excluded.data,
                    bytes = excluded.bytes,
                    accessed_at = excluded.accessed_at",
                (url, data.to_vec(), data.len() as i64, now),
            )
            .await;
        if let Err(e) = res {
            tracing::warn!("cache put_image failed: {e}");
            return;
        }
        self.enforce_budget(&conn, Evicted::Image, data.len() as i64 - replaced, budget_bytes).await;
    }

    // ── eviction ────────────────────────────────────────────────────────

    /// Fold a write of `delta` bytes into `table`'s live total, then evict the
    /// oldest rows (by `accessed_at`) until it fits `budget_bytes`.
    ///
    /// The total is tracked in memory rather than re-derived per write: a
    /// `SUM(bytes)` over a full image table costs ~50 ms, and paying that on
    /// every artwork write, with the single connection mutex held, holds up
    /// every other cache user for seconds — including the view-cache read and
    /// write that gate a navigation's paint. It is measured once per session
    /// and maintained from there, so the common under-budget write does no
    /// reads at all.
    ///
    /// Called with the connection mutex held; that is what serialises the
    /// read-modify-write of the total.
    async fn enforce_budget(&self, conn: &turso::Connection, table: Evicted, delta: i64, budget_bytes: i64) {
        if budget_bytes <= 0 {
            return;
        }
        let cell = self.totals.cell(table);
        let mut total = match cell.load(Ordering::Relaxed) {
            // First write of the session: measure. The scan runs after the
            // insert, so it already accounts for `delta`.
            UNKNOWN_TOTAL => match Self::sum_bytes(conn, table).await {
                Some(total) => total,
                None => return,
            },
            known => known + delta,
        };

        // Window-function-free so it works on the current engine: drop the
        // single oldest row, repeat. Each pass is an index lookup and a delete.
        while total > budget_bytes {
            let Some((rowid, bytes)) = Self::oldest_row(conn, table).await else {
                break;
            };
            let sql = format!("DELETE FROM {} WHERE rowid = ?1", table.table());
            if conn.execute(&sql, [rowid]).await.unwrap_or(0) == 0 {
                break;
            }
            total -= bytes;
        }

        cell.store(total, Ordering::Relaxed);
    }

    /// Total live bytes in `table`. A full scan — see [`Db::enforce_budget`].
    async fn sum_bytes(conn: &turso::Connection, table: Evicted) -> Option<i64> {
        let sql = format!("SELECT COALESCE(SUM(bytes), 0) FROM {}", table.table());
        let mut rows = conn.query(&sql, ()).await.ok()?;
        let row = rows.next().await.ok()??;
        row.get_value(0).ok()?.as_integer().copied()
    }

    /// `(rowid, bytes)` of the least-recently-accessed row, found through the
    /// `accessed_at` index.
    async fn oldest_row(conn: &turso::Connection, table: Evicted) -> Option<(i64, i64)> {
        let sql = format!("SELECT rowid, bytes FROM {} ORDER BY accessed_at ASC LIMIT 1", table.table());
        let mut rows = conn.query(&sql, ()).await.ok()?;
        let row = rows.next().await.ok()??;
        let rowid = row.get_value(0).ok()?.as_integer().copied()?;
        let bytes = row.get_value(1).ok()?.as_integer().copied()?;
        Some((rowid, bytes))
    }

    /// Size of the row currently stored under `key`, or 0 if there is none. A
    /// primary-key lookup, used to keep the live total exact across upserts.
    async fn row_bytes(conn: &turso::Connection, table: Evicted, key: &str) -> i64 {
        let sql = format!("SELECT bytes FROM {} WHERE {} = ?1", table.table(), table.key_column());
        let Ok(mut rows) = conn.query(&sql, [key]).await else {
            return 0;
        };
        rows.next().await.ok().flatten().and_then(|row| row.get_value(0).ok()?.as_integer().copied()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn mem_db() -> Db {
        Db::open(Path::new(":memory:")).await.expect("open db")
    }

    #[tokio::test]
    async fn view_blob_round_trips() {
        let db = mem_db().await;
        let payload = vec![0u8, 1, 2, 3, 250, 251, 252, 253];
        db.put_view("album:42", &payload, Some("etag-1"), 1024 * 1024).await;
        let got = db.get_view("album:42").await;
        assert_eq!(got.as_deref(), Some(payload.as_slice()));
        assert!(db.get_view("album:nope").await.is_none());
    }

    #[tokio::test]
    async fn view_upsert_replaces() {
        let db = mem_db().await;
        db.put_view("k", b"first", None, 1024 * 1024).await;
        db.put_view("k", b"second", None, 1024 * 1024).await;
        assert_eq!(db.get_view("k").await.as_deref(), Some(&b"second"[..]));
    }

    #[tokio::test]
    async fn image_round_trips() {
        let db = mem_db().await;
        db.put_image("https://x/y.jpg", &[9u8; 64], 1024 * 1024).await;
        assert_eq!(db.get_image("https://x/y.jpg").await.map(|d| d.len()), Some(64));
    }

    #[tokio::test]
    async fn image_budget_evicts_until_it_fits() {
        let db = mem_db().await;
        let urls = ["https://x/1.jpg", "https://x/2.jpg", "https://x/3.jpg"];
        // Budget for two of the three 100-byte images.
        for url in urls {
            db.put_image(url, &[0u8; 100], 250).await;
        }
        let mut kept = 0;
        for url in urls {
            kept += usize::from(db.get_image(url).await.is_some());
        }
        // Which rows survive depends on `accessed_at`, which has one-second
        // resolution, so only the count is pinned down here.
        assert_eq!(kept, 2);
    }

    #[tokio::test]
    async fn rewriting_an_image_does_not_inflate_the_budget() {
        let db = mem_db().await;
        // The live total tracks replacement, not accumulation: ten writes of
        // the same 100-byte key stay 100 bytes, so a second image still fits
        // under a 250-byte budget.
        for _ in 0..10 {
            db.put_image("https://x/1.jpg", &[0u8; 100], 250).await;
        }
        db.put_image("https://x/2.jpg", &[0u8; 100], 250).await;
        assert!(db.get_image("https://x/1.jpg").await.is_some());
        assert!(db.get_image("https://x/2.jpg").await.is_some());
    }

    /// The names of the tables in `db`.
    async fn tables(db: &Db) -> Vec<String> {
        let conn = db.conn.lock().await;
        let mut names = Vec::new();
        if let Ok(mut rows) = conn.query("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name", ()).await {
            while let Ok(Some(row)) = rows.next().await {
                names.extend(row.get_value(0).ok().and_then(|v| v.as_text().cloned()));
            }
        }
        names
    }

    #[tokio::test]
    async fn a_database_with_another_schema_is_started_afresh() {
        let db = mem_db().await;
        db.put_view("library:albums", b"cached", None, 1_000).await;
        {
            // As a database left by another version: its stamp, a table this
            // one never heard of, and a table of this name with other columns.
            let conn = db.conn.lock().await;
            for sql in [
                "PRAGMA user_version = 1",
                "CREATE TABLE play_history (track_id TEXT PRIMARY KEY, entry BLOB NOT NULL)",
                "INSERT INTO play_history VALUES ('a', x'00')",
                "DROP TABLE play",
                "CREATE TABLE play (started_at INTEGER NOT NULL)",
                "INSERT INTO play VALUES (1)",
            ] {
                assert!(conn.execute(sql, ()).await.is_ok(), "{sql}");
            }
        }
        assert!(db.init_schema().await.is_ok());

        assert_eq!(tables(&db).await, ["image", "play", "track", "view_cache"], "the stranger is gone");
        assert!(db.get_view("library:albums").await.is_none(), "and what was cached");
        // The table that had other columns has this schema's.
        db.put_play_start(&plays::TrackRow { id: "a".into(), ..Default::default() }, &plays::PlayStart::default()).await;
        assert_eq!(db.get_history().await.len(), 1);
    }

    #[tokio::test]
    async fn a_database_with_this_schema_keeps_what_is_in_it() {
        let db = mem_db().await;
        db.put_view("library:albums", b"cached", None, 1_000).await;
        db.put_play_start(&plays::TrackRow { id: "a".into(), ..Default::default() }, &plays::PlayStart::default()).await;
        // As at the next start.
        assert!(db.init_schema().await.is_ok());
        assert_eq!(db.get_view("library:albums").await.as_deref(), Some(&b"cached"[..]));
        assert_eq!(db.get_history().await.len(), 1);
    }

    /// The stamp is of what the statements say, not of how they are laid out.
    #[test]
    fn the_schemas_number_is_a_positive_stamp_no_old_database_has() {
        let version = schema_version();
        assert_eq!(version, schema_version());
        // 0 is a database never stamped, 1 the stamp of the versions before
        // there was this number.
        assert!(version > 1);
        assert!(version <= i64::from(i32::MAX), "it must fit `user_version`");
    }
}
