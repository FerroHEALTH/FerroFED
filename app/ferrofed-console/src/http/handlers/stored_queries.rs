// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Stored queries pages.
//!
//! `GET /stored-queries` draws the registry;
//! `GET /stored-queries/{name}`, one stored query with its versions and
//! each member's copy of the version shown; `POST
//! /stored-queries/{name}/{version}/send-again`, the drift repair; and
//! `/stored-queries/new`, the form for a new version, which a `GET` draws
//! and a `POST` saves.
//!
//! A stored query's name and version are the only identifiers in an
//! address, and a definition names no patient (§12.7, §5.4.1, N33).

use std::collections::BTreeMap;

use ferrofed_operator_api::query::QueryListRequest;
use http::StatusCode;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;
use serde::Serialize;

use crate::gateway::stored::{Saved, StoredAt};
use crate::gateway::{AccessToken, Failure, Gateway};
use crate::http::middleware::handle_inertia_requests::NOTICE;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::stored::{Copies, Detail, registry};

/// The session key of the failure of an action, which the page it returns
/// to draws once.
const ACTION_FAILURE: &str = "actionFailure";

/// What the gateway offers for stored queries, as it describes itself
/// (§7a.2).
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct Offers {
    /// Whether it holds a stored-query registry.
    registry: bool,
    /// Whether it sends a version to every member.
    fan_out: bool,
    /// Whether the console can run the admin listener's actions.
    admin: bool,
}

/// What the gateway offers, read from its self-description.
async fn offers(gateway: &Gateway, token: &AccessToken) -> Part<Offers> {
    let admin = gateway.has_admin();
    Part::of(
        "self-description",
        gateway.report::<OptionsRoot>(token).await,
        |description| {
            let definition = &description.federation.definition;
            Offers {
                registry: definition.stored_query_registry() == Some(true),
                fan_out: definition.stored_query_fan_out() == Some(true),
                admin,
            }
        },
    )
}

/// `GET /stored-queries`: every stored query by name, with its runs of the
/// last day.
pub async fn index(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let runs_asked = QueryListRequest {
        offset: 0,
        limit: 1,
        result: None,
        search: None,
    };
    let (held, runs, offered) = tokio::join!(
        gateway.registry(&token, None),
        gateway.queries(&token, &runs_asked),
        offers(&gateway, &token),
    );
    let registry = Part::of("stored queries", held, registry);
    let runs = Part::of("query record", runs, |log| log.summary.stored);
    inertia::render(
        "StoredQueries/Index",
        props! { registry => registry, runs => runs, offers => offered },
    )
}

/// The version a stored query's page shows, from its address.
#[laravel::query]
#[derive(Debug)]
pub struct ShowQuery {
    /// The version, none for the newest.
    pub version: Option<String>,
}

/// `GET /stored-queries/{name}`: one stored query, every version, and each
/// member's copy of the version shown where the gateway distributes.
///
/// # Errors
/// Fails with `404` for a path that is no qualified name.
pub async fn show(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let name = request
        .route("name")
        .filter(|name| StoredAt::new(name, "0.0.0").is_some())
        .or_abort(404)?
        .to_owned();
    let asked: ShowQuery = request.query().await?;
    let action = request
        .session()
        .ok()
        .and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    let (held, offered) = tokio::join!(
        gateway.registry(&token, Some(&name)),
        offers(&gateway, &token)
    );
    let detail = Part::of("stored query", held, |held| Detail::of(&name, held));
    let shown = match &detail {
        Part::Read { value: Some(value) } => asked
            .version
            .filter(|version| value.versions.iter().any(|held| &held.version == version))
            .or_else(|| value.versions.first().map(|held| held.version.clone())),
        Part::Read { value: None } | Part::Failed { .. } => None,
    };
    let fans_out = matches!(offered, Part::Read { value } if value.fan_out);
    let copies = match shown
        .as_deref()
        .and_then(|version| StoredAt::new(&name, version))
    {
        Some(at) if fans_out => Some(Part::of(
            "stored query copies",
            gateway.copies(&token, &at).await,
            Copies::from,
        )),
        _ => None,
    };
    Ok(inertia::render(
        "StoredQueries/Show",
        props! {
            name => name,
            detail => detail,
            shown => shown,
            copies => copies,
            offers => offered,
            action => action,
        },
    ))
}

/// `POST /stored-queries/{name}/{version}/send-again`: sends the held
/// version to every member again from the admin listener, and returns to
/// the stored query's page, which reads each member's copy afresh.
///
/// # Errors
/// Fails with `404` for a path that is no stored-query version.
pub async fn send_again(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let at = request
        .route("name")
        .zip(request.route("version"))
        .and_then(|(name, version)| StoredAt::new(name, version))
        .or_abort(404)?;
    let back = Redirect::to(shown_at(&at));
    Ok(match gateway.send_again(&token, &at).await {
        Ok(sent) => back.with(NOTICE, sent_notice(sent.status)),
        Err(error) => {
            let failure = error.failure();
            tracing::warn!(action = "send again", kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
            back.with(ACTION_FAILURE, failure)
        }
    })
}

/// The address of `at`'s page, showing its version.
fn shown_at(at: &StoredAt) -> String {
    format!("/stored-queries/{}?version={}", at.name(), at.version())
}

/// The notice of a distribution the gateway answered with `status`.
fn sent_notice(status: StatusCode) -> &'static str {
    match status {
        StatusCode::OK => "sentEverywhere",
        StatusCode::MULTI_STATUS => "sentPartly",
        _ => "sentNowhere",
    }
}

/// The form's starting point, from its address.
#[laravel::query]
#[derive(Debug)]
pub struct NewQuery {
    /// The stored query a new version is for, none for a new name.
    pub name: Option<String>,
}

/// The newest version of `name`, read from the registry.
async fn newest(gateway: &Gateway, token: &AccessToken, name: &str) -> Option<String> {
    // NOTE: no specification governs this: our own design; the newest version is a
    // hint beside the form, and the gateway refuses a version it holds already.
    let held = gateway.registry(token, Some(name)).await.ok()?;
    Detail::of(name, held).and_then(|detail| {
        detail
            .versions
            .into_iter()
            .next()
            .map(|version| version.version)
    })
}

/// `GET /stored-queries/new`: the form for a new version.
///
/// # Errors
/// Fails with `422` for an address that is not the form's.
pub async fn create(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let asked: NewQuery = request.query().await?;
    let name = asked
        .name
        .filter(|name| StoredAt::new(name, "0.0.0").is_some());
    let (offered, newest) = match &name {
        Some(name) => tokio::join!(offers(&gateway, &token), newest(&gateway, &token, name)),
        None => (offers(&gateway, &token).await, None),
    };
    Ok(inertia::render(
        "StoredQueries/New",
        props! { offers => offered, name => name, newest => newest },
    ))
}

/// The form for a new version.
#[laravel::input]
#[derive(Clone)]
pub struct VersionForm {
    /// The qualified name.
    pub name: Option<String>,
    /// The `major.minor.patch` version.
    pub version: Option<String>,
    /// The AQL.
    pub aql: Option<String>,
    /// Whether to send it to every member.
    #[serde(default)]
    pub distribute: bool,
}

impl std::fmt::Debug for VersionForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VersionForm")
            .field("distribute", &self.distribute)
            .finish_non_exhaustive()
    }
}

impl VersionForm {
    /// The version and AQL the form asks to save, or the fields it got
    /// wrong, each with the message key the page draws.
    fn checked(&self) -> Result<(StoredAt, String), BTreeMap<&'static str, &'static str>> {
        let mut problems = BTreeMap::new();
        let name = self.name.as_deref().map_or_default(str::trim);
        let version = self.version.as_deref().map_or_default(str::trim);
        if StoredAt::new(name, "0.0.0").is_none() {
            problems.insert("name", "nameInvalid");
        }
        if StoredAt::new("org.example::name", version).is_none() {
            problems.insert("version", "versionInvalid");
        }
        let aql = self.aql.as_deref().map_or_default(str::trim);
        if aql.is_empty() {
            problems.insert("aql", "aqlRequired");
        }
        match StoredAt::new(name, version) {
            Some(at) if problems.is_empty() => Ok((at, aql.to_owned())),
            _ => Err(problems),
        }
    }
}

/// `POST /stored-queries/new`: saves the form's version, and returns to
/// its page, or draws the form again with the fields to correct or the
/// gateway's refusal.
///
/// # Errors
/// Fails with `422` for a body that is not the form's.
pub async fn store(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Response> {
    let form: VersionForm = request.parse()?;
    let refused = |offered,
                   problems: Option<BTreeMap<&'static str, &'static str>>,
                   failure: Option<Failure>| {
        inertia::render(
            "StoredQueries/New",
            props! {
                offers => offered,
                name => form.name.clone(),
                newest => Option::<String>::None,
                problems => problems,
                failure => failure,
            },
        )
        .into_response()
    };
    let (at, aql) = match form.checked() {
        Ok(checked) => checked,
        Err(problems) => {
            return Ok(refused(
                offers(&gateway, &token).await,
                Some(problems),
                None,
            ));
        }
    };
    match gateway.save(&token, &at, &aql, form.distribute).await {
        Ok(saved) => {
            let notice = match saved {
                Saved::Held => "versionSaved",
                Saved::Sent(sent) => sent_notice(sent.status),
            };
            Ok(Redirect::to(shown_at(&at))
                .with(NOTICE, notice)
                .into_response())
        }
        Err(error) => {
            let failure = error.failure();
            tracing::warn!(action = "save version", kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
            Ok(refused(offers(&gateway, &token).await, None, Some(failure)))
        }
    }
}
