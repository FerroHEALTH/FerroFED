// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A reload of a managed gateway that serves the face: the file's revision
//! is checked keeping the running face, so a template the face was compiled
//! from and that is gone since refuses no reload that leaves `[fhir]` as it
//! was. No specification governs this: our own design.

use ferrofed_testkit::eps;

use super::{Gateway, TestResult};
use crate::facade::{EHR_A, crossref};
use crate::fhir::{PUBLIC, UNREACHED_SUPPLIER, fhir_tables};

/// The synthetic key of the face's stable ids, as the face's tables write it.
const ID_KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";

#[test]
fn a_managed_reload_keeps_the_running_face_when_its_template_is_gone() -> TestResult {
    let dir = tempfile::tempdir()?;
    let template = dir.path().join("face.opt");
    std::fs::copy(eps::opt(), &template)?;
    let fixture = toml::Value::String(eps::opt().display().to_string()).to_string();
    let copy = toml::Value::String(template.display().to_string()).to_string();
    let key = dir.path().join("id_key");
    std::fs::write(&key, ID_KEY)?;
    let key = toml::Value::String(key.display().to_string()).to_string();
    let tables = fhir_tables(UNREACHED_SUPPLIER);
    assert!(
        tables.contains(&fixture),
        "the face names the fixture template"
    );
    let inline = format!("id_key = \"{ID_KEY}\"");
    assert!(tables.contains(&inline), "the face holds its key inline");
    // A revision holds no secret inline, so the key is read from a file.
    let tables = tables.replace(&inline, &format!("id_key_file = {key}"));
    let gateway = Gateway::configured(
        (
            &format!("\n[gateway]\npublic_url = \"{PUBLIC}\"\n"),
            &crate::support::injected(
                &(crossref(&[("node-a", EHR_A)]) + &tables.replace(&fixture, &copy)),
            ),
        ),
        None,
    )?;
    assert_eq!(1, gateway.members()?);
    std::fs::remove_file(&template)?;
    let text = std::fs::read_to_string(&gateway.config)?;
    let one = toml::Value::String(gateway.one().display().to_string()).to_string();
    let two = toml::Value::String(gateway.two().display().to_string()).to_string();
    std::fs::write(&gateway.config, text.replace(&one, &two))?;

    let applied = gateway.reloader.reload()?;

    assert!(applied.needs_restart.is_empty(), "{applied:?}");
    assert_eq!(2, gateway.members()?, "the registry change is applied");
    Ok(())
}
