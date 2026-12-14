// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The MyHealth@EU national contact point API `MedicationRequest` search
//! parameters beside the patient (`myhealth.eu.fhir.ncp-api` 10.0.0-ci,
//! `CapabilityStatementMyHealthEu`; #2407): `authoredon`, `status`,
//! `identifier` and `medication`, each evaluated by the gateway on every
//! prescription it lists and selecting the one it describes, repetitions all
//! required, the total and the self link following the selection, a
//! malformed value refused with nothing sent, and `patient` refused without
//! a store.

use http::StatusCode;
use serde_json::Value;

use super::{AT_A, AT_B, Members, RX_A2, RX_B, entries, face_id, page, search, searchset};
use crate::fhir::TestResult;
use crate::support::call;

/// Node B's prescription of a `Medication` it names by reference.
const RX_B_REFERENCED: &str = r#"{"resourceType":"MedicationRequest","language":"en","text":{"status":"generated","div":"<div xmlns=\"http://www.w3.org/1999/xhtml\"><p>Synthetic prescription</p></div>"},"id":"rx-b2","identifier":[{"system":"urn:oid:2.999.5.2","value":"SYNTHETIC-RX-B2"}],"status":"on-hold","intent":"order","subject":{"reference":"Patient/p-b"},"medicationReference":{"reference":"Medication/med-b2"},"authoredOn":"2026-12-01","requester":{"display":"Synthetic prescriber"}}"#;

/// The members: node A holding [`RX_A2`] (completed, 2026-11-01) and node
/// B holding [`RX_B`] (active, 2026-11-01) and [`RX_B_REFERENCED`].
async fn members() -> Result<Members, Box<dyn std::error::Error>> {
    Members::start(
        page(searchset("https://cdr-a.example.org", &[RX_A2], None)),
        page(searchset(
            "https://cdr-b.example.org",
            &[RX_B, RX_B_REFERENCED],
            None,
        )),
    )
    .await
}

/// The ids, on the face, of the prescriptions the search with the query
/// `extra` answers, and the bundle's total.
async fn found(
    members: &Members,
    extra: &str,
) -> Result<(Vec<String>, Value), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let (status, text) = call(members.both(dir.path())?, search(extra)?).await?;
    assert_eq!(StatusCode::OK, status, "{extra}: {text}");
    let bundle: Value = serde_json::from_str(&text)?;
    let ids = entries(&bundle, "match")
        .into_iter()
        .filter_map(|resource| resource["id"].as_str().map(str::to_owned))
        .collect();
    Ok((ids, bundle))
}

#[tokio::test]
async fn each_parameter_selects_the_prescription_it_describes() -> TestResult {
    let members = members().await?;
    let (a2, b1, b2) = (
        face_id(AT_A.0, AT_A.1, "rx-a2")?,
        face_id(AT_B.0, AT_B.1, "rx-b1")?,
        face_id(AT_B.0, AT_B.1, "rx-b2")?,
    );
    for (extra, expected) in [
        ("", vec![&a2, &b1, &b2]),
        ("&status=completed", vec![&a2]),
        ("&status=active,on-hold", vec![&b1, &b2]),
        ("&authoredon=ge2026-12", vec![&b2]),
        ("&authoredon=2026-11-01", vec![&a2, &b1]),
        (
            "&identifier=urn%3Aoid%3A2.999.5.2%7CSYNTHETIC-RX-B1",
            vec![&b1],
        ),
        ("&medication=Medication%2Fmed-b2", vec![&b2]),
        ("&status=active&authoredon=2026-11", vec![&b1]),
        ("&status=active&authoredon=2026-12", vec![]),
    ] {
        let (ids, bundle) = found(&members, extra).await?;
        let expected: Vec<String> = expected.into_iter().cloned().collect();
        assert_eq!(ids, expected, "{extra}: {bundle}");
        assert_eq!(bundle["total"], Value::from(expected.len()), "{extra}");
    }
    Ok(())
}

#[tokio::test]
async fn the_self_link_names_every_parameter_the_search_used() -> TestResult {
    let members = members().await?;
    let (_, bundle) = found(&members, "&status=active&authoredon=ge2026-11").await?;
    let link = bundle
        .pointer("/link/0/url")
        .and_then(Value::as_str)
        .ok_or("a self link")?;
    assert!(
        link.ends_with("&status=active&authoredon=ge2026-11"),
        "FHIR R4 search §3.1.1.6: {link}"
    );
    Ok(())
}

#[tokio::test]
async fn a_malformed_value_a_modifier_or_patient_without_a_store_is_refused() -> TestResult {
    let members = members().await?;
    let dir = tempfile::tempdir()?;
    for (extra, status) in [
        ("&authoredon=2026-13", StatusCode::BAD_REQUEST),
        ("&status=%7C", StatusCode::BAD_REQUEST),
        ("&status:not=active", StatusCode::BAD_REQUEST),
        ("&intent=order", StatusCode::BAD_REQUEST),
    ] {
        let (answered, text) = call(members.both(dir.path())?, search(extra)?).await?;
        assert_eq!(status, answered, "{extra}: {text}");
        let outcome: Value = serde_json::from_str(&text)?;
        assert_eq!(outcome["resourceType"], "OperationOutcome", "{text}");
    }
    let by_id = http::Request::get(format!(
        "{}/MedicationRequest?patient=Patient%2F{}",
        crate::fhir::FHIR,
        "a".repeat(52)
    ))
    .body(axum::body::Body::empty())?;
    let (answered, text) = call(members.both(dir.path())?, by_id).await?;
    assert_eq!(StatusCode::BAD_REQUEST, answered, "no [store]: {text}");
    assert!(members.unasked(), "nothing is sent");
    Ok(())
}
