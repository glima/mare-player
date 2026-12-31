// SPDX-License-Identifier: GPL-3.0-only

//! Translations: the Fluent files under `i18n/`, embedded in the binary.
//!
//! Every language's `cosmic_ext_applet_mare.ftl` is compiled in
//! ([`Localizations`]). [`init`] is called once from `main` with the
//! languages the desktop asks for, and from then on the [`fl!`](crate::fl)
//! macro resolves a message id in the language selected, falling back to
//! English. `just i18n-check` holds every language to the
//! English keys, so the fallback is for a language Maré has no file for,
//! not for a missing string.

use std::sync::LazyLock;

use i18n_embed::{
    DefaultLocalizer, LanguageLoader, Localizer,
    fluent::{FluentLanguageLoader, fluent_language_loader},
    unic_langid::LanguageIdentifier,
};
use rust_embed::RustEmbed;

/// Applies the requested language(s) to requested translations from the `fl!()` macro.
pub fn init(requested_languages: &[LanguageIdentifier]) {
    if let Err(why) = localizer().select(requested_languages) {
        eprintln!("error while loading fluent localizations: {why}");
    }
}

/// The `Localizer` that selects languages for this crate's translations.
#[must_use]
pub fn localizer() -> Box<dyn Localizer> {
    Box::from(DefaultLocalizer::new(&*LANGUAGE_LOADER, &Localizations))
}

/// The `i18n/` directory, embedded at build time.
#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

/// The loaded translations that [`fl!`](crate::fl) reads. The fallback
/// language (English) is loaded on first use; [`init`] adds the requested ones.
pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader: FluentLanguageLoader = fluent_language_loader!();

    if let Err(why) = loader.load_fallback_language(&Localizations) {
        eprintln!("Error while loading fallback language: {why}");
    }

    loader
});

/// Request a localized string by ID from the i18n/ directory.
#[macro_export]
macro_rules! fl {
    ($message_id:literal) => {{
        i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id)
    }};

    ($message_id:literal, $($args:expr),*) => {{
        i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id, $($args), *)
    }};
}
