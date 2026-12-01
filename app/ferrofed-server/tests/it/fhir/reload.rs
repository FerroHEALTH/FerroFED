// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A reload of a gateway that serves the face: a reload never applies
//! `[fhir]`, so one that leaves the table as it was keeps the running face
//! and reads none of its files, and one that changes it checks the new
//! table as a start would. No specification governs reloading: our own
//! design.

use std::path::Path;
use std::sync::Arc;

use ferrofed_server::config::Config;
use ferrofed_server::reload::{ReloadError, Reloader};
use ferrofed_server::state::AppState;
use ferrofed_testkit::eps;

use crate::facade::{EHR_A, EHR_B};

use super::{TestResult, UNREACHED_SUPPLIER, text_registered};

/// The addresses of the two members, where nothing listens.
const UNREACHED: (&str, &str) = ("http://127.0.0.1:9/a", "http://127.0.0.1:9/b");

/// Writes the configuration file of a gateway over two unreached members,
/// serving the face from `template`, into `dir`, and returns its path.
fn write_config(
    dir: &Path,
    template: &Path,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let text = text_registered(
        dir,
        (UNREACHED.0, UNREACHED.1, UNREACHED_SUPPLIER),
        &[("node-a", EHR_A), ("node-b", EHR_B)],
        "",
        ("", ""),
    )?;
    let fixture = toml::Value::String(eps::opt().display().to_string()).to_string();
    let copy = toml::Value::String(template.display().to_string()).to_string();
    assert!(
        text.contains(&fixture),
        "the face names the fixture template"
    );
    let config = dir.join("ferrofed.toml");
    std::fs::write(
        &config,
        crate::support::signed(&text.replace(&fixture, &copy)),
    )?;
    Ok(config)
}

/// Starts a gateway from the configuration file `config`, with the reloader
/// its `SIGHUP` handler would call.
fn start(config: &Path) -> Result<Reloader, Box<dyn std::error::Error>> {
    let settings =
        Config::resolve_loaded(&Config::load(&crate::support::file_sources(config))?, None)?;
    assert!(settings.fhir.is_some(), "the gateway serves the face");
    let state = Arc::new(AppState::build(&settings)?);
    Ok(Reloader::new(Some(config.to_path_buf()), settings, state))
}

#[test]
fn a_reload_keeps_the_running_face_when_its_template_is_gone() -> TestResult {
    let dir = tempfile::tempdir()?;
    let template = dir.path().join("face.opt");
    std::fs::copy(eps::opt(), &template)?;
    let config = write_config(dir.path(), &template)?;
    let reloader = start(&config)?;
    std::fs::remove_file(&template)?;

    let applied = reloader.reload()?;

    assert!(applied.needs_restart.is_empty(), "{applied:?}");
    assert_eq!(2, applied.members);
    Ok(())
}

#[test]
fn a_reload_that_changes_the_face_checks_it_as_a_start_would() -> TestResult {
    let dir = tempfile::tempdir()?;
    let template = dir.path().join("face.opt");
    std::fs::copy(eps::opt(), &template)?;
    let config = write_config(dir.path(), &template)?;
    let reloader = start(&config)?;
    write_config(dir.path(), &dir.path().join("gone.opt"))?;

    let refused = reloader.reload().err().ok_or("the reload is refused")?;

    assert!(matches!(refused, ReloadError::Config(_)), "{refused:?}");
    assert!(
        crate::support::chain(&refused).contains("gone.opt"),
        "{}",
        crate::support::chain(&refused)
    );
    Ok(())
}
