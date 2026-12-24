// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit trail the operator surface reads back from the Audit Record
//! Repository, `GET {base}/operator/audit` and
//! `GET {base}/operator/audit/{record_id}`: an access and an operator action
//! are both listed, newest first, and neither the list nor a record carries
//! the data subject, an `ehr_id` or the query (§5.4.1, N33). A gateway that
//! keeps no repository says so. No specification governs the read: our own
//! design.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use ferrofed_identity::profile::Profile;
use ferrofed_server::admin::{self, Access};
use ferrofed_server::state::AppState;
use ferrofed_testkit::atna_feed::FeedRepository;
use http::{Request, StatusCode, header};
use serde_json::Value;

use super::{EHR_A, EHR_B, LAB_REPORT, accesses, composition, node_with_rows, settings};
use crate::facade::{NAMESPACE, PATIENT, body, post, settings_with_room};
use crate::feed_audit::SETTLE;
use crate::support::call;
use crate::support::caller::operator_bearer;

const UID: &str = "7a2c4e6f-1b3d-4f5a-8c9e-0d1f2a3b4c5d::cdr-a.example.org::1";

/// The patient query selecting whole compositions.
fn compositions() -> String {
    format!(
        "SELECT c FROM EHR e CONTAINS COMPOSITION c \
         WHERE e/ehr_status/subject/external_ref/id/value = '{PATIENT}' \
         AND e/ehr_status/subject/external_ref/namespace = '{NAMESPACE}'"
    )
}

/// `GET path` on `app` as the operator, its status and its body read as
/// JSON.
async fn operator_get(app: &Router, path: &str) -> Result<(StatusCode, Value), Box<dyn Error>> {
    let request = Request::get(path)
        .header(header::AUTHORIZATION, operator_bearer()?)
        .body(Body::empty())?;
    let (status, text) = call(app.clone(), request).await?;
    Ok((status, serde_json::from_str(&text)?))
}

/// Fails when `text` names the data subject, either `ehr_id` or the query.
fn names_no_subject(text: &str) -> Result<(), Box<dyn Error>> {
    for secret in [PATIENT, EHR_A, EHR_B, "SELECT c FROM EHR"] {
        if text.contains(secret) {
            return Err(format!("the operator answer names {secret:?}: {text}").into());
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_trail_lists_an_access_and_its_record_without_the_data_subject()
-> Result<(), Box<dyn Error>> {
    let nodes = (
        node_with_rows(&[composition(LAB_REPORT, UID)]).await,
        node_with_rows(&[]).await,
    );
    let repository = FeedRepository::start().await;
    let dir = tempfile::tempdir()?;
    let settings = settings(
        dir.path(),
        (&nodes.0.uri(), &nodes.1.uri()),
        &repository,
        ("", ""),
        "",
    )?;
    let state = Arc::new(AppState::build(&settings)?);
    let app = ferrofed_server::router(Arc::clone(&state), &settings_with_room());
    let (status, text) = call(app.clone(), post(body(&compositions())?)?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let kept = repository.wait_for(1, SETTLE).await;
    assert!(
        kept.iter().any(|record| record.contains(PATIENT)),
        "the repository's record names the patient, so its absence below is the gateway's doing"
    );
    let delivered = accesses(&kept)?;
    assert_eq!(1, delivered.len(), "one access record");

    let (status, trail) = operator_get(&app, "/operator/audit").await?;
    assert_eq!(StatusCode::OK, status, "{trail}");
    assert_eq!("kept", trail["state"], "{trail}");
    assert_eq!(1, trail["page"]["total"], "{trail}");
    let listed = &trail["page"]["items"][0];
    assert_eq!("access", listed["kind"], "{listed}");
    assert_eq!("success", listed["outcome"], "{listed}");
    assert!(listed["request_id"].is_string(), "{listed}");
    assert!(listed.get("operator").is_none(), "{listed}");
    names_no_subject(&trail.to_string())?;
    let purposes = trail["purposes"].as_array().ok_or("the purposes")?;
    for declared in listed["purposes"].as_array().ok_or("a record's purposes")? {
        assert!(purposes.contains(declared), "{trail}");
    }
    let (status, filtered) = operator_get(&app, "/operator/audit?kind=operator").await?;
    assert_eq!(StatusCode::OK, status, "{filtered}");
    assert_eq!(0, filtered["page"]["total"], "{filtered}");
    assert_eq!(
        trail["purposes"], filtered["purposes"],
        "the range's purposes, whatever the filter"
    );

    let id = listed["id"].as_str().ok_or("a record id")?;
    let (status, entry) = operator_get(&app, &format!("/operator/audit/{id}")).await?;
    assert_eq!(StatusCode::OK, status, "{entry}");
    assert_eq!("kept", entry["state"], "{entry}");
    assert_eq!(listed, &entry["record"], "the record is the one listed");
    names_no_subject(&entry.to_string())?;

    let (status, _) = operator_get(&app, "/operator/audit/no-such-record").await?;
    assert_eq!(
        StatusCode::NOT_FOUND,
        status,
        "a record the repository does not hold"
    );
    Ok(())
}

#[tokio::test]
async fn an_operator_action_is_recorded_and_listed() -> Result<(), Box<dyn Error>> {
    let nodes = (node_with_rows(&[]).await, node_with_rows(&[]).await);
    let repository = FeedRepository::start().await;
    let dir = tempfile::tempdir()?;
    let settings = settings(
        dir.path(),
        (&nodes.0.uri(), &nodes.1.uri()),
        &repository,
        ("", ""),
        "",
    )?;
    let state = Arc::new(AppState::build(&settings)?);
    let access = Access::new(
        &crate::support::caller::auth(),
        Profile::Production,
        Vec::new(),
    );
    let admin = admin::router(Arc::clone(&state), access, None, None);
    let clear = Request::post("/admin/incidents/999999/clear")
        .header(header::AUTHORIZATION, operator_bearer()?)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"reason":"a synthetic clear"}"#))?;
    let (status, text) = call(admin, clear).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    repository.wait_for(1, SETTLE).await;

    let app = ferrofed_server::router(Arc::clone(&state), &settings_with_room());
    let (status, trail) = operator_get(&app, "/operator/audit?kind=operator").await?;
    assert_eq!(StatusCode::OK, status, "{trail}");
    assert_eq!(1, trail["page"]["total"], "{trail}");
    let action = &trail["page"]["items"][0];
    assert_eq!("operator", action["kind"], "{action}");
    assert_eq!("110113", action["event"]["code"], "an ATNA Security Alert");
    assert_eq!(
        "110132", action["subtypes"][0]["code"],
        "a restricted function"
    );
    assert_eq!("minor-failure", action["outcome"], "the clear answered 404");
    assert_eq!(
        "POST /admin/incidents/{sequence}/clear", action["operation"],
        "the route template, never the path value"
    );
    assert!(action["operator"]["subject"].is_string(), "{action}");
    assert!(
        !trail.to_string().contains("a synthetic clear"),
        "the reason is never recorded"
    );

    let (status, accesses) = operator_get(&app, "/operator/audit?kind=access").await?;
    assert_eq!(StatusCode::OK, status, "{accesses}");
    assert_eq!(0, accesses["page"]["total"], "the filter admits no access");
    Ok(())
}

#[tokio::test]
async fn a_gateway_without_a_repository_says_its_trail_is_not_kept() -> Result<(), Box<dyn Error>> {
    let app = ferrofed_server::router(Arc::new(AppState::default()), &settings_with_room());
    let (status, trail) = operator_get(&app, "/operator/audit").await?;
    assert_eq!(StatusCode::OK, status, "{trail}");
    assert_eq!("not-kept", trail["state"], "{trail}");
    assert_eq!("off", trail["destination"], "{trail}");
    assert!(trail.get("page").is_none(), "never an empty list");
    Ok(())
}

#[tokio::test]
async fn a_range_that_does_not_read_is_refused() -> Result<(), Box<dyn Error>> {
    let app = ferrofed_server::router(Arc::new(AppState::default()), &settings_with_room());
    for query in [
        "from=yesterday",
        "from=2026-12-20T10:00:00Z&to=2026-12-20T09:00:00Z",
    ] {
        let (status, refused) = operator_get(&app, &format!("/operator/audit?{query}")).await?;
        assert_eq!(StatusCode::BAD_REQUEST, status, "{query}: {refused}");
    }
    Ok(())
}
