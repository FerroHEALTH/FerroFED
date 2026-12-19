// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Stored queries pages over a `wiremock` gateway: the registry and a
//! stored query read the operator surface, each member's copy is read
//! through the ITS-REST face naming every member, a new version is a `PUT`
//! of its AQL, and the repair runs on the admin listener. Each refusal is
//! drawn as its failure, never as an empty page.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's form as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::json;
use wiremock::matchers::{body_string, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::{ACCESS, Console, SESSION_COOKIE, fixture};

/// The stored query the fixtures hold two versions of.
const NAME: &str = "org.example::vital_signs";

/// The cookie of Laravel's session, which carries a flashed outcome to the
/// next page.
const LARAVEL_SESSION_COOKIE: &str = "laravel_session";

/// The AQL of a new version.
const AQL: &str = "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c";

/// Mounts the listing of `NAME` and each member's copy of its newest version.
async fn serve_stored_query(console: &Console) {
    Mock::given(method("GET"))
        .and(path(format!("/operator/stored-queries/{NAME}")))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("stored-query.json").expect("a fixture"),
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
}

/// Whether a request names every member in `openEHR-federation-endpoint`.
fn names_every_member(request: &wiremock::Request) -> bool {
    request
        .headers
        .get("openEHR-federation-endpoint")
        .is_some_and(|value| value == "*")
}

#[tokio::test]
async fn the_registry_groups_the_versions_and_counts_the_runs() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/stored-queries")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("StoredQueries/Index")
        .equals("registry.state", "read")
        .has_count("registry.value", 4)
        .equals("registry.value.3.name", NAME)
        .equals("registry.value.3.newest", "1.2.0")
        .equals("registry.value.3.versions", 2)
        .equals("registry.value.3.owner", "store")
        .equals("registry.value.0.owner", "gateway")
        .equals("runs.state", "read")
        .satisfies(
            "runs.value",
            |runs: std::collections::BTreeMap<String, u64>| {
                runs.get("org.example::medication_summary") == Some(&388)
            },
        )
        .equals("offers.value.registry", true)
        .equals("offers.value.fanOut", true)
        .equals("offers.value.admin", false);
}

#[tokio::test]
async fn a_refused_registry_is_drawn_as_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/stored-queries"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/stored-queries")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("registry.state", "failed")
        .equals("registry.failure.kind", "forbidden")
        .equals("registry.failure.status", 403)
        .missing("registry.value");
}

#[tokio::test]
async fn a_stored_query_shows_its_versions_and_each_members_copy() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    serve_stored_query(&console).await;
    Mock::given(method("GET"))
        .and(path(format!("/definition/query/{NAME}/1.0.0")))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(names_every_member)
        .respond_with(ResponseTemplate::new(207).set_body_raw(
            fixture("copies.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get(format!("/stored-queries/{NAME}?version=1.0.0"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("StoredQueries/Show")
        .equals("detail.value.owner", "store")
        .has_count("detail.value.versions", 2)
        .equals("detail.value.versions.0.version", "1.2.0")
        .equals("shown", "1.0.0")
        .equals("copies.state", "read")
        .equals("copies.value.status", 207)
        .has_count("copies.value.members", 3)
        .equals("copies.value.members.2.status", "node-error")
        .equals("copies.value.members.2.code", "definition-missing");
}

#[tokio::test]
async fn a_refused_copy_check_is_drawn_as_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    serve_stored_query(&console).await;
    Mock::given(method("GET"))
        .and(path(format!("/definition/query/{NAME}/1.2.0")))
        .respond_with(ResponseTemplate::new(404).set_body_raw(
            r#"{"code":"not-found","message":"no such version"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get(format!("/stored-queries/{NAME}"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("shown", "1.2.0")
        .equals("copies.state", "failed")
        .equals("copies.failure.kind", "refused")
        .equals("copies.failure.status", 404)
        .missing("copies.value");
}

#[tokio::test]
async fn a_copy_check_answered_with_no_report_is_unreadable() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    serve_stored_query(&console).await;
    Mock::given(method("GET"))
        .and(path(format!("/definition/query/{NAME}/1.2.0")))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(r#"{"name":"x"}"#, "application/json"),
        )
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get(format!("/stored-queries/{NAME}"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("copies.state", "failed")
        .equals("copies.failure.kind", "unreadable");
}

#[tokio::test]
async fn a_name_the_registry_does_not_hold_draws_no_detail_and_asks_no_member() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("GET"))
        .and(path("/operator/stored-queries/org.example::absent"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"items":[],"offset":0,"total":0,"replica":"replica-1"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    Mock::given(method("GET"))
        .and(names_every_member)
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/stored-queries/org.example::absent")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("detail.state", "read")
        .equals("detail.value", ())
        .equals("copies", ());
}

#[tokio::test]
async fn a_path_that_is_no_qualified_name_is_not_found() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console
        .app
        .get("/stored-queries/no-namespace")
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_status(404);
}

#[tokio::test]
async fn send_again_posts_to_the_admin_listener_naming_every_member() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("POST"))
        .and(path(format!(
            "/admin/stored-queries/{NAME}/1.2.0/distribute"
        )))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(names_every_member)
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("copies.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&admin)
        .await;
    console
        .app
        .post(format!("/stored-queries/{NAME}/1.2.0/send-again"))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to(format!("/stored-queries/{NAME}?version=1.2.0"));
}

#[tokio::test]
async fn send_again_without_an_admin_listener_returns_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    serve_stored_query(&console).await;
    Mock::given(method("GET"))
        .and(path(format!("/definition/query/{NAME}/1.2.0")))
        .respond_with(ResponseTemplate::new(207).set_body_raw(
            fixture("copies.json").expect("a fixture"),
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let sent = console
        .app
        .post(format!("/stored-queries/{NAME}/1.2.0/send-again"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    sent.assert_redirect_to(format!("/stored-queries/{NAME}?version=1.2.0"));
    let flashed = sent
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the action's outcome is kept for the next page");
    let page = console
        .app
        .get(format!("/stored-queries/{NAME}?version=1.2.0"))
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("action.kind", "noAdmin")
        .equals("offers.value.admin", false);
}

#[tokio::test]
async fn a_refused_send_again_returns_its_failure() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    serve_stored_query(&console).await;
    Mock::given(method("GET"))
        .and(path(format!("/definition/query/{NAME}/1.2.0")))
        .respond_with(ResponseTemplate::new(207).set_body_raw(
            fixture("copies.json").expect("a fixture"),
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(409).set_body_raw(
            r#"{"code":"read-only","message":"the registry is read-only"}"#,
            "application/json",
        ))
        .mount(&admin)
        .await;
    let sent = console
        .app
        .post(format!("/stored-queries/{NAME}/1.2.0/send-again"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    sent.assert_redirect();
    let flashed = sent
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the action's outcome is kept for the next page");
    let page = console
        .app
        .get(format!("/stored-queries/{NAME}?version=1.2.0"))
        .cookie(SESSION_COOKIE, &session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await;
    page.assert_inertia()
        .equals("action.kind", "refused")
        .equals("action.status", 409)
        .equals("action.code", "read-only")
        .equals("offers.value.admin", true);
}

#[tokio::test]
async fn a_new_version_is_put_as_its_aql_and_sent_to_every_member() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("PUT"))
        .and(path(format!("/definition/query/{NAME}/1.3.0")))
        .and(header("content-type", "text/plain"))
        .and(body_string(AQL))
        .and(names_every_member)
        .respond_with(ResponseTemplate::new(207).set_body_raw(
            fixture("copies.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    console
        .app
        .post("/stored-queries/new")
        .json(json!({ "name": NAME, "version": "1.3.0", "aql": AQL, "distribute": true }))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to(format!("/stored-queries/{NAME}?version=1.3.0"));
}

#[tokio::test]
async fn a_new_version_kept_at_the_registry_names_no_member() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("PUT"))
        .and(path(format!("/definition/query/{NAME}/1.3.0")))
        .and(|request: &wiremock::Request| {
            !request.headers.contains_key("openEHR-federation-endpoint")
        })
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&console.gateway)
        .await;
    console
        .app
        .post("/stored-queries/new")
        .json(json!({ "name": NAME, "version": "1.3.0", "aql": AQL, "distribute": false }))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to(format!("/stored-queries/{NAME}?version=1.3.0"));
}

#[tokio::test]
async fn a_version_the_gateway_refuses_draws_the_form_with_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("PUT"))
        .and(path(format!("/definition/query/{NAME}/1.2.0")))
        .respond_with(ResponseTemplate::new(409).set_body_raw(
            r#"{"code":"version-exists","message":"the version is held"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/stored-queries/new")
        .json(json!({ "name": NAME, "version": "1.2.0", "aql": AQL }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("StoredQueries/New")
        .equals("failure.kind", "refused")
        .equals("failure.status", 409)
        .equals("failure.code", "version-exists");
}

#[tokio::test]
async fn a_form_with_a_bad_name_version_or_no_aql_asks_the_gateway_nothing() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/stored-queries/new")
        .json(json!({ "name": "org/example", "version": "one", "aql": "  " }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("problems.name", "nameInvalid")
        .equals("problems.version", "versionInvalid")
        .equals("problems.aql", "aqlRequired")
        .missing("failure.kind");
}

#[tokio::test]
async fn the_form_for_a_held_name_names_its_newest_version() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    serve_stored_query(&console).await;
    let page = console
        .app
        .get(format!("/stored-queries/new?name={NAME}"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("StoredQueries/New")
        .equals("name", NAME)
        .equals("newest", "1.2.0")
        .equals("offers.value.fanOut", true);
}

#[tokio::test]
async fn the_registry_asks_with_the_operators_token_and_a_full_page() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("GET"))
        .and(path(format!("/operator/stored-queries/{NAME}")))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("stored-query.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    console
        .app
        .get(format!("/stored-queries/new?name={NAME}"))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_ok();
}
