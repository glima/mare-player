// SPDX-License-Identifier: GPL-3.0-only

//! Popup window view for Maré Player.
//!
//! This module renders the main popup window including the content area
//! (dispatching to the appropriate view based on ViewState) and the
//! now-playing bar when music is playing.

use cosmic::Element;
use cosmic::iced::widget::text::Wrapping;
#[cfg(feature = "panel-applet")]
use cosmic::iced::window::Id;
use cosmic::iced::{Alignment, Length};
#[cfg(not(feature = "panel-applet"))]
use cosmic::widget::popover::{Position, popover};
#[cfg(not(feature = "panel-applet"))]
use cosmic::widget::vertical_slider;
use cosmic::widget::{self, button, container, icon, text};

use crate::fl;
use crate::helpers::format_seconds;
use crate::messages::Message;
use crate::state::{AppModel, ViewState};
use crate::tidal::player::PlaybackState;
use crate::views::components::rows::{add_to_playlist_button, build_track_radio_button};
use crate::views::components::{LYRICS_SVG, NOW_PLAYING_ART_SIZE, favorite_icon_handle};
#[cfg(feature = "panel-applet")]
use crate::views::components::{POPIN_SVG, POPOUT_SVG};

/// Placeholder height (px) for the embedded video area before the first frame
/// arrives. Once frames flow, the area shrinks to the video's true aspect ratio
/// so there are no letterbox bars (the pop-out window shows full pixels).
const VIDEO_LOADING_HEIGHT: f32 = 180.0;

/// How long the video-mode overlay controls stay visible after the last
/// pointer interaction before fading out.
pub(crate) const VIDEO_CONTROLS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Shorten an error string for display in the banner.
///
/// Error messages can be huge — a serde parse failure, for instance, appends
/// the entire raw JSON response body on a following line. Rendering that
/// verbatim fills the whole popup. We keep only the first line (dropping any
/// appended body/dumps) and cap its length; the full error is still recorded
/// in the log via `tracing::error!` at the point it's produced.
fn concise_error(error: &str) -> String {
    /// Maximum number of characters shown in the banner.
    const MAX_LEN: usize = 120;

    // Error strings often append a raw payload we never want in the banner: an
    // HTTP error's JSON body (starts with `{`), or a serde parse dump on a
    // following line. Cut at whichever comes first.
    let cut = [error.find('\n'), error.find('{')].into_iter().flatten().min().unwrap_or(error.len());

    let head = error[..cut].trim().trim_end_matches([':', '-', ' ']).trim();

    if head.chars().count() > MAX_LEN {
        let truncated: String = head.chars().take(MAX_LEN).collect();
        format!("{}\u{2026}", truncated.trim_end())
    } else {
        head.to_string()
    }
}

/// What a banner says: something went wrong (red), or anything else worth a
/// word, such as a confirmation or an available update (green).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BannerKind {
    /// Something went wrong. Red.
    Error,
    /// A confirmation, or an available update. Green.
    Info,
}

/// A banner across the top of the content: `message`, an optional action
/// (a label to click and what it does), and a close button.
fn banner<'a>(
    kind: BannerKind,
    message: impl Into<Element<'a, Message>>,
    action: Option<(String, Message)>,
    on_close: Message,
) -> Element<'a, Message> {
    let background = match kind {
        BannerKind::Error => cosmic::iced::Color::from_rgb(0.8, 0.2, 0.2),
        BannerKind::Info => cosmic::iced::Color::from_rgb(0.18, 0.55, 0.34),
    };
    let mut row = widget::Row::new().push(message).push(widget::space::horizontal());
    if let Some((label, on_press)) = action {
        // Text on the banner, not a themed button, so it reads on the colour.
        row = row.push(
            widget::mouse_area(text(label).size(12).font(cosmic::font::bold()))
                .on_press(on_press)
                .interaction(cosmic::iced::mouse::Interaction::Pointer),
        );
    }
    let row = row
        .push(button::icon(widget::icon::from_name("window-close-symbolic")).on_press(on_close).padding(2))
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    container(row)
        .padding(8)
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(move |_theme| cosmic::widget::container::Style {
            background: Some(cosmic::iced::Background::Color(background)),
            text_color: Some(cosmic::iced::Color::WHITE),
            border: cosmic::iced::Border { radius: 4.0.into(), ..Default::default() },
            ..Default::default()
        }))
        .into()
}

/// The line under the artist in the now-playing bar: the album and what is
/// played from ("Album • Playlist"), once where the two are the same, and
/// the one there is where the other is missing.
fn now_playing_context_line(np: &crate::tidal::player::NowPlaying) -> String {
    let album = np.album.as_deref().unwrap_or("");
    let playlist = np.playlist_name.as_deref().unwrap_or("");
    match (album.is_empty(), playlist.is_empty(), album == playlist) {
        // Both present but same (e.g., playing from album context)
        (false, false, true) => album.to_string(),
        // Both present and different (e.g., track from album in a playlist)
        (false, false, false) => format!("{} • {}", album, playlist),
        (false, true, _) => album.to_string(),
        (true, false, _) => playlist.to_string(),
        (true, true, _) => String::new(),
    }
}

/// Font size for the two-line stream-quality badge above the spectrum. Smaller
/// than the context line so it reads as an annotation rather than metadata.
const QUALITY_BADGE_SIZE: u16 = 9;

impl AppModel {
    /// Dispatch to the appropriate view based on the current [`ViewState`].
    ///
    /// This is the pure routing logic — it returns the page content element
    /// without any chrome (no now-playing bar, no error banner).  Both
    /// [`Self::view_content`] and `view_standalone` call this and
    /// then compose the result with the surrounding UI elements.
    fn view_page_content(&self) -> Element<'_, Message> {
        match &self.view_state {
            ViewState::Loading => self.view_loading(),
            ViewState::Login => self.view_login(),
            ViewState::AwaitingOAuth => self.view_awaiting_oauth(),
            ViewState::Main => self.view_main(),
            ViewState::Search => self.view_search(),
            ViewState::Mixes => self.view_mixes(),
            ViewState::MixDetail => self.view_mix_detail(),
            ViewState::Playlists => self.view_playlists(),
            ViewState::PlaylistDetail => self.view_playlist_detail(),
            ViewState::Albums => self.view_albums(),
            ViewState::AlbumDetail => self.view_album_detail(),
            ViewState::ArtistDetail => self.view_artist_detail(),
            ViewState::TrackRadio => self.view_track_radio(),
            ViewState::Lyrics => self.view_lyrics(),
            ViewState::Credits => self.view_credits(),
            ViewState::TrackDetail => self.view_track_detail(),
            ViewState::FavoriteTracks => self.view_favorite_tracks(),
            ViewState::Feed => self.view_feed(),
            ViewState::Explore => self.view_explore(),
            ViewState::History => self.view_history(),
            ViewState::Profiles => self.view_profiles(),
            ViewState::Stats => self.view_stats(),
            ViewState::StatsList(list) => self.view_stats_list(*list),
            ViewState::Settings => self.view_settings(),
            ViewState::SharePrompt(track_id, track_title, album_id, album_title, is_video) => {
                self.view_share_prompt(track_id.clone(), track_title.clone(), album_id.clone(), album_title.clone(), *is_video)
            }
            ViewState::AddToPlaylist => self.view_add_to_playlist(),
        }
    }

    /// The banners above the content, newest concern first: an error (red),
    /// a passing note, and an available update (both green). `None` when
    /// there is nothing to say.
    fn view_banners(&self) -> Option<Element<'_, Message>> {
        let update = self.available_update.as_ref().map(|update| {
            banner(
                BannerKind::Info,
                text(crate::fl!("update-available", version = update.version.clone())).size(12),
                Some((crate::fl!("update-whats-new"), Message::OpenReleaseNotes)),
                Message::DismissUpdate,
            )
        });
        let banners: Vec<Element<'_, Message>> = [
            self.error_message
                .as_deref()
                .map(|error| banner(BannerKind::Error, text(concise_error(error)).size(12), None, Message::ClearError)),
            self.note.as_deref().map(|note| banner(BannerKind::Info, text(note.to_string()).size(12), None, Message::ClearNote)),
            update,
        ]
        .into_iter()
        .flatten()
        .collect();
        (!banners.is_empty()).then(|| widget::Column::with_children(banners).spacing(4).into())
    }

    /// Build the full content tree for the **applet-popup** layout.
    ///
    /// This dispatches to the appropriate view based on [`ViewState`], appends
    /// the now-playing bar when music is active, and overlays any pending error
    /// message.  The caller is responsible for placing this content into the
    /// right shell (popup container vs. normal window).
    pub fn view_content(&self) -> Element<'_, Message> {
        let main_content = self.view_page_content();

        // Add now playing bar (or video theater) if something is playing.
        let content: Element<'_, Message> = if let Some(np) = &self.now_playing {
            let now_playing_bar = self.view_now_playing_bar(np);

            widget::Column::new().push(main_content).push(now_playing_bar).into()
        } else {
            main_content
        };

        // Wrap with error display if needed
        if let Some(banners) = self.view_banners() {
            widget::Column::new().push(banners).push(content).spacing(8).into()
        } else {
            content
        }
    }

    /// Render the main popup window (panel-applet mode).
    ///
    /// Builds the shared content tree via [`Self::view_content`] and wraps it
    /// in the applet popup container.
    #[cfg(feature = "panel-applet")]
    pub fn view_popup(&self, _id: Id) -> Element<'_, Message> {
        let content = self.view_content();
        self.core.applet.popup_container(content).into()
    }

    /// Render the standalone application window.
    ///
    /// Unlike the applet popup, this uses a flex-column layout that **pins
    /// the now-playing bar to the bottom** of the window.  Iced's flex
    /// algorithm sizes `Shrink` children first (error banner, now-playing
    /// bar) and then gives all remaining space to the `Fill` content area,
    /// so the bar is always fully visible regardless of window height — as
    /// long as the window respects the minimum size we set in
    /// [`Settings::size_limits`].
    #[cfg(not(feature = "panel-applet"))]
    pub fn view_standalone(&self) -> Element<'_, Message> {
        let page = self.view_page_content();

        let mut col = widget::Column::new().height(Length::Fill);

        // Banners at the top (shrink — only present when needed)
        if let Some(banners) = self.view_banners() {
            col = col.push(banners);
        }

        // Main page content fills all remaining vertical space
        col = col.push(container(page).height(Length::Fill));

        // Now-playing bar (or video theater) pinned at the bottom
        if let Some(np) = &self.now_playing {
            col = col.push(self.view_now_playing_bar(np));
        }

        col.into()
    }

    /// Build the live video-frame element shown in the now-playing pane while a
    /// music video is playing (replacing album art + track info + spectrum).
    ///
    /// The frame fills the available width and the height follows its aspect
    /// ratio (`ContentFit::Contain` with a `Shrink` height), so the embedded
    /// area hugs the picture rather than padding it with black bars.
    fn video_frame_element<'a>(&self, video: &crate::playback::MediaPlayer, radius: [f32; 4]) -> Element<'a, Message> {
        let frame = video.frame_buffer().lock().ok().and_then(|g| g.as_ref().cloned());
        if let Some(f) = frame {
            let handle = cosmic::widget::image::Handle::from_rgba(f.width, f.height, (*f.rgba).clone());
            cosmic::widget::image(handle)
                .width(Length::Fill)
                .height(Length::Shrink)
                .content_fit(cosmic::iced::ContentFit::Contain)
                .border_radius(radius)
                .into()
        } else {
            container(text(fl!("loading")).size(12))
                .width(Length::Fill)
                .height(Length::Fixed(VIDEO_LOADING_HEIGHT))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .into()
        }
    }

    /// Whether the video-mode overlay controls are currently shown.
    fn video_controls_visible(&self) -> bool {
        self.video_controls_shown_at.is_some_and(|t| t.elapsed() < VIDEO_CONTROLS_TIMEOUT)
    }

    /// Build the video "theater": the live frame filling the content area, with
    /// playback controls overlaid at the bottom that auto-hide when idle.
    ///
    /// Pointer movement over the surface re-reveals the controls; they fade out
    /// again [`VIDEO_CONTROLS_TIMEOUT`] after the last interaction.
    fn video_theater<'a>(
        &'a self,
        video: &crate::playback::MediaPlayer,
        info: Element<'a, Message>,
        controls: Element<'a, Message>,
    ) -> Element<'a, Message> {
        // Round the video's corners to match the surrounding pane / popup.
        let radius = cosmic::theme::active().cosmic().corner_radii.radius_m;
        let corner = radius[0];

        // Base layer: the video, filling the width with its height following
        // the picture's aspect ratio (no letterboxing).
        let surface = self.video_frame_element(video, radius);

        // Overlay layer: controls pinned to the bottom on a translucent strip,
        // shown only while recently interacted with.  Its bottom corners are
        // rounded too, so it doesn't square off the video's rounded bottom.
        let overlay: Element<'_, Message> = if self.video_controls_visible() {
            let strip = container(widget::Column::new().push(info).push(controls).spacing(6).width(Length::Fill))
                .padding(8)
                .width(Length::Fill)
                .class(cosmic::theme::Container::custom(move |theme| {
                    // Use the card colour so the clickable buttons' base backdrop
                    // and the track-info fade blend in (as they do on the audio
                    // bar); hover still highlights. Bottom corners match the video.
                    cosmic::widget::container::Style {
                        background: Some(cosmic::iced::Background::Color(theme.cosmic().background(false).component.base.into())),
                        border: cosmic::iced::Border { radius: [0.0, 0.0, corner, corner].into(), ..Default::default() },
                        ..Default::default()
                    }
                }));
            container(strip).width(Length::Fill).height(Length::Fill).align_y(Alignment::End).into()
        } else {
            container(widget::Column::new()).width(Length::Fill).height(Length::Fill).into()
        };

        let stack = cosmic::iced::widget::Stack::new().push(surface).push(overlay);

        // Any pointer movement over the theater (video or controls) keeps the
        // controls visible. Only `on_move` is wired — not `on_press` — so clicks
        // still pass through to the control buttons.
        let interactive = widget::mouse_area(stack).on_move(|_| Message::VideoInteraction);

        // Sized to the video's aspect ratio (the track list stays above); the
        // backdrop stays transparent so the rounded corners reveal the popup.
        container(interactive).width(Length::Fill).height(Length::Shrink).into()
    }

    /// The now-playing-bar video pop-out toggle button — shown only while a
    /// video is playing (panel-applet only). Opens the video in a separate
    /// child window, or (when already popped out) returns it inline.
    fn pop_out_video_button(&self) -> Option<Element<'_, Message>> {
        #[cfg(not(feature = "panel-applet"))]
        {
            None
        }
        #[cfg(feature = "panel-applet")]
        {
            // Show the toggle whenever a video is the current playback, whether
            // it's inline (`video_player`) or popped out (`video_window`).
            if self.video_player.is_none() && self.video_window.is_none() {
                return None;
            }
            let popped = self.video_window.is_some();
            // Popped out → show the "bring back inline" arrow (pointing into the
            // panel); inline → show the "pop out" arrow (leaving the panel).
            let mut pi = icon::from_svg_bytes(if popped { POPIN_SVG } else { POPOUT_SVG });
            pi.symbolic = true;
            Some(
                button::icon(pi)
                    .tooltip(if popped { fl!("tooltip-video-inline") } else { fl!("tooltip-video-popout") })
                    .padding(4)
                    .on_press(Message::ToggleVideoWindow)
                    .into(),
            )
        }
    }

    /// The now-playing-bar "go to track radio" button. Hidden for videos,
    /// which have no TIDAL track radio (the /tracks/{id}/mix endpoint 404s).
    fn now_playing_radio_button(&self) -> Option<Element<'_, Message>> {
        let track = self.playback_queue.get(self.playback_queue_index)?;
        if track.is_video {
            return None;
        }
        Some(build_track_radio_button(track, &self.unavailable_radio_tracks, false))
    }

    /// The now-playing-bar lyrics button, shown only once we've confirmed the
    /// current track actually has lyrics (otherwise the icon is hidden).
    fn now_playing_lyrics_button(&self) -> Option<Element<'_, Message>> {
        let track = self.playback_queue.get(self.playback_queue_index)?;
        match &self.now_playing_lyrics {
            Some((id, true)) if *id == track.id => {}
            _ => return None,
        }
        let mut li = icon::from_svg_bytes(LYRICS_SVG);
        li.symbolic = true;
        Some(button::icon(li).tooltip(fl!("tooltip-show-lyrics")).padding(4).on_press(Message::ShowLyrics(track.clone())).into())
    }

    /// Render the now-playing bar shown at the bottom of the popup.
    fn view_now_playing_bar(&self, np: &crate::tidal::player::NowPlaying) -> Element<'_, Message> {
        // The current track from the queue: what the lines of the bar open,
        // and what its buttons act on.
        let current_track = self.playback_queue.get(self.playback_queue_index).cloned();

        let info_row = self.now_playing_info_row(np, current_track.as_ref());

        // Center the buttons row
        let centered_buttons = container(self.now_playing_buttons(np, current_track)).center_x(Length::Fill);

        let progress_row = self.now_playing_progress_row(np);

        // Video mode: replace the compact bar with a full-area theater whose
        // overlay (track info + controls) auto-hides. When the video is popped
        // out into its own window, `video_player` is None so this falls through
        // to the audio-style bar instead.
        if let Some(video) = &self.video_player
            && self.video_window.is_none()
        {
            let controls = widget::Column::new().push(centered_buttons).push(progress_row).spacing(6).width(Length::Fill).into();
            return self.video_theater(video, info_row, controls);
        }

        let bar_col =
            widget::Column::new().push(info_row).push(centered_buttons).push(progress_row).spacing(6).width(Length::Fill);

        container(bar_col).padding(8).class(cosmic::theme::Container::Card).into()
    }

    /// The row of the now-playing bar that says what is playing: the
    /// cover, the track's lines, and the spectrum under the stream's
    /// quality.
    fn now_playing_info_row(
        &self,
        np: &crate::tidal::player::NowPlaying,
        current_track: Option<&crate::tidal::models::Track>,
    ) -> Element<'_, Message> {
        // Album art for now playing bar
        let now_playing_art: Element<'_, Message> = if let Some(url) = &np.cover_url {
            if let Some(handle) = self.loaded_images.get(url) {
                cosmic::widget::image(handle.clone()).width(NOW_PLAYING_ART_SIZE).height(NOW_PLAYING_ART_SIZE).into()
            } else {
                widget::icon::from_name("media-optical-symbolic").size(NOW_PLAYING_ART_SIZE).into()
            }
        } else {
            widget::icon::from_name("media-optical-symbolic").size(NOW_PLAYING_ART_SIZE).into()
        };

        let track_info = self.now_playing_track_info(np, current_track);

        // Stream-quality badge, stacked above the spectrum and split across two
        // lines — tier, then bit depth and rate — so neither line is wide enough
        // to push the visualizer around or crowd the track metadata.
        let quality_badge: Option<Element<'_, Message>> = self.now_playing_quality.as_ref().map(|q| {
            let mut col = widget::Column::new()
                .push(text(q.tier()).size(QUALITY_BADGE_SIZE).wrapping(Wrapping::None))
                .spacing(1)
                .align_x(Alignment::End);
            if let Some(spec) = q.spec() {
                col = col.push(text(spec).size(QUALITY_BADGE_SIZE).wrapping(Wrapping::None));
            }
            col.into()
        });

        let visualizer_col: Element<'_, Message> = widget::Column::new()
            .push_maybe(quality_badge)
            .push(self.visualizer_state.view())
            .spacing(3)
            .align_x(Alignment::End)
            .into();

        // Info row: in video mode, album thumbnail + track info + spectrum
        // visualizer (the video pipeline taps its audio into the same analyzer)
        // — this same row, with its clickable title/artist/context, is overlaid
        // as the auto-hiding HUD. The audio bar uses the identical layout.
        if self.video_player.is_some() {
            widget::Row::new()
                .push(now_playing_art)
                .push(track_info)
                .push(visualizer_col)
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .into()
        } else {
            widget::Row::new()
                .push(now_playing_art)
                .push(track_info)
                .push(visualizer_col)
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
        }
    }

    /// The lines of the now-playing bar: the title, which opens the
    /// track's page; the artist, which opens the artist's; and the album
    /// and what is played from, which open the album.
    fn now_playing_track_info(
        &self,
        np: &crate::tidal::player::NowPlaying,
        current_track: Option<&crate::tidal::models::Track>,
    ) -> Element<'_, Message> {
        let context_line = now_playing_context_line(np);

        // Artist name — clickable if we have an artist_id from the current track
        let artist_name = np.artist.clone();
        let artist_element: Element<'_, Message> = if let Some(artist_id) = current_track.and_then(|t| t.artist_id.clone()) {
            button::custom(crate::views::components::fading_text(text(artist_name).size(14).wrapping(Wrapping::None)))
                .on_press(Message::ShowArtistDetail(artist_id))
                .width(Length::Shrink)
                .padding(0)
                .class(cosmic::theme::Button::MenuItem)
                .into()
        } else {
            crate::views::components::fading_text(text(artist_name).size(14).wrapping(Wrapping::None))
        };

        // Context line (album • playlist) — album part is clickable if we have album_id
        let context_element: Option<Element<'_, Message>> = if context_line.is_empty() {
            None
        } else if let Some(album_id) = current_track.and_then(|t| t.album_id.clone()) {
            // Make the whole context line clickable, navigating to the album
            Some(
                button::custom(crate::views::components::fading_text(
                    text(context_line.clone()).size(12).wrapping(Wrapping::None),
                ))
                .on_press(Message::ShowAlbumDetailById(album_id))
                .width(Length::Shrink)
                .padding(0)
                .class(cosmic::theme::Button::MenuItem)
                .into(),
            )
        } else {
            Some(crate::views::components::fading_text(text(context_line).size(12).wrapping(Wrapping::None)))
        };

        // Track title — clickable to navigate to the track detail (recommendations) view
        let title_element: Element<'_, Message> = if let Some(track) = current_track.cloned() {
            button::custom(crate::views::components::fading_text(text(np.title.clone()).size(16).wrapping(Wrapping::None)))
                .on_press(Message::ShowTrackDetail(track))
                .width(Length::Shrink)
                .padding(0)
                .class(cosmic::theme::Button::MenuItem)
                .into()
        } else {
            crate::views::components::fading_text(text(np.title.clone()).size(16).wrapping(Wrapping::None))
        };

        // Track info text — each clickable line fades *inside* its button (so the
        // button's own text colour is what the alpha-ramp fades), keeping the
        // hover highlight. See `fading_text`.
        let track_info_col = widget::Column::new()
            .push(title_element)
            .push(artist_element)
            .push_maybe(context_element)
            .spacing(3)
            .align_x(Alignment::Start)
            .width(Length::Fill);
        track_info_col.into()
    }

    /// The buttons of the now-playing bar, in a row.
    fn now_playing_buttons(
        &self,
        np: &crate::tidal::player::NowPlaying,
        current_track: Option<crate::tidal::models::Track>,
    ) -> Element<'_, Message> {
        let play_pause_icon = if self.playback_state == PlaybackState::Playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        };

        // Check if current track is favorited
        let is_favorite = self.favorite_track_ids.contains(&np.track_id);

        let buttons_row = widget::Row::new()
            .push_maybe({
                // Videos can't be favorited (TIDAL's track-favorites endpoint
                // 404s on a video id), so omit the heart for them.
                let is_video = current_track.as_ref().is_some_and(|t| t.is_video);
                (!is_video).then(|| {
                    let tip = if is_favorite { fl!("tooltip-remove-from-favorites") } else { fl!("tooltip-add-to-favorites") };
                    let btn = button::icon(favorite_icon_handle(is_favorite)).tooltip(tip).padding(4);
                    let btn: Element<'_, Message> = match current_track.clone() {
                        Some(track) => btn.on_press(Message::ToggleFavorite(track)).into(),
                        None => btn.into(),
                    };
                    btn
                })
            })
            .push(
                button::icon(widget::icon::from_name("media-skip-backward-symbolic"))
                    .tooltip(fl!("tooltip-previous-track"))
                    .on_press(Message::PreviousTrack)
                    .padding(4),
            )
            .push(
                button::icon(widget::icon::from_name(play_pause_icon))
                    .tooltip(if self.playback_state == PlaybackState::Playing {
                        fl!("tooltip-pause")
                    } else {
                        fl!("tooltip-play")
                    })
                    .on_press(Message::TogglePlayPause)
                    .padding(4),
            )
            .push(
                button::icon(widget::icon::from_name("media-skip-forward-symbolic"))
                    .tooltip(fl!("tooltip-next-track"))
                    .on_press(Message::NextTrack)
                    .padding(4),
            )
            .push(self.playback_mode_button())
            .push(
                button::icon(widget::icon::from_name("media-playback-stop-symbolic"))
                    .tooltip(fl!("tooltip-stop"))
                    .on_press(Message::StopPlayback)
                    .padding(4),
            )
            .push_maybe(self.now_playing_radio_button())
            .push_maybe(self.now_playing_lyrics_button())
            .push_maybe(current_track.clone().map(add_to_playlist_button))
            .push({
                let btn =
                    button::icon(widget::icon::from_name("emblem-shared-symbolic")).tooltip(fl!("tooltip-share")).padding(4);
                if let Some(track) = current_track { btn.on_press(Message::ShowSharePrompt(track)) } else { btn }
            })
            .push_maybe(self.pop_out_video_button());

        // In standalone mode, append a volume button with a popover slider.
        // Panel-applet mode uses scroll wheel on the panel icon instead.
        #[cfg(not(feature = "panel-applet"))]
        let buttons_row = buttons_row.push(self.now_playing_volume_button());

        buttons_row.spacing(8).align_y(Alignment::Center).into()
    }

    /// The button that goes to the next playback mode, with the icon of
    /// the one playback is in.
    fn playback_mode_button(&self) -> Element<'_, Message> {
        let (mode_icon, tip) = if self.shuffle_enabled {
            ("media-playlist-shuffle-symbolic", fl!("tooltip-mode-shuffle"))
        } else {
            match self.loop_status {
                crate::tidal::mpris::LoopStatus::None => ("media-playlist-consecutive-symbolic", fl!("tooltip-mode-normal")),
                crate::tidal::mpris::LoopStatus::Playlist => ("media-playlist-repeat-symbolic", fl!("tooltip-mode-repeat-all")),
                crate::tidal::mpris::LoopStatus::Track => {
                    ("media-playlist-repeat-song-symbolic", fl!("tooltip-mode-repeat-track"))
                }
            }
        };
        button::icon(widget::icon::from_name(mode_icon)).tooltip(tip).on_press(Message::CyclePlaybackMode).padding(4).into()
    }

    /// The volume button of the standalone window, with the slider that
    /// opens over it.
    #[cfg(not(feature = "panel-applet"))]
    fn now_playing_volume_button(&self) -> Element<'_, Message> {
        let volume_icon_name = if self.volume_level <= 0.0 {
            "audio-volume-muted-symbolic"
        } else if self.volume_level < 0.34 {
            "audio-volume-low-symbolic"
        } else if self.volume_level < 0.67 {
            "audio-volume-medium-symbolic"
        } else {
            "audio-volume-high-symbolic"
        };

        let vol_btn = button::icon(widget::icon::from_name(volume_icon_name))
            .tooltip(fl!("tooltip-volume", percent = format!("{}", (self.volume_level * 100.0).round() as u8)))
            .on_press(Message::ToggleVolumePopup)
            .padding(4);

        let vol_element: Element<'_, Message> = if self.show_volume_popup {
            // Build a true vertical slider inside a styled card container.
            // `vertical_slider` renders bottom-to-top (min at bottom, max
            // at top) which is the natural orientation for a volume knob.
            let vol_pct_label = text(format!("{}%", (self.volume_level * 100.0).round() as u8)).size(11);

            let vol_slider = vertical_slider(0.0..=1.0, self.volume_level, Message::SetVolume)
                .step(0.01)
                .width(20)
                .height(Length::Fixed(120.0));

            let popup_content = container(
                widget::Column::new()
                    .push(vol_pct_label)
                    .push(vol_slider)
                    .push(widget::icon::from_name(volume_icon_name).size(16))
                    .spacing(6)
                    .align_x(Alignment::Center),
            )
            .padding(8)
            .class(cosmic::theme::Container::Card);

            popover(vol_btn)
                .popup(popup_content)
                .position(Position::Point(cosmic::iced::Point::new(0.0, -180.0)))
                .on_close(Message::CloseVolumePopup)
                .into()
        } else {
            vol_btn.into()
        };

        // Wrap the volume icon in a mouse_area so the user can scroll
        // to adjust volume without needing to open the popover first.
        widget::mouse_area(vol_element).on_scroll(Message::VolumeScroll).into()
    }

    /// The seek slider, between the time played and the time left.
    fn now_playing_progress_row(&self, np: &crate::tidal::player::NowPlaying) -> Element<'_, Message> {
        let progress = if np.duration > 0.0 { (self.playback_position / np.duration * 100.0) as u8 } else { 0 };

        // Elapsed and remaining time labels flanking the seek slider
        let elapsed = format_seconds(self.playback_position);
        let remaining = if np.duration > 0.0 {
            format!("-{}", format_seconds(np.duration - self.playback_position))
        } else {
            String::from("-0:00")
        };

        let seek_slider =
            widget::slider(0.0..=100.0, progress as f32, |val| Message::SeekTo(val as f64)).height(4).width(Length::Fill);

        let progress_row = widget::Row::new()
            .push(text(elapsed).size(10))
            .push(seek_slider)
            .push(text(remaining).size(10))
            .spacing(6)
            .align_y(Alignment::Center);
        progress_row.into()
    }
}

#[cfg(test)]
mod tests {
    use super::{concise_error, now_playing_context_line};
    use crate::tidal::player::NowPlaying;

    #[test]
    fn the_context_line_says_the_album_and_what_is_played_from_and_neither_twice() {
        let says = |album: Option<&str>, playlist: Option<&str>| {
            now_playing_context_line(&NowPlaying {
                album: album.map(str::to_string),
                playlist_name: playlist.map(str::to_string),
                ..NowPlaying::default()
            })
        };
        assert_eq!(says(Some("Blue"), Some("Road trip")), "Blue • Road trip");
        assert_eq!(says(Some("Blue"), Some("Blue")), "Blue", "played from its album");
        assert_eq!(says(Some("Blue"), None), "Blue");
        assert_eq!(says(None, Some("Road trip")), "Road trip");
        assert_eq!(says(Some(""), Some("Road trip")), "Road trip", "a blank album is no album");
        assert_eq!(says(None, None), "");
    }

    #[test]
    fn short_single_line_is_unchanged() {
        assert_eq!(concise_error("Network unavailable"), "Network unavailable");
    }

    #[test]
    fn drops_everything_after_the_first_line() {
        let err = "failed to parse JSON (status 200 OK): invalid type: null\nresponse body: {\"items\":[...huge...]}";
        let out = concise_error(err);
        assert!(!out.contains("response body"));
        assert!(!out.contains('\n'));
        assert!(out.starts_with("failed to parse JSON"));
    }

    #[test]
    fn drops_a_json_body_on_the_same_line() {
        let err = "Failed to get playback URL: Request failed: HTTP 500 Internal Server Error: {\"status\":500,\"userMessage\":\"oops\"}";
        let out = concise_error(err);
        assert!(!out.contains('{'));
        assert!(!out.contains("status"));
        assert_eq!(out, "Failed to get playback URL: Request failed: HTTP 500 Internal Server Error");
    }

    #[test]
    fn caps_a_long_first_line_with_an_ellipsis() {
        let err = "e".repeat(500);
        let out = concise_error(&err);
        // 120 chars + the ellipsis.
        assert_eq!(out.chars().count(), 121);
        assert!(out.ends_with('\u{2026}'));
    }
}

#[cfg(test)]
mod banner_tests {
    use crate::messages::Message;
    use crate::state::AppModel;
    use crate::update_check::AvailableUpdate;
    use cosmic::Application;

    fn app() -> AppModel {
        let (mut app, startup) = AppModel::init(cosmic::Core::default(), ());
        drop(startup);
        // `init` reads the real config, and may have started a check.
        app.config.check_for_updates = true;
        app.update_check_started = false;
        app
    }

    fn update() -> AvailableUpdate {
        AvailableUpdate { version: "9.9.9".into(), url: "https://example.com/releases/v9.9.9".into() }
    }

    #[tokio::test]
    async fn an_update_shows_until_dismissed_and_a_failed_check_shows_nothing() {
        let mut app = app();
        app.handle_update_checked(Err("offline".into()));
        assert!(app.available_update.is_none());
        assert!(app.error_message.is_none(), "a failed check is no news");
        app.handle_update_checked(Ok(None));
        assert!(app.available_update.is_none());

        app.handle_update_checked(Ok(Some(update())));
        assert_eq!(app.available_update, Some(update()));
        assert!(app.view_banners().is_some());
        drop(app.update(Message::DismissUpdate));
        assert!(app.available_update.is_none());
        assert!(app.view_banners().is_none());
    }

    #[tokio::test]
    async fn the_check_runs_once_per_run_and_can_be_turned_off() {
        let mut app = app();
        assert!(app.start_update_check().units() > 0);
        assert_eq!(app.start_update_check().units(), 0, "once per run");

        // Off hides the banner, and a late answer stays hidden.
        app.handle_update_checked(Ok(Some(update())));
        assert_eq!(app.set_check_for_updates(false).units(), 0);
        assert!(app.available_update.is_none());
        app.handle_update_checked(Ok(Some(update())));
        assert!(app.available_update.is_none());

        // On again: no second check in the same run...
        assert_eq!(app.set_check_for_updates(true).units(), 0);
        // ...but a run that hadn't checked does so now.
        let mut fresh = self::app();
        fresh.config.check_for_updates = false;
        assert!(fresh.set_check_for_updates(true).units() > 0);
    }

    #[tokio::test]
    async fn notes_and_errors_keep_their_own_banners() {
        let mut app = app();
        drop(app.show_note("Added to B".into()));
        app.error_message = Some("Failed to load playlists".into());
        // The note's timer runs out: the error stays.
        drop(app.update(Message::ClearNote));
        assert!(app.note.is_none());
        assert_eq!(app.error_message.as_deref(), Some("Failed to load playlists"));
        drop(app.show_note("Added to B".into()));
        drop(app.update(Message::ClearError));
        assert_eq!(app.note.as_deref(), Some("Added to B"));
    }

    /// Clicking across a whole update banner only ever opens the release
    /// notes or closes it, and does each somewhere.
    #[cfg(not(feature = "wgpu"))]
    #[test]
    fn the_update_banner_opens_the_release_notes_or_closes() {
        use cosmic::Element;
        use cosmic::iced::core::{Event, Layout, Point, Rectangle, Shell, Size, clipboard, layout, mouse, widget::Tree};

        let renderer = cosmic::Renderer::new(cosmic::iced::Font::default(), 14.0.into());
        let mut seen = Vec::new();
        for x in (0..400).step_by(4) {
            let mut element: Element<'_, Message> = super::banner(
                super::BannerKind::Info,
                cosmic::widget::text("Maré Player 9.9.9 is available").size(12),
                Some(("What's new".into(), Message::OpenReleaseNotes)),
                Message::DismissUpdate,
            );
            let mut tree = Tree::new(element.as_widget());
            let limits = layout::Limits::new(Size::ZERO, Size::new(400.0, 60.0));
            let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
            let point = Point::new(x as f32, node.size().height / 2.0);
            let mut messages = Vec::new();
            for event in [mouse::Event::ButtonPressed(mouse::Button::Left), mouse::Event::ButtonReleased(mouse::Button::Left)] {
                let mut shell = Shell::new(&mut messages);
                element.as_widget_mut().update(
                    &mut tree,
                    &Event::Mouse(event),
                    Layout::new(&node),
                    mouse::Cursor::Available(point),
                    &renderer,
                    &mut clipboard::Null,
                    &mut shell,
                    &Rectangle::new(Point::ORIGIN, Size::new(400.0, 60.0)),
                );
            }
            seen.extend(messages);
        }
        assert!(seen.iter().all(|m| matches!(m, Message::OpenReleaseNotes | Message::DismissUpdate)), "{seen:?}");
        assert!(seen.iter().any(|m| matches!(m, Message::OpenReleaseNotes)));
        assert!(seen.iter().any(|m| matches!(m, Message::DismissUpdate)));
    }
}
