// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Queries pages over a `wiremock` gateway: the log and a query's record
//! read the gateway's query record, the console runs a query through the
//! ITS-REST face with the query in the body, and each refusal is drawn as
//! its failure, never as an empty page.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's form and the gateway's query body as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

use crate::support::{ACCESS, Console, FIXTURE_QUERY_ID, SESSION_COOKIE, fixture};

/// An invented `ehr_id` a query parameter carries, which no address shows.
const PARAMETER_EHR_ID: &str = "4a1f7c3e-9b2d-4e6a-8c5f-0d3b7e9a1c64";

/// The AQL the console's tests run.
const AQL: &str =
    "SELECT c/name/value FROM EHR e CONTAINS COMPOSITION c WHERE e/ehr_id/value = $ehr_id";

#[tokio::test]
async fn the_log_forwards_its_filters_and_draws_the_page() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/queries"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(query_param("result", "partial"))
        .and(query_param("search", "ward"))
        .and(query_param("offset", "25"))
        .and(query_param("limit", "25"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("queries.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/queries?result=partial&search=ward&page=2")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Queries/Index")
        .equals("log.state", "read")
        .has_count("log.value.rows", 5)
        .equals("log.value.rows.1.result", "partial")
        .equals("log.value.rows.1.answered", 2)
        .equals("log.value.rows.1.inScope", 3)
        .equals("log.value.summary.results.timed-out", 4)
        .equals("filters.result", "partial")
        .equals("filters.page", 2);
}

#[tokio::test]
async fn the_log_of_one_node_forwards_its_node() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/queries"))
        .and(query_param("node", "node-c"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("queries.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/queries?node=node-c")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("log.state", "read")
        .equals("filters.node", "node-c")
        .equals("filters.page", 1);
}

#[tokio::test]
async fn a_result_that_is_none_of_the_five_is_refused() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console
        .app
        .get("/queries?result=lost")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_status(422);
}

#[tokio::test]
async fn a_refused_log_is_drawn_as_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/queries"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/queries")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("log.state", "failed")
        .equals("log.failure.kind", "forbidden")
        .equals("log.failure.status", 403)
        .missing("log.value");
}

#[tokio::test]
async fn a_query_record_shows_each_member() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get(format!("/queries/{FIXTURE_QUERY_ID}"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Queries/Show")
        .equals("detail.state", "read")
        .equals(
            "detail.value.query.stored.name",
            "org.example::blood_pressure_latest",
        )
        .equals("detail.value.budgetMs", 15000)
        .has_count("detail.value.nodes", 3)
        .equals("detail.value.nodes.1.latencyMs", 341);
}

#[tokio::test]
async fn a_query_the_record_does_not_hold_is_drawn_as_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/queries/no-such-query"))
        .respond_with(ResponseTemplate::new(404).set_body_raw(
            r#"{"code":"not-found","message":"no query has that id"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/queries/no-such-query")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("detail.state", "failed")
        .equals("detail.failure.kind", "refused")
        .equals("detail.failure.status", 404)
        .equals("detail.failure.code", "not-found");
}

#[tokio::test]
async fn a_path_that_is_no_query_id_is_not_found() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console
        .app
        .get("/queries/a.b")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_status(404);
}

#[tokio::test]
async fn the_console_runs_aql_in_the_body_with_the_chosen_options() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .and(path("/query/aql"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(|request: &wiremock::Request| {
            // NOTE: §8.4: the endpoint list is one field line, so it is compared as written.
            request
                .headers
                .get("openEHR-federation-endpoint")
                .and_then(|value| value.to_str().ok())
                == Some("node-a-pub, node-b-pub")
        })
        .and(header("openEHR-federation-dedup", "version-identity"))
        .and(header("openEHR-federation-completeness", "partial"))
        .and(body_partial_json(json!({
            "q": AQL,
            "query_parameters": { "ehr_id": PARAMETER_EHR_ID },
        })))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-request-id", FIXTURE_QUERY_ID)
                .set_body_raw(
                    fixture("result-set.json").expect("a fixture"),
                    "application/json",
                ),
        )
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/queries/run")
        .json(json!({
            "kind": "aql",
            "aql": AQL,
            "parameters": [{ "name": "$ehr_id", "value": PARAMETER_EHR_ID }],
            "endpoints": ["node-a-pub", "node-b-pub"],
            "dedup": "version-identity",
            "partial": true,
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Queries/Run")
        .equals("answer.state", "read")
        .equals("answer.value.queryId", FIXTURE_QUERY_ID)
        .equals("answer.value.complete", false)
        .has_count("answer.value.rows", 4)
        .equals("answer.value.columns.1", "systolic")
        .has_count("answer.value.nodes", 3)
        .equals("answer.value.nodes.2.status", "time-out")
        .equals("choices.state", "read")
        .has_count("choices.value.endpoints", 3);
}

#[tokio::test]
async fn the_console_runs_a_stored_query_at_its_version() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .and(path("/query/org.example::blood_pressure_latest/1.0.2"))
        .and(body_partial_json(
            json!({ "query_parameters": { "ehr_id": PARAMETER_EHR_ID } }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("result-set.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/queries/run")
        .json(json!({
            "kind": "stored",
            "name": "org.example::blood_pressure_latest",
            "version": "1.0.2",
            "parameters": [{ "name": "ehr_id", "value": PARAMETER_EHR_ID }],
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("answer.state", "read")
        .equals("answer.value.queryId", serde_json::Value::Null);
}

#[tokio::test]
async fn a_refused_query_is_drawn_with_its_status_and_code() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .and(path("/query/aql"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"code":"aql-invalid","message":"the query does not parse"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/queries/run")
        .json(json!({ "kind": "aql", "aql": AQL }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("answer.state", "failed")
        .equals("answer.failure.kind", "refused")
        .equals("answer.failure.status", 400)
        .equals("answer.failure.code", "aql-invalid");
}

#[tokio::test]
async fn an_answer_without_its_federation_record_is_unreadable() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .and(path("/query/aql"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(r#"{"q":"SELECT 1","rows":[[1]]}"#, "application/json"),
        )
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/queries/run")
        .json(json!({ "kind": "aql", "aql": AQL }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("answer.state", "failed")
        .equals("answer.failure.kind", "unreadable");
}

#[tokio::test]
async fn a_form_without_its_query_asks_the_gateway_nothing() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/queries/run")
        .json(json!({
            "kind": "stored",
            "name": "org/example",
            "version": "one",
            "parameters": [{ "name": "a b", "value": "x" }],
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("problems.name", "nameRequired")
        .equals("problems.version", "versionInvalid")
        .equals("problems.parameters", "parameterInvalid")
        .missing("answer");
}

#[tokio::test]
async fn the_overview_shows_the_query_figures_and_the_recent_queries() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    page.assert_inertia()
        .equals("overview.queries.state", "read")
        .equals("overview.queries.value.summary.queries", 925)
        .equals("overview.queries.value.summary.medianMs", 412)
        .has_count("overview.queries.value.summary.hourly", 24)
        .has_count("overview.queries.value.recent", 5);
}

#[tokio::test]
async fn a_refused_query_record_leaves_the_rest_of_the_overview() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/queries"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&console.gateway)
        .await;
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    page.assert_inertia()
        .equals("overview.queries.state", "failed")
        .equals("overview.queries.failure.status", 503)
        .equals("overview.deployment.state", "read");
}

#[tokio::test]
async fn the_form_as_the_browser_posts_it_runs_with_its_blank_fields_left_out() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("POST"))
        .and(path("/query/aql"))
        .and(body_partial_json(
            json!({ "q": AQL, "query_parameters": {} }),
        ))
        .and(|request: &wiremock::Request| {
            !request.headers.contains_key("openEHR-federation-endpoint")
                && !request.headers.contains_key("openEHR-federation-dedup")
                && !request
                    .headers
                    .contains_key("openEHR-federation-completeness")
        })
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("result-set.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .post("/queries/run")
        .json(json!({
            "kind": "aql",
            "aql": AQL,
            "name": "",
            "version": "",
            "parameters": [{ "name": "", "value": "" }],
            "endpoints": [],
            "dedup": "",
            "partial": false,
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia().equals("answer.state", "read");
}

/// Version `patch` of an invented stored query, as the gateway lists it.
fn stored(patch: usize) -> serde_json::Value {
    json!({
        "name": "org.example::wide",
        "type": "AQL",
        "version": format!("1.0.{patch}"),
        "saved": "2026-12-02T10:15:00Z",
        "q": "SELECT e/ehr_id/value FROM EHR e",
        "owner": "store",
    })
}

#[tokio::test]
async fn the_console_offers_every_stored_query_past_the_first_page() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    for (offset, versions) in [("0", 0..100), ("100", 100..101)] {
        Mock::given(method("GET"))
            .and(path("/operator/stored-queries"))
            .and(query_param("offset", offset))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "items": versions.map(stored).collect::<Vec<_>>(),
                "offset": offset.parse::<u64>().expect("a number"),
                "total": 101,
                "replica": "replica-1",
            })))
            .with_priority(1)
            .mount(&console.gateway)
            .await;
    }
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/queries/run")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("stored.state", "read")
        .has_count("stored.value", 101)
        .equals("stored.value.100.version", "1.0.100");
}
