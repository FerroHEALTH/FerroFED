// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The form that changes a node over a `wiremock` gateway: a form nobody
//! changed saves the node it was drawn from, a change saves that change
//! alone on the revision the form was drawn from, and each refusal is drawn
//! in the form.
#![expect(
    clippy::disallowed_types,
    reason = "the test seam: the tests write the console's forms and the gateway's bodies as JSON"
)]

use laravel::testing::MakesHttpRequests as _;
use serde_json::{Value, json};
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::membership::{
    managed, partly_suspended, refusal, resources, resources_with, saved, saved_members,
};
use crate::support::SESSION_COOKIE;

/// The member of `node-b` as the gateway holds it, with [`partly_suspended`].
fn held() -> Value {
    let mut resources = resources();
    partly_suspended(&mut resources);
    resources["members"][1]["member"].clone()
}

/// The form of `node-b`, nothing changed.
fn untouched() -> Value {
    json!({
        "base": 4,
        "systemId": "cdr-b.example.org",
        "product": "FerroEHR",
        "version": "0.9.0",
        "endpoints": [
            {
                "held": "node-b-pub",
                "id": "node-b-pub",
                "url": "https://cdr-b.example.org/openehr/v1",
                "connectionType": "openehr-rest-query",
                "inService": false,
                "categories": [],
                "profiles": [],
                "ehrIdSystem": ""
            },
            {
                "held": "node-b-fhir",
                "id": "node-b-fhir",
                "url": "https://cdr-b.example.org/fhir",
                "connectionType": "hl7-fhir-rest",
                "inService": true,
                "categories": ["laboratory-report"],
                "profiles": ["https://example.org/profile"],
                "ehrIdSystem": "urn:oid:2.999.2"
            }
        ],
        "reason": "A new address"
    })
}

#[tokio::test]
async fn the_form_is_drawn_from_the_newest_revision() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, partly_suspended).await;
    let page = console
        .app
        .get("/nodes/node-b/edit")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Nodes/Edit")
        .equals("draft.value.base", 4)
        .equals("draft.value.endpoints.0.inService", false)
        .equals("draft.value.endpoints.1.connectionType", "hl7-fhir-rest")
        .equals("draft.value.endpoints.1.ehrIdSystem", "urn:oid:2.999.2");
}

#[tokio::test]
async fn a_form_nobody_changed_saves_the_node_as_it_was() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, partly_suspended).await;
    Mock::given(method("PUT"))
        .and(path("/admin/config/members/node-b"))
        .and(body_partial_json(
            json!({ "base": 4, "reason": "A new address" }),
        ))
        .respond_with(saved())
        .expect(1)
        .mount(&admin)
        .await;
    console
        .app
        .post("/nodes/node-b/edit")
        .json(untouched())
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to("/nodes/node-b");
    assert_eq!(vec![held()], saved_members(&admin).await);
}

#[tokio::test]
async fn an_added_endpoint_leaves_the_others_whole() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, partly_suspended).await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .mount(&admin)
        .await;
    let mut form = untouched();
    form["endpoints"]
        .as_array_mut()
        .expect("endpoints")
        .push(json!({
            "held": null,
            "id": "node-b-2",
            "url": "https://second.cdr-b.example.org/openehr/v1",
            "connectionType": "openehr-rest-query",
            "inService": true,
            "categories": [],
            "profiles": [],
            "ehrIdSystem": ""
        }));
    console
        .app
        .post("/nodes/node-b/edit")
        .json(form)
        .cookie(SESSION_COOKIE, &session)
        .await
        .assert_redirect_to("/nodes/node-b");
    let members = saved_members(&admin).await;
    let endpoints = members[0]["endpoints"].as_array().expect("endpoints");
    assert_eq!(held()["endpoints"][0], endpoints[0]);
    assert_eq!(held()["endpoints"][1], endpoints[1]);
    assert_eq!(json!("node-b-2"), endpoints[2]["id"]);
}

#[tokio::test]
async fn a_form_that_is_wrong_names_its_fields_and_saves_nothing() {
    let (console, admin, session) = managed().await;
    Mock::given(method("PUT"))
        .respond_with(saved())
        .expect(0)
        .mount(&admin)
        .await;
    let page = console
        .app
        .post("/nodes/node-b/edit")
        .json(json!({
            "base": 4,
            "systemId": "",
            "endpoints": [
                { "id": "node-b-3", "url": "ftp://x", "connectionType": "hl7-fhir-rest" },
                { "id": "node-b-4", "url": "https://x.example.org/", "connectionType": "smtp" }
            ],
            "reason": " "
        }))
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia().component("Nodes/Edit").equals(
        "problems",
        json!({
            "endpoints": "queryEndpointRequired",
            "endpoints.0.categories": "categoriesRequired",
            "endpoints.0.ehrIdSystem": "ehrIdSystemRequired",
            "endpoints.0.profiles": "profilesRequired",
            "endpoints.0.url": "urlInvalid",
            "endpoints.1.connectionType": "connectionTypeInvalid",
            "reason": "reasonRequired",
            "systemId": "systemIdInvalid"
        }),
    );
}

#[tokio::test]
async fn a_revision_saved_in_between_is_the_form_s_failure() {
    let (console, admin, session) = managed().await;
    resources_with(&admin, partly_suspended).await;
    Mock::given(method("PUT"))
        .respond_with(refusal(409, "revision-conflict"))
        .mount(&admin)
        .await;
    let page = console
        .app
        .post("/nodes/node-b/edit")
        .json(untouched())
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Nodes/Edit")
        .equals("failure.status", 409)
        .equals("failure.code", "revision-conflict");
}

#[tokio::test]
async fn a_node_the_file_provides_has_no_form() {
    let (console, _admin, session) = managed().await;
    for address in ["/nodes/node-a/edit", "/nodes/none/edit"] {
        console
            .app
            .get(address)
            .cookie(SESSION_COOKIE, &session)
            .await
            .assert_status(404);
    }
}

#[tokio::test]
async fn resources_that_do_not_answer_are_the_form_s_failure() {
    let (console, admin, session) = managed().await;
    Mock::given(method("GET"))
        .and(path("/admin/config/resources"))
        .respond_with(ResponseTemplate::new(503))
        .with_priority(1)
        .mount(&admin)
        .await;
    let page = console
        .app
        .get("/nodes/node-b/edit")
        .cookie(SESSION_COOKIE, &session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("draft.state", "failed")
        .equals("draft.failure.status", 503);
}
