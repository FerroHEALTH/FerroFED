// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Topology page over a `wiremock` gateway: the callers, the gateway, every
//! organisation with its nodes, and every service, each read with the
//! operator's own token. A refused read is drawn as its part's failure,
//! never as an empty graph.

use laravel::testing::MakesHttpRequests as _;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::support::{Console, SESSION_COOKIE};

#[tokio::test]
async fn the_topology_draws_every_organisation_node_and_service() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/topology")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Topology")
        .equals("topology.state", "read")
        .equals("topology.value.federation", "example-federation")
        .equals("topology.value.replica", "replica-1")
        .has_count("topology.value.organisations", 2)
        .equals("topology.value.organisations.0.id", "org-a")
        .equals("topology.value.organisations.1.name", "Example Clinic B")
        .equals("topology.value.organisations.1.health", "unreachable")
        .has_count("topology.value.organisations.1.nodes", 2)
        .equals("topology.value.organisations.1.nodes.0.id", "node-b")
        .equals("topology.value.organisations.1.nodes.0.times.p50Ms", 310)
        .equals("topology.value.organisations.1.nodes.1.id", "node-c")
        .equals(
            "topology.value.organisations.1.nodes.1.health",
            "unreachable",
        )
        .missing("topology.value.organisations.1.nodes.0.series")
        .equals("services.state", "read")
        .has_count("services.value.services", 8);
}

#[tokio::test]
async fn a_refused_node_report_fails_the_graph_and_keeps_the_services() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/nodes"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/topology")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Topology")
        .equals("topology.state", "failed")
        .equals("topology.failure.kind", "forbidden")
        .equals("topology.failure.status", 403)
        .missing("topology.value")
        .equals("services.state", "read");
}

#[tokio::test]
async fn the_topology_carries_every_declared_issuer_as_a_caller_with_its_queries_of_the_day() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/topology")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Topology")
        .equals("topology.value.times.p50Ms", 412)
        .equals("topology.value.times.p95Ms", 1840)
        .equals("topology.value.callers.state", "read")
        .has_count("topology.value.callers.value", 4)
        .equals(
            "topology.value.callers.value.0.iss",
            "https://smart.example.org",
        )
        .equals("topology.value.callers.value.0.role", "persons")
        .equals("topology.value.callers.value.0.queries", 700)
        .equals("topology.value.callers.value.1.role", "patients")
        .equals("topology.value.callers.value.1.queries", 140)
        .equals("topology.value.callers.value.2.contactPoint", true)
        .equals("topology.value.callers.value.2.queries", 85)
        .equals("topology.value.callers.value.3.queries", 0)
        .missing("topology.value.callers.value.0.token")
        .missing("topology.value.callers.value.0.subject")
        .missing("topology.value.callers.value.0.audience");
}

#[tokio::test]
async fn a_refused_trust_read_fails_the_callers_and_keeps_the_graph() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/trust"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/topology")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Topology")
        .equals("topology.state", "read")
        .equals("topology.value.callers.state", "failed")
        .equals("topology.value.callers.failure.kind", "forbidden")
        .has_count("topology.value.organisations", 2);
}

#[tokio::test]
async fn a_refused_query_record_leaves_the_callers_without_a_count() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/queries"))
        .respond_with(ResponseTemplate::new(503).set_body_raw(
            r#"{"code":"unavailable","message":"the record is not ready"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/topology")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Topology")
        .equals("topology.value.callers.state", "read")
        .has_count("topology.value.callers.value", 4)
        .equals("topology.value.times", serde_json::Value::Null)
        .equals(
            "topology.value.callers.value.0.queries",
            serde_json::Value::Null,
        );
}
