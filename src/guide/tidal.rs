// SPDX-License-Identifier: GPL-3.0-only

//! What is asked of TIDAL and what it answers: the client Maré signs in as,
//! tokens, quality tiers, manifests, and what is reported back.
//! Documentation only.
//!
//! TIDAL publishes no API for players like this one. What is written here
//! was learned from the service's answers and is true of them as measured;
//! where the code records a measurement, this page links it. The code is
//! [`crate::tidal`].
//!
//! 1. [Through tidlers](#through-tidlers)
//! 2. [The client it signs in as](#the-client-it-signs-in-as)
//! 3. [Tokens](#tokens)
//! 4. [What is asked](#what-is-asked)
//! 5. [What quality is asked for, and what is served](#what-quality-is-asked-for-and-what-is-served)
//! 6. [What a stream is](#what-a-stream-is)
//! 7. [When TIDAL says no](#when-tidal-says-no)
//! 8. [Collections that come in pages](#collections-that-come-in-pages)
//! 9. [What is reported back](#what-is-reported-back)
//! 10. [What TIDAL's data becomes](#what-tidals-data-becomes)
//! 11. [What is not asked of TIDAL](#what-is-not-asked-of-tidal)
//!
//! # Through tidlers
//!
//! Every request to TIDAL's API is made by
//! [tidlers](https://codeberg.org/tomkoid/tidlers), a client library Maré
//! depends on but does not own. tidlers knows the endpoints, the headers,
//! the OAuth exchanges and the shape of each answer.
//! [`TidalAppClient`] is the layer over it that knows what a player needs:
//!
//! ```mermaid
//! flowchart LR
//!     handlers["handlers"] -- "get_album_tracks(id)" --> app["TidalAppClient"]
//!     app -- "1. is the token still good?" --> app
//!     app -- "2. get_album_items(id, 100, 0)" --> tidlers["tidlers: TidalClient"]
//!     tidlers -- "HTTPS" --> api(["TIDAL's API"])
//!     api -- "JSON" --> tidlers
//!     tidlers -- "its typed answer" --> app
//!     app -- "3. Vec of Track, or a TidalError" --> handlers
//! ```
//!
//! 1. it makes sure the access token is valid first ([Tokens](#tokens));
//! 2. it asks tidlers, walking pages where a collection has them;
//! 3. it turns the answer into Maré's own models
//!    ([`crate::tidal::models`]) and the failure into a [`TidalError`] that
//!    is safe to show.
//!
//! When TIDAL changes an answer, the fix is usually in tidlers (a field
//! that became nullable, a module that moved), and then in the `From` impl
//! here that reads it. `cargo update -p tidlers` is how a fix arrives.
//!
//! # The client it signs in as
//!
//! TIDAL decides the best quality a session may stream from the **OAuth
//! client** its tokens were issued to, whatever the subscription. An
//! unofficial player has no client of its own, so it presents one of
//! TIDAL's, and must then be that client consistently.
//!
//! | | Device-code clients (TVs, cars; tidlers' default) | The PKCE client Maré uses (TIDAL's Android phone app) |
//! |---|---|---|
//! | Signing in | A code shown by the device, entered elsewhere | TIDAL's web sign-in page, then a redirect |
//! | Asked for `HI_RES_LOSSLESS`, serves | `LOSSLESS`: 16-bit, 44.1 kHz | Hi-res FLAC, where the recording has it |
//!
//! That measurement, and the rest of the reasoning, is in
//! [`crate::tidal::client_identity`]. The PKCE client is also issued
//! refresh tokens, so a session outlasts a reboot. Three things follow:
//!
//! - **Sign-in is PKCE, in the browser** ([`TidalAppClient::start_login`],
//!   [`TidalAppClient::complete_login`]). The redirect can only go to one of
//!   the two addresses TIDAL has registered for that client
//!   ([`crate::tidal::login_uri`]): `tidal://login/auth`, which the desktop
//!   can hand to Maré, or a page on tidal.com, whose address the user then
//!   pastes.
//! - **The sign-in page is asked for as the web app's**
//!   ([`LOGIN_APP_MODE`](crate::tidal::client::LOGIN_APP_MODE)). That
//!   changes which ways of signing in the page offers (Google and Apple as
//!   well as email), and nothing about the tokens.
//! - **A session from another client is not kept.** One restored from
//!   before PKCE is deleted ([`TidalAppClient::try_restore_session`]), and
//!   a session whose client id is not the one expected is logged
//!   ([`client_identity::verify`](crate::tidal::client_identity::verify)).
//!
//! The client's secret is in tidlers and nowhere in this repository.
//!
//! # Tokens
//!
//! A session is an access token, which every request carries and which
//! expires, and a refresh token, which buys a new access
//! token. tidlers holds both; the whole session, as JSON, is what the
//! keyring stores ([`StoredCredentials`](crate::tidal::auth::StoredCredentials)).
//!
//! ```mermaid
//! sequenceDiagram
//!     participant C as TidalAppClient
//!     participant L as tidlers
//!     participant T as TIDAL
//!     participant K as Keyring
//!     C->>C: ensure_valid_token: expired, or within 5 minutes of it?
//!     alt yes
//!         C->>L: refresh_access_token
//!         L->>T: the refresh token
//!         T-->>L: a new access token
//!         C->>K: the session, saved again
//!     end
//!     C->>L: the request
//!     L->>T: with the access token
//!     T-->>C: the answer
//! ```
//!
//! Every method that asks TIDAL for something begins with
//! [`TidalAppClient::ensure_valid_token`], which refreshes ahead of expiry
//! ([`TOKEN_REFRESH_MARGIN_SECS`](crate::tidal::client::TOKEN_REFRESH_MARGIN_SECS))
//! so that a request is not made with a token about to lapse. A refresh
//! that fails is a [`TidalError::SessionExpired`].
//!
//! The tokens are never logged. Stream URLs carry short-lived tokens of
//! their own in their query strings, so a [`PlaybackUrl`] prints without
//! them, and `update` logs a stream's arrival through that, not through
//! `Debug`.
//!
//! # What is asked
//!
//! | For | Method on [`TidalAppClient`] | What TIDAL is asked |
//! |---|---|---|
//! | The playlists | [`get_user_playlists`](TidalAppClient::get_user_playlists) | The playlists the user created; then their collection, folder by folder, for the ones they made favourites |
//! | A playlist's entries | [`get_playlist_tracks`](TidalAppClient::get_playlist_tracks) | Its items, tracks and videos, to the end |
//! | The favourite albums, tracks | [`get_user_favorite_albums`](TidalAppClient::get_user_favorite_albums), [`get_user_favorite_tracks`](TidalAppClient::get_user_favorite_tracks) | The collection, to the end, with when each was added |
//! | The followed artists | [`get_followed_artists`](TidalAppClient::get_followed_artists) | The collection, by cursor |
//! | The mixes | [`get_mixes`](TidalAppClient::get_mixes) | The home feed; every mix in any of its modules, each once |
//! | A mix's tracks | [`get_mix_tracks`](TidalAppClient::get_mix_tracks) | `/v1/mixes/{id}/items` |
//! | An album | [`get_album_info`](TidalAppClient::get_album_info), [`get_album_tracks`](TidalAppClient::get_album_tracks), [`get_album_review`](TidalAppClient::get_album_review) | The album, its items, and its review, which many albums lack |
//! | An artist | [`get_artist_info`](TidalAppClient::get_artist_info), [`get_artist_top_tracks`](TidalAppClient::get_artist_top_tracks), [`get_artist_albums`](TidalAppClient::get_artist_albums), [`get_artist_videos`](TidalAppClient::get_artist_videos) | The artist with their biography, top tracks, albums, videos |
//! | A track's page | [`get_similar_artists`](TidalAppClient::get_similar_artists), and the artist's albums | `/v1/artists/{id}/similar` |
//! | A track's radio | [`get_track_mix`](TidalAppClient::get_track_mix) | `/v1/tracks/{id}/mix` for a mix id, then that mix's items |
//! | Lyrics | [`get_track_lyrics`](TidalAppClient::get_track_lyrics) | Plain text and timed lines, either or neither |
//! | Credits | [`get_track_credits`](TidalAppClient::get_track_credits) | `/v1/tracks/{id}/credits`, and the track itself for the catalogue details |
//! | Search | [`search`](TidalAppClient::search) | Up to five kinds at once, a page of each, and how many there are in all |
//! | Explore | [`get_explore_page`](TidalAppClient::get_explore_page) | A browse page by its slug: `explore`, a genre, a mood, a decade |
//! | The feed | [`get_feed`](TidalAppClient::get_feed) | `/v2/feed/activities`: new releases of followed artists |
//! | The genres of the tracks played, for the stats | [`get_track_genres`](TidalAppClient::get_track_genres) | `/tracks?filter[id]=…&include=genres` of the newer API (`openapi.tidal.com/v2`), [`GENRES_PER_REQUEST`](crate::tidal::client::GENRES_PER_REQUEST) tracks to a request |
//! | To play a track | [`get_track_playback_url`](TidalAppClient::get_track_playback_url) | `playbackinfopostpaywall`, with the quality wanted |
//! | To play a video | [`get_video_hls_url`](TidalAppClient::get_video_hls_url) | The video's playback info |
//! | A heart, a follow | [`add_favorite_track`](TidalAppClient::add_favorite_track), [`add_favorite_album`](TidalAppClient::add_favorite_album), [`add_favorite_playlist`](TidalAppClient::add_favorite_playlist), [`follow_artist`](TidalAppClient::follow_artist), and their opposites | The favourites of the kind, by id |
//! | Playlists changed | [`create_playlist`](TidalAppClient::create_playlist), [`add_to_playlist`](TidalAppClient::add_to_playlist), [`delete_playlist`](TidalAppClient::delete_playlist) | Create, append, delete |
//! | Who is signed in | [`try_restore_session`](TidalAppClient::try_restore_session), [`fetch_and_set_profile_extras`](TidalAppClient::fetch_and_set_profile_extras) | The user; and the subscription and a profile picture, as far as they can be had |
//! | A link opened by an MPRIS client | [`get_track_by_id`](TidalAppClient::get_track_by_id) | One track |
//!
//! Adding to a playlist reads the playlist first: tidlers cannot ask TIDAL
//! to skip what is already there, so Maré looks, and adds only what is
//! missing.
//!
//! # What quality is asked for, and what is served
//!
//! The setting is one of four tiers ([`AudioQuality`](crate::config::AudioQuality)),
//! sent with every playback request. TIDAL answers with a stream and with
//! what that stream is, and the two need not agree.
//!
//! | Setting | Asked for as | A stream of |
//! |---|---|---|
//! | Low | `LOW` | AAC, 96 kbps |
//! | High | `HIGH` | AAC, 320 kbps |
//! | Lossless | `LOSSLESS` | FLAC, 16-bit, 44.1 kHz |
//! | Hi-Res, the default | `HI_RES_LOSSLESS` | FLAC, up to 24-bit, 192 kHz |
//!
//! - **The name matters.** tidlers' `HiRes` is sent as `HI_RES`, the name
//!   of a tier TIDAL has retired, and a request for a tier that no longer
//!   exists is answered with `LOSSLESS`, not with an error. Maré asks for
//!   tidlers' `HiResLossless`
//!   ([`AudioQuality::tidlers_quality`](crate::config::AudioQuality::tidlers_quality)).
//! - **A tier out of reach is answered with a lower one**, silently: when
//!   the client is not granted it (see above), and when the recording does
//!   not exist in it, which is true of most of the catalogue.
//! - **So the badge shows what was served.** The now-playing bar's two
//!   small lines ("Hi-Res Lossless", "24-bit 96 kHz") are read from the
//!   playback answer ([`StreamQuality`](crate::tidal::models::StreamQuality)),
//!   never from the setting, the catalogue's tags or the subscription, all
//!   of which only say what might be had. A lower tier than asked is logged
//!   once per track.
//!
//! # What a stream is
//!
//! | Media | TIDAL answers with | Maré makes of it |
//! |---|---|---|
//! | A track, either FLAC tier | A DASH manifest (XML): a list of segment URLs, each with a short-lived token | [`PlaybackUrl::DashManifest`], played inline |
//! | A track, either AAC tier | A manifest naming one file | [`PlaybackUrl::Direct`] |
//! | A video | A manifest wrapping the URL of an HLS playlist | That URL ([`TidalAppClient::get_video_hls_url`]) |
//!
//! With each track's stream comes its album's replay gain, which becomes
//! the engine's normalisation, and what tier it is, which becomes the
//! badge. A video's playlist carries no key, so it needs no DRM module, and
//! GStreamer plays both kinds as they come.
//!
//! A track's stream is good for an hour from when it was asked for. What the player
//! does about that is in
//! [`flows`](crate::guide::flows#a-stream-that-expires); how the manifest
//! reaches the engine is in
//! [`playback`](crate::guide::playback#what-it-is-given).
//!
//! # When TIDAL says no
//!
//! A failure shown to the user must be true, must not blame the sign-in for
//! what is the track's fault, and must not print a URL or a response body,
//! which can carry a token.
//!
//! ```mermaid
//! flowchart TB
//!     err(["A playback request failed"]) --> status{"HTTP 401?"}
//!     status -- "no" --> failed["Failed: the status, and nothing else of the answer"]
//!     status -- "yes" --> sub{"subStatus 4005 in the body?"}
//!     sub -- "yes" --> unavailable["Unavailable: this item cannot be played"]
//!     sub -- "no" --> rejected["Rejected: unavailable, or the session wants renewing"]
//!     unavailable --> skip["The queue moves to the next item, once through"]
//!     rejected --> stop["Playback stops, and the banner says why"]
//!     failed --> stop
//! ```
//!
//! TIDAL answers 401 both for a session it does not accept and for a track
//! it will not serve, so the status alone proves neither
//! ([`classify_playback_error`](crate::tidal::client::classify_playback_error)).
//! Only the explicit "asset not ready" code lets the queue skip
//! ([`PlaybackFailure::Unavailable`]): skipping on any 401 would run
//! through a whole queue in seconds when the real trouble is the session.
//!
//! Elsewhere, the absence of something is an answer, not an error:
//!
//! | Asked for | TIDAL has none | Maré returns |
//! |---|---|---|
//! | Lyrics | 404 | An empty [`TrackLyrics`](crate::tidal::models::TrackLyrics); the view says there are none |
//! | Credits | An empty list | An empty [`TrackCredits`](crate::tidal::models::TrackCredits) |
//! | A track's radio | 404 | `None`, remembered for the session, so the radio button of that track is disabled |
//! | An album's review | An error | Nothing; the album shows without one |
//!
//! A failure to *reach* TIDAL is told apart from a refusal where it changes
//! what is done: at startup a network error keeps the session and tries
//! again, where a refusal deletes it
//! ([`flows`](crate::guide::flows#restoring-the-session)).
//!
//! # Collections that come in pages
//!
//! A library can hold thousands of tracks, and TIDAL hands collections out
//! a page at a time, in two ways.
//!
//! - **By offset** (favourite tracks and albums, a playlist's entries):
//!   [`TidalAppClient::collect_pages`] asks for 100 at a time until it has
//!   as many as TIDAL said there are. It advances by how many entries came
//!   back, not by how many it asked for, so a short page in the middle does
//!   not make it skip any.
//! - **By cursor** (followed artists, each folder of the collection that
//!   holds the favourite playlists):
//!   [`TidalAppClient::collect_cursor_pages`] follows each page's cursor to
//!   the next. A page that returns the cursor it was fetched with would
//!   loop for ever, so that is an error.
//!
//! In both, a page that fails fails the whole load. A view never shows part
//! of a collection as if it were all of it.
//!
//! # What is reported back
//!
//! TIDAL's "Recently Played", its recommendations and what artists are paid
//! all rest on players reporting what was listened to. Maré reports a
//! listen when it is over, if it counted
//! ([`flows`](crate::guide::flows#counting-a-play)).
//!
//! What is sent is a `playback_session` event: the track, when the listen
//! began and ended, from which second to which, the quality asked for, and
//! where the listen came from.
//!
//! | Played from | Reported as ([`PlaybackSourceKind`](crate::tidal::models::PlaybackSourceKind)) | In TIDAL's Recently Played |
//! |---|---|---|
//! | An album's page | `ALBUM`, the album's id | The album |
//! | A playlist's page | `PLAYLIST`, its uuid | The playlist |
//! | A mix, or a track's radio | `MIX`, the mix's id (a radio is a mix) | The mix |
//! | An artist's top tracks | `ARTIST`, the artist's id | The artist |
//! | The favourites, the history, the stats, search, a link | `TRACK`, the track's id | Not shown; the listen still counts for the track |
//!
//! The source is handed along with the queue from the view that started it
//! ([`PlaybackSource`](crate::tidal::models::PlaybackSource)), and is also
//! what the now-playing bar names in the line under the artist.
//!
//! The event says which client played the track, and that has to be the
//! client the tokens belong to: tidlers' description of the Android app,
//! kept beside the PKCE credentials it goes with
//! ([`AppModel::play_reporter`](crate::state::AppModel::play_reporter)).
//! Queuing and sending are tidlers'; what Maré keeps is the policy
//! ([`crate::tidal::play_reporter`]).
//!
//! # What TIDAL's data becomes
//!
//! | Model | Is | Worth knowing |
//! |---|---|---|
//! | [`Track`] | A track, or a music video ([`is_video`](Track::is_video)) | Ids are strings throughout: TIDAL sends numbers in some answers and strings in others |
//! | [`Album`](crate::tidal::models::Album), [`Artist`](crate::tidal::models::Artist), [`Playlist`](crate::tidal::models::Playlist), [`Mix`](crate::tidal::models::Mix) | The collection's kinds | Each carries a date where the answer gave one (when it was added, followed or created; for a mix, when TIDAL last refreshed it), which is what "by date" sorts on |
//! | [`SearchResults`](crate::tidal::models::SearchResults) | Five lists and their totals | [`rows`](crate::tidal::models::SearchResults::rows) flattens them for the list on show |
//! | [`ExplorePage`](crate::tidal::models::ExplorePage) | A browse page as sections | Modules of kinds the UI has no row for are left out, and one malformed item does not lose its section |
//! | [`FeedActivity`](crate::tidal::models::FeedActivity) | A release by a followed artist | |
//! | [`TrackLyrics`](crate::tidal::models::TrackLyrics), [`TrackCredits`](crate::tidal::models::TrackCredits) | What their views show | Empty is a value |
//!
//! Every model can be serialised, because the last answer of each view is
//! kept in the cache as JSON. A field added to a model is given a default
//! (`#[serde(default)]`), so an answer cached by an older build still
//! reads.
//!
//! Pictures are not in the answers; ids of pictures are. A cover's URL is
//! made from its id and a size
//! ([`tidal_cover_url`](crate::tidal::models::tidal_cover_url)), on TIDAL's
//! image CDN.
//!
//! # What is not asked of TIDAL
//!
//! - **The play history, and the stats.** TIDAL has no "what did I play"
//!   to read back, so both are counted from Maré's own record of what was
//!   played here ([`crate::cache::plays`]), kept in the cache database.
//! - **A share link.** It is made, not fetched: the track's or album's
//!   tidal.com address behind `song.link/`
//!   ([`songlink_url`](crate::helpers::songlink_url)), which resolves it for
//!   other services in the recipient's browser. A video's link is its
//!   tidal.com address itself.
//! - **Whether there is a newer Maré.** That is asked of GitHub
//!   ([`crate::update_check`]).

#[allow(unused_imports)] // For the links above.
use crate::tidal::{
    client::{PlaybackFailure, PlaybackUrl, TidalAppClient, TidalError},
    models::Track,
};
