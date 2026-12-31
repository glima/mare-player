// SPDX-License-Identifier: GPL-3.0-only

//! Persisted configuration schema for Maré Player.
//!
//! Settings are stored via COSMIC's config system and survive restarts.
//! The [`Config`] struct is the single source of truth for user preferences
//! such as audio quality, cache limits, and notification toggles.
//!
//! # The names the data is kept under
//!
//! The applet is `cosmic-ext-applet-mare`, with the id
//! `io.github.glima.CosmicExtAppletMare`: the `cosmic-` names are for
//! COSMIC's own software, and what others make for it is asked to be
//! `cosmic-ext-`. Its data is kept under other names: the settings under
//! [`SETTINGS_ID`], the sign-in and the plays under [`DATA_NAME`]. These are
//! the names the versions up to 0.4.2 go by, and keep their data under. So a
//! player of either kind finds what one of the other kind left, and no
//! upgrade has anything to move: what is not moved cannot be lost in the
//! moving, and the plays cannot be had again.

use std::path::PathBuf;

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use serde::{Deserialize, Serialize};

/// The name COSMIC's config system keeps the settings under. For the
/// applet it is not its [`APP_ID`](cosmic::Application::APP_ID): see the
/// [module](self). The standalone window has settings of its own.
#[cfg(feature = "panel-applet")]
pub const SETTINGS_ID: &str = "io.github.cosmic-applet-mare";
/// The name COSMIC's config system keeps the settings under: the window's
/// own, apart from the applet's.
#[cfg(not(feature = "panel-applet"))]
pub const SETTINGS_ID: &str = "io.github.mare-player";

/// The name the sign-in and the plays are kept under, in both builds: the
/// keyring's service, and the cache database's directory. It is not the
/// applet's name: see the [module](self).
pub const DATA_NAME: &str = "cosmic-applet-mare";

/// One of the user's directories, as the desktop has it.
///
/// In a Flatpak, `XDG_CONFIG_HOME` and the others are the sandbox's own,
/// under `~/.var/app`. The desktop's is elsewhere: where
/// `HOST_XDG_CONFIG_HOME` says, which Flatpak sets when the desktop has it
/// somewhere of its choosing, and otherwise where it is by default, in the
/// home directory. COSMIC's config system finds the settings by the same
/// rule. What of the desktop's the sandbox has is what its manifest asks
/// for (`packaging/flatpak`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserDir {
    /// `~/.config`: the settings, and the desktop's list of what opens what.
    Config,
    /// `~/.cache`: the plays, in [`DATA_NAME`].
    Cache,
    /// `~/.local/share`: the desktop entries the user installed.
    Data,
}

impl UserDir {
    /// The directory on the desktop this process runs on.
    pub fn on_the_desktop(self) -> Option<PathBuf> {
        let sandboxed = std::env::var_os("FLATPAK_ID").is_some();
        self.given(sandboxed, |name| std::env::var_os(name).map(PathBuf::from), dirs::home_dir())
    }

    /// The directory, given whether this is a Flatpak, the environment and
    /// the home directory.
    fn given(self, sandboxed: bool, env: impl Fn(&str) -> Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
        let (own, hosts, by_default): (fn() -> Option<PathBuf>, _, _) = match self {
            Self::Config => (dirs::config_dir, "HOST_XDG_CONFIG_HOME", ".config"),
            Self::Cache => (dirs::cache_dir, "HOST_XDG_CACHE_HOME", ".cache"),
            Self::Data => (dirs::data_dir, "HOST_XDG_DATA_HOME", ".local/share"),
        };
        if sandboxed { env(hosts).or_else(|| home.map(|home| home.join(by_default))) } else { own() }
    }
}

/// Audio quality settings for TIDAL playback
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioQuality {
    /// Low quality (96 kbps AAC)
    Low,
    /// High quality (320 kbps AAC)
    High,
    /// Lossless quality (FLAC 16-bit/44.1kHz)
    Lossless,
    /// Hi-Res quality (FLAC up to 24-bit/192kHz)
    #[default]
    HiRes,
}

impl AudioQuality {
    /// Label for the Settings dropdown: TIDAL's tier name plus what it actually
    /// delivers.
    ///
    /// Deliberately the same vocabulary the now-playing badge uses for the
    /// *served* stream, so "what I asked for" and "what I'm getting" can be
    /// compared directly, and phrased like TIDAL's own client ("16-bit,
    /// 44.1 kHz" / "Up to 24-bit, 192 kHz").
    ///
    /// Not localized, for the same reason the log-level dropdown isn't: the
    /// content is TIDAL's tier names and unit-bearing specs. The badge renders
    /// the tier straight from the API response, so translating this side alone
    /// would put the two halves of that comparison in different languages. The
    /// prose *underneath* the dropdown (`quality-description-*`) is localized —
    /// that's where anything explanatory belongs.
    pub fn display_name(&self) -> &'static str {
        match self {
            AudioQuality::Low => "Low — 96 kbps AAC",
            AudioQuality::High => "High — 320 kbps AAC",
            AudioQuality::Lossless => "Lossless — 16-bit, 44.1 kHz",
            AudioQuality::HiRes => "Hi-Res Lossless — up to 24-bit, 192 kHz",
        }
    }

    /// The tier asked of TIDAL, as tidlers names it. Its `Display` is the
    /// name TIDAL's API gives the tier, `HI_RES_LOSSLESS` for
    /// [`HiRes`](Self::HiRes): what a playback request and a play's report
    /// carry.
    pub fn to_tidlers(self) -> tidlers::client::models::playback::AudioQuality {
        use tidlers::client::models::playback::AudioQuality as Tier;
        match self {
            AudioQuality::Low => Tier::Low,
            AudioQuality::High => Tier::High,
            AudioQuality::Lossless => Tier::Lossless,
            AudioQuality::HiRes => Tier::HiResLossless,
        }
    }
}

impl AsRef<str> for AudioQuality {
    fn as_ref(&self) -> &str {
        self.display_name()
    }
}

/// Console/journal log verbosity.
///
/// Controls the base level of the terminal (journal) log layer only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogLevel {
    /// Only errors.
    Error,
    /// Warnings and errors.
    Warn,
    /// Informational messages and above (the default).
    #[default]
    Info,
    /// Debug messages and above.
    Debug,
    /// Everything, including trace-level spans.
    Trace,
}

impl LogLevel {
    /// The `EnvFilter` base directive string for this level.
    pub fn as_filter_str(&self) -> &'static str {
        match self {
            LogLevel::Error => "error",
            LogLevel::Warn => "warn",
            LogLevel::Info => "info",
            LogLevel::Debug => "debug",
            LogLevel::Trace => "trace",
        }
    }

    /// Human-readable label for the settings dropdown.
    pub fn display_name(&self) -> &'static str {
        match self {
            LogLevel::Error => "Error",
            LogLevel::Warn => "Warning",
            LogLevel::Info => "Info (default)",
            LogLevel::Debug => "Debug",
            LogLevel::Trace => "Trace",
        }
    }
}

impl AsRef<str> for LogLevel {
    fn as_ref(&self) -> &str {
        self.display_name()
    }
}

/// What a collection list (favourites, artists, playlists, mixes) is
/// ordered by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKey {
    /// By title, ignoring case and accents.
    #[default]
    Name,
    /// By date: when it joined the collection, or for mixes, when TIDAL
    /// last refreshed it. (Saved in the config, so the name stays.)
    DateAdded,
}

/// How a collection list is ordered: a key and a direction. Defaults to A–Z.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListSort {
    /// What the list is ordered by.
    pub key: SortKey,
    /// Z–A, or newest first.
    pub descending: bool,
}

impl ListSort {
    /// The sort after pressing `key`'s button: pressing the active key flips
    /// the direction; another key becomes active in its natural direction,
    /// A–Z or newest first.
    pub fn pressed(self, key: SortKey) -> Self {
        if key == self.key {
            Self { key, descending: !self.descending }
        } else {
            Self { key, descending: key == SortKey::DateAdded }
        }
    }
}

/// Configuration for Maré Player
#[derive(Debug, Clone, CosmicConfigEntry, PartialEq)]
#[version = 2]
pub struct Config {
    /// Preferred audio quality for playback
    pub audio_quality: AudioQuality,
    /// Maximum image cache size in megabytes
    pub image_cache_max_mb: u32,
    /// Console/journal log verbosity
    pub log_level: LogLevel,
    /// Volume level (0.0 to 1.0), persisted across restarts
    pub volume_level: f32,
    /// Fixed loudness pre-amp applied to music **videos**, in decibels.
    ///
    /// TIDAL authors replay-gain for audio tracks but **not** for videos, so
    /// videos get a fixed pre-amp instead. TIDAL album gains cluster around
    /// -7..-11 dB, so the -8 dB default brings videos roughly in line with
    /// normalized tracks.
    pub video_preamp_db: f32,
    /// How the favourite tracks list is ordered.
    pub favorite_tracks_sort: ListSort,
    /// How the favourite albums list is ordered.
    pub favorite_albums_sort: ListSort,
    /// How the followed artists list is ordered.
    pub followed_artists_sort: ListSort,
    /// How the playlists list is ordered.
    pub playlists_sort: ListSort,
    /// How the mixes & radio list is ordered.
    pub mixes_sort: ListSort,
    /// Whether to ask GitHub, once per run, if a newer release is out.
    pub check_for_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            audio_quality: AudioQuality::HiRes,
            image_cache_max_mb: 200,
            log_level: LogLevel::Info,
            volume_level: 1.0,
            video_preamp_db: -8.0,
            favorite_tracks_sort: ListSort::default(),
            favorite_albums_sort: ListSort::default(),
            followed_artists_sort: ListSort::default(),
            playlists_sort: ListSort::default(),
            mixes_sort: ListSort::default(),
            check_for_updates: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ListSort, SortKey, UserDir};
    use std::path::PathBuf;

    #[test]
    fn in_a_flatpak_a_users_directory_is_the_desktops_and_not_the_sandboxs() {
        let home = || Some(PathBuf::from("/home/someone"));
        // Where the desktop has it by default: Flatpak says nothing.
        let unset = |_: &str| None;
        assert_eq!(UserDir::Config.given(true, unset, home()), Some("/home/someone/.config".into()));
        assert_eq!(UserDir::Cache.given(true, unset, home()), Some("/home/someone/.cache".into()));
        assert_eq!(UserDir::Data.given(true, unset, home()), Some("/home/someone/.local/share".into()));
        // Where the desktop has it somewhere else: Flatpak says where.
        let set = |name: &str| (name == "HOST_XDG_CACHE_HOME").then(|| PathBuf::from("/elsewhere/cache"));
        assert_eq!(UserDir::Cache.given(true, set, home()), Some("/elsewhere/cache".into()));
        assert_eq!(UserDir::Config.given(true, set, home()), Some("/home/someone/.config".into()));
    }

    #[test]
    fn outside_a_flatpak_a_users_directory_is_where_the_environment_has_it() {
        // Whatever Flatpak's variables say: they are not this process's.
        let set = |_: &str| Some(PathBuf::from("/elsewhere"));
        assert_eq!(UserDir::Config.given(false, set, None), dirs::config_dir());
        assert_eq!(UserDir::Cache.given(false, set, None), dirs::cache_dir());
        assert_eq!(UserDir::Data.given(false, set, None), dirs::data_dir());
    }

    const A_Z: ListSort = ListSort { key: SortKey::Name, descending: false };
    const Z_A: ListSort = ListSort { key: SortKey::Name, descending: true };
    const OLDEST: ListSort = ListSort { key: SortKey::DateAdded, descending: false };
    const NEWEST: ListSort = ListSort { key: SortKey::DateAdded, descending: true };

    #[test]
    fn lists_start_a_to_z() {
        assert_eq!(ListSort::default(), A_Z);
    }

    #[test]
    fn the_active_button_reverses_and_the_other_starts_in_its_natural_direction() {
        assert_eq!(A_Z.pressed(SortKey::Name), Z_A);
        assert_eq!(Z_A.pressed(SortKey::Name), A_Z);
        assert_eq!(NEWEST.pressed(SortKey::DateAdded), OLDEST);
        assert_eq!(OLDEST.pressed(SortKey::DateAdded), NEWEST);
        // Switching keys ignores the previous direction.
        for from in [A_Z, Z_A] {
            assert_eq!(from.pressed(SortKey::DateAdded), NEWEST);
        }
        for from in [NEWEST, OLDEST] {
            assert_eq!(from.pressed(SortKey::Name), A_Z);
        }
    }
}
