// SPDX-License-Identifier: GPL-3.0-only

//! Reusable UI components and constants for Maré Player views.
//!
//! Every clickable row in the applet — tracks, albums, playlists, menu entries,
//! search results, discography items, inline text links — is built from a small
//! set of composable helpers defined across these sub-modules:
//!
//! - [`constants`] — shared sizing constants and volume helpers
//! - [`icons`] — inline SVG data and icon-handle helpers
//! - [`fading_clip`] — the custom [`FadingClip`](fading_clip::FadingClip) widget
//! - [`fixed_height_list`] — the custom [`FixedHeightList`] widget, a virtual list of
//!   equally tall rows (every track list)
//! - [`list_helpers`] — list-item wrappers, fading text helpers, `TrackRowOptions`
//! - [`rows`] — domain-specific row builders on `AppModel`
//!
//! # Component hierarchy
//!
//! ```text
//! list_item(content, on_press, padding)     ← single source of truth for pill shape
//!   │
//!   ├── track_row(track, index, opts)       ← thumbnail + title + artist + duration + ♥
//!   │
//!   ├── album_row(album)                    ← thumbnail + title + artist
//!   │
//!   ├── playlist_row(playlist, on_press)    ← thumbnail + title + track count
//!   │
//!   ├── menu_row(icon, label, on_press)     ← icon + label + chevron
//!   │
//!   └── (direct calls)                      ← artist discography, inline text links
//! ```
//!
//! All public items are re-exported at this level so existing
//! `use crate::views::components::{…}` imports continue to work unchanged.

mod fading_clip;

pub mod constants;
pub mod fixed_height_list;
pub mod icons;
pub mod list_helpers;
pub mod rows;

// ---- Re-exports (preserves the original flat public API) --------------------

pub use constants::{
    ALBUM_COVER_SIZE, ARTIST_PICTURE_SIZE, MAX_POPUP_HEIGHT, NOW_PLAYING_ART_SIZE, PANEL_ART_SIZE, THUMBNAIL_SIZE,
    VOLUME_BAR_WIDTH, VOLUME_STEP,
};

pub use fixed_height_list::FixedHeightList;

pub use icons::{CREDITS_SVG, LYRICS_SVG, POPIN_SVG, POPOUT_SVG, RADIO_SVG, STATS_SVG, favorite_icon_handle};

pub use list_helpers::{
    LIST_SCROLL_ID, TrackRowOptions, app_icon_element, back_button, branded_text, branded_title, chip, fading_header_title,
    fading_panel_text, fading_standard_text, fading_suggested_text, fading_text, fading_text_column, list_item,
    scrollable_element, scrollable_list, sort_buttons, virtual_list_row,
};
