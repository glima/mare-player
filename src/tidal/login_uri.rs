// SPDX-License-Identifier: GPL-3.0-only

//! Receiving the PKCE sign-in callback as a `tidal://` URI.
//!
//! TIDAL's registration for the client we authenticate as
//! ([`client_identity`](super::client_identity)) accepts two redirect URIs:
//! `https://tidal.com/android/login/auth`, which lands in the browser, and
//! `tidal://login/auth`, which the desktop hands straight to us. Every other
//! scheme tried against the authorize endpoint — `http://localhost:…`,
//! `http://127.0.0.1:…`, `com.aspiro.tidal://…` — answers with error 11102.
//!
//! So when Maré is registered as the handler for `x-scheme-handler/tidal`, the
//! browser delivers the authorization code to the app and signing in costs the
//! user nothing beyond logging in. When it isn't, we fall back to the https
//! redirect and the user copies the address of the page that fails to load.
//!
//! The browser launches `cosmic-ext-applet-mare <uri>`, a *second* process; the
//! code verifier lives in the one already running. That process therefore
//! forwards the URI over the session bus ([`forward_to_running_instance`]) and
//! exits, and the running app picks it up from the service below.

use std::path::{Path, PathBuf};

use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::config::UserDir;
use zbus::{connection::Builder, interface};

/// URI scheme TIDAL redirects to, and that we register as a handler for.
pub const CALLBACK_SCHEME: &str = "tidal";

/// The redirect URI to ask TIDAL for when we can receive it ourselves.
pub const CALLBACK_REDIRECT_URI: &str = "tidal://login/auth";

/// The redirect URI to fall back to: reaches the browser, not us.
pub const PASTE_REDIRECT_URI: &str = "https://tidal.com/android/login/auth";

/// The desktop entry that takes `tidal://` links for Maré, by its id: the
/// second of the two it installs, in both builds. The first is the
/// player's own, which the panel starts the applet by, with the words of
/// its `Exec` as they stand: it names no link to pass on.
pub const HANDLER_ENTRY: &str = "io.github.glima.CosmicExtAppletMare.open.desktop";

/// Bus name the running instance owns so a callback process can find it.
const BUS_NAME: &str = "io.github.glima.CosmicExtAppletMare.Login";
/// The object path the login callback is served at.
const OBJECT_PATH: &str = "/io/github/glima/CosmicExtAppletMare/Login";

/// Keeps the service's bus connection alive for the life of the process.
static CONNECTION: std::sync::OnceLock<zbus::Connection> = std::sync::OnceLock::new();

/// The D-Bus object a callback process talks to.
struct LoginCallback {
    /// Where a received callback URI is sent on to the app.
    uri_tx: mpsc::UnboundedSender<String>,
}

#[interface(name = "io.github.glima.CosmicExtAppletMare.Login")]
impl LoginCallback {
    /// Hand a `tidal://login/auth?code=…` URI to the running app.
    async fn complete(&self, uri: String) {
        debug!("received login callback URI over D-Bus");
        if self.uri_tx.send(uri).is_err() {
            warn!("login callback arrived but the app is no longer listening");
        }
    }
}

/// Start the service that receives sign-in callbacks.
///
/// Returns the receiving end of the URI channel. Failure is not fatal: the
/// login view keeps offering the paste fallback.
pub async fn start_login_uri_service() -> Result<mpsc::UnboundedReceiver<String>, String> {
    let (uri_tx, uri_rx) = mpsc::unbounded_channel();

    // zbus defers builder errors (bus address, name, object path) to build().
    // The name is the first player's to keep: one started beside it does
    // not take it over, and goes without (see `redirect_uri`).
    let connection = Builder::session()
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .name(BUS_NAME)
        .serve_at(OBJECT_PATH, LoginCallback { uri_tx })
        .build()
        .await
        .map_err(|e| format!("Failed to set up the login D-Bus service: {e}"))?;

    // The bus name is held for as long as the connection lives, and this
    // service is wanted for the life of the process.
    let _ = CONNECTION.set(connection);

    info!("Login callback service registered at {BUS_NAME} on session bus");
    Ok(uri_rx)
}

/// Hand `uri` to the already-running Maré and return.
///
/// Called from `main` when the browser launches us with the callback URI. The
/// exchange needs the PKCE code verifier held by the process that started the
/// login, so there is nothing useful this process can do alone.
pub async fn forward_to_running_instance(uri: &str) -> Result<(), String> {
    let connection = zbus::Connection::session().await.map_err(|e| format!("no session bus: {e}"))?;

    connection
        .call_method(Some(BUS_NAME), OBJECT_PATH, Some("io.github.glima.CosmicExtAppletMare.Login"), "Complete", &(uri))
        .await
        .map_err(|e| format!("no running Maré Player to hand the sign-in to: {e}"))?;

    Ok(())
}

/// Where a desktop keeps who opens what: its settings and its data
/// directories, each most preferred first, and the names it goes by.
struct Desktop {
    /// The directories `mimeapps.list` is looked for in.
    config: Vec<PathBuf>,
    /// The directories whose `applications` hold the desktop entries, and
    /// the lists of what each opens.
    data: Vec<PathBuf>,
    /// `XDG_CURRENT_DESKTOP`'s names, in lower case: a desktop's own
    /// `<name>-mimeapps.list` is read before the one for every desktop.
    names: Vec<String>,
    /// Whether the entries installed on the machine can be seen. Not from
    /// inside a Flatpak, which sees its own.
    sees_entries: bool,
}

impl Desktop {
    /// The desktop this process runs on, from its environment.
    ///
    /// In a Flatpak the user's directories are the desktop's, not the
    /// sandbox's ([`UserDir`]). Of those the sandbox has what its manifest
    /// asks for, which is `mimeapps.list`; the entries it sees are its own.
    fn this() -> Self {
        let listed = |name: &str, otherwise: &[&str]| {
            std::env::var_os(name)
                .map(|dirs| std::env::split_paths(&dirs).collect::<Vec<_>>())
                .filter(|dirs| !dirs.is_empty())
                .unwrap_or_else(|| otherwise.iter().map(PathBuf::from).collect())
        };
        let mut config: Vec<PathBuf> = UserDir::Config.on_the_desktop().into_iter().collect();
        config.extend(listed("XDG_CONFIG_DIRS", &["/etc/xdg"]));
        let mut data: Vec<PathBuf> = UserDir::Data.on_the_desktop().into_iter().collect();
        data.extend(listed("XDG_DATA_DIRS", &["/usr/local/share", "/usr/share"]));
        let names = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|v| v.split(':').filter(|name| !name.is_empty()).map(str::to_lowercase).collect())
            .unwrap_or_default();
        Self { config, data, names, sees_entries: std::env::var_os("FLATPAK_ID").is_none() }
    }

    /// The desktop entry that opens `mime` here, by its id, as the
    /// [MIME applications] specification has it found (and `xdg-mime query
    /// default` finds it): the first entry the `mimeapps.list` files name as
    /// the default, the settings' before the data directories', and failing
    /// that the first one a data directory lists as opening it.
    ///
    /// An entry that is not installed is passed over, where that can be told
    /// ([`sees_entries`](Self::sees_entries)): a default outlives the
    /// program it names.
    ///
    /// [MIME applications]: https://specifications.freedesktop.org/mime-apps-spec/latest/
    fn default_for(&self, mime: &str) -> Option<String> {
        let installed = |id: &str| !self.sees_entries || self.data.iter().any(|dir| dir.join("applications").join(id).is_file());
        let named = |file: PathBuf, section: &str| {
            let contents = std::fs::read_to_string(file).ok()?;
            entries_for(&contents, section, mime).into_iter().find(|id| installed(id)).map(str::to_string)
        };
        let lists = |dir: &Path| {
            self.names
                .iter()
                .map(|name| format!("{name}-mimeapps.list"))
                .chain(["mimeapps.list".to_string()])
                .map(|file| dir.join(file))
                .collect::<Vec<_>>()
        };
        let applications: Vec<PathBuf> = self.data.iter().map(|dir| dir.join("applications")).collect();
        let chosen = self
            .config
            .iter()
            .chain(&applications)
            .flat_map(|dir| lists(dir))
            .find_map(|file| named(file, "Default Applications"));
        chosen.or_else(|| {
            // What the entries themselves say they open, as
            // `update-desktop-database` gathers it, after the list that
            // came before `mimeapps.list`.
            applications.iter().find_map(|dir| {
                named(dir.join("defaults.list"), "Default Applications")
                    .or_else(|| named(dir.join("mimeinfo.cache"), "MIME Cache"))
            })
        })
    }
}

/// The desktop entries `contents` names for `mime` in `section`, in order.
/// `contents` is a file of the desktop entry kind: `[sections]` of
/// `key=first.desktop;second.desktop;` lines.
fn entries_for<'a>(contents: &'a str, section: &str, mime: &str) -> Vec<&'a str> {
    let mut within = false;
    for line in contents.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            within = name == section;
        } else if within
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == mime
        {
            return value.split(';').map(str::trim).filter(|id| !id.is_empty()).collect();
        }
    }
    Vec::new()
}

/// Whether this desktop will route `tidal://` URIs to Maré.
///
/// Read from the files the desktop keeps that in ([`Desktop::default_for`]),
/// which is what a browser goes by. Anything but Maré's own entry for the
/// links ([`HANDLER_ENTRY`]) counts as "no": none at all, or another
/// program's (another TIDAL player, say). The login view then asks for the
/// URL by hand rather than promising an automatic return.
pub fn handler_is_registered() -> bool {
    let handler = Desktop::this().default_for(&format!("x-scheme-handler/{CALLBACK_SCHEME}"));
    let ours = handler.as_deref() == Some(HANDLER_ENTRY);
    if !ours {
        // Worth saying out loud: this is the whole difference between signing
        // in with one click and copying a URL, and the cause is never visible
        // from inside the app.
        info!(
            handler = handler.as_deref().unwrap_or("(none)"),
            "tidal:// is not routed to Maré, so the sign-in will ask for the URL by hand; \
             claim it with: xdg-mime default {HANDLER_ENTRY} x-scheme-handler/tidal"
        );
    }
    ours
}

/// The redirect URI to ask TIDAL for, given how this desktop is set up.
///
/// The callback one only where a link would come to this process: the
/// desktop sends `tidal://` links to Maré, and this is the player that
/// receives them ([`start_login_uri_service`]). A second player, started
/// beside one that has the bus name, would wait for a link that goes to
/// the first.
pub fn redirect_uri() -> &'static str {
    if CONNECTION.get().is_some() && handler_is_registered() { CALLBACK_REDIRECT_URI } else { PASTE_REDIRECT_URI }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uris_are_the_two_tidal_accepts() {
        // Both are registered for our client id; every other redirect the
        // authorize endpoint has been tried with answers with error 11102.
        assert_eq!(CALLBACK_REDIRECT_URI, "tidal://login/auth");
        assert_eq!(PASTE_REDIRECT_URI, "https://tidal.com/android/login/auth");
    }

    #[test]
    fn callback_scheme_matches_the_callback_redirect() {
        assert!(CALLBACK_REDIRECT_URI.starts_with(&format!("{CALLBACK_SCHEME}://")));
    }

    const TIDAL: &str = "x-scheme-handler/tidal";
    const OTHER: &str = "another-player.desktop";

    /// A desktop of two settings directories and two data directories
    /// under `root`, the first of each the user's, with the entries
    /// `installed` in the system's data directory.
    fn desktop(root: &Path, installed: &[&str]) -> Desktop {
        let dir = |name: &str| root.join(name);
        for id in installed {
            write(&dir("usr-share").join("applications").join(id), "[Desktop Entry]\n");
        }
        Desktop {
            config: vec![dir("config"), dir("etc-xdg")],
            data: vec![dir("local-share"), dir("usr-share")],
            names: vec!["cosmic".to_string()],
            sees_entries: true,
        }
    }

    fn write(file: &Path, contents: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, contents).unwrap();
    }

    fn default_of(entry: &str) -> String {
        format!("[Default Applications]\ntext/html=browser.desktop\n{TIDAL}={entry}\n")
    }

    #[test]
    fn the_lines_of_a_section_name_the_entries_in_order() {
        let list = "# a comment\n[Added Associations]\nx-scheme-handler/tidal=added.desktop;\n\n[Default Applications]\n\
                    x-scheme-handler/tidalwave=wave.desktop\n x-scheme-handler/tidal = first.desktop; second.desktop;\n";
        assert_eq!(entries_for(list, "Default Applications", TIDAL), ["first.desktop", "second.desktop"]);
        assert_eq!(entries_for(list, "Added Associations", TIDAL), ["added.desktop"]);
        assert!(entries_for(list, "MIME Cache", TIDAL).is_empty());
        assert!(entries_for(list, "Default Applications", "x-scheme-handler/nostr").is_empty());
    }

    #[test]
    fn with_nothing_said_no_entry_opens_the_links() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(desktop(root.path(), &[HANDLER_ENTRY]).default_for(TIDAL), None);
    }

    #[test]
    fn the_default_the_user_chose_opens_the_links() {
        let root = tempfile::tempdir().unwrap();
        let desktop = desktop(root.path(), &[HANDLER_ENTRY, OTHER]);
        write(&root.path().join("config/mimeapps.list"), &default_of(HANDLER_ENTRY));
        // What the entries say of themselves comes after what was chosen.
        write(
            &root.path().join("usr-share/applications/mimeinfo.cache"),
            &format!("[MIME Cache]\n{TIDAL}={OTHER};{HANDLER_ENTRY};\n"),
        );
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
    }

    #[test]
    fn the_desktops_own_list_is_read_before_the_one_for_every_desktop() {
        let root = tempfile::tempdir().unwrap();
        let desktop = desktop(root.path(), &[HANDLER_ENTRY, OTHER]);
        write(&root.path().join("config/mimeapps.list"), &default_of(OTHER));
        write(&root.path().join("config/cosmic-mimeapps.list"), &default_of(HANDLER_ENTRY));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
    }

    #[test]
    fn the_settings_are_read_before_the_data_directories_and_the_users_before_the_systems() {
        let root = tempfile::tempdir().unwrap();
        let desktop = desktop(root.path(), &[HANDLER_ENTRY, OTHER]);
        write(&root.path().join("usr-share/applications/mimeapps.list"), &default_of(OTHER));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(OTHER));
        write(&root.path().join("local-share/applications/mimeapps.list"), &default_of(HANDLER_ENTRY));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
        write(&root.path().join("etc-xdg/mimeapps.list"), &default_of(OTHER));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(OTHER));
        write(&root.path().join("config/mimeapps.list"), &default_of(HANDLER_ENTRY));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
    }

    #[test]
    fn a_default_that_is_not_installed_is_passed_over() {
        let root = tempfile::tempdir().unwrap();
        let desktop = desktop(root.path(), &[HANDLER_ENTRY]);
        write(&root.path().join("config/mimeapps.list"), &default_of(&format!("{OTHER};{HANDLER_ENTRY}")));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
        // And so is the one a data directory lists first.
        std::fs::remove_file(root.path().join("config/mimeapps.list")).unwrap();
        write(
            &root.path().join("usr-share/applications/mimeinfo.cache"),
            &format!("[MIME Cache]\n{TIDAL}={OTHER};{HANDLER_ENTRY};\n"),
        );
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
    }

    #[test]
    fn with_no_default_the_first_entry_a_data_directory_lists_opens_the_links() {
        let root = tempfile::tempdir().unwrap();
        let desktop = desktop(root.path(), &[HANDLER_ENTRY, OTHER]);
        write(
            &root.path().join("usr-share/applications/mimeinfo.cache"),
            &format!("[MIME Cache]\n{TIDAL}={HANDLER_ENTRY};{OTHER};\n"),
        );
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
        // The user's data directory is before the system's.
        write(&root.path().join("local-share/applications/mimeinfo.cache"), &format!("[MIME Cache]\n{TIDAL}={OTHER};\n"));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(OTHER));
    }

    #[test]
    fn where_the_entries_cannot_be_seen_the_default_is_taken_at_its_word() {
        // In a Flatpak: the desktop's list is read, and names an entry
        // that is on the machine and not in the sandbox.
        let root = tempfile::tempdir().unwrap();
        let mut desktop = desktop(root.path(), &[HANDLER_ENTRY]);
        desktop.sees_entries = false;
        write(&root.path().join("usr-share/applications/mimeinfo.cache"), &format!("[MIME Cache]\n{TIDAL}={HANDLER_ENTRY};\n"));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(HANDLER_ENTRY));
        write(&root.path().join("config/mimeapps.list"), &default_of(OTHER));
        assert_eq!(desktop.default_for(TIDAL).as_deref(), Some(OTHER));
    }
}
