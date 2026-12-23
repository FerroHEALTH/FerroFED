// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Integrity page over a `wiremock` gateway: the incidents of the
//! incident report, open and resolved, and the clear of an incident by its
//! number on the admin listener with the operator's reason. A refusal is
//! drawn as its failure, never as an empty list, and no `ehr_id` reaches
//! the page.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the clear form and the gateway's body as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::{
    ACCESS, Console, FIXTURE_EHR_ID, LARAVEL_SESSION_COOKIE, SESSION_COOKIE, fixture,
};

/// The reason the tests clear an incident for.
const REASON: &str = "node-b reissued its copy";

#[tokio::test]
async fn the_page_lists_the_open_and_the_resolved_incidents_and_no_ehr_id() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/integrity")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Integrity/Index")
        .equals("integrity.state", "read")
        .equals("integrity.value.replica", "replica-1")
        .equals("integrity.value.started", "2026-12-15T06:00:00Z")
        .has_count("integrity.value.unlisted", 1)
        .equals("integrity.value.unlisted.0.kind", "EhrIdCollision")
        .equals("integrity.value.unlisted.0.count", 2)
        .has_count("integrity.value.open", 2)
        .equals("integrity.value.open.0.sequence", 3)
        .equals("integrity.value.open.0.clearable", true)
        .equals("integrity.value.open.1.sequence", 2)
        .equals("integrity.value.open.1.clearable", false)
        .equals(
            "integrity.value.open.1.creatingSystemId",
            "cdr-legacy.example.org",
        )
        .has_count("integrity.value.resolved", 1)
        .equals("integrity.value.resolved.0.incidents.0", 1)
        .equals("integrity.value.resolved.0.kinds.0", "IndexInsertCollision")
        .equals("integrity.value.resolved.0.by.subject", "operator-sam")
        .equals("integrity.value.counts.0.kind", "EhrIdCollision")
        .equals("integrity.value.counts.0.count", 3)
        .equals("cleared", serde_json::Value::Null)
        .equals("action", serde_json::Value::Null);
    page.assert_dont_see(FIXTURE_EHR_ID);
    page.assert_dont_see("an ehr_id answered by two nodes");
}

#[tokio::test]
async fn a_refused_report_is_drawn_as_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/incidents"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/integrity")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("integrity.state", "failed")
        .equals("integrity.failure.kind", "forbidden")
        .equals("integrity.failure.status", 403)
        .equals("integrity.failure.code", "forbidden");
}

#[tokio::test]
async fn an_unreachable_gateway_is_drawn_as_its_failure() {
    let console = Console::unreachable().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console
        .app
        .get("/integrity")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("integrity.state", "failed")
        .equals("integrity.failure.kind", "unreachable");
}

#[tokio::test]
async fn clear_posts_the_reason_to_the_admin_listener_and_the_page_says_what_was_forgotten() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .and(path("/admin/incidents/3/clear"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(body_json(json!({ "reason": REASON })))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("cleared.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&admin)
        .await;
    let cleared = console
        .app
        .post("/integrity/3/clear")
        .json(json!({ "reason": format!("  {REASON} ") }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    cleared.assert_redirect_to("/integrity");
    let flashed = cleared
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the clear's outcome is kept for the next page");
    let page = console
        .app
        .get("/integrity")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("cleared.sequence", 3)
        .equals("cleared.held", "collision")
        .equals("cleared.claimants.1", "node-b")
        .equals("action", serde_json::Value::Null);
    page.assert_dont_see(FIXTURE_EHR_ID);
}

#[tokio::test]
async fn an_incident_the_replica_no_longer_keeps_returns_its_failure() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(404).set_body_raw(
            r#"{"code":"not-found","message":"this replica keeps no incident about an ehr_id with that number"}"#,
            "application/json",
        ))
        .mount(&admin)
        .await;
    let cleared = console
        .app
        .post("/integrity/9/clear")
        .json(json!({ "reason": REASON }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    cleared.assert_redirect_to("/integrity");
    let flashed = cleared
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the clear's failure is kept for the next page");
    let page = console
        .app
        .get("/integrity")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_inertia()
        .equals("action.kind", "refused")
        .equals("action.status", 404)
        .equals("action.code", "not-found")
        .equals("cleared", serde_json::Value::Null);
}

#[tokio::test]
async fn a_clear_the_gateway_refuses_for_its_operator_returns_its_failure() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&admin)
        .await;
    let cleared = console
        .app
        .post("/integrity/3/clear")
        .json(json!({ "reason": REASON }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    let flashed = cleared
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the clear's failure is kept for the next page");
    let page = console
        .app
        .get("/integrity")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_inertia()
        .equals("action.kind", "forbidden")
        .equals("action.status", 403);
}

#[tokio::test]
async fn clear_without_an_admin_listener_returns_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let cleared = console
        .app
        .post("/integrity/3/clear")
        .json(json!({ "reason": REASON }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    cleared.assert_redirect_to("/integrity");
    let flashed = cleared
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the clear's failure is kept for the next page");
    let page = console
        .app
        .get("/integrity")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_inertia().equals("action.kind", "noAdmin");
}

#[tokio::test]
async fn a_clear_without_a_reason_is_refused_and_never_reaches_the_gateway() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&admin)
        .await;
    for reason in ["", "   "] {
        console
            .app
            .post("/integrity/3/clear")
            .json(json!({ "reason": reason }))
            .cookie(SESSION_COOKIE, &session)
            .await
            .assert_status(422);
    }
}

#[tokio::test]
async fn a_path_that_is_no_incident_number_is_not_found() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&admin)
        .await;
    for at in [
        "/integrity/first/clear",
        "/integrity/-1/clear",
        &format!("/integrity/{FIXTURE_EHR_ID}/clear"),
    ] {
        console
            .app
            .post(at)
            .json(json!({ "reason": REASON }))
            .cookie(SESSION_COOKIE, &session)
            .await
            .assert_status(404);
    }
}
