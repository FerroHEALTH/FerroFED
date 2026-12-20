// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Audit trail page over a `wiremock` gateway: a page of the trail the
//! gateway reads back from its Audit Record Repository, the range read as
//! whole days in the operator's time zone, one record's sheet from the
//! address, the trail the gateway cannot read drawn as its state, and the
//! export that walks every page into one download that carries no patient,
//! `ehr_id` or token.

#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the gateway's bodies and read the download as JSON"
)]

use std::collections::BTreeMap;

use laravel::testing::MakesHttpRequests as _;
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::{
    ACCESS, Console, FIXTURE_EHR_ID, LARAVEL_SESSION_COOKIE, REFRESH, SESSION_COOKIE, carried,
};

/// An invented patient identifier a record of the repository would name,
/// which the gateway's allow-list keeps out and the console must too.
const PATIENT: &str = "PAT-TEST-0042";

/// Answers `GET /operator/audit` on `gateway` with `body`.
async fn trail_answers(gateway: &MockServer, body: &Value) {
    Mock::given(method("GET"))
        .and(path("/operator/audit"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(gateway)
        .await;
}

/// One access record as the gateway lists it, with members beside it that
/// name the patient, which no part of the console may carry on.
fn record(id: &str) -> Value {
    json!({
        "id": id,
        "recorded": "2026-12-18T10:44:12Z",
        "kind": "access",
        "event": { "code": "rest" },
        "subtypes": [{ "code": "search" }],
        "outcome": "success",
        "purposes": [{ "code": "TREAT" }],
        "client": "ward-portal",
        "roles": [],
        "emergency": false,
        "origins": [{ "node": "node-a" }],
        "patient": PATIENT,
        "ehr_id": FIXTURE_EHR_ID,
        "access_token": ACCESS,
    })
}

#[tokio::test]
async fn the_page_draws_a_page_of_the_trail() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/audit")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Audit/Index")
        .equals("trail.state", "read")
        .equals("trail.value.state", "kept")
        .has_count("trail.value.rows", 9)
        .equals("trail.value.total", 4512)
        .equals("trail.value.rows.0.id", "AR-5591-0213")
        .equals("trail.value.rows.0.event", "search")
        .equals("trail.value.rows.0.actor", "ward-portal")
        .equals("trail.value.rows.0.purposes.0", "treatment")
        .has_count("trail.value.rows.0.nodes", 3)
        .equals("trail.value.rows.4.kind", "operator")
        .equals("trail.value.rows.4.actor", "operator-sam")
        .equals(
            "trail.value.rows.4.operation",
            "POST /admin/nodes/{node_id}/probe",
        )
        .equals("trail.value.rows.5.revision.id", "42")
        .equals("trail.value.rows.7.emergency", true)
        .has_count("trail.value.purposes", 3)
        .equals("trail.value.purposes.0.code", "ETREAT")
        .equals("filters.page", 1)
        .equals("record", Value::Null);
}

#[tokio::test]
async fn the_page_forwards_its_filters_and_reads_its_days_in_the_operators_zone() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let saved = console
        .app
        .put("/preferences")
        .form(BTreeMap::from([
            ("language", "en"),
            ("density", "compact"),
            ("dateFormat", "medium"),
            ("timeZone", "Europe/Amsterdam"),
            ("singleKeyShortcuts", "false"),
        ]))
        .cookie(SESSION_COOKIE, &session)
        .await;
    let kept = saved
        .cookie("ferrofed_console_preferences")
        .expect("a preferences cookie");
    Mock::given(method("GET"))
        .and(path("/operator/audit"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(query_param("from", "2026-12-13T23:00:00Z"))
        .and(query_param("to", "2026-12-18T23:00:00Z"))
        .and(query_param("kind", "operator"))
        .and(query_param("outcome", "failure"))
        .and(query_param("purpose", "ETREAT"))
        .and(query_param("offset", "25"))
        .and(query_param("limit", "25"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "state": "kept",
            "page": { "items": [], "offset": 25, "total": 0 }
        })))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/audit?from=2026-12-14&to=2026-12-18&kind=operator&outcome=failure&purpose=+ETREAT+&page=2")
        .cookie(SESSION_COOKIE, &session)
        .cookie("ferrofed_console_preferences", &kept)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("trail.value.state", "kept")
        .equals("filters.from", "2026-12-14")
        .equals("filters.to", "2026-12-18")
        .equals("filters.kind", "operator")
        .equals("filters.outcome", "failure")
        .equals("filters.purpose", "ETREAT")
        .equals("filters.page", 2);
}

#[tokio::test]
async fn a_range_or_a_filter_the_trail_does_not_take_is_refused() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    for address in [
        "/audit?from=2026-12-18&to=2026-12-14",
        "/audit?from=18-12-2026",
        "/audit?kind=patient",
        "/audit?outcome=partial",
        "/audit/export?kind=patient",
    ] {
        let page = console
            .app
            .get(address)
            .cookie(SESSION_COOKIE, &session)
            .await;
        page.assert_status(422);
    }
}

#[tokio::test]
async fn a_record_named_by_the_address_opens_its_sheet() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/audit?record=AR-5591-0213")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("record.state", "read")
        .equals("record.value.state", "kept")
        .equals("record.value.record.id", "AR-5591-0213")
        .equals("record.value.record.eventType", "RESTful Operation")
        .equals(
            "record.value.record.storedQuery",
            "org.example::vital_signs 1.2.0",
        )
        .equals("record.value.record.delivered", 12)
        .equals("record.value.record.organisation", "Example Hospital")
        .equals(
            "record.value.record.requestId",
            "0b7e5c1a-2f4d-4c8e-9a61-3d5f7e9b1c20",
        );
}

#[tokio::test]
async fn a_record_id_that_is_no_fhir_id_opens_as_not_found_and_never_reaches_the_gateway() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/audit?record=..%2Fqueries")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("record.state", "failed")
        .equals("record.failure.status", 404);
}

#[tokio::test]
async fn a_range_too_large_and_a_trail_not_kept_are_drawn_as_their_state() {
    for (answer, state, member, value) in [
        (
            json!({ "state": "too-many", "limit": 10_000 }),
            "too-many",
            "trail.value.limit",
            json!(10_000),
        ),
        (
            json!({ "state": "not-kept", "destination": "log" }),
            "not-kept",
            "trail.value.destination",
            json!("log"),
        ),
    ] {
        let console = Console::start().await.expect("the console starts");
        let (session, _) = console.sign_in().await.expect("the operator signs in");
        trail_answers(&console.gateway, &answer).await;
        let page = console
            .app
            .get("/audit")
            .cookie(SESSION_COOKIE, &session)
            .await;
        page.assert_ok();
        page.assert_inertia()
            .equals("trail.state", "read")
            .equals("trail.value.state", state)
            .equals(member, value);
    }
}

#[tokio::test]
async fn a_refused_trail_is_drawn_as_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/audit"))
        .respond_with(ResponseTemplate::new(424).set_body_raw(
            r#"{"code":"audit-trail-unavailable","message":"the repository did not answer"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/audit")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("trail.state", "failed")
        .equals("trail.failure.status", 424)
        .equals("trail.failure.code", "audit-trail-unavailable");
}

#[tokio::test]
async fn the_export_walks_every_page_into_one_download_without_a_patient_or_a_token() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    for (offset, id) in [("0", "AR-1"), ("1", "AR-2")] {
        Mock::given(method("GET"))
            .and(path("/operator/audit"))
            .and(query_param("offset", offset))
            .and(query_param("limit", "100"))
            .and(query_param("kind", "access"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "state": "kept",
                "page": { "items": [record(id)], "offset": offset.parse::<u64>().expect("a number"), "total": 2 }
            })))
            .expect(1)
            .mount(&console.gateway)
            .await;
    }
    let download = console
        .app
        .get("/audit/export?kind=access")
        .cookie(SESSION_COOKIE, &session)
        .await;
    download.assert_ok();
    download.assert_header(
        "content-disposition",
        "attachment; filename=\"audit-trail.json\"",
    );
    let document: Value = serde_json::from_str(&download.text()).expect("the download is JSON");
    assert_eq!(2, document["count"], "{document}");
    assert_eq!("AR-1", document["records"][0]["id"], "{document}");
    assert_eq!("AR-2", document["records"][1]["id"], "{document}");
    assert_eq!("access", document["filter"]["kind"], "{document}");
    let carried = carried(&download);
    for secret in [
        PATIENT,
        FIXTURE_EHR_ID,
        ACCESS,
        REFRESH,
        "ehr_id",
        "patient",
    ] {
        assert!(
            !carried.contains(secret),
            "the download carries {secret}: {carried}"
        );
    }
}

#[tokio::test]
async fn an_export_the_gateway_refuses_returns_to_the_page_with_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/audit"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let export = console
        .app
        .get("/audit/export?outcome=failure&purpose=TREAT")
        .cookie(SESSION_COOKIE, &session)
        .await;
    export.assert_redirect_to("/audit?outcome=failure&purpose=TREAT");
    let flashed = export
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the export's failure is kept for the next page");
    let page = console
        .app
        .get("/audit?outcome=failure&purpose=TREAT")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_inertia()
        .equals("action.kind", "forbidden")
        .equals("action.status", 403);
}

#[tokio::test]
async fn an_export_of_a_range_too_large_returns_to_the_page_that_says_so() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    trail_answers(
        &console.gateway,
        &json!({ "state": "too-many", "limit": 10_000 }),
    )
    .await;
    let export = console
        .app
        .get("/audit/export?from=2026-01-01&to=2026-12-18")
        .cookie(SESSION_COOKIE, &session)
        .await;
    export.assert_redirect_to("/audit?from=2026-01-01&to=2026-12-18");
}
