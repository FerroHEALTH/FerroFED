// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Each member node's answer times on `GET {base}/operator/nodes`, and the
//! operator's probe of one node at `POST /admin/nodes/{node_id}/probe`: the
//! probe asks each active endpoint of the node for the `OPTIONS` of its
//! service root, records what each showed, and is admitted only for the
//! operator scope and recorded with its operator. Neither names a patient.
//! No specification governs the operator surface: our own design.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use ferrofed_identity::profile::Profile;
use ferrofed_operator_api::health::Observed;
use ferrofed_operator_api::nodes::{NodeReport, ProbeReport};
use ferrofed_server::admin::{self, Access, FINISHED};
use ferrofed_server::node_times::PROBE;
use ferrofed_server::state::AppState;
use ferrofed_testkit::mock::Server;
use ferrofed_testkit::unreachable;
use ferrohealth_telemetry::section::{DEFAULT_FILTER, Rendering};
use http::{Request, StatusCode, header};
use serde::Deserialize;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::facade::{gateway_within_state, registry};
use crate::support::caller::{ISSUER, bearer, operator_bearer};
use crate::support::console::subscriber;
use crate::support::{self, Logs, error_body, send_as_is};

type TestResult = Result<(), Box<dyn Error>>;

/// The name of the replica the gateway runs as.
const REPLICA: &str = "ferrofed-3";

/// The display name the registry gives organisation A.
const ORGANISATION_A: &str = "Example Hospital A";

/// A peer off loopback, so only the gate admits it.
const REMOTE: ([u8; 4], u16) = ([192, 0, 2, 11], 40_001);

/// An ITS-REST `Options` a node answers its service root with.
const OPTIONS: &str = r#"{"solution":"synthetic-cdr","restapi_specs_version":"1.1.0"}"#;

/// A node answering the `OPTIONS` of its service root with `status`, an
/// ITS-REST `Options` when it is `200`, `expected` times.
async fn node_probed(status: u16, expected: u64) -> Server {
    let server = Server::start().await;
    let answer = if status == 200 {
        ResponseTemplate::new(status).set_body_raw(OPTIONS.as_bytes().to_vec(), "application/json")
    } else {
        ResponseTemplate::new(status).set_body_raw(
            br#"{"message":"synthetic node failure"}"#.to_vec(),
            "application/json",
        )
    };
    Mock::given(method("OPTIONS"))
        .and(path("/v1/"))
        .respond_with(answer)
        .expect(expected)
        .mount(&server)
        .await;
    server
}

/// The gateway over node A at `a` and node B at `b`, with its state.
fn gateway(
    dir: &std::path::Path,
    a: &str,
    b: &str,
) -> Result<(Router, Arc<AppState>), Box<dyn Error>> {
    gateway_within_state(
        dir,
        &registry(a, b, "").replacen(
            "id = \"org-a\"\n",
            &format!("id = \"org-a\"\nname = \"{ORGANISATION_A}\"\n"),
            1,
        ),
        "profile = \"development\"",
        &format!("[gateway]\nreplica = \"{REPLICA}\"\n"),
        (2_000, 3_000),
    )
}

/// The admin listener's application over `state`, in production.
fn admin_over(state: &Arc<AppState>) -> Router {
    let access = Access::new(&support::caller::auth(), Profile::Production, Vec::new());
    admin::router(Arc::clone(state), access, None, None)
        .layer(MockConnectInfo(SocketAddr::from(REMOTE)))
}

/// The probe path of `node`.
fn probe_path(node: &str) -> String {
    PROBE.replace("{node_id}", node)
}

/// The status and body text of `request` through `app`, sent as it is.
async fn answer(
    app: &Router,
    request: Request<Body>,
) -> Result<(StatusCode, String), Box<dyn Error>> {
    let response = send_as_is(app.clone(), request).await?;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024).await?;
    Ok((status, String::from_utf8(bytes.to_vec())?))
}

/// The probe of `node` as `authorization`, with `payload`.
async fn probe(
    admin: &Router,
    node: &str,
    authorization: Option<&str>,
    payload: Body,
) -> Result<(StatusCode, String), Box<dyn Error>> {
    let mut request = Request::post(probe_path(node));
    if let Some(value) = authorization {
        request = request.header(header::AUTHORIZATION, value);
    }
    answer(admin, request.body(payload)?).await
}

/// The node report as the operator reads it.
async fn nodes(app: &Router) -> Result<NodeReport, Box<dyn Error>> {
    let request = Request::get("/operator/nodes")
        .header(header::AUTHORIZATION, operator_bearer()?)
        .body(Body::empty())?;
    let (status, text) = answer(app, request).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    Ok(serde_json::from_str(&text)?)
}

#[tokio::test]
async fn a_node_never_asked_is_reported_unknown_with_no_times() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (app, _state) = gateway(dir.path(), unreachable::BASE, "http://127.0.0.1:0/b")?;
    let report = nodes(&app).await?;
    assert_eq!(REPLICA, report.replica);
    let ids: Vec<&str> = report.nodes.iter().map(|node| node.node.as_str()).collect();
    assert_eq!(vec!["node-a", "node-b"], ids);
    let organisations: Vec<_> = report
        .organisations
        .iter()
        .map(|organisation| (organisation.organisation.as_str(), organisation.times))
        .collect();
    assert_eq!(vec![("org-a", None), ("org-b", None)], organisations);
    let node = report.nodes.first().ok_or("node A")?;
    assert_eq!(
        ("org-a", Some(ORGANISATION_A)),
        (
            node.organisation.as_str(),
            node.organisation_name.as_deref()
        )
    );
    assert_eq!(Observed::Unknown, node.state);
    assert_eq!((None, None), (node.times, node.last_answer));
    let endpoint = node.endpoints.first().ok_or("an endpoint of node A")?;
    assert_eq!("node-a-pub", endpoint.endpoint);
    assert!(endpoint.series.is_empty(), "{endpoint:?}");
    Ok(())
}

#[tokio::test]
async fn a_probe_reaches_the_node_and_its_answer_time_reaches_the_report() -> TestResult {
    let dir = tempfile::tempdir()?;
    let a = node_probed(200, 1).await;
    let (app, state) = gateway(dir.path(), &a.uri(), "http://127.0.0.1:0/b")?;
    let (status, text) = probe(
        &admin_over(&state),
        "node-a",
        Some(&operator_bearer()?),
        Body::empty(),
    )
    .await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let probed: ProbeReport = serde_json::from_str(&text)?;
    assert_eq!(
        ("node-a", REPLICA),
        (probed.node.as_str(), probed.replica.as_str())
    );
    let endpoint = probed.endpoints.first().ok_or("the probed endpoint")?;
    assert_eq!(
        ("node-a-pub", Observed::Up, Some(200)),
        (endpoint.endpoint.as_str(), endpoint.state, endpoint.status)
    );
    let report = nodes(&app).await?;
    let node = report.nodes.first().ok_or("node A")?;
    assert_eq!(
        Observed::Up,
        node.state,
        "the probe updates the observed state"
    );
    assert!(node.times.is_some(), "{node:?}");
    assert!(node.last_answer.is_some(), "{node:?}");
    let endpoint = node.endpoints.first().ok_or("an endpoint of node A")?;
    let hour = endpoint.series.last().ok_or("an hour of the series")?;
    assert_eq!((1, 0), (hour.answered, hour.unanswered), "{hour:?}");
    let other = report.nodes.get(1).ok_or("node B")?;
    assert_eq!(Observed::Unknown, other.state, "node B was not asked");
    let [a, b] = report.organisations.as_slice() else {
        panic!("two organisations: {report:?}");
    };
    assert_eq!(
        node.times, a.times,
        "one node's organisation is timed over the same samples"
    );
    assert_eq!(None, b.times, "organisation B was not asked");
    Ok(())
}

#[tokio::test]
async fn a_node_that_fails_the_probe_is_failing_with_its_status() -> TestResult {
    let dir = tempfile::tempdir()?;
    let a = node_probed(503, 1).await;
    let (app, state) = gateway(dir.path(), &a.uri(), "http://127.0.0.1:0/b")?;
    let (status, text) = probe(
        &admin_over(&state),
        "node-a",
        Some(&operator_bearer()?),
        Body::empty(),
    )
    .await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let probed: ProbeReport = serde_json::from_str(&text)?;
    let endpoint = probed.endpoints.first().ok_or("the probed endpoint")?;
    assert_eq!(
        (Observed::Failing, Some(503)),
        (endpoint.state, endpoint.status)
    );
    let report = nodes(&app).await?;
    let node = report.nodes.first().ok_or("node A")?;
    assert_eq!(Observed::Failing, node.state);
    assert!(node.last_answer.is_some(), "a 503 is an answer: {node:?}");
    Ok(())
}

#[tokio::test]
async fn a_node_that_cannot_be_reached_is_down_with_no_status_and_no_answer() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (app, state) = gateway(dir.path(), unreachable::BASE, "http://127.0.0.1:0/b")?;
    let (status, text) = probe(
        &admin_over(&state),
        "node-a",
        Some(&operator_bearer()?),
        Body::empty(),
    )
    .await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let probed: ProbeReport = serde_json::from_str(&text)?;
    let endpoint = probed.endpoints.first().ok_or("the probed endpoint")?;
    assert_eq!((Observed::Down, None), (endpoint.state, endpoint.status));
    let report = nodes(&app).await?;
    let node = report.nodes.first().ok_or("node A")?;
    assert_eq!(Observed::Down, node.state);
    assert_eq!(None, node.last_answer, "{node:?}");
    let endpoint = node.endpoints.first().ok_or("an endpoint of node A")?;
    let hour = endpoint.series.last().ok_or("an hour of the series")?;
    assert_eq!((0, 1), (hour.answered, hour.unanswered), "{hour:?}");
    Ok(())
}

#[tokio::test]
async fn the_probe_is_refused_without_the_operator_scope_and_asks_no_node() -> TestResult {
    let dir = tempfile::tempdir()?;
    let a = node_probed(200, 0).await;
    let (_app, state) = gateway(dir.path(), &a.uri(), "http://127.0.0.1:0/b")?;
    let admin = admin_over(&state);
    for (authorization, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(bearer()?), StatusCode::FORBIDDEN),
    ] {
        let (status, text) =
            probe(&admin, "node-a", authorization.as_deref(), Body::empty()).await?;
        assert_eq!(expected, status, "{text}");
    }
    Ok(())
}

#[tokio::test]
async fn the_node_report_is_refused_without_the_operator_scope() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (app, _state) = gateway(dir.path(), unreachable::BASE, "http://127.0.0.1:0/b")?;
    let unauthenticated = Request::get("/operator/nodes").body(Body::empty())?;
    let (status, text) = answer(&app, unauthenticated).await?;
    assert_eq!(StatusCode::UNAUTHORIZED, status, "{text}");
    let caller = Request::get("/operator/nodes")
        .header(header::AUTHORIZATION, bearer()?)
        .body(Body::empty())?;
    let (status, text) = answer(&app, caller).await?;
    assert_eq!(StatusCode::FORBIDDEN, status, "{text}");
    assert!(!text.contains("node-a"), "no node is named: {text}");
    Ok(())
}

#[tokio::test]
async fn a_node_the_registry_does_not_hold_is_404_and_a_body_is_400() -> TestResult {
    let dir = tempfile::tempdir()?;
    let a = node_probed(200, 0).await;
    let (_app, state) = gateway(dir.path(), &a.uri(), "http://127.0.0.1:0/b")?;
    let admin = admin_over(&state);
    let (status, text) = probe(&admin, "node-z", Some(&operator_bearer()?), Body::empty()).await?;
    assert_eq!(
        (StatusCode::NOT_FOUND, "not-found".to_owned()),
        (status, error_body(&text)?.code),
        "{text}"
    );
    let (status, text) = probe(
        &admin,
        "node-a",
        Some(&operator_bearer()?),
        Body::from("synthetic"),
    )
    .await?;
    assert_eq!(
        (StatusCode::BAD_REQUEST, "body-invalid".to_owned()),
        (status, error_body(&text)?.code),
        "{text}"
    );
    Ok(())
}

#[tokio::test]
async fn a_gateway_without_a_registry_reports_no_node_and_cannot_probe() -> TestResult {
    let state = Arc::new(AppState::default());
    let (status, text) = probe(
        &admin_over(&state),
        "node-a",
        Some(&operator_bearer()?),
        Body::empty(),
    )
    .await?;
    assert_eq!(StatusCode::NOT_IMPLEMENTED, status, "{text}");
    Ok(())
}

/// The fields of an admin action record the test reads.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Record {
    event: String,
    issuer: Option<String>,
    subject: Option<String>,
    action: Option<String>,
    outcome: Option<String>,
}

#[tokio::test]
async fn the_probe_is_recorded_with_the_operator_who_ran_it() -> TestResult {
    let dir = tempfile::tempdir()?;
    let a = node_probed(200, 1).await;
    let (_app, state) = gateway(dir.path(), &a.uri(), "http://127.0.0.1:0/b")?;
    let admin = admin_over(&state);
    let logs = Logs::default();
    let capture = subscriber(Rendering::Json, DEFAULT_FILTER, false, logs.clone())?;
    let guard = tracing::subscriber::set_default(capture);
    let (status, text) = probe(&admin, "node-a", Some(&operator_bearer()?), Body::empty()).await?;
    drop(guard);
    assert_eq!(StatusCode::OK, status, "{text}");
    let log = logs.text();
    let mut finished = Vec::new();
    for line in log.lines() {
        let record: Record = serde_json::from_str(line)?;
        if record.event == FINISHED {
            finished.push(record);
        }
    }
    assert_eq!(1, finished.len(), "{log}");
    let record = finished.first().ok_or("a record")?;
    assert_eq!(Some(ISSUER), record.issuer.as_deref());
    assert_eq!(
        Some(support::caller::claims().sub.as_str()),
        record.subject.as_deref()
    );
    assert_eq!(
        Some(format!("POST {PROBE}").as_str()),
        record.action.as_deref()
    );
    assert_eq!(Some("200"), record.outcome.as_deref());
    Ok(())
}
