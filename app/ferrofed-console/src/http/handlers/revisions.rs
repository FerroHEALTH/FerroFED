// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Revisions page, `GET /revisions`, and the actions on the
//! configuration revisions it offers.
//!
//! The page reads where the running revision stands, one page of the
//! history and the revision the address opens (`?revision=`, the newest by
//! default) with the keys it changes against its base; each failed read is
//! drawn as that part's failure. The actions are the gateway's: the apply,
//! confirmation and approval of a revision, the rollback of the running one
//! to the revision before it, the import of a TOML file as a revision that
//! is not applied, and the download of a revision as TOML. Each returns to
//! the page with what it did or the gateway's refusal. No specification
//! governs the console: our own design.

use ferrofed_operator_api::operator::PageRequest;
use ferrofed_operator_api::revision::{self, RevisionId, Standing};
use jiff::Timestamp;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::gateway::revisions::Action;
use crate::gateway::{Failure, Gateway, GatewayError};
use crate::http::middleware::handle_inertia_requests::{ACTION_FAILURE, NOTICE};
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::revisions::{Change, History, Opened, RevisionRow, StandingView};

/// The revisions a page of the history holds.
const PAGE: u64 = 25;

/// The most bytes of TOML an import takes, as the gateway's limit is.
const IMPORT_LIMIT: usize = 1_048_576;

/// The page's address: the revision it opens and the page of the history.
#[laravel::query]
#[derive(Debug)]
pub struct RevisionsQuery {
    /// The revision to open, the newest by default.
    pub revision: Option<u64>,
    /// The page of the history, from 1.
    #[default = 1]
    pub page: u64,
}

/// The form of a rollback: the running revision the page showed, and why.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct RollbackForm {
    /// The running revision.
    pub current: u64,
    /// Why it is rolled back.
    pub reason: Option<String>,
}

/// The form of an import: the newest revision the page showed, why, and
/// the file's TOML text.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct ImportForm {
    /// The newest revision, none before the first.
    pub base: Option<u64>,
    /// Why the file is imported.
    pub reason: Option<String>,
    /// The file's text.
    pub toml: String,
}

/// `GET /revisions`: the standing, the history and the opened revision.
///
/// # Errors
/// Fails with `422` for an address whose query does not parse.
pub async fn index(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let query: RevisionsQuery = request.query().await?;
    let page = query.page.max(1);
    let asked = PageRequest {
        offset: page.saturating_sub(1).saturating_mul(PAGE),
        limit: PAGE,
    };
    let (standing, history) = tokio::join!(
        gateway.admin_report::<Standing>(&token),
        gateway.revisions(&token, asked),
    );
    let current = standing
        .as_ref()
        .ok()
        .and_then(|standing| standing.current.clone());
    let opened_id = query
        .revision
        .and_then(RevisionId::new)
        .or_else(|| standing.as_ref().ok().and_then(|standing| standing.head));
    let opened = match opened_id {
        None => None,
        Some(id) => Some(Part::of(
            "revision",
            opened(&gateway, &token, id).await,
            |(revision, changes)| Opened {
                revision: RevisionRow::of(&revision, current.as_ref()),
                changes,
            },
        )),
    };
    let history = Part::of("revision history", history, |history| History {
        rows: history
            .items
            .iter()
            .map(|revision| RevisionRow::of(revision, current.as_ref()))
            .collect(),
        total: history.total,
    });
    let now = Timestamp::now();
    let standing = Part::of("standing", standing, |standing| {
        StandingView::of(standing, now)
    });
    let action = request
        .session()
        .ok()
        .and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    Ok(inertia::render(
        "Revisions/Index",
        props! { standing => standing, history => history, opened => opened, page => page, action => action },
    ))
}

/// The revision `id` and the keys it changes against its base.
async fn opened(
    gateway: &Gateway,
    token: &crate::gateway::AccessToken,
    id: RevisionId,
) -> Result<(revision::Revision, Vec<Change>), GatewayError> {
    let revision = gateway.revision(token, id).await?;
    let changes = match revision.base {
        None => Vec::new(),
        Some(base) => gateway
            .difference(token, (base, id))
            .await?
            .changes
            .into_iter()
            .map(Change::from)
            .collect(),
    };
    Ok((revision, changes))
}

/// The revision a path names.
fn revision_of(request: &Request) -> laravel::Result<RevisionId> {
    // NOTE: a path that is no revision number names nothing the history could
    // hold, so it is not found.
    request
        .route("revision")
        .and_then(|text| text.parse::<RevisionId>().ok())
        .or_abort(404)
}

/// The page, opened at `revision` when one is named.
fn page_at(revision: Option<RevisionId>) -> Redirect {
    Redirect::to(revision.map_or_else(
        || String::from("/revisions"),
        |id| format!("/revisions?revision={id}"),
    ))
}

/// `back` with the failure `error` met, logged by its kind and status.
fn failed(back: Redirect, error: &GatewayError, action: &'static str) -> Redirect {
    let failure = error.failure();
    tracing::warn!(action, kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
    back.with(ACTION_FAILURE, failure)
}

/// `POST /revisions/{revision}/apply`, `/confirm` or `/approve`: the action
/// on the revision, and back to it.
///
/// # Errors
/// Fails with `404` for a path that names no revision.
pub async fn act(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let id = revision_of(&request)?;
    let (action, notice, named) = match request.route("action") {
        Some("apply") => (Action::Apply, "revisionApplied", "apply revision"),
        Some("confirm") => (Action::Confirm, "revisionConfirmed", "confirm revision"),
        Some("approve") => (Action::Approve, "revisionApproved", "approve revision"),
        _ => return Err(laravel::abort(404)),
    };
    Ok(match gateway.act(&token, id, action).await {
        Ok(()) => page_at(Some(id)).with(NOTICE, notice),
        Err(error) => failed(page_at(Some(id)), &error, named),
    })
}

/// `POST /revisions/rollback`: rolls the running revision back to the one
/// before it.
///
/// # Errors
/// Fails with `422` for a form that names no reason, a reason over the
/// limit, or a running revision that is no revision.
pub async fn roll_back(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let form: RollbackForm = request.parse()?;
    let reason = revision::reason(form.reason.as_deref().unwrap_or_default()).or_abort(422)?;
    let current = RevisionId::new(form.current).or_abort(422)?;
    Ok(match gateway.roll_back(&token, current, reason).await {
        Ok(()) => page_at(None).with(NOTICE, "revisionRolledBack"),
        Err(error) => failed(page_at(None), &error, "roll back"),
    })
}

/// `POST /revisions/import`: saves the file as the revision after the
/// form's base, not applied, and opens it.
///
/// # Errors
/// Fails with `422` for a form that names no reason, a reason over the
/// limit, an empty file or one over 1 MiB, or a base that is no revision.
pub async fn import(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let form: ImportForm = request.parse()?;
    let reason = revision::reason(form.reason.as_deref().unwrap_or_default()).or_abort(422)?;
    laravel::abort_if(
        form.toml.trim().is_empty() || form.toml.len() > IMPORT_LIMIT,
        422,
    )?;
    let base = match form.base {
        None => None,
        Some(number) => Some(RevisionId::new(number).or_abort(422)?),
    };
    Ok(
        match gateway.import(&token, (base, reason), &form.toml).await {
            Ok(imported) => page_at(Some(imported.revision.id)).with(NOTICE, "revisionImported"),
            Err(error) => failed(page_at(None), &error, "import"),
        },
    )
}

/// `GET /revisions/{revision}/export`: the revision as one TOML download; a
/// failed read returns to the page, which draws the failure.
///
/// # Errors
/// Fails with `404` for a path that names no revision.
pub async fn export(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Response> {
    let id = revision_of(&request)?;
    Ok(match gateway.export(&token, id).await {
        Ok(toml) => Download::new(format!("ferrofed-revision-{id}.toml"), toml)
            .content_type("application/toml")
            .into_response(),
        Err(error) => failed(page_at(Some(id)), &error, "export revision").into_response(),
    })
}
