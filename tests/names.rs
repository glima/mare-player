// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for the names the player goes by.
//!
//! The applet's name and id are written in several places that no compiler
//! compares: the sources, the desktop entry, the AppStream metadata, the
//! justfile and the three kinds of package. And the names its data is kept
//! under are not its own (`cosmic_ext_applet_mare::config`), which a search
//! and replace would not know.

// Relax production safety lints for test code — clarity over strictness.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use cosmic_ext_applet_mare::config::{DATA_NAME, SETTINGS_ID};

/// A file of the repository, by its path from the top.
fn file(path: &str) -> String {
    let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

mod data {
    use super::*;

    #[test]
    fn the_sign_in_and_the_plays_are_kept_where_versions_up_to_0_4_2_keep_them() {
        assert_eq!(DATA_NAME, "cosmic-applet-mare");
    }

    #[cfg(feature = "panel-applet")]
    #[test]
    fn the_applets_settings_are_kept_where_versions_up_to_0_4_2_keep_them() {
        assert_eq!(SETTINGS_ID, "io.github.cosmic-applet-mare");
    }

    #[cfg(not(feature = "panel-applet"))]
    #[test]
    fn the_windows_settings_are_its_own() {
        assert_eq!(SETTINGS_ID, "io.github.mare-player");
    }

    #[test]
    fn what_users_are_told_of_their_data_names_where_it_is() {
        let security = file("SECURITY.md");
        for told in [
            format!("(service `{DATA_NAME}`)"),
            format!("`~/.cache/{DATA_NAME}/cache.db`"),
            format!("`secret-tool clear service {DATA_NAME}`"),
            format!("`rm -r ~/.cache/{DATA_NAME}`"),
        ] {
            assert!(security.contains(&told), "SECURITY.md does not say {told}");
        }
    }
}

mod applet {
    use super::*;

    /// The applet's binary, Cargo package and distribution package.
    const NAME: &str = "cosmic-ext-applet-mare";
    /// The applet's id: what the panel and the desktop know it by.
    const ID: &str = "io.github.glima.CosmicExtAppletMare";

    /// Fails unless `path` has `line` as one of its lines, surrounding
    /// space aside.
    fn has_line(path: &str, line: &str) {
        assert!(file(path).lines().any(|l| l.trim() == line), "{path} has no line `{line}`");
    }

    #[cfg(feature = "panel-applet")]
    #[test]
    fn the_running_applet_has_the_id_its_desktop_entry_is_installed_under() {
        use cosmic::Application;
        assert_eq!(cosmic_ext_applet_mare::app::AppModel::APP_ID, ID);
    }

    #[test]
    fn the_cargo_package_is_the_applet() {
        assert_eq!(env!("CARGO_PKG_NAME"), NAME);
    }

    #[test]
    fn the_desktop_entry_and_the_metadata_name_the_applet() {
        has_line("resources/app.desktop", &format!("Exec={NAME}"));
        has_line("resources/app.desktop", &format!("Icon={ID}"));
        has_line("resources/app.metainfo.xml", &format!("<id>{ID}</id>"));
        has_line("resources/app.metainfo.xml", &format!("<launchable type=\"desktop-id\">{ID}.desktop</launchable>"));
        has_line("resources/app.metainfo.xml", &format!("<binary>{NAME}</binary>"));
    }

    #[test]
    fn the_entry_for_tidal_links_is_one_of_its_own_and_installed_where_it_is_looked_for() {
        use cosmic_ext_applet_mare::tidal::login_uri::HANDLER_ENTRY;
        // A Flatpak exports the entries named for its application, and no
        // other: `<id>.desktop` and `<id>.<more>.desktop`.
        assert_eq!(HANDLER_ENTRY, format!("{ID}.open.desktop"));
        has_line("resources/app-open.desktop", &format!("Exec={NAME} %u"));
        has_line("resources/app-open.desktop", "MimeType=x-scheme-handler/tidal;");
        has_line("resources/app-open.desktop", "NoDisplay=true");
        // The panel starts the applet with the words of its entry as they
        // stand: its own entry names no link, and the links are not its.
        assert!(!file("resources/app.desktop").contains("MimeType="));
        // `just install`, the tarball of a release and the COPR package;
        // the .deb and the .rpm are with the others.
        has_line("justfile", "open-desktop-dst := base-dir / 'share' / 'applications' / appid + '.open.desktop'");
        has_line(".github/workflows/release.yml", "cp \"$META/app-open.desktop\" \"$DIR/${{ env.APP_ID }}.open.desktop\"");
        has_line("packaging/rpm/mare-player.spec.in", "%{_datadir}/applications/%{appid}.open.desktop");
    }

    #[test]
    fn every_way_of_installing_it_uses_the_same_name_and_id() {
        // `just install`.
        has_line("justfile", &format!("name := '{NAME}'"));
        has_line("justfile", &format!("appid := '{ID}'"));
        // The .deb and the .rpm of a release.
        let cargo = file("Cargo.toml");
        for kind in ["[package.metadata.deb]", "[package.metadata.generate-rpm]"] {
            let section = cargo.split_once(kind).map(|(_, rest)| rest).unwrap_or_else(|| panic!("no {kind}"));
            assert!(section.trim_start().starts_with(&format!("name = \"{NAME}\"")), "{kind} is not named {NAME}");
        }
        for path in [
            format!("usr/share/applications/{ID}.desktop"),
            format!("usr/share/applications/{ID}.open.desktop"),
            format!("usr/share/metainfo/{ID}.metainfo.xml"),
            format!("usr/share/icons/hicolor/scalable/apps/{ID}.svg"),
        ] {
            // Four times: the applet's and the window's, as a .deb and as an .rpm.
            assert_eq!(cargo.matches(&path).count(), 4, "{path}");
        }
        // The tarball of a release.
        has_line(".github/workflows/release.yml", &format!("APP_ID: {ID}"));
        has_line(".github/workflows/release.yml", &format!("binary: {NAME}"));
        has_line(".github/workflows/release.yml", &format!("pkg_name: {NAME}"));
        // The COPR package.
        has_line("packaging/rpm/mare-player.spec.in", &format!("%global appid {ID}"));
        has_line("packaging/rpm/mare-player.spec.in", &format!("Name:           {NAME}"));
    }

    #[test]
    fn its_packages_take_the_place_of_the_package_versions_up_to_0_4_2_are() {
        let cargo = file("Cargo.toml");
        assert!(cargo.contains("conflicts = \"cosmic-applet-mare\"\nreplaces = \"cosmic-applet-mare\"\n"), "the .deb");
        assert!(cargo.contains("[package.metadata.generate-rpm.obsoletes]\ncosmic-applet-mare = \"< 0.4.3\"\n"), "the .rpm");
        has_line("packaging/rpm/mare-player.spec.in", "Obsoletes:      cosmic-applet-mare < 0.4.3");
        has_line("packaging/rpm/mare-player.spec.in", "Provides:       cosmic-applet-mare = %{version}-%{release}");
    }

    #[test]
    fn the_windows_packages_are_not_installed_beside_that_package() {
        let cargo = file("Cargo.toml");
        for (kind, conflicts) in [
            ("[package.metadata.deb.variants.standalone]", "conflicts = \"cosmic-applet-mare\""),
            ("[package.metadata.generate-rpm.variants.standalone]", "conflicts = { cosmic-applet-mare = \"*\" }"),
        ] {
            let section = cargo.split_once(kind).map(|(_, rest)| rest).unwrap_or_else(|| panic!("no {kind}"));
            // As far as the next section: one's assets are indented.
            let section = section.split_once("\n[").map_or(section, |(section, _)| section);
            assert!(section.lines().any(|l| l == conflicts), "{kind} has no line `{conflicts}`");
        }
        has_line("packaging/rpm/mare-player.spec.in", "Conflicts:      cosmic-applet-mare");
    }
}
