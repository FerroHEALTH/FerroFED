// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The console's routes. A path holds no identifier but the routing ids
//! the gateway's registry mints, so no request line, span or log line
//! carries a patient identifier (§5.4.1, N33).

use ferrohealth_session::paths::{CALLBACK, LAUNCH, LOGIN, LOGOUT, SESSION};
use ferrohealth_session::routes::{callback, launch, login, logout, watch};
use http::Method;
use laravel::routing::Router;

use crate::http::handlers::{
    audit, auth, bindings, consent, credentials, errors, help, integrity, members, membership,
    nodes, overview, preferences, queries, resources, revisions, self_description, services,
    settings, stored_queries, topology, trust,
};
use crate::http::middleware::signed_in::signed_in;
use crate::sign_in::{ConsolePages, EXPIRED, SIGN_IN, SIGNED_OUT};

/// The `web` routes: the sign-in, the pages behind a live session, and the
/// fallback that answers every other path with the not-found page.
pub fn web(route: &mut Router) {
    route.get(LOGIN, login::<ConsolePages>);
    route.get(LAUNCH, launch::<ConsolePages>);
    route.get(CALLBACK, callback::<ConsolePages>);
    route.post(LOGOUT, logout::<ConsolePages>);
    route.on(&[Method::GET, Method::POST], SESSION, watch::<ConsolePages>);
    route.get(SIGN_IN, auth::sign_in);
    route.get(SIGNED_OUT, auth::ended);
    route.get(EXPIRED, auth::ended);
    route.put("/language", preferences::language);
    route.middleware(signed_in).group(|route| {
        route.get("/", overview::show);
        route.get("/preferences", preferences::show);
        route.put("/preferences", preferences::update);
        route.get("/help", help::show);
        route.get("/topology", topology::show);
        route.get("/integrity", integrity::index);
        route.post("/integrity/{sequence}/clear", integrity::clear);
        route.get("/organisations", members::organisations);
        route.get("/organisations/new", membership::create);
        route.post("/organisations/new", membership::store);
        route.get("/organisations/{organisation}", members::organisation);
        route.put("/organisations/{organisation}", membership::update);
        route.delete("/organisations/{organisation}", membership::destroy);
        route.get("/nodes", members::nodes);
        route.get("/nodes/{node}", members::node);
        route.post("/nodes/{node}/probe", members::probe);
        route.put("/nodes/{node}/membership", membership::membership);
        route.get("/nodes/{node}/edit", nodes::edit);
        route.post("/nodes/{node}/edit", nodes::update);
        route.get("/services", services::index);
        route.get("/services/{service}", services::show);
        route.get("/consent", consent::index);
        route.get("/audit", audit::index);
        route.get("/audit/export", audit::export);
        route.get("/trust", trust::index);
        route.get("/revisions", revisions::index);
        route.post("/revisions/rollback", revisions::roll_back);
        route.post("/revisions/import", revisions::import);
        route.get("/revisions/{revision}/export", revisions::export);
        route.post("/revisions/{revision}/{action}", revisions::act);
        route.get("/resources", resources::index);
        route.get("/resources/bindings/{section}", bindings::edit);
        route.post("/resources/bindings/{section}", bindings::update);
        route.delete("/resources/bindings/{section}", bindings::destroy);
        route.get("/settings", settings::show);
        route.put("/settings", settings::update);
        route.get("/self-description", self_description::show);
        route.get("/self-description/export", self_description::export);
        route.put("/endpoints/{endpoint}/credentials", credentials::update);
        route.delete("/endpoints/{endpoint}/credentials", credentials::destroy);
        route.get("/queries", queries::index);
        route.get("/queries/run", queries::console);
        route.post("/queries/run", queries::run);
        route.get("/queries/{query}", queries::show);
        route.get("/stored-queries", stored_queries::index);
        route.get("/stored-queries/new", stored_queries::create);
        route.post("/stored-queries/new", stored_queries::store);
        route.get("/stored-queries/{name}", stored_queries::show);
        route.post(
            "/stored-queries/{name}/{version}/send-again",
            stored_queries::send_again,
        );
    });
    route.fallback(errors::not_found);
}
