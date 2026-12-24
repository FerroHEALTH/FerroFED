// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The immunisation search on the FHIR face (MyHealth@EU `NCPeH` API
//! 10.0.0-ci, `CapabilityStatementMyHealthEu`; #2408): the `Immunization`s
//! of every vaccination history the gateway writes for the patient, each
//! named by an id of the face's with the face's `Patient` as its patient;
//! each parameter beside the patient selecting the immunisation it
//! describes; a history that cannot be written named in an outcome entry;
//! the read refused without a store; and no immunisation served without
//! `[fhir.vaccination]`.

use axum::body::Body;
use ferrofed_testkit::vaccination;
use http::{Request, StatusCode};
use serde_json::Value;

use super::vaccination::{gateway, holding, row, supplier};
use crate::facade::{NAMESPACE, PATIENT, PATIENT_TAIL, wire};
use crate::fhir::TestResult;
use crate::fhir::list::entries;
use crate::support::call;

/// `GET {fhir-base}/Immunization` for the test patient, with `extra`.
pub(in crate::fhir) fn search(extra: &str) -> Result<Request<Body>, http::Error> {
    Request::get(format!(
        "/fhir/Immunization?patient.identifier={}%7C{PATIENT}{extra}",
        NAMESPACE.replace(':', "%3A")
    ))
    .body(Body::empty())
}

/// The searchset `extra` answers over node A holding an attested history
/// whose version reads `attested`.
async fn searched(app: &axum::Router, extra: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let (status, text) = call(app.clone(), search(extra)?).await?;
    assert_eq!(StatusCode::OK, status, "{extra}: {text}");
    Ok(serde_json::from_str(&text)?)
}

#[tokio::test]
async fn each_immunisation_of_a_written_history_is_answered_and_selected_by_its_parameters()
-> TestResult {
    let attested = format!("[{}]", vaccination::attestation(false));
    let version = vaccination::original_version(super::vaccination::VERSION, Some(&attested));
    let (a, b) = (
        holding(&row(&attested)?, Some(&version)).await,
        holding("", None).await,
    );
    let dir = tempfile::tempdir()?;
    let pdq = supplier(Some("1970-01-01")).await;
    let (app, _terminology) = gateway(dir.path(), (&a, &b), &pdq).await?;
    let bundle = searched(&app, "").await?;
    let matches = entries(&bundle, "match");
    let first = matches
        .first()
        .ok_or(format!("an immunisation: {bundle}"))?;
    assert_eq!(first["resourceType"], "Immunization", "{first}");
    let id = first["id"].as_str().ok_or("an id")?.to_owned();
    assert_eq!(id.len(), 52, "an id of the face's: {id}");
    let patient = first
        .pointer("/patient/reference")
        .and_then(Value::as_str)
        .ok_or("a patient reference")?;
    assert!(patient.starts_with("Patient/"), "{patient}");
    assert!(
        entries(&bundle, "outcome").is_empty(),
        "nothing is unavailable: {bundle}"
    );
    let full_url = bundle["entry"][0]["fullUrl"].as_str().ok_or("a fullUrl")?;
    assert!(
        full_url.ends_with(&format!("/fhir/Immunization/{id}")),
        "{full_url}"
    );

    let status = first["status"].as_str().ok_or("a status")?;
    let coding = first
        .pointer("/vaccineCode/coding/0")
        .ok_or("a vaccine coding")?;
    let vaccine = format!(
        "{}%7C{}",
        coding["system"]
            .as_str()
            .ok_or("a system")?
            .replace(':', "%3A")
            .replace('/', "%2F"),
        coding["code"].as_str().ok_or("a code")?
    );
    for (extra, selected) in [
        (format!("&status={status}"), true),
        (String::from("&status=entered-in-error"), false),
        (format!("&vaccine-code={vaccine}"), true),
        (
            String::from("&vaccine-code=urn%3Aoid%3A2.999%7Cnone"),
            false,
        ),
        (format!("&_id={id}"), true),
        (String::from("&date=1900"), false),
    ] {
        let found = searched(&app, &extra).await?;
        let ids: Vec<&str> = entries(&found, "match")
            .into_iter()
            .filter_map(|immunization| immunization["id"].as_str())
            .collect();
        assert_eq!(ids.contains(&id.as_str()), selected, "{extra}: {found}");
    }
    let (_, metadata) = call(
        app.clone(),
        Request::get("/fhir/metadata").body(Body::empty())?,
    )
    .await?;
    let statement: Value = serde_json::from_str(&metadata)?;
    let immunization = statement["rest"][0]["resource"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|resource| resource["type"] == "Immunization")
        .ok_or("metadata lists Immunization")?;
    let declared: Vec<&str> = immunization["searchParam"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|parameter| parameter["name"].as_str())
        .collect();
    assert_eq!(
        declared,
        [
            "patient.identifier",
            "status",
            "date",
            "vaccine-code",
            "target-disease"
        ],
        "no [store], so no patient"
    );
    wire(&a).await?.assert_withholds(
        &[PATIENT, PATIENT_TAIL],
        "N33: no patient identifier reaches node A",
    );
    Ok(())
}

#[tokio::test]
async fn a_history_that_cannot_be_written_is_named_in_an_outcome_entry() -> TestResult {
    let (a, b) = (holding(&row("[]")?, None).await, holding("", None).await);
    let dir = tempfile::tempdir()?;
    let pdq = supplier(Some("1970-01-01")).await;
    let (app, _terminology) = gateway(dir.path(), (&a, &b), &pdq).await?;
    let bundle = searched(&app, "").await?;
    assert!(entries(&bundle, "match").is_empty(), "{bundle}");
    let outcomes = entries(&bundle, "outcome");
    assert!(
        outcomes.iter().any(|outcome| outcome
            .pointer("/issue/0/diagnostics")
            .and_then(Value::as_str)
            .is_some_and(|text| text.contains("vaccination history"))),
        "{bundle}"
    );
    Ok(())
}

#[tokio::test]
async fn a_malformed_search_or_a_read_without_a_store_is_refused() -> TestResult {
    let (a, b) = (holding("", None).await, holding("", None).await);
    let dir = tempfile::tempdir()?;
    let pdq = supplier(Some("1970-01-01")).await;
    let (app, _terminology) = gateway(dir.path(), (&a, &b), &pdq).await?;
    for extra in ["&date=2026-13", "&lot-number=1", "&status:not=completed"] {
        let (status, text) = call(app.clone(), search(extra)?).await?;
        assert_eq!(StatusCode::BAD_REQUEST, status, "{extra}: {text}");
    }
    let read = Request::get(format!("/fhir/Immunization/{}", "a".repeat(52))).body(Body::empty())?;
    let (status, text) = call(app, read).await?;
    assert_eq!(StatusCode::BAD_REQUEST, status, "no [store]: {text}");
    Ok(())
}

#[tokio::test]
async fn without_a_vaccination_table_no_immunisation_is_served() -> TestResult {
    use crate::fhir::list::{DOCUMENT_A, DOCUMENT_B, Members, fhir_document};
    let members = Members::start(fhir_document(DOCUMENT_A), fhir_document(DOCUMENT_B)).await?;
    let dir = tempfile::tempdir()?;
    let app = members.gateway(dir.path(), ("", ""))?;
    let (status, text) = call(app.clone(), search("")?).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    assert!(text.contains("not-supported"), "{text}");
    let (_, metadata) = call(app, Request::get("/fhir/metadata").body(Body::empty())?).await?;
    assert!(!metadata.contains("\"Immunization\""), "{metadata}");
    assert!(
        members.proxy_a.journal().is_empty() && members.proxy_b.journal().is_empty(),
        "no member is asked"
    );
    Ok(())
}
