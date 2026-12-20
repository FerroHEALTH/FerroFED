// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Settings page over a `wiremock` gateway: the running configuration
//! by section with the newest revision from the resources report, and the
//! save of the changed settings as a revision on the admin listener. A
//! secret is never drawn, a refusal is drawn as its failure, and a form
//! that says nothing to save asks the gateway nothing.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's forms and the gateway's bodies as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::membership::{followed, managed, refusal, saved};
use crate::support::{ACCESS, SESSION_COOKIE, fixture};

/// The page.
const SETTINGS: &str = "/settings";

/// Answers the running configuration on `admin` with its fixture.
async fn running_on(admin: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/admin/config/running"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("running.json").expect("a fixture"),
            "application/json",
        ))
        .mount(admin)
        .await;
}

#[tokio::test]
async fn the_page_draws_the_settings_by_section() {
    let (console, admin, session) = managed().await;
    running_on(&admin).await;
    let page = console
        .app
        .get(SETTINGS)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Settings/Index")
        .equals("settings.state", "read")
        .equals("settings.value.managed", true)
        .equals("settings.value.running", 3)
        .equals("settings.value.base", 4)
        .has_count("settings.value.sections", 7)
        .equals("settings.value.sections.0.section", "federation")
        .equals(
            "settings.value.sections.0.settings.0.key",
            "federation.per_node_timeout",
        )
        .equals("settings.value.sections.0.settings.0.kind", "text")
        .equals("settings.value.sections.0.settings.0.value", "4s")
        .equals("settings.value.sections.0.settings.0.source", "runtime")
        .equals("settings.value.sections.0.settings.3.kind", "flag")
        .equals("settings.value.sections.1.settings.2.next", "2000")
        .equals("settings.value.sections.2.approval", true)
        .equals("settings.value.sections.3.settings.1.kind", "secret")
        .equals(
            "settings.value.sections.3.settings.1.value",
            serde_json::Value::Null,
        )
        .equals(
            "settings.value.sections.3.settings.1.secret.reference",
            "/run/secrets/store-url",
        )
        .equals("settings.value.sections.4.settings.1.kind", "whole")
        .equals("settings.value.sections.4.settings.1.editable", false)
        .equals("settings.value.sections.6.settings.0.editable", false)
        .equals("saved", serde_json::Value::Null)
        .equals("action", serde_json::Value::Null);
}

#[tokio::test]
async fn a_failed_read_is_drawn_as_its_failure() {
    let (console, admin, session) = managed().await;
    Mock::given(method("GET"))
        .and(path("/admin/config/running"))
        .respond_with(refusal(503, "unavailable"))
        .mount(&admin)
        .await;
    let page = console
        .app
        .get(SETTINGS)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("settings.state", "failed")
        .equals("settings.failure.kind", "refused")
        .equals("settings.failure.status", 503);
}

#[tokio::test]
async fn a_save_sends_the_changed_settings_as_a_revision() {
    let (console, admin, session) = managed().await;
    running_on(&admin).await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/settings"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(body_json(json!({
            "base": 4,
            "reason": "Slower nodes",
            "settings": { "federation.per_node_timeout": "5s", "federation.best_effort": "false" }
        })))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    let response = console
        .app
        .put(SETTINGS)
        .json(json!({
            "base": 4,
            "reason": " Slower nodes ",
            "settings": { "federation.per_node_timeout": "5s", "federation.best_effort": "false" }
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    response.assert_redirect_to(SETTINGS);
    let page = followed(&console, &session, &response, SETTINGS).await;
    page.assert_inertia()
        .equals("saved.revision", 5)
        .equals("saved.change", "edited")
        .equals("action", serde_json::Value::Null);
}

#[tokio::test]
async fn a_refused_save_is_drawn_as_its_failure() {
    let (console, admin, session) = managed().await;
    running_on(&admin).await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/settings"))
        .respond_with(refusal(409, "revision-stale"))
        .expect(1)
        .mount(&admin)
        .await;
    let response = console
        .app
        .put(SETTINGS)
        .json(json!({
            "base": 4,
            "reason": "Slower nodes",
            "settings": { "federation.per_node_timeout": "5s" }
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    response.assert_redirect_to(SETTINGS);
    let page = followed(&console, &session, &response, SETTINGS).await;
    page.assert_inertia()
        .equals("action.kind", "refused")
        .equals("action.status", 409)
        .equals("action.code", "revision-stale")
        .equals("saved", serde_json::Value::Null);
}

#[tokio::test]
async fn a_form_that_does_not_say_what_to_save_asks_the_gateway_nothing() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    let change = json!({ "federation.per_node_timeout": "5s" });
    for form in [
        json!({ "base": 4, "reason": " ", "settings": change }),
        json!({ "base": 4, "reason": "x".repeat(1001), "settings": change }),
        json!({ "base": 4, "reason": "Slower nodes", "settings": {} }),
        json!({ "base": 0, "reason": "Slower nodes", "settings": change }),
    ] {
        let refused = console
            .app
            .put(SETTINGS)
            .json(form)
            .cookie(SESSION_COOKIE, &session)
            .await;
        refused.assert_status(422);
    }
}
