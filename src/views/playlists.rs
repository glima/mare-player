// SPDX-License-Identifier: GPL-3.0-only

//! Playlist views for Maré Player.
//!
//! This module contains the playlist list view and playlist detail view.
//! The detail view of a playlist the user created can delete it, once they
//! confirm; that of anyone else's has a heart, which makes it a favourite.
//! The list view holds the user's playlists and their favourites, A–Z or by
//! date (created, or made a favourite), with the same sort buttons as the
//! other favourites.

use std::sync::Arc;

use crate::fl;
use cosmic::Element;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, text};

use crate::messages::Message;
use crate::state::AppModel;
use crate::views::components::{
    TrackRowOptions, back_button, fading_header_title, favorite_icon_handle, scrollable_element, scrollable_list, sort_buttons,
};

impl AppModel {
    /// Render the playlists list view.
    pub fn view_playlists(&self) -> Element<'_, Message> {
        let header = widget::Row::new()
            .push(back_button(Message::ShowMain))
            .push(text(fl!("playlists")).size(18))
            .spacing(8)
            .align_y(Alignment::Center);

        let content: Element<'_, Message> = if self.user_playlists.is_empty() {
            if self.is_loading {
                text(fl!("loading-playlists")).size(14).into()
            } else {
                widget::Column::new()
                    .push(text(fl!("no-playlists-found")).size(14))
                    .push(button::text(fl!("refresh")).on_press(Message::LoadPlaylists))
                    .spacing(8)
                    .into()
            }
        } else {
            let playlist_items: Vec<Element<'_, Message>> = self
                .user_playlists
                .iter()
                .map(|p| self.playlist_row(p, Message::ShowPlaylistDetail(p.uuid.clone(), p.title.clone())))
                .collect();

            scrollable_list(widget::Column::with_children(playlist_items).spacing(4), self.list_reports_scroll())
        };

        let mut col = widget::Column::new().push(header).spacing(12).padding(12).width(Length::Fill);
        if !self.user_playlists.is_empty() {
            col = col.push(sort_buttons(self.config.playlists_sort, fl!("sort-date-added"), Message::SortPlaylists));
        }
        col.push(content).into()
    }

    /// Render the playlist detail view showing tracks in a playlist.
    pub fn view_playlist_detail(&self) -> Element<'_, Message> {
        let fallback_playlist = fl!("fallback-playlist");
        let title = self.selected_playlist_name.as_deref().unwrap_or(&fallback_playlist);

        // Someone else's playlist has a heart, as an album does; the user's
        // own has the delete button instead.
        let favorite = self.selected_playlist_uuid.as_deref().filter(|uuid| !self.owns_playlist(uuid)).map(|uuid| {
            let is_favorite = self.is_favorite_playlist(uuid);
            let tooltip = if is_favorite { fl!("tooltip-remove-from-favorites") } else { fl!("tooltip-add-to-favorites") };
            button::icon(favorite_icon_handle(is_favorite))
                .tooltip(tooltip)
                .on_press(Message::ToggleFavoritePlaylist(uuid.to_string(), title.to_string()))
                .padding(4)
        });

        let header = widget::Row::new()
            .push(back_button(Message::NavigateBack))
            .push(fading_header_title(title))
            .push_maybe(favorite)
            .push(
                button::icon(widget::icon::from_name("media-playlist-shuffle-symbolic"))
                    .tooltip(fl!("tooltip-shuffle-play"))
                    .on_press_maybe(if self.track_list_arc.is_empty() {
                        None
                    } else {
                        Some(Message::ShufflePlay(
                            Arc::clone(&self.track_list_arc),
                            match (&self.selected_playlist_uuid, &self.selected_playlist_name) {
                                (Some(uuid), Some(name)) => {
                                    Some(crate::tidal::models::PlaybackSource::playlist(uuid.clone(), name.clone()))
                                }
                                _ => None,
                            },
                        ))
                    })
                    .padding(4),
            )
            .push_maybe(self.selected_playlist_uuid.as_deref().filter(|uuid| self.owns_playlist(uuid)).map(|_| {
                button::icon(widget::icon::from_name("edit-delete-symbolic"))
                    .tooltip(fl!("delete-playlist"))
                    .on_press(Message::AskDeletePlaylist)
                    .padding(4)
            }))
            .spacing(8)
            .align_y(Alignment::Center);

        // Deleting can't be undone, so it asks first.
        let confirm_delete =
            self.confirm_delete_playlist.as_ref().filter(|uuid| self.selected_playlist_uuid.as_ref() == Some(*uuid)).map(
                |_| -> Element<'_, Message> {
                    widget::container(
                        widget::Column::new()
                            .push(text(fl!("delete-playlist-confirm", playlist = title.to_string())).size(13))
                            .push(
                                widget::Row::new()
                                    .push(widget::space::horizontal())
                                    .push(button::standard(fl!("cancel")).on_press(Message::CancelDeletePlaylist))
                                    .push(button::destructive(fl!("delete")).on_press(Message::DeletePlaylist))
                                    .spacing(8),
                            )
                            .spacing(8),
                    )
                    .padding(12)
                    .class(cosmic::theme::Container::Card)
                    .into()
                },
            );

        let tracks_content: Element<'_, Message> = if self.is_loading {
            text(fl!("loading-tracks")).size(14).into()
        } else if self.selected_playlist_tracks.is_empty() {
            text(fl!("no-tracks-playlist")).size(14).into()
        } else {
            let source = match (&self.selected_playlist_uuid, &self.selected_playlist_name) {
                (Some(uuid), Some(name)) => Some(crate::tidal::models::PlaybackSource::playlist(uuid.clone(), name.clone())),
                _ => None,
            };
            let opts = TrackRowOptions { tracks: Arc::clone(&self.track_list_arc), source, ..self.track_row_options() };

            let track_list = self.track_list(opts);

            scrollable_element(track_list, self.list_reports_scroll())
        };

        widget::Column::new()
            .push(header)
            .push_maybe(confirm_delete)
            .push(tracks_content)
            .spacing(12)
            .padding(12)
            .width(Length::Fill)
            .into()
    }
}

// Press the real views' buttons with the CPU renderer, as rows.rs does.
#[cfg(all(test, not(feature = "wgpu")))]
mod tests {
    use crate::messages::Message;
    use crate::state::{AddToPlaylist, AppModel, ViewState};
    use crate::tidal::models::Playlist;
    use cosmic::Application;
    use cosmic::Element;
    use cosmic::iced::core::{Event, Layout, Point, Rectangle, Shell, Size, clipboard, layout, mouse, widget::Tree};

    const SIZE: Size = Size::new(380.0, 560.0);

    /// One playlist of the user's own and one they made a favourite.
    fn app() -> AppModel {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        app.is_loading = false;
        app.user_playlists = vec![
            Playlist { uuid: "own".into(), title: "Own".into(), is_user_playlist: true, ..Default::default() },
            Playlist { uuid: "fav".into(), title: "Fav".into(), ..Default::default() },
        ];
        app
    }

    /// What a click at each of `points` says, each on a fresh copy of the view.
    fn presses<'a>(view: impl Fn() -> Element<'a, Message>, points: impl Iterator<Item = Point>) -> Vec<Message> {
        let renderer = cosmic::Renderer::new(cosmic::iced::Font::default(), 14.0.into());
        let viewport = Rectangle::new(Point::ORIGIN, SIZE);
        let mut messages = Vec::new();
        for point in points {
            let mut element = view();
            let mut tree = Tree::new(element.as_widget());
            let node = element.as_widget_mut().layout(&mut tree, &renderer, &layout::Limits::new(Size::ZERO, SIZE));
            for event in [mouse::Event::ButtonPressed(mouse::Button::Left), mouse::Event::ButtonReleased(mouse::Button::Left)] {
                element.as_widget_mut().update(
                    &mut tree,
                    &Event::Mouse(event),
                    Layout::new(&node),
                    mouse::Cursor::Available(point),
                    &renderer,
                    &mut clipboard::Null,
                    &mut Shell::new(&mut messages),
                    &viewport,
                );
            }
        }
        messages
    }

    /// The buttons in the header of the open playlist's page, left to right.
    fn header_buttons(app: &AppModel) -> Vec<String> {
        let across = (0..380).step_by(6).map(|x| Point::new(x as f32, 26.0));
        let mut said: Vec<String> = presses(|| app.view_playlist_detail(), across)
            .into_iter()
            .map(|message| match message {
                Message::ToggleFavoritePlaylist(uuid, title) => format!("favourite {uuid} {title}"),
                Message::AskDeletePlaylist => "delete".into(),
                Message::NavigateBack => "back".into(),
                other => format!("{other:?}"),
            })
            .collect();
        said.dedup();
        said
    }

    fn open(app: &mut AppModel, uuid: &str, title: &str) {
        app.view_state = ViewState::PlaylistDetail;
        app.selected_playlist_uuid = Some(uuid.into());
        app.selected_playlist_name = Some(title.into());
    }

    #[tokio::test]
    async fn someone_elses_playlist_has_a_heart_and_the_users_own_a_delete_button() {
        let mut app = app();
        // Found in search, in nobody's list yet; and one already a favourite.
        open(&mut app, "found", "Found");
        assert_eq!(header_buttons(&app), ["back", "favourite found Found"]);
        open(&mut app, "fav", "Fav");
        assert_eq!(header_buttons(&app), ["back", "favourite fav Fav"]);

        open(&mut app, "own", "Own");
        assert_eq!(header_buttons(&app), ["back", "delete"]);
    }

    #[tokio::test]
    async fn the_picker_offers_only_the_users_own_playlists() {
        let mut app = app();
        app.view_state = ViewState::AddToPlaylist;
        app.add_to_playlist = Some(AddToPlaylist::default());
        let down = (0..560).step_by(8).map(|y| Point::new(120.0, y as f32));
        let mut offered: Vec<String> = presses(|| app.view_add_to_playlist(), down)
            .into_iter()
            .filter_map(|message| match message {
                Message::AddToPlaylist(uuid) => Some(uuid),
                _ => None,
            })
            .collect();
        offered.dedup();
        assert_eq!(offered, ["own"]);
    }
}
