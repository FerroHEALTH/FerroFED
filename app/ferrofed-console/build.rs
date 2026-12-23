// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1
//! Emits what Help's About states of this build (`src/about.rs`): its commit,
//! its date, the changes its changelog lists for the release and the versions of the
//! components it is built on, read from the repository's committed lockfiles.
//!
//! A component this script cannot find stops the build: the generated source
//! carries a `compile_error!` naming what went wrong, so About never states a
//! version with no source.

use std::fs;
use std::path::{Path, PathBuf};

/// Reads the build's facts and writes the constant `src/about.rs` includes.
#[expect(
    clippy::disallowed_methods,
    reason = "a build script reads what Cargo sets in its environment"
)]
fn main() {
    let Some(out_dir) = std::env::var_os("OUT_DIR") else {
        println!("cargo::warning=OUT_DIR is unset, so About cannot be written");
        return;
    };
    let about = match workspace_root().and_then(|root| about(&root)) {
        Ok(about) => about,
        Err(reason) => format!(
            "compile_error!({reason:?});\n\
             /// The build this script could not read.\n\
             const ABOUT: About = About {{ commit: \"\", built: \"\", notes: &[], components: &[] }};\n"
        ),
    };
    let path = Path::new(&out_dir).join("about.rs");
    if let Err(error) = fs::write(&path, about) {
        println!("cargo::warning=cannot write {}: {error}", path.display());
    }
}

/// The components Help's About names, each with the file that pins it.
const COMPONENTS: [(&str, &str); 4] = [
    ("laravel-rust", "Cargo.lock"),
    ("ferrohealth-session", "Cargo.lock"),
    ("@ferrohealth/ui", "app/ferrofed-console/package.json"),
    ("react", "app/ferrofed-console/package.json"),
];
/// What Help's About states of this build: the commit, the build date and
/// the versions of the components the console is built on.
///
/// The commit is `FERROFED_GIT_SHA`, else the `GITHUB_SHA` of the release
/// runner, and the build date is `SOURCE_DATE_EPOCH` (the reproducible-builds
/// convention, <https://reproducible-builds.org/specs/source-date-epoch/>).
/// A build that names neither states none; a component this script cannot
/// find stops the build.
#[expect(
    clippy::disallowed_methods,
    reason = "a build script reads what Cargo sets in its environment"
)]
fn about(root: &Path) -> Result<String, String> {
    for name in ["FERROFED_GIT_SHA", "GITHUB_SHA", "SOURCE_DATE_EPOCH"] {
        println!("cargo::rerun-if-env-changed={name}");
    }
    let commit = std::env::var("FERROFED_GIT_SHA")
        .or_else(|_unset| std::env::var("GITHUB_SHA"))
        .unwrap_or_default();
    let built = match std::env::var("SOURCE_DATE_EPOCH") {
        Ok(epoch) => date_of(epoch.trim())?,
        Err(_unset) => String::new(),
    };
    let release = std::env::var("CARGO_PKG_VERSION")
        .map_err(|error| format!("cargo sets CARGO_PKG_VERSION: {error}"))?;
    let mut notes = String::new();
    for change in changes(&read(root, "CHANGELOG.md")?, &release) {
        line(&mut notes, &format!("        {change:?},"));
    }
    let mut components = String::new();
    for (name, file) in COMPONENTS {
        let version = if file.ends_with("Cargo.lock") {
            locked(&read(root, file)?, name)
        } else {
            pinned(&read(root, file)?, name)
        }
        .ok_or_else(|| format!("{file} pins no version of {name}"))?;
        line(
            &mut components,
            &format!("        Component {{ name: {name:?}, version: {version:?} }},"),
        );
    }
    Ok(format!(
        "/// What this build read of its commit, its date and its components.\n\
         const ABOUT: About = About {{\n\
         \x20   commit: {:?},\n\
         \x20   built: {built:?},\n\
         \x20   notes: &[\n{notes}    ],\n\
         \x20   components: &[\n{components}    ],\n\
         }};\n",
        commit.trim()
    ))
}

/// The changes the changelog lists for `release`, each as the first sentence
/// of its entry, or none when the changelog has no such heading yet.
fn changes(changelog: &str, release: &str) -> Vec<String> {
    let heading = format!("## [{release}]");
    let section = changelog
        .lines()
        .skip_while(|line| !line.starts_with(&heading))
        .skip(1)
        .take_while(|line| !line.starts_with("## "));
    let mut entries: Vec<String> = Vec::new();
    // Whether the lines read belong to the entry above them, which a nested
    // list, a heading and an empty line end.
    let mut open = false;
    for line in section {
        if let Some(entry) = line.strip_prefix("- ") {
            entries.push(entry.trim().to_owned());
            open = true;
        } else if let Some(rest) = line
            .strip_prefix("  ")
            .filter(|rest| open && !rest.trim_start().starts_with("- "))
            && let Some(entry) = entries.last_mut()
        {
            entry.push(' ');
            entry.push_str(rest.trim());
        } else {
            open = false;
        }
    }
    entries.iter().map(|entry| first_sentence(entry)).collect()
}

/// The text of `entry` up to its first full stop before a capital or a code
/// span, or all of it.
fn first_sentence(entry: &str) -> String {
    let end = entry.match_indices(". ").find_map(|(at, stop)| {
        let after = at.checked_add(stop.len())?;
        entry
            .get(after..)?
            .starts_with(|next: char| next.is_uppercase() || next == '`')
            .then_some(at)
    });
    match end.and_then(|at| entry.get(..=at)) {
        Some(sentence) => sentence.to_owned(),
        None => entry.to_owned(),
    }
}

/// The version `Cargo.lock` records for the package `name`.
fn locked(lock: &str, name: &str) -> Option<String> {
    let entry = format!("name = \"{name}\"\nversion = \"");
    let rest = lock.split(&entry).nth(1)?;
    rest.split('"').next().map(str::to_owned)
}

/// The version `package.json` pins for the dependency `name`.
#[expect(
    clippy::disallowed_types,
    reason = "the build script reads the committed package manifest by path"
)]
fn pinned(manifest: &str, name: &str) -> Option<String> {
    let manifest: serde_json::Value = serde_json::from_str(manifest).ok()?;
    ["dependencies", "devDependencies"]
        .iter()
        .find_map(|table| manifest.get(table)?.get(name)?.as_str())
        .map(str::to_owned)
}

/// The UTC date, as `YYYY-MM-DD`, of a count of seconds since the epoch.
///
/// The civil date of a day count follows Howard Hinnant's `civil_from_days`
/// (<https://howardhinnant.github.io/date_algorithms.html#civil_from_days>).
#[expect(
    clippy::integer_division,
    reason = "the civil calendar counts whole days, months and years"
)]
fn date_of(epoch: &str) -> Result<String, String> {
    let seconds: i64 = epoch
        .parse()
        .map_err(|error| format!("SOURCE_DATE_EPOCH is no count of seconds: {error}"))?;
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}

/// The workspace root, two levels above this crate.
#[expect(
    clippy::disallowed_methods,
    reason = "a build script reads what Cargo sets in its environment"
)]
fn workspace_root() -> Result<PathBuf, String> {
    let manifest = std::env::var("CARGO_MANIFEST_DIR")
        .map_err(|error| format!("cargo sets CARGO_MANIFEST_DIR: {error}"))?;
    Path::new(&manifest)
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("{manifest} does not sit two levels below the workspace root"))
}

/// Reads a committed file, and watches it for the next build.
fn read(root: &Path, relative: &str) -> Result<String, String> {
    let path = root.join(relative);
    println!("cargo:rerun-if-changed={}", path.display());
    fs::read_to_string(&path).map_err(|error| {
        format!(
            "About states facts from {relative}, which did not read: {error}. \
             The build stops rather than stating a version with no source."
        )
    })
}

/// Appends one line to the constant being written.
fn line(out: &mut String, text: &str) {
    out.push_str(text);
    out.push('\n');
}
