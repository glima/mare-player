// SPDX-License-Identifier: GPL-3.0-only

//! List-item wrappers, fading text helpers, and track-row configuration.
//!
//! This module contains the composable helpers that sit between the low-level
//! [`FadingClip`] widget and the high-level
//! row builders in [`super::rows`].  Everything that *constructs* a reusable
//! list element lives here; everything that *fills* one with domain data
//! (tracks, albums, playlists) lives in `rows`.

use cosmic::Element;
use cosmic::iced::widget::scrollable;
use cosmic::iced::widget::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, container, text};

use cosmic::widget::button::Catalog;

use crate::messages::Message;
use crate::state::AppModel;
use std::collections::HashSet;
use std::sync::Arc;

use crate::tidal::models::Track;

use super::fading_clip::FadingClip;

/// Width (in pixels) of the gradient fade overlay on text columns.
const FADE_WIDTH: f32 = 32.0;

/// Maximum width (in pixels) for the text portion of the panel button.
const MAX_PANEL_TEXT_WIDTH: f32 = 300.0;

// =============================================================================
// TrackRowOptions
// =============================================================================

/// Options for rendering a track row via [`AppModel::track_row`](crate::state::AppModel::track_row).
///
/// Views should start from [`AppModel::track_row_options`] to include learned
/// radio availability, then override the playback context and styling as needed.
pub struct TrackRowOptions {
    /// The full track list for queue context when clicked.
    pub tracks: Arc<[Track]>,
    /// Container source for the track list (album / playlist / mix / etc.).
    /// Threaded into `PlayTrackList` so TIDAL play attribution and the
    /// now-playing bar label both see the right container.
    pub source: Option<crate::tidal::models::PlaybackSource>,
    /// Fallback icon name when cover art is not cached.
    pub fallback_icon: &'static str,
    /// Whether to show the "Go to track radio" button. Default `true`.
    /// Set to `false` in the track radio view to prevent recursive radios.
    pub show_radio_button: bool,
    /// Track IDs for which TIDAL has confirmed no radio mix exists.
    /// Shared with the model; absence means unknown/available, not unavailable.
    pub unavailable_radio_tracks: Arc<HashSet<String>>,
    /// What to say under each track's title in place of its artist, by
    /// the row's index: for a list that has more to say of a track, such
    /// as how often it was played. `None` says the artist, as does a row
    /// past the end of these.
    pub subtitles: Option<Arc<[String]>>,
}

impl Default for TrackRowOptions {
    fn default() -> Self {
        Self {
            tracks: Arc::from([]),
            source: None,
            fallback_icon: "audio-x-generic-symbolic",
            show_radio_button: true,
            unavailable_radio_tracks: Arc::default(),
            subtitles: None,
        }
    }
}

impl TrackRowOptions {
    /// Compute the fixed width for the duration column based on the longest
    /// duration string in the current track list.
    ///
    /// Digits and colons are measured separately: digits are ~6 px wide at
    /// size 11 in a typical COSMIC font, while colons are only ~3 px.
    pub fn duration_column_width(&self) -> f32 {
        let max_str =
            self.tracks.iter().map(|t| t.duration_display()).max_by_key(|s| s.len()).unwrap_or_else(|| "0:00".to_string());

        let digits = max_str.chars().filter(|c| c.is_ascii_digit()).count();
        let colons = max_str.chars().filter(|c| *c == ':').count();

        digits as f32 * 6.0 + colons as f32 * 3.0 + 1.0
    }

    /// What the row at `index` says under `track`'s title: what
    /// [`subtitles`](Self::subtitles) has for it, or else the artist.
    pub fn subtitle<'a>(&'a self, track: &'a Track, index: usize) -> &'a str {
        self.subtitles.as_ref().and_then(|subtitles| subtitles.get(index)).unwrap_or(&track.artist_name)
    }
}

impl AppModel {
    /// Default row options with this session's learned radio availability.
    /// An Arc clone lets virtual-list closures share the same set cheaply.
    pub(crate) fn track_row_options(&self) -> TrackRowOptions {
        TrackRowOptions { unavailable_radio_tracks: Arc::clone(&self.unavailable_radio_tracks), ..Default::default() }
    }
}

// =============================================================================
// List Item Wrapper
// =============================================================================

/// Wrap any content in a standard pill-shaped list item button.
///
/// This is the **single source of truth** for list item styling across the
/// entire applet. Every clickable row in a list (tracks, albums, playlists,
/// menu entries, search results, discography items) should go through here.
pub fn list_item<'a>(content: impl Into<Element<'a, Message>>, on_press: Message, padding: u16) -> Element<'a, Message> {
    // Use a custom button class that delegates to MenuItem for every state
    // except pressed, which reuses the hovered style.  This ensures the
    // FadingClip gradient (which uses the hover colour) matches the button
    // background in ALL interactive states — base, hover, AND press —
    // without needing fragile pressed-state tracking in the widget tree.
    let class = cosmic::theme::Button::Custom {
        active: Box::new(|focused, theme| Catalog::active(theme, focused, false, &cosmic::theme::Button::MenuItem)),
        disabled: Box::new(|theme| Catalog::disabled(theme, &cosmic::theme::Button::MenuItem)),
        hovered: Box::new(|focused, theme| Catalog::hovered(theme, focused, false, &cosmic::theme::Button::MenuItem)),
        pressed: Box::new(|focused, theme| Catalog::hovered(theme, focused, false, &cosmic::theme::Button::MenuItem)),
    };

    button::custom(content).on_press(on_press).width(Length::Fill).padding(padding).class(class).into()
}

/// Bake an inter-row gap into a virtual-`List` row as non-interactive bottom
/// padding, instead of using `List::spacing()`.
///
/// **Why this exists:** the virtual `List` widget (iced/libcosmic) is buggy.
/// Its event pass (`update`) positions each visible child at
/// `offset + spacing * index`, while `draw`, `mouse_interaction` and `operate`
/// position them at just `offset` (the per-row layout already bakes in
/// `index * spacing`).  So with `spacing > 0` the click hit-boxes drift
/// *downward* by `index * spacing` pixels relative to what's painted, and you
/// end up activating a row *above* the one you clicked — the error growing the
/// further you scroll.  (Observed: clicking "1950s" in Explore loaded "Focus".)
///
/// We therefore keep `List` spacing at 0 (where `update`/`draw` agree exactly)
/// and reproduce the visual gap here as bottom padding *outside* the
/// interactive button, so the gap stays dead space and hit-testing matches
/// drawing. Remove this and restore `List::spacing()` once the widget is fixed
/// upstream.
pub fn virtual_list_row<'a>(content: impl Into<Element<'a, Message>>, gap: u16) -> Element<'a, Message> {
    container(content).width(Length::Fill).padding([0, 0, gap, 0]).into()
}

// =============================================================================
// Sort Buttons
// =============================================================================

/// A small choice button, styled like the search category chips and
/// highlighted when `active`.
pub fn chip<'a>(content: impl Into<Element<'a, Message>>, active: bool, on_press: Message) -> button::Button<'a, Message> {
    let class = if active { cosmic::theme::Button::Suggested } else { cosmic::theme::Button::Standard };
    button::custom(content).padding([4, 12]).class(class).on_press(on_press)
}

/// The A–Z and date buttons above a collection list. `date_label` names the
/// date the list is ordered by, such as "Date added".
///
/// The active button is highlighted and shows the direction (up for A–Z or
/// oldest first, down for Z–A or newest first). Pressing it again reverses
/// the order; pressing the other one switches to it (see
/// [`ListSort::pressed`](crate::config::ListSort::pressed)). Styled like the
/// search category chips.
pub fn sort_buttons<'a>(
    sort: crate::config::ListSort,
    date_label: String,
    on_press: impl Fn(crate::config::SortKey) -> Message,
) -> Element<'a, Message> {
    use crate::config::SortKey;

    let chip = |key: SortKey, label: String| -> Element<'a, Message> {
        let active = sort.key == key;
        let mut content = widget::Row::new().push(text(label).size(12)).spacing(4).align_y(Alignment::Center);
        if active {
            let arrow = if sort.descending { "pan-down-symbolic" } else { "pan-up-symbolic" };
            content = content.push(widget::icon::from_name(arrow).size(12));
        }
        let chip = chip(content, active, on_press(key));
        if active {
            widget::tooltip(chip, text(crate::fl!("tooltip-reverse-order")), widget::tooltip::Position::Bottom).into()
        } else {
            chip.into()
        }
    };

    widget::Row::new()
        .push(chip(SortKey::Name, crate::fl!("sort-name")))
        .push(chip(SortKey::DateAdded, date_label))
        .spacing(6)
        .into()
}

// =============================================================================
// Header Back Button
// =============================================================================

/// Build the header back button used by every non-root view.
///
/// Left-click sends `on_press` — whatever "back" means for that view (pop the
/// nav stack, pop the explore stack, cancel a prompt, or go straight home).
/// **Right-click always jumps to the main collection view**, collapsing the
/// whole stack in one gesture instead of hopping up one view at a time; deep
/// chains (search → artist → album → track → credits) otherwise take five
/// clicks to escape.
///
/// The right-click lives on a [`mouse_area`](widget::mouse_area) wrapper rather
/// than the button itself, because iced buttons only handle the left button.
/// `on_right_release` (not `on_right_press`) keeps it abortable by moving off
/// the button before letting go, and matches the panel button's existing
/// right-click gesture.
pub fn back_button<'a>(on_press: Message) -> Element<'a, Message> {
    widget::mouse_area(
        button::icon(widget::icon::from_name("go-previous-symbolic"))
            .on_press(on_press)
            .tooltip(crate::fl!("tooltip-back"))
            .padding(4),
    )
    .on_right_release(Message::ShowMain)
    .into()
}

// =============================================================================
// Fading Text Helpers
// =============================================================================

/// Create a text column that alpha-fades overflow on its right edge.
///
/// Uses [`FadingClip`] to GPU-clip overflowing text and alpha-fade its right
/// edge to transparency, so long labels dissolve cleanly regardless of the
/// (possibly translucent) background behind them.
pub fn fading_text_column<'a>(children: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let text_col = widget::Column::with_children(children).width(Length::Fill);

    FadingClip::new(text_col, FADE_WIDTH).width(Length::Fill).into()
}

/// Wrap a single element in a **shrink-width** [`FadingClip`], for text placed
/// *inside* a clickable button.
///
/// The alpha-ramp fade works by re-drawing the text with a reduced-alpha
/// `text_color`, which only takes effect if the text inherits the ambient
/// colour. A `button` sets its *own* `text_color`, so an outer fade around the
/// button is overridden (you get a hard clip). Placing the fade **inside** the
/// button instead ramps the colour the button already applied — so clickable
/// labels fade correctly and keep their hover highlight.
///
/// Shrink width keeps short labels hugging their content (so the button's
/// hover highlight hugs them too); a label long enough to overflow fills the
/// available width and fades at the clipped edge.
pub fn fading_text<'a>(child: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    FadingClip::new(child, FADE_WIDTH).into()
}

/// Wrap text in a [`FadingClip`] that alpha-fades overflow. For text inside
/// suggested (accent) action buttons.
pub fn fading_suggested_text<'a>(child: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    FadingClip::new(child, FADE_WIDTH).width(Length::Fill).into()
}

/// Wrap text in a [`FadingClip`] that alpha-fades overflow. For text inside
/// standard action buttons.
pub fn fading_standard_text<'a>(child: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    FadingClip::new(child, FADE_WIDTH).width(Length::Fill).into()
}

/// Wrap panel button text in a width-limited [`FadingClip`] that alpha-fades
/// overflow on the right.
pub fn fading_panel_text<'a>(child: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(FadingClip::new(child, FADE_WIDTH).width(Length::Shrink)).max_width(MAX_PANEL_TEXT_WIDTH).into()
}

/// Wrap a header title in a [`FadingClip`] that alpha-fades overflow on the
/// right. For titles sitting directly on the popup background.
pub fn fading_header_title<'a>(title: &str) -> Element<'a, Message> {
    let label = text(title.to_string()).size(18).wrapping(Wrapping::None);

    FadingClip::new(label, FADE_WIDTH).width(Length::Fill).into()
}

// =============================================================================
// Branded Title
// =============================================================================

/// Build the branded "MARÉ / Player" title block.
///
/// `bottom_size` is the font size for "Player" — the same value the caller
/// was already using (18 in the header row, 24 in the login view).
/// "MARÉ" is rendered at ⅓ that size, horizontally centred on "Player",
/// and placed immediately above it with zero spacing so that Player's own
/// baseline stays in exactly the same place it would occupy if it were the
/// only child of the column.
/// The raw SVG bytes for the app icon (`resources/icon.svg`).
///
/// Exposed so callers (e.g. the main-view header) can build their own layout
/// with [`app_icon_element`] without going through [`branded_title`].
pub static APP_ICON_SVG: &[u8] = include_bytes!("../../../resources/icon.svg");

/// Build just the two-line "MARÉ / PLAYER" text column.
///
/// `big_size` controls the large "MARÉ" line; the small "PLAYER" line is
/// rendered at ⅓ that size (minimum 1).
pub fn branded_text<'a>(big_size: u16) -> Element<'a, Message> {
    let small_size = (big_size / 3).max(1);
    widget::Row::new()
        .push(text("MARÉ").size(big_size))
        .push(text("PLAYER").size(small_size))
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
}

/// Build an app-icon element at the given pixel size.
pub fn app_icon_element<'a>(size: u16) -> Element<'a, Message> {
    let handle = widget::icon::from_svg_bytes(APP_ICON_SVG);
    widget::icon(handle).size(size).into()
}

/// Convenience: text + icon side-by-side (used by the login view).
///
/// `big_size` is the font size for the large "MARÉ" line. The icon is sized to
/// match the total text-block height (big + small lines).
pub fn branded_title<'a>(big_size: u16) -> Element<'a, Message> {
    let small_size = (big_size / 3).max(1);
    let icon_size = big_size + small_size;
    let gap = big_size / 2;

    widget::Row::new()
        .push(branded_text(big_size))
        .push(app_icon_element(icon_size))
        .spacing(gap)
        .align_y(Alignment::Center)
        .into()
}

// =============================================================================
// Scrollable List
// =============================================================================

/// Wrap a content column in a scrollable container that fills available space
/// in standalone mode, or caps at [`MAX_POPUP_HEIGHT`](super::constants::MAX_POPUP_HEIGHT)
/// in panel-applet mode. `reports_scroll`: see [`list_scrollable`].
pub fn scrollable_list(content: widget::Column<'_, Message, cosmic::Theme>, reports_scroll: bool) -> Element<'_, Message> {
    #[cfg(feature = "panel-applet")]
    {
        use super::constants::MAX_POPUP_HEIGHT;
        container(list_scrollable(content.padding([0, 12, 0, 0]), reports_scroll).height(Length::Shrink))
            .max_height(MAX_POPUP_HEIGHT)
            .into()
    }
    #[cfg(not(feature = "panel-applet"))]
    {
        list_scrollable(content.padding([0, 12, 0, 0]), reports_scroll).height(Length::Fill).into()
    }
}

/// The scrollable holding the current view's list. A view shows one at
/// most, so they share this id, by which going back scrolls the list to
/// where it was (see [`crate::state::NavEntry`]).
pub static LIST_SCROLL_ID: std::sync::LazyLock<widget::Id> = std::sync::LazyLock::new(widget::Id::unique);

/// A view's list scrollable: named [`LIST_SCROLL_ID`], and reporting its
/// offset as it scrolls if `reports_scroll`, which the app decides
/// ([`AppModel::list_reports_scroll`](crate::state::AppModel::list_reports_scroll)).
fn list_scrollable<'a>(
    content: impl Into<Element<'a, Message>>,
    reports_scroll: bool,
) -> scrollable::Scrollable<'a, Message, cosmic::Theme, cosmic::Renderer> {
    let list = scrollable(content).id(LIST_SCROLL_ID.clone());
    if reports_scroll { list.on_scroll(|viewport| Message::ListScrolled(viewport.absolute_offset().y)) } else { list }
}

/// Wrap any widget element in a scrollable container.
///
/// This is the generic counterpart to [`scrollable_list`] — it accepts an
/// already-built [`Element`] (e.g. a virtual `List` converted to Element)
/// and wraps it in the same scrollable + padding + height-capping structure.
pub fn scrollable_element<'a>(content: impl Into<Element<'a, Message>>, reports_scroll: bool) -> Element<'a, Message> {
    let elem = content.into();
    #[cfg(feature = "panel-applet")]
    {
        use super::constants::MAX_POPUP_HEIGHT;
        container(
            list_scrollable(container(elem).width(Length::Fill).padding([0, 12, 0, 0]), reports_scroll).height(Length::Shrink),
        )
        .max_height(MAX_POPUP_HEIGHT)
        .into()
    }
    #[cfg(not(feature = "panel-applet"))]
    {
        list_scrollable(container(elem).width(Length::Fill).padding([0, 12, 0, 0]), reports_scroll).height(Length::Fill).into()
    }
}

// Lay the real list scrollables out with the CPU renderer, as rows.rs does.
#[cfg(all(test, not(feature = "wgpu")))]
mod tests {
    use super::{LIST_SCROLL_ID, scrollable_element, scrollable_list};
    use crate::messages::Message;
    use cosmic::Element;
    use cosmic::iced::core::widget::operation::{self, Operation, Scrollable};
    use cosmic::iced::core::widget::{Id, Tree};
    use cosmic::iced::core::{Layout, Length, Rectangle, Size, Vector, layout};
    use cosmic::iced::widget::scrollable::AbsoluteOffset;
    use cosmic::widget;

    /// Where the list named [`LIST_SCROLL_ID`] is scrolled to.
    struct ListTranslation(Option<Vector>);

    impl Operation for ListTranslation {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(&mut self, id: Option<&Id>, _: Rectangle, _: Rectangle, translation: Vector, _: &mut dyn Scrollable) {
            if id == Some(&*LIST_SCROLL_ID) {
                self.0 = Some(translation);
            }
        }
    }

    /// Ask the list in `element` to scroll to `y`, as going back does, and
    /// report where it ended up.
    fn scrolled_to(mut element: Element<'_, Message>, y: f32) -> Option<f32> {
        let renderer = cosmic::Renderer::new(cosmic::iced::Font::default(), 14.0.into());
        let mut tree = Tree::new(element.as_widget());
        let limits = layout::Limits::new(Size::ZERO, Size::new(300.0, 300.0));
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let mut scroll = operation::scrollable::scroll_to(LIST_SCROLL_ID.clone(), AbsoluteOffset { x: None, y: Some(y) });
        element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut scroll);
        let mut found = ListTranslation(None);
        element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut found);
        found.0.map(|translation| translation.y)
    }

    fn row<'a>() -> Element<'a, Message> {
        widget::Space::new().width(Length::Fill).height(Length::Fixed(40.0)).into()
    }

    /// Scrolling back finds the list by its name, whether or not the list
    /// reports its scrolling yet (see `list_scrollable`).
    #[test]
    fn a_column_list_scrolls_back_by_its_name() {
        for reports_scroll in [true, false] {
            let list = scrollable_list(widget::Column::with_children((0..50).map(|_| row())), reports_scroll);
            assert_eq!(scrolled_to(list, 400.0), Some(400.0), "reports_scroll: {reports_scroll}");
        }
    }

    #[test]
    fn a_virtual_list_scrolls_back_by_its_name() {
        let content: cosmic::iced::widget::list::Content<u32> = (0..50).collect();
        for reports_scroll in [true, false] {
            let list = cosmic::iced::widget::list::List::new(&content, |_, _| row());
            assert_eq!(
                scrolled_to(scrollable_element(list, reports_scroll), 400.0),
                Some(400.0),
                "reports_scroll: {reports_scroll}"
            );
        }
    }

    #[test]
    fn a_row_says_the_artist_under_the_title_unless_it_is_given_something_else_to_say() {
        let track = crate::tidal::models::Track { artist_name: "Can".into(), ..Default::default() };
        let plain = super::TrackRowOptions::default();
        assert_eq!(plain.subtitle(&track, 0), "Can");

        let noted = super::TrackRowOptions { subtitles: Some(vec!["Can · 4 plays".to_string()].into()), ..Default::default() };
        assert_eq!(noted.subtitle(&track, 0), "Can · 4 plays");
        // A row past the end of what there is to say says the artist.
        assert_eq!(noted.subtitle(&track, 1), "Can");
    }
}
