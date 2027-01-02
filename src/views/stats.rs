// SPDX-License-Identifier: GPL-3.0-only

//! Listening stats view for Maré Player.
//!
//! Draws [`AppModel::listening_stats`], which the database counted from
//! the plays it keeps ([`crate::tidal::play_stats`]). The view itself
//! ([`AppModel::view_stats`]) is the totals, a chart of the hours of the
//! day, and a row for each list there is something in
//! ([`StatsList`]): the row has the list's own drawing
//! ([`icons`]) beside what leads the list, or how long it is, and opens it
//! as a page of its own ([`AppModel::view_stats_list`]). The covers are
//! for the pages: on a row of the view, the cover of what leads a list
//! would not say what the list is of.
//!
//! A list of tracks is the virtual track list every track view has, so
//! one of any length costs what a short one does; what is said under
//! each title is the artist and the plays or skips that ranked the track.
//! The other lists are of artists, albums, and what was played from, a
//! page of rows each, and their rows open the page of what they name.
//! The genres have no page to open, and their rows are not pressed.

use std::sync::Arc;

use cosmic::Element;
use cosmic::iced::widget::text::Wrapping;
use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, button, container, text};

use crate::fl;
use crate::messages::Message;
use crate::state::AppModel;
use crate::tidal::models::{PlaybackSource, PlaybackSourceKind};
use crate::tidal::play_stats::{ListeningStats, StatsList};
use crate::views::components::rows::build_thumbnail;
use crate::views::components::{
    THUMBNAIL_SIZE, TrackRowOptions, back_button, fading_header_title, fading_text_column, icons, list_item, scrollable_element,
    scrollable_list,
};

/// Height of the tallest bar of the hours chart, in pixels.
const CHART_HEIGHT: f32 = 56.0;

/// How see-through the bars are, but for the busiest hour's.
const QUIET_BAR_ALPHA: f32 = 0.4;

/// The size of a list's drawing on its row of the stats view, in pixels:
/// smaller than the covers of the pages' rows, whose place it is drawn in
/// the middle of.
const SYMBOL_SIZE: u16 = 28;

/// The space around what is in a row of the stats, in pixels.
const STATS_ROW_PADDING: u16 = 6;

/// A section's heading.
fn heading<'a>(title: String) -> Element<'a, Message> {
    container(text(title).size(15)).padding([8, 0, 2, 0]).into()
}

/// One of the totals: the number, and under it what it counts.
fn total<'a>(number: u64, label: String) -> Element<'a, Message> {
    widget::Column::new()
        .push(text(number.to_string()).size(20))
        .push(text(label).size(11).align_x(Alignment::Center))
        .align_x(Alignment::Center)
        .width(Length::FillPortion(1))
        .into()
}

/// The height of the bar for `count` tracks, the busiest hour having `most`.
/// An hour with anything in it shows at least a pixel.
fn bar_height(count: u32, most: u32) -> f32 {
    if count == 0 || most == 0 {
        return 0.0;
    }
    (CHART_HEIGHT * count as f32 / most as f32).max(1.0)
}

/// The hours of the day as 24 bars, the busiest in the accent colour and
/// the others a paler shade of it, each saying its hour and count when
/// pointed at; under them, the hour every sixth bar stands for.
fn hours_chart<'a>(stats: &ListeningStats) -> Element<'a, Message> {
    let most = stats.by_hour.iter().copied().max().unwrap_or(0);
    let peak = stats.peak_hour();

    let mut bars = widget::Row::new().spacing(2).height(Length::Fixed(CHART_HEIGHT)).width(Length::Fill);
    for (hour, count) in stats.by_hour.iter().copied().enumerate() {
        let alpha = if peak == Some(hour) { 1.0 } else { QUIET_BAR_ALPHA };
        let bar = container(widget::space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(bar_height(count, most)))
            .class(cosmic::theme::Container::custom(move |theme| {
                let accent: Color = theme.cosmic().accent.base.into();
                container::Style {
                    background: Some(cosmic::iced::Background::Color(accent.scale_alpha(alpha))),
                    border: cosmic::iced::Border { radius: 2.0.into(), ..Default::default() },
                    ..Default::default()
                }
            }));
        // The whole column answers the pointer, not only the bar in it.
        let column = container(bar).width(Length::Fill).height(Length::Fill).align_y(Alignment::End);
        let says = format!("{hour:02}:00 · {}", fl!("track-count", count = count));
        bars = bars.push(widget::tooltip(column, text(says), widget::tooltip::Position::Top));
    }

    let mut hours = widget::Row::new().width(Length::Fill);
    for hour in (0..24).step_by(6) {
        hours = hours.push(text(format!("{hour:02}:00")).size(11).width(Length::FillPortion(1)));
    }

    widget::Column::new().push(bars).push(hours).spacing(4).width(Length::Fill).into()
}

/// What a list of the stats is called.
pub(crate) fn list_title(list: StatsList) -> String {
    match list {
        StatsList::MostPlayed => fl!("stats-most-played"),
        StatsList::TopArtists => fl!("stats-top-artists"),
        StatsList::TopAlbums => fl!("stats-top-albums"),
        StatsList::Genres => fl!("stats-top-genres"),
        StatsList::Explored => fl!("stats-explored"),
        StatsList::Dives => fl!("stats-dives"),
        StatsList::Sources => fl!("stats-sources"),
        StatsList::Skipped => fl!("stats-skipped"),
        StatsList::NotFavorites => fl!("stats-not-favorites"),
        StatsList::NotFollowed => fl!("stats-not-followed"),
        StatsList::Forgotten => fl!("stats-forgotten"),
    }
}

/// The drawing of a list: what its row on the stats view has beside it.
fn list_symbol_svg(list: StatsList) -> &'static [u8] {
    match list {
        StatsList::MostPlayed => icons::STATS_LIST_MOST_PLAYED_SVG,
        StatsList::TopArtists => icons::STATS_LIST_TOP_ARTISTS_SVG,
        StatsList::TopAlbums => icons::STATS_LIST_TOP_ALBUMS_SVG,
        StatsList::Genres => icons::STATS_LIST_GENRES_SVG,
        StatsList::Explored => icons::STATS_LIST_EXPLORED_SVG,
        StatsList::Dives => icons::STATS_LIST_DIVES_SVG,
        StatsList::Sources => icons::STATS_LIST_SOURCES_SVG,
        StatsList::Skipped => icons::STATS_LIST_SKIPPED_SVG,
        StatsList::NotFavorites => icons::STATS_LIST_NOT_FAVORITES_SVG,
        StatsList::NotFollowed => icons::STATS_LIST_NOT_FOLLOWED_SVG,
        StatsList::Forgotten => icons::STATS_LIST_FORGOTTEN_SVG,
    }
}

/// A list's drawing, in the theme's colour, in the middle of the place a
/// cover takes on the rows of the pages.
fn list_symbol<'a>(list: StatsList) -> Element<'a, Message> {
    let mut handle = widget::icon::from_svg_bytes(list_symbol_svg(list));
    handle.symbolic = true;
    let side = Length::Fixed(f32::from(THUMBNAIL_SIZE));
    container(widget::icon(handle).size(SYMBOL_SIZE))
        .width(side)
        .height(side)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

/// The icon of a row of a list's page whose cover is not there. No row of
/// the genres has a cover: theirs is the list's drawing ([`list_symbol`]).
fn list_icon(list: StatsList) -> &'static str {
    match list {
        StatsList::MostPlayed | StatsList::Skipped | StatsList::NotFavorites => "audio-x-generic-symbolic",
        StatsList::TopArtists | StatsList::Explored | StatsList::Dives | StatsList::NotFollowed => "system-users-symbolic",
        StatsList::TopAlbums => "media-optical-symbolic",
        StatsList::Genres => "emblem-music-symbolic",
        StatsList::Sources => "folder-music-symbolic",
        StatsList::Forgotten => "emblem-favorite-symbolic",
    }
}

/// A name, and after it what is counted of it.
fn counted(name: &str, count: String) -> String {
    format!("{name} · {count}")
}

/// The title of the first of a ranking of tracks, with its count as
/// `count` says it.
fn leading(ranked: &crate::tidal::play_stats::RankedTracks, count: fn(u32) -> String) -> Option<String> {
    let (track, most) = (ranked.tracks.first()?, ranked.counts.first()?);
    Some(counted(&track.title, count(*most)))
}

/// What the stats view says of a list on its row: the name of what leads
/// it, with what it was ranked by. Of the lists set against the
/// collection, which rank nothing new, how many they are. `None` for a
/// list with nothing in it.
fn list_leader(stats: &ListeningStats, list: StatsList) -> Option<String> {
    let plays = |plays: u32| fl!("play-count", count = plays);
    let tracks = |tracks: u32| fl!("track-count", count = tracks);
    let many = stats.len(list);
    if many == 0 {
        return None;
    }
    match list {
        StatsList::MostPlayed => leading(&stats.most_played, |plays| fl!("play-count", count = plays)),
        StatsList::Skipped => leading(&stats.most_skipped, |skips| fl!("skip-count", count = skips)),
        StatsList::TopArtists => stats.top_artists.first().map(|artist| counted(&artist.name, plays(artist.plays))),
        StatsList::Explored => stats.explored.first().map(|artist| counted(&artist.name, tracks(artist.tracks))),
        StatsList::TopAlbums => stats.top_albums.first().map(|album| counted(&album.title, plays(album.plays))),
        StatsList::Genres => stats.top_genres.first().map(|genre| counted(&genre.name, plays(genre.plays))),
        StatsList::Sources => stats.sources.first().map(|source| counted(&source.name, plays(source.plays))),
        StatsList::Dives => stats
            .dives
            .first()
            .map(|dive| format!("{} · {}", counted(&dive.artist.name, tracks(dive.artist.tracks)), dive.day.format("%Y-%m-%d"))),
        StatsList::NotFavorites | StatsList::Forgotten => Some(fl!("track-count", count = many)),
        StatsList::NotFollowed => Some(fl!("artist-count", count = many)),
    }
}

/// Two lines beside `thumbnail`, a cover or a drawing: what is in every
/// row of the stats, but the tracks'.
fn stats_row_content<'a>(thumbnail: Element<'a, Message>, name: String, says: String) -> Element<'a, Message> {
    widget::Row::new()
        .push(thumbnail)
        .push(fading_text_column(vec![
            text(name).size(13).wrapping(Wrapping::None).into(),
            text(says).size(11).wrapping(Wrapping::None).into(),
        ]))
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

impl AppModel {
    /// A row of one of the lists' pages, which says `on_press`: two lines
    /// beside a cover, or beside `icon` where there is none.
    fn stats_row<'a>(
        &self,
        cover_url: Option<&str>,
        icon: &'static str,
        name: String,
        says: String,
        on_press: Message,
    ) -> Element<'a, Message> {
        let thumbnail = build_thumbnail(&self.loaded_images, cover_url, icon);
        list_item(stats_row_content(thumbnail, name, says), on_press, STATS_ROW_PADDING)
    }

    /// Render the listening stats view: the totals, the hours, and a row
    /// for each list that has something in it.
    pub fn view_stats(&self) -> Element<'_, Message> {
        let header = widget::Row::new()
            .push(back_button(Message::ShowMain))
            .push(text(fl!("stats")).size(18))
            .spacing(8)
            .align_y(Alignment::Center);
        let page = widget::Column::new().spacing(12).padding(12).width(Length::Fill).push(header);

        // Counted by the database when the view was opened: until the first
        // answer there is nothing to say, not "nothing played".
        let Some(stats) = &self.listening_stats else {
            return page.push(text(fl!("loading")).size(14)).into();
        };
        if stats.is_empty() {
            return page.push(text(fl!("no-history")).size(14)).into();
        }

        let mut sections = widget::Column::new().spacing(4).width(Length::Fill);

        // --- the totals ---
        if let Some(since) = stats.since {
            sections = sections.push(text(fl!("stats-since", date = since.format("%Y-%m-%d").to_string())).size(12));
        }
        sections = sections.push(
            widget::Row::new()
                .push(total(stats.tracks, fl!("tracks")))
                .push(total(stats.artists, fl!("artists")))
                .push(total(stats.albums, fl!("albums")))
                .push(total(stats.hours(), fl!("stats-hours")))
                .spacing(8)
                .padding([8, 0])
                .width(Length::Fill),
        );

        // --- when ---
        if stats.peak_hour().is_some() {
            sections =
                sections.push(heading(fl!("stats-clock"))).push(hours_chart(stats)).push(widget::space::vertical().height(8));
        }

        // --- the lists, each a page of its own ---
        for list in StatsList::ALL {
            if let Some(says) = list_leader(stats, list) {
                let row = stats_row_content(list_symbol(list), list_title(list), says);
                sections = sections.push(list_item(row, Message::ShowStatsList(list), STATS_ROW_PADDING));
            }
        }

        page.push(scrollable_list(sections, self.list_reports_scroll())).into()
    }

    /// Render one of the lists of the stats, as the page the stats view's
    /// row for it opens.
    pub fn view_stats_list(&self, list: StatsList) -> Element<'_, Message> {
        let title = list_title(list);
        let mut header = widget::Row::new().push(back_button(Message::NavigateBack)).push(fading_header_title(&title));
        let source = PlaybackSource::ad_hoc(title);
        let is_tracks = self.listening_stats.as_ref().is_some_and(|stats| stats.tracks(list).is_some());
        if is_tracks && !self.track_list_arc.is_empty() {
            header = header.push(
                button::icon(widget::icon::from_name("media-playlist-shuffle-symbolic"))
                    .tooltip(fl!("tooltip-shuffle-play"))
                    .on_press(Message::ShufflePlay(Arc::clone(&self.track_list_arc), Some(source.clone())))
                    .padding(4),
            );
        }
        let page =
            widget::Column::new().spacing(12).padding(12).width(Length::Fill).push(header.spacing(8).align_y(Alignment::Center));

        let Some(stats) = &self.listening_stats else {
            return page.push(text(fl!("loading")).size(14)).into();
        };
        // Come back to after what was in it is gone: unhearted, unfollowed.
        if stats.len(list) == 0 {
            return page.push(text(fl!("no-results")).size(14)).into();
        }

        if is_tracks {
            let opts = TrackRowOptions {
                tracks: Arc::clone(&self.track_list_arc),
                source: Some(source),
                fallback_icon: list_icon(list),
                subtitles: self.stats_list_notes.clone(),
                ..self.track_row_options()
            };
            return page.push(scrollable_element(self.track_list(opts), self.list_reports_scroll())).into();
        }

        page.push(scrollable_list(self.stats_list_rows(stats, list), self.list_reports_scroll())).into()
    }

    /// The rows of a list of the stats that is not one of tracks: artists,
    /// albums, genres, or what was played from.
    fn stats_list_rows<'a>(
        &'a self,
        stats: &'a crate::tidal::play_stats::ListeningStats,
        list: StatsList,
    ) -> widget::Column<'a, Message, cosmic::Theme> {
        let plays = |plays: u32| fl!("play-count", count = plays);
        let tracks = |tracks: u32| fl!("track-count", count = tracks);
        let icon = list_icon(list);
        let artist = |artist: &crate::tidal::play_stats::ArtistTally, says: String| {
            self.stats_row(
                artist.cover_url.as_deref(),
                icon,
                artist.name.clone(),
                says,
                Message::ShowArtistDetail(artist.artist_id.clone()),
            )
        };
        let mut rows = widget::Column::new().spacing(4).width(Length::Fill);
        match list {
            StatsList::TopArtists | StatsList::NotFollowed => {
                let artists = if list == StatsList::TopArtists { &stats.top_artists } else { &stats.not_followed };
                for tally in artists {
                    rows = rows.push(artist(tally, format!("{} · {}", plays(tally.plays), tracks(tally.tracks))));
                }
            }
            StatsList::Explored => {
                for tally in &stats.explored {
                    rows = rows.push(artist(tally, format!("{} · {}", tracks(tally.tracks), plays(tally.plays))));
                }
            }
            StatsList::Dives => {
                for dive in &stats.dives {
                    let says = format!("{} · {}", tracks(dive.artist.tracks), dive.day.format("%Y-%m-%d"));
                    rows = rows.push(artist(&dive.artist, says));
                }
            }
            StatsList::TopAlbums => {
                for album in &stats.top_albums {
                    let says = counted(&album.artist_name, plays(album.plays));
                    let open = Message::ShowAlbumDetailById(album.album_id.clone());
                    rows = rows.push(self.stats_row(album.cover_url.as_deref(), icon, album.title.clone(), says, open));
                }
            }
            // A genre has no page: its row says what it is and opens nothing.
            StatsList::Genres => {
                for genre in &stats.top_genres {
                    let says = format!("{} · {}", plays(genre.plays), tracks(genre.tracks));
                    let row = stats_row_content(list_symbol(list), genre.name.clone(), says);
                    rows = rows.push(container(row).padding(STATS_ROW_PADDING).width(Length::Fill));
                }
            }
            StatsList::Sources => {
                for source in &stats.sources {
                    rows = rows.push(self.stats_source_row(source));
                }
            }
            // The lists of tracks were drawn above.
            StatsList::MostPlayed | StatsList::Skipped | StatsList::NotFavorites | StatsList::Forgotten => {}
        }
        rows
    }

    /// The row of something that was played from: an album, an artist, a
    /// mix or a playlist, which the row opens.
    fn stats_source_row<'a>(&self, source: &crate::tidal::play_stats::SourceTally) -> Element<'a, Message> {
        let (id, name) = (source.id.clone(), source.name.clone());
        // What it is shows where its cover is not there.
        let (icon, open) = match source.kind {
            PlaybackSourceKind::Album => ("media-optical-symbolic", Message::ShowAlbumDetailById(id)),
            PlaybackSourceKind::Artist => ("system-users-symbolic", Message::ShowArtistDetail(id)),
            PlaybackSourceKind::Mix => ("view-refresh-symbolic", Message::ShowMixDetail(id, name)),
            _ => ("folder-music-symbolic", Message::ShowPlaylistDetail(id, name)),
        };
        self.stats_row(source.cover_url.as_deref(), icon, source.name.clone(), fl!("play-count", count = source.plays), open)
    }
}

// Press the real view's rows with the CPU renderer, as playlists.rs does.
#[cfg(all(test, not(feature = "wgpu")))]
mod tests {
    use crate::cache::Db;
    use crate::cache::plays::{PlaySource, PlayStart};
    use crate::fl;
    use crate::handlers::misc::{stats_limits, track_row};
    use crate::messages::Message;
    use crate::state::{AppModel, ViewState};
    use crate::tidal::models::Track;
    use crate::tidal::play_stats::{ListeningStats, StatsList};
    use crate::views::components::LIST_SCROLL_ID;
    use cosmic::Application;
    use cosmic::iced::core::widget::operation::scrollable::scroll_to;
    use cosmic::iced::core::{Event, Layout, Point, Rectangle, Shell, Size, clipboard, layout, mouse, widget::Tree};
    use cosmic::iced::widget::scrollable::AbsoluteOffset;

    const SIZE: Size = Size::new(380.0, 560.0);

    fn played(n: usize) -> Track {
        Track {
            id: format!("played-{n}"),
            artist_name: "Can".into(),
            artist_id: Some("can".into()),
            album_id: Some("tago".into()),
            album_name: Some("Tago Mago".into()),
            duration: 200,
            ..Default::default()
        }
    }

    /// A model with the stats view open on a database in which six tracks
    /// of one artist and album were played in a day, and with `favourites`
    /// hearted tracks that were never played.
    async fn app(favourites: usize) -> (AppModel, Db) {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        let Ok(db) = Db::open(std::path::Path::new(":memory:")).await else {
            panic!("no database");
        };
        for n in 0..6 {
            play(&db, n, 1_000 + n as i64, None).await;
        }
        let favourites = (0..favourites).map(|n| Track { id: format!("fav-{n}"), duration: 200, ..Default::default() }).collect();
        drop(app.handle_favorite_tracks_loaded(Ok(favourites)));
        app.view_state = ViewState::Stats;
        recount(&mut app, &db).await;
        (app, db)
    }

    /// A play of the `n`th track, heard to its end, from `source` if any:
    /// a kind, with an id and a name made of it.
    async fn play(db: &Db, n: usize, started_at_ms: i64, source: Option<&str>) {
        let source = source.map(|kind| PlaySource { kind: kind.into(), id: format!("{kind}-id"), name: format!("A {kind}") });
        db.put_play_start(&track_row(&played(n)), &PlayStart { started_at_ms, source, ..PlayStart::default() }).await;
        db.put_play_length(&played(n).id, started_at_ms, 200_000).await;
    }

    /// What opening the view does: the database counts, and its answer is
    /// handled.
    async fn recount(app: &mut AppModel, db: &Db) {
        app.handle_stats_loaded(db.play_stats(stats_limits()).await);
    }

    /// What clicks down the page on show at `x` say, the page scrolled a
    /// screen at a time so that all of it is clicked on.
    fn presses_down(app: &AppModel, x: f32) -> Vec<Message> {
        let renderer = cosmic::Renderer::new(cosmic::iced::Font::default(), 14.0.into());
        let viewport = Rectangle::new(Point::ORIGIN, SIZE);
        let mut messages = Vec::new();
        for offset in (0..1600).step_by(400) {
            for y in (0..560).step_by(8) {
                let mut element = match app.view_state {
                    ViewState::StatsList(list) => app.view_stats_list(list),
                    _ => app.view_stats(),
                };
                let mut tree = Tree::new(element.as_widget());
                let node = element.as_widget_mut().layout(&mut tree, &renderer, &layout::Limits::new(Size::ZERO, SIZE));
                let mut scroll = scroll_to(LIST_SCROLL_ID.clone().into(), AbsoluteOffset { x: None, y: Some(offset as f32) });
                element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut scroll);
                for event in [mouse::Event::ButtonPressed(mouse::Button::Left), mouse::Event::ButtonReleased(mouse::Button::Left)]
                {
                    element.as_widget_mut().update(
                        &mut tree,
                        &Event::Mouse(event),
                        Layout::new(&node),
                        mouse::Cursor::Available(Point::new(x, y as f32)),
                        &renderer,
                        &mut clipboard::Null,
                        &mut Shell::new(&mut messages),
                        &viewport,
                    );
                }
            }
        }
        messages
    }

    /// The lists the rows of the stats view open, in the order they are
    /// first met: a page that fits a screen is clicked down more than once.
    fn lists(app: &AppModel) -> Vec<StatsList> {
        let mut lists = Vec::new();
        for message in presses_down(app, 120.0) {
            match message {
                Message::ShowStatsList(list) if !lists.contains(&list) => lists.push(list),
                Message::ShowStatsList(_) => {}
                other => panic!("{other:?}"),
            }
        }
        lists
    }

    #[test]
    fn every_list_has_a_drawing_of_its_own_that_takes_the_themes_colour() {
        let drawings: Vec<&str> =
            StatsList::ALL.iter().map(|list| std::str::from_utf8(super::list_symbol_svg(*list)).unwrap_or_default()).collect();
        for (list, drawing) in StatsList::ALL.iter().zip(&drawings) {
            assert!(drawing.starts_with("<svg ") && drawing.ends_with("</svg>"), "{list:?}");
            // The one colour a symbolic icon is recoloured from.
            assert!(drawing.contains("#232323"), "{list:?}");
            let colours = drawing.matches('#').count();
            assert_eq!(colours, drawing.matches("#232323").count(), "{list:?} has another colour");
            assert_eq!(drawings.iter().filter(|other| other == &drawing).count(), 1, "{list:?} shares its drawing");
        }
    }

    #[tokio::test]
    async fn the_view_has_a_row_for_each_list_with_something_in_it_which_opens_it() {
        // Six tracks of one artist and album, each played once, on one
        // day: nothing was played twice, skipped, or played from anything.
        let (mut app, db) = app(3).await;
        let once = [StatsList::TopArtists, StatsList::TopAlbums, StatsList::Explored, StatsList::Dives, StatsList::Forgotten];
        assert_eq!(lists(&app), once);
        assert_eq!(app.listening_stats.as_ref().map(|stats| stats.len(StatsList::MostPlayed)), Some(0), "once is no ranking");

        // One of them three times more, from a playlist, and another
        // skipped twice: all but the artists not followed, since nobody is.
        for again in 0..3 {
            play(&db, 3, 9_000 + again, Some("playlist")).await;
        }
        for skip in 0..2 {
            db.put_play_start(&track_row(&played(5)), &PlayStart { started_at_ms: 9_500 + skip, ..PlayStart::default() }).await;
            db.put_play_length("played-5", 9_500 + skip, 1_000).await;
        }
        recount(&mut app, &db).await;
        let all_but = |missing: &[StatsList]| -> Vec<StatsList> {
            StatsList::ALL.into_iter().filter(|list| !missing.contains(list)).collect()
        };
        assert_eq!(lists(&app), all_but(&[StatsList::Genres, StatsList::NotFollowed]));
        // The genres are TIDAL's to name: their row is there once it has.
        app.handle_track_genres_loaded([("played-3".to_string(), Some("Krautrock".to_string()))].into());
        assert_eq!(lists(&app), all_but(&[StatsList::NotFollowed]));
        drop(app.handle_profiles_loaded(Ok(vec![crate::tidal::models::Artist { id: "air".into(), ..Default::default() }])));
        assert_eq!(lists(&app), StatsList::ALL);

        // The row is the way in: the list is the view on show after it.
        drop(app.update(Message::ShowStatsList(StatsList::Dives)));
        assert_eq!(app.view_state, ViewState::StatsList(StatsList::Dives));
    }

    #[tokio::test]
    async fn a_list_of_tracks_plays_from_the_row_pressed_and_shuffles_all_of_them() {
        let (mut app, db) = app(60).await;
        app.handle_show_stats_list(StatsList::Forgotten);
        let mut rows = Vec::new();
        for message in presses_down(&app, 120.0) {
            match message {
                Message::PlayTrackList(tracks, index, source) => {
                    assert_eq!(tracks.len(), 60, "a row queues them all");
                    assert_eq!(source.map(|source| source.display_name), Some(fl!("stats-forgotten")));
                    rows.push(index);
                }
                other => panic!("{other:?}"),
            }
        }
        // The screens scrolled through overlap, so a row is met more than once.
        rows.sort_unstable();
        rows.dedup();
        assert!(rows.len() > 30 && rows.first() == Some(&0), "a long list is listed, not cut: {rows:?}");

        // The shuffle button, at the right of the title.
        let shuffled: Vec<usize> = presses_down(&app, 350.0)
            .into_iter()
            .filter_map(|message| match message {
                Message::ShufflePlay(tracks, _) => Some(tracks.len()),
                _ => None,
            })
            .collect();
        assert!(!shuffled.is_empty());
        assert!(shuffled.iter().all(|queued| *queued == 60));

        // A ranking plays as a list too, under its own name.
        drop(app.handle_navigate_back());
        play(&db, 3, 9_000, None).await;
        recount(&mut app, &db).await;
        app.handle_show_stats_list(StatsList::MostPlayed);
        let played: Vec<(Vec<String>, usize, Option<String>)> = presses_down(&app, 120.0)
            .into_iter()
            .filter_map(|message| match message {
                Message::PlayTrackList(tracks, index, source) => {
                    Some((tracks.iter().map(|track| track.id.clone()).collect(), index, source.map(|source| source.display_name)))
                }
                _ => None,
            })
            .collect();
        assert!(!played.is_empty());
        assert!(played.iter().all(|row| *row == (vec!["played-3".to_string()], 0, Some(fl!("stats-most-played")))));
    }

    #[tokio::test]
    async fn the_rows_of_the_other_lists_open_what_they_name() {
        let (mut app, db) = app(0).await;
        for (n, kind) in ["playlist", "mix", "album", "artist", "track_radio"].into_iter().enumerate() {
            play(&db, n, 9_000 + n as i64, Some(kind)).await;
        }
        drop(app.handle_profiles_loaded(Ok(vec![crate::tidal::models::Artist { id: "air".into(), ..Default::default() }])));
        recount(&mut app, &db).await;
        app.handle_track_genres_loaded([("played-0".to_string(), Some("Krautrock".to_string()))].into());
        let mut opened = |list: StatsList| -> Vec<String> {
            app.handle_show_stats_list(list);
            let mut opened: Vec<String> = presses_down(&app, 120.0)
                .into_iter()
                .map(|message| match message {
                    Message::ShowArtistDetail(id) => format!("artist {id}"),
                    Message::ShowAlbumDetailById(id) => format!("album {id}"),
                    Message::ShowPlaylistDetail(id, name) => format!("playlist {id} {name}"),
                    Message::ShowMixDetail(id, name) => format!("mix {id} {name}"),
                    other => panic!("{other:?}"),
                })
                .collect();
            drop(app.handle_navigate_back());
            opened.sort();
            opened.dedup();
            opened
        };
        for artists in [StatsList::TopArtists, StatsList::Explored, StatsList::Dives, StatsList::NotFollowed] {
            assert_eq!(opened(artists), ["artist can"], "{artists:?}");
        }
        assert_eq!(opened(StatsList::TopAlbums), ["album tago"]);
        // A genre has no page: its rows are there, and say nothing.
        assert_eq!(opened(StatsList::Genres), [] as [&str; 0]);
        // What was played from a track's radio has no page to open.
        assert_eq!(
            opened(StatsList::Sources),
            ["album album-id", "artist artist-id", "mix mix-id A mix", "playlist playlist-id A playlist"]
        );
    }

    #[tokio::test]
    async fn with_nothing_played_or_nothing_counted_yet_there_are_no_rows() {
        // Favourites alone are not stats: the page says there is no history.
        let (mut unplayed, db) = app(3).await;
        db.clear_plays().await;
        recount(&mut unplayed, &db).await;
        assert!(unplayed.listening_stats.as_ref().is_some_and(ListeningStats::is_empty));
        assert!(presses_down(&unplayed, 120.0).is_empty());

        // A list come back to after what was in it is gone has no rows,
        // and nothing to shuffle.
        let (mut app, _db) = app(3).await;
        app.handle_show_stats_list(StatsList::Forgotten);
        drop(app.handle_favorite_tracks_loaded(Ok(Vec::new())));
        assert!(presses_down(&app, 120.0).is_empty());
        assert!(presses_down(&app, 350.0).is_empty());

        // And before the database has answered, the pages only say they wait.
        app.listening_stats = None;
        assert!(presses_down(&app, 120.0).is_empty());
        app.view_state = ViewState::Stats;
        assert!(presses_down(&app, 120.0).is_empty());
    }
}
