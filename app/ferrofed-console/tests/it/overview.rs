// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Overview over a `wiremock` gateway: the operator's own token goes to
//! the gateway, each read stands alone, and no incident's `ehr_id` or
//! description reaches the page.

use laravel::testing::MakesHttpRequests as _;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::support::{ACCESS, Console, FIXTURE_EHR_ID, SESSION_COOKIE, fixture, refusal};

#[tokio::test]
async fn the_overview_reads_the_gateway_with_the_operators_token() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/deployment"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("deployment.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    page.assert_inertia()
        .component("Overview")
        .equals("overview.deployment.state", "read")
        .equals("overview.deployment.value.version", "0.0.27")
        .equals("overview.deployment.value.production", true)
        .equals("overview.configuration.state", "failed")
        .equals("overview.configuration.failure.kind", "noAdmin");
}

#[tokio::test]
async fn the_federation_joins_the_self_description_and_the_dependency_report() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    let page = page.assert_inertia();
    page.equals("overview.federation.state", "read")
        .has_count("overview.federation.value.organisations", 2)
        .equals("overview.federation.value.organisations.0.id", "org-a")
        .equals(
            "overview.federation.value.organisations.1.health",
            "unreachable",
        )
        .equals("overview.storedQueries.value", 5);
}

#[tokio::test]
async fn an_open_incident_is_shown_without_its_ehr_id_or_description() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    page.assert_inertia()
        .has_count("overview.incidents.value.open", 2)
        .equals("overview.incidents.value.open.0.kind", "EhrIdCollision");
    page.assert_dont_see(FIXTURE_EHR_ID);
    page.assert_dont_see("an ehr_id answered by two nodes");
}

#[tokio::test]
async fn a_refused_read_is_drawn_as_its_failure_beside_the_others() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/incidents"))
        .respond_with(refusal(403, "scope-insufficient"))
        .mount(&console.gateway)
        .await;
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    page.assert_inertia()
        .equals("overview.incidents.state", "failed")
        .equals("overview.incidents.failure.kind", "forbidden")
        .equals("overview.incidents.failure.status", 403)
        .equals("overview.deployment.state", "read");
}

#[tokio::test]
async fn an_unreachable_gateway_fails_every_part_and_still_draws_the_page() {
    let console = Console::unreachable().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    page.assert_inertia()
        .equals("overview.federation.state", "failed")
        .equals("overview.federation.failure.kind", "unreachable")
        .equals("overview.deployment.state", "failed");
}
