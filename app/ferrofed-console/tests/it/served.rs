// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The routes the gateway serves, which every call of the console is held to.
//!
//! `conformance/console-routes.txt` names them by listener, and the gateway's own
//! suite proves that it serves each. [`guard`] stands before every other
//! answer of a test gateway and fails the case that asked for anything else,
//! so no stub can hide a page that never works. `tests/served/served.ts`
//! holds the stub of the browser suite to the same list. No specification
//! governs this: our own test design.

use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The listeners of a gateway.
#[derive(Clone, Copy)]
pub(crate) enum Listener {
    /// The one its clients call, with the operator surface.
    Client,
    /// The admin listener.
    Admin,
}

/// The list of the served routes.
const ROUTES: &str = include_str!("../../../../conformance/console-routes.txt");

/// Whether the gateway serves `method` on `path` at `listener`; a parameter
/// takes any one segment that is not empty.
fn serves(listener: Listener, method: &str, path: &str) -> bool {
    let named = match listener {
        Listener::Client => "client",
        Listener::Admin => "admin",
    };
    ROUTES
        .lines()
        .filter(|line| !line.starts_with('#'))
        .any(|line| {
            let mut words = line.split(' ');
            words.next() == Some(named)
                && words.next() == Some(method)
                && words.next().is_some_and(|route| takes(route, path))
        })
}

/// Whether `route` takes `path`.
fn takes(route: &str, path: &str) -> bool {
    route.split('/').count() == path.split('/').count()
        && route.split('/').zip(path.split('/')).all(|(own, asked)| {
            if own.starts_with('{') {
                !asked.is_empty()
            } else {
                own == asked
            }
        })
}

/// Fails the case whose console asks `gateway`, the `listener` of a test
/// gateway, for a route the gateway does not serve there.
pub(crate) async fn guard(gateway: &MockServer, listener: Listener) {
    Mock::given(move |request: &Request| {
        !serves(listener, request.method.as_str(), request.url.path())
    })
    .respond_with(ResponseTemplate::new(404))
    .with_priority(1)
    .expect(0)
    .named("a call to a route the gateway does not serve")
    .mount(gateway)
    .await;
}

#[test]
fn a_route_outside_the_its_rest_prefix_is_not_served() {
    assert!(serves(Listener::Client, "POST", "/v1/query/aql"));
    assert!(!serves(Listener::Client, "POST", "/query/aql"));
}

#[test]
fn a_route_is_served_by_its_own_listener_and_method_alone() {
    assert!(serves(Listener::Admin, "GET", "/admin/config"));
    assert!(!serves(Listener::Client, "GET", "/admin/config"));
    assert!(!serves(Listener::Admin, "DELETE", "/admin/config"));
}

#[test]
fn a_parameter_takes_one_segment_and_never_none() {
    assert!(serves(Listener::Admin, "GET", "/admin/config/revisions/5"));
    assert!(!serves(Listener::Admin, "GET", "/admin/config/revisions/"));
    assert!(!serves(
        Listener::Admin,
        "GET",
        "/admin/config/revisions/5/6"
    ));
}
