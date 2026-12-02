// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The book's configuration reference, generated from the JSON Schema of the
//! configuration tree (#2057): every key with its type, its default from the
//! types' `Default`, its `FERROFED__` environment variable and its doc
//! comment.
//!
//! `the_book_holds_the_current_configuration_reference` fails when the
//! committed page differs from what the types render;
//! `write_the_configuration_reference` (ignored, run with `cargo nextest run
//! -p ferrofed-server --test it --run-ignored only config_reference`) writes
//! the page again. No specification governs the page: our own design.

use std::error::Error;
#[cfg(all(feature = "binding-ihe", feature = "binding-nl"))]
use std::path::PathBuf;

mod model;
mod render;

type TestResult = Result<(), Box<dyn Error>>;

// NOTE: no specification governs this: our own design; the page documents
// the shipped build with both bindings, the only build held to it.
/// The page, relative to the workspace root.
#[cfg(all(feature = "binding-ihe", feature = "binding-nl"))]
const PAGE: &str = "website/book/src/reference/configuration.md";

/// Returns the page's path.
#[cfg(all(feature = "binding-ihe", feature = "binding-nl"))]
fn page_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(PAGE)
}

/// The JSON Schema of the configuration tree.
fn schema() -> schemars::Schema {
    schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<ferrofed_server::config::Config>()
}

/// The sections of the configuration tree.
fn sections() -> Result<Vec<model::Section>, Box<dyn Error>> {
    Ok(model::sections(
        schema().as_value(),
        ferrofed_server::config::PREFIX,
    )?)
}

/// Returns the page the configuration types render.
#[cfg(all(feature = "binding-ihe", feature = "binding-nl"))]
fn render() -> Result<String, Box<dyn Error>> {
    Ok(render::page(&sections()?)?)
}

#[cfg(all(feature = "binding-ihe", feature = "binding-nl"))]
#[test]
fn the_book_holds_the_current_configuration_reference() -> TestResult {
    let committed = std::fs::read_to_string(page_path())?;
    if committed != render()? {
        return Err(format!(
            "{PAGE} is out of date: run `cargo nextest run -p ferrofed-server --test it \
             --run-ignored only config_reference` and commit the page"
        )
        .into());
    }
    Ok(())
}

#[cfg(all(feature = "binding-ihe", feature = "binding-nl"))]
#[test]
#[ignore = "writes the book page; run on purpose after changing the configuration"]
fn write_the_configuration_reference() -> TestResult {
    std::fs::write(page_path(), render()?)?;
    Ok(())
}

#[test]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test asserts, and returns its setup errors"
)]
fn every_section_of_the_configuration_is_in_the_reference() -> TestResult {
    let sections = sections()?;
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
        .ok_or("server.listen is no key")?;
    assert_eq!(listen.env, "FERROFED__SERVER__LISTEN");
    assert!(listen.default.is_some(), "server.listen has a default");
    Ok(())
}
