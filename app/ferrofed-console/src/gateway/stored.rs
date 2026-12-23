// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The stored-query registry as the operator works it.
//!
//! It reads the versions on the
//! operator surface, each member's copy of one version, a new version, and
//! the drift repair that sends a held version to every member again.
//!
//! The listing is read under `{base}/operator/stored-queries`. A member's
//! copy is read with ITS-REST `GET {base}/v1/definition/query/{name}/{version}`
//! naming every member in `openEHR-federation-endpoint: *`, which the
//! gateway answers with the registry's definition and one `meta.federation`
//! entry per member (§12.7 stored-query-drift). A new version is an ITS-REST
//! `PUT` of the AQL text, sent to every member as well when the operator
//! asks (§12.7 stored-query-fanout), and the repair is a `POST` to the admin
//! listener (`/admin/stored-queries/{name}/{version}/distribute`). No `POST`
//! or `PUT` is retried, so each runs at most once per call. A stored
//! definition names no patient (§12.7, §5.4.1, N33).

use ferrofed_operator_api::operator::{MAX_PAGE, Page, PageRequest, StoredVersion};
use http::{Method, StatusCode};
use openehr_federation::headers;
use openehr_federation::meta::FederationMeta;
use openehr_its::rest::client::{ClientError, ErrorBody, Request, path_segment};
use openehr_its::rest::generated::definition::StoredQuery;
use url::Url;

use crate::caller::on_behalf;
use crate::gateway::{AccessToken, Gateway, GatewayError, ITS_REST};

/// The most pages of the registry the console reads for one page of its
/// own, so a registry of any size costs a bounded number of calls.
const MOST_PAGES: u64 = 50;

/// The value of `openEHR-federation-endpoint` that names every active
/// member (§8.4).
const EVERY_MEMBER: &str = "*";

/// One stored-query version by its qualified name and its
/// `major.minor.patch` version, each checked so it is one path segment as
/// written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAt {
    name: String,
    version: String,
}

impl StoredAt {
    /// The version `name` and `version` name, `None` when either is not one:
    /// a qualified name of letters, digits, `.`, `_`, `-` and `::`, and a
    /// version of three dot-separated numbers (ITS-REST Definition API).
    #[must_use]
    pub fn new(name: &str, version: &str) -> Option<Self> {
        let named = !name.is_empty()
            && name.len() <= 255
            && name.contains("::")
            && name.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b':' | b'_' | b'-')
            });
        let parts: Vec<&str> = version.split('.').collect();
        let versioned = parts.len() == 3
            && parts.iter().all(|part| {
                !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit())
            });
        (named && versioned).then(|| Self {
            name: name.to_owned(),
            version: version.to_owned(),
        })
    }

    /// The qualified name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The path of this version below `prefix`.
    fn path(&self, prefix: &str, suffix: &str) -> String {
        format!(
            "{prefix}/{}/{}{suffix}",
            path_segment(&self.name),
            path_segment(&self.version)
        )
    }
}

/// What the gateway reported of one version at the members: the status it
/// answered with, what the registry did, and each member's outcome (§9.5,
/// §12.7).
#[derive(Debug, Clone)]
pub struct Reported {
    /// The gateway's status: `200` when every member holds the version as
    /// the registry does, `207` when some do, `424` or `504` when none did.
    pub status: StatusCode,
    /// What the registry did: `stored` for a new version, `held` for a
    /// repair, none for a check.
    pub registry: Option<String>,
    /// Each member's outcome.
    pub federation: FederationMeta,
}

/// The `meta` of an answer that reports the members.
#[derive(serde::Deserialize)]
struct ReportedBody {
    meta: ReportedMeta,
}

/// The `meta` members the console reads.
#[derive(serde::Deserialize)]
struct ReportedMeta {
    federation: FederationMeta,
    registry: Option<String>,
}

/// What a new version came to.
#[derive(Debug, Clone)]
pub enum Saved {
    /// The registry holds it and no member was asked.
    Held,
    /// The registry holds it and every member was sent it.
    Sent(Box<Reported>),
}

impl Gateway {
    /// Whether the console is configured with the gateway's admin listener.
    #[must_use]
    pub const fn has_admin(&self) -> bool {
        self.admin.is_some()
    }

    /// Reads every version the registry holds, a page at a time
    /// (`GET {base}/operator/stored-queries`), or with `name` every version
    /// of that one stored query, lowest first (`/{qualified_query_name}`).
    ///
    /// # Errors
    /// Returns [`GatewayError::Status`] for any answer but `200`, a `404`
    /// among them for a name the registry does not hold, and
    /// [`GatewayError::Call`] when the call failed or a page is not one.
    pub async fn registry(
        &self,
        token: &AccessToken,
        name: Option<&str>,
    ) -> Result<Vec<StoredVersion<StoredQuery>>, GatewayError> {
        let path = name.map_or_else(
            || "/operator/stored-queries".to_owned(),
            |name| format!("/operator/stored-queries/{}", path_segment(&name)),
        );
        let mut held = Vec::new();
        for index in 0..MOST_PAGES {
            let asked = PageRequest {
                offset: index.saturating_mul(MAX_PAGE),
                limit: MAX_PAGE,
            };
            let mut request = Request::new(Method::GET, path.clone());
            request.query("offset", asked.offset);
            request.query("limit", asked.limit);
            let page: Page<StoredVersion<StoredQuery>> = self.send(request, token).await?;
            let read = u64::try_from(page.items.len()).unwrap_or(u64::MAX);
            held.extend(page.items);
            if read == 0 || asked.offset.saturating_add(read) >= page.total {
                break;
            }
        }
        Ok(held)
    }

    /// Reads each member's copy of `at` against the registry's (§12.7
    /// stored-query-drift).
    ///
    /// # Errors
    /// Returns [`GatewayError::Status`] for a refusal, a `400`
    /// (`stored-query-fan-out-unsupported`) among them where the gateway
    /// does not distribute, and [`GatewayError::Call`] when the call failed
    /// or the answer reports no member.
    pub async fn copies(
        &self,
        token: &AccessToken,
        at: &StoredAt,
    ) -> Result<Reported, GatewayError> {
        let mut request = Request::new(
            Method::GET,
            at.path(&format!("{ITS_REST}/definition/query"), ""),
        );
        every_member(&mut request)?;
        let (status, body) = self.exchange(&self.base, request, token).await?;
        reported(status, body, &[StatusCode::OK, StatusCode::MULTI_STATUS])
    }

    /// Sends the held version `at` to every member again from the admin
    /// listener, as the operator (§12.7 stored-query-drift).
    ///
    /// # Errors
    /// Returns [`GatewayError::NoAdmin`] when no admin listener is
    /// configured, [`GatewayError::Status`] for a refusal, and
    /// [`GatewayError::Call`] when the call failed or the answer reports no
    /// member.
    pub async fn send_again(
        &self,
        token: &AccessToken,
        at: &StoredAt,
    ) -> Result<Reported, GatewayError> {
        let admin = self.admin.as_ref().ok_or(GatewayError::NoAdmin)?;
        let mut request = Request::new(
            Method::POST,
            at.path("/admin/stored-queries", "/distribute"),
        );
        every_member(&mut request)?;
        let (status, body) = self.exchange(admin, request, token).await?;
        reported(status, body, &DISTRIBUTED)
    }

    /// Stores `aql` as the new version `at`, and with `distribute` sends it
    /// to every member as well (§12.7, N44).
    ///
    /// # Errors
    /// Returns [`GatewayError::Status`] for a refusal, a `409` among them
    /// for a version the registry holds already, and [`GatewayError::Call`]
    /// when the call failed or a distribution's answer reports no member.
    pub async fn save(
        &self,
        token: &AccessToken,
        at: &StoredAt,
        aql: &str,
        distribute: bool,
    ) -> Result<Saved, GatewayError> {
        let call = |source| GatewayError::Call { source };
        let mut request = Request::new(
            Method::PUT,
            at.path(&format!("{ITS_REST}/definition/query"), ""),
        );
        request.text_body(aql, "text/plain").map_err(call)?;
        if distribute {
            every_member(&mut request)?;
        }
        let (status, body) = self.exchange(&self.base, request, token).await?;
        if distribute {
            return reported(status, body, &DISTRIBUTED).map(|sent| Saved::Sent(Box::new(sent)));
        }
        if status == StatusCode::OK {
            Ok(Saved::Held)
        } else {
            Err(GatewayError::Status { status, body })
        }
    }

    /// Sends `request` to `root` as the operator and returns the status and
    /// body of any answer, a server error's included, which a distribution
    /// answers with its report.
    pub(super) async fn exchange(
        &self,
        root: &Url,
        request: Request,
        token: &AccessToken,
    ) -> Result<(StatusCode, ErrorBody), GatewayError> {
        match self.client(root, token)?.execute(on_behalf(request)).await {
            Ok(answer) => Ok((answer.status(), answer.error_body())),
            Err(ClientError::ServiceFailure { status, body, .. }) => Ok((status, body)),
            Err(source) => Err(GatewayError::Call { source }),
        }
    }
}

/// The statuses a distribution answers with its report (§11.4, §12.7).
const DISTRIBUTED: [StatusCode; 4] = [
    StatusCode::OK,
    StatusCode::MULTI_STATUS,
    StatusCode::FAILED_DEPENDENCY,
    StatusCode::GATEWAY_TIMEOUT,
];

/// Names every active member as the request's targets (§8.4).
fn every_member(request: &mut Request) -> Result<(), GatewayError> {
    request
        .header(headers::ENDPOINT, EVERY_MEMBER)
        .map_err(|source| GatewayError::Call { source })
}

/// The report `body` carries when `status` is one of `reports`, else the
/// refusal it is.
fn reported(
    status: StatusCode,
    body: ErrorBody,
    reports: &[StatusCode],
) -> Result<Reported, GatewayError> {
    if !reports.contains(&status) {
        return Err(GatewayError::Status { status, body });
    }
    // NOTE: §11.4: a 424 or 504 whose body is no report is the gateway's own
    // error document, legitimately not a per-member report, so it is a refusal.
    match serde_json::from_slice::<ReportedBody>(body.raw()) {
        Ok(read) => Ok(Reported {
            status,
            registry: read.meta.registry,
            federation: read.meta.federation,
        }),
        Err(_unreported) if status.is_success() => Err(GatewayError::Unreported { status }),
        Err(_unreported) => Err(GatewayError::Status { status, body }),
    }
}

#[cfg(test)]
mod tests {
    use super::StoredAt;

    #[test]
    fn a_version_is_a_qualified_name_and_three_numbers() {
        assert!(StoredAt::new("org.example::vitals", "1.2.0").is_some());
        assert!(StoredAt::new("vitals", "1.2.0").is_none(), "no namespace");
        assert!(StoredAt::new("org.example::vitals", "1.2").is_none());
        assert!(StoredAt::new("org.example::vi/tals", "1.2.0").is_none());
        assert!(StoredAt::new("org.example::vitals", "1.x.0").is_none());
    }
}
