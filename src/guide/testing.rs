// SPDX-License-Identifier: GPL-3.0-only

//! How it is tested, what is not, and every test by name. Documentation
//! only.
//!
//! 1. [How much](#how-much)
//! 2. [Where the tests are](#where-the-tests-are)
//! 3. [The two builds](#the-two-builds)
//! 4. [What a test is named](#what-a-test-is-named)
//! 5. [What the tests stand on](#what-the-tests-stand-on)
//! 6. [What `just check` holds to](#what-just-check-holds-to)
//! 7. [Fuzzing](#fuzzing)
//! 8. [What is not tested](#what-is-not-tested)
//! 9. [Trying it by hand](#trying-it-by-hand)
//! 10. [Every test](#every-test)
//!
//! # How much
//!
#![doc = include_str!(concat!(env!("OUT_DIR"), "/test_summary.md"))]
//!
//! The number is counted from the sources when the crate is built (see
//! `build.rs`), so it is the number of tests written. A few are compiled
//! into only one of the two builds, so each build runs slightly fewer;
//! `just test-matrix` prints how many ran in each.
//!
//! ```sh
//! just test-matrix    # all of them, in both builds: what CI runs
//! just test           # one run, with every feature on unless FEATURES says otherwise
//! just check          # everything else that is held to: see below
//! just coverage       # which lines the tests run, as pages (cargo-llvm-cov)
//! just fuzz           # what reads untrusted text, fed whatever a fuzzer makes up
//! ```
//!
//! # Where the tests are
//!
//! ```mermaid
//! flowchart TB
//!     subgraph unit["Beside the code: a tests module at the foot of a file in src/"]
//!         handlers["Handlers, on a real AppModel: sorting, search pages, radio, playlists, stale answers, going back"]
//!         client["The client: TIDAL's answers into models, paging, what an error means"]
//!         widgets["Widgets, laid out for real: rows, lists, lyrics, the visualizer"]
//!         engine["The engine: volumes, the sink bins, a frame"]
//!         store["The cache database and the image cache"]
//!     end
//!     subgraph integration["In tests/: through the library's public face"]
//!         types["Models, config, MPRIS types, auth states, helpers"]
//!         pictures["Image processing: circles and grids"]
//!         i18n["Translations load and resolve"]
//!     end
//!     subgraph other["Outside cargo test"]
//!         fuzz["fuzz/: the LRC parser against arbitrary text"]
//!         packaging["packaging/rpm/test_*.py: the release workflow and the packages"]
//!     end
//!     unit --> integration --> other
//! ```
//!
//! - **Unit tests** are beside what they test, where they can reach what is
//!   private: a handler's helper, a parser's internals, a widget's state.
//!   Anything that tests *behaviour* goes here.
//! - **Integration tests** (`tests/`) use the crate as another crate would.
//!   They hold the types to their contracts (what a default is, what
//!   `Display` prints, what serialises to what), which is what makes it
//!   safe to cache models as JSON and to change them later.
//! - **The packaging tests** are Python, run by the release workflow before
//!   anything is published. They read the workflow and the packaging
//!   scripts and hold them to rules (what may be uploaded, with which
//!   checks before it).
//!
//! # The two builds
//!
//! Every push runs the tests twice (`just test-matrix`): as the applet
//! (default features) and as the standalone window
//! (`--no-default-features --features wgpu`). Code behind a `cfg` is
//! otherwise compiled by nobody until it breaks a release.
//!
//! - The tests that lay out real widgets need a renderer, and are written
//!   against the CPU one. They are compiled only without `wgpu`, so they
//!   run in the applet build.
//! - What exists in one build only is tested in that build: a popup's list
//!   waiting for its configure in the applet, the window's list reporting
//!   at once in the standalone.
//! - `just check` additionally compiles everything, tests included, with
//!   all features on, so that the combination no test runs still builds.
//!
//! # What a test is named
//!
//! For what it holds to be so, as a sentence:
//! `a_stream_past_its_hour_is_reminted`,
//! `a_repeated_cursor_fails_instead_of_looping`,
//! `right_clicking_a_track_row_opens_the_tracks_page`. When one fails, its
//! name says what is no longer true, without the test being read. In
//! `tests/`, tests are grouped in a module named for what they are about,
//! and the name carries on from it (`display_name` ›
//! `first_and_last_name`).
//!
//! Older tests are named `test_*` after what they call. New ones follow the
//! sentence form, and the [list below](#every-test) is the reason: read
//! down, it should say what the code is held to.
//!
//! # What the tests stand on
//!
//! ```mermaid
//! flowchart LR
//!     handler["A handler test"] --> model["A real AppModel, from init"]
//!     cache["A cache test"] --> memory["Db on :memory:"]
//!     image["An image cache test"] --> memory
//!     image --> https["An HTTPS server on loopback, with its own certificate"]
//!     client["A client test"] --> json["JSON shaped like TIDAL's"]
//!     json --> types["tidlers' types"]
//!     types --> models["The models"]
//!     paging["A paging test"] --> closures["Closures playing TIDAL's part"]
//!     widget["A widget test"] --> renderer["iced, with the CPU renderer"]
//!     engine["An engine test"] --> gst["GStreamer, with a test source"]
//!     never(["Never: TIDAL, the keyring, the session bus"])
//! ```
//!
//! Nothing of TIDAL's, nothing on the network beyond the loopback
//! interface, and nothing that is written outside the test.
//!
//! | What | Stands on | So |
//! |---|---|---|
//! | A handler | A real [`AppModel`](crate::state::AppModel), made by `AppModel::init` with a default `cosmic::Core`, in a tokio test | Handlers are called as `update` calls them, and their effect on the model is read off it. The tasks they return are dropped, or counted |
//! | The cache | [`Db::open`](crate::cache::Db::open) on `:memory:` | The real engine and the real SQL, with nothing left behind |
//! | Fetching a cover | An HTTPS server in the test, on the loopback interface, with a certificate made for the run | The "`https://` only" rule is tested as it is, not relaxed for tests |
//! | What TIDAL answers | JSON written to the shape of a real answer, read into tidlers' own types, then converted | A field that tidlers or TIDAL changes breaks a test here before it breaks a view |
//! | Paging | The page walkers, given closures that play TIDAL's part: a short page, a repeated cursor, a failure half way | The loops are tested without a network |
//! | A widget | The widget, laid out and operated on by iced with the CPU renderer | A row's real height, a list's real scroll offset |
//! | The engine | GStreamer itself: the sink bins are built, a frame is pulled from a test source | The tests need GStreamer's base plugins installed, as building does |
//! | Time | A value passed in (`Instant`, a `Duration`) | Nothing sleeps to test a timeout (`stream_expiring` in [`crate::handlers::playback`], [`WheelVolume::steps`](crate::state::WheelVolume::steps)) |
//!
//! No test signs in, and none touches the keyring or the session bus. Two
//! things are read from the machine the tests run on: a model made by
//! `init` starts from the user's settings, as the player does, and one test
//! reads the desktop's lists of who opens `tidal://` links. Neither is
//! written to.
//!
//! # What `just check` holds to
//!
//! `just check` is what CI gates on, with `just test-matrix`. In order:
//!
//! | Check | Fails on |
//! |---|---|
//! | `cargo fmt --check` | Code not formatted |
//! | `cargo clippy -D warnings`, on the workspace with every feature and again as the standalone build | Any warning, dead code, an item without a doc comment, and in `src/` any `unwrap`, `expect`, `panic!` or indexing |
//! | `cargo test --no-run --all-features` | A test that no longer compiles |
//! | `just complexity` | A function or closure, in either crate, with a cyclomatic complexity over 20, measured by `rust-code-analysis-cli`; what is over it and let be is listed in `tools/complexity/exempt.toml`, with why |
//! | `cargo machete` | A dependency nothing uses |
//! | `cog check` | A commit since the last release that is not a Conventional Commit |
//! | `just doc` | A rustdoc warning: most often a link in these pages to something renamed or removed |
//! | `just doc-links` | A link to a section of a page that has no such section |
//! | `just mermaid-check` | A diagram in these pages that does not parse |
//! | `cargo deny check licenses` | A dependency under a licence that is not on the list |
//! | `cargo audit` | A security advisory against a dependency, unless listed with the reason it cannot bite |
//! | `just npm-audit` | A security advisory against a package the website's tools or the diagram check install with npm |
//! | `just i18n-check` | A language missing a string the English has |
//!
//! A tool that is not installed is skipped with a line saying so, which is
//! right on a laptop. CI installs them all.
//!
//! A function's complexity is its own: a closure in it is measured for
//! itself, and held to the same ceiling. The step says which functions
//! are over it and let be, and fails on any other, and on an entry of
//! the list that excuses nothing. `just complexity --list 11` lists
//! everything at 11 or above. The release of `rust-code-analysis-cli` on
//! crates.io is older than some of the Rust written here and can't parse
//! it, which the step says rather than give numbers that would be wrong:
//! it is built from its repository.
//!
//! Beside these, on GitHub: coverage is measured and sent to Codecov with
//! the test results, CodeQL analyses the code and the workflows, and the
//! OpenSSF Scorecard checks how the project is run.
//!
//! # Fuzzing
//!
//! One function reads text that arrives from the network and picks it
//! apart by hand: [`parse_lrc`](crate::tidal::models::parse_lrc), which
//! turns TIDAL's timed lyrics into lines. `just fuzz` feeds it arbitrary
//! text (cargo-fuzz, on a nightly toolchain, for a minute unless told
//! otherwise) and fails if it ever panics.
//!
//! ```sh
//! just fuzz                 # every target, 60 s each
//! just fuzz lrc_parse 600   # one target, ten minutes
//! just fuzz lrc_parse 0     # until interrupted
//! ```
//!
//! Everything else that arrives from TIDAL is parsed by serde into typed
//! models, in tidlers or here. The fuzz crate is a workspace of its own,
//! with its own lockfile (`fuzz/`).
//!
//! # What is not tested
//!
//! - **TIDAL itself.** No test talks to the service: it needs an account,
//!   and its answers are not ours to fix. What is tested is what is made of
//!   answers shaped like TIDAL's. When TIDAL changes a shape, the first to
//!   know is a user, and the fix comes with a test of the new shape.
//! - **Sound.** The pipelines are built and their parts checked; nothing
//!   listens to what comes out. Gapless, normalisation and the hand-over
//!   to a re-minted stream are tried by ear.
//! - **How it looks.** Layout is tested where a number can be wrong (a
//!   row's height, where a list scrolls to). Whether a view looks right is
//!   seen in the two builds, by eye.
//! - **The desktop.** The keyring, the session bus services, the popup in
//!   a real panel and the video window's process are not started by any
//!   test.
//! - **Signing in.** The authorize URL is tested; the browser's part is
//!   not.
//!
//! # Trying it by hand
//!
//! ```sh
//! just run                  # the applet build, from a terminal, logging to it
//! just run-standalone       # the window
//! RUST_LOG=debug just run   # more of the log; the level set in Settings applies otherwise
//!
//! just install              # into /usr (needs sudo); the panel then runs it in place of the old one
//! just restart              # only that swap, as yourself
//! journalctl --user _COMM=cosmic-panel -f | grep --line-buffered CosmicExtAppletMare
//! ```
//!
//! A change to the UI wants trying in both builds: the tests will not say
//! that a popup looks wrong. A debug build marks itself on
//! the main menu, and one made by `just build-debug` or `just run-debug`
//! (the `profiling` feature) on `kill -USR1` writes a flame graph of the
//! next ten seconds to `/tmp/mare-flamegraph.svg`. Ctrl+Shift+S saves a picture of
//! the window to `~/Pictures`.
//!
//! All but the most frequent messages `update` handles are in the log, so
//! a session can be read back: what was clicked, what TIDAL answered, what
//! the engine did.
//!
//! # Every test
//!
//! Unit tests first, by module, then the integration tests, by file. Within
//! each, a line per group of tests, in the order they are written.
//!
#![doc = include_str!(concat!(env!("OUT_DIR"), "/test_inventory.md"))]
