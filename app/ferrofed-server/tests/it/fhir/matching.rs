// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The demographic identification on the FHIR face (MyHealth@EU rows
//! 02.01.01 and 02.01.03, Implementing Regulation (EU) 2026/2099 Art 4(1)
//! and (2)): `POST {fhir-base}/Patient/$match` with the PDQm Match Input
//! Parameters asks the identity binding's PDQm Supplier with ITI-119 and
//! `onlyCertainMatches` (§2:3.119.4.1.2), and answers the one person it is
//! certain of, graded `certain`, looked up as the lookup by identifier looks
//! a patient up; no person, several and a patient every member restricts
//! answer alike, with the empty `searchset` (§2:3.119.4.1.3 Cases 4, 5 and 7,
//! §11.3, Art 8). A request that does not ask for certain matches is refused
//! before the Supplier is asked, a deployment whose Supplier is asked with
//! ITI-78 answers `501`, and `metadata` declares the operation and the
//! identifier systems and attributes the gateway identifies a patient by
//! (row 02.01.02).

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use ferrofed_server::config::Config;
use ferrofed_server::state::AppState;
use ferrofed_testkit::mock::Server;
use ferrofed_testkit::pdqm_stub::{self, Entry};
use http::{Request, StatusCode};
use serde_json::Value;

use super::{
    BIRTH_DATE, FAMILY, FHIR, GIVEN, TestResult, UID_A, UID_B, gateway, node_holding, supplier,
    text_registered,
};
use crate::facade::{EHR_A, EHR_B, NAMESPACE, PATIENT, received, settings_with_room};
use crate::support::call;

/// The core FHIR R4 nationality extension.
const NATIONALITY: &str = "http://hl7.org/fhir/StructureDefinition/patient-nationality";

/// The core FHIR R4 birth place extension.
const BIRTH_PLACE: &str = "http://hl7.org/fhir/StructureDefinition/patient-birthPlace";

/// A synthetic town of birth, which reaches the Supplier alone.
const TOWN: &str = "SENTINEL-TOWN-6w3d";

/// The test patient as the Supplier answers with it.
fn known() -> Entry {
    Entry::new(&[(NAMESPACE, PATIENT)]).named((FAMILY, GIVEN), Some(BIRTH_DATE))
}

/// The development gateway over node A at `a` and node B at `b`, the patient
/// known at both unless `tables` restricts it, its PDQm Supplier at `pdq`
/// asked with ITI-119.
fn matching_gateway(
    dir: &std::path::Path,
    (a, b): (&Server, &Server),
    pdq: &Server,
    tables: &str,
) -> Result<Router, Box<dyn std::error::Error>> {
    let rows = [("node-a", EHR_A), ("node-b", EHR_B)];
    let text = text_registered(
        dir,
        (&a.uri(), &b.uri(), &pdqm_stub::base_url(pdq)),
        &rows,
        "",
        ("", tables),
    )?
    .replace("transaction = \"iti-78\"", "transaction = \"iti-119\"");
    let settings =
        Config::from_sources(Some(&crate::support::signed(&text)), &BTreeMap::new())?.resolve()?;
    let state = Arc::new(AppState::build(&settings)?);
    Ok(ferrofed_server::router(state, &settings_with_room()))
}

/// `POST {fhir-base}/Patient/$match` with the input Patient named by the PID
/// attributes, `onlyCertainMatches` set to `certain`.
fn match_request(certain: bool) -> Result<Request<Body>, Box<dyn std::error::Error>> {
    let body = serde_json::json!({
        "resourceType": "Parameters",
        "parameter": [
            {"name": "resource", "resource": {
                "resourceType": "Patient",
                "name": [{"family": FAMILY, "given": [GIVEN]}],
                "birthDate": BIRTH_DATE,
                "extension": [
                    {"url": BIRTH_PLACE, "valueAddress": {"city": TOWN, "country": "NL"}},
                    {"url": NATIONALITY, "extension": [{"url": "code", "valueCodeableConcept": {"coding": [{"system": "urn:iso:std:iso:3166", "code": "NL"}]}}]}
                ]
            }},
            {"name": "onlyCertainMatches", "valueBoolean": certain}
        ]
    });
    Ok(Request::post(format!("{FHIR}/Patient/$match"))
        .header(http::header::CONTENT_TYPE, "application/fhir+json")
        .body(Body::from(serde_json::to_vec(&body)?))?)
}

/// Whether neither member was asked anything.
async fn nothing_sent(a: &Server, b: &Server) -> Result<bool, Box<dyn std::error::Error>> {
    Ok(received(a).await?.is_empty() && received(b).await?.is_empty())
}

#[tokio::test]
async fn the_one_certain_person_is_answered_graded_and_no_member_is_asked() -> TestResult {
    let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
    let dir = tempfile::tempdir()?;
    let pdq = supplier().await;
    let app = matching_gateway(dir.path(), (&a, &b), &pdq, "")?;
    let (status, text) = call(app, match_request(true)?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let bundle: Value = serde_json::from_str(&text)?;
    assert_eq!(bundle["type"], "searchset", "{bundle}");
    assert_eq!(bundle["total"], Value::from(1), "{bundle}");
    let entry = bundle.pointer("/entry/0").ok_or("an entry")?;
    assert_eq!(entry.pointer("/search/mode"), Some(&Value::from("match")));
    assert_eq!(
        entry.pointer("/search/extension/0/valueCode"),
        Some(&Value::from("certain")),
        "§2:3.119.4.1.3 Case 3: the match is graded certain: {entry}"
    );
    assert_eq!(entry.pointer("/search/score"), Some(&Value::from(1)));
    assert_eq!(
        entry.pointer("/resource/identifier/0/value"),
        Some(&Value::from(PATIENT)),
        "the master identity the Supplier answered with: {entry}"
    );
    let sent = pdqm_stub::bodies(&pdq).await;
    let asked = sent
        .iter()
        .find(|body| body.contains(TOWN))
        .ok_or("the match carried the PID attributes")?;
    assert!(asked.contains("onlyCertainMatches"), "{asked}");
    assert!(asked.contains(NATIONALITY), "{asked}");
    assert!(
        nothing_sent(&a, &b).await?,
        "§5.4.1, N33: the identification asks no member"
    );
    assert!(
        !text.contains(TOWN),
        "the birth place reaches the Supplier alone"
    );
    Ok(())
}

#[tokio::test]
async fn no_person_several_and_a_restricted_patient_answer_alike() -> TestResult {
    let mut answers = Vec::new();
    let other = Entry::new(&[(NAMESPACE, "SYNTHETIC-OTHER-3")]).named((FAMILY, GIVEN), None);
    let restricted = format!(
        "\n[[testkit.consent_denied]]\nnamespace = \"{NAMESPACE}\"\nvalue = \"{PATIENT}\"\nmember = \"node-a\"\n\
         \n[[testkit.consent_denied]]\nnamespace = \"{NAMESPACE}\"\nvalue = \"{PATIENT}\"\nmember = \"node-b\"\n"
    );
    for (matched, tables) in [
        (Vec::new(), String::new()),
        (vec![known(), other], String::new()),
        (vec![known()], restricted),
    ] {
        let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
        let dir = tempfile::tempdir()?;
        let pdq = pdqm_stub::answering(&[known()], &matched).await;
        let app = matching_gateway(dir.path(), (&a, &b), &pdq, &tables)?;
        let (status, text) = call(app, match_request(true)?).await?;
        assert_eq!(StatusCode::OK, status, "{text}");
        assert!(nothing_sent(&a, &b).await?);
        answers.push(text);
    }
    let empty: Value = serde_json::from_str(answers.first().ok_or("an answer")?)?;
    assert_eq!(empty["total"], Value::from(0), "{empty}");
    assert!(empty.get("entry").is_none(), "{empty}");
    assert!(
        answers.windows(2).all(|pair| pair.first() == pair.last()),
        "ITI-119 Cases 5 and 7, Art 8: none, several and a restricted patient answer alike: {answers:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_request_that_does_not_ask_for_certain_matches_is_refused_unasked() -> TestResult {
    let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
    let dir = tempfile::tempdir()?;
    let pdq = supplier().await;
    let app = matching_gateway(dir.path(), (&a, &b), &pdq, "")?;
    let (status, text) = call(app, match_request(false)?).await?;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    assert!(text.contains("onlyCertainMatches"), "{text}");
    assert!(!text.contains(FAMILY), "{text}");
    assert_eq!(
        0,
        pdqm_stub::matches(&pdq).await,
        "the Supplier is not asked"
    );
    assert!(nothing_sent(&a, &b).await?);
    Ok(())
}

#[tokio::test]
async fn a_supplier_asked_with_iti_78_serves_no_demographic_identification() -> TestResult {
    let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
    let dir = tempfile::tempdir()?;
    let pdq = supplier().await;
    let app = gateway(dir.path(), (&a, &b), &pdq)?;
    let (status, text) = call(app.clone(), match_request(true)?).await?;
    assert_eq!(StatusCode::NOT_IMPLEMENTED, status, "{text}");
    assert_eq!(0, pdqm_stub::matches(&pdq).await);
    let (_, statement) = call(
        app,
        Request::get(format!("{FHIR}/metadata")).body(Body::empty())?,
    )
    .await?;
    assert!(
        !statement.contains("PDQmMatch"),
        "an operation the deployment does not serve is not declared: {statement}"
    );
    Ok(())
}

#[tokio::test]
async fn the_capability_statement_declares_the_match_and_what_identifies_a_patient() -> TestResult {
    let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
    let dir = tempfile::tempdir()?;
    let pdq = supplier().await;
    let app = matching_gateway(dir.path(), (&a, &b), &pdq, "")?;
    let (status, text) = call(
        app,
        Request::get(format!("{FHIR}/metadata")).body(Body::empty())?,
    )
    .await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let statement: Value = serde_json::from_str(&text)?;
    let patient = statement
        .pointer("/rest/0/resource")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|resource| resource["type"] == "Patient")
        .ok_or("the Patient resource")?;
    let operations: Vec<(&str, &str)> = patient["operation"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|operation| {
            Some((
                operation["name"].as_str()?,
                operation["definition"].as_str()?,
            ))
        })
        .collect();
    assert!(
        operations.contains(&(
            "match",
            "https://profiles.ihe.net/ITI/PDQm/OperationDefinition/PDQmMatch"
        )),
        "{operations:?}"
    );
    let parts = patient
        .pointer("/extension/0/extension")
        .and_then(Value::as_array)
        .ok_or("the identification extension")?;
    let named = |url: &str, key: &str| -> Vec<String> {
        parts
            .iter()
            .filter(|part| part["url"] == url)
            .filter_map(|part| part[key].as_str().map(str::to_owned))
            .collect()
    };
    let systems = named("system", "valueUri");
    for system in [NAMESPACE, "urn:oid:2.999.7"] {
        assert!(systems.iter().any(|held| held == system), "{systems:?}");
    }
    let attributes = named("attribute", "valueCode");
    for attribute in ["family", "given", "birthDate", "birthPlace", "nationality"] {
        assert!(
            attributes.iter().any(|held| held == attribute),
            "{attributes:?}"
        );
    }
    Ok(())
}
