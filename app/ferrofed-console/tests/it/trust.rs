// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Certificates and trust page over a `wiremock` gateway: the issuers,
//! the published keys with their rotation state and every certificate with
//! where it stands in its validity, from `GET {base}/operator/trust`, and a
//! failed read drawn as the page's failure.

use laravel::testing::MakesHttpRequests as _;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::support::{Console, SESSION_COOKIE};

#[tokio::test]
async fn the_page_draws_the_issuers_the_keys_and_the_certificates() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/trust")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    let jwks = format!("{}/.well-known/jwks.json", console.gateway.uri());
    page.assert_inertia()
        .component("Trust/Index")
        .equals("trust.state", "read")
        .equals("trust.value.replica", "replica-1")
        .equals("trust.value.jwks", jwks.as_str())
        .has_count("trust.value.issuers", 4)
        .equals("trust.value.issuers.0.role", "persons")
        .equals("trust.value.issuers.0.verified", "fetched")
        .equals("trust.value.issuers.1.role", "patients")
        .equals("trust.value.issuers.2.role", "federation")
        .equals("trust.value.issuers.2.verified", "file")
        .equals("trust.value.issuers.2.contactPoint", true)
        .equals("trust.value.issuers.3.verified", "introspection")
        .has_count("trust.value.keys", 3)
        .equals("trust.value.keys.0.signs", "onward")
        .equals("trust.value.keys.0.state", "current")
        .equals("trust.value.keys.1.state", "previous")
        .equals("trust.value.keys.2.signs", "postQuantum")
        .has_count("trust.value.certificates", 5)
        .equals("trust.value.certificates.1.used", "onward")
        .equals("trust.value.certificates.1.endpoint", "node-b-pub")
        .equals("trust.value.certificates.4.used", "clientListenerAnchor")
        .equals("trust.value.certificates.4.validity", "valid");
}

#[tokio::test]
async fn a_gateway_that_publishes_no_key_offers_no_jwk_set() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("GET"))
        .and(path("/operator/trust"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"issuers":[],"keys":[],"certificates":[],"replica":"replica-1"}"#,
            "application/json",
        ))
        .mount(&console.gateway)
        .await;
    let page = console
        .app
        .get("/trust")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("trust.state", "read")
        .equals("trust.value.jwks", serde_json::Value::Null)
        .has_count("trust.value.certificates", 0);
}

#[tokio::test]
async fn a_refused_read_is_drawn_as_the_page_failure() {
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
    let page = console
        .app
        .get("/trust")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("trust.state", "failed")
        .equals("trust.failure.kind", "forbidden")
        .equals("trust.failure.status", 403)
        .missing("trust.value");
}

#[tokio::test]
async fn an_unreachable_gateway_is_drawn_as_unreachable() {
    let console = Console::unreachable().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console
        .app
        .get("/trust")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("trust.failure.kind", "unreachable")
        .missing("trust.value");
}
