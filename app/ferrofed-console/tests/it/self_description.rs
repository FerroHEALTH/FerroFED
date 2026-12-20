// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Self-description page over a `wiremock` gateway: the `OPTIONS
//! {base}/` answer drawn as the gateway sent it, its JSON download, and a
//! failed read drawn as the page's failure (§7a.2, N30).

#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the test reads the download as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::support::{ACCESS, Console, REFRESH, SESSION_COOKIE, carried};

#[tokio::test]
async fn the_page_draws_the_self_description() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/self-description")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("SelfDescription/Show")
        .equals("description.state", "read")
        .equals("description.value.federation.id", "example-federation")
        .equals("description.value.federation.timeout.overall_ms", 15000)
        .has_count("description.value.endpoints", 3)
        .equals("description.value.manufacturer.name", "Cadasto B.V.")
        .equals("description.value.supported_until", "2031-12-31");
}

#[tokio::test]
async fn the_export_downloads_the_self_description_without_a_token() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let download = console
        .app
        .get("/self-description/export")
        .cookie(SESSION_COOKIE, &session)
        .await;
    download.assert_ok();
    download.assert_header(
        "content-disposition",
        "attachment; filename=\"self-description.json\"",
    );
    let document: Value = serde_json::from_str(&download.text()).expect("the download is JSON");
    assert_eq!(
        "example-federation", document["federation"]["id"],
        "{document}"
    );
    let carried = carried(&download);
    for secret in [ACCESS, REFRESH] {
        assert!(
            !carried.contains(secret),
            "the download carries {secret}: {carried}"
        );
    }
}

#[tokio::test]
async fn an_export_the_gateway_refuses_returns_to_the_page() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    Mock::given(method("OPTIONS"))
        .and(path("/"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&console.gateway)
        .await;
    let export = console
        .app
        .get("/self-description/export")
        .cookie(SESSION_COOKIE, &session)
        .await;
    export.assert_redirect_to("/self-description");
}

#[tokio::test]
async fn an_unreachable_gateway_is_drawn_as_unreachable() {
    let console = Console::unreachable().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    let page = console
        .app
        .get("/self-description")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("description.failure.kind", "unreachable")
        .missing("description.value");
}
