// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! What every response keeps: no token, `no-store`, `no-referrer`, the CSP with this
//! request's nonce, and history encryption on every page.

use laravel::testing::MakesHttpRequests as _;

use crate::support::{ACCESS, Console, REFRESH, SESSION_COOKIE, carried};

#[tokio::test]
async fn no_answer_of_the_sign_in_or_a_page_carries_a_token() {
    let console = Console::start().await.expect("the console starts");
    let (session, mut answers) = console.sign_in().await.expect("the operator signs in");
    answers.push(console.app.get("/sign-in").await);
    answers.push(
        console
            .app
            .get("/session")
            .cookie(SESSION_COOKIE, &session)
            .await,
    );
    for answer in &answers {
        let carried = carried(answer);
        for token in [ACCESS, REFRESH] {
            assert!(
                !carried.contains(token),
                "a token reached the browser: {carried}"
            );
        }
    }
    assert!(
        !session.contains(ACCESS) && !session.contains(REFRESH),
        "the session cookie carries an opaque id"
    );
}

#[tokio::test]
async fn every_answer_is_no_store() {
    let console = Console::start().await.expect("the console starts");
    let (session, mut answers) = console.sign_in().await.expect("the operator signs in");
    answers.push(console.app.get("/sign-in").await);
    answers.push(console.app.get("/").await);
    answers.push(console.app.get("/no-such-page").await);
    answers.push(
        console
            .app
            .get("/session")
            .cookie(SESSION_COOKIE, &session)
            .await,
    );
    for answer in &answers {
        answer.assert_header("cache-control", "no-store");
    }
}

#[tokio::test]
async fn every_answer_sends_no_referrer_and_refuses_framing_and_sniffing() {
    let console = Console::start().await.expect("the console starts");
    let (session, mut answers) = console.sign_in().await.expect("the operator signs in");
    answers.push(console.app.get("/sign-in").await);
    answers.push(console.app.get("/no-such-page").await);
    answers.push(
        console
            .app
            .get("/session")
            .cookie(SESSION_COOKIE, &session)
            .await,
    );
    for answer in &answers {
        answer.assert_header("referrer-policy", "no-referrer");
        answer.assert_header("x-content-type-options", "nosniff");
        answer.assert_header("x-frame-options", "SAMEORIGIN");
    }
}

#[tokio::test]
async fn a_document_carries_its_nonce_in_the_policy_and_on_its_scripts() {
    let console = Console::start().await.expect("the console starts");
    let page = console.app.get("/sign-in").await;
    page.assert_ok();
    let policy = page
        .header("content-security-policy")
        .expect("a policy")
        .to_owned();
    let nonce = policy
        .split("'nonce-")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .expect("a nonce");
    assert!(policy.contains("object-src 'none'"), "{policy}");
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    page.assert_see(&format!("nonce=\"{nonce}\""));
}

#[tokio::test]
async fn every_page_encrypts_its_history() {
    let console = Console::start().await.expect("the console starts");
    let page = console.app.get("/sign-in").await;
    assert!(
        page.assert_inertia().page().encrypt_history,
        "the page encrypts its history"
    );
}

#[tokio::test]
async fn the_policy_lets_the_sign_out_form_reach_the_providers_end_session_endpoint() {
    let console = Console::start().await.expect("the console starts");
    let page = console.app.get("/sign-in").await;
    let policy = page
        .header("content-security-policy")
        .expect("a policy")
        .to_owned();
    let end_session = url::Url::parse(&console.provider.uri()).expect("an endpoint");
    let origin = end_session.origin().ascii_serialization();
    assert!(
        policy.contains(&format!("form-action 'self' {origin};")),
        "{policy}"
    );
}

#[tokio::test]
async fn a_form_another_site_posts_without_the_token_changes_nothing() {
    let console = Console::start().await.expect("the console starts");
    let forged = console
        .app
        .put("/language")
        .header("sec-fetch-site", "cross-site")
        .form(std::collections::BTreeMap::from([("locale", "nl")]))
        .await;
    assert!(
        forged.cookie("ferrofed_console_preferences").is_none(),
        "a cross-site form without the CSRF token kept a preference: {}",
        carried(&forged)
    );
}

/// The addresses the calls to the gateway name, for a page asked from `peer`
/// with `forwarded` as its `X-Forwarded-For`.
async fn addresses_named(peer: [u8; 4], forwarded: &str) -> Vec<String> {
    let console = Console::proxied().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console
        .app
        .get("/topology")
        .with_ip(peer)
        .header("x-forwarded-for", forwarded)
        .cookie(SESSION_COOKIE, &session)
        .await;
    let calls = console.gateway.received_requests().await;
    let mut named: Vec<String> = calls
        .expect("the requests are recorded")
        .iter()
        .map(|call| {
            let named = call.headers.get("x-forwarded-for").expect("an address");
            named.to_str().expect("ASCII").to_owned()
        })
        .collect();
    named.dedup();
    named
}

#[tokio::test]
async fn a_call_to_the_gateway_names_the_address_a_trusted_proxy_reports() {
    assert_eq!(
        vec!["203.0.113.7"],
        addresses_named([10, 0, 0, 5], "203.0.113.7").await
    );
}

// NOTE: RFC 7239 §8.1: an address anybody can write says nothing about where they are.
#[tokio::test]
async fn an_address_any_other_sender_writes_is_not_passed_on() {
    assert_eq!(
        vec!["192.0.2.9"],
        addresses_named([192, 0, 2, 9], "203.0.113.7").await
    );
}
