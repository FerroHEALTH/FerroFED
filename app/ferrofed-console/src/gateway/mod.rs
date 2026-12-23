// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The console's client of the FerroFED gateway: its public surface over
//! HTTP, and nothing else.
//!
//! Every call goes through the `openehr-its` client, sent as the signed-in
//! operator with the operator's own access token, so the gateway
//! authenticates the console's requests exactly as it does any other
//! client's. [`Gateway::report`] reads `OPTIONS {base}/` into the typed
//! federation body (§7a.2, N30) and the read-only operator surface under
//! `{base}/operator/` into the reports of `ferrofed_operator_api`;
//! [`Gateway::page`] reads one of its listings a page at a time,
//! [`Gateway::record`] its query and consent records and [`Gateway::query`]
//! one query's record, and [`Gateway::admin_report`] a report of the admin
//! listener. [`Gateway::audit_record`] reads one record of the audit
//! trail and [`Gateway::audit_walk`] every record of a range.
//! [`Gateway::probe`] asks the admin listener to probe one node, and
//! [`Gateway::clear_incident`] to clear an integrity incident.
//! [`Gateway::run`] runs a query through the ITS-REST face as the operator,
//! the one call that is no read of the operator surface. A refusal
//! or a failure is a typed [`GatewayError`] carrying the gateway's status,
//! never an empty answer, and its body never reaches a log or the browser.

use std::collections::BTreeMap;

use ferrofed_operator_api::consent::{ConsentDecisions, ConsentListRequest, ConsentOutcome};
use ferrofed_operator_api::console::Resources;
use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::nodes::NodeReport;
use ferrofed_operator_api::operator::{
    CreatingSystemEntry, DeploymentReport, IncidentReport, MAX_PAGE, Page, PageRequest,
    StoredVersion,
};
use ferrofed_operator_api::query::{QueryDetail, QueryListRequest, QueryLog, QueryResult};
use ferrofed_operator_api::revision::Standing;
use ferrofed_operator_api::running::RunningConfig;
use ferrofed_operator_api::trust::TrustReport;
use ferrohealth_secret::secret::Secret;
use http::{Method, StatusCode};
use openehr_federation::headers;
use openehr_federation::options::OptionsRoot;
use openehr_its::rest::client::{
    Answer, Client, ClientError, Credentials, ErrorBody, Request, ReqwestTransport,
};
use openehr_its::rest::generated::definition::StoredQuery;
use openehr_its::rest::generated::query::ResultSet;
use url::Url;

use crate::caller::on_behalf;
use crate::config::GatewaySettings;

/// Where the gateway serves ITS-REST below its `{base}`. It answers `404` to an ITS-REST path
/// outside it.
pub(crate) const ITS_REST: &str = "/v1";

pub mod audit;
pub mod config;
pub mod incidents;
pub mod nodes;
pub mod revisions;
pub mod stored;

/// The operator's access token, sent to the gateway as a bearer credential,
/// held in the family's redacting [`Secret`].
#[derive(Debug, Clone)]
pub struct AccessToken(Secret);

impl AccessToken {
    /// Wraps the token the OpenID Provider issued.
    #[must_use]
    pub const fn new(token: Secret) -> Self {
        Self(token)
    }
}

/// Why a call to the gateway gave no answer the console can use.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum GatewayError {
    /// The HTTP client could not be built.
    #[error("the gateway client could not be built")]
    Transport {
        /// What the HTTP client refused.
        #[source]
        source: reqwest::Error,
    },
    /// The client refused the base URL, or the call failed on the way.
    #[error("the gateway call failed")]
    Call {
        /// What the client reported, the gateway's status among it.
        #[source]
        source: ClientError,
    },
    /// The gateway answered with a status the call does not expect.
    #[error("the gateway answered {status}")]
    Status {
        /// The status the gateway answered with.
        status: StatusCode,
        /// The body it sent with it.
        body: ErrorBody,
    },
    /// The gateway answered a status that carries a report with a body that
    /// is none.
    #[error("the gateway answered {status} with no report")]
    Unreported {
        /// The status the gateway answered with.
        status: StatusCode,
    },
    /// The action runs on the admin listener, and `[gateway] admin_url` is
    /// not set.
    #[error("no admin listener of the gateway is configured")]
    NoAdmin,
}

/// How a failed call is drawn and logged: a kind and a status, never a body.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    /// What went wrong, as the page names it.
    pub kind: FailureKind,
    /// The status the gateway answered with, when it answered.
    pub status: Option<u16>,
    /// The stable error `code` of the gateway's error document, when it sent one.
    pub code: Option<String>,
}

/// The kinds of failure a page draws in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureKind {
    /// The gateway refused the operator, `401` or `403`.
    Forbidden,
    /// The gateway answered with another refusal or fault.
    Refused,
    /// The gateway could not be reached in time, or at all.
    Unreachable,
    /// The gateway answered a body the console cannot read.
    Unreadable,
    /// The console is not configured with the gateway's admin listener.
    NoAdmin,
}

impl GatewayError {
    /// The failure a page draws for this error.
    #[must_use]
    pub fn failure(&self) -> Failure {
        let refused = self.refused();
        let kind = match (self, refused.as_ref().map(|(status, _)| *status)) {
            (_, Some(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)) => FailureKind::Forbidden,
            (_, Some(_)) => FailureKind::Refused,
            (
                Self::Call {
                    source: ClientError::Body { .. },
                }
                | Self::Unreported { .. },
                None,
            ) => FailureKind::Unreadable,
            (Self::NoAdmin, None) => FailureKind::NoAdmin,
            _ => FailureKind::Unreachable,
        };
        Failure {
            kind,
            status: match self {
                Self::Unreported { status } => Some(status.as_u16()),
                _ => refused.as_ref().map(|(status, _)| status.as_u16()),
            },
            code: refused.and_then(|(_, body)| code_of(body)),
        }
    }

    /// The status the console answers a page with when this call was the
    /// page's ground: the gateway's refusal of the operator, else `503`.
    #[must_use]
    pub fn page_status(&self) -> StatusCode {
        match self.refused() {
            Some((status @ (StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN), _)) => status,
            _ => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    /// The status the gateway refused the call with and the body it sent.
    fn refused(&self) -> Option<(StatusCode, &ErrorBody)> {
        match self {
            Self::Status { status, body }
            | Self::Call {
                source:
                    ClientError::ServiceFailure { status, body, .. }
                    | ClientError::UndocumentedStatus { status, body, .. },
            } => Some((*status, body)),
            Self::Call {
                source: ClientError::Unauthorized { body, .. },
            } => Some((StatusCode::UNAUTHORIZED, body)),
            Self::Call {
                source: ClientError::Forbidden { body, .. },
            } => Some((StatusCode::FORBIDDEN, body)),
            Self::Transport { .. }
            | Self::Call { .. }
            | Self::Unreported { .. }
            | Self::NoAdmin => None,
        }
    }
}

/// The `code` extension member of the gateway's RFC 9457 problem.
#[derive(serde::Deserialize)]
struct Coded {
    code: Option<String>,
}

/// The stable error code of the gateway's error document `body`, if it is one.
fn code_of(body: &ErrorBody) -> Option<String> {
    // NOTE: no specification governs this: our own design; a body that is not
    // the gateway's error document carries no code, which is not a failure.
    serde_json::from_slice::<Coded>(body.raw())
        .ok()
        .and_then(|coded| coded.code)
}

/// The gateway the console is a client of.
#[derive(Debug, Clone)]
pub struct Gateway {
    transport: ReqwestTransport,
    base: Url,
    admin: Option<Url>,
}

impl Gateway {
    /// A client of the gateway `settings` names.
    ///
    /// # Errors
    /// Returns [`GatewayError::Transport`] when the HTTP client cannot be
    /// built.
    pub fn new(settings: &GatewaySettings) -> Result<Self, GatewayError> {
        let transport = ReqwestTransport::with_timeout(settings.timeout)
            .map_err(|source| GatewayError::Transport { source })?;
        Ok(Self {
            transport,
            base: settings.base.clone(),
            admin: settings.admin.clone(),
        })
    }

    /// The address of the gateway's JWK Set, `{base}/.well-known/jwks.json`,
    /// which the browser downloads from the gateway itself.
    ///
    /// # Panics
    /// Never: `{base}` is an absolute URL ending in `/`, and a relative
    /// path always joins onto one.
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "the loader holds the base to an absolute URL ending in `/`, onto which a relative path always joins"
    )]
    pub fn jwks(&self) -> Url {
        self.base
            .join(".well-known/jwks.json")
            .expect("a relative path should join onto the gateway's base")
    }

    /// Reads the report `R` names: the gateway's self-description,
    /// `OPTIONS {base}/` (§7a.2, N30), or one of the operator surface's
    /// reports under `{base}/operator/`.
    ///
    /// # Errors
    /// Returns [`GatewayError::Status`] for any answer but `200`, a `403`
    /// among them when the operator's token carries no operator scope, and
    /// [`GatewayError::Call`] when the call failed or the body is not a
    /// conformant `R`.
    pub async fn report<R: Report>(&self, token: &AccessToken) -> Result<R, GatewayError> {
        self.send(Request::new(R::METHOD, R::PATH.to_owned()), token)
            .await
    }

    /// Reads one page of the listing `T` names, under `{base}/operator/`.
    ///
    /// # Errors
    /// As [`Gateway::report`].
    pub async fn page<T: Listed>(
        &self,
        token: &AccessToken,
        page: PageRequest,
    ) -> Result<Page<T>, GatewayError> {
        let mut request = Request::new(Method::GET, T::PATH.to_owned());
        request.query("offset", page.offset);
        request.query("limit", page.limit);
        self.send(request, token).await
    }

    /// Reads the whole listing `T` names, a page of [`MAX_PAGE`] at a time,
    /// up to the total its first page states.
    ///
    /// # Errors
    /// As [`Gateway::report`], for the first page that fails.
    pub async fn every<T: Listed>(&self, token: &AccessToken) -> Result<Vec<T>, GatewayError> {
        let mut items = Vec::new();
        loop {
            let offset = u64::try_from(items.len()).unwrap_or(u64::MAX);
            let page = self
                .page::<T>(
                    token,
                    PageRequest {
                        offset,
                        limit: MAX_PAGE,
                    },
                )
                .await?;
            let read = page.items.len();
            items.extend(page.items);
            // NOTE: no specification governs this: our own design; a listing that
            // shrank while it was read ends at its first short page.
            if read == 0 || u64::try_from(items.len()).unwrap_or(u64::MAX) >= page.total {
                return Ok(items);
            }
        }
    }

    /// Reads one page of the record `asked` names, newest first, with the
    /// summary of the record's last day: the query record
    /// (`GET {base}/operator/queries`) or the consent record
    /// (`GET {base}/operator/consent`), the request's filters in the query
    /// string.
    ///
    /// # Errors
    /// As [`Gateway::report`].
    pub async fn record<F: Filtered>(
        &self,
        token: &AccessToken,
        asked: &F,
    ) -> Result<F::Answer, GatewayError> {
        let mut request = Request::new(Method::GET, F::PATH.to_owned());
        for (name, value) in asked.pairs() {
            if !value.is_empty() {
                request.query(name, value);
            }
        }
        self.send(request, token).await
    }

    /// Reads the report `R` names on the admin listener.
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, [`GatewayError::Status`] for any answer but `200`, and
    /// [`GatewayError::Call`] when the call failed or the body is no `R`.
    pub async fn admin_report<R: AdminReport>(
        &self,
        token: &AccessToken,
    ) -> Result<R, GatewayError> {
        self.admin_read(token, Request::new(Method::GET, R::PATH.to_owned()))
            .await
    }

    /// Sends `request` to the admin listener as the operator and decodes its
    /// `200` answer.
    async fn admin_read<T: serde::de::DeserializeOwned>(
        &self,
        token: &AccessToken,
        request: Request,
    ) -> Result<T, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        self.answer(admin, request, token)
            .await?
            .json()
            .map_err(|source| GatewayError::Call { source })
    }

    /// Reads the record of the query the gateway named `query_id`
    /// (`GET {base}/operator/queries/{query_id}`).
    ///
    /// # Errors
    /// As [`Gateway::report`], a `404` among them for an id the record does
    /// not hold.
    pub async fn query(
        &self,
        token: &AccessToken,
        query_id: &QueryId,
    ) -> Result<QueryDetail, GatewayError> {
        let request = Request::new(Method::GET, format!("/operator/queries/{}", query_id.0));
        self.send(request, token).await
    }

    /// Runs `ask` through the gateway's ITS-REST face as the operator:
    /// `POST {base}/v1/query/aql`, or `POST {base}/v1/query/{name}[/{version}]`
    /// for a stored query (ITS-REST 1.1.0 Query API), with the federation
    /// headers `ask` chooses (§7a.2, §8.4, §11.4). The query and its
    /// parameters travel in the body.
    ///
    /// # Errors
    /// As [`Gateway::report`]; a refusal of the query is a
    /// [`GatewayError::Status`] carrying the gateway's status and code.
    pub async fn run(&self, token: &AccessToken, ask: &Ask) -> Result<Ran, GatewayError> {
        let call = |source| GatewayError::Call { source };
        let mut request = match &ask.target {
            Target::Aql(aql) => {
                let mut request = Request::new(Method::POST, format!("{ITS_REST}/query/aql"));
                let body = QueryBody {
                    q: Some(aql),
                    query_parameters: &ask.parameters,
                };
                request.json_body(&body, None).map_err(call)?;
                request
            }
            Target::Stored { name, version } => {
                let path = match version {
                    Some(version) => format!("{ITS_REST}/query/{}/{}", name.0, version.0),
                    None => format!("{ITS_REST}/query/{}", name.0),
                };
                let mut request = Request::new(Method::POST, path);
                let body = QueryBody {
                    q: None,
                    query_parameters: &ask.parameters,
                };
                request.json_body(&body, None).map_err(call)?;
                request
            }
        };
        if !ask.endpoints.is_empty() {
            request
                .header(headers::ENDPOINT, &ask.endpoints.join(", "))
                .map_err(call)?;
        }
        if let Some(dedup) = &ask.dedup {
            request.header(headers::DEDUP, dedup).map_err(call)?;
        }
        if ask.partial {
            request
                .header(headers::COMPLETENESS, headers::COMPLETENESS_PARTIAL)
                .map_err(call)?;
        }
        let answer = self.answer(&self.base, request, token).await?;
        Ok(Ran {
            query_id: answer.header(REQUEST_ID).and_then(QueryId::new),
            body: answer.json().map_err(call)?,
        })
    }

    /// Sends `request` below `{base}` as the operator and decodes a `200`
    /// answer.
    async fn send<T: serde::de::DeserializeOwned>(
        &self,
        request: Request,
        token: &AccessToken,
    ) -> Result<T, GatewayError> {
        self.answer(&self.base, request, token)
            .await?
            .json()
            .map_err(|source| GatewayError::Call { source })
    }

    /// Sends `request` below `root`, the gateway's `{base}` or its admin
    /// listener, as the operator and returns its `200` answer; any other
    /// status is a [`GatewayError::Status`].
    async fn answer(
        &self,
        root: &Url,
        request: Request,
        token: &AccessToken,
    ) -> Result<Answer, GatewayError> {
        let answer = self
            .client(root, token)?
            .execute(on_behalf(request))
            .await
            .map_err(|source| GatewayError::Call { source })?;
        if answer.status() != StatusCode::OK {
            return Err(GatewayError::Status {
                status: answer.status(),
                body: answer.error_body(),
            });
        }
        Ok(answer)
    }

    /// A client of `root`, the gateway's `{base}` or its admin listener,
    /// sending the operator's token.
    fn client(
        &self,
        root: &Url,
        token: &AccessToken,
    ) -> Result<Client<ReqwestTransport>, GatewayError> {
        Client::new(self.transport.clone(), root.clone())
            .map(|client| client.with_credentials(Credentials::bearer(token.0.to_secret_string())))
            .map_err(|source| GatewayError::Call { source })
    }
}

/// The body of a query request (ITS-REST 1.1.0, Query API): the AQL of an
/// ad hoc query and the parameters of either kind.
#[derive(serde::Serialize)]
struct QueryBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    q: Option<&'a str>,
    query_parameters: &'a BTreeMap<String, String>,
}

/// The header the gateway names its request in, the query id its record
/// keeps (`ferrohealth_server::request_id`).
const REQUEST_ID: &str = "x-request-id";

/// The id the gateway gave one query, its own request id: letters, digits
/// and dashes, so it is a path segment as written and names no patient.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct QueryId(String);

impl QueryId {
    /// `text` as a query id, `None` for text that is not one.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Option<Self> {
        let text = text.into();
        let legal = !text.is_empty()
            && text.len() <= 64
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        legal.then_some(Self(text))
    }
}

/// The qualified name of a stored query (§12.7), checked so it is one path
/// segment as written: `org.example::name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredName(String);

impl StoredName {
    /// `text` as a stored query name, `None` for text that is not one.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let legal = !text.is_empty()
            && text.len() <= 255
            && text.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b':' | b'_' | b'-')
            });
        legal.then(|| Self(text.to_owned()))
    }
}

/// The version of a stored query, `MAJOR[.MINOR[.PATCH]]` (ITS-REST 1.1.0,
/// Query API, "Execute stored query").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredVersionNumber(String);

impl StoredVersionNumber {
    /// `text` as a version, `None` for text that is not one.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split('.').collect();
        let legal = parts.len() <= 3
            && parts.iter().all(|part| {
                !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit())
            });
        legal.then(|| Self(text.to_owned()))
    }
}

/// What a query asks of the gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// An ad hoc AQL query.
    Aql(String),
    /// A stored query, at a version or its latest.
    Stored {
        /// Its qualified name.
        name: StoredName,
        /// Its version, `None` for the latest.
        version: Option<StoredVersionNumber>,
    },
}

/// One query the operator runs, with its parameters and the federation
/// options of its request.
#[derive(Clone, PartialEq, Eq)]
pub struct Ask {
    /// The query.
    pub target: Target,
    /// The query parameters, by name.
    pub parameters: BTreeMap<String, String>,
    /// The endpoints the request names (§8.4), none for every one.
    pub endpoints: Vec<String>,
    /// The dedup mode the request selects (§10, N15), `None` for the default.
    pub dedup: Option<String>,
    /// Whether the request opts into best-effort completion (§11.4).
    pub partial: bool,
}

impl std::fmt::Debug for Ask {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // NOTE: §5.4.1, N33: the query and its parameter values may name a patient.
        formatter
            .debug_struct("Ask")
            .field("parameters", &self.parameters.len())
            .field("endpoints", &self.endpoints)
            .field("dedup", &self.dedup)
            .field("partial", &self.partial)
            .finish_non_exhaustive()
    }
}

/// The gateway's answer to a query it ran.
#[derive(Clone)]
pub struct Ran {
    /// The id the gateway's query record keeps it under.
    pub query_id: Option<QueryId>,
    /// The result set as the gateway answered it.
    pub body: ResultSet,
}

impl std::fmt::Debug for Ran {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // NOTE: §5.4.1, N33: the rows are the patient's data.
        formatter
            .debug_struct("Ran")
            .field("query_id", &self.query_id)
            .finish_non_exhaustive()
    }
}

/// A document the gateway answers at one path of its own, read whole with
/// [`Gateway::report`].
pub trait Report: serde::de::DeserializeOwned {
    /// The method it is read with.
    const METHOD: Method;
    /// Its path below `{base}`.
    const PATH: &str;
}

impl Report for OptionsRoot {
    const METHOD: Method = Method::OPTIONS;
    const PATH: &str = "/";
}

impl Report for DependencyReport {
    const METHOD: Method = Method::GET;
    const PATH: &str = "/operator/dependencies";
}

impl Report for TrustReport {
    const METHOD: Method = Method::GET;
    const PATH: &str = "/operator/trust";
}

impl Report for DeploymentReport {
    const METHOD: Method = Method::GET;
    const PATH: &str = "/operator/deployment";
}

impl Report for IncidentReport {
    const METHOD: Method = Method::GET;
    const PATH: &str = "/operator/incidents";
}

impl Report for NodeReport {
    const METHOD: Method = Method::GET;
    const PATH: &str = "/operator/nodes";
}

/// An item of a listing the operator surface answers a page at a time, read
/// with [`Gateway::page`].
pub trait Listed: serde::de::DeserializeOwned {
    /// The listing's path below `{base}`.
    const PATH: &str;
}

impl Listed for StoredVersion<StoredQuery> {
    const PATH: &str = "/operator/stored-queries";
}

impl Listed for CreatingSystemEntry {
    const PATH: &str = "/operator/creating-systems";
}

/// A filtered read of one of the gateway's per-replica records, read with
/// [`Gateway::record`]: the request's members are its query string.
pub trait Filtered {
    /// The body the gateway answers.
    type Answer: serde::de::DeserializeOwned;
    /// The record's path below `{base}`.
    const PATH: &str;
    /// The query pairs the request sends, an empty value for a member it
    /// leaves out.
    fn pairs(&self) -> Vec<(&'static str, String)>;
}

impl Filtered for QueryListRequest {
    type Answer = QueryLog;
    const PATH: &str = "/operator/queries";
    fn pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("offset", self.offset.to_string()),
            ("limit", self.limit.to_string()),
            (
                "result",
                self.result.map_or("", QueryResult::as_str).to_owned(),
            ),
            ("search", self.search.clone().unwrap_or_default()),
            ("node", self.node.clone().unwrap_or_default()),
        ]
    }
}

impl Filtered for ConsentListRequest {
    type Answer = ConsentDecisions;
    const PATH: &str = "/operator/consent";
    fn pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("offset", self.offset.to_string()),
            ("limit", self.limit.to_string()),
            (
                "outcome",
                self.outcome.map_or("", ConsentOutcome::as_str).to_owned(),
            ),
            ("search", self.search.clone().unwrap_or_default()),
            ("client", self.client.clone().unwrap_or_default()),
        ]
    }
}

/// A report the gateway's admin listener answers, read with
/// [`Gateway::admin_report`].
pub trait AdminReport: serde::de::DeserializeOwned {
    /// Its path below the admin listener.
    const PATH: &str;
}

impl AdminReport for Resources {
    const PATH: &str = "/admin/config/resources";
}

impl AdminReport for RunningConfig {
    const PATH: &str = "/admin/config/running";
}

impl AdminReport for Standing {
    const PATH: &str = "/admin/config";
}
