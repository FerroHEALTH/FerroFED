// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Two records of one patient at one member whose own answers state
//! different people (#2602): the patient index may have joined two people
//! wrongly, so the summary and the list warn, naming what differs and no
//! value. No specification governs this: our own design.

use std::error::Error;

use eehrxf::document::laboratory::LAB_BUNDLE;
use ferrofed_eehrxf::face::EPS_COMPOSITION;
use ferrofed_testkit::mock::Server;
use ferrofed_testkit::pdqm_stub;
use http::StatusCode;
use serde_json::Value;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, Request};

use super::super::{TestResult, UID_B, gateway_registered, node_holding, summary, supplier};
use super::own_member::{NO_PATIENT, answered};
use super::{EHR_SYSTEM, entries, list};
use crate::facade::{EHR_A, EHR_B};
use crate::support::call;

/// The patient's second record at node A.
const SECOND_A: &str = "3333cccc-3333-4333-8333-333333333333";

/// The person node A's first record states.
const FIRST: &str =
    r#""name":[{"family":"Synthetic-One","given":["Ada"]}],"birthDate":"1970-01-01""#;

/// Another person.
const OTHER: &str =
    r#""name":[{"family":"Synthetic-Two","given":["Bea"]}],"birthDate":"1980-02-02""#;

/// What the warning says of [`FIRST`] beside [`OTHER`].
const DIFFERS: &str =
    "state a different name and a different birth date: they may be of two people";

/// The LOINC code of the patient summary and of a laboratory report.
const TYPES: [(&str, &str); 2] = [
    ("Patient-Summaries", "60591-5"),
    ("Laboratory-Reports", "11502-2"),
];

/// A `Patient` that states `person`.
fn patient(person: &str) -> String {
    format!(r#"{{"resourceType":"Patient","id":"pat",{person}}}"#)
}

/// Node A's own endpoint: its answer at `at` for the record `ehr_id`.
async fn answers(own: &Server, (at, ehr_id): (&str, &str), body: &str) {
    Mock::given(method("GET"))
        .and(path(at))
        .and(query_param("identifier", format!("{EHR_SYSTEM}|{ehr_id}")))
        .respond_with(answered(body.as_bytes()))
        .mount(own)
        .await;
}

/// Node A's own endpoint, its second record stating `second`.
async fn own(second: &str) -> Server {
    let own = Server::start().await;
    for (ehr_id, person) in [(EHR_A, FIRST), (SECOND_A, second)] {
        let patient = patient(person);
        let document = format!(
            r#"{{"resourceType":"Bundle","type":"document","identifier":{{"system":"urn:oid:2.999.4.2","value":"doc-{ehr_id}"}},"timestamp":"2026-11-20T09:30:00Z","entry":[{{"resource":{patient}}}]}}"#
        );
        answers(&own, ("/fhir/Patient/$summary", ehr_id), &document).await;
        let found = format!(
            r#"{{"resourceType":"Bundle","type":"searchset","entry":[{{"resource":{patient},"search":{{"mode":"match"}}}}]}}"#
        );
        answers(&own, ("/fhir/Patient", ehr_id), &found).await;
    }
    Mock::given(method("GET"))
        .and(path("/fhir/DocumentReference"))
        .respond_with(answered(NO_PATIENT.as_bytes()))
        .mount(&own)
        .await;
    own
}

/// The answer to `request` of a gateway over node A, which serves `category`
/// itself at `own` and holds two records of the patient, and node B.
async fn asked(
    own: &Server,
    category: &str,
    request: http::Request<axum::body::Body>,
) -> Result<String, Box<dyn Error>> {
    let profile = if category == "Laboratory-Reports" {
        LAB_BUNDLE
    } else {
        EPS_COMPOSITION
    };
    let endpoint = format!(
        "\n[[endpoint]]\nid = \"node-a-own\"\nnode = \"node-a\"\nurl = \"{}/fhir\"\n\
         connection_type = \"hl7-fhir-rest\"\nmanaging_organisation = \"org-a\"\n\
         categories = [\"{category}\"]\nprofiles = [\"{profile}\"]\n\
         ehr_id_system = \"{EHR_SYSTEM}\"\n",
        own.uri()
    );
    let (a, b, pdq) = (
        Server::start().await,
        node_holding(UID_B).await,
        supplier().await,
    );
    let dir = tempfile::tempdir()?;
    let (app, _) = gateway_registered(
        dir.path(),
        (&a.uri(), &b.uri(), &pdqm_stub::base_url(&pdq)),
        &[("node-a", EHR_A), ("node-a", SECOND_A), ("node-b", EHR_B)],
        &endpoint,
        ("", ""),
    )?;
    let (status, text) = call(app, request).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    Ok(text)
}

/// The `diagnostics` of the warnings the searchset `text` carries.
fn warnings(text: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let bundle: Value = serde_json::from_str(text)?;
    Ok(entries(&bundle, "outcome")
        .into_iter()
        .filter(|outcome| outcome.pointer("/issue/0/severity") == Some(&Value::from("warning")))
        .filter_map(|outcome| outcome.pointer("/issue/0/diagnostics")?.as_str())
        .map(str::to_owned)
        .collect())
}

/// The paths node A's own endpoint was asked at.
async fn paths(own: &Server) -> Result<Vec<String>, Box<dyn Error>> {
    let received = own.received_requests().await.ok_or("recording is on")?;
    let path = |request: &Request| request.url.path().to_owned();
    Ok(received.iter().map(path).collect())
}

#[tokio::test]
async fn a_list_warns_when_the_two_records_state_different_people() -> TestResult {
    for (category, code) in TYPES {
        let own = own(OTHER).await;
        let request = list(&format!("&type=http%3A%2F%2Floinc.org%7C{code}"))?;
        let text = asked(&own, category, request).await?;
        let warned = warnings(&text)?;
        let [warning] = warned.as_slice() else {
            return Err(format!("{category}: one warning: {text}").into());
        };
        assert!(warning.contains(DIFFERS), "{category}: {warning}");
        assert!(
            !warning.contains("Synthetic") && !warning.contains("19"),
            "no value is quoted: {warning}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_summary_warns_when_the_two_records_state_different_people() -> TestResult {
    let own = own(OTHER).await;
    let text = asked(&own, "Patient-Summaries", summary("")?).await?;
    assert!(text.contains(DIFFERS), "{text}");
    assert_eq!(
        vec!["/fhir/Patient/$summary"; 2],
        paths(&own).await?,
        "one request a record and no more"
    );
    Ok(())
}

#[tokio::test]
async fn two_records_of_the_same_person_are_not_warned_about() -> TestResult {
    for (category, code) in TYPES {
        let own = own(FIRST).await;
        let request = list(&format!("&type=http%3A%2F%2Floinc.org%7C{code}"))?;
        let text = asked(&own, category, request).await?;
        assert!(warnings(&text)?.is_empty(), "{category}: {text}");
        assert!(
            text.contains("was asked for 2 records"),
            "{category}: {text}"
        );
    }
    let own = own(FIRST).await;
    let text = asked(&own, "Patient-Summaries", summary("")?).await?;
    assert!(!text.contains("may be of two people"), "{text}");
    Ok(())
}
