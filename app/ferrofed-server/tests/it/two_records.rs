// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A patient one member holds two records of (#2602): both are read in one
//! request to the member and the answer says there were two, and nothing is
//! chosen between them where one EHR has to be. §5.2 and N7 speak of one
//! `ehr_id` per node, so no specification governs these: our own design.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;
use std::path::Path;

use axum::Router;
use axum::body::Body;
use ferrofed_testkit::mock::Server;
use http::{Request, StatusCode};
use serde::Deserialize;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::facade::{
    EHR_A, EHR_B, NAMESPACE, PATIENT, body, crossref, gateway, node_answering, patient_query, post,
    received, registry, schema, wire,
};
use crate::support::{call, error_body};

type TestResult = Result<(), Box<dyn Error>>;

/// The patient's second record at node A.
const SECOND_A: &str = "3333cccc-3333-4333-8333-333333333333";

/// A gateway whose cross-reference holds two records of the patient at node
/// A, the second as `old` when `old`, and one at node B when `at_b`.
fn over(
    dir: &Path,
    (a, b): (&Server, &Server),
    old: bool,
    at_b: bool,
) -> Result<Router, Box<dyn Error>> {
    let mut rows = crossref(&[("node-a", EHR_A), ("node-a", SECOND_A)]);
    if old {
        rows.push_str("old = true\n");
    }
    if at_b {
        rows.push_str(&crossref(&[("node-b", EHR_B)]));
    }
    gateway(
        dir,
        &registry(&a.uri(), &b.uri(), ""),
        "profile = \"development\"",
        &rows,
    )
}

/// The members of an answer these cases read.
#[derive(Deserialize)]
struct Answered {
    meta: Meta,
}

/// `meta`.
#[derive(Deserialize)]
struct Meta {
    federation: Reported,
}

/// `meta.federation`.
#[derive(Deserialize)]
struct Reported {
    endpoints: Vec<Endpoint>,
}

/// One entry of `meta.federation.endpoints[]`.
#[derive(Deserialize)]
struct Endpoint {
    id: String,
    ehr_count: Option<u64>,
    #[serde(default)]
    former_ehr_ids: Vec<String>,
}

/// The `ehr_count` of the endpoint `id` in the answer `text`.
fn counted(text: &str, id: &str) -> Result<(Option<u64>, Vec<String>), Box<dyn Error>> {
    let answer: Answered = serde_json::from_str(text)?;
    let endpoints = answer.meta.federation.endpoints;
    let endpoint = endpoints
        .into_iter()
        .find(|endpoint| endpoint.id == id)
        .ok_or("the endpoint is reported")?;
    Ok((endpoint.ehr_count, endpoint.former_ehr_ids))
}

// conformance: CP-26
#[tokio::test]
async fn both_records_are_read_in_one_request_and_the_answer_counts_them() -> TestResult {
    let a = node_answering("8849182a-1d4b-4e3d-a3f3-f303d2f4f34b::cdr-a.example.org::1").await;
    let b = node_answering("6ba7b810-9dad-41d1-80b4-00c04fd430c8::cdr-b.example.org::1").await;
    let dir = tempfile::tempdir()?;
    let app = over(dir.path(), (&a, &b), false, true)?;
    let (status, text) = call(app, post(body(&patient_query())?)?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    schema::validate(&text)?;
    let sent = received(&a).await?;
    let [sent] = sent.as_slice() else {
        return Err(format!("one request asks for both: {sent:?}").into());
    };
    let scoped = format!("MATCHES {{'{EHR_A}', '{SECOND_A}'}}");
    assert!(sent.contains(&scoped), "{sent}");
    assert_eq!(
        (Some(2), Vec::new()),
        counted(&text, "node-a-pub")?,
        "both are in use: {text}"
    );
    assert_eq!(
        (None, Vec::new()),
        counted(&text, "node-b-pub")?,
        "one record is not remarked on: {text}"
    );
    wire(&a)
        .await?
        .assert_withholds(&[PATIENT, NAMESPACE], "both records (§5.4.1, N33)");
    Ok(())
}

// NOTE: FHIR R4 identifier-use: `old` is "no longer considered valid, but may be relevant for
// search purposes. E.g. Changes to identifier schemes, account merges"; PIXm is silent on it.
#[tokio::test]
async fn a_former_record_is_read_and_named_as_one() -> TestResult {
    let a = node_answering("8849182a-1d4b-4e3d-a3f3-f303d2f4f34b::cdr-a.example.org::1").await;
    let b = Server::start().await;
    let dir = tempfile::tempdir()?;
    let app = over(dir.path(), (&a, &b), true, false)?;
    let (status, text) = call(app, post(body(&patient_query())?)?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    schema::validate(&text)?;
    let sent = received(&a).await?;
    let [sent] = sent.as_slice() else {
        return Err(format!("one request asks for both: {sent:?}").into());
    };
    assert!(sent.contains(EHR_A) && sent.contains(SECOND_A), "{sent}");
    assert_eq!(
        (Some(2), vec![SECOND_A.to_owned()]),
        counted(&text, "node-a-pub")?,
        "{text}"
    );
    Ok(())
}

/// The read of the patient's EHR by subject.
fn by_subject() -> Result<Request<Body>, http::Error> {
    Request::get(format!(
        "/v1/ehr?subject_id={PATIENT}&subject_namespace={NAMESPACE}"
    ))
    .body(Body::empty())
}

#[tokio::test]
async fn one_ehr_by_subject_is_not_chosen_between_two_current_records() -> TestResult {
    let (a, b) = (Server::start().await, Server::start().await);
    let dir = tempfile::tempdir()?;
    let app = over(dir.path(), (&a, &b), false, false)?;
    let (status, text) = call(app, by_subject()?).await?;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    let error = error_body(&text)?;
    assert_eq!("subject-records", error.code);
    assert!(error.message.contains("node-a-pub"), "{}", error.message);
    assert!(
        !text.contains(EHR_A) && !text.contains(PATIENT),
        "neither record nor the patient is quoted: {text}"
    );
    assert!(received(&a).await?.is_empty(), "no member is asked");
    Ok(())
}

#[tokio::test]
async fn one_ehr_by_subject_is_the_record_that_is_not_old() -> TestResult {
    let (a, b) = (Server::start().await, Server::start().await);
    Mock::given(method("GET"))
        .and(path(format!("/v1/ehr/{EHR_A}")))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            format!(r#"{{"ehr_id":{{"value":"{EHR_A}"}}}}"#).into_bytes(),
            "application/json",
        ))
        .mount(&a)
        .await;
    let dir = tempfile::tempdir()?;
    let app = over(dir.path(), (&a, &b), true, false)?;
    let (status, text) = call(app, by_subject()?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert!(text.contains(EHR_A), "{text}");
    Ok(())
}
