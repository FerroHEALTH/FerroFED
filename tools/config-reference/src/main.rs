// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Generates the book's configuration reference from the JSON Schema of
//! FerroFED's configuration tree (#2057): every key with its type, its
//! default from the types' `Default`, its `FERROFED__` environment variable
//! and its doc comment. `--check` writes nothing and fails when the
//! committed page differs from what the types generate. No specification
//! governs the page: our own design.
//!
//! # Examples
//!
//! ```text
//! cargo run -p config-reference
//! cargo run -p config-reference -- --check
//! ```

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "build-time tool, never shipped in the gateway: the console is its \
              user interface, and a drifted page must say so"
)]

mod model;
mod render;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The reference page, relative to the workspace root.
const PAGE: &str = "website/book/src/reference/configuration.md";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = match args.as_slice() {
        [] => false,
        [flag] if flag == "--check" => true,
        _ => {
            eprintln!("usage: config-reference [--check]");
            return ExitCode::from(2);
        }
    };
    match run(&root(), check) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("config-reference: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The workspace root, two levels above this tool's manifest.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The JSON Schema of the configuration tree.
fn schema() -> schemars::Schema {
    schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<ferrofed_server::config::Config>()
}

/// The page the configuration types generate.
///
/// # Errors
/// A message when the schema cannot be read.
fn generate() -> Result<String, String> {
    let sections = model::sections(schema().as_value(), ferrofed_server::config::PREFIX)?;
    render::page(&sections).map_err(|e| format!("the page cannot be written: {e}"))
}

/// Writes the page under `root`, or with `check` compares it; returns
/// whether the committed page matches.
///
/// # Errors
/// A message when the schema cannot be read or the page cannot be read or
/// written.
fn run(root: &Path, check: bool) -> Result<bool, String> {
    let text = generate()?;
    let file = root.join(PAGE);
    if check {
        let committed = std::fs::read_to_string(&file).map_err(|e| format!("{PAGE}: {e}"))?;
        if committed != text {
            eprintln!(
                "config-reference: {PAGE} differs from what the configuration types \
                 generate; run `cargo run -p config-reference` and commit the result"
            );
            return Ok(false);
        }
        return Ok(true);
    }
    std::fs::write(&file, text).map_err(|e| format!("{PAGE}: {e}"))?;
    println!("  wrote {PAGE}");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_holds_the_current_configuration_reference() {
        let committed = std::fs::read_to_string(root().join(PAGE)).expect("the page is committed");
        assert!(
            committed == generate().expect("the schema reads"),
            "{PAGE} differs from what the configuration types generate; run \
             `cargo run -p config-reference` and commit the result"
        );
    }

    #[test]
    fn every_section_of_the_configuration_is_in_the_reference() {
        let sections = model::sections(schema().as_value(), ferrofed_server::config::PREFIX)
            .expect("the schema reads");
        let paths: Vec<&str> = sections.iter().map(|s| s.path.as_str()).collect();
        for path in [
            "",
            "server",
            "federation",
            "store",
            "audit",
            "access_log",
            "config",
        ] {
            assert!(paths.contains(&path), "{path} is missing from {paths:?}");
        }
        let listen = sections
            .iter()
            .filter(|s| s.path == "server")
            .flat_map(|s| &s.keys)
            .find(|k| k.name == "listen")
            .expect("server.listen is a key");
        assert_eq!(listen.env, "FERROFED__SERVER__LISTEN");
        assert!(listen.default.is_some(), "server.listen has a default");
    }
}
