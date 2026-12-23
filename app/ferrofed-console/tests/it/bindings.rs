// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The page of a binding section over a `wiremock` gateway: a form nobody
//! changed saves the section it was drawn from and no secret, a new secret
//! goes to the gateway once and never comes back, and a section the file
//! provides is never changed.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's forms and the gateway's bodies as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::{Value, json};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer};

use crate::membership::{followed, managed, resources_with, saved};
use crate::support::{SESSION_COOKIE, refusal};

/// The settings the gateway holds of the section.
const SETTINGS: &str = r#"{ base_url = "https://resolver.example.org/fhir", retries = 2, nodes = ["node-a", "node-b"], oauth2 = { client_id = "ferrofed" } }"#;

/// A secret value the tests make up.
const SECRET: &str = "synthetic-secret-value-11";

/// Adds the section `[pixm]` of `owner` to `resources`.
fn pixm(resources: &mut Value, owner: &str) {
    let mut section = json!({
        "resource": { "binding": "pixm" },
        "owner": owner,
        "secrets": [{ "key": "oauth2.client_secret", "reference": "/run/secrets/synthetic-reference" }]
    });
    if owner == "console" {
        section["state"] = json!("running");
        section["settings"] = json!(SETTINGS);
    }
    resources["sections"]
        .as_array_mut()
        .expect("sections")
        .push(section);
}

/// The form of the section, nothing changed.
fn untouched() -> Value {
    json!({
        "base": 4,
        "settings": [
            { "key": "base_url", "value": "https://resolver.example.org/fhir" },
            { "key": "retries", "value": "2" },
            { "key": "nodes", "value": r#"["node-a", "node-b"]"# },
            { "key": "oauth2.client_id", "value": "ferrofed" }
        ],
        "secrets": [{ "key": "oauth2.client_secret", "mode": "keep", "value": "", "file": "" }],
        "reason": "More tries"
    })
}

/// The body of the one section the console saved.
async fn saved_section(admin: &MockServer) -> Value {
    let requests = admin.received_requests().await.expect("the requests");
    let mut bodies = requests
        .iter()
        .filter(|request| request.method == "PUT")
        .map(|request| request.body_json().expect("a JSON body"));
    let body = bodies.next().expect("one save");
    assert_eq!(None, bodies.next(), "one save");
    body
}

/// `text` as the table it writes.
fn table(text: &Value) -> toml::Table {
    toml::from_str(&format!("held = {}", text.as_str().expect("text"))).expect("a table")
}

#[tokio::test]
async fn the_page_draws_each_setting_and_no_secret_reference() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, |held| pixm(held, "console")).await;
    let page = console
        .app
        .get("/resources/bindings/pixm")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Resources/Binding")
        .equals("binding.value.base", 4)
        .equals("binding.value.settings.1.key", "retries")
        .equals("binding.value.settings.1.value", "2")
        .equals("binding.value.settings.3.key", "oauth2.client_id")
        .equals("binding.value.secrets.0", "oauth2.client_secret");
    page.assert_dont_see("synthetic-reference");
}

#[tokio::test]
async fn a_form_nobody_changed_saves_the_section_as_it_was() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, |held| pixm(held, "console")).await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/bindings/pixm"))
        .respond_with(saved())
        .mount(&admin)
        .await;
    console
        .app
        .post("/resources/bindings/pixm")
        .json(untouched())
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to("/resources");
    let body = saved_section(&admin).await;
    assert_eq!(table(&json!(SETTINGS)), table(&body["settings"]));
    assert_eq!(None, body.get("secrets"), "a kept secret is not named");
    assert_eq!(json!(4), body["base"]);
}

#[tokio::test]
async fn a_new_secret_goes_to_the_gateway_and_never_to_the_page() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, |held| pixm(held, "console")).await;
    Mock::given(method("PUT"))
        .respond_with(refusal(409, "secret-store-unavailable"))
        .mount(&admin)
        .await;
    let mut form = untouched();
    form["secrets"][0] =
        json!({ "key": "oauth2.client_secret", "mode": "value", "value": SECRET, "file": "" });
    let page = console
        .app
        .post("/resources/bindings/pixm")
        .json(form)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("failure.code", "secret-store-unavailable");
    page.assert_dont_see(SECRET);
    assert_eq!(
        json!([{ "key": "oauth2.client_secret", "value": SECRET }]),
        saved_section(&admin).await["secrets"]
    );
}

#[tokio::test]
async fn a_form_that_is_wrong_names_its_rows_and_saves_nothing() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, |held| pixm(held, "console")).await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    let mut form = untouched();
    form["settings"][1]["value"] = json!("many");
    form["secrets"]
        .as_array_mut()
        .expect("secrets")
        .push(json!({ "key": "tls.client_identity", "mode": "file", "value": "", "file": "relative.pem" }));
    form["reason"] = json!("");
    let page = console
        .app
        .post("/resources/bindings/pixm")
        .json(form)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia().equals(
        "problems",
        json!({
            "reason": "reasonRequired",
            "secrets.1.value": "secretInvalid",
            "settings.1.value": "settingValueInvalid"
        }),
    );
}

#[tokio::test]
async fn a_section_nobody_provides_is_added() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/bindings/localization"))
        .respond_with(saved())
        .mount(&admin)
        .await;
    let page = console
        .app
        .get("/resources/bindings/localization")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("binding.value.owner", Value::Null)
        .equals("binding.value.path", "federation.localization");
    let response = console
        .app
        .post("/resources/bindings/localization")
        .json(json!({
            "base": 4,
            "settings": [{ "key": "on_failure", "value": "refuse" }],
            "secrets": [],
            "reason": "Refuse"
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    response.assert_redirect_to("/resources");
    let page = followed(&console, &session, &response, "/resources").await;
    page.assert_inertia().equals("saved.change", "added");
    assert_eq!(
        table(&json!(r#"{ on_failure = "refuse" }"#)),
        table(&saved_section(&admin).await["settings"])
    );
}

#[tokio::test]
async fn a_section_the_file_provides_is_shown_and_never_changed() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, |held| pixm(held, "file")).await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    console
        .app
        .get("/resources/bindings/pixm")
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_inertia()
        .equals("binding.value.owner", "file");
    console
        .app
        .post("/resources/bindings/pixm")
        .json(untouched())
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_status(409);
}

#[tokio::test]
async fn a_removal_names_the_revision_and_the_reason() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, |held| pixm(held, "console")).await;
    Mock::given(method("POST"))
        .and(path("/admin/config/bindings/pixm/remove"))
        .and(body_json(json!({ "base": 4, "reason": "No longer used" })))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    console
        .app
        .delete("/resources/bindings/pixm")
        .json(json!({ "base": 4, "reason": "No longer used" }))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to("/resources");
}

#[tokio::test]
async fn a_path_that_names_no_section_is_not_found() {
    let (console, _admin, session) = managed().await;
    console
        .app
        .get("/resources/bindings/auth")
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_status(404);
}
