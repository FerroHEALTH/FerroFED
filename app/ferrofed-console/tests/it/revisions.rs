// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Revisions and the Resources pages over a `wiremock` gateway: where
//! the running revision stands, the history, the opened revision with the
//! keys it changes, the actions on a revision, the rollback, the import of
//! a TOML file and its download, and the resources with their owners. A
//! refusal is drawn as its failure, and a form that says nothing to do asks
//! the gateway nothing.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's forms and the gateway's bodies as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::{Value, json};
use wiremock::matchers::{body_json, body_string, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::membership::{followed, managed};
use crate::support::{ACCESS, SESSION_COOKIE, fixture, refusal};

/// The page.
const REVISIONS: &str = "/revisions";

/// Answers `GET route` on `admin` with the fixture `name`.
async fn answers(admin: &MockServer, route: &str, name: &str) {
    Mock::given(method("GET"))
        .and(path(route))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(fixture(name).expect("a fixture"), "application/json"),
        )
        .mount(admin)
        .await;
}

/// Answers the reads the page makes: the standing, the history, revision 5
/// and its difference against revision 4.
async fn reads_on(admin: &MockServer) {
    answers(admin, "/admin/config", "standing.json").await;
    answers(admin, "/admin/config/revisions", "revisions.json").await;
    answers(admin, "/admin/config/revisions/5", "revision.json").await;
    answers(admin, "/admin/config/revisions/4/diff/5", "diff.json").await;
}

#[tokio::test]
async fn the_page_draws_the_standing_the_history_and_the_newest_revision() {
    let (console, admin, session) = managed().await;
    reads_on(&admin).await;
    let page = console
        .app
        .get(REVISIONS)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Revisions/Index")
        .equals("standing.state", "read")
        .equals("standing.value.current", 4)
        .equals("standing.value.previous", 3)
        .equals("standing.value.head", 5)
        .equals("standing.value.needsRestart.0", "federation.listen")
        .equals("standing.value.awaiting.resources.0", "node-b-pub")
        .equals("standing.value.review.revision", 5)
        .equals("standing.value.review.approval.0", "consent")
        .equals("standing.value.review.approved", false)
        .equals("history.state", "read")
        .equals("history.value.total", 5)
        .has_count("history.value.rows", 5)
        .equals("history.value.rows.0.state", "notApplied")
        .equals("history.value.rows.1.state", "awaiting")
        .equals("history.value.rows.2.restores", 1)
        .equals("history.value.rows.2.author.kind", "gateway")
        .equals("history.value.rows.3.state", "earlier")
        .equals("opened.state", "read")
        .equals("opened.value.revision.id", 5)
        .equals("opened.value.revision.author.subject", "operator-1")
        .has_count("opened.value.changes", 2)
        .equals("opened.value.changes.0.key", "consent.emergency")
        .equals("opened.value.changes.0.kind", "changed")
        .equals("opened.value.changes.1.from", Value::Null)
        .equals("page", 1)
        .equals("action", Value::Null);
}

#[tokio::test]
async fn a_later_page_of_the_history_asks_from_its_offset() {
    let (console, admin, session) = managed().await;
    answers(&admin, "/admin/config", "standing.json").await;
    Mock::given(method("GET"))
        .and(path("/admin/config/revisions"))
        .and(query_param("offset", "25"))
        .and(query_param("limit", "25"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(r#"{"items":[],"offset":25,"total":5}"#, "application/json"),
        )
        .expect(1)
        .mount(&admin)
        .await;
    answers(&admin, "/admin/config/revisions/5", "revision.json").await;
    answers(&admin, "/admin/config/revisions/4/diff/5", "diff.json").await;
    let page = console
        .app
        .get("/revisions?page=2")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("page", 2)
        .has_count("history.value.rows", 0);
}

#[tokio::test]
async fn a_failed_read_is_drawn_as_the_failure_of_its_part() {
    let (console, admin, session) = managed().await;
    Mock::given(method("GET"))
        .and(path("/admin/config"))
        .respond_with(refusal(503, "overloaded"))
        .mount(&admin)
        .await;
    answers(&admin, "/admin/config/revisions", "revisions.json").await;
    let page = console
        .app
        .get(REVISIONS)
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("standing.state", "failed")
        .equals("standing.failure.status", 503)
        .equals("history.state", "read")
        .equals("opened", Value::Null);
}

#[tokio::test]
async fn each_action_on_a_revision_returns_to_it_with_what_it_did() {
    for (action, notice) in [
        ("apply", "revisionApplied"),
        ("confirm", "revisionConfirmed"),
        ("approve", "revisionApproved"),
    ] {
        let (console, admin, session) = managed().await;
        reads_on(&admin).await;
        Mock::given(method("POST"))
            .and(path(format!("/admin/config/revisions/5/{action}").as_str()))
            .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&admin)
            .await;
        let response = console
            .app
            .post(format!("/revisions/5/{action}"))
            .cookie(SESSION_COOKIE, &session)
            .await;
        response.assert_redirect_to("/revisions?revision=5");
        let page = followed(&console, &session, &response, "/revisions?revision=5").await;
        page.assert_inertia()
            .equals("notice", notice)
            .equals("action", Value::Null);
    }
}

#[tokio::test]
async fn a_refused_action_is_drawn_as_its_failure() {
    let (console, admin, session) = managed().await;
    reads_on(&admin).await;
    Mock::given(method("POST"))
        .and(path("/admin/config/revisions/5/approve"))
        .respond_with(refusal(403, "approval-own-revision"))
        .expect(1)
        .mount(&admin)
        .await;
    let response = console
        .app
        .post("/revisions/5/approve")
        .cookie(SESSION_COOKIE, &session)
        .await;
    response.assert_redirect_to("/revisions?revision=5");
    let page = followed(&console, &session, &response, "/revisions?revision=5").await;
    page.assert_inertia()
        .equals("action.status", 403)
        .equals("action.code", "approval-own-revision");
}

#[tokio::test]
async fn an_unknown_action_or_revision_is_not_found() {
    let (console, admin, session) = managed().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&admin)
        .await;
    for to in [
        "/revisions/5/delete",
        "/revisions/0/apply",
        "/revisions/five/apply",
    ] {
        let refused = console.app.post(to).cookie(SESSION_COOKIE, &session).await;
        refused.assert_status(404);
    }
}

#[tokio::test]
async fn a_rollback_sends_the_running_revision_and_the_reason() {
    let (console, admin, session) = managed().await;
    reads_on(&admin).await;
    Mock::given(method("POST"))
        .and(path("/admin/config/rollback"))
        .and(body_json(
            json!({ "current": 4, "reason": "Node B refuses the new secret" }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
        .expect(1)
        .mount(&admin)
        .await;
    let response = console
        .app
        .post("/revisions/rollback")
        .json(json!({ "current": 4, "reason": " Node B refuses the new secret " }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    response.assert_redirect_to(REVISIONS);
    let page = followed(&console, &session, &response, REVISIONS).await;
    page.assert_inertia().equals("notice", "revisionRolledBack");
}

#[tokio::test]
async fn an_import_saves_the_file_and_opens_its_revision() {
    let (console, admin, session) = managed().await;
    reads_on(&admin).await;
    let toml = "[consent]\nemergency = \"pass-to-node\"\n";
    Mock::given(method("POST"))
        .and(path("/admin/config/import"))
        .and(query_param("base", "5"))
        .and(query_param("reason", "Consent rules from the policy file"))
        .and(header("content-type", "application/toml"))
        // NOTE: the console's input trims a text field, which leaves the TOML it reads unchanged.
        .and(body_string(toml.trim_end()))
        .respond_with(ResponseTemplate::new(201).set_body_raw(
            fixture("imported.json").expect("a fixture"),
            "application/json",
        ))
        .expect(1)
        .mount(&admin)
        .await;
    let response = console
        .app
        .post("/revisions/import")
        .json(json!({ "base": 5, "reason": "Consent rules from the policy file", "toml": toml }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    response.assert_redirect_to("/revisions?revision=6");
    let page = followed(&console, &session, &response, "/revisions?revision=6").await;
    page.assert_inertia().equals("notice", "revisionImported");
}

#[tokio::test]
async fn a_form_that_does_not_say_what_to_do_asks_the_gateway_nothing() {
    let (console, admin, session) = managed().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&admin)
        .await;
    let toml = "[consent]\nemergency = \"apply\"\n";
    for (to, form) in [
        (
            "/revisions/rollback",
            json!({ "current": 4, "reason": " " }),
        ),
        (
            "/revisions/rollback",
            json!({ "current": 0, "reason": "Undo" }),
        ),
        (
            "/revisions/import",
            json!({ "base": 5, "reason": "", "toml": toml }),
        ),
        (
            "/revisions/import",
            json!({ "base": 5, "reason": "Policy", "toml": " " }),
        ),
        (
            "/revisions/import",
            json!({ "base": 0, "reason": "Policy", "toml": toml }),
        ),
        (
            "/revisions/import",
            json!({ "base": 5, "reason": "Policy", "toml": "#".repeat(1_048_577) }),
        ),
    ] {
        let refused = console
            .app
            .post(to)
            .json(form)
            .cookie(SESSION_COOKIE, &session)
            .await;
        refused.assert_status(422);
    }
}

#[tokio::test]
async fn a_revision_downloads_as_toml() {
    let (console, admin, session) = managed().await;
    Mock::given(method("GET"))
        .and(path("/admin/config/revisions/4/export"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw("[federation]\n", "application/toml"))
        .expect(1)
        .mount(&admin)
        .await;
    let download = console
        .app
        .get("/revisions/4/export")
        .cookie(SESSION_COOKIE, &session)
        .await;
    download.assert_ok();
    download.assert_header(
        "content-disposition",
        "attachment; filename=\"ferrofed-revision-4.toml\"",
    );
    assert_eq!("[federation]\n", download.text());
}

#[tokio::test]
async fn the_resources_page_lists_every_resource_with_its_owner() {
    let (console, _admin, session) = managed().await;
    let page = console
        .app
        .get("/resources")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Resources/Index")
        .equals("resources.state", "read")
        .equals("resources.value.running", 3)
        .equals("resources.value.head", 4)
        .equals("resources.value.rows.0.kind", "member")
        .equals("resources.value.rows.0.owner", "file")
        .equals("resources.value.rows.0.href", "/nodes/node-a")
        .equals("resources.value.rows.3.state", "pending");
}

#[tokio::test]
async fn the_overview_names_the_running_revision_and_who_applied_it() {
    let (console, admin, session) = managed().await;
    answers(&admin, "/admin/config", "standing.json").await;
    let page = console.app.get("/").cookie(SESSION_COOKIE, &session).await;
    page.assert_ok();
    page.assert_inertia()
        .component("Overview")
        .equals("overview.configuration.state", "read")
        .equals("overview.configuration.value.revision", 4)
        .equals("overview.configuration.value.at", "2026-12-19T09:00:00Z")
        .equals("overview.configuration.value.by.subject", "operator-1");
}
