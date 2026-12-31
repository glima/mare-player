// SPDX-License-Identifier: GPL-3.0-only

//! What the player does, feature by feature, as its user sees it, and where
//! the code of each is. Documentation only.
//!
//! Read this to learn what a feature is meant to do before changing it, or
//! to find where one lives. How the features work underneath is in
//! [`flows`](crate::guide::flows); this page stays with what is seen.
//!
//! - **Around the player:** [Two ways to run it](#two-ways-to-run-it) ·
//!   [The panel button](#the-panel-button) · [Signing in](#signing-in) ·
//!   [The main menu](#the-main-menu)
//! - **The library:** [Collection lists](#collection-lists) ·
//!   [An album](#an-album) · [An artist](#an-artist) ·
//!   [Playlists](#playlists) · [Favourite tracks](#favourite-tracks) ·
//!   [History](#history) · [Stats](#stats)
//! - **Finding music:** [Searching](#searching) · [Explore](#explore) ·
//!   [The feed](#the-feed) · [Mixes and radio](#mixes-and-radio) ·
//!   [A track's page](#a-tracks-page) · [Credits](#credits)
//! - **Playing:** [Track rows](#track-rows) ·
//!   [The now-playing bar](#the-now-playing-bar) ·
//!   [The queue, shuffle and repeat](#the-queue-shuffle-and-repeat) ·
//!   [Sound quality](#sound-quality) ·
//!   [Gapless and even loudness](#gapless-and-even-loudness) ·
//!   [Volume](#volume) · [The visualizer](#the-visualizer) ·
//!   [Lyrics](#lyrics) · [Music videos](#music-videos)
//! - **With the desktop:** [Media keys and MPRIS](#media-keys-and-mpris) ·
//!   [Sharing](#sharing) · [Instant start](#instant-start) ·
//!   [The settings](#the-settings) · [Update notice](#update-notice) ·
//!   [Banners](#banners) · [Languages](#languages) ·
//!   [For whoever debugs it](#for-whoever-debugs-it)
//! - **And what it tells others:**
//!   [What is asked of whom](#what-is-asked-of-whom)
//!
//! # Two ways to run it
//!
//! The same player is built as a **panel applet**, a button in the COSMIC
//! panel that opens a popup, or as a **standalone window** with a header
//! menu. A package is one or the other. Everything on this page is in
//! both, except where it says otherwise.
//!
//! *Code:* the `panel-applet` feature;
//! [`architecture`](crate::guide::architecture#two-builds-from-one-source).
//!
//! # The panel button
//!
//! Applet only. With nothing playing it is the player's icon. While
//! something plays it is the cover and "Title · Artist · Album", fading out
//! at the right where the text is too long.
//!
//! - A click opens or closes the popup.
//! - A right click skips to the next track.
//! - The wheel changes the volume, a notch for 5%, and a green bar beside
//!   the button shows the level for a second.
//!
//! *Code:* [`AppModel::view_panel`], [`AppModel::handle_toggle_popup`],
//! [`WheelVolume`](crate::state::WheelVolume) (why a notch is one step and
//! not two).
//!
//! # Signing in
//!
//! "Sign in with TIDAL", then "Open Browser": TIDAL's own page, where the
//! user signs in by email, Google or Apple. The browser hands the result
//! back and the player goes to the main menu by itself. Where another
//! program owns `tidal://` links, the view instead asks for the address of
//! the page the browser ends on, to be pasted.
//!
//! The session is kept in the system keyring and renewed by itself, so the
//! player stays signed in across restarts until the user signs out.
//!
//! *Code:* [`AppModel::view_login`], [`AppModel::view_awaiting_oauth`],
//! [`crate::handlers::auth`], [`crate::tidal::login_uri`];
//! [`flows`](crate::guide::flows#signing-in).
//!
//! # The main menu
//!
//! Nine rows in alphabetical order, most with how many they hold once that
//! is known: Albums, Artists, Explore, Feed, History, Mixes & Radio,
//! Playlists, Stats, Tracks. Above them, search and settings.
//!
//! *Code:* [`AppModel::view_main`].
//!
//! # Collection lists
//!
//! Albums, Artists, Playlists, Tracks and Mixes are the account's
//! collection. Each list has two buttons above it: **A–Z** and **by date**
//! (added, followed, created, or for mixes last updated). Pressing the
//! active one reverses the order; pressing the other switches to it in its
//! natural direction, A–Z or newest first. A–Z ignores case and accents.
//! Each list's order is remembered.
//!
//! Long lists draw only the rows in view, so a library of thousands opens
//! as fast as one of ten.
//!
//! *Code:* [`sort_buttons`](crate::views::components::sort_buttons),
//! [`ListSort::pressed`](crate::config::ListSort::pressed),
//! [`sort_favorites`](crate::handlers::data::favorites::sort_favorites);
//! [`AppModel::view_albums`], [`AppModel::view_profiles`],
//! [`AppModel::view_playlists`], [`AppModel::view_favorite_tracks`],
//! [`AppModel::view_mixes`];
//! [`FixedHeightList`](crate::views::components::FixedHeightList).
//!
//! # An album
//!
//! The cover, the title, the artist (a link to the artist's page), the
//! release date, the best quality TIDAL advertises for it, how many tracks,
//! whether it is explicit, and TIDAL's review where there is one. A heart
//! adds it to or removes it from the favourite albums, and a button plays
//! it shuffled. Below, its tracks.
//!
//! *Code:* [`AppModel::view_album_detail`],
//! [`AppModel::handle_show_album_detail`],
//! [`AppModel::handle_show_album_detail_by_id`] (when opened from a place
//! that only has its id).
//!
//! # An artist
//!
//! The picture, what they are (roles), popularity, the biography, and a
//! button to follow or unfollow. Below, in one list: top tracks, music
//! videos, and the discography. Reached from an artist's name wherever it
//! is a link: the now-playing bar, an album, search, the Artists list.
//!
//! *Code:* [`AppModel::view_artist_detail`],
//! [`AppModel::handle_show_artist_detail`],
//! [`ArtistRow`](crate::tidal::models::ArtistRow).
//!
//! # Playlists
//!
//! The list holds the playlists the user made, each with a cover made of
//! four of its covers, and the ones they made favourites, each with its own
//! cover and its maker's name. A playlist's page lists its tracks and music
//! videos, in its order.
//!
//! - **Adding.** The "+" in the now-playing bar or on a track's page opens
//!   a picker: a form to make a new playlist, private unless made public,
//!   with the track in it; below it, the account's playlists, each of which
//!   takes the track. A track already in a playlist is not added twice.
//! - **Deleting.** A playlist the user made can be deleted from its page,
//!   after a confirmation.
//! - **Favouriting.** Anyone else's playlist (found in a search, on an
//!   Explore page, in the feed) has a heart on its page where the user's own
//!   has the delete button. It puts the playlist in the list, dated by when
//!   it was made a favourite, and takes it out again. A favourite cannot be
//!   added to: the picker offers the user's own only.
//!
//! *Code:* [`AppModel::view_playlists`], [`AppModel::view_playlist_detail`],
//! [`AppModel::view_add_to_playlist`],
//! [`crate::handlers::data::playlists`],
//! [`crate::handlers::data::thumbnails`].
//!
//! # Favourite tracks
//!
//! The hearted tracks, sortable as above, playable from any row or
//! shuffled. A search button opens a filter that narrows the list as it is
//! typed, by title, artist or album.
//!
//! *Code:* [`AppModel::view_favorite_tracks`],
//! [`AppModel::rebuild_favorites_track_list`].
//!
//! # History
//!
//! Every track and video played in this player, most recent first, each
//! once: a track played again moves to the top. A track is in it once it
//! has played for thirty seconds or half its length, the mark at which a
//! listen is reported to TIDAL, and one skipped before that is not.
//! Filtered as the favourite tracks are, playable, shuffled, and cleared
//! by a button. It is kept on this machine and is not TIDAL's "Recently
//! Played".
//!
//! What is kept is every start, skips too, not only the list: when each
//! track started and for how long it was listened to, the album, playlist,
//! mix or artist it was played from, the quality it was served in, and
//! whether it was picked or came up in the queue. The history is the
//! tracks of those that were not skips, and the [stats](#stats) are
//! counted from them; nothing shows a play's quality or whether it was
//! picked yet. Clearing the history forgets them all.
//!
//! A new version of the player whose database is laid out differently
//! starts it afresh, and the history and the stats with it
//! ([`decisions`](crate::guide::decisions#the-database-can-be-lost-and-has-no-migrations)).
//!
//! *Code:* [`AppModel::view_history`],
//! [`crate::tidal::play_history`].
//!
//! # Stats
//!
//! What the plays add up to, counted by the database on this machine each
//! time the view is opened. A streaming service counts such things on its
//! servers; here nothing is sent anywhere to do it, with one exception:
//! TIDAL is asked for the [genres](#the-genres) of the tracks played, by
//! their ids.
//!
//! The view itself is short:
//!
//! - **The totals:** how many tracks, artists and albums were played here,
//!   how many hours were listened, and since which day.
//! - **When you listen:** a bar for each hour of the day, the busiest one
//!   standing out. Pointing at a bar says its hour and its count.
//! - **A row for each list** that has something in it
//!   ([`StatsList`](crate::tidal::play_stats::StatsList)), which has a
//!   drawing of what the list is of, says what leads it or how long it
//!   is, and opens it as a page of its own. The covers are on the pages.
//!
//! The lists, of [`LIST_ROWS`](crate::tidal::play_stats::LIST_ROWS) rows
//! at most:
//!
//! - **Most played:** the tracks played most often, once any was played
//!   twice, each with its plays.
//! - **Top artists** and **Top albums:** those played most often.
//! - **Top genres:** the genres played most often, each with its plays
//!   and how many tracks they were of ([below](#the-genres)).
//! - **Played from:** the albums, playlists, mixes and artists' pages
//!   that the most plays were started from. What was played from the
//!   favourites, the history, search or a track's radio is not here.
//! - **Most explored artists:** those with the most different tracks played.
//! - **Deepest dives:** the days most given to one artist, with how many of
//!   their tracks.
//! - **Most skipped:** the tracks skipped at least twice, with their skips.
//! - **Played often, not in favorites:** tracks played at least
//!   [`NOT_FAVORITE_MIN_PLAYS`](crate::tidal::play_stats::NOT_FAVORITE_MIN_PLAYS)
//!   times that are not hearted.
//! - **Played often, not followed:** artists played at least
//!   [`NOT_FOLLOWED_MIN_PLAYS`](crate::tidal::play_stats::NOT_FOLLOWED_MIN_PLAYS)
//!   times who are not followed.
//! - **Forgotten favourites:** the hearted tracks not played here for a
//!   month ([`FORGOTTEN_AFTER_DAYS`](crate::tidal::play_stats::FORGOTTEN_AFTER_DAYS)),
//!   those never played here first. This one is listed whole.
//!
//! A list of tracks plays from the row pressed and has a shuffle button;
//! a row of any other list opens the page of what it names, but a genre's,
//! which has no page. The last
//! three lists set the plays against the collection, which is TIDAL's:
//! with no favourite tracks, or nobody followed, there is nothing to set
//! them against, and the list is not there.
//!
//! A skip is not a play, here as in the history: the rule is the one by
//! which a listen is reported to TIDAL
//! ([`listen_counts`](crate::tidal::play_reporter::listen_counts)), and all
//! but the hours listened and the most skipped count by it. Hours and days
//! are those of the time zone each play was heard in. What was played in
//! TIDAL's own apps is not known here. What each number means is in
//! [`crate::tidal::play_stats`], and the queries that count them in
//! [`crate::cache::plays`].
//!
//! The stats are counted when the view is opened from the menu, and again
//! when it or one of its lists is come back to: not while a list is on
//! show, so that a row does not leave from under the pointer.
//!
//! ## The genres
//!
//! TIDAL does not send a track's genre with the track. So when the stats
//! are counted, the genres of the tracks played that are not known yet
//! are asked for, twenty tracks to a request, one request after the other
//! ([`AppModel::load_track_genres`]); the row of the genres is there once
//! the answers are. What was answered is kept with the cached views, so a
//! track is asked about once: opening the stats for the first time with a
//! long history asks for all of it, and later only for what was played
//! since. Kept there, the genres can be evicted like any cached view, and
//! are then asked for again.
//!
//! TIDAL names several genres for many tracks. A track counts for the
//! first, which is the one it looks to be filed under; the others stray
//! far. A track TIDAL names no genre for counts for none, and so does a
//! video. The names are TIDAL's, in English. Nobody signed in, or no
//! network: no genres, and the rest of the stats as ever.
//!
//! *Code:* [`AppModel::view_stats`], [`AppModel::view_stats_list`],
//! [`AppModel::load_stats`],
//! [`Db::play_stats`](crate::cache::Db::play_stats).
//!
//! # Searching
//!
//! Typing searches after a short pause. Chips under the field switch
//! between **Top**, a few of each kind, and one kind in full: tracks,
//! artists, albums, playlists, videos. A kind in full offers "load more"
//! for as long as TIDAL has more. A track or video plays from where it is
//! clicked; the others open their pages.
//!
//! *Code:* [`AppModel::view_search`],
//! [`crate::handlers::data::search`],
//! [`SearchResults::rows`](crate::tidal::models::SearchResults::rows);
//! [`flows`](crate::guide::flows#searching).
//!
//! # Explore
//!
//! TIDAL's browse pages: featured cards at the top, then clouds of links
//! (genres, moods and activities, decades) and lists of albums, playlists
//! and artists. A link opens another such page, as deep as they go, with a
//! back button that climbs out again.
//!
//! *Code:* [`AppModel::view_explore`],
//! [`AppModel::handle_load_explore_page`],
//! [`ExplorePage`](crate::tidal::models::ExplorePage).
//!
//! # The feed
//!
//! New releases by the artists the user follows, newest first, under
//! headings by how long ago.
//!
//! *Code:* [`AppModel::view_feed`], [`AppModel::rebuild_feed_content`].
//!
//! # Mixes and radio
//!
//! **Mixes** are the ones TIDAL makes for the account (daily discovery,
//! artist and track mixes). **Radio** starts from a track: the radio
//! button on a row or in the now-playing bar opens a list of tracks like
//! it. Where TIDAL has no radio for a track, the button of that track is
//! disabled, and says so. Videos have none.
//!
//! *Code:* [`AppModel::view_mixes`], [`AppModel::view_mix_detail`],
//! [`AppModel::view_track_radio`], [`AppModel::handle_show_track_radio`].
//!
//! # A track's page
//!
//! Reached by clicking the title in the now-playing bar, or by a right
//! click on any track row. It shows the track, then what to hear next:
//! more albums by its artist, related albums, related artists. From it the
//! track can be added to a playlist, and its credits opened.
//!
//! *Code:* [`AppModel::view_track_detail`],
//! [`AppModel::handle_show_track_detail`].
//!
//! # Credits
//!
//! Who made the record: the catalogue's details (title, artists, album,
//! release date, label and the like), then everyone credited, role by
//! role. A person TIDAL knows as an artist is a link to their page.
//!
//! *Code:* [`AppModel::view_credits`],
//! [`TrackCredits`](crate::tidal::models::TrackCredits).
//!
//! # Track rows
//!
//! Wherever tracks are listed, a row is the cover, the title over the
//! artist, a radio button, and the duration. A music video's cover carries
//! a small video mark.
//!
//! - A click plays the list from that row: the whole list becomes the
//!   queue, so the next track is the next row.
//! - A right click opens the track's page.
//!
//! *Code:* [`build_track_row`](crate::views::components::rows::build_track_row),
//! [`TrackRowOptions`](crate::views::components::TrackRowOptions),
//! [`AppModel::track_list`].
//!
//! # The now-playing bar
//!
//! Shown under every view while something plays.
//!
//! - **What plays:** the cover; the title, a link to the track's page; the
//!   artist, a link to their page; the album and, if it differs, the
//!   playlist or mix it is played from, a link to the album.
//! - **How it sounds:** two small lines with the quality TIDAL is actually
//!   serving, over the visualizer.
//! - **Controls, in a row:** heart; previous; play or pause; next; the mode
//!   button; stop; the track's radio; lyrics, if it has any; add to a
//!   playlist; share; and for a video in the applet, pop out.
//! - **Position:** time played, a slider to seek with, time left.
//!
//! "Previous" goes back to the start of the track if more than three
//! seconds of it have played, and to the track before otherwise.
//!
//! *Code:* [`AppModel::view_now_playing_bar`],
//! [`crate::handlers::playback`].
//!
//! # The queue, shuffle and repeat
//!
//! The queue is the list a track was started from. One button cycles
//! through four modes: in order, shuffle, repeat all, repeat one. Turning
//! shuffle on shuffles the queue's other tracks behind the one playing,
//! which plays on. Most lists also have a button that starts them shuffled.
//!
//! *Code:* [`Message::CyclePlaybackMode`],
//! [`AppModel::handle_toggle_shuffle`], [`AppModel::handle_shuffle_play`],
//! [`AppModel::handle_next_track`].
//!
//! # Sound quality
//!
//! Four tiers, chosen in the settings: Low and High (AAC), Lossless (FLAC,
//! 16-bit, 44.1 kHz) and Hi-Res Lossless (FLAC up to 24-bit, 192 kHz), the
//! default. The badge in the now-playing bar shows what each track is
//! actually served as, which is lower than asked where the recording does
//! not exist in that tier.
//!
//! *Code:* [`AudioQuality`](crate::config::AudioQuality),
//! [`StreamQuality`](crate::tidal::models::StreamQuality);
//! [`tidal`](crate::guide::tidal#what-quality-is-asked-for-and-what-is-served).
//!
//! # Gapless and even loudness
//!
//! Where one track runs into the next on a record, it does here too: the
//! next track is fetched and decoded before the current one ends. Tracks
//! are played at the loudness TIDAL's replay gain gives each album, so a
//! quiet record and a loud one do not need the volume touched between them.
//!
//! *Code:* [`playback`](crate::guide::playback#gapless).
//!
//! # Volume
//!
//! In the applet, the wheel over the panel button. In the window, a button
//! by the transport controls that opens a slider, and the wheel over it.
//! MPRIS clients can set it too. It is remembered across restarts.
//!
//! *Code:* [`AppModel::handle_adjust_volume`],
//! [`AppModel::handle_volume_scroll`].
//!
//! # The visualizer
//!
//! Bars by the track's title that move with the music: the left channel
//! upwards from the middle, the right downwards. It shows what is being
//! heard, for tracks and music videos alike, and comes to rest when
//! playback pauses.
//!
//! *Code:* [`crate::views::visualizer`], [`crate::audio::spectrum`];
//! [`playback`](crate::guide::playback#the-visualizers-tap).
//!
//! # Lyrics
//!
//! The lyrics button appears in the now-playing bar only for a track that
//! has lyrics. Lyrics with timing are shown line by line, the line being
//! sung larger than the rest, following the music; lyrics without are
//! shown as text. Where the lyrics come from is named under them.
//!
//! *Code:* [`AppModel::view_lyrics`],
//! [`AppModel::refresh_now_playing_lyrics`],
//! [`TrackLyrics`](crate::tidal::models::TrackLyrics);
//! [`flows`](crate::guide::flows#lyrics).
//!
//! # Music videos
//!
//! Videos are in playlists, search and artists' pages, marked on their
//! covers, and play in the queue like tracks. While one plays, the
//! now-playing bar gives way to the picture; the track's details and the
//! controls lie over its foot and hide
//! [`VIDEO_CONTROLS_TIMEOUT`](crate::views::popup::VIDEO_CONTROLS_TIMEOUT)
//! after the pointer last moved over it.
//!
//! In the applet a button pops the video out into a window of its own, at
//! full resolution, with the bar back in the popup to control it. The same
//! button, or closing the window, brings it back, where it was.
//!
//! *Code:* [`AppModel::video_theater`],
//! [`AppModel::handle_toggle_video_window`];
//! [`flows`](crate::guide::flows#playing-a-music-video),
//! [`playback`](crate::guide::playback#the-video-window).
//!
//! # Media keys and MPRIS
//!
//! The player is an MPRIS player on the session bus, so the desktop's media
//! keys, its sound applet, `playerctl`, KDE Connect and the like can play,
//! pause, stop, skip, seek, set the volume, shuffle and repeat, see what is
//! playing with its cover, and see and jump within the queue. They can
//! also hand it a TIDAL link to open.
//!
//! *Code:* [`crate::tidal::mpris`], [`AppModel::handle_mpris_command`];
//! [`flows`](crate::guide::flows#a-media-key).
//!
//! # Sharing
//!
//! The share button offers the track or its album. The link is copied to
//! the clipboard and opened in the browser: a song.link page, which finds
//! the same music on other services, or for a music video its TIDAL page.
//!
//! *Code:* [`AppModel::view_share_prompt`],
//! [`AppModel::handle_share_track`],
//! [`songlink_url`](crate::helpers::songlink_url).
//!
//! # Instant start
//!
//! Views show what they showed last time at once, and are brought up to
//! date as TIDAL answers. Covers are kept on disk, up to a size set in the
//! configuration, and the least recently shown are dropped first.
//!
//! *Code:* [`crate::handlers::view_cache`], [`crate::image_cache`],
//! [`crate::cache`]; [`flows`](crate::guide::flows#opening-a-view).
//!
//! # The settings
//!
//! - **Account:** the picture or initials, name, email and plan of who is
//!   signed in, and "Sign out".
//! - **Audio quality:** the four tiers, with a line on what each means.
//! - **Logging:** how much is written to the log, from errors only to
//!   everything. It takes effect at once.
//! - **About:** the version, and whether to check for a newer one.
//!
//! *Code:* [`AppModel::view_settings`], [`Config`](crate::config::Config),
//! [`crate::logging`].
//!
//! # Update notice
//!
//! Once per run the player asks GitHub what the latest release is. If it is
//! newer, a green banner says so, with a link to what is new and a way to
//! dismiss it. A check that fails shows nothing. It can be turned off.
//!
//! *Code:* [`crate::update_check`], [`AppModel::handle_update_checked`].
//!
//! # Banners
//!
//! Above the view: red for something that went wrong, until dismissed;
//! green for a passing note ("Added to ...", "Link copied"), for three
//! seconds, and for an available update.
//!
//! *Code:* [`AppModel::view_banners`], [`AppModel::show_note`].
//!
//! # Languages
//!
//! The interface is translated into 22 languages and follows the desktop's.
//! Names TIDAL gives things (its quality tiers) and units are left as they
//! are.
//!
//! *Code:* [`crate::i18n`], `i18n/<language>/cosmic_ext_applet_mare.ftl`;
//! `just i18n-check` holds every language to the English keys.
//!
//! # For whoever debugs it
//!
//! - **The log** goes to stderr: the journal for the applet, the terminal
//!   for the window. What the player did is in it message by message, all
//!   but the most frequent, at a level that fits how often each comes.
//! - **Ctrl+Shift+S** saves a picture of the player's window to
//!   `~/Pictures`.
//! - **A debug build** marks itself on the main menu.
//! - **A build with the `profiling` feature**, which the debug recipes of
//!   the justfile make and no release is, on `SIGUSR1` samples itself for
//!   ten seconds and writes a flame graph to `/tmp/mare-flamegraph.svg`.
//!
//! *Code:* `src/main.rs`, [`AppModel::handle_take_screenshot`].
//!
//! # What is asked of whom
//!
//! Whatever is asked of a server is seen by that server. These are all of
//! them: there is no telemetry, and nothing listens on the network.
//!
//! - **TIDAL** sees what an account does in any TIDAL player: what is
//!   opened, the words searched for, what is liked and followed, and each
//!   stream as it is asked for. It is also told of each listen that
//!   counted, with the album, playlist, mix or artist it was played from.
//!   The password never passes through the player: signing in is on TIDAL's
//!   own page, in the browser.
//! - **TIDAL's image and media servers** are asked for covers when a row
//!   that shows one comes into view, over `https` only, and for the audio
//!   or video of what is played, by GStreamer. A cover is then kept on this
//!   machine, and not asked for again for as long as it is.
//! - **GitHub** is asked once per run what the player's latest release is.
//!   The request says which version of Maré is asking and carries nothing of
//!   the account. It can be turned off in the settings.
//! - **song.link** hears of a track or an album only when it is shared: the
//!   share link is opened in the browser as well as copied, and the page
//!   it leads to is song.link's. A music video's link is TIDAL's own.
//!
//! On this machine, the session is in the system keyring; what was played,
//! the last answers of each view and the covers are in the cache database;
//! and the settings are in COSMIC's config. Anything on the session bus can
//! see what is playing and steer it, which is what MPRIS is for.
//!
//! *Code:* [`architecture`](crate::guide::architecture#what-leaves-the-machine),
//! [`tidal`](crate::guide::tidal#what-is-reported-back).

#[allow(unused_imports)] // For the links above.
use crate::{messages::Message, state::AppModel};
