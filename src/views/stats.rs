// SPDX-License-Identifier: GPL-3.0-only

//! Listening stats view for Maré Player.
//!
//! Draws [`AppModel::listening_stats`], which the database counted from
//! the plays it keeps ([`crate::tidal::play_stats`]): the totals, a chart
//! of the hours of the day, the tracks played most, the artists most
//! explored, the days spent on one artist, and the favourite tracks not
//! played here for a while. The artists open their pages and the tracks
//! play.
//!
//! Every section is short (a handful of rows), so the page is an ordinary
//! scrolled column. The list of forgotten favourites can be long, and is
//! the one that is cut: [`FORGOTTEN_ROWS`] of them are drawn, the count
//! beside the heading says how many there are, and playing or shuffling
//! queues them all.

use std::sync::Arc;

use cosmic::Element;
use cosmic::iced::widget::text::Wrapping;
use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, button, container, text};

use crate::fl;
use crate::messages::Message;
use crate::state::AppModel;
use crate::tidal::models::PlaybackSource;
use crate::tidal::play_stats::{ArtistTally, ListeningStats};
use crate::views::components::rows::{build_thumbnail, build_track_row};
use crate::views::components::{TrackRowOptions, back_button, fading_text_column, list_item, scrollable_list};

/// How many forgotten favourites are drawn. All of them are queued.
pub(crate) const FORGOTTEN_ROWS: usize = 20;

/// Height of the tallest bar of the hours chart, in pixels.
const CHART_HEIGHT: f32 = 56.0;

/// How see-through the bars are, but for the busiest hour's.
const QUIET_BAR_ALPHA: f32 = 0.4;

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

impl AppModel {
    /// A row for an artist of the stats, with `detail` under the name, that
    /// opens the artist's page.
    fn stats_artist_row<'a>(&self, artist: &ArtistTally, detail: String) -> Element<'a, Message> {
        let row = widget::Row::new()
            .push(build_thumbnail(&self.loaded_images, artist.cover_url.as_deref(), "system-users-symbolic"))
            .push(fading_text_column(vec![
                text(artist.name.clone()).size(13).wrapping(Wrapping::None).into(),
                text(detail).size(11).wrapping(Wrapping::None).into(),
            ]))
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        list_item(row, Message::ShowArtistDetail(artist.artist_id.clone()), 6)
    }

    /// Render the listening stats view.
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
            sections = sections.push(heading(fl!("stats-clock"))).push(hours_chart(stats));
        }

        // --- what, most often ---
        if !stats.most_played.is_empty() {
            sections = sections.push(heading(fl!("stats-most-played")));
            let opts = TrackRowOptions {
                tracks: Arc::clone(&stats.most_played),
                source: Some(PlaybackSource::ad_hoc(fl!("stats-most-played"))),
                ..self.track_row_options()
            };
            for (index, track) in stats.most_played.iter().enumerate() {
                sections = sections.push(build_track_row(&self.loaded_images, track, index, &opts));
            }
        }

        // --- whom ---
        if !stats.top_artists.is_empty() {
            sections = sections.push(heading(fl!("stats-top-artists")));
            for artist in &stats.top_artists {
                sections = sections.push(self.stats_artist_row(artist, fl!("track-count", count = artist.tracks)));
            }
        }
        if !stats.dives.is_empty() {
            sections = sections.push(heading(fl!("stats-dives")));
            for dive in &stats.dives {
                let detail = format!("{} · {}", fl!("track-count", count = dive.artist.tracks), dive.day.format("%Y-%m-%d"));
                sections = sections.push(self.stats_artist_row(&dive.artist, detail));
            }
        }

        // --- the favourites left behind ---
        if !stats.forgotten.is_empty() {
            let source = PlaybackSource::ad_hoc(fl!("stats-forgotten"));
            sections = sections.push(
                widget::Row::new()
                    .push(heading(format!("{} ({})", fl!("stats-forgotten"), stats.forgotten.len())))
                    .push(widget::space::horizontal())
                    .push(
                        button::icon(widget::icon::from_name("media-playlist-shuffle-symbolic"))
                            .tooltip(fl!("tooltip-shuffle-play"))
                            .on_press(Message::ShufflePlay(Arc::clone(&stats.forgotten), Some(source.clone())))
                            .padding(4),
                    )
                    .align_y(Alignment::End),
            );
            let opts = TrackRowOptions {
                tracks: Arc::clone(&stats.forgotten),
                source: Some(source),
                fallback_icon: "emblem-favorite-symbolic",
                ..self.track_row_options()
            };
            for (index, track) in stats.forgotten.iter().take(FORGOTTEN_ROWS).enumerate() {
                sections = sections.push(build_track_row(&self.loaded_images, track, index, &opts));
            }
        }

        page.push(scrollable_list(sections, self.list_reports_scroll())).into()
    }
}

// Press the real view's rows with the CPU renderer, as playlists.rs does.
#[cfg(all(test, not(feature = "wgpu")))]
mod tests {
    use super::FORGOTTEN_ROWS;
    use crate::cache::Db;
    use crate::cache::plays::PlayStart;
    use crate::fl;
    use crate::handlers::misc::{stats_limits, track_row};
    use crate::messages::Message;
    use crate::state::{AppModel, ViewState};
    use crate::tidal::models::Track;
    use crate::tidal::play_stats::ListeningStats;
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
            duration: 200,
            ..Default::default()
        }
    }

    /// A model with the stats view open on a database in which six tracks
    /// of one artist were played in a day, and with `favourites` hearted
    /// tracks that were never played.
    async fn app(favourites: usize) -> (AppModel, Db) {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        let Ok(db) = Db::open(std::path::Path::new(":memory:")).await else {
            panic!("no database");
        };
        for n in 0..6 {
            play(&db, n, 1_000 + n as i64).await;
        }
        app.user_favorite_tracks =
            (0..favourites).map(|n| Track { id: format!("fav-{n}"), duration: 200, ..Default::default() }).collect();
        app.view_state = ViewState::Stats;
        recount(&mut app, &db).await;
        (app, db)
    }

    /// A play of the `n`th track, heard to its end.
    async fn play(db: &Db, n: usize, started_at_ms: i64) {
        db.put_play_start(&track_row(&played(n)), &PlayStart { started_at_ms, ..PlayStart::default() }).await;
        db.put_play_length(&played(n).id, started_at_ms, 200_000).await;
    }

    /// What opening the view does: the database counts, and its answer is
    /// handled.
    async fn recount(app: &mut AppModel, db: &Db) {
        app.handle_stats_loaded(db.play_stats(stats_limits()).await);
    }

    /// What clicks down the page at `x` say, the page scrolled a screen at a
    /// time so that all of it is clicked on.
    fn presses_down(app: &AppModel, x: f32) -> Vec<Message> {
        let renderer = cosmic::Renderer::new(cosmic::iced::Font::default(), 14.0.into());
        let viewport = Rectangle::new(Point::ORIGIN, SIZE);
        let mut messages = Vec::new();
        for offset in (0..1600).step_by(400) {
            for y in (0..560).step_by(8) {
                let mut element = app.view_stats();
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

    #[tokio::test]
    async fn the_artists_open_their_pages_and_the_forgotten_favourites_play() {
        let (app, _db) = app(FORGOTTEN_ROWS + 5).await;
        let mut artists = Vec::new();
        let mut rows = Vec::new();
        for message in presses_down(&app, 120.0) {
            match message {
                Message::ShowArtistDetail(id) => artists.push(id),
                Message::PlayTrackList(tracks, index, source) => {
                    assert_eq!(tracks.len(), FORGOTTEN_ROWS + 5, "a row queues them all, not only those drawn");
                    assert_eq!(source.map(|source| source.display_name), Some(fl!("stats-forgotten")));
                    rows.push(index);
                }
                other => panic!("{other:?}"),
            }
        }
        // Once as the most explored artist, once as a dive.
        artists.dedup();
        assert_eq!(artists, ["can"]);
        // The screens scrolled through overlap, so a row is met more than once.
        rows.sort_unstable();
        rows.dedup();
        assert_eq!(rows, (0..FORGOTTEN_ROWS).collect::<Vec<_>>(), "only the first of them are drawn");

        // The shuffle button, at the right of the heading.
        let shuffled: Vec<usize> = presses_down(&app, 350.0)
            .into_iter()
            .filter_map(|message| match message {
                Message::ShufflePlay(tracks, _) => Some(tracks.len()),
                _ => None,
            })
            .collect();
        assert!(!shuffled.is_empty());
        assert!(shuffled.iter().all(|queued| *queued == FORGOTTEN_ROWS + 5));
    }

    #[tokio::test]
    async fn the_most_played_are_listed_once_a_track_was_played_twice_and_play() {
        let (mut app, db) = app(0).await;
        assert!(
            presses_down(&app, 120.0).iter().all(|message| matches!(message, Message::ShowArtistDetail(_))),
            "once is no ranking"
        );

        play(&db, 3, 9_000).await;
        recount(&mut app, &db).await;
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
    async fn with_nothing_forgotten_nothing_played_or_nothing_counted_yet_those_rows_are_not_there() {
        let (mut nothing_forgotten, _db) = app(0).await;
        assert!(presses_down(&nothing_forgotten, 120.0).iter().all(|message| matches!(message, Message::ShowArtistDetail(_))));
        assert!(presses_down(&nothing_forgotten, 350.0).iter().all(|message| matches!(message, Message::ShowArtistDetail(_))));

        // Favourites alone are not stats: the page says there is no history.
        let (mut unplayed, db) = app(3).await;
        db.clear_plays().await;
        recount(&mut unplayed, &db).await;
        assert!(unplayed.listening_stats.as_ref().is_some_and(ListeningStats::is_empty));
        assert!(presses_down(&unplayed, 120.0).is_empty());

        // And before the database has answered, the page only says it waits.
        nothing_forgotten.listening_stats = None;
        assert!(presses_down(&nothing_forgotten, 120.0).is_empty());
    }
}
