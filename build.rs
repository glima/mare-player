// SPDX-License-Identifier: GPL-3.0-only

//! Writes down which tests there are, for the documentation to show.
//!
//! The tests are named for what they hold to be so
//! (`a_stream_past_its_hour_is_reminted`), usually inside a module that says
//! what they are about (`mod display_name`). Read in that order, the names
//! are an account of what the code is held to. This finds every test under
//! `src/` (the unit tests, beside the code) and `tests/` (the integration
//! tests), by its `#[test]` or `#[tokio::test]`, and writes two pieces of
//! Markdown to `OUT_DIR`, which `src/lib.rs` and `src/guide/testing.rs`
//! take into their docs:
//!
//! - `test_summary.md`: how many tests there are, as a sentence;
//! - `test_inventory.md`: how many each module or test file has, and each
//!   one's tests by name, in their groups.
//!
//! Nothing is run to find them. The sources are read as text, laid out as
//! `cargo fmt` leaves them, which is what `just check` holds them to: a
//! module's closing brace is on a line of its own, indented as its opening.
//! A test written some other way than an attribute over an `fn` is not
//! found, and a test that only one of the two builds compiles is counted
//! all the same.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// One test: what it is called, the modules it is inside within its file,
/// and whether it only runs when asked for.
struct Test {
    /// The test function's name.
    name: String,
    /// The modules the test is inside within its file, outermost first.
    group: Vec<String>,
    /// Whether it carries `#[ignore]`.
    ignored: bool,
}

/// Every `.rs` file under `directory`, however deep, in order.
fn sources(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::path);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            found.extend(sources(&path)?);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    Ok(found)
}

/// The name a line gives the module it opens (`mod lyrics {`), if it opens
/// one.
fn module_opened(line: &str) -> Option<&str> {
    let rest = line.strip_suffix('{')?.trim_end();
    let rest = rest.strip_prefix("pub(crate) ").or_else(|| rest.strip_prefix("pub ")).unwrap_or(rest);
    let name = rest.strip_prefix("mod ")?;
    name.chars().all(|c| c.is_alphanumeric() || c == '_').then_some(name)
}

/// The name of the function a line declares, if it declares one.
fn function_declared(line: &str) -> Option<String> {
    let rest = line.strip_prefix("pub(crate) ").or_else(|| line.strip_prefix("pub ")).unwrap_or(line);
    let rest = rest.strip_prefix("async ").unwrap_or(rest);
    let name: String = rest.strip_prefix("fn ")?.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    (!name.is_empty()).then_some(name)
}

/// The tests in `text`, a source file: each `fn` under a `#[test]` or a
/// `#[tokio::test]`, with whatever other attributes and comments stand
/// between the two, and the modules it is inside.
fn tests_in(text: &str) -> Vec<Test> {
    let mut found = Vec::new();
    // The modules open at this line, each with how far it is indented.
    let mut inside: Vec<(usize, String)> = Vec::new();
    // Whether a test attribute was read and its `fn` not yet, and whether an
    // `#[ignore]` was among its attributes.
    let mut awaited: Option<bool> = None;
    for raw in text.lines() {
        let line = raw.trim();
        let indent = raw.len() - raw.trim_start().len();
        if let Some(name) = module_opened(line) {
            inside.push((indent, name.to_string()));
            awaited = None;
        } else if line == "}" && inside.last().is_some_and(|(opened_at, _)| *opened_at == indent) {
            inside.pop();
        } else if line == "#[test]" || line.starts_with("#[tokio::test") {
            awaited = Some(false);
        } else if let Some(ignored) = awaited {
            if line.starts_with("#[ignore") {
                awaited = Some(true);
            } else if let Some(name) = function_declared(line) {
                let group = inside.iter().map(|(_, module)| module.clone()).collect();
                found.push(Test { name, group, ignored });
                awaited = None;
            } else if !line.starts_with("#[") && !line.starts_with("//") {
                awaited = None;
            }
        }
    }
    found
}

/// The module the source file at `path`, under `src`, is: `tidal::client`
/// for `src/tidal/client.rs`, `tidal` for `src/tidal/mod.rs`.
fn module_of(path: &Path, src: &Path) -> String {
    let within = path.strip_prefix(src).unwrap_or(path).with_extension("");
    let mut parts: Vec<String> = within.iter().map(|part| part.to_string_lossy().into_owned()).collect();
    if parts.last().is_some_and(|last| last == "mod" || last == "lib") {
        parts.pop();
    }
    parts.join("::")
}

/// A name with its underscores as spaces, and its first letter a capital.
fn sentence(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words,
    }
}

/// What a test's group is called in the list. A file's outermost test
/// module (`tests`, `resolution_tests`) says nothing of what is tested, so
/// it is left out where there is a module inside it that does.
fn group_label(group: &[String]) -> String {
    let named: Vec<&str> = match group.split_first() {
        Some((outer, inner)) if !inner.is_empty() && outer.ends_with("tests") => inner.iter().map(String::as_str).collect(),
        _ => group.iter().map(String::as_str).collect(),
    };
    match named.as_slice() {
        [only] if *only == "tests" => String::new(),
        _ => sentence(&named.join(", ")),
    }
}

/// The tests of one module or file, as a list: one item to a group, in the
/// order the groups come in the source.
fn listed(tests: &[Test]) -> String {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for test in tests {
        let label = group_label(&test.group);
        let mark = if test.ignored { " *(only when asked for)*" } else { "" };
        let said = format!("{}{mark}", sentence(&test.name));
        match groups.iter_mut().find(|(known, _)| *known == label) {
            Some((_, names)) => names.push(said),
            None => groups.push((label, vec![said])),
        }
    }
    let mut list = String::new();
    for (label, names) in groups {
        // Writing to a `String` can't fail.
        let _ = if label.is_empty() {
            writeln!(list, "- {}", names.join(" · "))
        } else {
            writeln!(list, "- **{label}:** {}", names.join(" · "))
        };
    }
    list
}

/// The tests found in the `.rs` files under `directory`, by what `named`
/// calls each file. Files without tests are left out.
fn tests_under(directory: &Path, named: impl Fn(&Path) -> String) -> io::Result<BTreeMap<String, Vec<Test>>> {
    let mut by_name: BTreeMap<String, Vec<Test>> = BTreeMap::new();
    if !directory.is_dir() {
        return Ok(by_name);
    }
    for path in sources(directory)? {
        let tests = tests_in(&fs::read_to_string(&path)?);
        if !tests.is_empty() {
            by_name.entry(named(&path)).or_default().extend(tests);
        }
    }
    Ok(by_name)
}

fn main() -> io::Result<()> {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let src = root.join("src");
    let integration = root.join("tests");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default());
    // `tests/` is read but deliberately not watched. Cargo rebuilds the
    // library whenever this script runs again, so watching it would turn
    // every edit to an integration test from a 2 s rebuild into a 23 s one
    // (measured). The list of them is refreshed by the next change under
    // `src/`, and by every build from a fresh checkout, which is how the
    // published pages are built; only a local preview made straight after
    // editing nothing but `tests/` can lag.
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");

    let unit = tests_under(&src, |path| module_of(path, &src))?;
    let whole =
        tests_under(&integration, |path| format!("tests/{}", path.strip_prefix(&integration).unwrap_or(path).to_string_lossy()))?;

    let count = |tests: &BTreeMap<String, Vec<Test>>| tests.values().map(Vec::len).sum::<usize>();
    let ignored = unit.values().chain(whole.values()).flatten().filter(|test| test.ignored).count();
    let asked_for = if ignored == 0 { String::new() } else { format!(", {ignored} of which run only when asked for") };
    let summary = format!(
        "**{} tests**: {} beside the code, in {} modules, and {} in {} integration test files{asked_for}.",
        count(&unit) + count(&whole),
        count(&unit),
        unit.len(),
        count(&whole),
        whole.len(),
    );
    fs::write(out.join("test_summary.md"), &summary)?;

    // Writing to a `String` can't fail.
    let mut inventory = String::new();
    let _ = writeln!(inventory, "{summary}\n");
    let _ = writeln!(inventory, "| Where | Tests |\n|---|---:|");
    for (module, tests) in &unit {
        // Named as a module: some are called what a function in them is.
        let _ = writeln!(inventory, "| [`{module}`](mod@crate::{module}) | {} |", tests.len());
    }
    for (file, tests) in &whole {
        let _ = writeln!(inventory, "| `{file}` | {} |", tests.len());
    }
    for (name, tests) in unit.iter().chain(&whole) {
        let _ = writeln!(inventory, "\n### `{name}`\n\n{}", listed(tests));
    }
    fs::write(out.join("test_inventory.md"), inventory)
}
