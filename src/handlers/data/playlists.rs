// SPDX-License-Identifier: GPL-3.0-only

//! Handlers that change the user's playlists, for Maré Player.
//!
//! **Adding.** The "Add to playlist" picker adds a track or video to one of the user's playlists, or to a
//! new one, private or public as the user picks. An item already in the
//! playlist is left alone. The picker closes as soon as a choice is made;
//! the result arrives as a brief message, and the playlists are reloaded so
//! their counts, covers and any new playlist show up.
//!
//! **Deleting.** A playlist the user created can be deleted from its page,
//! after they confirm. It leaves the list once TIDAL has deleted it.
//!
//! **Favouriting.** A playlist someone else made can be made a favourite from
//! its page, which lists it with the user's own, and taken out again. The
//! user's own are not favourites: they are theirs to delete.

use cosmic::prelude::*;

use crate::messages::Message;
use crate::state::{AddToPlaylist, AppModel, ViewState};
use crate::tidal::models::{Playlist, Track};

/// A finished add: which playlist, and whether the item went in (`false`:
/// it was already there).
#[derive(Debug, Clone)]
pub struct PlaylistAdd {
    /// The playlist's title, for the note that says where the item went.
    pub title: String,
    /// The playlist's UUID.
    pub uuid: String,
    /// Whether the item was added; `false` if it was already in the playlist.
    pub added: bool,
}

impl AppModel {
    /// Open the picker for `track`. Opened from a playlist (or from a view
    /// reached from one), it leaves that playlist out.
    pub fn handle_show_add_to_playlist(&mut self, track: Track) -> Task<cosmic::Action<Message>> {
        // Reopened from its own now-playing bar, the picker just switches
        // track instead of stacking another copy of itself.
        if self.view_state != ViewState::AddToPlaylist {
            self.push_nav();
        }
        let in_playlist = self.nav_stack.iter().any(|entry| entry.view == ViewState::PlaylistDetail);
        let exclude = if in_playlist { self.selected_playlist_uuid.clone() } else { None };
        self.add_to_playlist = Some(AddToPlaylist { track, exclude, ..Default::default() });
        self.view_state = ViewState::AddToPlaylist;
        if !self.user_playlists.is_empty() {
            return Task::none();
        }
        self.is_loading = true;
        Task::batch([
            self.read_view_cache::<Vec<crate::tidal::models::Playlist>, _>("library:playlists", |p| {
                Message::PlaylistsLoaded(Ok(p))
            }),
            self.load_playlists(),
        ])
    }

    /// The name typed for a new playlist, kept while the picker is open.
    pub fn handle_new_playlist_name_changed(&mut self, name: String) {
        if let Some(picker) = &mut self.add_to_playlist {
            picker.new_name = name;
        }
    }

    /// Whether a new playlist is to be public, kept while the picker is open.
    pub fn handle_new_playlist_public_changed(&mut self, public: bool) {
        if let Some(picker) = &mut self.add_to_playlist {
            picker.new_public = public;
        }
    }

    /// Add the picker's item to the playlist `uuid` and close the picker.
    pub fn handle_add_to_playlist(&mut self, uuid: String) -> Task<cosmic::Action<Message>> {
        let Some(picker) = self.add_to_playlist.take() else {
            return Task::none();
        };
        let title = self.user_playlists.iter().find(|p| p.uuid == uuid).map(|p| p.title.clone()).unwrap_or_default();
        let client = self.tidal_client.clone();
        let add = Task::perform(
            async move {
                let client = client.lock().await;
                let added = client.add_to_playlist(&uuid, &picker.track).await.map_err(|e| e.to_string())?;
                Ok(PlaylistAdd { title, uuid, added })
            },
            |result| cosmic::Action::App(Message::AddedToPlaylist(result)),
        );
        Task::batch([self.handle_navigate_back(), add])
    }

    /// Create the picker's new playlist with its item in it and close the
    /// picker. Does nothing until the playlist has a name.
    pub fn handle_create_playlist_with_track(&mut self) -> Task<cosmic::Action<Message>> {
        let Some(title) = self.add_to_playlist.as_ref().map(|p| p.new_name.trim().to_string()) else {
            return Task::none();
        };
        if title.is_empty() {
            return Task::none();
        }
        let Some(picker) = self.add_to_playlist.take() else {
            return Task::none();
        };
        let client = self.tidal_client.clone();
        let create = Task::perform(
            async move {
                let client = client.lock().await;
                let uuid = client.create_playlist(&title, picker.new_public).await.map_err(|e| e.to_string())?;
                let added = client.add_to_playlist(&uuid, &picker.track).await.map_err(|e| e.to_string())?;
                Ok(PlaylistAdd { title, uuid, added })
            },
            |result| cosmic::Action::App(Message::AddedToPlaylist(result)),
        );
        Task::batch([self.handle_navigate_back(), create])
    }

    /// Report an add, and reload the playlists unless nothing changed. A
    /// failure reloads them too: creating may have worked before adding
    /// failed.
    pub fn handle_added_to_playlist(&mut self, result: Result<PlaylistAdd, String>) -> Task<cosmic::Action<Message>> {
        let note = match result {
            Ok(PlaylistAdd { title, added: false, .. }) => {
                return self.show_note(crate::fl!("already-in-playlist", playlist = title));
            }
            Ok(PlaylistAdd { title, uuid, added: true }) => {
                // The 2×2 cover grid comes from the first tracks, so a short
                // playlist's grid may change: drop it to have it redrawn.
                self.playlist_thumbnails.remove(&uuid);
                self.show_note(crate::fl!("added-to-playlist", playlist = title))
            }
            Err(e) => {
                tracing::error!("Failed to add to playlist: {}", e);
                self.error_message = Some(format!("Failed to add to playlist: {}", e));
                Task::none()
            }
        };
        Task::batch([note, self.load_playlists()])
    }

    /// Whether `uuid` is a playlist the user created, and so can delete.
    pub(crate) fn owns_playlist(&self, uuid: &str) -> bool {
        self.user_playlists.iter().any(|p| p.uuid == uuid && p.is_user_playlist)
    }

    /// Whether `uuid` is someone else's playlist that the user made a
    /// favourite: one in their list that they did not create.
    pub(crate) fn is_favorite_playlist(&self, uuid: &str) -> bool {
        self.user_playlists.iter().any(|p| p.uuid == uuid && !p.is_user_playlist)
    }

    /// Make the playlist `uuid` a favourite, or stop it being one. Does
    /// nothing for a playlist the user created.
    pub fn handle_toggle_favorite_playlist(&self, uuid: String, title: String) -> Task<cosmic::Action<Message>> {
        if self.owns_playlist(&uuid) {
            return Task::none();
        }
        let is_favorite = self.is_favorite_playlist(&uuid);
        let client = self.tidal_client.clone();
        Task::perform(
            async move {
                let client = client.lock().await;
                let toggled = if is_favorite {
                    client.remove_favorite_playlist(&uuid).await
                } else {
                    client.add_favorite_playlist(&uuid).await
                };
                toggled.map(|()| (uuid, title, !is_favorite)).map_err(|e| e.to_string())
            },
            |result| cosmic::Action::App(Message::FavoritePlaylistToggled(result)),
        )
    }

    /// List a playlist that became a favourite, or drop one that stopped
    /// being one; or report why neither happened.
    ///
    /// A new favourite is listed at once by its title alone, so its heart
    /// fills, and the playlists are reloaded for the rest of it (its
    /// creator, counts and cover).
    pub fn handle_favorite_playlist_toggled(
        &mut self,
        result: Result<(String, String, bool), String>,
    ) -> Task<cosmic::Action<Message>> {
        match result {
            Ok((uuid, title, true)) => {
                if !self.user_playlists.iter().any(|p| p.uuid == uuid) {
                    let added_at = Some(crate::handlers::data::favorites::now_ms());
                    self.user_playlists.push(Playlist { uuid, title, added_at, ..Default::default() });
                    self.sort_user_playlists();
                }
                self.load_playlists()
            }
            Ok((uuid, _, false)) => {
                self.user_playlists.retain(|p| p.uuid != uuid || p.is_user_playlist);
                Task::none()
            }
            Err(e) => {
                tracing::error!("Failed to update playlist favorite: {}", e);
                self.error_message = Some(format!("Failed to update playlist favorite: {}", e));
                Task::none()
            }
        }
    }

    /// Delete the playlist awaiting confirmation, leaving its page.
    pub fn handle_delete_playlist(&mut self) -> Task<cosmic::Action<Message>> {
        let Some(uuid) = self.confirm_delete_playlist.take() else {
            return Task::none();
        };
        if !self.owns_playlist(&uuid) {
            return Task::none();
        }
        let title = self.user_playlists.iter().find(|p| p.uuid == uuid).map(|p| p.title.clone()).unwrap_or_default();
        let leave = if self.view_state == ViewState::PlaylistDetail && self.selected_playlist_uuid.as_ref() == Some(&uuid) {
            self.handle_navigate_back()
        } else {
            Task::none()
        };
        let client = self.tidal_client.clone();
        let delete = Task::perform(
            async move {
                let client = client.lock().await;
                client.delete_playlist(&uuid).await.map_err(|e| e.to_string())?;
                Ok((uuid, title))
            },
            |result| cosmic::Action::App(Message::PlaylistDeleted(result)),
        );
        Task::batch([leave, delete])
    }

    /// Drop a deleted playlist from the list, or report why it wasn't.
    pub fn handle_playlist_deleted(&mut self, result: Result<(String, String), String>) -> Task<cosmic::Action<Message>> {
        match result {
            Ok((uuid, title)) => {
                self.user_playlists.retain(|p| p.uuid != uuid);
                self.playlist_thumbnails.remove(&uuid);
                self.show_note(crate::fl!("deleted-playlist", playlist = title))
            }
            Err(e) => {
                tracing::error!("Failed to delete playlist: {}", e);
                self.error_message = Some(format!("Failed to delete playlist: {}", e));
                Task::none()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PlaylistAdd;
    use crate::state::{AppModel, ViewState};
    use crate::tidal::models::{Playlist, Track};
    use cosmic::Application;

    fn app() -> AppModel {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        app.user_playlists =
            ["a", "b"].map(|uuid| Playlist { uuid: uuid.into(), title: uuid.to_uppercase(), ..Default::default() }).into();
        app
    }

    fn track() -> Track {
        Track { id: "t1".into(), title: "Song".into(), ..Default::default() }
    }

    #[tokio::test]
    async fn the_picker_leaves_out_the_playlist_it_was_opened_from() {
        let mut app = app();
        app.view_state = ViewState::Playlists;
        drop(app.handle_show_playlist_detail("a".into(), "A".into()));
        drop(app.handle_show_add_to_playlist(track()));
        assert_eq!(app.view_state, ViewState::AddToPlaylist);
        assert_eq!(app.add_to_playlist.as_ref().unwrap().exclude.as_deref(), Some("a"));
        // Reopening it for another track doesn't stack a second picker.
        drop(app.handle_show_add_to_playlist(Track { id: "t2".into(), ..track() }));
        assert_eq!(
            app.nav_stack.iter().map(|e| e.view.clone()).collect::<Vec<_>>(),
            [ViewState::Playlists, ViewState::PlaylistDetail]
        );
        assert_eq!(app.add_to_playlist.as_ref().unwrap().track.id, "t2");

        // Out of the playlist, the last one opened is offered again.
        drop(app.handle_navigate_back());
        drop(app.handle_navigate_back());
        drop(app.handle_show_add_to_playlist(track()));
        assert_eq!(app.add_to_playlist.as_ref().unwrap().exclude, None);
    }

    #[tokio::test]
    async fn picking_closes_the_picker_and_a_new_playlist_needs_a_name() {
        let mut app = app();
        app.view_state = ViewState::FavoriteTracks;
        drop(app.handle_show_add_to_playlist(track()));
        drop(app.handle_create_playlist_with_track());
        assert_eq!(app.view_state, ViewState::AddToPlaylist, "no name, no playlist");
        app.add_to_playlist.as_mut().unwrap().new_name = "  ".into();
        drop(app.handle_create_playlist_with_track());
        assert_eq!(app.view_state, ViewState::AddToPlaylist, "a blank name isn't a name");

        drop(app.handle_add_to_playlist("b".into()));
        assert_eq!(app.view_state, ViewState::FavoriteTracks);
        assert!(app.add_to_playlist.is_none());
    }

    #[tokio::test]
    async fn the_result_is_reported() {
        let mut app = app();
        let done = |added| Ok(PlaylistAdd { title: "B".into(), uuid: "b".into(), added });
        drop(app.handle_added_to_playlist(done(false)));
        assert!(app.note.as_deref().unwrap().contains("B"));
        drop(app.handle_added_to_playlist(done(true)));
        assert!(app.note.as_deref().unwrap().contains("B"));
        drop(app.handle_added_to_playlist(Err("HTTP 412".into())));
        assert_eq!(app.error_message.as_deref(), Some("Failed to add to playlist: HTTP 412"));
    }

    #[tokio::test]
    async fn only_own_playlists_are_deleted_and_only_once_confirmed() {
        let mut app = app();
        app.user_playlists[1].is_user_playlist = true;
        app.view_state = ViewState::Search;
        // Someone else's playlist, found in search: never deleted.
        drop(app.handle_show_playlist_detail("theirs".into(), "Theirs".into()));
        assert!(!app.owns_playlist("theirs"));
        app.confirm_delete_playlist = Some("theirs".into());
        drop(app.handle_delete_playlist());
        assert_eq!(app.view_state, ViewState::PlaylistDetail, "nothing to delete");

        // Unconfirmed, nothing happens; another playlist forgets the question.
        drop(app.handle_navigate_back());
        drop(app.handle_show_playlist_detail("b".into(), "B".into()));
        drop(app.handle_delete_playlist());
        assert_eq!(app.view_state, ViewState::PlaylistDetail);
        app.confirm_delete_playlist = Some("b".into());
        drop(app.handle_navigate_back());
        drop(app.handle_show_playlist_detail("b".into(), "B".into()));
        assert_eq!(app.confirm_delete_playlist, None);

        // Confirmed: the page closes, and the playlist goes once TIDAL agrees.
        app.confirm_delete_playlist = Some("b".into());
        drop(app.handle_delete_playlist());
        assert_eq!(app.view_state, ViewState::Search);
        assert!(app.owns_playlist("b"), "still listed until TIDAL has deleted it");
        drop(app.handle_playlist_deleted(Err("HTTP 500".into())));
        assert!(app.owns_playlist("b"));
        drop(app.handle_playlist_deleted(Ok(("b".into(), "B".into()))));
        assert!(!app.user_playlists.iter().any(|p| p.uuid == "b"));
        assert_eq!(app.note, Some(crate::fl!("deleted-playlist", playlist = "B")));
    }

    fn titles(app: &AppModel) -> Vec<&str> {
        app.user_playlists.iter().map(|p| p.title.as_str()).collect()
    }

    #[tokio::test]
    async fn someone_elses_playlist_becomes_a_favourite_and_stops_being_one() {
        let mut app = app();
        app.user_playlists.iter_mut().for_each(|p| p.is_user_playlist = true);
        assert!(!app.is_favorite_playlist("theirs"));

        // Listed at once, in the list's order (A–Z by default).
        drop(app.handle_favorite_playlist_toggled(Ok(("theirs".into(), "Aa".into(), true))));
        assert!(app.is_favorite_playlist("theirs"));
        assert!(!app.owns_playlist("theirs"));
        assert_eq!(titles(&app), ["A", "Aa", "B"]);
        assert!(app.user_playlists[1].added_at.is_some(), "dated now, until TIDAL's date is loaded");
        // Told twice, listed once.
        drop(app.handle_favorite_playlist_toggled(Ok(("theirs".into(), "Aa".into(), true))));
        assert_eq!(titles(&app), ["A", "Aa", "B"]);

        drop(app.handle_favorite_playlist_toggled(Ok(("theirs".into(), "Aa".into(), false))));
        assert!(!app.is_favorite_playlist("theirs"));
        assert_eq!(titles(&app), ["A", "B"]);
    }

    #[tokio::test]
    async fn the_users_own_playlists_are_never_favourites() {
        let mut app = app();
        app.user_playlists.iter_mut().for_each(|p| p.is_user_playlist = true);
        assert!(app.owns_playlist("a") && !app.is_favorite_playlist("a"));
        // Nothing answers for one of the user's own, whatever it is told.
        drop(app.handle_favorite_playlist_toggled(Ok(("a".into(), "A".into(), false))));
        assert_eq!(titles(&app), ["A", "B"]);
        drop(app.handle_favorite_playlist_toggled(Ok(("a".into(), "A".into(), true))));
        assert!(app.owns_playlist("a") && !app.is_favorite_playlist("a"));
        assert_eq!(titles(&app), ["A", "B"]);
    }

    #[tokio::test]
    async fn a_favourite_that_could_not_be_changed_is_reported_and_stays_as_it_was() {
        let mut app = app();
        app.user_playlists.iter_mut().for_each(|p| p.is_user_playlist = true);
        drop(app.handle_favorite_playlist_toggled(Err("HTTP 400".into())));
        assert_eq!(app.error_message.as_deref(), Some("Failed to update playlist favorite: HTTP 400"));
        assert_eq!(titles(&app), ["A", "B"]);
    }
}
