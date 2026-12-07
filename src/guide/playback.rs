// SPDX-License-Identifier: GPL-3.0-only

//! The GStreamer engine: the pipeline, loudness, the visualizer's tap,
//! gapless transitions, music videos and their window. Documentation only.
//!
//! The code is [`crate::playback`] and, for the popped-out window, the
//! `mare_video_window` crate. What decides *when* a pipeline is built and
//! dropped is [`crate::handlers::playback`], walked through in
//! [`flows`](crate::guide::flows#playing-a-track).
//!
//! 1. [One engine](#one-engine)
//! 2. [What it is given](#what-it-is-given)
//! 3. [The pipeline](#the-pipeline)
//! 4. [Two volumes](#two-volumes)
//! 5. [The visualizer's tap](#the-visualizers-tap)
//! 6. [Gapless](#gapless)
//! 7. [What the engine says, and how it is heard](#what-the-engine-says-and-how-it-is-heard)
//! 8. [Starting in the middle](#starting-in-the-middle)
//! 9. [Video frames](#video-frames)
//! 10. [The video window](#the-video-window)
//!
//! # One engine
//!
//! Tracks and music videos play through the same type, [`MediaPlayer`], a
//! thin layer over GStreamer's `playbin3` (or `playbin`, where the newer one
//! is missing). A video is a track with a picture: volume, seeking, the
//! position, pausing and the visualizer are written once and work for both.
//!
//! A `MediaPlayer` is one pipeline playing one stream, or, when gapless,
//! one stream after another. The app holds at most one of each kind
//! ([`AppModel::media_player`](crate::state::AppModel::media_player),
//! [`AppModel::video_player`](crate::state::AppModel::video_player)), and
//! never both at once. Dropping it stops the sound: `Drop` sets the
//! pipeline to `Null`.
//!
//! Nothing in the engine knows about TIDAL, queues or the UI. GStreamer is
//! used through its Rust bindings, with its plugins loaded from the system
//! at run time: decoding needs the base, good, bad and libav plugin sets
//! installed.
//!
//! # What it is given
//!
//! | Media | The URI | From |
//! |---|---|---|
//! | A lossless or hi-res track | `data:application/dash+xml;base64,...`: TIDAL's DASH manifest itself, inline | [`PlaybackUrl::DashManifest`], through [`PlaybackUrl::as_url`] |
//! | An AAC track | An `https://` URL of the file | [`PlaybackUrl::Direct`] |
//! | A music video | An `https://` URL of an HLS playlist (`.m3u8`) | [`TidalAppClient::get_video_hls_url`](crate::tidal::client::TidalAppClient::get_video_hls_url) |
//!
//! The manifest is handed over inline, so nothing is written to disk to be
//! played, and nothing of a stream is left behind. It works because TIDAL's
//! manifests are static and list every segment by an absolute URL: the
//! demuxer never needs to fetch the manifest again, which it could not do
//! from a `data:` URI.
//!
//! # The pipeline
//!
//! ```mermaid
//! flowchart LR
//!     uri(["The URI"]) --> playbin["playbin3: fetch, demux, decode"]
//!     playbin -- "audio" --> conv["audioconvert, audioresample"]
//!     conv --> rg["volume, named rg: replay gain"]
//!     rg --> tee{"tee"}
//!     tee --> q1["queue"] --> sink["autoaudiosink"] --> out(["PipeWire or PulseAudio"])
//!     tee --> q2["queue"] --> tapconv["audioconvert, audioresample"]
//!     tapconv --> caps["capsfilter: F32LE, 44.1 kHz, stereo"]
//!     caps --> tap["appsink: sync, drop"] --> analyzer(["The spectrum analyzer"])
//!     playbin -- "video, if any" --> vconv["videoconvert, videoscale"]
//!     vconv --> vsink["appsink: RGBA, 640 wide, drop"] --> frame(["The latest frame"])
//! ```
//!
//! [`MediaPlayer::build`] makes the playbin and gives it two sinks of its
//! own: an audio sink bin for every stream (`build_audio_sink_bin`) and a
//! video sink bin for videos (`build_video_sink_bin`).
//!
//! - **What is heard is not resampled for the visualizer's sake.** The
//!   analyzer wants 44.1 kHz float stereo. That format is asked for after
//!   the `tee`, in the tap's branch alone, so the branch that is heard
//!   reaches the sink at the stream's own rate and depth: a 24-bit, 96 kHz
//!   track stays one.
//! - **The tap cannot stall the sound.** Its `appsink` keeps eight buffers
//!   and drops the rest, and it takes no part in the pipeline's state
//!   changes (`async=false`): a sink that drops would otherwise never
//!   finish prerolling, and a resume would wait for it in silence.
//! - **The tap is on the clock.** With `sync(true)` it hands over each
//!   buffer when the audio sink plays it, so the bars move with what is
//!   heard, not with what has been decoded. `log_tap_drift` measures how
//!   well, at `trace` level.
//!
//! # Two volumes
//!
//! Loudness has two stages, and they multiply.
//!
//! | Stage | Where | Set to | By |
//! |---|---|---|---|
//! | Normalisation | The `volume` element named `rg` | 10^(dB/20) ([`db_to_linear`]) of the track's album replay gain, as TIDAL gives it; for a video, of a fixed pre-amp ([`Config::video_preamp_db`](crate::config::Config::video_preamp_db)), since TIDAL gives videos none | [`MediaPlayer::set_replay_gain`], and the gapless handover |
//! | The user's volume | playbin's own `volume` | The slider's value, cubed ([`perceptual_to_gst_volume`]) | [`MediaPlayer::set_volume`] |
//!
//! The slider's value is cubed because playbin takes a linear gain, and the
//! sound servers show and taper volumes on a cubic curve. Cubed, the system
//! mixer shows the same percentage as Maré's slider, and the volume fades
//! evenly towards silence instead of dropping off near the bottom.
//!
//! Normalisation is one named element so that it can be changed while
//! playing, which gapless needs: the next track has another gain.
//!
//! # The visualizer's tap
//!
//! ```mermaid
//! sequenceDiagram
//!     participant G as GStreamer, a streaming thread
//!     participant A as SharedSpectrumAnalyzer
//!     participant W as VisualizerWidget, the UI thread
//!     loop each buffer, as it is played
//!         G->>A: push_stereo_samples
//!     end
//!     loop about 30 times a second, while active
//!         W->>A: compute: FFT, bands
//!         A-->>W: a level per band, left and right
//!         W->>W: smooth, redraw if a bar moved
//!     end
//! ```
//!
//! The analyzer ([`crate::audio::spectrum`]) keeps the last samples of each
//! channel and, when asked, runs an FFT over them and folds the bins into
//! bands spaced logarithmically, as pitch is heard. It is made once, at startup, with
//! one band per bar, and shared by every pipeline that comes and goes, so
//! the bars carry on across tracks.
//!
//! The widget ([`crate::views::visualizer`]) asks for its own redraws and
//! reads the analyzer while drawing. It sends no message: the bars animate
//! without `update` or `view` running, and only their small rectangle is
//! redrawn. When playback pauses or stops the app marks it inactive
//! ([`VisualizerState::set_active`](crate::views::visualizer::VisualizerState::set_active))
//! and the bars fall to rest; the tick keeps running until they have.
//!
//! # Gapless
//!
//! ```mermaid
//! sequenceDiagram
//!     participant H as handlers
//!     participant M as MediaPlayer
//!     participant P as playbin
//!     H->>M: set_next(URI of the next track, its gain)
//!     Note over P: the current stream nears its end
//!     P->>M: about-to-finish, on a streaming thread
//!     M->>P: rg takes the next gain, uri becomes the next URI
//!     Note over P: the next stream starts, with no gap
//!     P->>M: stream-start, on the bus
//!     H->>M: poll, at the next tick: transitions is now 1
//!     H->>H: handle_gapless_advance
//!     H->>M: set_next(the one after)
//! ```
//!
//! Setting `uri` in `about-to-finish` is playbin's own way to gapless: the
//! next stream is fetched and decoded while the current one plays out, and
//! joined to it. The engine's part is small:
//!
//! - it keeps what was staged ([`MediaPlayer::set_next`]) until playbin asks,
//!   and gives it once. If nothing is staged, the stream simply ends;
//! - it counts every start of a stream after the first
//!   ([`MediaPlayer::transitions`]), which is the only sign that a
//!   transition happened. The pipeline changed track by itself, and the app
//!   finds out at its next tick.
//!
//! So for up to half a second after a gapless transition, the now-playing
//! bar names the track that has just ended. The sound is right; the label
//! follows, and the quality badge with it: what TIDAL served for the staged
//! track is kept beside it
//! ([`AppModel::next_stream_quality`](crate::state::AppModel::next_stream_quality))
//! and becomes the badge when that track starts.
//!
//! Staging happens once per track, when it starts
//! ([`AppModel::handle_preload_next_track`](crate::state::AppModel::handle_preload_next_track)),
//! and what is staged follows the repeat mode at that moment: the same
//! track for repeat-one, the first for repeat-all at the queue's end.
//! Videos are not staged.
//!
//! # What the engine says, and how it is heard
//!
//! A pipeline reports on its bus. Nothing listens to the bus; it is drained
//! by [`MediaPlayer::poll`], called from the app's tick.
//!
//! | On the bus | What `poll` does |
//! |---|---|
//! | An error | Logs it, and remembers: `poll` returns `true` from then on |
//! | A warning | Logs it |
//! | End of stream | Remembers ([`MediaPlayer::is_eos`]) |
//! | A stream starts | Counts it, after the first ([`MediaPlayer::transitions`]) |
//! | Buffering, at some percent | Holds the pipeline paused below 100 and sets it playing at 100, if the user wants it playing |
//! | The pipeline's state changed | Logs it, at `debug` |
//!
//! The buffering rule is the usual one for network streams, with one care:
//! it obeys what the user last asked for ([`MediaPlayer::pause`] and
//! [`MediaPlayer::resume`] record it), so a stream that finishes buffering
//! while paused stays paused.
//!
//! What is asked of the engine between ticks is cheap and direct: the
//! position ([`MediaPlayer::position_secs`]) and a seek
//! ([`MediaPlayer::seek_secs`], to the nearest key frame).
//!
//! # Starting in the middle
//!
//! Two things start a stream somewhere other than its beginning: a stream
//! minted again after its URL expired ([`MediaPlayer::new_audio_at`]), and
//! a video coming back from its window ([`MediaPlayer::new_video_at`]).
//!
//! A seek sent before a stream can be sought is dropped without a word, and
//! an HLS stream cannot be sought until its playlist has been fetched. So
//! the pipeline starts paused and a short-lived thread
//! (`resume_seek_then_play`) waits until the stream has a duration, seeks,
//! checks that the position moved, tries again a few times if not, and only
//! then lets it play. Nothing is heard from the beginning first. While that
//! thread works, the buffering rule above is told the user does *not* want
//! it playing, so that the tick cannot start it early.
//!
//! # Video frames
//!
//! The video sink scales every frame to a fixed width ([`FRAME_W`](crate::playback::FRAME_W)) and
//! keeps the newest in a shared slot ([`FrameBuffer`]); older ones are
//! dropped. The view takes whatever is in the slot each time it draws,
//! which the app's tick makes happen about thirty times a second while a
//! video plays inline. The height follows the picture, so there are no
//! black bars. The fixed width is deliberate: an adaptive stream changes
//! resolution as it goes, and a renderer handed frames of changing size
//! would allocate a new texture each time.
//!
//! This is a small picture drawn by the UI toolkit, which is all a popup
//! in the panel has room for.
//!
//! # The video window
//!
//! A panel applet cannot open an ordinary window: the applet runtime makes
//! every surface a child of the panel. So the window is another program,
//! `mare-video-window`, which is nothing but a playbin and a video sink
//! that opens its own window. It has no TIDAL client, no account and no UI
//! toolkit.
//!
//! ```mermaid
//! sequenceDiagram
//!     participant A as the applet
//!     participant C as mare-video-window
//!     A->>A: drop the inline pipeline
//!     A->>C: start: url, position, volume, pre-amp, as arguments
//!     C->>C: play from the position, at full resolution
//!     loop twice a second
//!         C-->>A: position 83.250
//!     end
//!     A->>C: pause, resume, seek 120.000, volume 0.4
//!     C-->>A: eos
//!     A->>C: play 0 url-of-the-next-video
//!     Note over C: the user closes the window
//!     C-->>A: closed
//!     A->>A: a new inline pipeline, at the last position
//! ```
//!
//! | The applet writes, a line each, to the child's stdin | |
//! |---|---|
//! | `play <seconds> <url>` | Another video, in the same window |
//! | `seek <seconds>`, `volume <0 to 1>`, `pause`, `resume` | The transport |
//! | `quit` | Close |
//!
//! | The child writes to its stdout | |
//! |---|---|
//! | `position <seconds>` | About twice a second |
//! | `eos` | The video ended |
//! | `closed` | The window was closed, or the sink failed |
//!
//! Three rules keep the two processes from disagreeing about who plays:
//!
//! - **One decoder at a time.** The applet drops its inline pipeline before
//!   it starts the child, and the child is killed before a pipeline is made
//!   inline again. No decoded picture crosses between them; each fetches
//!   and decodes the stream itself.
//! - **The child cannot outlive the applet.** It exits when its stdin
//!   closes. The applet's handle kills it when dropped
//!   ([`VideoWindowChild`]).
//! - **A dead child is noticed.** The thread that reads the child's stdout
//!   sends `closed` itself when the pipe ends, whatever the child managed to
//!   say. And a command that cannot be written means the child is gone:
//!   the next video then plays inline ([`VideoWindowChild::send`]).
//!
//! The window picks the stream's best variant from the start (it tells the
//! demuxer the connection is fast), where the inline picture, 640 wide, has
//! no use for one.

#[allow(unused_imports)] // For the links above.
use crate::{
    playback::{FrameBuffer, MediaPlayer, VideoWindowChild, db_to_linear, perceptual_to_gst_volume},
    tidal::client::PlaybackUrl,
};
