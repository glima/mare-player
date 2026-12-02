// SPDX-License-Identifier: GPL-3.0-only

//! Maré Player: a TIDAL player for the COSMIC™ desktop.
//!
//! It streams TIDAL in lossless and hi-res, plays its music videos, and
//! browses the account's library and TIDAL's catalogue. The same sources
//! build a **panel applet**, a button in the panel with a popup, and a
//! **standalone window**; the `panel-applet` feature decides which.
//!
//! This is the library the binary is a thin `main` over. It is not meant
//! to be used by anything else: it is a library so that its modules can be
//! tested and documented, and what is `pub` here is public to the crate's
//! own tests and docs.
//!
//! # Start here
//!
//! The [`guide`] is the way in: how the parts go together, what happens in
//! which order, how sound gets to the speakers, what is asked of TIDAL,
//! what was decided, and how it is tested. Each module below then says
//! what its own piece does.
//!
//! ```mermaid
//! flowchart TB
//!     shell(["The panel button and its popup, or a window"]) -- "a Message" --> update["app: update"]
//!     update --> handlers["handlers"]
//!     handlers -- "change" --> state[("state: AppModel")]
//!     state -- "is drawn by" --> views["views"]
//!     views --> shell
//!     handlers -- "ask" --> tidal["tidal: the client, over tidlers"]
//!     tidal <--> service(["TIDAL"])
//!     tidal -- "session" --> keyring[("The keyring")]
//!     handlers -- "a stream URL" --> playback["playback: GStreamer"]
//!     playback --> speakers(["The speakers"])
//!     playback -- "PCM" --> audio["audio: spectrum"] --> views
//!     handlers <--> cache[("cache: views, covers, history")]
//!     handlers <--> bus(["The session bus: MPRIS"])
//! ```
//!
//! | To find out | Read |
//! |---|---|
//! | What it does, feature by feature | [`guide::features`] |
//! | What the parts are and how they talk | [`guide::architecture`] |
//! | What happens when something is done | [`guide::flows`] |
//! | How a stream becomes sound and picture | [`guide::playback`] |
//! | What is asked of TIDAL, and what it answers | [`guide::tidal`] |
//! | What must not be undone by accident | [`guide::decisions`] |
//! | How it is tested, and every test by name | [`guide::testing`] |
//!
//! # The modules
//!
//! | Module | What it is |
//! |---|---|
//! | [`app`] | The application: init, the subscriptions, and `update` |
//! | [`state`] | The model: everything that outlives the popup |
//! | [`messages`] | Every message that changes the model |
//! | [`handlers`] | What happens on each message |
//! | [`views`] | What each view looks like, and the components they share |
//! | [`tidal`] | Everything that speaks TIDAL: the client, its models, sign-in, and what goes with a player (MPRIS, the history, play reports) |
//! | [`playback`] | The GStreamer engine for tracks and music videos |
//! | [`audio`] | The spectrum analyzer behind the visualizer |
//! | [`cache`] | The embedded database: last-seen views, covers, the play history |
//! | [`image_cache`] | Covers: fetched, kept, and made round |
//! | [`config`] | The settings |
//! | [`update_check`] | Whether a newer release is out |
//! | [`logging`], [`helpers`], [`i18n`] | The rest |
//!
//! The header menu of the standalone window is in `src/menu.rs`, which the
//! applet's feature set leaves out of these pages. The window a video pops
//! out into is a crate of its own, `mare_video_window`, beside this one.
//!
//! # How much of it is tested
//!
#![doc = include_str!(concat!(env!("OUT_DIR"), "/test_summary.md"))]
//! They are listed by name, in their groups, in [`guide::testing`].
//!
//! # Building these pages
//!
//! ```sh
//! just doc-open
//! ```
//!
//! That builds the documentation with private items, which is most of an
//! application, and with its diagrams drawn. Plain `cargo doc` builds the
//! same pages with each diagram as the text it was written as.

pub mod app;
pub mod audio;
pub mod cache;
pub mod config;
pub mod guide;
pub mod handlers;
pub mod helpers;
pub mod i18n;
pub mod image_cache;
pub mod logging;
#[cfg(not(feature = "panel-applet"))]
pub mod menu;
pub mod messages;
pub mod playback;
pub mod state;
pub mod tidal;
pub mod update_check;
pub mod views;
