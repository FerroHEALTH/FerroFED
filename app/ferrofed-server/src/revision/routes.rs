// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The configuration revisions on the admin listener, served only under
//! `config.ui = "managed"`.
//!
//! Every route is admitted by client authentication for the issuer's
//! operator scope, as every other admin action is
//! ([`crate::admin::operator_only`], [`crate::admin::operator_read`]); a
//! write records the [`Operator`] in the revision or the mark it makes.
//!
//! | Route | Answer |
//! |---|---|
//! | `GET` [`CONFIG`] | the running revision's mark, the newest revision, and the revision this replica runs |
//! | `GET` [`REVISIONS`] | one page of the history, newest first |
//! | `POST` [`REVISIONS`] | `201` with the revision saved |
//! | `GET` [`REVISION`] | one revision |
//! | `GET` [`DIFF`] | the keys that differ from one revision to another |
//! | `GET` [`exchange::EXPORT`] | one revision as TOML, an attachment ([`exchange`]) |
//! | `POST` [`exchange::IMPORT`] | `201` with the TOML body saved as a dry-run revision and its changes against the running one |
//! | `POST` [`APPLY`] | the mark once the revision is applied |
//! | `POST` [`CONFIRM`] | the mark once the running revision is confirmed |
//! | `POST` [`APPROVE`] | what the revision takes once approved |
//! | `POST` [`ROLLBACK`] | the revision a rollback saved, and its mark |
//! | `GET` [`RESOURCES`] | every member, stored query, credential and binding section, with its owner ([`console`]) |
//! | `PUT` [`MEMBER`] | `201` with the revision saved with the console member in place |
//! | `POST` [`MEMBER_REMOVE`] | `201` with the revision saved without the console member |
//! | `PUT` [`STORED_QUERY`] | `201` with the stored-query version stored (§12.7, N44) |
//! | `PUT` [`settings::SETTINGS`] | `201` with the revision saved with each setting the body names changed ([`settings`]) |
//! | `PUT` [`sections::CREDENTIALS`], [`sections::BINDING`] | `201` with the revision saved with the credential or binding section in place ([`sections`]) |
//! | `POST` [`sections::CREDENTIALS_REMOVE`], [`sections::BINDING_REMOVE`] | `201` with the revision saved without it |
//!
//! A refusal is an error body: `400` (`body-invalid`) for a body that does
//! not read, `415` (`media-type-unsupported`) for an import that is not TOML, `404` (`revision-unknown`), `409` (`revision-stale`) when
//! another save, apply or rollback came first, `409`
//! (`rollback-unavailable`), `409` (`resource-file-owned`) for a change to a
//! resource the file provides, `404` (`resource-unknown`), `409`
//! (`approval-required`, `approval-not-required`, `confirmation-unavailable`,
//! `confirmation-pending`, `secret-store-unavailable`), `403`
//! (`approval-own-revision`, `operator-unverified`), `422`
//! (`configuration-invalid`) with the errors `config check` reports, and
//! `500` (`internal`) when the store fails. No specification governs this:
//! our own design.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ferrofed_operator_api::operator::{MAX_PAGE, Page, PageRequest};
use http::{HeaderMap, StatusCode};
use serde::{Deserialize, Serialize};

use crate::audit::operator::RevisionNote;
use crate::auth::operator::Operator;
use crate::config::tree::diff;
use crate::error::{self, Code};
use crate::reload::Reloader;
use crate::request_id;
use crate::revision::service::confirm::{APPROVED, CONFIRMED};
use crate::revision::service::{APPLIED, ROLLED_BACK, RevisionError, Revisions, SAVED, held_table};
use ferrofed_operator_api::revision::{
    Applied, Author, Current, Diff, Origin, Revision, RevisionId, Standing,
};

/// The running revision's mark and the newest revision.
pub const CONFIG: &str = "/admin/config";

/// The history, and a save.
pub const REVISIONS: &str = "/admin/config/revisions";

/// One revision.
pub const REVISION: &str = "/admin/config/revisions/{id}";

/// The keys that differ from revision `id` to revision `other`.
pub const DIFF: &str = "/admin/config/revisions/{id}/diff/{other}";

/// The apply of one revision.
pub const APPLY: &str = "/admin/config/revisions/{id}/apply";

/// The confirmation of the running revision.
pub const CONFIRM: &str = "/admin/config/revisions/{id}/confirm";

/// The approval of one revision by an operator other than its author.
pub const APPROVE: &str = "/admin/config/revisions/{id}/approve";

/// The rollback of the running revision.
pub const ROLLBACK: &str = "/admin/config/rollback";

/// Every member and stored query, with its owner.
pub const RESOURCES: &str = "/admin/config/resources";

/// The save of one member the console owns, by its `node_id`.
pub const MEMBER: &str = "/admin/config/members/{node_id}";

/// The removal of one member the console owns, by its `node_id`.
pub const MEMBER_REMOVE: &str = "/admin/config/members/{node_id}/remove";

/// The store of one stored-query version.
pub const STORED_QUERY: &str = "/admin/config/stored-queries/{qualified_query_name}/{version}";

pub mod console;
pub mod exchange;
pub mod sections;
pub mod settings;

/// The revisions and the reload path they are applied through.
#[derive(Debug)]
pub struct Managed {
    revisions: Arc<Revisions>,
    reloader: Arc<Reloader>,
}

impl Managed {
    /// The revisions `revisions`, applied through `reloader`.
    #[must_use]
    pub fn new(revisions: Arc<Revisions>, reloader: Arc<Reloader>) -> Self {
        Self {
            revisions,
            reloader,
        }
    }
}

/// Returns the read routes over `managed`, for an operator read gate.
pub fn reads(managed: Arc<Managed>) -> Router {
    Router::new()
        .route(CONFIG, get(config))
        .route(REVISIONS, get(history))
        .route(REVISION, get(revision))
        .route(DIFF, get(difference))
        .route(exchange::EXPORT, get(exchange::export))
        .route(RESOURCES, get(console::resources))
        .with_state(managed)
}

/// Returns the write routes over `managed`, for an operator write gate.
pub fn writes(managed: Arc<Managed>) -> Router {
    Router::new()
        .route(REVISIONS, post(save))
        .route(
            APPLY,
            post(|managed, operator, note, id, headers, body| {
                reviewed(Review::Apply, managed, (operator, note), id, headers, body)
            }),
        )
        .route(ROLLBACK, post(rollback))
        .route(MEMBER, put(console::save_member))
        .route(MEMBER_REMOVE, post(console::remove_member))
        .route(
            CONFIRM,
            post(|managed, operator, note, id, headers, body| {
                reviewed(
                    Review::Confirm,
                    managed,
                    (operator, note),
                    id,
                    headers,
                    body,
                )
            }),
        )
        .route(
            APPROVE,
            post(|managed, operator, note, id, headers, body| {
                reviewed(
                    Review::Approve,
                    managed,
                    (operator, note),
                    id,
                    headers,
                    body,
                )
            }),
        )
        .route(sections::CREDENTIALS, put(sections::save_credentials))
        .route(
            sections::CREDENTIALS_REMOVE,
            post(sections::remove_credentials),
        )
        .route(settings::SETTINGS, put(settings::save_settings))
        .route(sections::BINDING, put(sections::save_binding))
        .route(sections::BINDING_REMOVE, post(sections::remove_binding))
        .route(STORED_QUERY, put(console::store_query))
        .route(exchange::IMPORT, post(exchange::import))
        .with_state(managed)
}

/// The body of a save.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveRequest {
    /// The revision the save is based on, which must be the newest; `null`
    /// for the first.
    base: Option<RevisionId>,
    /// Why the revision is made.
    reason: String,
    /// The configuration less its bootstrap core, as TOML text.
    toml: String,
}

impl Shaped for SaveRequest {
    const SHAPE: &str = r#"{"base": <revision or null>, "reason": "<text>", "toml": "<text>"}"#;
}

impl Shaped for RollbackRequest {
    const SHAPE: &str = r#"{"current": <revision>, "reason": "<text>"}"#;
}

/// The JSON object an action takes as its body, and the members it names
/// when it refuses another.
trait Shaped: serde::de::DeserializeOwned {
    /// The members of the body, as the refusal of another names them.
    const SHAPE: &str;
}

/// The body of an action, read as `T`; any other body is refused `400`
/// (`body-invalid`) naming the members `T` takes, before the action runs.
struct ActionBody<T>(T);

impl<T: Shaped, S: Send + Sync> axum::extract::FromRequest<S> for ActionBody<T> {
    type Rejection = Response;

    async fn from_request(request: axum::extract::Request, state: &S) -> Result<Self, Response> {
        let headers = request.headers().clone();
        let body = Bytes::from_request(request, state)
            .await
            .map_err(IntoResponse::into_response)?;
        serde_json::from_slice(&body)
            .map(Self)
            .map_err(|_unread| body_refused(&headers, T::SHAPE))
    }
}

/// The body of a rollback.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RollbackRequest {
    /// The revision the caller read as running.
    current: RevisionId,
    /// Why the rollback is made.
    reason: String,
}
/// Runs `work` on a thread that may block, and answers the outcome it
/// returns or the failure that stopped it.
async fn answered<R, F>(headers: &HeaderMap, work: F) -> Response
where
    R: Answer + Send + 'static,
    F: FnOnce() -> R + Send + 'static,
{
    let request_id = request_id::of(headers).unwrap_or_default().to_owned();
    match tokio::task::spawn_blocking(work).await {
        Ok(outcome) => outcome.answer(&request_id),
        Err(failure) => {
            tracing::error!(
                error = %failure,
                "a configuration revision request did not complete"
            );
            error::fixed(Code::Internal, &request_id)
        }
    }
}

/// How an outcome is answered.
trait Answer {
    /// The answer to this outcome, under `request_id`.
    fn answer(self, request_id: &str) -> Response;
}

impl<T: Serialize> Answer for Result<T, RevisionError> {
    fn answer(self, request_id: &str) -> Response {
        match self {
            Ok(body) => Json(body).into_response(),
            Err(refusal) => refused(&refusal, request_id),
        }
    }
}

/// The answer to `refusal`.
fn refused(refusal: &RevisionError, request_id: &str) -> Response {
    let code = match refusal {
        RevisionError::Store(_) | RevisionError::Exhausted | RevisionError::Deadline(_) => {
            tracing::error!(
                error = crate::chain(refusal),
                "the configuration revision store failed"
            );
            return error::fixed(Code::Internal, request_id);
        }
        RevisionError::Unknown(_) | RevisionError::NotANumber => Code::RevisionUnknown,
        RevisionError::Refused(_) | RevisionError::Reload(_) => Code::ConfigurationInvalid,
        RevisionError::Stale(_) | RevisionError::NoCurrent => Code::RevisionStale,
        RevisionError::FileOwned(_) => Code::ResourceFileOwned,
        RevisionError::NoPrevious => Code::RollbackUnavailable,
        RevisionError::ApprovalRequired { .. } => Code::ApprovalRequired,
        RevisionError::OwnApproval(_) => Code::ApprovalOwn,
        RevisionError::ApprovalNotRequired(_) => Code::ApprovalNotRequired,
        RevisionError::Unverified => Code::OperatorUnverified,
        RevisionError::Unconfirmable(_) => Code::ConfirmationUnavailable,
        RevisionError::AwaitingConfirmation(_) => Code::ConfirmationPending,
    };
    error::response(code, crate::chain(refusal), request_id)
}

/// `GET` [`CONFIG`].
async fn config(State(managed): State<Arc<Managed>>, headers: HeaderMap) -> Response {
    let revisions = Arc::clone(&managed.revisions);
    answered(&headers, move || -> Result<_, RevisionError> {
        let store = revisions.store();
        let current = store.current()?;
        let replica = revisions.replica();
        let head = store.head()?;
        let review = match (head, &current) {
            (Some(head), Some(mark)) if head != mark.revision => Some(revisions.review(head)?),
            _ => None,
        };
        Ok(Standing {
            review,
            ui: crate::config::revisions::Ui::Managed.as_str().to_owned(),
            head,
            in_step: replica.running == current.as_ref().map(|mark| mark.revision),
            running: replica.running,
            refused: replica.refused,
            current,
        })
    })
    .await
}

/// `GET` [`REVISIONS`]: one page of the history, newest first.
async fn history(
    State(managed): State<Arc<Managed>>,
    Query(page): Query<PageRequest>,
    headers: HeaderMap,
) -> Response {
    if !page.is_valid() {
        return error::response(
            Code::ParameterInvalid,
            format!("limit must be from 1 to {MAX_PAGE}"),
            request_id::of(&headers).unwrap_or_default(),
        );
    }
    let revisions = Arc::clone(&managed.revisions);
    answered(&headers, move || -> Result<_, RevisionError> {
        let mut history = revisions.store().history()?;
        history.reverse();
        Ok(Page::of(history, page))
    })
    .await
}

/// The revision numbered `text`, refused as unknown when `text` names none.
fn number(text: &str) -> Result<RevisionId, RevisionError> {
    text.parse().map_err(|_unparsed| RevisionError::NotANumber)
}

/// The revision `id` the store holds.
fn held(revisions: &Revisions, id: RevisionId) -> Result<Revision, RevisionError> {
    revisions
        .store()
        .revision(id)?
        .ok_or(RevisionError::Unknown(id))
}

/// `GET` [`REVISION`].
async fn revision(
    State(managed): State<Arc<Managed>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let revisions = Arc::clone(&managed.revisions);
    answered(&headers, move || held(&revisions, number(&id)?)).await
}

/// `GET` [`DIFF`].
async fn difference(
    State(managed): State<Arc<Managed>>,
    Path((id, other)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let revisions = Arc::clone(&managed.revisions);
    answered(&headers, move || -> Result<_, RevisionError> {
        let from = held(&revisions, number(&id)?)?;
        let to = held(&revisions, number(&other)?)?;
        Ok(Diff {
            from: from.id,
            to: to.id,
            changes: diff(&held_table(&from)?, &held_table(&to)?),
        })
    })
    .await
}

/// The `400` of a body that does not read as `shape`, the JSON object the
/// action takes; the parser's message is not kept, since it may quote the
/// body.
fn body_refused(headers: &HeaderMap, shape: &str) -> Response {
    error::response(
        Code::BodyInvalid,
        format!("the body is not the JSON object this action takes: {shape}"),
        request_id::of(headers).unwrap_or_default(),
    )
}

/// Records `event` for `revision` by `operator` and notes it in `note` for
/// the action's audit record, never its configuration or its reason.
fn record(event: &'static str, revision: RevisionId, (operator, note): (&Operator, &RevisionNote)) {
    note.note(event, revision.to_string());
    tracing::info!(
        target: crate::security::TARGET,
        event,
        revision = %revision,
        issuer = operator.issuer(),
        subject = operator.subject(),
        at = %jiff::Timestamp::now(),
        "an operator changed the configuration revisions"
    );
}

/// `POST` [`REVISIONS`]: saves the body's configuration as a revision,
/// `201` with it.
async fn save(
    State(managed): State<Arc<Managed>>,
    Extension(operator): Extension<Operator>,
    Extension(note): Extension<RevisionNote>,
    headers: HeaderMap,
    ActionBody(request): ActionBody<SaveRequest>,
) -> Response {
    let managed = Arc::clone(&managed);
    let author = Author::from(&operator);
    let answer = answered(&headers, move || {
        let saved = console::guarded(
            &managed,
            (Origin::Operator, request.base),
            (author, request.reason),
            &request.toml,
        )?;
        record(SAVED, saved.id, (&operator, &note));
        Ok::<_, console::ConsoleError>(saved)
    })
    .await;
    if answer.status() == StatusCode::OK {
        (StatusCode::CREATED, answer).into_response()
    } else {
        answer
    }
}

/// `POST` [`ROLLBACK`]: saves the content of the revision before the
/// running one as a new revision, and applies it.
async fn rollback(
    State(managed): State<Arc<Managed>>,
    Extension(operator): Extension<Operator>,
    Extension(note): Extension<RevisionNote>,
    headers: HeaderMap,
    ActionBody(request): ActionBody<RollbackRequest>,
) -> Response {
    let managed = Arc::clone(&managed);
    answered(&headers, move || -> Result<_, RevisionError> {
        let (revision, current) = managed.revisions.rollback(
            &managed.reloader,
            request.current,
            (Author::from(&operator), request.reason),
        )?;
        record(ROLLED_BACK, revision.id, (&operator, &note));
        Ok(Applied { revision, current })
    })
    .await
}

/// The message of a confirmation or an approval that carries a body.
const TAKES_NO_BODY: &str =
    "a confirmation or an approval takes no body: it names the revision in the path alone";

/// The message of an apply that carries a body.
const APPLY_TAKES_NO_BODY: &str =
    "the apply of a revision takes no body: it names the revision in the path alone";

/// What an action on the revision its path names does, with no body: the
/// apply of it, the confirmation of the running one, or the approval of one
/// by an operator other than its author.
#[derive(Debug, Clone, Copy)]
enum Review {
    /// `POST` [`APPLY`]: applies the revision through the reload path.
    Apply,
    /// `POST` [`CONFIRM`]: confirms the running revision, which awaits its
    /// confirmation, as the operator.
    Confirm,
    /// `POST` [`APPROVE`]: approves a revision as an operator other than its
    /// author.
    Approve,
}

/// The answer to an action on a revision: the revision and its mark after
/// an apply, the running revision's mark after a confirmation, or the
/// approvals after an approval, each its own body.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum Reviewed {
    /// The revision applied, with the mark it now carries.
    Applied(Applied),
    /// The running revision, confirmed.
    Confirmed(Current),
    /// The revision's approvals.
    Approved(ferrofed_operator_api::revision::Review),
}

/// Answers the review `review` of the revision the path names, by
/// `operator`.
async fn reviewed(
    review: Review,
    State(managed): State<Arc<Managed>>,
    (Extension(operator), Extension(note)): (Extension<Operator>, Extension<RevisionNote>),
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let message = match review {
        Review::Apply => APPLY_TAKES_NO_BODY,
        Review::Confirm | Review::Approve => TAKES_NO_BODY,
    };
    if let Some(refused) = bodiless(&headers, &body, message) {
        return refused;
    }
    let managed = Arc::clone(&managed);
    answered(&headers, move || -> Result<_, RevisionError> {
        let id = number(&id)?;
        let author = Author::from(&operator);
        let revisions = &managed.revisions;
        let reviewed = match review {
            Review::Apply => {
                let revision = held(revisions, id)?;
                let current = revisions.apply(&managed.reloader, id, author)?;
                record(APPLIED, id, (&operator, &note));
                Reviewed::Applied(Applied { revision, current })
            }
            Review::Confirm => {
                let current = revisions.confirm(id, author, jiff::Timestamp::now())?;
                record(CONFIRMED, id, (&operator, &note));
                Reviewed::Confirmed(current)
            }
            Review::Approve => {
                let review = revisions.approve(id, author)?;
                record(APPROVED, id, (&operator, &note));
                Reviewed::Approved(review)
            }
        };
        Ok(reviewed)
    })
    .await
}

/// A body that names its revision in the path alone and carries a body
/// nonetheless, refused `400` (`body-invalid`) with `message`.
fn bodiless(headers: &HeaderMap, body: &[u8], message: &str) -> Option<Response> {
    (!body.is_empty()).then(|| {
        error::response(
            Code::BodyInvalid,
            message,
            request_id::of(headers).unwrap_or_default(),
        )
    })
}
