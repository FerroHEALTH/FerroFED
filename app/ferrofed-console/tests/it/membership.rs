// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The changes to the federation's members over a `wiremock` gateway: the
//! pages read who owns each member from the admin listener, and adding,
//! editing and removing an organisation and asking a node each save a
//! revision there. Each refusal is drawn as its failure.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's forms and the gateway's bodies as JSON"
)]

use laravel::testing::{MakesHttpRequests as _, TestResponse};
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::{ACCESS, Console, LARAVEL_SESSION_COOKIE, SESSION_COOKIE, fixture};

/// A console on a gateway with an admin listener that answers the
/// resources fixture, the operator signed in.
pub(crate) async fn managed() -> (Console, MockServer, String) {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("GET"))
        .and(path("/admin/config/resources"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            fixture("resources.json").expect("a fixture"),
            "application/json",
        ))
        .mount(&admin)
        .await;
    (console, admin, session)
}

/// An answer of `status` with the gateway's error body `code`.
pub(crate) fn refusal(status: u16, code: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(
        format!(r#"{{"code":"{code}","message":"refused"}}"#),
        "application/json",
    )
}

/// The saved revision, as the admin listener answers a change.
pub(crate) fn saved() -> ResponseTemplate {
    ResponseTemplate::new(201).set_body_raw(
        fixture("revision.json").expect("a fixture"),
        "application/json",
    )
}

/// The page `response` redirects to, read with the session it flashed.
pub(crate) async fn followed(
    console: &Console,
    session: &str,
    response: &TestResponse,
    to: &str,
) -> TestResponse {
    let flashed = response
        .cookie(LARAVEL_SESSION_COOKIE)
        .expect("the outcome is kept for the next page");
    console
        .app
        .get(to)
        .cookie(SESSION_COOKIE, session)
        .cookie(LARAVEL_SESSION_COOKIE, &flashed)
        .await
}

/// The add form, filled in whole.
fn new_member() -> serde_json::Value {
    json!({
        "organisation": "org-e",
        "organisationName": "Example Hospice E",
        "node": "node-e",
        "systemId": "cdr-e.example.org",
        "product": "",
        "version": "",
        "endpoint": "node-e-pub",
        "url": "https://cdr-e.example.org/openehr/v1",
        "connectionType": "openehr-rest-query",
        "ehrIdSystem": "",
        "reason": "A new member"
    })
}

#[tokio::test]
async fn the_organisations_carry_who_owns_each_member() {
    let (console, _admin, session) = managed().await;
    let page = console
        .app
        .get("/organisations")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("ownership.state", "read")
        .equals("ownership.value.head", 4)
        .equals("ownership.value.running", 3)
        .equals("ownership.value.nodes.0.node", "node-a")
        .equals("ownership.value.nodes.0.owner", "file")
        .equals("ownership.value.nodes.1.owner", "console")
        .equals(
            "ownership.value.nodes.1.organisationName",
            "Example Clinic B",
        )
        .equals("ownership.value.nodes.3.node", "node-d")
        .equals("ownership.value.nodes.3.state", "pending")
        .equals("ownership.value.nodes.3.membership", "active")
        .equals("saved", serde_json::Value::Null);
}

#[tokio::test]
async fn resources_the_gateway_refuses_are_drawn_as_their_failure() {
    let admin = MockServer::start().await;
    let console = Console::with_admin(&admin)
        .await
        .expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    Mock::given(method("GET"))
        .and(path("/admin/config/resources"))
        .respond_with(refusal(403, "forbidden"))
        .mount(&admin)
        .await;
    let page = console
        .app
        .get("/organisations")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("members.state", "read")
        .equals("ownership.state", "failed")
        .equals("ownership.failure.kind", "forbidden")
        .equals("ownership.failure.status", 403);
}

#[tokio::test]
async fn a_gateway_with_no_admin_listener_names_no_owner() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .get("/nodes/node-b")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("node.state", "read")
        .equals("ownership.state", "failed")
        .equals("ownership.failure.kind", "noAdmin");
}

#[tokio::test]
async fn an_organisation_is_added_as_a_revision_on_the_newest() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/members/node-e"))
        .and(header("authorization", format!("Bearer {ACCESS}").as_str()))
        .and(body_partial_json(json!({
            "base": 4,
            "reason": "A new member",
            "member": {
                "organisation": { "id": "org-e", "name": "Example Hospice E" },
                "node": { "id": "node-e", "system_id": "cdr-e.example.org" },
                "endpoints": [{
                    "id": "node-e-pub",
                    "url": "https://cdr-e.example.org/openehr/v1",
                    "connection_type": "openehr-rest-query",
                    "status": "active"
                }]
            }
        })))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    let added = console
        .app
        .post("/organisations/new")
        .json(new_member())
        .cookie(SESSION_COOKIE, &session)
        .await;
    added.assert_redirect_to("/organisations");
    let page = followed(&console, &session, &added, "/organisations").await;
    page.assert_inertia()
        .equals("saved.revision", 5)
        .equals("saved.change", "added");
}

#[tokio::test]
async fn a_member_another_source_owns_is_refused_and_the_form_says_so() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(refusal(409, "resource-file-owned"))
        .mount(&admin)
        .await;
    let page = console
        .app
        .post("/organisations/new")
        .json(new_member())
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Organisations/New")
        .equals("failure.kind", "refused")
        .equals("failure.status", 409)
        .equals("failure.code", "resource-file-owned")
        .equals("ownership.state", "read");
}

#[tokio::test]
async fn a_form_with_bad_ids_a_url_with_a_password_or_no_reason_asks_the_gateway_nothing() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    let page = console
        .app
        .post("/organisations/new")
        .json(json!({
            "organisation": "org e",
            "node": "",
            "systemId": "",
            "endpoint": "node-e-pub",
            "url": "https://user:secret@cdr-e.example.org/",
            "connectionType": "smtp",
            "reason": " "
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Organisations/New")
        .equals("problems.organisation", "idInvalid")
        .equals("problems.node", "idInvalid")
        .equals("problems.systemId", "systemIdInvalid")
        .equals("problems.url", "urlInvalid")
        .equals("problems.connectionType", "connectionTypeInvalid")
        .equals("problems.reason", "reasonRequired")
        .missing("problems.endpoint")
        .equals("failure", serde_json::Value::Null);
}

#[tokio::test]
async fn adding_without_an_admin_listener_draws_its_failure() {
    let console = Console::start().await.expect("the console starts");
    let (session, _) = console.sign_in().await.expect("the operator signs in");
    console.serve_fixtures().await.expect("the fixtures mount");
    let page = console
        .app
        .post("/organisations/new")
        .json(new_member())
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Organisations/New")
        .equals("ownership.state", "failed")
        .equals("ownership.failure.kind", "noAdmin");
}

#[tokio::test]
async fn the_add_form_for_an_organisation_names_it() {
    let (console, _admin, session) = managed().await;
    let page = console
        .app
        .get("/organisations/new?organisation=org-b")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Organisations/New")
        .equals("organisation", "org-b")
        .equals("ownership.value.head", 4);
}

#[tokio::test]
async fn an_edit_saves_each_node_of_the_organisation_on_the_revision_before() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/members/node-b"))
        .and(body_partial_json(json!({
            "base": 4,
            "reason": "Renamed",
            "member": {
                "organisation": { "id": "org-b", "name": "Example Clinic Bee" },
                "endpoints": [{ "id": "node-b-pub", "status": "suspended" }]
            }
        })))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/members/node-c"))
        .and(body_partial_json(json!({
            "base": 5,
            "member": { "endpoints": [{ "id": "node-c-pub", "status": "suspended" }] }
        })))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    let edited = console
        .app
        .put("/organisations/org-b")
        .json(
            json!({ "name": "Example Clinic Bee", "membership": "suspended", "reason": "Renamed" }),
        )
        .cookie(SESSION_COOKIE, &session)
        .await;
    edited.assert_redirect_to("/organisations/org-b");
    let page = followed(&console, &session, &edited, "/organisations/org-b").await;
    page.assert_inertia()
        .equals("saved.change", "edited")
        .equals("action", serde_json::Value::Null);
}

#[tokio::test]
async fn a_refused_edit_returns_its_failure() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(refusal(409, "revision-stale"))
        .mount(&admin)
        .await;
    let edited = console
        .app
        .put("/organisations/org-b")
        .json(json!({ "name": "Example Clinic B", "membership": "active", "reason": "Again" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    edited.assert_redirect_to("/organisations/org-b");
    let page = followed(&console, &session, &edited, "/organisations/org-b").await;
    page.assert_inertia()
        .equals("action.kind", "refused")
        .equals("action.code", "revision-stale")
        .equals("saved", serde_json::Value::Null);
}

#[tokio::test]
async fn an_organisation_another_source_owns_is_not_edited() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    console
        .app
        .put("/organisations/org-a")
        .json(json!({ "name": "Example Hospital A", "membership": "active", "reason": "Rename" }))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_status(404);
}

#[tokio::test]
async fn a_removal_removes_each_node_of_the_organisation() {
    let (console, admin, session) = managed().await;
    for (node, base) in [("node-b", 4), ("node-c", 5)] {
        Mock::given(method("POST"))
            .and(path(format!("/admin/config/members/{node}/remove")))
            .and(body_partial_json(
                json!({ "base": base, "reason": "Left the network" }),
            ))
            .respond_with(saved())
            .expect(1)
            .mount(&admin)
            .await;
    }
    let removed = console
        .app
        .delete("/organisations/org-b")
        .json(json!({ "confirm": "org-b", "reason": "Left the network" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    removed.assert_redirect_to("/organisations");
    let page = followed(&console, &session, &removed, "/organisations").await;
    page.assert_inertia().equals("saved.change", "removed");
}

#[tokio::test]
async fn a_removal_whose_confirmation_names_another_organisation_is_refused() {
    let (console, admin, session) = managed().await;
    Mock::given(method("POST"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    console
        .app
        .delete("/organisations/org-b")
        .json(json!({ "confirm": "org-a", "reason": "Left the network" }))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_status(422);
}

#[tokio::test]
async fn a_refused_removal_returns_its_failure() {
    let (console, admin, session) = managed().await;
    Mock::given(method("POST"))
        .respond_with(refusal(404, "resource-unknown"))
        .mount(&admin)
        .await;
    let removed = console
        .app
        .delete("/organisations/org-b")
        .json(json!({ "confirm": "org-b", "reason": "Left the network" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    removed.assert_redirect_to("/organisations/org-b");
    let page = followed(&console, &session, &removed, "/organisations/org-b").await;
    page.assert_inertia()
        .equals("action.status", 404)
        .equals("action.code", "resource-unknown");
}

#[tokio::test]
async fn a_node_is_no_longer_asked_once_its_endpoints_are_suspended() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/members/node-c"))
        .and(body_partial_json(json!({
            "base": 4,
            "reason": "Maintenance",
            "member": { "endpoints": [{ "id": "node-c-pub", "status": "suspended" }] }
        })))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    let asked = console
        .app
        .put("/nodes/node-c/membership")
        .json(json!({ "asked": false, "reason": "Maintenance" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    asked.assert_redirect_to("/nodes/node-c");
    let page = followed(&console, &session, &asked, "/nodes/node-c").await;
    page.assert_inertia()
        .equals("saved.revision", 5)
        .equals("saved.change", "edited")
        .equals("ownership.value.nodes.2.owner", "console");
}

#[tokio::test]
async fn a_refused_membership_change_returns_its_failure() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(refusal(422, "configuration-invalid"))
        .mount(&admin)
        .await;
    let asked = console
        .app
        .put("/nodes/node-c/membership")
        .json(json!({ "asked": false, "reason": "Maintenance" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    asked.assert_redirect_to("/nodes/node-c");
    let page = followed(&console, &session, &asked, "/nodes/node-c").await;
    page.assert_inertia()
        .equals("action.status", 422)
        .equals("action.code", "configuration-invalid");
}

#[tokio::test]
async fn a_node_the_registry_file_provides_is_not_changed() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    console
        .app
        .put("/nodes/node-a/membership")
        .json(json!({ "asked": false, "reason": "Maintenance" }))
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_status(404);
}

/// The resources the fixture holds, as JSON.
fn resources() -> serde_json::Value {
    serde_json::from_str(&fixture("resources.json").expect("a fixture")).expect("JSON")
}

/// The resources of the fixture with `edit` applied, served in their place.
async fn resources_with(admin: &MockServer, edit: impl FnOnce(&mut serde_json::Value)) {
    let mut held = resources();
    edit(&mut held);
    Mock::given(method("GET"))
        .and(path("/admin/config/resources"))
        .respond_with(ResponseTemplate::new(200).set_body_json(held))
        .with_priority(1)
        .mount(admin)
        .await;
}

/// An organisation of two nodes, the first with a suspended endpoint beside
/// an active one that carries everything a form does not show.
fn partly_suspended(resources: &mut serde_json::Value) {
    let endpoints = &mut resources["members"][1]["member"]["endpoints"];
    endpoints[0]["status"] = json!("suspended");
    endpoints.as_array_mut().expect("endpoints").push(json!({
        "id": "node-b-fhir",
        "url": "https://cdr-b.example.org/fhir",
        "connection_type": "hl7-fhir-rest",
        "status": "active",
        "consent_refusal_codes": ["consent-refused"],
        "categories": ["laboratory-report"],
        "profiles": ["https://example.org/profile"],
        "ehr_id_system": "urn:oid:2.999.2"
    }));
}

/// The members the console saved, in the order it saved them.
async fn saved_members(admin: &MockServer) -> Vec<serde_json::Value> {
    admin
        .received_requests()
        .await
        .expect("the server records its requests")
        .iter()
        .filter(|request| request.method == "PUT")
        .map(|request| {
            let body: serde_json::Value = request.body_json().expect("a JSON body");
            body["member"].clone()
        })
        .collect()
}

#[tokio::test]
async fn an_edit_with_nothing_changed_sends_each_member_as_it_was() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, partly_suspended).await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .mount(&admin)
        .await;
    console
        .app
        .put("/organisations/org-b")
        .json(
            json!({ "name": "Example Clinic B", "membership": "unchanged", "reason": "Untouched" }),
        )
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to("/organisations/org-b");
    let mut held = resources();
    partly_suspended(&mut held);
    assert_eq!(
        vec![
            held["members"][1]["member"].clone(),
            held["members"][2]["member"].clone()
        ],
        saved_members(&admin).await
    );
}

#[tokio::test]
async fn a_new_name_leaves_a_suspended_endpoint_suspended() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, partly_suspended).await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .mount(&admin)
        .await;
    console
        .app
        .put("/organisations/org-b")
        .json(
            json!({ "name": "Example Clinic Bee", "membership": "unchanged", "reason": "Renamed" }),
        )
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to("/organisations/org-b");
    let mut held = resources();
    partly_suspended(&mut held);
    let mut expected = held["members"][1]["member"].clone();
    expected["organisation"]["name"] = json!("Example Clinic Bee");
    assert_eq!(Some(&expected), saved_members(&admin).await.first());
}

#[tokio::test]
async fn a_partly_suspended_node_is_shown_as_that() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, partly_suspended).await;
    let page = console
        .app
        .get("/organisations/org-b")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_inertia()
        .equals("ownership.value.nodes.1.membership", "partial")
        .equals("ownership.value.nodes.2.membership", "active");
}

#[tokio::test]
async fn an_edit_that_stops_half_way_names_the_nodes_it_saved() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/members/node-b"))
        .respond_with(saved())
        .mount(&admin)
        .await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/members/node-c"))
        .respond_with(refusal(422, "configuration-invalid"))
        .mount(&admin)
        .await;
    let edited = console
        .app
        .put("/organisations/org-b")
        .json(json!({ "name": "Example Clinic B", "membership": "suspended", "reason": "Moving" }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    let page = followed(&console, &session, &edited, "/organisations/org-b").await;
    page.assert_inertia()
        .equals("action.code", "configuration-invalid")
        .equals("partly.0", "node-b");
}

#[tokio::test]
async fn a_node_id_that_is_taken_is_refused_whoever_owns_the_node() {
    for node in ["node-a", "node-b", "node-d"] {
        let (console, admin, session) = managed().await;
        Mock::given(method("PUT"))
            .respond_with(saved())
            .expect(0)
            .mount(&admin)
            .await;
        let mut form = new_member();
        form["node"] = json!(node);
        let page = console
            .app
            .post("/organisations/new")
            .json(form)
            .cookie(SESSION_COOKIE, &session)
            .await;
        page.assert_inertia()
            .component("Organisations/New")
            .equals("problems.node", "nodeTaken");
    }
}
