// SPDX-License-Identifier: GPL-3.0-only

//! SVG icon data and icon-handle helpers for Maré Player.
//!
//! Centralises all inline SVG definitions and the small helper functions that
//! turn them into [`cosmic::widget::icon::Handle`] values.  Keeping these
//! separate from the layout code makes it easier to find, replace, or add
//! icons without wading through widget plumbing.

use cosmic::widget::icon;

// =============================================================================
// Radio Icon
// =============================================================================

/// Radio icon SVG for the "go to track radio" button.
///
/// A classic portable radio silhouette (antenna, speaker circle, display)
/// designed for 16×16 symbolic use. Stroke-based so it recolours with the theme.
pub const RADIO_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M2 5.5h12a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5H2A1.5 1.5 0 0 1 .5 13V7A1.5 1.5 0 0 1 2 5.5Z" stroke="#232323" stroke-width="1.2" fill="none"/>
<line x1="4" y1="5.5" x2="12" y2="1.5" stroke="#232323" stroke-width="1.2" stroke-linecap="round"/>
<circle cx="5.5" cy="10" r="2.25" stroke="#232323" stroke-width="1.1" fill="none"/>
<rect x="9.5" y="7.75" width="4" height="1.75" rx="0.5" stroke="#232323" stroke-width="0.9" fill="none"/>
<circle cx="10.25" cy="12" r="0.65" fill="#232323"/>
<circle cx="12" cy="12" r="0.65" fill="#232323"/>
<circle cx="13.75" cy="12" r="0.65" fill="#232323"/>
</svg>"##;

// =============================================================================
// Stats Icon
// =============================================================================

/// Bar chart icon SVG for the main menu's Stats row.
///
/// Three upright bars of different heights. Same stroke-based design
/// language as [`RADIO_SVG`], so it recolours with the theme.
pub const STATS_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<rect x="2" y="8.5" width="3" height="5.5" rx="0.75" stroke="#232323" stroke-width="1.2" fill="none"/>
<rect x="6.5" y="2" width="3" height="12" rx="0.75" stroke="#232323" stroke-width="1.2" fill="none"/>
<rect x="11" y="5.5" width="3" height="8.5" rx="0.75" stroke="#232323" stroke-width="1.2" fill="none"/>
</svg>"##;

// =============================================================================
// Icons of the stats' lists
// =============================================================================
//
// One for each list of the stats (`StatsList`), drawn beside its row on the
// stats view, where a cover would say whose list it is and not what it lists.
// Same stroke-based design language as [`RADIO_SVG`], so they recolour with
// the theme.

/// The most played tracks: a play triangle inside an arrow that comes round
/// again.
pub const STATS_LIST_MOST_PLAYED_SVG: &[u8] =
    br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8 2A6 6 0 1 1 2.8 5" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M10.1 0.4 8 2l2.1 1.8" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M6.7 5.5v5L11 8Z" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// The top artists: a microphone on its stand.
pub const STATS_LIST_TOP_ARTISTS_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<rect x="5.75" y="1.5" width="4.5" height="7.5" rx="2.25" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M3.5 7.5a4.5 4.5 0 0 0 9 0" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M8 12v2.5M5.5 14.5h5" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// The top albums: a record, with its label and a glint on it.
pub const STATS_LIST_TOP_ALBUMS_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<circle cx="8" cy="8" r="6.4" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<circle cx="8" cy="8" r="2.1" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<circle cx="8" cy="8" r="0.6" fill="#232323"/>
<path d="M3.9 6.3A4.4 4.4 0 0 1 6.3 3.9" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// The top genres: a tag, as on what is filed under a name.
pub const STATS_LIST_GENRES_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M2 2.75a.75.75 0 0 1 .75-.75h5l6.4 6.4a1 1 0 0 1 0 1.4L9.8 14.15a1 1 0 0 1-1.4 0L2 7.75Z" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<circle cx="5" cy="5" r="1" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// What was played from: a pile of things, the one on top playing.
pub const STATS_LIST_SOURCES_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M4.5 2h7M3.25 4.25h9.5" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<rect x="1.75" y="6.5" width="12.5" height="8" rx="1.25" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M6.9 8.6v3.8l3.3-1.9Z" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// The most explored artists: a compass.
pub const STATS_LIST_EXPLORED_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<circle cx="8" cy="8" r="6.4" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M10.9 5.1 9.2 9.2 5.1 10.9 6.8 6.8Z" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<circle cx="8" cy="8" r="0.6" fill="#232323"/>
</svg>"##;

/// The deepest dives: the surface of the water, and an arrow going down
/// under it.
pub const STATS_LIST_DIVES_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M1.5 3.6c1.1-1.3 2.2-1.3 3.25 0s2.15 1.3 3.25 0 2.15-1.3 3.25 0 2.15 1.3 3.25 0" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M8 7v7.2M5 11.2l3 3 3-3" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// The most skipped tracks: the skip button of any player.
pub const STATS_LIST_SKIPPED_SVG: &[u8] =
    br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M2 3.5v9L7.5 8Z" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M7.5 3.5v9L13 8Z" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M14.2 3.5v9" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// Played often and no favourite: a heart yet to be added, with a plus.
pub const STATS_LIST_NOT_FAVORITES_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path transform="translate(0 0.5) scale(0.8)" d="M4.78 2C2.698 2 1 3.675 1 5.75c0 1.08.456 2.065 1.187 2.75L7.906 14l5.905-5.5A5.735 5.735 0 0 0 15 5.75C15 3.675 13.3 2 11.219 2c-1.372 0-2.56.721-3.22 1.813A4.756 4.756 0 0 0 4.78 2Z" stroke="#232323" stroke-width="1.5" stroke-linejoin="round" fill="none"/>
<path d="M12.5 10.3v4.4M10.3 12.5h4.4" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// Played often and not followed: somebody yet to be followed, with a plus.
pub const STATS_LIST_NOT_FOLLOWED_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<circle cx="6.5" cy="5" r="2.5" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M2 13.5v-.75a4.5 4.5 0 0 1 9 0v.75" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M13 3.8v4.4M10.8 6h4.4" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

/// The forgotten favourites: a heart, and the clock that has been running
/// since.
pub const STATS_LIST_FORGOTTEN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path transform="translate(0 0.5) scale(0.8)" d="M4.78 2C2.698 2 1 3.675 1 5.75c0 1.08.456 2.065 1.187 2.75L7.906 14l5.905-5.5A5.735 5.735 0 0 0 15 5.75C15 3.675 13.3 2 11.219 2c-1.372 0-2.56.721-3.22 1.813A4.756 4.756 0 0 0 4.78 2Z" stroke="#232323" stroke-width="1.5" stroke-linejoin="round" fill="none"/>
<circle cx="12.6" cy="12.6" r="2.7" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M12.6 11.2v1.4l1 .7" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>"##;

// =============================================================================
// Lyrics Icon
// =============================================================================

/// Lyrics icon SVG for the "show lyrics" button.
///
/// A small portrait sheet of paper with a folded top-right corner and
/// three horizontal text lines suggesting a lyric sheet.  Same
/// stroke-based design language as [`RADIO_SVG`] so it recolours with
/// the theme.  Designed for 16×16 symbolic use.
pub const LYRICS_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M3 1.5h6.5L13 5v8.5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V1.5Z" stroke="#232323" stroke-width="1.2" stroke-linejoin="round" fill="none"/>
<path d="M9.5 1.5V4a1 1 0 0 0 1 1H13" stroke="#232323" stroke-width="1.2" stroke-linejoin="round" fill="none"/>
<line x1="5" y1="8" x2="11" y2="8" stroke="#232323" stroke-width="1.1" stroke-linecap="round"/>
<line x1="5" y1="10" x2="10" y2="10" stroke="#232323" stroke-width="1.1" stroke-linecap="round"/>
<line x1="5" y1="12" x2="11" y2="12" stroke="#232323" stroke-width="1.1" stroke-linecap="round"/>
</svg>"##;

// =============================================================================
// Credits Icon
// =============================================================================

/// Credits icon SVG for the "show credits" button.
///
/// Two overlapping people — the same "who worked on this" metaphor TIDAL
/// uses for its credits tab: a foreground figure (head + shoulders) with a
/// second one stepping in behind it.  Stroke-based like [`LYRICS_SVG`] so it
/// recolours with the theme; designed for 16×16 symbolic use.
pub const CREDITS_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<circle cx="6.25" cy="5" r="2.5" stroke="#232323" stroke-width="1.2" fill="none"/>
<path d="M1.75 13.5v-.75a4.5 4.5 0 0 1 4.5-4.5 4.5 4.5 0 0 1 4.5 4.5v.75" stroke="#232323" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M10.75 2.9a2.5 2.5 0 0 1 0 4.2" stroke="#232323" stroke-width="1.2" stroke-linecap="round" fill="none"/>
<path d="M12 8.6a4.5 4.5 0 0 1 2.25 3.9v1" stroke="#232323" stroke-width="1.2" stroke-linecap="round" fill="none"/>
</svg>"##;

// =============================================================================
// Pop-out (open in separate window) Icon
// =============================================================================

/// "Open in a separate window" icon for the video pop-out button.
///
/// The classic external-link glyph: a panel with an arrow leaving its
/// top-right corner. Same stroke-based symbolic style as [`RADIO_SVG`].
pub const POPOUT_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M12 9.5V13a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h3.5" stroke="#232323" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M9.5 2.5H13.5V6.5" stroke="#232323" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<line x1="13.5" y1="2.5" x2="7.5" y2="8.5" stroke="#232323" stroke-width="1.3" stroke-linecap="round"/>
</svg>"##;

/// "Bring back inline" icon for the video pop-in button — the mirror of
/// [`POPOUT_SVG`]: the same panel, but the arrow now points *into* its
/// bottom-left interior instead of leaving the top-right corner.
pub const POPIN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M12 9.5V13a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h3.5" stroke="#232323" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<path d="M11.5 8.5H7.5V4.5" stroke="#232323" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
<line x1="7.5" y1="8.5" x2="13.5" y2="2.5" stroke="#232323" stroke-width="1.3" stroke-linecap="round"/>
</svg>"##;

// =============================================================================
// Favorite (Heart) Icon
// =============================================================================

/// Outline heart SVG for the "not favorited" state.
///
/// This is a symbolic icon (uses `#232323` fill) so the COSMIC theme engine
/// will recolor it to match the current foreground colour — just like every
/// other `-symbolic` icon shipped with the Cosmic icon theme.
///
/// The path is derived from the filled `emblem-favorite-symbolic` that ships
/// with the Cosmic icon set, converted to a 1.5 px stroke outline.
const HEART_OUTLINE_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M4.78 2C2.698 2 1 3.675 1 5.75c0 1.08.456 2.065 1.187 2.75L7.906 14l5.905-5.5A5.735 5.735 0 0 0 15 5.75C15 3.675 13.3 2 11.219 2c-1.372 0-2.56.721-3.22 1.813A4.756 4.756 0 0 0 4.78 2Z" stroke="#232323" stroke-width="1.5" fill="none"/>
</svg>"##;

/// Return the correct icon [`Handle`](cosmic::widget::icon::Handle) for a favorite toggle button.
///
/// * **favorited** → themed `emblem-favorite-symbolic` (filled heart)
/// * **not favorited** → bundled outline-heart SVG (stroke only)
pub fn favorite_icon_handle(is_favorite: bool) -> icon::Handle {
    if is_favorite {
        icon::from_name("emblem-favorite-symbolic").into()
    } else {
        let mut h = icon::from_svg_bytes(HEART_OUTLINE_SVG);
        h.symbolic = true;
        h
    }
}
