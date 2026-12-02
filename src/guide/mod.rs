// SPDX-License-Identifier: GPL-3.0-only

//! The guide: how Maré Player is put together, and why. Documentation only.
//!
//! Every other module documents its own piece, next to the code. These
//! pages say how the pieces fit: what talks to what, what happens in which
//! order, what is asked of TIDAL, how sound gets from a URL to the speakers,
//! and what was decided along the way. There is no code in them. They are
//! built with the rest of the documentation (`just doc-open`), where their
//! diagrams are drawn.
//!
//! | Page | What it answers |
//! |---|---|
//! | [`features`] | What the player does, feature by feature, as its user sees it, and where the code of each is |
//! | [`architecture`] | What the parts are, the loop that connects them, what each may know of the others, where each runs, and where things are kept |
//! | [`flows`] | What happens, step by step: starting up, signing in, opening a view, playing, skipping, searching, liking |
//! | [`playback`] | The GStreamer engine: the pipeline, loudness, the visualizer's tap, gapless transitions, music videos and their window |
//! | [`tidal`] | What is asked of TIDAL and what it answers: the client Maré signs in as, tokens, quality tiers, manifests, and what is reported back |
//! | [`decisions`] | What was decided and why, the rules the code keeps to, and what is not there |
//! | [`testing`] | How it is tested, what is not, and every test by name |
//!
//! # Where to start
//!
//! ```mermaid
//! flowchart LR
//!     use(["Wondering what it does"]) --> features
//!     features --> architecture
//!     new(["New to the code"]) --> architecture
//!     architecture --> flows
//!     flows --> playback
//!     flows --> tidal
//!     sound(["Something sounds or plays wrong"]) --> playback
//!     api(["TIDAL answered something odd"]) --> tidal
//!     change(["About to change something"]) --> decisions
//!     decisions --> testing
//! ```
//!
//! # How these pages are kept true
//!
//! They are doc comments, so they are read by whoever reads the code, and
//! `just check` holds them to what a machine can tell:
//!
//! - **A link to an item** that was renamed or removed fails the build of
//!   the page that names it (`just doc`). Where a page gives a number that
//!   the code has a name for (a timeout, a limit), it links the constant,
//!   and the constant is what counts.
//! - **A link to a section** (`flows#skipping-fast`) whose heading was
//!   reworded fails `just doc-links`. rustdoc itself does not look.
//! - **A diagram** that does not parse fails `just mermaid-check`.
//! - **An item without a doc comment**, public or private, fails clippy:
//!   the module pages these link to have something to say about everything
//!   in them.
//!
//! What a sentence or a diagram *says* is checked by nobody but its reader.
//! If one disagrees with the code, the code is right and the page wants
//! fixing, in the same change.
//!
//! These pages are built from the panel applet's feature set, the default.
//! The few items only the standalone build has (its header menu in
//! `src/menu.rs`, its window layout) are named here in plain text, not
//! linked, because they are not in these pages.

pub mod architecture;
pub mod decisions;
pub mod features;
pub mod flows;
pub mod playback;
pub mod testing;
pub mod tidal;
