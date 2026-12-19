// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Federation pages over a `wiremock` gateway: the organisations, an
//! organisation, all nodes and a node read the self-description and the
//! node report, and Probe now runs on the admin listener. Each refusal is
//! drawn as its failure, never as an empty page.

use laravel::testing::MakesHttpRequests as _;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::{ACCESS, Console, LARAVEL_SESSION_COOKIE, SESSION_COOKIE, fixture};

/// Mounts the self-description alone, for a test that answers the node
/// report itself.
async fn serve_description(console: &Console) {
    Mock::given(method("OPTIONS"))
        .and(path("/"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("options.json").expect("a fixture"),
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
}

/// Mounts a node report refused with `status`.
async fn refuse_node_report(console: &Console, status: u16) {
    Mock::given(method("GET"))
        .and(path("/operator/nodes"))
        .respond_with(ResponseTemplate::new(status).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
}

#[tokio::test]
async fn the_organisations_list_each_organisation_with_its_nodes() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/organisations")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Organisations/Index")
        .equals("members.state", "read")
        .equals("members.value.organisations.0.id", "org-a")
        .equals("members.value.organisations.0.name", "Example Hospital A")
        .equals("members.value.organisations.0.health", "reachable")
        .equals("members.value.organisations.1.id", "org-b")
        .equals("members.value.organisations.1.health", "unreachable")
        .equals("members.value.organisations.0.times.p50Ms", 120)
        .equals("members.value.organisations.0.membership", "active")
        .equals("members.value.organisations.1.times.p50Ms", 180)
        .equals("members.value.organisations.1.times.p95Ms", 690)
        .equals("members.value.replica", "replica-1");
}

#[tokio::test]
async fn all_nodes_are_listed_worst_first_with_their_system_and_product() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/nodes")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Nodes/Index")
        .equals("members.value.nodes.0.id", "node-c")
        .equals("members.value.nodes.0.health", "unreachable")
        .equals("members.value.nodes.0.systemId", "cdr-c.example.org")
        .equals("members.value.nodes.0.version", "3.3.0")
        .equals("members.value.nodes.1.id", "node-a")
        .equals("members.value.nodes.0.times.p95Ms", 210);
}

#[tokio::test]
async fn a_refused_node_report_is_drawn_as_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    serve_description(&console).await;
    refuse_node_report(&console, 403).await;
    for (at, part) in [
        ("/organisations", "members"),
        ("/nodes", "members"),
        ("/organisations/org-a", "organisation"),
        ("/nodes/node-a", "node"),
    ] {
        let page = console.app.get(at).cookie(SESSION_COOKIE, &session).await;
        page.assert_ok();
        page.assert_inertia()
            .equals(&format!("{part}.state"), "failed")
            .equals(&format!("{part}.failure.kind"), "forbidden")
            .equals(&format!("{part}.failure.status"), 403)
            .missing(&format!("{part}.value"));
    }
}

#[tokio::test]
async fn a_node_report_the_gateway_fails_is_drawn_as_refused() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    serve_description(&console).await;
    refuse_node_report(&console, 503).await;
    let page = console
        .app
        .get("/organisations")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("members.failure.kind", "refused")
        .equals("members.failure.status", 503);
}

#[tokio::test]
async fn an_unreadable_node_report_is_drawn_as_unreadable() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    serve_description(&console).await;
    Mock::given(method("GET"))
        .and(path("/operator/nodes"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(r#"{"nodes":"none"}"#, "application/json"),
        )
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/nodes")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("members.failure.kind", "unreadable")
        .missing("members.value");
}

#[tokio::test]
async fn an_organisation_shows_its_nodes_and_their_series() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/organisations/org-b")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Organisations/Show")
        .equals("id", "org-b")
        .equals("organisation.value.0.name", "Example Clinic B")
        .equals("organisation.value.1.0.id", "node-c")
        .equals("organisation.value.1.1.id", "node-b")
        .equals(
            "organisation.value.0.series.23.start",
            "2026-12-19T09:00:00Z",
        );
}

#[tokio::test]
async fn an_organisation_the_federation_does_not_hold_is_drawn_as_not_found() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/organisations/org-z")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("organisation.state", "read")
        .equals("organisation.value", serde_json::Value::Null);
}

#[tokio::test]
async fn a_node_shows_its_endpoints_and_its_last_answer() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/nodes/node-c")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Nodes/Show")
        .equals("node.value.health", "unreachable")
        .equals("node.value.organisationName", "Example Clinic B")
        .equals("node.value.lastAnswer.at", "2026-12-19T05:12:00Z")
        .equals("node.value.endpoints.0.id", "node-c-pub")
        .equals("node.value.series.23.unanswered", 32)
        .equals("probed", serde_json::Value::Null)
        .equals("action", serde_json::Value::Null);
}

#[tokio::test]
async fn a_path_that_is_no_node_id_is_not_found() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console
        .app
        .get("/nodes/-node")
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_not_found();
}

#[tokio::test]
async fn probe_now_posts_to_the_admin_listener_and_its_page_says_what_it_showed() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .and(path("/admin/nodes/node-c/probe"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("probe.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&admin)
        .await;
    let probed = console
        .app
        .post("/nodes/node-c/probe")
        .cookie(SESSION_COOKIE, &session)
        .await;
    probed.assert_redirect_to("/nodes/node-c");
    let flashed = probed
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the probe's outcome is kept for the next page");
    let page = console
        .app
        .get("/nodes/node-c")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("probed.node", "node-c")
        .equals("probed.health", "reachable")
        .equals("probed.latencyMs", 640)
        .equals("probed.status", serde_json::Value::Null)
        .equals("action", serde_json::Value::Null);
}

#[tokio::test]
async fn a_refused_probe_returns_its_failure() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(404).set_body_raw(
            r#"{"code":"no-destination","message":"no active endpoint"}"#,
            "application/json",
        ))
        .mount(&admin)
        .await;
    let probed = console
        .app
        .post("/nodes/node-c/probe")
        .cookie(SESSION_COOKIE, &session)
        .await;
    probed.assert_redirect_to("/nodes/node-c");
    let flashed = probed
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the probe's failure is kept for the next page");
    let page = console
        .app
        .get("/nodes/node-c")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_inertia()
        .equals("action.kind", "refused")
        .equals("action.status", 404)
        .equals("action.code", "no-destination")
        .equals("probed", serde_json::Value::Null);
}

#[tokio::test]
async fn probe_now_without_an_admin_listener_returns_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let probed = console
        .app
        .post("/nodes/node-c/probe")
        .cookie(SESSION_COOKIE, &session)
        .await;
    probed.assert_redirect_to("/nodes/node-c");
    let flashed = probed
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the probe's failure is kept for the next page");
    let page = console
        .app
        .get("/nodes/node-c")
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_inertia().equals("action.kind", "noAdmin");
}
