// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The routes the operator console may ask for, each held to what the gateway
//! serves.
//!
//! The console's suite answers nothing but the list
//! `ferrofed-console/tests/served/routes.txt`, so a route this gateway does
//! not serve cannot stand in it. No specification governs this: our own test
//! design.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;

use axum::body::Body;
use http::{Request, StatusCode, header};

use crate::base_url::gateway_at;
use crate::request_log::logged;
use crate::revisions::Gateway;
use crate::support::caller::operator_bearer;
use crate::support::{call, request_lines};

type TestResult = Result<(), Box<dyn Error>>;

/// The list the console's suite reads.
const ROUTES: &str = include_str!("../../../ferrofed-console/tests/served/routes.txt");

/// The methods and paths the list names on `listener`.
fn routes(listener: &str) -> Vec<(&'static str, &'static str)> {
    ROUTES
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut words = line.split(' ');
            (words.next() == Some(listener)).then_some(())?;
            Some((words.next()?, words.next()?))
        })
        .collect()
}

/// `template` with an invented value for each of its parameters.
fn filled(template: &str) -> String {
    template
        .split('/')
        .map(|segment| match segment {
            "{qualified_query_name}" => "org.example::vital_signs",
            "{version}" => "1.0.0",
            "{query_id}" => "0b7e5c1a-2f4d-4c8e-9a61-3d5f7e9b1c20",
            "{section}" => "pixm",
            "{id}" | "{other}" | "{sequence}" => "1",
            named if named.starts_with('{') => "synthetic-id",
            literal => literal,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The operator's request of `method` to `path`.
fn asked(method: &str, path: &str) -> Result<Request<Body>, Box<dyn Error>> {
    Ok(Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, operator_bearer()?)
        .body(Body::empty())?)
}

/// `route` without the names of its parameters, which the console and the
/// gateway may give differently.
fn unnamed(route: &str) -> String {
    route
        .split('/')
        .map(|segment| {
            if segment.starts_with('{') {
                "{}"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[test]
fn the_client_listener_serves_each_route_under_its_own_template() -> TestResult {
    let dir = tempfile::tempdir()?;
    let app = gateway_at(
        dir.path(),
        "/",
        "http://127.0.0.1:9/a",
        "http://127.0.0.1:9/b",
    )?;
    let listed = routes("client");
    assert!(!listed.is_empty(), "the list names the client listener");
    for (method, template) in listed {
        let text = logged(&app, "info", vec![asked(method, &filled(template))?])?;
        let lines = request_lines(&text)?;
        let line = lines.first().ok_or("one request line")?;
        assert_eq!(
            Some(unnamed(template)),
            line.route.as_deref().map(unnamed),
            "{method} {template}"
        );
        assert_ne!(
            Some(StatusCode::METHOD_NOT_ALLOWED.as_u16()),
            line.status,
            "{method} {template}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_admin_listener_serves_each_route() -> TestResult {
    let gateway = Gateway::build("", None)?;
    let listed = routes("admin");
    assert!(!listed.is_empty(), "the list names the admin listener");
    for (method, template) in listed {
        let (status, body) = call(gateway.admin(), asked(method, &filled(template))?).await?;
        // NOTE: our own design, the listener answers a path it does not serve with a bare 404, and
        // a resource a route does not find with a body that says so.
        assert!(
            status != StatusCode::NOT_FOUND || !body.is_empty(),
            "{method} {template} is not served"
        );
        assert_ne!(
            StatusCode::METHOD_NOT_ALLOWED,
            status,
            "{method} {template}"
        );
    }
    let (status, body) = call(gateway.admin(), asked("GET", "/admin/nothing")?).await?;
    assert_eq!(
        (StatusCode::NOT_FOUND, ""),
        (status, body.as_str()),
        "a path the listener does not serve"
    );
    Ok(())
}
