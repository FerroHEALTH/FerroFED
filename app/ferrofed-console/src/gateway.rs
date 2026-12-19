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
//! [`Gateway::page`] reads one of its listings a page at a time. A refusal
//! or a failure is a typed [`GatewayError`] carrying the gateway's status,
//! never an empty answer, and its body never reaches a log or the browser.

use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::operator::{
    DeploymentReport, IncidentReport, Page, PageRequest, StoredVersion,
};
use ferrohealth_secret::secret::Secret;
use http::{Method, StatusCode};
use openehr_federation::options::OptionsRoot;
use openehr_its::rest::client::{
    Client, ClientError, Credentials, ErrorBody, Request, ReqwestTransport,
};
use openehr_its::rest::generated::definition::StoredQuery;
use url::Url;

use crate::config::GatewaySettings;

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
}

/// How a failed call is drawn and logged: a kind and a status, never a body.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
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
                },
                None,
            ) => FailureKind::Unreadable,
            _ => FailureKind::Unreachable,
        };
        Failure {
            kind,
            status: refused.as_ref().map(|(status, _)| status.as_u16()),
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
            Self::Transport { .. } | Self::Call { .. } => None,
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
        })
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

    /// Sends `request` below `{base}` as the operator and decodes a `200`
    /// answer.
    async fn send<T: serde::de::DeserializeOwned>(
        &self,
        request: Request,
        token: &AccessToken,
    ) -> Result<T, GatewayError> {
        let client = Client::new(self.transport.clone(), self.base.clone())
            .map(|client| client.with_credentials(Credentials::bearer(token.0.to_secret_string())))
            .map_err(|source| GatewayError::Call { source })?;
        let answer = client
            .execute(request)
            .await
            .map_err(|source| GatewayError::Call { source })?;
        if answer.status() != StatusCode::OK {
            return Err(GatewayError::Status {
                status: answer.status(),
                body: answer.error_body(),
            });
        }
        answer
            .json()
            .map_err(|source| GatewayError::Call { source })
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

impl Report for DeploymentReport {
    const METHOD: Method = Method::GET;
    const PATH: &str = "/operator/deployment";
}

impl Report for IncidentReport {
    const METHOD: Method = Method::GET;
    const PATH: &str = "/operator/incidents";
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
