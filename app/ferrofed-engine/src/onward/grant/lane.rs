// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The onward lane of one endpoint (§13.1, N25).
//!
//! Every call a verified caller originates reaches the node under the token
//! `ferrohealth-smart`'s onward client obtains for that caller (RFC 8693
//! §2.1, RFC 7523 §2.1).
//!
//! The lane's issuer signs tokens of one kind, and a caller reaches the node
//! through it only when that kind carries the caller ([`route`]): a user of
//! the node's organisation at a SMART issuer, a professional of another
//! party at a `federation` issuer, and another party's organisation at a
//! `federation` issuer whose lane opts in ([`Organisations`]). Every other
//! caller is refused before anything is sent. An organisation reaches the node read-only ([`reads`]), and the
//! library refuses a caller whose token does not carry the lane's
//! correlation claim before the token endpoint is asked. The client
//! credentials grant of the lane's own `oauth` table carries only the
//! gateway's own work, which no caller originates, and never stands in for a
//! failed exchange.
//!
//! Where the lane's `[onward]` table names no scope, each call asks for the
//! caller's granted scopes that cover the operation and no more, and a call
//! no scope covers is refused before the token endpoint is asked: without
//! `scope` the authorization server would choose one (RFC 8693 §2.1). A
//! configured scope, such as an on-behalf-of grant's `.default`, is asked
//! for as configured. A token bound with `DPoP` (RFC 9449) is handed to the
//! node client under the `DPoP` scheme, which proves each request with the
//! key the lane's `oauth` table names.
//!
//! The library runs the grant the issuer's profile picks, checks every
//! issued token (the issuer, the audience, the lifetime, the actor and the
//! person) and caches it under the caller's token and the target. Which
//! caller is exchanged at which issuer kind is our own design.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use ferrofed_registry::id::EndpointId;
use ferrohealth_smart::client::onward::exchange::Onward;
use ferrohealth_smart::client::onward::{OnwardError, SubjectToken as OnwardSubject, Target};
use ferrohealth_smart::kind::{CallerKind, IssuerKind};
use ferrohealth_smart::scope::{ScopeError, ScopeSet};
use http::{HeaderValue, Method};
use openehr_its::rest::client::{Credentials, CredentialsError, CredentialsProvider};
use openehr_its::rest::routes::RouteMatch;
use secrecy::SecretString;

use crate::conveyance::Conveyance;
use crate::dispatch::SharedCredentials;
use crate::hygiene::Withheld;
use crate::onward::grant::on_behalf::{ForCall, OnBehalf, SubjectToken, carries_withheld};

/// The scheme of an RFC 6750 §2.1 bearer credential.
const BEARER: &str = "bearer";

/// The scheme of an RFC 9449 §7.1 `DPoP`-bound credential.
const DPOP: &str = "dpop";

/// How a caller of one kind reaches a node through a lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Route {
    /// Under a token the lane's issuer exchanges the caller's for.
    Exchanged,
    /// Not at all: the lane's issuer carries no caller of this kind.
    Refused,
}

/// Whether a lane carries another party's organisation, which no named
/// person stands behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Organisations {
    /// The lane refuses an organisation, the default.
    Refused,
    /// The lane exchanges an organisation's token, and the node is reached
    /// read-only; the deployment opts in per agreement.
    ReadOnly,
}

/// Returns how a caller of `caller` reaches a node whose lane's issuer signs
/// tokens of `issuer`, carrying `organisations`.
///
/// A user of the node's organisation, whatever the type of their `fhirUser`
/// and whether or not an actor acts for them, is exchanged at a SMART
/// issuer, and a professional of another party at a `federation` issuer.
/// Another party's organisation is exchanged at a `federation` issuer whose
/// lane opts in. A system is carried by none, so it is refused.
// NOTE: no specification governs this: our own design; ferrohealth-smart classifies every
// contact-point token as a person, so a contact point never reaches the organisation arm.
#[must_use]
pub const fn route(caller: &CallerKind, issuer: IssuerKind, organisations: Organisations) -> Route {
    match (caller, issuer) {
        (CallerKind::ExternalPerson(_), IssuerKind::Federation) => Route::Exchanged,
        (user, IssuerKind::Smart) if user.is_user() => Route::Exchanged,
        (CallerKind::ExternalOrganisation(_), IssuerKind::Federation)
            if matches!(organisations, Organisations::ReadOnly) =>
        {
            Route::Exchanged
        }
        _ => Route::Refused,
    }
}

/// Returns whether the ITS-REST operation `operation` only reads: a query,
/// or a `GET`, `HEAD` or `OPTIONS` request.
// NOTE: RFC 9110 §9.2.1, these methods are safe; every operation of the ITS-REST query
// group runs AQL, which reads.
#[must_use]
pub fn reads(operation: &RouteMatch) -> bool {
    operation.group == "query"
        || [Method::GET, Method::HEAD, Method::OPTIONS].contains(&operation.method)
}

/// Why a call made for a caller got no onward token, so nothing was sent.
///
/// No variant carries a token, a secret or a claim value.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LaneError {
    /// The caller was asserted by the edge, so the gateway holds no token
    /// of it to exchange.
    #[error("the caller was asserted by the edge, so the gateway holds no token of it to exchange")]
    Edge,
    /// The call conveys a verified caller but carries no token of it.
    #[error("the call carries no verified token of its caller to exchange")]
    NoSubject,
    /// No granted scope of the caller covers the operation and the lane
    /// names no scope of its own, so an exchange would let the authorization
    /// server choose one (RFC 8693 §2.1); nothing was sent.
    #[error("no scope of the caller covers the operation, so its token was not exchanged")]
    NoScope,
    /// The caller's granted scope holds a token outside the RFC 6749 §3.3
    /// grammar, so it cannot be asked for; nothing was sent.
    #[error("the caller's granted scope is not an RFC 6749 scope, so its token was not exchanged")]
    Scope(#[source] ScopeError),
    /// The caller is of a kind the lane's issuer does not carry.
    #[error("a {caller} caller is never exchanged at a {issuer} issuer")]
    NotCarried {
        /// The caller's kind.
        caller: &'static str,
        /// The issuer's kind.
        issuer: IssuerKind,
    },
    /// The caller's token carries an identifier the request withholds, so
    /// it was not sent to the token endpoint (§5.4.1, N33).
    #[error("the caller's token carries a withheld patient identifier, so it was not exchanged")]
    Withheld,
    /// The issuer issued a token that is no bearer token, which the node
    /// client cannot send.
    #[error(
        "the onward issuer issued a token the node client can send neither as a bearer nor as a DPoP-bound token"
    )]
    NotBearer,
    /// The exchange was refused, the caller's token lacks the correlation
    /// claim of a chained route, or the issued token failed the onward
    /// check.
    #[error("the onward exchange failed")]
    Onward(#[source] OnwardError),
}

impl LaneError {
    /// Whether the lane refused the call by its own rule, from the caller
    /// and the lane's configuration, with nothing asked of its issuer: an
    /// expected outcome, never an upstream failure.
    #[must_use]
    pub const fn is_refusal(&self) -> bool {
        matches!(
            self,
            Self::Edge
                | Self::NoSubject
                | Self::NoScope
                | Self::Scope(_)
                | Self::NotCarried { .. }
                | Self::Withheld
        )
    }
}

/// A write through an onward lane that carries its caller read-only, such
/// as another party's organisation; nothing was sent and no token was
/// asked for.
#[derive(Debug, thiserror::Error)]
#[error("endpoint {endpoint} is reached read-only for this caller, so the write was not sent")]
pub struct ReadOnly {
    /// The endpoint.
    pub endpoint: EndpointId,
}

/// The onward lane of one endpoint.
///
/// `Debug` names the endpoint and the issuer's kind, never a token.
#[derive(Clone)]
pub struct Lane(Arc<Inner>);

/// What every call of one endpoint's lane shares.
struct Inner {
    endpoint: EndpointId,
    onward: Onward,
    target: Target,
    kind: IssuerKind,
    organisations: Organisations,
    gateway: SharedCredentials,
}

impl Lane {
    /// The lane of `endpoint`: `onward`, the client of an issuer of `kind`
    /// carrying `organisations`, asking for `target`, with `gateway` the
    /// credentials of the gateway's own requests, which no caller
    /// originates.
    #[must_use]
    pub fn new(
        endpoint: EndpointId,
        (onward, target): (Onward, Target),
        (kind, organisations): (IssuerKind, Organisations),
        gateway: SharedCredentials,
    ) -> Self {
        Self(Arc::new(Inner {
            endpoint,
            onward,
            target,
            kind,
            organisations,
            gateway,
        }))
    }

    /// The kind of tokens the lane's issuer signs.
    #[must_use]
    pub fn kind(&self) -> IssuerKind {
        self.0.kind
    }
}

impl OnBehalf for Lane {
    fn provider(&self, conveyance: &Conveyance, withheld: &Arc<Withheld>) -> SharedCredentials {
        match ForCall::of(conveyance, withheld) {
            None => Arc::clone(&self.0.gateway),
            Some(call) => Arc::new(ForCaller {
                inner: Arc::clone(&self.0),
                call,
                last: Mutex::new(None),
            }),
        }
    }

    fn committer_kind(&self) -> Option<IssuerKind> {
        Some(self.0.kind)
    }

    fn read_only(&self, conveyance: &Conveyance) -> bool {
        conveyance
            .subject()
            .and_then(SubjectToken::onward)
            .is_some_and(|onward| matches!(onward.kind(), CallerKind::ExternalOrganisation(_)))
    }
}

impl fmt::Debug for Lane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lane")
            .field("endpoint", &self.0.endpoint)
            .field("kind", &self.0.kind)
            .field("organisations", &self.0.organisations)
            .finish_non_exhaustive()
    }
}

/// The credentials of one call made for a verified caller.
struct ForCaller {
    inner: Arc<Inner>,
    call: ForCall,
    /// The `Authorization` value last handed out, which a `401` drops.
    last: Mutex<Option<HeaderValue>>,
}

impl ForCaller {
    /// The subject the lane exchanges and the target it asks for, or why it
    /// exchanges none.
    fn subject(&self) -> Result<(&OnwardSubject, Target), LaneError> {
        if self.call.edge {
            return Err(LaneError::Edge);
        }
        let subject = self.call.subject.as_ref().ok_or(LaneError::NoSubject)?;
        let onward = subject.onward().ok_or(LaneError::NoSubject)?;
        if route(onward.kind(), self.inner.kind, self.inner.organisations) == Route::Refused {
            return Err(LaneError::NotCarried {
                caller: onward.kind().as_str(),
                issuer: self.inner.kind,
            });
        }
        if carries_withheld(subject, &self.call.withheld) {
            return Err(LaneError::Withheld);
        }
        let target = &self.inner.target;
        if target.scope().is_some() {
            return Ok((onward, target.clone()));
        }
        // NOTE: RFC 8693 §2.1, a request without scope lets the authorization server
        // choose one, so the lane asks for the caller's covering scopes or nothing.
        let scope = ScopeSet::parse(subject.scope()).map_err(LaneError::Scope)?;
        if scope.is_empty() {
            return Err(LaneError::NoScope);
        }
        Ok((onward, target.clone().with_scope(scope)))
    }

    /// The credential the lane's issuer exchanges the caller's token for:
    /// a bearer token (RFC 6750 §2.1), or a `DPoP`-bound one the node client
    /// proves (RFC 9449 §7.1).
    async fn token(&self) -> Result<Credentials, LaneError> {
        let (subject, target) = self.subject()?;
        let issued = self
            .inner
            .onward
            .token(subject, None, &target)
            .await
            .map_err(LaneError::Onward)?;
        tracing::debug!(
            endpoint = %self.inner.endpoint,
            "an onward token was obtained for a caller"
        );
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(issued.header().clone());
        // NOTE: RFC 9110 §11.1, a field value that is no visible ASCII names no
        // scheme the node client can send, which is the NotBearer refusal.
        let value = issued.header().to_str().ok().ok_or(LaneError::NotBearer)?;
        if issued.as_ref().dpop_key().is_some() {
            credential(value, DPOP)
                .map(|token| Credentials::dpop(token.to_owned()))
                .ok_or(LaneError::NotBearer)
        } else {
            credential(value, BEARER)
                .map(|token| Credentials::Bearer(SecretString::from(token.to_owned())))
                .ok_or(LaneError::NotBearer)
        }
    }
}

#[async_trait::async_trait]
impl CredentialsProvider for ForCaller {
    async fn credentials(&self) -> Result<Credentials, CredentialsError> {
        self.token().await.map_err(CredentialsError::new)
    }

    // NOTE: RFC 6750 §3.1, a refused token may be replaced, so the next call
    // exchanges again; it is never renewed with the gateway's own.
    fn refused(&self) {
        let stale = self
            .last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let (Some(stale), Ok((subject, target))) = (stale, self.subject()) {
            self.inner.onward.invalidate(subject, None, &target, &stale);
        }
    }
}

impl fmt::Debug for ForCaller {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForCaller")
            .field("endpoint", &self.inner.endpoint)
            .field("edge", &self.call.edge)
            .finish_non_exhaustive()
    }
}

/// Returns the credential of `value`, an `Authorization` field value, when
/// its scheme is `scheme`, which RFC 9110 §11.1 makes case-insensitive.
fn credential<'a>(value: &'a str, scheme: &str) -> Option<&'a str> {
    let (named, token) = value.split_once(' ')?;
    let token = token.trim();
    (named.eq_ignore_ascii_case(scheme) && !token.is_empty()).then_some(token)
}

#[cfg(test)]
mod tests {
    use super::{Organisations, Route, credential, reads, route};
    use ferrohealth_smart::federation::External;
    use ferrohealth_smart::kind::{CallerKind, IssuerKind};
    use http::Method;
    use openehr_its::rest::routes::{self, Lookup};

    const REFUSED: Organisations = Organisations::Refused;
    const READ_ONLY: Organisations = Organisations::ReadOnly;

    const USERS: [CallerKind; 6] = [
        CallerKind::Patient,
        CallerKind::Practitioner,
        CallerKind::PractitionerRole,
        CallerKind::RelatedPerson,
        CallerKind::Person,
        CallerKind::User,
    ];

    #[test]
    fn a_user_is_exchanged_at_a_smart_issuer_alone() {
        for kind in &USERS {
            for organisations in [REFUSED, READ_ONLY] {
                assert_eq!(
                    Route::Exchanged,
                    route(kind, IssuerKind::Smart, organisations)
                );
                assert_eq!(
                    Route::Refused,
                    route(kind, IssuerKind::Federation, organisations)
                );
            }
        }
    }

    #[test]
    fn a_system_is_never_exchanged_and_never_sent_under_the_gateway() {
        for issuer in [IssuerKind::Smart, IssuerKind::Federation] {
            assert_eq!(
                Route::Refused,
                route(&CallerKind::System, issuer, READ_ONLY)
            );
        }
    }

    #[test]
    fn a_professional_of_another_party_is_exchanged_at_a_federation_issuer_alone() {
        let person = CallerKind::ExternalPerson(Box::new(External::new(
            "synthetic-remote-professional",
            std::collections::BTreeMap::new(),
        )));
        assert_eq!(
            Route::Exchanged,
            route(&person, IssuerKind::Federation, REFUSED)
        );
        assert_eq!(Route::Refused, route(&person, IssuerKind::Smart, READ_ONLY));
    }

    #[test]
    fn the_scheme_reads_case_insensitively() {
        assert_eq!(Some("abc"), credential("Bearer abc", "bearer"));
        assert_eq!(Some("abc"), credential("bEaReR abc", "bearer"));
        assert_eq!(None, credential("DPoP abc", "bearer"));
        assert_eq!(None, credential("Bearer ", "bearer"));
    }

    fn organisation() -> CallerKind {
        CallerKind::ExternalOrganisation(Box::new(External::new(
            "synthetic-remote-organisation",
            std::collections::BTreeMap::new(),
        )))
    }

    #[test]
    fn an_organisation_is_exchanged_at_a_federation_issuer_only_when_the_lane_opts_in() {
        let organisation = organisation();
        assert_eq!(
            Route::Refused,
            route(&organisation, IssuerKind::Federation, REFUSED)
        );
        assert_eq!(
            Route::Exchanged,
            route(&organisation, IssuerKind::Federation, READ_ONLY)
        );
        assert_eq!(
            Route::Refused,
            route(&organisation, IssuerKind::Smart, READ_ONLY)
        );
    }

    #[test]
    fn opting_in_to_organisations_changes_no_other_callers_route() {
        let person = CallerKind::ExternalPerson(Box::new(External::new(
            "synthetic-remote-professional",
            std::collections::BTreeMap::new(),
        )));
        for kind in [&person, &CallerKind::System, &CallerKind::Person] {
            assert_eq!(
                route(kind, IssuerKind::Federation, REFUSED),
                route(kind, IssuerKind::Federation, READ_ONLY)
            );
        }
    }

    #[test]
    fn a_query_and_a_safe_method_read_and_every_other_operation_writes() {
        let operation = |method: Method, path: &str| match routes::lookup(&method, path) {
            Lookup::Matched(matched) => matched,
            _ => panic!("{method} {path} is an ITS-REST operation"),
        };
        let ehr = "7d44b88c-4199-4bad-97dc-d78268e01398";
        assert!(reads(&operation(Method::POST, "/query/aql")));
        assert!(reads(&operation(Method::GET, "/query/aql")));
        assert!(reads(&operation(Method::GET, &format!("/ehr/{ehr}"))));
        assert!(!reads(&operation(
            Method::POST,
            &format!("/ehr/{ehr}/contribution")
        )));
        assert!(!reads(&operation(
            Method::POST,
            &format!("/ehr/{ehr}/composition")
        )));
        assert!(!reads(&operation(Method::POST, "/ehr")));
    }
}
