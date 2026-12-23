// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! An endpoint's onward credentials and an organisation's routes over a
//! `wiremock` gateway: the organisation and node pages carry the
//! credentials of their endpoints with their secrets named by key alone,
//! the organisation's page carries the `creating_system_id` routes to its
//! nodes, and the credentials sheet saves and removes a section the console
//! owns as a revision. Each refusal is drawn as its failure.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's forms and the gateway's bodies as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer};

use crate::membership::{followed, managed, saved};
use crate::support::{ACCESS, Console, SESSION_COOKIE, refusal};

/// The page the sheet opens on, as the browser names it in `Referer`.
const ORGANISATION: &str = "/organisations/org-b";

/// The secret value a test sets, which must never come back.
const SECRET: &str = "synthetic-client-secret-4711";

/// The sheet's form for OAuth 2.0 with a new secret value.
fn oauth(secret: &str) -> serde_json::Value {
    json!({
        "method": "oauth",
        "server": "https://auth.example.org/",
        "clientId": "ferrofed-gateway-2",
        "scope": "system/*.read",
        "certificateBound": true,
        "user": "",
        "secret": secret,
        "secretValue": SECRET,
        "secretFile": "",
        "reason": "Rotate the client"
    })
}

#[tokio::test]
async fn an_organisation_carries_its_endpoints_credentials_and_routes() {
    let (console, _admin, session) = managed().await;
    let page = console
        .app
        .get(ORGANISATION)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("credentials.state", "read")
        .equals("credentials.value.0.endpoint", "node-b-pub")
        .equals("credentials.value.0.owner", "console")
        .equals("credentials.value.0.state", "running")
        .equals("credentials.value.0.settings.method", "oauth")
        .equals(
            "credentials.value.0.settings.server",
            "https://auth.example.org/",
        )
        .equals("credentials.value.0.settings.clientId", "ferrofed-gateway")
        .equals("credentials.value.0.settings.scope", "system/*.read")
        .equals(
            "credentials.value.0.secrets.0",
            "credentials.oauth.client_secret",
        )
        .missing("credentials.value.1")
        .equals("routes.state", "read")
        .equals("routes.value.0.creatingSystemId", "cdr-b.example.org")
        .equals("routes.value.0.source", "member")
        .equals("routes.value.2.creatingSystemId", "his-b.example.org")
        .equals("routes.value.2.endpoint", "node-b-pub")
        .equals("routes.value.3.node", "node-c")
        .equals("routes.value.3.source", "learned")
        .missing("routes.value.4")
        .equals(
            "organisation.value.1.1.endpoints.0.url",
            "https://cdr-b.example.org/openehr/v1",
        );
    page.assert_dont_see("node-b-pub-client_secret");
    page.assert_dont_see("/var/lib/ferrofed/secrets");
}

#[tokio::test]
async fn credentials_the_file_provides_show_their_owner_and_no_reference() {
    let (console, _admin, session) = managed().await;
    let page = console
        .app
        .get("/nodes/node-a")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("credentials.value.0.endpoint", "node-a-pub")
        .equals("credentials.value.0.owner", "file")
        .equals("credentials.value.0.settings", serde_json::Value::Null)
        .equals("credentials.value.0.secrets.0", "credentials.password");
    page.assert_dont_see("/run/secrets/node-a-password");
}

#[tokio::test]
async fn routes_the_gateway_refuses_are_drawn_as_their_failure() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/creating-systems"))
        .respond_with(refusal(403, "scope-insufficient"))
        .mount(&console.gateway)
        .await;
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get(ORGANISATION)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("organisation.state", "read")
        .equals("routes.state", "failed")
        .equals("routes.failure.kind", "forbidden")
        .equals("routes.failure.status", 403);
}

#[tokio::test]
async fn an_edit_saves_the_section_with_its_new_secret_and_keeps_the_other_keys() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/credentials/node-b-pub"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(body_partial_json(json!({
            "base": 4,
            "reason": "Rotate the client",
            "secrets": [{ "key": "credentials.oauth.client_secret", "value": SECRET }]
        })))
        .and(|request: &wiremock::Request| {
            let body = String::from_utf8_lossy(&request.body);
            body.contains("refresh_margin") && body.contains("ferrofed-gateway-2")
        })
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    let edited = console
        .app
        .put("/endpoints/node-b-pub/credentials")
        .header("referer", ORGANISATION)
        .json(oauth("value"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    edited.assert_redirect_to(ORGANISATION);
    let page = followed(&console, &session, &edited, ORGANISATION).await;
    page.assert_inertia()
        .equals("saved.revision", 5)
        .equals("saved.change", "edited");
    page.assert_dont_see(SECRET);
}

#[tokio::test]
async fn credentials_for_an_endpoint_with_none_are_added() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/credentials/node-c-pub"))
        .and(body_partial_json(json!({ "base": 4 })))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    let added = console
        .app
        .put("/endpoints/node-c-pub/credentials")
        .header("referer", ORGANISATION)
        .json(oauth("value"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    added.assert_redirect_to(ORGANISATION);
    let page = followed(&console, &session, &added, ORGANISATION).await;
    page.assert_inertia().equals("saved.change", "added");
}

#[tokio::test]
async fn a_refused_save_is_drawn_as_its_failure() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/credentials/node-b-pub"))
        .respond_with(refusal(409, "secret-store-unavailable"))
        .expect(1)
        .mount(&admin)
        .await;
    let edited = console
        .app
        .put("/endpoints/node-b-pub/credentials")
        .header("referer", ORGANISATION)
        .json(oauth("value"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    edited.assert_redirect_to(ORGANISATION);
    let page = followed(&console, &session, &edited, ORGANISATION).await;
    page.assert_inertia()
        .equals("action.kind", "refused")
        .equals("action.status", 409)
        .equals("action.code", "secret-store-unavailable")
        .equals("saved", serde_json::Value::Null);
    page.assert_dont_see(SECRET);
}

#[tokio::test]
async fn credentials_the_file_provides_are_never_sent() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    let refused = console
        .app
        .put("/endpoints/node-a-pub/credentials")
        .header("referer", ORGANISATION)
        .json(oauth("value"))
        .cookie(SESSION_COOKIE, &session)
        .await;
    refused.assert_status(409);
}

#[tokio::test]
async fn a_form_that_does_not_say_what_to_save_asks_the_gateway_nothing() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    let mut no_reason = oauth("value");
    no_reason["reason"] = json!(" ");
    let mut password_in_server = oauth("keep");
    password_in_server["server"] = json!("https://user:secret@auth.example.org/");
    let mut relative_file = oauth("file");
    relative_file["secretFile"] = json!("secrets/client");
    for form in [no_reason, password_in_server, relative_file] {
        let refused = console
            .app
            .put("/endpoints/node-b-pub/credentials")
            .header("referer", ORGANISATION)
            .json(form)
            .cookie(SESSION_COOKIE, &session)
            .await;
        refused.assert_status(422);
    }
}

#[tokio::test]
async fn credentials_are_removed_as_a_revision() {
    let (console, admin, session) = managed().await;
    Mock::given(method("POST"))
        .and(path("/admin/config/credentials/node-b-pub/remove"))
        .and(body_partial_json(
            json!({ "base": 4, "reason": "No sign-in" }),
        ))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    let removed = console
        .app
        .delete("/endpoints/node-b-pub/credentials")
        .header("referer", ORGANISATION)
        .json(json!({ "reason": "No sign-in" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    removed.assert_redirect_to(ORGANISATION);
    let page = followed(&console, &session, &removed, ORGANISATION).await;
    page.assert_inertia().equals("saved.change", "removed");
}

#[tokio::test]
async fn a_refused_removal_is_drawn_as_its_failure() {
    let (console, admin, session) = managed().await;
    Mock::given(method("POST"))
        .and(path("/admin/config/credentials/node-b-pub/remove"))
        .respond_with(refusal(409, "revision-stale"))
        .expect(1)
        .mount(&admin)
        .await;
    let removed = console
        .app
        .delete("/endpoints/node-b-pub/credentials")
        .header("referer", ORGANISATION)
        .json(json!({ "reason": "No sign-in" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    removed.assert_redirect_to(ORGANISATION);
    let page = followed(&console, &session, &removed, ORGANISATION).await;
    page.assert_inertia()
        .equals("action.status", 409)
        .equals("action.code", "revision-stale");
}

#[tokio::test]
async fn removing_credentials_the_console_does_not_hold_is_not_found() {
    let (console, admin, session) = managed().await;
    Mock::given(method("POST"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    let missing = console
        .app
        .delete("/endpoints/node-c-pub/credentials")
        .header("referer", ORGANISATION)
        .json(json!({ "reason": "No sign-in" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    missing.assert_status(404);
}
