// SPDX-License-Identifier: GPL-3.0-only

//! Navigation message handlers for Maré Player.
//!
//! This module handles view state transitions and navigation between screens.
//! Detail pages (album, artist, mix, track detail) push the current view onto
//! `nav_stack` before entering, and `NavigateBack` pops the stack to return.
//! This supports arbitrarily deep chains like
//! Main → Album → Artist → Album → back → back → …
//!
//! Each stack entry also keeps where its view's list was scrolled, and going
//! back scrolls the list there again: leaving a view drops its list from the
//! widget tree, and iced forgets the offset with it.

#[cfg(feature = "panel-applet")]
use cosmic::iced::Limits;
#[cfg(feature = "panel-applet")]
use cosmic::iced::platform_specific::shell::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::window::Id;
use cosmic::prelude::*;
use cosmic::widget::text_input;
use std::sync::{Arc, LazyLock};

use crate::tidal::models::{Album, Track};

use crate::fl;
use crate::messages::Message;
use crate::state::{AppModel, NavEntry, ViewState};
use crate::views::components::LIST_SCROLL_ID;

/// Static ID for the search input widget
pub(crate) static SEARCH_INPUT_ID: LazyLock<cosmic::widget::Id> = LazyLock::new(|| cosmic::widget::Id::new("search-input"));

/// The view cache's key for the genres of the tracks played
/// ([`TrackGenres`](crate::tidal::play_stats::TrackGenres)). They are kept
/// there because that table can take them as it is; one of their own would
/// be a new schema, and start the plays afresh
/// ([`crate::cache`]). Evicted, they are asked for again.
pub(crate) const TRACK_GENRES_KEY: &str = "stats:track-genres";

/// The genres `known`, and with them those of the tracks `unknown`: from
/// what was kept the last time ([`TRACK_GENRES_KEY`]), and for the rest
/// from TIDAL,
/// [`GENRES_PER_REQUEST`](crate::tidal::client::GENRES_PER_REQUEST) tracks
/// at a time, one request after the other. If TIDAL answered anything,
/// all of them are kept for the next time.
///
/// A request that fails ends the asking, with what the ones before it
/// answered: the rest is asked for when the stats are next counted. The
/// client is held for one request at a time, so the rest of the player is
/// not kept waiting for all of them.
async fn find_track_genres(
    db: Option<crate::cache::Db>,
    client: Arc<tokio::sync::Mutex<crate::tidal::client::TidalAppClient>>,
    known: crate::tidal::play_stats::TrackGenres,
    unknown: Vec<String>,
) -> crate::tidal::play_stats::TrackGenres {
    let mut genres = known;
    // Nothing known: this is the first asking since the player started,
    // and what was kept has not been read yet.
    if genres.is_empty()
        && let Some(db) = &db
        && let Some(kept) = db.get_view(TRACK_GENRES_KEY).await
        && let Ok(kept) = serde_json::from_slice(&kept)
    {
        genres = kept;
    }
    let unknown: Vec<String> = unknown.into_iter().filter(|track_id| !genres.contains_key(track_id)).collect();
    let mut answered = false;
    for some in unknown.chunks(crate::tidal::client::GENRES_PER_REQUEST) {
        let answer = client.lock().await.get_track_genres(some).await;
        match answer {
            Ok(found) => {
                genres.extend(found);
                answered = true;
            }
            Err(e) => {
                tracing::debug!("the genres were not all found: {e}");
                break;
            }
        }
    }
    if answered {
        drop(crate::handlers::view_cache::cache_put(db, TRACK_GENRES_KEY, &genres));
    }
    genres
}

impl AppModel {
    /// Rebuild the virtual track list for the history view, applying the
    /// current filter if active.
    pub(crate) fn rebuild_history_track_list(&mut self) {
        let all_tracks = self.play_history.tracks();
        let tracks: Vec<_> = if self.history_filter_visible && !self.history_filter_query.is_empty() {
            let query = self.history_filter_query.to_lowercase();
            all_tracks
                .into_iter()
                .filter(|t| {
                    t.title.to_lowercase().contains(&query)
                        || t.artist_name.to_lowercase().contains(&query)
                        || t.album_name.as_deref().is_some_and(|a| a.to_lowercase().contains(&query))
                })
                .collect()
        } else {
            all_tracks
        };
        self.set_track_list(tracks);
    }

    /// Ask the database to count the stats again, and meanwhile bring the
    /// lists that are set against the collection up to date, which need no
    /// asking.
    ///
    /// Called when the stats view or one of its lists is opened from the
    /// menu or come back to, and when the database opens while one is on
    /// show. Not on every track played: the lists are played from, and a
    /// row should not leave one under the pointer. With no database open
    /// there is nothing to count: the view is given empty stats, not left
    /// waiting.
    pub(crate) fn load_stats(&mut self) -> Task<cosmic::Action<Message>> {
        let Some(db) = self.cache_db.clone() else {
            self.listening_stats.get_or_insert_default();
            self.refresh_stats_of_collection();
            return Task::none();
        };
        self.refresh_stats_of_collection();
        let limits = crate::handlers::misc::stats_limits();
        Task::perform(async move { db.play_stats(limits).await }, |rows| cosmic::Action::App(Message::StatsLoaded(rows)))
    }

    /// The database has counted the stats: they are what the view shows,
    /// with the lists set against the collection as it is now.
    pub(crate) fn handle_stats_loaded(&mut self, rows: crate::cache::plays::PlayStats) {
        self.listening_stats = Some(crate::handlers::misc::stats_from_rows(rows));
        self.refresh_stats_of_collection();
        self.count_genres();
    }

    /// Count the stats' genres from the plays the database last counted
    /// and the genres known now.
    fn count_genres(&mut self) {
        if let Some(stats) = self.listening_stats.as_mut() {
            stats.top_genres = crate::tidal::play_stats::top_genres(&stats.track_plays, &self.track_genres);
        }
    }

    /// Find out the genres of the tracks played whose genre is not known
    /// ([`find_track_genres`]), which
    /// [`Self::handle_track_genres_loaded`] is then given.
    ///
    /// Called when the database has counted the stats. Nothing is asked
    /// when every track's genre is known, or while they are being asked
    /// for.
    pub(crate) fn load_track_genres(&mut self) -> Task<cosmic::Action<Message>> {
        let Some(stats) = self.listening_stats.as_ref() else {
            return Task::none();
        };
        let unknown = crate::tidal::play_stats::tracks_without_genre(&stats.track_plays, &self.track_genres);
        if unknown.is_empty() || self.track_genres_loading {
            return Task::none();
        }
        self.track_genres_loading = true;
        let (db, client) = (self.cache_db.clone(), self.tidal_client.clone());
        let known = self.track_genres.clone();
        Task::perform(find_track_genres(db, client, known, unknown), |genres| {
            cosmic::Action::App(Message::TrackGenresLoaded(genres))
        })
    }

    /// More genres are known: count the stats' genres again.
    pub(crate) fn handle_track_genres_loaded(&mut self, genres: crate::tidal::play_stats::TrackGenres) {
        self.track_genres_loading = false;
        self.track_genres = genres;
        self.count_genres();
    }

    /// Work out again the lists of the stats that set the plays against
    /// the collection: the forgotten favourites, the tracks played often
    /// that are no favourites, and the artists played often who are not
    /// followed. All they take the model holds: the history, the
    /// favourite tracks, the followed artists, and the most played as the
    /// database last counted them. If one of the stats' lists is on show,
    /// its rows are made again. Nothing to do before the first stats have
    /// arrived.
    pub(crate) fn refresh_stats_of_collection(&mut self) {
        use crate::tidal::play_stats::{forgotten_favorites, not_favorites, not_followed};
        let Some(stats) = self.listening_stats.as_mut() else {
            return;
        };
        stats.forgotten =
            forgotten_favorites(self.play_history.entries(), &self.user_favorite_tracks, chrono::Utc::now().timestamp_millis());
        stats.not_favorites = not_favorites(&stats.candidates.tracks, &self.favorite_track_ids);
        stats.not_followed = not_followed(&stats.candidates.artists, &self.followed_artist_ids);
        if let ViewState::StatsList(list) = self.view_state {
            self.rebuild_stats_track_list(list);
        }
    }

    /// Make the virtual track list of one of the stats' lists, if it is a
    /// list of tracks, with what is said under each: its artist and, for a
    /// ranking, the plays or skips that ranked it. A list of something
    /// else has no tracks, and is drawn from the stats themselves.
    pub(crate) fn rebuild_stats_track_list(&mut self, list: crate::tidal::play_stats::StatsList) {
        use crate::tidal::play_stats::{ListTracks, StatsList};
        let Some(ListTracks { tracks, counts }) = self.listening_stats.as_ref().and_then(|stats| stats.tracks(list)) else {
            self.track_list_arc = Arc::from([]);
            self.stats_list_notes = None;
            return;
        };
        self.stats_list_notes = counts.map(|counts| {
            tracks
                .iter()
                .zip(counts.iter().copied())
                .map(|(track, count)| {
                    let counted = if list == StatsList::Skipped {
                        fl!("skip-count", count = count)
                    } else {
                        fl!("play-count", count = count)
                    };
                    format!("{} · {counted}", track.artist_name)
                })
                .collect()
        });
        self.track_list_arc = Arc::clone(tracks);
    }

    /// Rebuild the virtual track list for the favorite tracks view, in the
    /// chosen order, applying the current filter if active.
    pub(crate) fn rebuild_favorites_track_list(&mut self) {
        let all_tracks = crate::handlers::data::favorites::sort_favorites(
            self.user_favorite_tracks.clone(),
            self.config.favorite_tracks_sort,
            |t| &t.title,
            |t| t.added_at,
        );
        let tracks: Vec<_> = if self.favorite_tracks_filter_visible && !self.favorite_tracks_filter_query.is_empty() {
            let query = self.favorite_tracks_filter_query.to_lowercase();
            all_tracks
                .into_iter()
                .filter(|t| {
                    t.title.to_lowercase().contains(&query)
                        || t.artist_name.to_lowercase().contains(&query)
                        || t.album_name.as_deref().is_some_and(|a| a.to_lowercase().contains(&query))
                })
                .collect()
        } else {
            all_tracks
        };
        self.set_track_list(tracks);
    }

    // =========================================================================
    // Popup lifecycle (panel-applet) / window lifecycle (standalone)
    // =========================================================================

    /// Handle popup toggle (panel-applet) or no-op (standalone).
    #[cfg(feature = "panel-applet")]
    pub fn handle_toggle_popup(&mut self) -> Task<cosmic::Action<Message>> {
        if let Some(p) = self.popup.take() {
            destroy_popup(p)
        } else if let Some(main_window_id) = self.core.main_window_id() {
            let new_id = Id::unique();
            self.popup.replace(new_id);
            let mut popup_settings = self.core.applet.get_popup_settings(main_window_id, new_id, None, None, None);
            popup_settings.positioner.size_limits =
                Limits::NONE.max_width(400.0).min_width(350.0).min_height(300.0).max_height(600.0);
            get_popup(popup_settings)
        } else {
            Task::none()
        }
    }

    /// In standalone mode there is no popup to toggle — this is a no-op.
    #[cfg(not(feature = "panel-applet"))]
    pub fn handle_toggle_popup(&mut self) -> Task<cosmic::Action<Message>> {
        Task::none()
    }

    /// Handle popup closed event (panel-applet only).
    #[cfg(feature = "panel-applet")]
    pub fn handle_popup_closed(&mut self, id: Id) {
        if self.popup.as_ref() == Some(&id) {
            self.popup = None;
        }
    }

    /// In standalone mode there is no popup — this is a no-op.
    #[cfg(not(feature = "panel-applet"))]
    pub fn handle_popup_closed(&mut self, _id: Id) {}

    /// A window got its first configure. If it is the popup, its list may
    /// now report its scrolling (see [`Self::list_reports_scroll`]). The list
    /// is a fresh one at the top, which its first report used to say.
    #[cfg(feature = "panel-applet")]
    pub fn handle_popup_opened(&mut self, id: Id) {
        if self.popup == Some(id) {
            self.configured_popup = Some(id);
            self.list_offset = 0.0;
        }
    }

    /// In standalone mode there is no popup — this is a no-op.
    #[cfg(not(feature = "panel-applet"))]
    pub fn handle_popup_opened(&mut self, _id: Id) {}

    /// Whether the view's list reports its scrolling (`on_scroll`), which
    /// going back uses to return to where the list was.
    ///
    /// Not in a popup the compositor has not configured yet. A scrollable
    /// reports its offset on its first layout, even at the top, and the
    /// update and redraw that report causes can come before the configure.
    /// libcosmic's tiny_skia renderer then panics (`Create pixel map`,
    /// pop-os/libcosmic#1491), at fractional scales. Remove this once a
    /// libcosmic with a fix for that, such as pop-os/iced#416, is in use.
    #[cfg(feature = "panel-applet")]
    pub(crate) fn list_reports_scroll(&self) -> bool {
        self.popup.is_some() && self.configured_popup == self.popup
    }

    /// The standalone window has no popup to wait for.
    #[cfg(not(feature = "panel-applet"))]
    pub(crate) fn list_reports_scroll(&self) -> bool {
        true
    }

    // =========================================================================
    // The nav stack
    // =========================================================================

    /// Leave the current view for one reached from it, keeping the view, and
    /// where its list is scrolled, to come back to.
    pub(crate) fn push_nav(&mut self) {
        self.nav_stack.push(NavEntry { view: self.view_state.clone(), list_offset: self.list_offset });
        self.list_offset = 0.0;
    }

    /// Forget the way back, for a top-level view.
    pub(crate) fn clear_nav(&mut self) {
        self.nav_stack.clear();
        self.list_offset = 0.0;
    }

    /// Scroll the list that is about to show back to `offset`. The list is
    /// rebuilt by the view after this update, so this is a task, which runs
    /// after that view and finds the list by its id.
    fn restore_list_offset(&mut self, offset: f32) -> Task<cosmic::Action<Message>> {
        self.list_offset = offset;
        if offset <= 0.0 {
            return Task::none();
        }
        cosmic::iced::widget::scrollable::scroll_to(
            LIST_SCROLL_ID.clone(),
            cosmic::iced::widget::scrollable::AbsoluteOffset { x: None, y: Some(offset) },
        )
    }

    // =========================================================================
    // Top-level views (clear the nav stack — these are roots)
    // =========================================================================

    /// Handle show main view
    pub fn handle_show_main(&mut self) {
        self.clear_nav();
        self.view_state = ViewState::Main;
        self.search_query.clear();
        self.search_results = None;
        self.search_category = None;
        self.rebuild_search_rows(true);
        self.history_filter_visible = false;
        self.history_filter_query.clear();
        self.favorite_tracks_filter_visible = false;
        self.favorite_tracks_filter_query.clear();
    }

    /// Handle show search view
    pub fn handle_show_search(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Search;
        text_input::focus(SEARCH_INPUT_ID.clone())
    }

    /// Handle show settings view
    pub fn handle_show_settings(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Settings;

        // Trigger loading of the profile picture if we have one
        match self.user_profile.as_ref().and_then(|profile| profile.picture_url.clone()) {
            Some(picture_url) => self.load_images_for_urls(vec![picture_url]),
            None => Task::none(),
        }
    }

    /// Handle show playlists view
    pub fn handle_show_playlists(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Playlists;
        if self.user_playlists.is_empty() {
            self.is_loading = true;
            // Paint the last-seen playlists instantly from cache while the
            // network refreshes them in the background.
            Task::batch([
                self.read_view_cache::<Vec<crate::tidal::models::Playlist>, _>("library:playlists", |p| {
                    Message::PlaylistsLoaded(Ok(p))
                }),
                self.load_playlists(),
            ])
        } else {
            // Playlists already loaded — generate any missing grid thumbnails
            Task::done(cosmic::Action::App(Message::GeneratePlaylistThumbnails))
        }
    }

    /// Handle show albums view
    pub fn handle_show_albums(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Albums;
        if self.user_albums.is_empty() {
            self.is_loading = true;
            Task::batch([
                self.read_view_cache::<Vec<crate::tidal::models::Album>, _>("library:albums", |a| Message::AlbumsLoaded(Ok(a))),
                self.load_albums(),
            ])
        } else {
            Task::none()
        }
    }

    /// Handle show favorite tracks view
    pub fn handle_show_favorite_tracks(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::FavoriteTracks;
        if self.user_favorite_tracks.is_empty() {
            self.is_loading = true;
            Task::batch([
                self.read_view_cache::<Vec<crate::tidal::models::Track>, _>("favorites:tracks", |t| {
                    Message::FavoriteTracksLoaded(Ok(t))
                }),
                self.load_favorite_tracks(),
            ])
        } else {
            self.rebuild_favorites_track_list();
            Task::none()
        }
    }

    /// Handle show mixes & radio view
    pub fn handle_show_mixes(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Mixes;
        if self.user_mixes.is_empty() {
            self.is_loading = true;
            Task::batch([
                self.read_view_cache::<Vec<crate::tidal::models::Mix>, _>("library:mixes", |m| Message::MixesLoaded(Ok(m))),
                self.load_mixes(),
            ])
        } else {
            self.rebuild_mixes_content();
            Task::none()
        }
    }

    /// Handle show listening stats view. Nothing is asked of TIDAL: the
    /// plays are on this machine and the favourites are loaded at sign-in.
    pub fn handle_show_stats(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Stats;
        self.load_stats()
    }

    /// Open one of the lists of the stats, from the stats view. It shows
    /// what was counted when that view was opened: nothing is counted
    /// again until it is come back to.
    pub fn handle_show_stats_list(&mut self, list: crate::tidal::play_stats::StatsList) {
        self.push_nav();
        self.view_state = ViewState::StatsList(list);
        self.rebuild_stats_track_list(list);
    }

    /// Handle show play history view
    pub fn handle_show_history(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::History;

        // Populate virtual track list for this view
        self.rebuild_history_track_list();

        // Eager-preload covers for the first ~30 history entries (enough to
        // populate the initial viewport in one batch).  Beyond that, rows
        // request their own covers via `HandleCache::get_or_request` as they
        // scroll into view.
        const HISTORY_EAGER_PRELOAD: usize = 30;
        let urls: Vec<String> =
            self.track_list_arc.iter().take(HISTORY_EAGER_PRELOAD).filter_map(|t| t.cover_url.clone()).collect();
        if urls.is_empty() { Task::none() } else { self.load_images_for_urls(urls) }
    }

    /// Show or hide the filter box of the history. Shown, it takes the
    /// keyboard; hidden, what was typed in it is dropped and the whole
    /// history is listed.
    pub fn handle_toggle_history_filter(&mut self) -> Task<cosmic::Action<Message>> {
        self.history_filter_visible = !self.history_filter_visible;
        if self.history_filter_visible {
            cosmic::widget::text_input::focus(cosmic::widget::Id::new("history-filter-input"))
        } else {
            self.history_filter_query.clear();
            self.rebuild_history_track_list();
            Task::none()
        }
    }

    /// Show or hide the filter box of the favorite tracks, as
    /// [`Self::handle_toggle_history_filter`] does the history's.
    pub fn handle_toggle_favorite_tracks_filter(&mut self) -> Task<cosmic::Action<Message>> {
        self.favorite_tracks_filter_visible = !self.favorite_tracks_filter_visible;
        if self.favorite_tracks_filter_visible {
            cosmic::widget::text_input::focus(cosmic::widget::Id::new("favorite-tracks-filter-input"))
        } else {
            self.favorite_tracks_filter_query.clear();
            self.rebuild_favorites_track_list();
            Task::none()
        }
    }

    /// Handle show followed artists (profiles) view
    pub fn handle_show_profiles(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Profiles;
        if self.user_followed_artists.is_empty() {
            self.is_loading = true;
            Task::batch([
                self.read_view_cache::<Vec<crate::tidal::models::Artist>, _>("profiles", |a| Message::ProfilesLoaded(Ok(a))),
                self.load_profiles(),
            ])
        } else {
            self.rebuild_profiles_content();
            Task::none()
        }
    }

    /// Handle show feed view (new releases from followed artists)
    pub fn handle_show_feed(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Feed;
        if self.feed_activities.is_empty() {
            self.is_loading = true;
            Task::batch([
                self.read_view_cache::<Vec<crate::tidal::models::FeedActivity>, _>("feed", |f| Message::FeedLoaded(Ok(f))),
                self.load_feed(),
            ])
        } else {
            Task::none()
        }
    }

    /// Handle show Explore view (TIDAL browse pages).
    ///
    /// Resets the in-view back stack to the root "explore" page and loads
    /// it (always re-fetched — the page is time-sensitive featured content).
    pub fn handle_show_explore(&mut self) -> Task<cosmic::Action<Message>> {
        self.clear_nav();
        self.view_state = ViewState::Explore;
        self.explore_stack = vec!["explore".to_string()];
        self.begin_explore_page_load("explore")
    }

    // =========================================================================
    // List-level views (push parent onto the stack)
    // =========================================================================

    /// Handle show playlist detail view
    pub fn handle_show_playlist_detail(&mut self, uuid: String, name: String) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        self.selected_playlist_name = Some(name);
        self.selected_playlist_uuid = Some(uuid.clone());
        self.selected_playlist_tracks.clear();
        self.confirm_delete_playlist = None;
        self.view_state = ViewState::PlaylistDetail;
        let cache_read = self.read_view_cache::<Vec<crate::tidal::models::Track>, _>(format!("playlist:{uuid}:tracks"), |t| {
            Message::PlaylistTracksLoaded(Ok(t))
        });
        Task::batch([cache_read, self.load_playlist_tracks(uuid)])
    }

    /// Handle show mix detail view (tracks in a mix)
    pub fn handle_show_mix_detail(&mut self, mix_id: String, mix_name: String) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        self.selected_mix_name = Some(mix_name);
        self.selected_mix_id = Some(mix_id.clone());
        self.selected_mix_tracks.clear();
        self.is_loading = true;
        self.view_state = ViewState::MixDetail;
        let cache_read = self.read_view_cache::<Vec<crate::tidal::models::Track>, _>(format!("mix:{mix_id}:tracks"), |t| {
            Message::MixTracksLoaded(Ok(t))
        });
        Task::batch([cache_read, self.load_mix_tracks(mix_id)])
    }

    /// Handle show track radio view (similar tracks based on a seed track)
    pub fn handle_show_track_radio(&mut self, track: Track) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        self.selected_radio_source_track = Some(track.clone());
        self.selected_radio_tracks.clear();
        self.selected_radio_mix_id = None;
        self.set_track_list(Vec::new());
        self.track_radio_request_version = self.track_radio_request_version.wrapping_add(1);
        self.track_radio_loading = !track.is_video && !self.unavailable_radio_tracks.contains(&track.id);
        self.error_message = None;
        self.view_state = ViewState::TrackRadio;
        if self.track_radio_loading { self.load_track_radio(track.id) } else { Task::none() }
    }

    /// Handle show lyrics view for a specific track.
    ///
    /// Pushes the nav stack, resets prior lyrics state, switches to the
    /// `Lyrics` view, and kicks off the async fetch.  The view renders
    /// a loading state until `TrackLyricsLoaded` arrives.
    pub fn handle_show_lyrics(&mut self, track: Track) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        let track_id = track.id.clone();
        self.selected_lyrics_track = Some(track);
        self.selected_track_lyrics = None;
        self.current_lyric_index = None;
        self.view_state = ViewState::Lyrics;
        // Paint last-seen lyrics from the DB instantly, then refresh from TIDAL.
        Task::batch([
            self.read_view_cache::<crate::tidal::models::TrackLyrics, _>(format!("lyrics:{track_id}"), |l| {
                Message::TrackLyricsLoaded(Ok(l))
            }),
            self.load_track_lyrics(track_id),
        ])
    }

    /// Handle show credits view for a specific track.
    ///
    /// Pushes the nav stack, resets prior credits state, switches to the
    /// `Credits` view, and kicks off the async fetch.  The view renders a
    /// loading state until `TrackCreditsLoaded` arrives.
    pub fn handle_show_credits(&mut self, track: Track) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        let track_id = track.id.clone();
        self.selected_credits_track = Some(track);
        self.selected_track_credits = None;
        self.view_state = ViewState::Credits;
        // Paint last-seen credits from the DB instantly, then refresh from TIDAL.
        Task::batch([
            self.read_view_cache::<crate::tidal::models::TrackCredits, _>(format!("credits:{track_id}"), |c| {
                Message::TrackCreditsLoaded(Ok(c))
            }),
            self.load_track_credits(track_id),
        ])
    }

    /// Handle show track detail view (recommendations seeded from a track).
    ///
    /// Loads three recommendation sections in parallel:
    /// 1. More albums by the track's artist (`get_artist_albums`)
    /// 2. Related/similar artists (`get_similar_artists`)
    ///
    /// Related albums are derived in a second pass once similar artists arrive
    /// (see `handle_track_detail_related_artists_loaded`).
    pub fn handle_show_track_detail(&mut self, track: Track) -> Task<cosmic::Action<Message>> {
        self.push_nav();

        // Clear previous data
        self.track_detail_artist_albums.clear();
        self.track_detail_related_artists.clear();
        self.track_detail_related_albums.clear();
        self.selected_detail_track = Some(track.clone());
        self.is_loading = true;
        self.view_state = ViewState::TrackDetail;
        self.rebuild_track_detail_rows();

        let artist_id = track.artist_id.clone().unwrap_or_default();
        if artist_id.is_empty() {
            self.is_loading = false;
            self.rebuild_track_detail_rows();
            return Task::none();
        }

        // Kick off artist-albums and similar-artists in parallel
        let albums_task = self.load_track_detail_artist_albums(artist_id.clone());
        let similar_task = self.load_track_detail_related_artists(artist_id);

        // Pre-load the track's own cover art so the header looks right
        let image_task =
            if let Some(url) = &track.cover_url { self.load_images_for_urls(vec![url.clone()]) } else { Task::none() };

        Task::batch([albums_task, similar_task, image_task])
    }

    // =========================================================================
    // Detail views (push current view, then enter)
    // =========================================================================

    /// Handle show album detail view (from favorites list where we already have the Album)
    pub fn handle_show_album_detail(&mut self, album: Album) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        let album_id = album.id.clone();
        self.selected_album = Some(album);
        self.selected_album_tracks.clear();
        self.view_state = ViewState::AlbumDetail;
        // Paint last-seen tracks instantly from cache, then fetch tracks +
        // album review in parallel (review is best-effort).
        let cache_read = self.read_view_cache::<Vec<crate::tidal::models::Track>, _>(format!("album:{album_id}:tracks"), |t| {
            Message::AlbumTracksLoaded(Ok(t))
        });
        let review_read =
            self.read_view_cache::<String, _>(format!("album:{album_id}:review"), |r| Message::AlbumReviewLoaded(Ok(r)));
        let tracks_task = self.load_album_tracks(album_id.clone());
        let review_task = self.load_album_review(album_id);
        Task::batch([cache_read, review_read, tracks_task, review_task])
    }

    /// Handle show album detail by ID (from now-playing bar or artist view)
    pub fn handle_show_album_detail_by_id(&mut self, album_id: String) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        self.selected_album = None;
        self.selected_album_tracks.clear();
        self.is_loading = true;
        self.view_state = ViewState::AlbumDetail;

        // Load album info; paint last-seen tracks from cache, then refresh.
        let client1 = self.tidal_client.clone();
        let id1 = album_id.clone();

        let info_task = Task::perform(
            async move {
                let client = client1.lock().await;
                client.get_album_info(&id1).await.map_err(|e| e.to_string())
            },
            |result| cosmic::Action::App(Message::AlbumInfoLoaded(result)),
        );

        let cache_read = self.read_view_cache::<Vec<crate::tidal::models::Track>, _>(format!("album:{album_id}:tracks"), |t| {
            Message::AlbumTracksLoaded(Ok(t))
        });
        let review_read =
            self.read_view_cache::<String, _>(format!("album:{album_id}:review"), |r| Message::AlbumReviewLoaded(Ok(r)));
        let tracks_task = self.load_album_tracks(album_id);

        Task::batch(vec![info_task, cache_read, review_read, tracks_task])
    }

    /// Handle show artist detail view
    pub fn handle_show_artist_detail(&mut self, artist_id: String) -> Task<cosmic::Action<Message>> {
        self.push_nav();
        self.selected_artist = None;
        self.selected_artist_top_tracks.clear();
        self.selected_artist_albums.clear();
        self.selected_artist_videos.clear();
        self.artist_rows = Default::default();
        self.is_loading = true;
        self.view_state = ViewState::ArtistDetail;

        // Load artist info, top tracks, and albums in parallel, caching each
        // payload on success and painting the last-seen versions instantly.
        let client1 = self.tidal_client.clone();
        let client2 = self.tidal_client.clone();
        let client3 = self.tidal_client.clone();
        let client4 = self.tidal_client.clone();
        let db1 = self.cache_db.clone();
        let db2 = self.cache_db.clone();
        let db3 = self.cache_db.clone();
        let db4 = self.cache_db.clone();
        let id1 = artist_id.clone();
        let id2 = artist_id.clone();
        let id3 = artist_id.clone();
        let id4 = artist_id.clone();

        let info_task = Task::perform(
            async move {
                let key = format!("artist:{id1}:info");
                let result = {
                    let client = client1.lock().await;
                    client.get_artist_info(&id1).await.map_err(|e| e.to_string())
                };
                if let Ok(ref artist) = result {
                    crate::handlers::view_cache::cache_put(db1, &key, artist);
                }
                result
            },
            |result| cosmic::Action::App(Message::ArtistInfoLoaded(result)),
        );

        let tracks_task = Task::perform(
            async move {
                let key = format!("artist:{id2}:toptracks");
                let result = {
                    let client = client2.lock().await;
                    client.get_artist_top_tracks(&id2, Some(20)).await.map_err(|e| e.to_string())
                };
                if let Ok(ref tracks) = result {
                    crate::handlers::view_cache::cache_put(db2, &key, tracks);
                }
                result
            },
            |result| cosmic::Action::App(Message::ArtistTopTracksLoaded(result)),
        );

        let albums_task = Task::perform(
            async move {
                let key = format!("artist:{id3}:albums");
                let result = {
                    let client = client3.lock().await;
                    client.get_artist_albums(&id3, Some(50)).await.map_err(|e| e.to_string())
                };
                if let Ok(ref albums) = result {
                    crate::handlers::view_cache::cache_put(db3, &key, albums);
                }
                result
            },
            |result| cosmic::Action::App(Message::ArtistAlbumsLoaded(result)),
        );

        let videos_task = Task::perform(
            async move {
                let key = format!("artist:{id4}:videos");
                let result = {
                    let client = client4.lock().await;
                    client.get_artist_videos(&id4, Some(50)).await.map_err(|e| e.to_string())
                };
                if let Ok(ref videos) = result {
                    crate::handlers::view_cache::cache_put(db4, &key, videos);
                }
                result
            },
            |result| cosmic::Action::App(Message::ArtistVideosLoaded(result)),
        );

        let read_info = self.read_view_cache::<crate::tidal::models::Artist, _>(format!("artist:{artist_id}:info"), |a| {
            Message::ArtistInfoLoaded(Ok(a))
        });
        let read_tracks = self
            .read_view_cache::<Vec<crate::tidal::models::Track>, _>(format!("artist:{artist_id}:toptracks"), |t| {
                Message::ArtistTopTracksLoaded(Ok(t))
            });
        let read_albums = self
            .read_view_cache::<Vec<crate::tidal::models::Album>, _>(format!("artist:{artist_id}:albums"), |a| {
                Message::ArtistAlbumsLoaded(Ok(a))
            });
        let read_videos = self
            .read_view_cache::<Vec<crate::tidal::models::Track>, _>(format!("artist:{artist_id}:videos"), |v| {
                Message::ArtistVideosLoaded(Ok(v))
            });

        Task::batch(vec![read_info, read_tracks, read_albums, read_videos, info_task, tracks_task, albums_task, videos_task])
    }

    // =========================================================================
    // Back navigation (pop the stack)
    // =========================================================================

    /// Handle NavigateBack: pop the nav stack and restore the previous view,
    /// scrolled to where it was left.
    ///
    /// Data for parent views (artist info, album tracks, etc.) is still in
    /// memory so we just switch the view state — no refetching needed.
    pub fn handle_navigate_back(&mut self) -> Task<cosmic::Action<Message>> {
        let NavEntry { view: target, list_offset } =
            self.nav_stack.pop().unwrap_or(NavEntry { view: ViewState::Main, list_offset: 0.0 });
        let restore = self.restore_list_offset(list_offset);

        // Rebuild the target view's virtual-list content from its own source
        // data: restores the correct rows AND forces the `list::List` widget to
        // rebuild its cached per-row widget state. See `rebuild_virtual_list_for`.
        self.rebuild_virtual_list_for(&target);

        // For views that need focus or lazy-loading, handle specially
        let follow_up = match &target {
            ViewState::Search => text_input::focus(SEARCH_INPUT_ID.clone()),
            // Regenerate any missing grid thumbnails (e.g. after visiting a
            // playlist detail where tracks were freshly cached).
            ViewState::Playlists => Task::done(cosmic::Action::App(Message::GeneratePlaylistThumbnails)),
            // What was played while away is counted on the way back.
            ViewState::Stats | ViewState::StatsList(_) => self.load_stats(),
            _ => Task::none(),
        };
        self.view_state = target;
        Task::batch([restore, follow_up])
    }

    /// Rebuild the target view's virtual-list `Content` from its own backing
    /// data when returning to it via back navigation.
    ///
    /// This serves two purposes:
    ///
    /// 1. Correctness. Several views share the single `track_list_arc`
    ///    field, and the per-view `selected_*` source vectors are only
    ///    repopulated on forward navigation. Without rebuilding here, going
    ///    back to a parent track view (e.g. TrackRadio -> back -> PlaylistDetail)
    ///    would render whatever tracks the child view left behind.
    ///
    /// 2. Crash avoidance. Every `list::List` shares one widget tag (its
    ///    private `State` type is not generic over the item type), so iced
    ///    reuses a List's cached widget-state across view changes whenever a
    ///    List sits at the same position in the widget tree. That cached state
    ///    holds child widget-trees built for the previous view's rows; if the
    ///    target view renders rows with a different widget structure (e.g.
    ///    Explore's mixed header/link/promo rows vs. a uniform track list), the
    ///    List reuses those stale child-trees and iced downcasts a child's
    ///    state to the wrong widget type, panicking with "Downcast widget
    ///    state" (iced `widget/tree.rs`). Recreating the `Content` (via
    ///    `set_track_list`, the `rebuild_*` helpers, or a fresh collect) marks
    ///    it "new", which makes the List recompute from scratch and drop the
    ///    stale child-trees -- exactly what forward navigation already does.
    ///
    /// Views without a virtual `List` have no cached row state to reset, so
    /// they're left untouched.
    fn rebuild_virtual_list_for(&mut self, target: &ViewState) {
        match target {
            ViewState::AlbumDetail => {
                let tracks = self.selected_album_tracks.clone();
                self.set_track_list(tracks);
            }
            ViewState::PlaylistDetail => {
                let tracks = self.selected_playlist_tracks.clone();
                self.set_track_list(tracks);
            }
            ViewState::MixDetail => {
                let tracks = self.selected_mix_tracks.clone();
                self.set_track_list(tracks);
            }
            ViewState::TrackRadio => {
                let tracks = self.selected_radio_tracks.clone();
                self.set_track_list(tracks);
            }
            ViewState::ArtistDetail => {
                self.rebuild_artist_rows();
            }
            ViewState::History => self.rebuild_history_track_list(),
            ViewState::StatsList(list) => self.rebuild_stats_track_list(*list),
            ViewState::FavoriteTracks => self.rebuild_favorites_track_list(),
            ViewState::Albums => self.rebuild_albums_content(),
            ViewState::Mixes => self.rebuild_mixes_content(),
            ViewState::Profiles => self.rebuild_profiles_content(),
            ViewState::Feed => self.rebuild_feed_content(),
            ViewState::TrackDetail => self.rebuild_track_detail_rows(),
            ViewState::Explore => self.rebuild_explore_rows(),
            ViewState::Search => self.rebuild_search_rows(true),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::fl;
    use crate::messages::Message;
    use crate::state::{AppModel, NavEntry, ViewState};
    use crate::tidal::models::{Album, Track};
    use cosmic::Application;

    /// Until the compositor configures the popup, its list reports no
    /// scrolling (libcosmic#1491); a popup opened anew waits for its own
    /// configure, and starts with its list at the top.
    #[cfg(feature = "panel-applet")]
    #[tokio::test]
    async fn a_popup_list_reports_scrolling_once_the_popup_is_configured() {
        use cosmic::iced::window::Id;
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        assert!(!app.list_reports_scroll(), "no popup");

        let first = Id::unique();
        app.popup = Some(first);
        app.list_offset = 300.0;
        assert!(!app.list_reports_scroll(), "not configured yet");
        // Another window, such as the button on the panel.
        app.handle_popup_opened(Id::unique());
        assert!(!app.list_reports_scroll());
        assert_eq!(app.list_offset, 300.0);
        app.handle_popup_opened(first);
        assert!(app.list_reports_scroll());
        assert_eq!(app.list_offset, 0.0, "a fresh list is at the top");

        app.handle_popup_closed(first);
        assert!(!app.list_reports_scroll());
        app.popup = Some(Id::unique());
        assert!(!app.list_reports_scroll(), "a new popup waits for its own configure");
    }

    #[cfg(not(feature = "panel-applet"))]
    #[tokio::test]
    async fn the_standalone_window_list_always_reports_scrolling() {
        let (app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        assert!(app.list_reports_scroll());
    }

    /// The database counts the stats when their view is opened, when it
    /// opens while the view is on show, and on the way back to the view.
    /// The forgotten favourites need no database, and follow the favourites.
    #[tokio::test]
    async fn the_stats_are_asked_for_on_opening_on_arrival_and_on_the_way_back() {
        use crate::cache::plays::{PlayStart, PlayStats};
        use crate::handlers::misc::{stats_limits, track_row};
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        let track = |id: &str| Track { id: id.into(), artist_id: Some("can".into()), duration: 200, ..Default::default() };
        app.play_history.clear();
        app.user_favorite_tracks.clear();

        // Elsewhere, nothing is counted.
        app.view_state = ViewState::Main;
        drop(app.handle_favorite_tracks_loaded(Ok(vec![track("never-played")])));
        assert!(app.listening_stats.is_none());

        // With no database there is nothing to ask: the view is told so,
        // and has the forgotten favourites all the same.
        app.cache_db = None;
        app.nav_stack.push(NavEntry { view: ViewState::Albums, list_offset: 0.0 });
        assert_eq!(app.handle_show_stats().units(), 0);
        assert_eq!(app.view_state, ViewState::Stats);
        assert!(app.nav_stack.is_empty(), "a root view");
        let waiting = app.listening_stats.as_ref().map(|stats| (stats.is_empty(), stats.forgotten.len()));
        assert_eq!(waiting, Some((true, 1)));

        // With one, it is asked, each time the view is opened.
        let Ok(db) = crate::cache::Db::open(std::path::Path::new(":memory:")).await else {
            panic!("no database");
        };
        app.cache_db = Some(db.clone());
        assert!(app.handle_show_stats().units() > 0);
        db.put_play_start(&track_row(&track("a")), &PlayStart { started_at_ms: 86_400_000, ..PlayStart::default() }).await;
        app.handle_stats_loaded(db.play_stats(stats_limits()).await);
        let shown = app.listening_stats.as_ref().map(|stats| (stats.tracks, stats.since, stats.forgotten.len()));
        assert_eq!(shown, Some((1, "1970-01-02".parse().ok(), 1)));

        // The favourites arriving while it is on show change the forgotten
        // ones, and nothing else.
        drop(app.handle_favorite_tracks_loaded(Ok(Vec::new())));
        let shown = app.listening_stats.as_ref().map(|stats| (stats.tracks, stats.forgotten.len()));
        assert_eq!(shown, Some((1, 0)));

        // The database opening while it is on show, and coming back to it
        // from an artist's page say, ask again.
        assert!(app.update(Message::PlayHistoryLoaded(Vec::new())).units() > 0);
        app.push_nav();
        app.view_state = ViewState::ArtistDetail;
        assert!(app.handle_navigate_back().units() > 0);
        assert_eq!(app.view_state, ViewState::Stats);

        // An answer that says nothing was played is an answer.
        app.handle_stats_loaded(PlayStats::default());
        assert!(app.listening_stats.as_ref().is_some_and(|stats| stats.is_empty()));
    }

    /// The genres are asked for once the plays are counted, for the tracks
    /// whose genre is not known, and counted from what is known.
    #[tokio::test]
    async fn the_genres_are_asked_for_when_some_are_not_known_and_counted_when_they_are() {
        use super::{TRACK_GENRES_KEY, find_track_genres};
        use crate::cache::plays::PlayStart;
        use crate::handlers::misc::{stats_limits, track_row};
        use crate::tidal::play_stats::{StatsList, TrackGenres};
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        let Ok(db) = crate::cache::Db::open(std::path::Path::new(":memory:")).await else {
            panic!("no database");
        };
        app.cache_db = Some(db.clone());
        let genre = |name: &str| Some(name.to_string());

        // Before the stats are counted, and with nothing played, there is
        // nothing to ask about.
        assert_eq!(app.load_track_genres().units(), 0);
        app.handle_stats_loaded(db.play_stats(stats_limits()).await);
        assert_eq!(app.load_track_genres().units(), 0);
        assert!(!app.track_genres_loading);

        for (at, id) in ["a", "b", "b"].into_iter().enumerate() {
            let track = Track { id: id.into(), duration: 200, ..Default::default() };
            db.put_play_start(&track_row(&track), &PlayStart { started_at_ms: at as i64, ..PlayStart::default() }).await;
        }
        assert!(app.update(Message::StatsLoaded(db.play_stats(stats_limits()).await)).units() > 0, "two tracks to ask about");
        assert!(app.track_genres_loading);
        assert_eq!(app.load_track_genres().units(), 0, "not twice at once");
        let len = |app: &AppModel| app.listening_stats.as_ref().map(|stats| stats.len(StatsList::Genres));
        assert_eq!(len(&app), Some(0));

        // One of the two is known now: it is counted, and the other is
        // asked about when the stats are next counted.
        drop(app.update(Message::TrackGenresLoaded([("b".to_string(), genre("Krautrock"))].into())));
        let ranked = |app: &AppModel| -> Vec<(String, u32, u32)> {
            let stats = app.listening_stats.as_ref();
            stats
                .into_iter()
                .flat_map(|stats| &stats.top_genres)
                .map(|genre| (genre.name.clone(), genre.plays, genre.tracks))
                .collect()
        };
        assert_eq!(ranked(&app), [("Krautrock".to_string(), 2, 1)]);
        assert!(app.update(Message::StatsLoaded(db.play_stats(stats_limits()).await)).units() > 0);
        assert_eq!(ranked(&app), [("Krautrock".to_string(), 2, 1)], "what is known is counted while the rest is asked for");

        // Both known, one with no genre: there is nothing left to ask.
        let all: TrackGenres = [("a".to_string(), None), ("b".to_string(), genre("Krautrock"))].into();
        app.handle_track_genres_loaded(all.clone());
        assert_eq!(app.update(Message::StatsLoaded(db.play_stats(stats_limits()).await)).units(), 0);

        // What was kept is read before TIDAL is asked, and nobody is signed
        // in to ask as: the answer is what was kept, and what was known.
        let kept: TrackGenres = [("c".to_string(), genre("Jazz"))].into();
        let written = crate::handlers::view_cache::cache_put(Some(db.clone()), TRACK_GENRES_KEY, &kept);
        if let Some(written) = written {
            written.await.expect("the genres are written");
        }
        let unknown = vec!["c".to_string(), "d".to_string()];
        let found = find_track_genres(Some(db.clone()), app.tidal_client.clone(), TrackGenres::new(), unknown.clone()).await;
        assert_eq!(found, kept);
        let found = find_track_genres(Some(db), app.tidal_client.clone(), all.clone(), unknown).await;
        assert_eq!(found, all, "with some known, what was kept was read before");
    }

    /// A list of the stats is a page under the stats view: it shows what
    /// that view counted, is counted again when it is come back to, and
    /// follows the collection while it is on show.
    #[tokio::test]
    async fn a_list_of_the_stats_is_a_page_under_them_with_its_tracks_and_what_ranked_them() {
        use crate::cache::plays::PlayStart;
        use crate::handlers::misc::{stats_limits, track_row};
        use crate::tidal::play_stats::StatsList;
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        let track = |id: &str| Track {
            id: id.into(),
            artist_id: Some("can".into()),
            artist_name: "Can".into(),
            duration: 200,
            ..Default::default()
        };
        app.play_history.clear();
        let Ok(db) = crate::cache::Db::open(std::path::Path::new(":memory:")).await else {
            panic!("no database");
        };
        app.cache_db = Some(db.clone());
        // "often" was played four times, "twice" twice, and "skipped"
        // was skipped three times.
        let mut at_ms = 0;
        for (id, times, listened_ms) in [("often", 4, 200_000), ("twice", 2, 200_000), ("skipped", 3, 1_000)] {
            for _ in 0..times {
                at_ms += 1;
                db.put_play_start(&track_row(&track(id)), &PlayStart { started_at_ms: at_ms, ..PlayStart::default() }).await;
                db.put_play_length(id, at_ms, listened_ms).await;
            }
        }
        drop(app.handle_favorite_tracks_loaded(Ok(vec![track("twice"), track("never-played")])));
        drop(app.handle_show_stats());
        app.handle_stats_loaded(db.play_stats(stats_limits()).await);
        let shown = |app: &AppModel| -> (Vec<String>, Option<Vec<String>>) {
            (
                app.track_list_arc.iter().map(|track| track.id.clone()).collect(),
                app.stats_list_notes.as_ref().map(|notes| notes.to_vec()),
            )
        };
        let said = |notes: &[String]| Some(notes.to_vec());

        // Opened from the stats view, which is what Back goes to. Nothing
        // is counted again for it.
        assert_eq!(app.update(Message::ShowStatsList(StatsList::MostPlayed)).units(), 0);
        assert_eq!(app.view_state, ViewState::StatsList(StatsList::MostPlayed));
        assert_eq!(app.nav_stack.last().map(|entry| entry.view.clone()), Some(ViewState::Stats));
        let plays = |count: u32| format!("Can · {}", fl!("play-count", count = count));
        assert_eq!(shown(&app), (vec!["often".into(), "twice".into()], said(&[plays(4), plays(2)])));

        // Back at the stats, they are counted again, and so they are when
        // a list is come back to.
        assert!(app.handle_navigate_back().units() > 0);
        assert_eq!(app.view_state, ViewState::Stats);
        app.handle_show_stats_list(StatsList::Skipped);
        assert_eq!(shown(&app), (vec!["skipped".into()], said(&[format!("Can · {}", fl!("skip-count", count = 3_u32))])));
        app.push_nav();
        app.view_state = ViewState::ArtistDetail;
        app.set_track_list(vec![track("the-artists-own")]);
        assert!(app.handle_navigate_back().units() > 0);
        assert_eq!(app.view_state, ViewState::StatsList(StatsList::Skipped));
        assert_eq!(shown(&app).0, ["skipped"], "with its own rows again");
        drop(app.handle_navigate_back());

        // Played four times and no favourite; the favourites say nothing
        // of what ranked them.
        app.handle_show_stats_list(StatsList::NotFavorites);
        assert_eq!(shown(&app), (vec!["often".into()], said(&[plays(4)])));
        drop(app.handle_navigate_back());
        app.handle_show_stats_list(StatsList::Forgotten);
        assert_eq!(shown(&app), (vec!["twice".into(), "never-played".into()], None));

        // The favourites arriving while a list is on show make its rows
        // again.
        drop(app.handle_favorite_tracks_loaded(Ok(vec![track("never-played")])));
        assert_eq!(shown(&app).0, ["never-played"]);
        drop(app.handle_navigate_back());

        // A list of artists has no tracks: it is drawn from the stats.
        app.handle_show_stats_list(StatsList::TopArtists);
        assert_eq!(shown(&app), (Vec::new(), None));
        // Nobody is followed, so nobody is said not to be; once somebody
        // else is, the artist played nine times is.
        assert_eq!(app.listening_stats.as_ref().map(|stats| stats.not_followed.len()), Some(0));
        let followed = crate::tidal::models::Artist { id: "air".into(), ..Default::default() };
        drop(app.handle_profiles_loaded(Ok(vec![followed])));
        let not_followed: Vec<(String, u32)> = app
            .listening_stats
            .iter()
            .flat_map(|stats| stats.not_followed.iter().map(|artist| (artist.artist_id.clone(), artist.plays)))
            .collect();
        assert_eq!(not_followed, [("can".to_string(), 6)]);
    }

    #[tokio::test]
    async fn going_back_scrolls_each_list_to_where_it_was_left() {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        drop(app.handle_show_albums());
        app.list_offset = 300.0;
        drop(app.handle_show_album_detail(Album { id: "a".into(), ..Default::default() }));
        assert_eq!(app.list_offset, 0.0, "a new view starts at the top");
        app.list_offset = 40.0;
        drop(app.handle_show_track_detail(Track { id: "t".into(), ..Default::default() }));

        // Back to the album, then the albums list, each where it was.
        assert!(app.handle_navigate_back().units() > 0, "the album list is scrolled back");
        assert_eq!((app.view_state.clone(), app.list_offset), (ViewState::AlbumDetail, 40.0));
        drop(app.handle_navigate_back());
        assert_eq!((app.view_state.clone(), app.list_offset), (ViewState::Albums, 300.0));

        // A list left at the top needs no scrolling back.
        drop(app.handle_show_album_detail(Album { id: "a".into(), ..Default::default() }));
        drop(app.handle_show_track_detail(Track { id: "t".into(), ..Default::default() }));
        assert_eq!(app.handle_navigate_back().units(), 0);

        // A top-level view starts afresh.
        app.list_offset = 120.0;
        drop(app.handle_show_mixes());
        assert_eq!(app.list_offset, 0.0);
        assert!(app.nav_stack.is_empty());
    }
}
