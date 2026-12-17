// SPDX-License-Identifier: GPL-3.0-only

//! Data models for TIDAL API responses.
//!
//! These models provide a simplified view of TIDAL's data structures
//! suitable for display in the COSMIC applet UI.

use serde::{Deserialize, Serialize};

// ── CDN URL helpers ────────────────────────────────────────────────────

/// Default cover size requested from TIDAL's resource CDN.
///
/// 320 px square is enough for list rows and search hits and is what almost
/// every call site wants.  Use [`tidal_cover_url_sized`] when you need a
/// different size (e.g. 750 for the artist detail hero).
pub const DEFAULT_COVER_SIZE_PX: u32 = 320;

/// Build a TIDAL CDN URL for an image UUID at the default size.
///
/// TIDAL's CDN expects the UUID's hyphen-separated segments to be joined by
/// `/` rather than `-`, followed by `<size>x<size>.jpg`.  Example:
///
/// ```text
/// uuid:  "7e58f111-5b1a-492a-aaf1-88fb55ce8a44"
/// url:   "https://resources.tidal.com/images/7e58f111/5b1a/492a/aaf1/88fb55ce8a44/320x320.jpg"
/// ```
pub fn tidal_cover_url(uuid: &str) -> String {
    tidal_cover_url_sized(uuid, DEFAULT_COVER_SIZE_PX)
}

/// A 16:9 size every TIDAL video still comes in. Asked for a square size,
/// TIDAL sometimes crops a still and sometimes letterboxes it.
const VIDEO_STILL_SIZE: &str = "640x360";

/// `url`, a TIDAL CDN image URL, at another `size` (`"640x360"`). Other URLs
/// come back as they are.
fn tidal_image_at_size(url: &str, size: &str) -> String {
    match url.rsplit_once('/') {
        Some((base, file)) if base.starts_with("https://resources.tidal.com/images/") && file.ends_with(".jpg") => {
            format!("{base}/{size}.jpg")
        }
        _ => url.to_string(),
    }
}

/// Build a TIDAL CDN URL for an image UUID at a specific square size.
pub fn tidal_cover_url_sized(uuid: &str, size_px: u32) -> String {
    format!("https://resources.tidal.com/images/{}/{size_px}x{size_px}.jpg", uuid.replace('-', "/"))
}

/// Build a TIDAL CDN URL for a featured-promo image UUID.
///
/// Promo artwork is a 550×400 banner — it has no square variant, so the
/// usual `320x320` request returns 403 Forbidden.  Featured cards must
/// request this specific non-square size.
pub fn tidal_promo_image_url(uuid: &str) -> String {
    format!("https://resources.tidal.com/images/{}/550x400.jpg", uuid.replace('-', "/"))
}

/// A music track
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Track {
    /// Unique track ID
    pub id: String,
    /// Track title
    pub title: String,
    /// Track duration in seconds
    pub duration: u32,
    /// Track number on the album
    pub track_number: u32,
    /// Artist name
    pub artist_name: String,
    /// Artist ID
    pub artist_id: Option<String>,
    /// Album name
    pub album_name: Option<String>,
    /// Album ID
    pub album_id: Option<String>,
    /// Cover art URL (if available)
    pub cover_url: Option<String>,
    /// Whether the track is explicit
    pub explicit: bool,
    /// Audio quality available
    pub audio_quality: Option<String>,
    /// `true` if this entry is a music **video** (HLS), not an audio track.
    /// Such items play through the GStreamer video pipeline, not the audio
    /// engine. Defaults to `false` and is only set for playlist video items.
    #[serde(default)]
    pub is_video: bool,
    /// When the user added the track to their favourites, as Unix
    /// milliseconds. Only set for favourite tracks.
    #[serde(default)]
    pub added_at: Option<i64>,
}

impl std::fmt::Display for Track {
    /// Human-readable one-liner for logs: `Artist - Title [id]`, with a
    /// `(video)` suffix for music videos.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} - {} [{}]", self.artist_name, self.title, self.id)?;
        if self.is_video {
            write!(f, " (video)")?;
        }
        Ok(())
    }
}

impl Track {
    /// Format duration as MM:SS
    pub fn duration_display(&self) -> String {
        let minutes = self.duration / 60;
        let seconds = self.duration % 60;
        format!("{}:{:02}", minutes, seconds)
    }

    /// The picture a 2×2 playlist cover grid shows for this entry: its
    /// album cover, or for a music video its 16:9 still, which the grid crops
    /// to a square without letterboxing.
    pub fn grid_art_url(&self) -> Option<String> {
        let url = self.cover_url.as_deref()?;
        Some(if self.is_video { tidal_image_at_size(url, VIDEO_STILL_SIZE) } else { url.to_string() })
    }
}

/// A tidlers artist's id, or `None` for the id-0 "Unknown Artist" sentinel
/// tidlers substitutes when a playlist entry names no artist at all.
fn known_artist_id(artist: &tidlers::client::models::artist::Artist) -> Option<String> {
    (artist.id != 0).then(|| artist.id.to_string())
}

/// Convert from tidlers Track type (full track response)
impl From<tidlers::client::models::track::Track> for Track {
    fn from(t: tidlers::client::models::track::Track) -> Self {
        let album = t.album;
        Self {
            id: t.id.to_string(),
            title: t.title,
            duration: t.duration as u32,
            track_number: t.track_number,
            artist_id: known_artist_id(&t.artist),
            artist_name: t.artist.name,
            album_name: album.as_ref().map(|a| a.title.clone()),
            album_id: album.as_ref().map(|a| a.id.to_string()),
            // Album-less playlist entries carry their own artwork in `imageId`.
            cover_url: album.as_ref().and_then(|a| a.cover.as_deref()).or(t.image_id.as_deref()).map(tidal_cover_url),
            explicit: t.explicit,
            audio_quality: Some(t.audio_quality),
            is_video: false,
            added_at: None,
        }
    }
}

/// Convert from tidlers Video type (playlist video entries) into a playable
/// video [`Track`]. Videos have no album; the thumbnail is their `imageId`.
impl From<tidlers::client::models::video::Video> for Track {
    fn from(v: tidlers::client::models::video::Video) -> Self {
        Self {
            id: v.id.to_string(),
            title: v.title,
            duration: v.duration as u32,
            track_number: v.track_number,
            artist_id: known_artist_id(&v.artist),
            artist_name: v.artist.name,
            album_name: v.album.as_ref().map(|a| a.title.clone()),
            album_id: v.album.as_ref().map(|a| a.id.to_string()),
            cover_url: v.image_id.as_deref().map(tidal_cover_url),
            explicit: v.explicit,
            audio_quality: None,
            is_video: true,
            added_at: None,
        }
    }
}

/// Convert from tidlers SearchTrackHit type (search results)
impl From<tidlers::client::models::search::SearchTrackHit> for Track {
    fn from(t: tidlers::client::models::search::SearchTrackHit) -> Self {
        let artist_name = t.artists.first().and_then(|a| a.name.clone()).unwrap_or_else(|| "Unknown Artist".to_string());
        let artist_id = t.artists.first().and_then(|a| a.id.map(|id| id.to_string()));

        Self {
            id: t.id.to_string(),
            title: t.title,
            duration: t.duration as u32,
            track_number: t.track_number.unwrap_or(0),
            artist_name,
            artist_id,
            album_name: t.album.as_ref().map(|a| a.title.clone()),
            album_id: t.album.as_ref().map(|a| a.id.to_string()),
            cover_url: t.album.as_ref().and_then(|a| a.cover.as_deref()).map(tidal_cover_url),
            explicit: t.explicit,
            audio_quality: t.audio_quality,
            is_video: false,
            added_at: None,
        }
    }
}

/// A music album
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Album {
    /// Unique album ID
    pub id: String,
    /// Album title
    pub title: String,
    /// Artist name
    pub artist_name: String,
    /// Artist ID
    pub artist_id: Option<String>,
    /// Number of tracks
    pub num_tracks: u32,
    /// Total duration in seconds
    pub duration: u32,
    /// Release date
    pub release_date: Option<String>,
    /// Cover art URL
    pub cover_url: Option<String>,
    /// Whether the album has explicit content
    pub explicit: bool,
    /// Audio quality available
    pub audio_quality: Option<String>,
    /// The tiers TIDAL advertises for this album, from `mediaMetadata.tags`.
    ///
    /// The `audio_quality` field above is not the quality you get: this album
    /// reads `HIGH` while every track streams as 22 kHz HE-AAC, and a hi-res
    /// album reads `LOSSLESS` while streaming 24-bit/96 kHz. The tag list is
    /// the honest one — it names each tier that exists, and is empty when
    /// TIDAL advertises none.
    #[serde(default)]
    pub quality_tags: Vec<String>,
    /// Album review / editorial description text
    pub review: Option<String>,
    /// When the user added the album to their favourites, as Unix
    /// milliseconds. Only set for favourite albums.
    #[serde(default)]
    pub added_at: Option<i64>,
}

impl Album {
    /// The best tier TIDAL advertises for this album, title-cased to match the
    /// now-playing badge, or `None` when it advertises none.
    ///
    /// Read from `quality_tags` rather than `audio_quality`, which claims a
    /// tier the stream does not always deliver.
    pub fn advertised_quality(&self) -> Option<String> {
        const BEST_FIRST: [&str; 4] = ["HIRES_LOSSLESS", "LOSSLESS", "HIGH", "LOW"];
        let best = BEST_FIRST.into_iter().find(|tier| self.quality_tags.iter().any(|tag| tag == tier))?;
        Some(match best {
            "HIRES_LOSSLESS" => "Hi-Res Lossless".to_string(),
            other => other.split('_').map(StreamQuality::title_word).collect::<Vec<_>>().join(" "),
        })
    }
}

/// Convert a tidlers album summary, retaining optional collection metadata.
impl From<tidlers::client::models::album::Album> for Album {
    fn from(a: tidlers::client::models::album::Album) -> Self {
        let (artist_name, artist_id) = a
            .artist
            .map(|artist| (artist.name, Some(artist.id.to_string())))
            .unwrap_or_else(|| ("Unknown Artist".to_string(), None));
        Self {
            id: a.id.to_string(),
            title: a.title,
            artist_name,
            artist_id,
            num_tracks: a.number_of_tracks.unwrap_or(0),
            duration: a.duration.unwrap_or(0) as u32,
            release_date: a.release_date,
            cover_url: a.cover.as_deref().map(tidal_cover_url),
            explicit: a.explicit.unwrap_or(false),
            audio_quality: a.audio_quality,
            quality_tags: a.media_metadata.map(|metadata| metadata.tags).unwrap_or_default(),
            review: None,
            added_at: None,
        }
    }
}

/// Convert from tidlers AlbumResponse type (full album info)
impl From<tidlers::client::models::album::AlbumResponse> for Album {
    fn from(a: tidlers::client::models::album::AlbumResponse) -> Self {
        Self {
            id: a.id.to_string(),
            title: a.title,
            artist_name: a.artist.name,
            artist_id: Some(a.artist.id.to_string()),
            num_tracks: a.number_of_tracks,
            duration: a.duration as u32,
            release_date: Some(a.release_date),
            cover_url: Some(tidal_cover_url(&a.cover)),
            explicit: a.explicit,
            audio_quality: Some(a.audio_quality),
            quality_tags: a.media_metadata.tags,
            review: None,
            added_at: None,
        }
    }
}

/// Convert from tidlers SearchAlbumHit type (search results)
impl From<tidlers::client::models::search::SearchAlbumHit> for Album {
    fn from(a: tidlers::client::models::search::SearchAlbumHit) -> Self {
        let artist_name = a.artists.first().and_then(|ar| ar.name.clone()).unwrap_or_else(|| "Unknown Artist".to_string());
        let artist_id = a.artists.first().and_then(|ar| ar.id.map(|id| id.to_string()));

        Self {
            id: a.id.to_string(),
            title: a.title,
            artist_name,
            artist_id,
            num_tracks: a.number_of_tracks.unwrap_or(0),
            duration: a.duration.unwrap_or(0) as u32,
            release_date: a.release_date,
            cover_url: a.cover.as_deref().map(tidal_cover_url),
            explicit: a.explicit.unwrap_or(false),
            audio_quality: a.audio_quality,
            quality_tags: Vec::new(),
            review: None,
            added_at: None,
        }
    }
}

/// A music artist
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Artist {
    /// Unique artist ID
    pub id: String,
    /// Artist name
    pub name: String,
    /// Artist picture URL
    pub picture_url: Option<String>,
    /// Artist bio/description
    pub bio: Option<String>,
    /// Popularity score (0-100)
    pub popularity: Option<u32>,
    /// Artist roles (e.g. "Artist", "Producer", "DJ")
    pub roles: Vec<String>,
    /// TIDAL URL for the artist page
    pub url: Option<String>,
    /// When the user followed the artist, as Unix milliseconds. Only set
    /// for followed artists.
    #[serde(default)]
    pub added_at: Option<i64>,
}

/// Convert from tidlers Artist type (basic, embedded in other responses)
impl From<tidlers::client::models::artist::Artist> for Artist {
    fn from(a: tidlers::client::models::artist::Artist) -> Self {
        Self {
            id: a.id.to_string(),
            name: a.name,
            picture_url: a.picture.as_deref().map(tidal_cover_url),
            bio: None,
            popularity: None,
            roles: Vec::new(),
            url: None,
            added_at: None,
        }
    }
}

/// Convert from tidlers ArtistResponse type (full artist detail)
impl From<tidlers::client::models::artist::ArtistResponse> for Artist {
    fn from(a: tidlers::client::models::artist::ArtistResponse) -> Self {
        Self {
            id: a.id.to_string(),
            name: a.name,
            picture_url: a.picture.as_deref().map(|p| tidal_cover_url_sized(p, 750)),
            bio: None,
            popularity: Some(a.popularity),
            roles: a.artist_roles.into_iter().map(|r| r.category).collect(),
            url: Some(a.url),
            added_at: None,
        }
    }
}

/// Convert from a tidlers followed-artist entry (the user's collection).
impl From<tidlers::client::models::collection::artist::CollectionArtistDetails> for Artist {
    fn from(a: tidlers::client::models::collection::artist::CollectionArtistDetails) -> Self {
        Self {
            id: a.id.to_string(),
            name: a.name,
            picture_url: a.picture.as_deref().filter(|p| !p.is_empty()).map(tidal_cover_url),
            bio: None,
            popularity: u32::try_from(a.popularity).ok(),
            roles: a.artist_roles.into_iter().map(|r| r.category).collect(),
            url: Some(a.url),
            added_at: None,
        }
    }
}

/// Convert from tidlers SearchArtistHit type (search results)
impl From<tidlers::client::models::search::SearchArtistHit> for Artist {
    fn from(a: tidlers::client::models::search::SearchArtistHit) -> Self {
        Self {
            id: a.id.to_string(),
            name: a.name,
            picture_url: a.picture.as_deref().map(tidal_cover_url),
            bio: None,
            popularity: None,
            roles: Vec::new(),
            url: None,
            added_at: None,
        }
    }
}

/// Convert from tidlers ArtistAlbum type (artist discography)
impl From<tidlers::client::models::album::ArtistAlbum> for Album {
    fn from(a: tidlers::client::models::album::ArtistAlbum) -> Self {
        Self {
            id: a.id.to_string(),
            title: a.title,
            artist_name: a.artist.name,
            artist_id: Some(a.artist.id.to_string()),
            num_tracks: a.number_of_tracks,
            duration: a.duration as u32,
            release_date: Some(a.release_date),
            cover_url: Some(tidal_cover_url(&a.cover)),
            explicit: a.explicit,
            audio_quality: Some(a.audio_quality),
            quality_tags: a.media_metadata.tags,
            review: None,
            added_at: None,
        }
    }
}

/// A playlist
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Playlist {
    /// Unique playlist UUID
    pub uuid: String,
    /// Playlist title
    pub title: String,
    /// Playlist description
    pub description: Option<String>,
    /// Creator username
    pub creator_name: Option<String>,
    /// Number of tracks, not counting music videos
    pub num_tracks: u32,
    /// Number of music videos, which TIDAL counts apart from tracks
    #[serde(default)]
    pub num_videos: u32,
    /// Total duration in seconds
    pub duration: u32,
    /// Last updated timestamp
    pub last_updated: Option<String>,
    /// Cover/image URL
    pub image_url: Option<String>,
    /// Whether this is a user-created playlist
    pub is_user_playlist: bool,
    /// When the user created the playlist, as Unix milliseconds. Only set
    /// for the user's own playlists.
    #[serde(default)]
    pub added_at: Option<i64>,
    /// Whether anyone can find the playlist (`Some(false)`: private). Only
    /// known for the user's own playlists.
    #[serde(default)]
    pub public: Option<bool>,
}

impl Playlist {
    /// Whether it holds music videos and nothing else.
    pub fn is_videos_only(&self) -> bool {
        self.num_tracks == 0 && self.num_videos > 0
    }

    /// Format duration as H:MM:SS or M:SS depending on length
    pub fn duration_display(&self) -> String {
        let hours = self.duration / 3600;
        let minutes = (self.duration % 3600) / 60;
        let seconds = self.duration % 60;
        if hours > 0 { format!("{}:{:02}:{:02}", hours, minutes, seconds) } else { format!("{}:{:02}", minutes, seconds) }
    }
}

/// Convert from tidlers PlaylistResponse type (user playlists)
impl From<tidlers::client::models::playlist::PlaylistResponse> for Playlist {
    fn from(p: tidlers::client::models::playlist::PlaylistResponse) -> Self {
        Self {
            uuid: p.uuid,
            title: p.title,
            description: Some(p.description),
            creator_name: None,
            num_tracks: p.number_of_tracks as u32,
            num_videos: p.number_of_videos as u32,
            duration: p.duration as u32,
            last_updated: Some(p.last_updated),
            // `image` only comes in rectangular sizes, so a square request
            // for it is refused (403); `squareImage` is the square cover.
            image_url: Some(tidal_cover_url(if p.square_image.is_empty() { &p.image } else { &p.square_image })),
            is_user_playlist: true,
            added_at: None,
            public: Some(p.public_playlist),
        }
    }
}

/// Convert from tidlers SearchPlaylistHit type (search results)
impl From<tidlers::client::models::search::SearchPlaylistHit> for Playlist {
    fn from(p: tidlers::client::models::search::SearchPlaylistHit) -> Self {
        // Prefer square_image over image - the image field URLs often return 403 Forbidden
        let image_id = p.square_image.or(p.image);
        Self {
            uuid: p.uuid,
            title: p.title,
            description: p.description,
            creator_name: None,
            num_tracks: p.number_of_tracks.unwrap_or(0),
            num_videos: 0,
            duration: p.duration.unwrap_or(0) as u32,
            last_updated: p.last_updated,
            image_url: image_id.as_deref().map(tidal_cover_url),
            is_user_playlist: false,
            added_at: None,
            public: None,
        }
    }
}

/// A personalized mix (e.g. "My Daily Discovery", artist mixes, track mixes)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Mix {
    /// Unique mix ID (used to fetch tracks)
    pub id: String,
    /// Mix title (e.g. "My Daily Discovery")
    pub title: String,
    /// Mix subtitle / short description
    pub subtitle: String,
    /// Mix type (e.g. "DAILY_MIX", "ARTIST_MIX", "TRACK_MIX")
    pub mix_type: String,
    /// Cover image URL (best available from mix_images)
    pub image_url: Option<String>,
    /// When TIDAL last refreshed the mix, as Unix milliseconds.
    #[serde(default)]
    pub updated_at: Option<i64>,
}

/// Convert a tidlers home-feed mix. The title falls back to "Mix", the
/// subtitle prefers the short form, and the cover is the widest image.
impl From<tidlers::client::models::home::HomeMixData> for Mix {
    fn from(m: tidlers::client::models::home::HomeMixData) -> Self {
        Self {
            title: m.title_text_info.text.unwrap_or_else(|| "Mix".to_string()),
            subtitle: m.short_subtitle_text_info.text.or(m.subtitle_text_info.text).unwrap_or_default(),
            image_url: m.mix_images.into_iter().max_by_key(|image| image.width).map(|image| image.url),
            id: m.id,
            mix_type: m.mix_type,
            updated_at: i64::try_from(m.updated).ok(),
        }
    }
}

/// Search results container
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchResults {
    /// Matching tracks
    pub tracks: Vec<Track>,
    /// Matching albums
    pub albums: Vec<Album>,
    /// Matching artists
    pub artists: Vec<Artist>,
    /// Matching playlists
    pub playlists: Vec<Playlist>,
    /// Matching music videos (each is a playable [`Track`] with `is_video`).
    /// `#[serde(default)]` keeps older cached search payloads deserializable.
    #[serde(default)]
    pub videos: Vec<Track>,
    /// How many matches TIDAL has per category — usually more than were
    /// fetched, which is what lets a category view offer "load more".
    /// Zero (the default for older cached payloads) means "unknown".
    #[serde(default)]
    pub totals: SearchTotals,
}

/// Server-side match counts per search category. See [`SearchResults::totals`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchTotals {
    /// How many tracks match.
    pub tracks: u32,
    /// How many artists match.
    pub artists: u32,
    /// How many albums match.
    pub albums: u32,
    /// How many playlists match.
    pub playlists: u32,
    /// How many music videos match.
    pub videos: u32,
}

impl SearchTotals {
    /// The count for `category`.
    pub fn get(self, category: SearchCategory) -> u32 {
        match category {
            SearchCategory::Tracks => self.tracks,
            SearchCategory::Artists => self.artists,
            SearchCategory::Albums => self.albums,
            SearchCategory::Playlists => self.playlists,
            SearchCategory::Videos => self.videos,
        }
    }

    /// The count for `category`, to be set.
    fn get_mut(&mut self, category: SearchCategory) -> &mut u32 {
        match category {
            SearchCategory::Tracks => &mut self.tracks,
            SearchCategory::Artists => &mut self.artists,
            SearchCategory::Albums => &mut self.albums,
            SearchCategory::Playlists => &mut self.playlists,
            SearchCategory::Videos => &mut self.videos,
        }
    }
}

/// A kind of search result. The search view shows either an overview of all
/// categories ("Top") or the full, pageable list of one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SearchCategory {
    /// Audio tracks.
    Tracks,
    /// Artists.
    Artists,
    /// Albums.
    Albums,
    /// Playlists.
    Playlists,
    /// Music videos, each a playable [`Track`] with `is_video` set.
    Videos,
}

impl SearchCategory {
    /// Display order for both the category chips and the Top overview sections.
    pub const ALL: [Self; 5] = [Self::Tracks, Self::Artists, Self::Albums, Self::Playlists, Self::Videos];

    /// How many of this category's results the Top overview shows.
    pub fn preview_len(self) -> usize {
        match self {
            Self::Tracks | Self::Videos => 5,
            Self::Artists | Self::Albums | Self::Playlists => 3,
        }
    }
}

/// A single flattened row of the **search** view, rendered through the virtual
/// `List` widget so long category lists only materialise visible rows (and
/// load their covers lazily). Items are indices into the matching
/// [`SearchResults`] vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchRow {
    /// A Top-overview section heading; clicking it opens that category.
    SectionHeader(SearchCategory),
    /// The `usize`-th result of a category.
    Item(SearchCategory, usize),
    /// "Load more" at the end of a category list TIDAL has more results for.
    LoadMore(SearchCategory),
}

// ── Playback source ──────────────────────────────────────────────────

/// The TIDAL container that started a playback session.
///
/// Maps directly onto TIDAL's `sourceType` enum in playback_session
/// events.  Threaded from the view that initiated playback (album detail,
/// playlist detail, mix detail, etc.) into `play_reporter` so plays
/// surface in Recently Played and credit the right container in the
/// TIDAL recommendations engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackSourceKind {
    /// An album's page. Reported as `ALBUM`.
    Album,
    /// A playlist's page. Reported as `PLAYLIST`.
    Playlist,
    /// A mix, or a track's radio once the id of the mix behind it is known.
    /// Reported as `MIX`.
    Mix,
    /// An artist's top tracks. Reported as `ARTIST`.
    Artist,
    /// Track-seeded radio (TIDAL's "Radio" feature: pick a track, get a
    /// generated station of similar tracks).  Emits `TRACK_RADIO` as the
    /// `sourceType`; consistent with TIDAL's `ARTIST_RADIO` pattern.
    /// **Probe**: this string is inferred, not confirmed from a captured
    /// official-client play.  If TIDAL ignores it, plays fall back to
    /// the same not-in-Recently-Played behaviour as `Track`.
    TrackRadio,
    /// Catch-all for ad-hoc / local-only contexts (favorites list,
    /// history view, single-track plays).  Reports as `TRACK` to TIDAL,
    /// which counts toward 'Most Listened' aggregates but doesn't
    /// surface in Recently Played.
    Track,
}

impl PlaybackSourceKind {
    /// String the TIDAL Event Producer expects for `sourceType`.
    pub fn as_tidal_str(&self) -> &'static str {
        match self {
            Self::Album => "ALBUM",
            Self::Playlist => "PLAYLIST",
            Self::Mix => "MIX",
            Self::Artist => "ARTIST",
            Self::TrackRadio => "TRACK_RADIO",
            Self::Track => "TRACK",
        }
    }

    /// The name this kind is kept under with a play in the database, or
    /// `None` for [`Track`](Self::Track), which is no container and is not
    /// kept.
    ///
    /// These are the database's own names, not TIDAL's
    /// ([`as_tidal_str`](Self::as_tidal_str)): what is on disk must still
    /// read after TIDAL's wording, or what is known of it, changes.
    pub fn log_name(&self) -> Option<&'static str> {
        match self {
            Self::Album => Some("album"),
            Self::Playlist => Some("playlist"),
            Self::Mix => Some("mix"),
            Self::Artist => Some("artist"),
            Self::TrackRadio => Some("track_radio"),
            Self::Track => None,
        }
    }

    /// The kind kept in the database under `name` ([`log_name`](Self::log_name)).
    /// `None` for a name this version does not know.
    pub fn from_log_name(name: &str) -> Option<Self> {
        [Self::Album, Self::Playlist, Self::Mix, Self::Artist, Self::TrackRadio]
            .into_iter()
            .find(|kind| kind.log_name() == Some(name))
    }
}

/// Resolved source for a playback session: the kind of container, its
/// TIDAL id, and a human-readable name for UI display.
#[derive(Debug, Clone)]
pub struct PlaybackSource {
    /// What kind of container the queue was started from.
    pub kind: PlaybackSourceKind,
    /// TIDAL id appropriate to `kind`.  For `Track` contexts this is
    /// typically the track id itself — the play still attributes
    /// somewhere, just not as a container play.
    pub id: String,
    /// Human-readable name shown in the now-playing bar (album title,
    /// playlist name, mix title, etc.).
    pub display_name: String,
}

impl PlaybackSource {
    /// Convenience constructor for an album-rooted session.
    pub fn album(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self { kind: PlaybackSourceKind::Album, id: id.into(), display_name: name.into() }
    }
    /// A session started from a playlist, named by its UUID.
    pub fn playlist(uuid: impl Into<String>, name: impl Into<String>) -> Self {
        Self { kind: PlaybackSourceKind::Playlist, id: uuid.into(), display_name: name.into() }
    }
    /// A session started from a mix, named by its id.
    pub fn mix(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self { kind: PlaybackSourceKind::Mix, id: id.into(), display_name: name.into() }
    }
    /// A session started from an artist's top tracks.
    pub fn artist(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self { kind: PlaybackSourceKind::Artist, id: id.into(), display_name: name.into() }
    }
    /// Track-seeded radio station: pick a track, TIDAL generates a
    /// station of similar tracks.  Tries `sourceType=TRACK_RADIO` — see
    /// [`PlaybackSourceKind::TrackRadio`] for the probe caveat.
    pub fn track_radio(seed_track_id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self { kind: PlaybackSourceKind::TrackRadio, id: seed_track_id.into(), display_name: display_name.into() }
    }

    /// Catch-all fallback: a play without a real container context
    /// (e.g. from the favorites list, the history view, or a single
    /// MPRIS OpenUri).  TIDAL won't surface these in Recently Played.
    pub fn track(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self { kind: PlaybackSourceKind::Track, id: id.into(), display_name: display_name.into() }
    }

    /// Ad-hoc playback context with only a display label — used for
    /// the favorites list, the history view, etc., where there is no
    /// real TIDAL container.  The source id is left empty; `open_play_session`
    /// substitutes the per-listen track id when sending the play_log
    /// event, so attribution still credits the right track.
    pub fn ad_hoc(display_name: impl Into<String>) -> Self {
        Self { kind: PlaybackSourceKind::Track, id: String::new(), display_name: display_name.into() }
    }
}

impl SearchResults {
    /// Check if the search returned any results
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
            && self.albums.is_empty()
            && self.artists.is_empty()
            && self.playlists.is_empty()
            && self.videos.is_empty()
    }

    /// Total number of results across all categories
    pub fn total_count(&self) -> usize {
        self.tracks.len() + self.albums.len() + self.artists.len() + self.playlists.len() + self.videos.len()
    }

    /// Number of loaded results in `category`.
    pub fn len(&self, category: SearchCategory) -> usize {
        match category {
            SearchCategory::Tracks => self.tracks.len(),
            SearchCategory::Artists => self.artists.len(),
            SearchCategory::Albums => self.albums.len(),
            SearchCategory::Playlists => self.playlists.len(),
            SearchCategory::Videos => self.videos.len(),
        }
    }

    /// Whether TIDAL reported more matches in `category` than are loaded.
    pub fn has_more(&self, category: SearchCategory) -> bool {
        self.totals.get(category) as usize > self.len(category)
    }

    /// Append the next page of `category` (fetched with an offset equal to the
    /// current [`len`](Self::len)) and adopt its fresh total. An empty page
    /// means TIDAL has nothing past this point whatever its total claims, so
    /// the total is clamped and "load more" stops being offered.
    pub fn append_page(&mut self, category: SearchCategory, page: SearchResults) {
        let SearchResults { tracks, albums, artists, playlists, videos, totals } = page;
        let page_total = totals.get(category);
        let added = match category {
            SearchCategory::Tracks => extend_count(&mut self.tracks, tracks),
            SearchCategory::Artists => extend_count(&mut self.artists, artists),
            SearchCategory::Albums => extend_count(&mut self.albums, albums),
            SearchCategory::Playlists => extend_count(&mut self.playlists, playlists),
            SearchCategory::Videos => extend_count(&mut self.videos, videos),
        };
        let len = self.len(category) as u32;
        *self.totals.get_mut(category) = if added == 0 { len } else { page_total.max(len) };
    }

    /// Flatten the results into list rows: with no `category`, the Top
    /// overview (a header plus a short preview per non-empty category);
    /// otherwise every loaded result of that category, then "load more" if
    /// TIDAL has further matches.
    pub fn rows(&self, category: Option<SearchCategory>) -> Vec<SearchRow> {
        match category {
            None => SearchCategory::ALL
                .into_iter()
                .filter(|&c| self.len(c) > 0)
                .flat_map(|c| {
                    let preview = (0..self.len(c).min(c.preview_len())).map(move |i| SearchRow::Item(c, i));
                    std::iter::once(SearchRow::SectionHeader(c)).chain(preview)
                })
                .collect(),
            Some(c) => (0..self.len(c))
                .map(|i| SearchRow::Item(c, i))
                .chain(self.has_more(c).then_some(SearchRow::LoadMore(c)))
                .collect(),
        }
    }
}

/// Extend `into` with `items`, returning how many were added.
fn extend_count<T>(into: &mut Vec<T>, items: Vec<T>) -> usize {
    let added = items.len();
    into.extend(items);
    added
}

/// A single activity from the TIDAL Feed (new releases from followed artists).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedActivity {
    /// The feed item (album release or history mix).
    pub item: FeedItem,
    /// ISO 8601 timestamp when the activity occurred.
    pub occurred_at: String,
    /// Whether the user has already seen this activity.
    pub seen: bool,
}

/// The content of a feed activity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FeedItem {
    /// A new album or single released by a followed artist.
    AlbumRelease(Album),
    /// A monthly listening history mix.
    HistoryMix {
        /// The mix's id.
        id: String,
        /// Its title, as TIDAL gives it.
        title: String,
        /// The line TIDAL gives under the title.
        subtitle: String,
        /// Its picture, if it has one.
        image_url: Option<String>,
    },
}

// ── Explore (TIDAL browse pages) ────────────────────────────────────
//
// Mirrors TIDAL's `GET /v1/pages/{path}` response: a page is a list of
// modules (sections), each holding either promo cards, links to other
// browse pages (genres/moods/decades/…), or content lists.

/// A fully parsed TIDAL browse page (e.g. "explore", a genre, a mood).
#[derive(Debug, Clone, Default)]
pub struct ExplorePage {
    /// The page's title, shown in the view's header.
    pub title: String,
    /// Its sections, in the order TIDAL lists them.
    pub sections: Vec<ExploreSection>,
}

/// One section of a browse page.
#[derive(Debug, Clone)]
pub enum ExploreSection {
    /// Top "Featured" carousel of promo cards.
    Featured {
        /// The section's heading.
        title: String,
        /// The cards, in order.
        items: Vec<ExploreCard>,
    },
    /// A cloud/grid of links to other browse pages
    /// (Genres, Moods & Activities, Decades, More).
    Links {
        /// The section's heading.
        title: String,
        /// The links, in order.
        links: Vec<PageLink>,
    },
    /// Horizontal list of albums.
    Albums {
        /// The section's heading.
        title: String,
        /// The albums, in order.
        albums: Vec<Album>,
    },
    /// Horizontal list of playlists.
    Playlists {
        /// The section's heading.
        title: String,
        /// The playlists, in order.
        playlists: Vec<Playlist>,
    },
    /// Horizontal list of artists.
    Artists {
        /// The section's heading.
        title: String,
        /// The artists, in order.
        artists: Vec<Artist>,
    },
}

/// A featured promo card: an image plus a navigation target.
#[derive(Debug, Clone)]
pub struct ExploreCard {
    /// The card's headline.
    pub title: String,
    /// A second line under the headline, if TIDAL gave one.
    pub subtitle: Option<String>,
    /// The card's picture, if it has one.
    pub image_url: Option<String>,
    /// Where the card leads when pressed.
    pub target: ExploreTarget,
}

/// Where an explore card or link points when activated.
#[derive(Debug, Clone)]
pub enum ExploreTarget {
    /// An album, by its id.
    Album(String),
    /// A playlist, by its UUID.
    Playlist(String),
    /// An artist, by their id.
    Artist(String),
    /// A mix, by its id.
    Mix(String),
    /// Another browse page to load recursively (`/v1/pages/{path}`).
    Page(String),
    /// Nothing actionable (unknown/unsupported target type).
    None,
}

/// A text link to another browse page (genre, mood, decade, …).
#[derive(Debug, Clone)]
pub struct PageLink {
    /// The link's label.
    pub text: String,
    /// TIDAL page path to load, e.g. `"genre_hip_hop"` or a full
    /// `apiPath` the client normalises before requesting.
    pub path: String,
}

/// A single flattened row of the Explore page, suitable for rendering
/// through the virtual `List` widget (only visible rows materialise,
/// keeping scrolling smooth on long browse pages).
#[derive(Debug, Clone)]
pub enum ExploreRow {
    /// A section heading ("Featured", "Genres", …).
    SectionHeader(String),
    /// A featured promo card.
    Featured(ExploreCard),
    /// A page link (genre/mood/decade/more).
    Link(PageLink),
    /// An album entry.
    Album(Album),
    /// A playlist entry.
    Playlist(Playlist),
    /// An artist entry.
    Artist(Artist),
}

/// A single flattened row of the **artist-detail** view, rendered through the
/// virtual `List` widget so only the rows visible in the viewport materialise
/// (their covers then load lazily via `HandleCache::get_or_request`).
#[derive(Debug, Clone)]
pub enum ArtistRow {
    /// Hero block: picture, roles, popularity, and bio.
    Info(Box<Artist>),
    /// A section heading ("Top Tracks", "Videos", "Discography").
    SectionHeader(String),
    /// A top-track row, addressed by index into `selected_artist_top_tracks`.
    TopTrack(usize),
    /// A music-video row, addressed by index into `selected_artist_videos`.
    Video(usize),
    /// A discography album card.
    Album(Box<Album>),
}

/// A single flattened row of the **feed** view, rendered through the virtual
/// `List` widget so only visible rows materialise and covers load lazily.
#[derive(Debug, Clone)]
pub enum FeedRow {
    /// A time-period heading ("New", "Last week", …).
    SectionHeader(String),
    /// A feed activity (new album release or history mix).
    Activity(Box<FeedActivity>),
}

/// A single flattened row of the **track-detail** view, rendered through the
/// virtual `List` widget so only visible rows materialise and covers load
/// lazily.
#[derive(Debug, Clone)]
pub enum TrackDetailRow {
    /// The track info header: cover, title, clickable artist/album, metadata.
    Header(Box<Track>),
    /// A recommendation-section heading.
    SectionHeader(String),
    /// A "loading recommendations" placeholder shown under a header while a
    /// section's data is still in flight.
    Loading,
    /// A "More Albums by {Artist}" card (artist name omitted — it's redundant).
    ArtistAlbum(Box<Album>),
    /// A "Related Albums" card (includes artist name — different artists).
    RelatedAlbum(Box<Album>),
    /// A "Related Artists" card (picture + name).
    RelatedArtist(Box<Artist>),
}

impl ExplorePage {
    /// Flatten the page's sections into a single ordered list of rows
    /// (section header followed by its items), for the virtual `List`.
    pub fn into_rows(&self) -> Vec<ExploreRow> {
        let mut rows = Vec::new();
        for section in &self.sections {
            match section {
                ExploreSection::Featured { title, items } => {
                    if !title.is_empty() {
                        rows.push(ExploreRow::SectionHeader(title.clone()));
                    }
                    rows.extend(items.iter().cloned().map(ExploreRow::Featured));
                }
                ExploreSection::Links { title, links } => {
                    if !title.is_empty() {
                        rows.push(ExploreRow::SectionHeader(title.clone()));
                    }
                    rows.extend(links.iter().cloned().map(ExploreRow::Link));
                }
                ExploreSection::Albums { title, albums } => {
                    if !title.is_empty() {
                        rows.push(ExploreRow::SectionHeader(title.clone()));
                    }
                    rows.extend(albums.iter().cloned().map(ExploreRow::Album));
                }
                ExploreSection::Playlists { title, playlists } => {
                    if !title.is_empty() {
                        rows.push(ExploreRow::SectionHeader(title.clone()));
                    }
                    rows.extend(playlists.iter().cloned().map(ExploreRow::Playlist));
                }
                ExploreSection::Artists { title, artists } => {
                    if !title.is_empty() {
                        rows.push(ExploreRow::SectionHeader(title.clone()));
                    }
                    rows.extend(artists.iter().cloned().map(ExploreRow::Artist));
                }
            }
        }
        rows
    }
}

// ── Lyrics ────────────────────────────────────────────────────────────────────────

/// A single time-stamped lyric line parsed from an LRC subtitle string.
///
/// Time offsets are stored in milliseconds; the timestamp is the moment
/// the line should *start* being highlighted during playback.  The end
/// time is implicit (the start of the next line, or end of track).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LrcLine {
    /// Start time in milliseconds from the beginning of the track.
    pub time_ms: u64,
    /// Lyric text for this line (already trimmed of the timestamp prefix).
    pub text: String,
}

/// Lyrics for a single track, as returned by TIDAL.
///
/// TIDAL serves two parallel representations: a flat `plain_text` for
/// non-synced display and an `lrc_lines` vector parsed from the
/// timestamped `subtitles` field.  Either may be empty depending on the
/// provider's data — instrumental tracks tend to have neither; older
/// catalog entries often have plain text but no LRC sync.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackLyrics {
    /// Provider attribution string (e.g. "MusixMatch", "TIDAL").
    pub provider: Option<String>,
    /// Plain-text lyrics with original line breaks preserved.
    pub plain_text: Option<String>,
    /// Time-synced lines parsed from the LRC subtitles, sorted by
    /// `time_ms` ascending.  Empty when TIDAL has no synced data.
    pub lrc_lines: Vec<LrcLine>,
    /// True for languages that render right-to-left (Arabic, Hebrew,
    /// Farsi).  UI should mirror text alignment accordingly.
    pub is_right_to_left: bool,
}

/// Convert tidlers lyrics without conflating absent plain text with absent lyrics.
/// Timed subtitles remain useful on their own; nonempty plain text keeps its
/// original whitespace and line breaks.
impl From<tidlers::client::models::track::LyricsResponse> for TrackLyrics {
    fn from(lyrics: tidlers::client::models::track::LyricsResponse) -> Self {
        Self {
            provider: lyrics.lyrics_provider,
            plain_text: lyrics.lyrics.filter(|text| !text.trim().is_empty()),
            lrc_lines: lyrics.subtitles.as_deref().map(parse_lrc).unwrap_or_default(),
            is_right_to_left: lyrics.right_to_left,
        }
    }
}

impl TrackLyrics {
    /// True when TIDAL returned neither plain nor synced lyrics.
    pub fn is_empty(&self) -> bool {
        self.plain_text.as_deref().is_none_or(str::is_empty) && self.lrc_lines.is_empty()
    }

    /// True when time-synced (LRC) lyrics are available for karaoke-style
    /// playback highlighting.
    pub fn is_synced(&self) -> bool {
        !self.lrc_lines.is_empty()
    }

    /// Find the index of the line that should be highlighted at the given
    /// playback position (in seconds).
    ///
    /// Returns the last line whose `time_ms` is `<= position_ms`.  Returns
    /// `None` before the first line starts (i.e. during the intro before
    /// the first lyric), and the index of the last line for any position
    /// past the final timestamp.  O(log n) — cheap to call every tick.
    pub fn line_index_at(&self, position_seconds: f64) -> Option<usize> {
        if self.lrc_lines.is_empty() || position_seconds < 0.0 {
            return None;
        }
        let position_ms = (position_seconds * 1000.0) as u64;
        // partition_point returns the count of elements that are <= predicate;
        // since lines are sorted by time_ms ascending and we want the *last*
        // line that has started, that count minus one is our index.
        let count = self.lrc_lines.partition_point(|line| line.time_ms <= position_ms);
        if count == 0 { None } else { Some(count - 1) }
    }
}

/// Parse a TIDAL `subtitles` LRC-format string into time-synced lines.
///
/// Standard LRC syntax: `[mm:ss.xx]lyric text` per line, where the
/// fractional second separator may be `.` or `:` and may have 1–3
/// digits.  A single line may carry multiple timestamps for repeated
/// choruses (`[01:02.34][02:18.56]Same hook`); we expand those into
/// independent `LrcLine` entries.
///
/// Metadata tags (`[ti:Title]`, `[ar:Artist]`, `[al:Album]`, `[by:...]`,
/// `[length:...]`, `[offset:...]`) are skipped — the offset tag would
/// be useful but TIDAL doesn't appear to use it.  Empty lines and lines
/// with no timestamp are skipped.
///
/// Result is sorted by `time_ms` ascending, so consumers can rely on
/// monotonic ordering for binary-search lookups.
pub fn parse_lrc(subtitles: &str) -> Vec<LrcLine> {
    let mut out: Vec<LrcLine> = Vec::new();

    for raw_line in subtitles.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }

        // Collect every leading [..] tag, then whatever text follows.
        let mut rest = line;
        let mut timestamps: Vec<u64> = Vec::new();
        loop {
            let trimmed = rest.trim_start();
            if !trimmed.starts_with('[') {
                rest = trimmed;
                break;
            }
            let Some(close) = trimmed.find(']') else {
                rest = trimmed;
                break;
            };
            let tag = &trimmed[1..close];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
            }
            // Tags that aren't timestamps (metadata like `ti:Title`) are
            // silently discarded; we still consume them to keep the
            // remaining text clean.
            rest = &trimmed[close + 1..];
        }

        if timestamps.is_empty() {
            continue;
        }
        let text = rest.trim().to_string();
        for ms in timestamps {
            out.push(LrcLine { time_ms: ms, text: text.clone() });
        }
    }

    out.sort_by_key(|line| line.time_ms);
    out
}

/// Convert a single LRC timestamp body (the part inside `[...]`) to
/// milliseconds.  Returns `None` for non-timestamp tags like
/// `ti:Title` so callers can treat them as metadata.
///
/// Accepted shapes: `mm:ss`, `mm:ss.xx`, `mm:ss.xxx`, `mm:ss:xx`.
/// Hour-prefixed timestamps (`hh:mm:ss.xx`) are rare in practice and
/// not currently supported — the format ambiguity (vs `mm:ss:xx`)
/// would need a smarter parser if TIDAL ever ships them.
fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    // Must start with at least one digit then ':'.
    let (mm_str, after_mm) = tag.split_once(':')?;
    let mm: u64 = mm_str.parse().ok()?;

    // Seconds may be followed by `.frac` or `:frac` or nothing.
    let (ss_str, frac_str) = match after_mm.split_once(['.', ':']) {
        Some((s, f)) => (s, Some(f)),
        None => (after_mm, None),
    };
    let ss: u64 = ss_str.parse().ok()?;
    let frac_ms: u64 = match frac_str {
        Some(f) if !f.is_empty() => {
            // Normalise to 3 digits: '5' -> 500ms, '50' -> 500ms,
            // '500' -> 500ms, '5000' -> truncated to '500' → 500ms.
            let digits: String = f.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                0
            } else {
                let padded = format!("{digits:0<3}");
                padded[..3].parse().ok()?
            }
        }
        _ => 0,
    };

    // Checked arithmetic: a pathological minute/second field (e.g. a long
    // all-digit run from garbage or fuzzed lyrics) parses as a valid u64 but
    // overflows when scaled to milliseconds. An overflowing value isn't a real
    // timestamp, so treat it as invalid (`None`) — the caller skips the line,
    // matching the other `?` parse failures above. (Found by `fuzz_lrc_parse`.)
    let ms = mm.checked_mul(60_000)?.checked_add(ss.checked_mul(1_000)?)?.checked_add(frac_ms)?;
    Some(ms)
}

// ── Credits ───────────────────────────────────────────────────────────────────────

/// A single credited person on a track, as returned by TIDAL's credits
/// endpoint.
///
/// Contributors carry real TIDAL **artist** ids (the same id space as
/// `/v1/artists/{id}`), so the credits view can link straight through to an
/// artist page.  The id is optional because TIDAL occasionally returns
/// name-only entries for people who have no catalog presence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditContributor {
    /// Display name ("Jimmy Page").
    pub name: String,
    /// TIDAL artist id, when the contributor has an artist page.
    pub id: Option<String>,
}

/// One credit role and everyone credited under it.
///
/// TIDAL groups by role, so a person appearing as both "Writer" and
/// "Guitar" shows up in two [`CreditRole`] entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditRole {
    /// Role name as TIDAL spells it ("Producer", "Mastering Engineer", …).
    pub role: String,
    /// People credited under this role, in TIDAL's order.
    pub contributors: Vec<CreditContributor>,
}

/// Everything the credits view shows for a track: the per-role contributor
/// list plus the handful of catalog fields (label, release date, ISRC, BPM)
/// that live on the track object rather than in the credits payload.
///
/// All fields are optional — TIDAL's coverage varies a lot by release, and a
/// track with no credits at all is a normal (not error) outcome, mirroring how
/// [`TrackLyrics`] treats "no lyrics".
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackCredits {
    /// Credit roles in TIDAL's order (producer first, then instruments…).
    #[serde(default)]
    pub roles: Vec<CreditRole>,
    /// Copyright / label line ("℗ 2013 Atlantic Records").
    #[serde(default)]
    pub copyright: Option<String>,
    /// Release date as `YYYY-MM-DD`, derived from the track's stream start
    /// date (TIDAL's own credits panel shows the same value).
    #[serde(default)]
    pub released: Option<String>,
    /// International Standard Recording Code.
    #[serde(default)]
    pub isrc: Option<String>,
    /// Beats per minute, when TIDAL has analysed the track.
    #[serde(default)]
    pub bpm: Option<u32>,
}

impl TrackCredits {
    /// True when TIDAL returned nothing worth rendering — no roles and none
    /// of the catalog extras.  The view shows its empty state in that case.
    pub fn is_empty(&self) -> bool {
        self.roles.is_empty() && self.copyright.is_none() && self.released.is_none() && self.isrc.is_none() && self.bpm.is_none()
    }
}

// ── Stream quality ────────────────────────────────────────────────────────────────

/// What TIDAL *actually served* for a stream, as reported by
/// `playbackinfopostpaywall` — which is not necessarily what we asked for.
///
/// Two independent things decide it, and asking for a tier past either one is
/// answered with a lower tier rather than an error:
///
/// * What the OAuth client we authenticate as is granted. That ceiling is
///   fixed at login, not by the subscription — see
///   [`client_identity`](crate::tidal::client_identity).
/// * Whether the recording exists in that tier at all. Most of the catalogue
///   tops out at 16-bit/44.1 kHz.
///
/// Nothing else in the API answers the question honestly. The catalogue
/// advertises capability (`mediaMetadata.tags` carries `HIRES_LOSSLESS` on
/// plenty of tracks), and the subscription endpoint reports a stale MQA-era
/// `highestSoundQuality`. So the playback response is the source of truth, and
/// it is what the now-playing bar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamQuality {
    /// TIDAL's own label for the served stream: `LOSSLESS`,
    /// `HI_RES_LOSSLESS`, `HIGH`, `LOW`.
    pub quality: String,
    /// Sample rate in Hz, when the response carried one.
    pub sample_rate: Option<u32>,
    /// Bit depth, when the response carried one.
    pub bit_depth: Option<u32>,
}

impl StreamQuality {
    /// First badge line — the tier in title case, so it sits quietly next to
    /// the meter instead of shouting TIDAL's wire constant.
    ///
    /// The two known hi-res spellings are given explicitly to match the wording
    /// of the Settings dropdown (`Hi-Res Lossless`), since the point of the
    /// badge is to be comparable with what was asked for. Anything
    /// unrecognised is title-cased word by word.
    pub fn tier(&self) -> String {
        match self.quality.as_str() {
            "HI_RES_LOSSLESS" => "Hi-Res Lossless".to_string(),
            "HI_RES" => "Hi-Res".to_string(),
            other => other.split('_').map(Self::title_word).collect::<Vec<_>>().join(" "),
        }
    }

    /// `LOSSLESS` → `Lossless`.
    fn title_word(word: &str) -> String {
        let mut chars = word.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
            None => String::new(),
        }
    }

    /// Second badge line — `16-bit 44.1 kHz`. `None` when the response carried
    /// neither number, in which case the badge is just the tier.
    ///
    /// The rate is rendered in kHz with one decimal only when it needs it, so
    /// 44100 reads "44.1 kHz" and 96000 reads "96 kHz".
    pub fn spec(&self) -> Option<String> {
        match (self.bit_depth, self.sample_rate) {
            (Some(bits), Some(rate)) => Some(format!("{}-bit {}", bits, Self::khz(rate))),
            (None, Some(rate)) => Some(Self::khz(rate)),
            (Some(bits), None) => Some(format!("{bits}-bit")),
            (None, None) => None,
        }
    }

    /// `44100` → `"44.1 kHz"`, `96000` → `"96 kHz"`.
    fn khz(rate: u32) -> String {
        if rate.is_multiple_of(1000) { format!("{} kHz", rate / 1000) } else { format!("{:.1} kHz", rate as f32 / 1000.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Home-feed mix conversion ──────────────────────────────────────

    /// A tidlers home-feed mix with the given texts and image widths.
    fn home_mix(
        title: Option<&str>,
        short_subtitle: Option<&str>,
        subtitle: Option<&str>,
        widths: &[u32],
    ) -> tidlers::client::models::home::HomeMixData {
        let images: Vec<_> = widths
            .iter()
            .map(
                |w| serde_json::json!({"size": "S", "url": format!("https://images.tidal.com/{w}.jpg"), "width": w, "height": w}),
            )
            .collect();
        serde_json::from_value(serde_json::json!({
            "type": "DAILY_MIX", "countryCode": "US", "updated": 1_791_880_510_041_u64, "id": "mix-123", "isStableId": true,
            "artifactIdType": "trackGroupId", "mixImages": images, "sortType": "POPULARITY", "detailMixImages": [],
            "titleTextInfo": {"text": title, "color": null},
            "subtitleTextInfo": {"text": subtitle, "color": null},
            "shortSubtitleTextInfo": {"text": short_subtitle, "color": null},
            "description": {"text": null, "color": null}, "contentBehavior": "UNRESTRICTED"
        }))
        .expect("home mix fixture should deserialize")
    }

    #[test]
    fn a_search_track_from_an_album_without_artwork_has_no_cover() {
        let hit = |cover: serde_json::Value| -> tidlers::client::models::search::SearchTrackHit {
            serde_json::from_value(serde_json::json!({
                "artifactType": "CatalogueSuggestionsTrackDto", "id": 95459236, "editable": false,
                "title": "Beving: Hanging D",
                "album": {"id": 95459227, "title": "Conatus", "version": null, "cover": cover,
                          "vibrantColor": null, "videoCover": null, "releaseDate": "2018-09-28", "upload": false},
                "artists": [{"id": 8550992, "name": "Cello Octet Amsterdam", "handle": null, "picture": null,
                              "userId": null, "type": "MAIN"}],
                "version": null, "duration": 321, "popularity": 52, "doublePopularity": 0.52,
                "explicit": false, "replayGain": -9.1
            }))
            .expect("search track fixture should deserialize")
        };
        let track = Track::from(hit(serde_json::Value::Null));
        assert_eq!(track.album_name.as_deref(), Some("Conatus"));
        assert_eq!(track.cover_url, None);
        let track = Track::from(hit(serde_json::json!("9a83b806-f311-4bbf-8763-d8f68c0277f5")));
        assert_eq!(
            track.cover_url.as_deref(),
            Some("https://resources.tidal.com/images/9a83b806/f311/4bbf/8763/d8f68c0277f5/320x320.jpg")
        );
    }

    #[test]
    fn home_mix_converts_with_the_widest_image() {
        let mix = Mix::from(home_mix(Some("My Daily Discovery"), Some("Updated daily"), Some("Long"), &[160, 640, 320]));
        assert_eq!(mix.id, "mix-123");
        assert_eq!(mix.mix_type, "DAILY_MIX");
        assert_eq!(mix.title, "My Daily Discovery");
        assert_eq!(mix.subtitle, "Updated daily");
        assert_eq!(mix.image_url.as_deref(), Some("https://images.tidal.com/640.jpg"));
        assert_eq!(mix.updated_at, Some(1_791_880_510_041));
    }

    #[test]
    fn home_mix_text_fallbacks() {
        assert_eq!(Mix::from(home_mix(None, None, None, &[])).title, "Mix");
        assert_eq!(Mix::from(home_mix(None, None, Some("Fallback subtitle"), &[])).subtitle, "Fallback subtitle");
        assert_eq!(Mix::from(home_mix(None, None, None, &[])).subtitle, "");
        assert!(Mix::from(home_mix(None, None, None, &[])).image_url.is_none());
    }

    #[test]
    fn stream_quality_label() {
        let lossless = StreamQuality { quality: "LOSSLESS".into(), sample_rate: Some(44100), bit_depth: Some(16) };
        assert_eq!(lossless.tier(), "Lossless");
        assert_eq!(lossless.spec().as_deref(), Some("16-bit 44.1 kHz"));

        // Matches the Settings dropdown's wording, not the wire constant.
        let hires = StreamQuality { quality: "HI_RES_LOSSLESS".into(), sample_rate: Some(96000), bit_depth: Some(24) };
        assert_eq!(hires.tier(), "Hi-Res Lossless");
        assert_eq!(hires.spec().as_deref(), Some("24-bit 96 kHz"));

        // Anything unrecognised still renders readably.
        let unknown = StreamQuality { quality: "SOME_NEW_TIER".into(), sample_rate: None, bit_depth: None };
        assert_eq!(unknown.tier(), "Some New Tier");

        // Partial data still renders something useful.
        let bare = StreamQuality { quality: "HIGH".into(), sample_rate: None, bit_depth: None };
        assert_eq!(bare.tier(), "High");
        assert_eq!(bare.spec(), None);
        let rate_only = StreamQuality { quality: "LOSSLESS".into(), sample_rate: Some(88200), bit_depth: None };
        assert_eq!(rate_only.spec().as_deref(), Some("88.2 kHz"));
    }

    #[test]
    fn track_credits_empty_and_roundtrip() {
        // Default is "nothing to show".
        assert!(TrackCredits::default().is_empty());

        // Any single populated field flips it.
        let only_isrc = TrackCredits { isrc: Some("USAT21300896".into()), ..Default::default() };
        assert!(!only_isrc.is_empty());

        let credits = TrackCredits {
            roles: vec![CreditRole {
                role: "Producer".into(),
                contributors: vec![CreditContributor { name: "Jimmy Page".into(), id: Some("3544300".into()) }],
            }],
            copyright: Some("℗ 2013 Atlantic Records".into()),
            released: Some("2014-10-27".into()),
            isrc: Some("USAT21300896".into()),
            bpm: Some(143),
        };
        assert!(!credits.is_empty());

        let json = serde_json::to_string(&credits).expect("serialize");
        let back: TrackCredits = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.roles.len(), 1);
        assert_eq!(back.roles[0].role, "Producer");
        assert_eq!(back.roles[0].contributors[0].id.as_deref(), Some("3544300"));
        assert_eq!(back.bpm, Some(143));

        // Older/partial cached payloads still deserialize — every field is
        // `#[serde(default)]`.
        let partial: TrackCredits = serde_json::from_str("{}").expect("deserialize partial");
        assert!(partial.is_empty());
    }

    #[test]
    fn search_results_videos_roundtrip_and_serde_default() {
        // Videos round-trip through the cache serialization.
        let mut r = SearchResults::default();
        r.videos.push(Track { id: "42".into(), title: "A Music Video".into(), is_video: true, ..Default::default() });
        let json = serde_json::to_string(&r).expect("serialize");
        let back: SearchResults = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.videos.len(), 1);
        assert!(back.videos[0].is_video);
        assert!(!back.is_empty());

        // Older cached payloads (pre-videos) must still deserialize — the
        // `#[serde(default)]` fills an empty Vec rather than failing the read.
        let old = r#"{"tracks":[],"albums":[],"artists":[],"playlists":[]}"#;
        let parsed: SearchResults = serde_json::from_str(old).expect("deserialize legacy");
        assert!(parsed.videos.is_empty());
        assert!(parsed.is_empty());
    }

    #[test]
    fn test_track_duration_display() {
        let track = Track { duration: 185, ..Default::default() };
        assert_eq!(track.duration_display(), "3:05");

        let track2 = Track { duration: 60, ..Default::default() };
        assert_eq!(track2.duration_display(), "1:00");
    }

    #[test]
    fn a_grid_shows_covers_and_whole_video_stills() {
        let cover = "https://resources.tidal.com/images/aa/bb/320x320.jpg";
        let track = Track { cover_url: Some(cover.into()), ..Default::default() };
        assert_eq!(track.grid_art_url().as_deref(), Some(cover));
        // A video's square still may be letterboxed; its 16:9 one never is.
        let video = Track { is_video: true, ..track.clone() };
        assert_eq!(video.grid_art_url().as_deref(), Some("https://resources.tidal.com/images/aa/bb/640x360.jpg"));
        assert_eq!(Track { cover_url: None, ..video.clone() }.grid_art_url(), None);
        // Only TIDAL CDN images are resized.
        let elsewhere = Track { cover_url: Some("https://example.com/a/320x320.jpg".into()), ..video };
        assert_eq!(elsewhere.grid_art_url().as_deref(), Some("https://example.com/a/320x320.jpg"));
    }

    #[test]
    fn only_a_playlist_of_nothing_but_videos_is_videos_only() {
        let playlist = |num_tracks, num_videos| Playlist { num_tracks, num_videos, ..Default::default() };
        assert!(playlist(0, 3).is_videos_only());
        assert!(!playlist(2, 3).is_videos_only());
        assert!(!playlist(2, 0).is_videos_only());
        assert!(!playlist(0, 0).is_videos_only());
    }

    #[test]
    fn test_playlist_duration_display() {
        let playlist = Playlist {
            duration: 3665, // 1 hour, 1 minute, 5 seconds
            ..Default::default()
        };
        assert_eq!(playlist.duration_display(), "1:01:05");

        let playlist2 = Playlist {
            duration: 125, // 2 minutes, 5 seconds
            ..Default::default()
        };
        assert_eq!(playlist2.duration_display(), "2:05");
    }

    #[test]
    fn test_search_results_empty() {
        let results = SearchResults::default();
        assert!(results.is_empty());
        assert_eq!(results.total_count(), 0);
    }

    // ── Lyrics tests ───────────────────────────────────────────────────────────────────

    #[test]
    fn parse_lrc_timestamp_does_not_overflow_on_long_digit_runs() {
        // Regression (found by `fuzz_lrc_parse`): a long all-digit field parses
        // as a valid u64 but overflows when scaled to ms. Must return None
        // instead of panicking.
        assert_eq!(parse_lrc_timestamp("11111111111111111111:11"), None);
        assert_eq!(parse_lrc_timestamp("1:11111111111111111111"), None);

        // ...and parse_lrc must not panic on such a line (it's just skipped).
        assert!(parse_lrc("[11111111111111111111:11]lyric").is_empty());
    }

    #[test]
    fn parse_lrc_basic_two_digit_centiseconds() {
        let lines = parse_lrc("[00:01.23]First line\n[00:05.67]Second line");
        assert_eq!(
            lines,
            vec![LrcLine { time_ms: 1_230, text: "First line".into() }, LrcLine { time_ms: 5_670, text: "Second line".into() },]
        );
    }

    #[test]
    fn parse_lrc_accepts_three_digit_milliseconds() {
        let lines = parse_lrc("[01:30.456]Verse");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].time_ms, 90_456);
    }

    #[test]
    fn parse_lrc_accepts_one_digit_decisecond() {
        // '.5' should normalise to 500ms.
        let lines = parse_lrc("[00:02.5]Half second");
        assert_eq!(lines[0].time_ms, 2_500);
    }

    #[test]
    fn parse_lrc_accepts_colon_centisecond_separator() {
        // Some encoders use `:` instead of `.` for the fractional part.
        let lines = parse_lrc("[00:03:14]Pi-ish");
        assert_eq!(lines[0].time_ms, 3_140);
    }

    #[test]
    fn parse_lrc_accepts_seconds_with_no_fractional() {
        let lines = parse_lrc("[00:07]Whole second");
        assert_eq!(lines[0].time_ms, 7_000);
    }

    #[test]
    fn parse_lrc_expands_multi_timestamp_lines() {
        // Choruses commonly carry multiple timestamps for the same text.
        let lines = parse_lrc("[00:10.00][01:30.00][03:00.00]Chorus hook");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time_ms, 10_000);
        assert_eq!(lines[1].time_ms, 90_000);
        assert_eq!(lines[2].time_ms, 180_000);
        assert!(lines.iter().all(|l| l.text == "Chorus hook"));
    }

    #[test]
    fn parse_lrc_skips_metadata_tags_keeps_timestamped_lines() {
        let raw = "[ti:Song Title]\n[ar:Artist]\n[al:Album]\n[00:01.00]Real line\n";
        let lines = parse_lrc(raw);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Real line");
    }

    #[test]
    fn parse_lrc_skips_empty_and_untimed_lines() {
        let raw = "\n\nuntimed garbage\n[00:02.00]Kept\n\n";
        let lines = parse_lrc(raw);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Kept");
    }

    #[test]
    fn parse_lrc_sorts_output_by_time() {
        // Out-of-order input (rare but possible when multi-timestamps
        // interleave) should still produce monotonic output.
        let raw = "[01:00.00]Later\n[00:30.00]Earlier\n[00:45.00]Middle";
        let lines = parse_lrc(raw);
        let times: Vec<u64> = lines.iter().map(|l| l.time_ms).collect();
        assert_eq!(times, vec![30_000, 45_000, 60_000]);
    }

    #[test]
    fn parse_lrc_handles_carriage_returns() {
        // TIDAL occasionally serves CRLF; trim_end_matches handles it.
        let lines = parse_lrc("[00:01.00]One\r\n[00:02.00]Two\r\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "One");
        assert_eq!(lines[1].text, "Two");
    }

    #[test]
    fn parse_lrc_empty_input_yields_empty_vec() {
        assert!(parse_lrc("").is_empty());
        assert!(parse_lrc("   \n\n  ").is_empty());
    }

    #[test]
    fn lyrics_line_index_at_returns_none_before_first_line() {
        let lyrics = TrackLyrics {
            lrc_lines: vec![LrcLine { time_ms: 5_000, text: "First".into() }, LrcLine { time_ms: 10_000, text: "Second".into() }],
            ..Default::default()
        };
        assert_eq!(lyrics.line_index_at(0.0), None);
        assert_eq!(lyrics.line_index_at(4.999), None);
    }

    #[test]
    fn lyrics_line_index_at_picks_active_line() {
        let lyrics = TrackLyrics {
            lrc_lines: vec![
                LrcLine { time_ms: 5_000, text: "A".into() },
                LrcLine { time_ms: 10_000, text: "B".into() },
                LrcLine { time_ms: 15_000, text: "C".into() },
            ],
            ..Default::default()
        };
        assert_eq!(lyrics.line_index_at(5.0), Some(0));
        assert_eq!(lyrics.line_index_at(7.5), Some(0));
        assert_eq!(lyrics.line_index_at(10.0), Some(1));
        assert_eq!(lyrics.line_index_at(14.999), Some(1));
        assert_eq!(lyrics.line_index_at(15.0), Some(2));
        // Past the final timestamp: stays on the last line.
        assert_eq!(lyrics.line_index_at(99.0), Some(2));
    }

    #[test]
    fn lyrics_line_index_at_handles_empty_synced_lyrics() {
        let lyrics = TrackLyrics { plain_text: Some("Just a plain block".into()), ..Default::default() };
        assert_eq!(lyrics.line_index_at(10.0), None);
    }

    #[test]
    fn lyrics_is_empty_and_is_synced_flags() {
        let empty = TrackLyrics::default();
        assert!(empty.is_empty());
        assert!(!empty.is_synced());

        let plain_only = TrackLyrics { plain_text: Some("text".into()), ..Default::default() };
        assert!(!plain_only.is_empty());
        assert!(!plain_only.is_synced());

        let synced = TrackLyrics { lrc_lines: vec![LrcLine { time_ms: 0, text: "hi".into() }], ..Default::default() };
        assert!(!synced.is_empty());
        assert!(synced.is_synced());
    }

    // ── Cover URL helpers ─────────────────────────────────────────────────────

    #[test]
    fn cover_url_joins_uuid_segments_with_slashes() {
        assert_eq!(
            tidal_cover_url("7e58f111-5b1a-492a-aaf1-88fb55ce8a44"),
            "https://resources.tidal.com/images/7e58f111/5b1a/492a/aaf1/88fb55ce8a44/320x320.jpg"
        );
    }

    #[test]
    fn cover_url_uses_default_size() {
        // tidal_cover_url delegates to the sized variant with DEFAULT_COVER_SIZE_PX.
        let uuid = "abcd-ef01";
        assert_eq!(tidal_cover_url(uuid), tidal_cover_url_sized(uuid, DEFAULT_COVER_SIZE_PX));
    }

    #[test]
    fn cover_url_sized_embeds_requested_dimensions() {
        assert_eq!(tidal_cover_url_sized("a-b-c", 750), "https://resources.tidal.com/images/a/b/c/750x750.jpg");
    }

    #[test]
    fn cover_url_without_hyphens_is_passed_through() {
        assert_eq!(tidal_cover_url_sized("singlesegment", 80), "https://resources.tidal.com/images/singlesegment/80x80.jpg");
    }

    // ── PlaybackSourceKind ─────────────────────────────────────────────────

    #[test]
    fn playback_source_kind_tidal_strings() {
        assert_eq!(PlaybackSourceKind::Album.as_tidal_str(), "ALBUM");
        assert_eq!(PlaybackSourceKind::Playlist.as_tidal_str(), "PLAYLIST");
        assert_eq!(PlaybackSourceKind::Mix.as_tidal_str(), "MIX");
        assert_eq!(PlaybackSourceKind::Artist.as_tidal_str(), "ARTIST");
        assert_eq!(PlaybackSourceKind::TrackRadio.as_tidal_str(), "TRACK_RADIO");
        assert_eq!(PlaybackSourceKind::Track.as_tidal_str(), "TRACK");
    }

    // ── PlaybackSource constructors ──────────────────────────────────────

    #[test]
    fn playback_source_album_constructor() {
        let s = PlaybackSource::album("123", "Kind of Blue");
        assert_eq!(s.kind, PlaybackSourceKind::Album);
        assert_eq!(s.id, "123");
        assert_eq!(s.display_name, "Kind of Blue");
    }

    #[test]
    fn playback_source_playlist_constructor() {
        let s = PlaybackSource::playlist("uuid-1", "Roadtrip");
        assert_eq!(s.kind, PlaybackSourceKind::Playlist);
        assert_eq!(s.id, "uuid-1");
        assert_eq!(s.display_name, "Roadtrip");
    }

    #[test]
    fn playback_source_mix_constructor() {
        let s = PlaybackSource::mix("mix-9", "My Mix 1");
        assert_eq!(s.kind, PlaybackSourceKind::Mix);
        assert_eq!(s.id, "mix-9");
        assert_eq!(s.display_name, "My Mix 1");
    }

    #[test]
    fn playback_source_artist_constructor() {
        let s = PlaybackSource::artist("42", "Miles Davis");
        assert_eq!(s.kind, PlaybackSourceKind::Artist);
        assert_eq!(s.id, "42");
        assert_eq!(s.display_name, "Miles Davis");
    }

    #[test]
    fn playback_source_track_radio_constructor() {
        let s = PlaybackSource::track_radio("seed-7", "So What Radio");
        assert_eq!(s.kind, PlaybackSourceKind::TrackRadio);
        assert_eq!(s.id, "seed-7");
        assert_eq!(s.display_name, "So What Radio");
    }

    #[test]
    fn playback_source_track_constructor() {
        let s = PlaybackSource::track("t-1", "Blue in Green");
        assert_eq!(s.kind, PlaybackSourceKind::Track);
        assert_eq!(s.id, "t-1");
        assert_eq!(s.display_name, "Blue in Green");
    }

    #[test]
    fn playback_source_ad_hoc_has_empty_id_and_track_kind() {
        let s = PlaybackSource::ad_hoc("Favorites");
        assert_eq!(s.kind, PlaybackSourceKind::Track);
        assert!(s.id.is_empty());
        assert_eq!(s.display_name, "Favorites");
    }

    // ── SearchResults counting ────────────────────────────────────────

    #[test]
    fn search_results_count_sums_all_categories() {
        let results = SearchResults {
            tracks: vec![Track::default(), Track::default()],
            albums: vec![Album::default()],
            artists: vec![Artist::default(), Artist::default(), Artist::default()],
            playlists: vec![Playlist::default()],
            videos: vec![],
            totals: SearchTotals::default(),
        };
        assert!(!results.is_empty());
        assert_eq!(results.total_count(), 7);
    }

    fn tracks(n: usize) -> Vec<Track> {
        (0..n).map(|i| Track { id: i.to_string(), ..Default::default() }).collect()
    }

    #[test]
    fn top_rows_preview_each_non_empty_category_in_display_order() {
        let results =
            SearchResults { tracks: tracks(20), videos: tracks(2), albums: vec![Album::default(); 20], ..Default::default() };
        let rows = results.rows(None);
        use SearchCategory::*;
        let mut expected = vec![SearchRow::SectionHeader(Tracks)];
        expected.extend((0..5).map(|i| SearchRow::Item(Tracks, i)));
        expected.push(SearchRow::SectionHeader(Albums));
        expected.extend((0..3).map(|i| SearchRow::Item(Albums, i)));
        expected.push(SearchRow::SectionHeader(Videos));
        expected.extend((0..2).map(|i| SearchRow::Item(Videos, i)));
        assert_eq!(rows, expected);
    }

    #[test]
    fn category_rows_list_everything_and_offer_more_only_when_tidal_has_more() {
        let mut results = SearchResults { tracks: tracks(20), ..Default::default() };
        // Unknown total (older cache): nothing more to offer.
        assert_eq!(results.rows(Some(SearchCategory::Tracks)).len(), 20);

        results.totals.tracks = 300;
        let rows = results.rows(Some(SearchCategory::Tracks));
        assert_eq!(rows.len(), 21);
        assert_eq!(rows[19], SearchRow::Item(SearchCategory::Tracks, 19));
        assert_eq!(rows[20], SearchRow::LoadMore(SearchCategory::Tracks));
        assert!(results.rows(Some(SearchCategory::Artists)).is_empty());
    }

    #[test]
    fn appending_pages_tracks_totals_and_stops_on_an_empty_page() {
        let mut results = SearchResults {
            tracks: tracks(20),
            totals: SearchTotals { tracks: 300, ..Default::default() },
            ..Default::default()
        };
        let page =
            SearchResults { tracks: tracks(50), totals: SearchTotals { tracks: 70, ..Default::default() }, ..Default::default() };
        results.append_page(SearchCategory::Tracks, page);
        assert_eq!(results.len(SearchCategory::Tracks), 70);
        assert!(!results.has_more(SearchCategory::Tracks));

        // TIDAL's total can overstate what it will actually page through.
        results.totals.tracks = 300;
        results.append_page(SearchCategory::Tracks, SearchResults::default());
        assert_eq!(results.len(SearchCategory::Tracks), 70);
        assert!(!results.has_more(SearchCategory::Tracks));
    }

    #[test]
    fn search_results_with_only_one_category_is_not_empty() {
        let results = SearchResults { tracks: vec![Track::default()], ..Default::default() };
        assert!(!results.is_empty());
        assert_eq!(results.total_count(), 1);
    }
}

#[cfg(test)]
mod album_quality_tests {
    use super::Album;

    fn album_with(tags: &[&str]) -> Album {
        Album { quality_tags: tags.iter().map(|t| t.to_string()).collect(), ..Album::default() }
    }

    #[test]
    fn picks_the_best_advertised_tier() {
        assert_eq!(album_with(&["LOSSLESS", "HIRES_LOSSLESS"]).advertised_quality().as_deref(), Some("Hi-Res Lossless"));
        assert_eq!(album_with(&["LOSSLESS"]).advertised_quality().as_deref(), Some("Lossless"));
        assert_eq!(album_with(&["HIGH"]).advertised_quality().as_deref(), Some("High"));
    }

    #[test]
    fn advertises_nothing_when_tidal_advertises_nothing() {
        // The case that started this: `audio_quality` reads HIGH while every
        // track streams as 22 kHz HE-AAC, and the tag list is empty.
        let mut album = album_with(&[]);
        album.audio_quality = Some("HIGH".to_string());
        assert_eq!(album.advertised_quality(), None);
    }

    #[test]
    fn ignores_tags_that_name_no_tier() {
        assert_eq!(album_with(&["DOLBY_ATMOS"]).advertised_quality(), None);
    }
}
