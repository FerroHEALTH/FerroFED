// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Consent page over a `wiremock` gateway: the consent pre-filter's
//! decisions from the operator surface, a page at a time with the filters
//! the address carries, and the settings that decide what callers learn
//! from the running configuration and the resources report on the admin
//! listener. Each part that fails is drawn as its failure beside the other.

use laravel::testing::MakesHttpRequests as _;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::{ACCESS, Console, SESSION_COOKIE, fixture};

/// Answers the running configuration and the resources report on `admin`
/// with their fixtures.
async fn reports_on(admin: &MockServer) {
    for (report, name) in [
        ("/admin/config/running", "running.json"),
        ("/admin/config/resources", "resources.json"),
    ] {
        Mock::given(method("GET"))
            .and(path(report))
            .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(fixture(name).expect("a fixture"), "application/json"),
            )
            .mount(admin)
            .await;
    }
}

#[tokio::test]
async fn the_page_draws_the_decisions_and_the_settings() {
    let admin = MockServer::start().await;
    reports_on(&admin).await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/consent")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Consent/Index")
        .equals("decisions.state", "read")
        .has_count("decisions.value.rows", 6)
        .equals("decisions.value.rows.0.outcome", "refused")
        .equals("decisions.value.rows.0.client", "ward-portal")
        .has_count("decisions.value.rows.0.nodes", 3)
        .equals("decisions.value.asked", 1467)
        .equals("decisions.value.outcomes.excluded", 41)
        .equals("decisions.value.nodesExcluded", 52)
        .equals("decisions.value.replica", "replica-1")
        .equals("settings.state", "read")
        .equals("settings.value.revision", 3)
        .equals("settings.value.disclose.value", false)
        .equals("settings.value.disclose.source", "runtime")
        .equals("settings.value.emergency.value", "apply")
        .equals("settings.value.purposes.value.0", "ETREAT")
        .equals("settings.value.approval", true)
        .equals("filters.page", 1);
}

#[tokio::test]
async fn the_page_forwards_its_filters() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/consent"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(query_param("outcome", "excluded"))
        .and(query_param("search", "6d2a"))
        .and(query_param("client", "gp-desktop"))
        .and(query_param("offset", "25"))
        .and(query_param("limit", "25"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("consent.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/consent?outcome=excluded&search=+6d2a+&client=gp-desktop&page=2")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("decisions.state", "read")
        .equals("filters.outcome", "excluded")
        .equals("filters.search", "6d2a")
        .equals("filters.client", "gp-desktop")
        .equals("filters.page", 2);
}

#[tokio::test]
async fn an_outcome_that_is_none_of_the_three_is_refused() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console
        .app
        .get("/consent?outcome=lost")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_status(422);
}

#[tokio::test]
async fn a_refused_record_and_no_admin_listener_are_each_drawn_as_their_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/consent"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/consent")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("decisions.state", "failed")
        .equals("decisions.failure.status", 403)
        .equals("decisions.failure.code", "forbidden")
        .equals("settings.state", "failed")
        .equals("settings.failure.kind", "noAdmin");
}
