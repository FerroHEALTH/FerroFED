// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Services pages over a `wiremock` gateway: every service of the
//! dependency report and one service, each read with the operator's own
//! token. A refusal is drawn as its failure, never as an empty list.

use laravel::testing::MakesHttpRequests as _;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::support::{ACCESS, Console, SESSION_COOKIE};

/// Mounts a dependency report refused with `status`.
async fn refuse_report(console: &Console, status: u16) {
    Mock::given(method("GET"))
        .and(path("/operator/dependencies"))
        .respond_with(ResponseTemplate::new(status).set_body_raw(
            r#"{"code":"forbidden","message":"no operator scope"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
}

#[tokio::test]
async fn the_services_list_every_service_of_the_report_by_key() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/dependencies"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            crate::support::fixture("dependencies.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/services")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Services/Index")
        .equals("services.state", "read")
        .equals("services.value.replica", "replica-1")
        .has_count("services.value.services", 8)
        .equals("services.value.services.0.key", "audit_feed")
        .equals("services.value.services.2.key", "audit_repository")
        .equals("services.value.services.1.key", "audit_read_back")
        .equals("services.value.services.1.health", "degraded")
        .equals("services.value.services.1.fault", "read-back-unreached")
        .equals("services.value.services.3.key", "consent")
        .equals("services.value.services.4.key", "demographics")
        .equals("services.value.services.4.health", "notProbed")
        .equals("services.value.services.5.key", "directory")
        .equals("services.value.services.5.fault", "registry-invalid");
    page.assert_dont_see("node-a-pub");
}

#[tokio::test]
async fn a_service_shows_its_state_its_fault_and_the_replica() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/services/directory")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Services/Show")
        .equals("id", "directory")
        .equals("observed.state", "read")
        .equals("observed.value.replica", "replica-1")
        .equals("observed.value.service.health", "degraded")
        .equals("observed.value.service.fault", "registry-invalid");
}

#[tokio::test]
async fn a_key_the_report_does_not_name_is_drawn_as_not_found() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    for key in ["mailer", "directory_fault"] {
        let page = console
            .app
            .get(format!("/services/{key}"))
            .cookie(SESSION_COOKIE, &session)
            .await;
        page.assert_ok();
        page.assert_inertia()
            .component("Services/Show")
            .equals("observed.state", "read")
            .equals("observed.value.service", serde_json::Value::Null);
    }
}

#[tokio::test]
async fn a_path_that_is_no_service_key_is_not_found() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    for at in ["/services/Directory", "/services/_x", "/services/a-b"] {
        console
            .app
            .get(at)
            .cookie(SESSION_COOKIE, &session)
            .await
            .assert_status(404);
    }
}

#[tokio::test]
async fn a_refused_report_is_drawn_as_its_failure_on_both_pages() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    refuse_report(&console, 403).await;
    for (at, part) in [
        ("/services", "services"),
        ("/services/resolver", "observed"),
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
async fn a_report_the_gateway_fails_is_drawn_as_refused() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    refuse_report(&console, 503).await;
    let page = console
        .app
        .get("/services")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("services.failure.kind", "refused")
        .equals("services.failure.status", 503);
}

#[tokio::test]
async fn an_unreadable_report_is_drawn_as_unreadable() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/dependencies"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(r#"{"endpoints":"none"}"#, "application/json"),
        )
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/services")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("services.failure.kind", "unreadable")
        .missing("services.value");
}

#[tokio::test]
async fn an_unreachable_gateway_is_drawn_as_unreachable() {
    let console = Console::unreachable().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console
        .app
        .get("/services/resolver")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("observed.failure.kind", "unreachable")
        .missing("observed.value");
}
