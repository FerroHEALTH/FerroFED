// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The document search on the FHIR face (MyHealth@EU `NCPeH` API 10.0.0-ci,
//! `CapabilityStatementMyHealthEu`; #2409): `GET {fhir-base}/Bundle` answers
//! the FHIR documents the document list names for the patient, each read at
//! the URL its entry names; `identifier` selects by `Bundle.identifier`; a
//! search that names no patient, or pages, is refused; and `metadata`
//! declares the search.

use axum::body::Body;
use ferrofed_testkit::vaccination;
use http::{Request, StatusCode};
use serde_json::Value;

use super::vaccination::{VERSION, gateway, holding, row, supplier};
use crate::facade::{NAMESPACE, PATIENT, PATIENT_TAIL, wire};
use crate::fhir::TestResult;
use crate::fhir::list::entries;
use crate::support::call;

/// The versioned object of [`VERSION`], which names the history.
const OBJECT: &str = "4f5c1d1e-0000-4000-8000-000000001980";

/// `GET {fhir-base}/Bundle` for the test patient, with `extra`.
fn search(extra: &str) -> Result<Request<Body>, http::Error> {
    Request::get(format!(
        "/fhir/Bundle?patient.identifier={}%7C{PATIENT}{extra}",
        NAMESPACE.replace(':', "%3A")
    ))
    .body(Body::empty())
}

/// The gateway over node A holding an attested vaccination history.
async fn attested() -> Result<
    (
        axum::Router,
        ferrofed_testkit::mock::Server,
        ferrofed_testkit::mock::Server,
        ferrofed_testkit::mock::Server,
        ferrofed_testkit::mock::Server,
        tempfile::TempDir,
    ),
    Box<dyn std::error::Error>,
> {
    let attestations = format!("[{}]", vaccination::attestation(false));
    let version = vaccination::original_version(VERSION, Some(&attestations));
    let (a, b) = (
        holding(&row(&attestations)?, Some(&version)).await,
        holding("", None).await,
    );
    let dir = tempfile::tempdir()?;
    let pdq = supplier(Some("1970-01-01")).await;
    let (app, terminology) = gateway(dir.path(), (&a, &b), &pdq).await?;
    Ok((app, a, b, pdq, terminology, dir))
}

/// The identifier value of every document the `searchset` `bundle` names.
fn identifiers(bundle: &Value) -> Vec<&str> {
    entries(bundle, "match")
        .into_iter()
        .filter_map(|document| document.pointer("/identifier/value")?.as_str())
        .collect()
}

#[tokio::test]
async fn each_fhir_document_the_list_names_is_answered_and_identifier_selects_one() -> TestResult {
    let (app, a, _b, _pdq, _terminology, _dir) = attested().await?;
    let (status, text) = call(app.clone(), search("")?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let bundle: Value = serde_json::from_str(&text)?;
    let documents = entries(&bundle, "match");
    assert!(
        documents.len() >= 2,
        "the summary and the history: {bundle}"
    );
    for document in &documents {
        assert_eq!(document["resourceType"], "Bundle", "{document}");
        assert_eq!(document["type"], "document", "{document}");
        assert_eq!(
            document.pointer("/entry/0/resource/resourceType"),
            Some(&Value::from("Composition"))
        );
    }
    let history = format!("urn:uuid:{OBJECT}");
    assert!(identifiers(&bundle).contains(&history.as_str()), "{bundle}");
    let (status, text) = call(
        app.clone(),
        search(&format!(
            "&identifier=urn%3Aietf%3Arfc%3A3986%7Curn%3Auuid%3A{OBJECT}"
        ))?,
    )
    .await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let selected: Value = serde_json::from_str(&text)?;
    assert_eq!(identifiers(&selected), [history.as_str()], "{selected}");
    let (_, text) = call(app, search("&identifier=urn%3Auuid%3Anone")?).await?;
    let none: Value = serde_json::from_str(&text)?;
    assert!(entries(&none, "match").is_empty(), "{none}");
    wire(&a).await?.assert_withholds(
        &[PATIENT, PATIENT_TAIL],
        "N33: no patient identifier reaches node A",
    );
    Ok(())
}

#[tokio::test]
async fn a_search_naming_no_patient_or_paging_is_refused_and_metadata_declares_it() -> TestResult {
    let (app, _a, _b, _pdq, _terminology, _dir) = attested().await?;
    for query in [
        String::from("/fhir/Bundle?identifier=urn%3Auuid%3A1"),
        format!(
            "/fhir/Bundle?patient.identifier={}%7C{PATIENT}&_count=1",
            NAMESPACE.replace(':', "%3A")
        ),
        format!(
            "/fhir/Bundle?patient.identifier={}%7C{PATIENT}&type=document",
            NAMESPACE.replace(':', "%3A")
        ),
    ] {
        let (status, text) = call(app.clone(), Request::get(&query).body(Body::empty())?).await?;
        assert_eq!(StatusCode::BAD_REQUEST, status, "{query}: {text}");
    }
    let (_, metadata) = call(app, Request::get("/fhir/metadata").body(Body::empty())?).await?;
    let statement: Value = serde_json::from_str(&metadata)?;
    let bundle = statement["rest"][0]["resource"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|resource| resource["type"] == "Bundle")
        .ok_or("metadata lists Bundle")?;
    let declared: Vec<&str> = bundle["searchParam"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|parameter| parameter["name"].as_str())
        .collect();
    assert_eq!(declared, ["patient.identifier", "identifier"], "no [store]");
    Ok(())
}
