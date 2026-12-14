// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The document list's entry for a member's composition of each written
//! category, held byte for byte to a golden copy (#2192), and the row a
//! member answers a written category's stored query with.
//!
//! A golden copy is the list's `DocumentReference` with the two values that
//! change on every call, the signed `Binary/{token}` URL and the list's own
//! `date`, replaced by their shapes. `FERROFED_GOLDEN_WRITE=1` writes the copies afresh. No
//! specification governs this: our own design.

use std::error::Error;
use std::path::PathBuf;

use axum::Router;
use http::StatusCode;
use serde_json::Value;

use crate::fhir::list::{entries, list};
use crate::support::call;

/// The directory the golden copies are kept in.
fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/it/fhir/receive/golden")
}

/// The columns a member answers a written category's stored query with:
/// the uid, the template id and what the list reads of the composition.
pub(super) const REPORT_COLUMNS: &str = r#"[{"name":"uid","path":"c/uid/value"},{"name":"template_id","path":"c/archetype_details/template_id/value"},{"name":"start_time","path":"c/context/start_time/value"},{"name":"end_time","path":"c/context/end_time/value"},{"name":"language","path":"c/language/code_string"},{"name":"territory","path":"c/territory/code_string"}]"#;

/// [`REPORT_COLUMNS`] with the version's attestations after them.
pub(super) const ATTESTED_COLUMNS: &str = r#"[{"name":"uid","path":"c/uid/value"},{"name":"template_id","path":"c/archetype_details/template_id/value"},{"name":"start_time","path":"c/context/start_time/value"},{"name":"end_time","path":"c/context/end_time/value"},{"name":"language","path":"c/language/code_string"},{"name":"territory","path":"c/territory/code_string"},{"name":"attestations","path":"v/attestations"}]"#;

/// The row a member answers a written category's stored query with for
/// `composition`, held under the version `uid` of `template`, with the
/// version's `attestations` when the query selects them: each value read
/// from the composition at the path its column names.
pub(super) fn report_row(
    composition: &str,
    uid: &str,
    template: &str,
    attestations: Option<&str>,
) -> Result<String, Box<dyn Error>> {
    let read: Value = serde_json::from_str(composition)?;
    let at = |pointer: &str| read.pointer(pointer).cloned().unwrap_or(Value::Null);
    let mut row = vec![
        Value::from(uid),
        Value::from(template),
        at("/context/start_time/value"),
        at("/context/end_time/value"),
        at("/language/code_string"),
        at("/territory/code_string"),
    ];
    if let Some(attestations) = attestations {
        row.push(serde_json::from_str(attestations)?);
    }
    Ok(Value::Array(row).to_string())
}

/// The one entry `app`'s document list names for the type `code`, its
/// signed URL and date replaced by their shapes.
pub(super) async fn listed(app: Router, code: &str) -> Result<Value, Box<dyn Error>> {
    let (status, text) = call(app, list(&format!("&type={code}"))?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let bundle: Value = serde_json::from_str(&text)?;
    let matches = entries(&bundle, "match");
    let [reference] = matches.as_slice() else {
        return Err(format!("one entry listed: {bundle}").into());
    };
    let mut reference = (*reference).clone();
    let url = reference
        .pointer_mut("/content/0/attachment/url")
        .ok_or("an attachment url")?;
    let signed = url.as_str().ok_or("a text url")?;
    if !signed.starts_with("Binary/") {
        return Err(format!("a signed Binary URL: {signed}").into());
    }
    *url = Value::from("Binary/{token}");
    let date = reference.get_mut("date").ok_or("a list date")?;
    *date = Value::from("{date}");
    let created = reference
        .pointer_mut("/content/0/attachment/creation")
        .ok_or("an attachment creation")?;
    *created = Value::from("{date}");
    Ok(reference)
}

/// Holds `entry` to the golden copy `name`, or writes it when
/// `FERROFED_GOLDEN_WRITE` is `1`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test-run switch is an environment variable of the test runner, which is no configuration"
)]
pub(super) fn golden(name: &str, entry: &Value) -> Result<(), Box<dyn Error>> {
    let path = directory().join(format!("{name}.json"));
    let written = format!("{}\n", serde_json::to_string_pretty(entry)?);
    if std::env::var("FERROFED_GOLDEN_WRITE").as_deref() == Ok("1") {
        std::fs::create_dir_all(directory())?;
        std::fs::write(&path, written)?;
        return Ok(());
    }
    let held = std::fs::read_to_string(&path)
        .map_err(|error| format!("{} cannot be read: {error}", path.display()))?;
    assert_eq!(
        held,
        written,
        "the list entry differs from {}",
        path.display()
    );
    Ok(())
}
