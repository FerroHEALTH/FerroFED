// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The gateway's trust material as the Certificates and trust page draws
//! it.
//!
//! Read from `GET {base}/operator/trust`: the issuers whose tokens the
//! gateway admits, the public keys it publishes with where a signing key
//! stands in its rotation, and every certificate it presents or trusts with
//! how long it stays valid. All of it is public material: no private key,
//! no secret and no patient. No specification governs the console's model:
//! our own design.

use ferrofed_operator_api::trust::{
    CertificateReport, CertificateUse, IssuerKind, KeyRole, KeySetSource, PublishedKey,
    RotationState, TrustReport, TrustedIssuer, Verification,
};
use jiff::Timestamp;
use serde::Serialize;
use url::Url;

/// How many days before its end a certificate is drawn as expiring.
// NOTE: no specification governs this: our own design; thirty days leaves
// a change window for a certificate a CA issues by hand.
const EXPIRING_DAYS: i64 = 30;

/// The trust report, drawn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trust {
    /// Where the browser downloads the JWK Set from, when the gateway
    /// publishes a key.
    pub jwks: Option<String>,
    /// The issuers on the trust list, in the order `[auth]` writes them.
    pub issuers: Vec<Issuer>,
    /// The keys the gateway publishes, in the order of its JWK Set.
    pub keys: Vec<Key>,
    /// The certificates the gateway presents and the anchors it checks
    /// client certificates against.
    pub certificates: Vec<Certificate>,
    /// The replica that answered.
    pub replica: String,
}

impl Trust {
    /// `report` drawn at `now`, with `jwks` as the JWK Set's address.
    #[must_use]
    pub fn of(report: TrustReport, jwks: &Url, now: Timestamp) -> Self {
        Self {
            jwks: (!report.keys.is_empty()).then(|| jwks.to_string()),
            issuers: report.issuers.into_iter().map(Issuer::from).collect(),
            keys: report.keys.into_iter().map(Key::from).collect(),
            certificates: report
                .certificates
                .into_iter()
                .map(|certificate| Certificate::of(certificate, now))
                .collect(),
            replica: report.replica,
        }
    }
}

/// How the gateway verifies an issuer's tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verified {
    /// As JWTs, against the key set the issuer's metadata names.
    Fetched,
    /// As JWTs, against a key set read from a file.
    File,
    /// By RFC 7662 introspection at the issuer.
    Introspection,
}

/// What an issuer's tokens are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IssuerRole {
    /// A SMART authorization server's tokens for persons.
    Persons,
    /// A SMART authorization server whose `patient/` grants are honoured.
    Patients,
    /// The issuer of another federation.
    Federation,
}

/// One issuer on the trust list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issuer {
    /// Its `iss`.
    pub iss: String,
    /// What its tokens are.
    pub role: IssuerRole,
    /// The audiences its tokens name one of.
    pub audience: Vec<String>,
    /// How its tokens are verified.
    pub verified: Verified,
    /// Whether it is a national contact point.
    pub contact_point: bool,
}

impl From<TrustedIssuer> for Issuer {
    fn from(issuer: TrustedIssuer) -> Self {
        Self {
            role: match (issuer.kind, issuer.patients) {
                (IssuerKind::Federation, _) => IssuerRole::Federation,
                (IssuerKind::Smart, true) => IssuerRole::Patients,
                (IssuerKind::Smart, false) => IssuerRole::Persons,
            },
            verified: match issuer.verification {
                Verification::KeySet {
                    source: KeySetSource::Fetched,
                } => Verified::Fetched,
                Verification::KeySet {
                    source: KeySetSource::File,
                } => Verified::File,
                Verification::Introspection { .. } => Verified::Introspection,
            },
            iss: issuer.issuer,
            audience: issuer.audience,
            contact_point: issuer.contact_point,
        }
    }
}

/// What a published key signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Signs {
    /// The gateway's onward requests, as a key of its signing key ring.
    Onward,
    /// The gateway's onward requests, post-quantum.
    PostQuantum,
    /// The client assertions of an outbound grant.
    Client,
}

/// One key the gateway publishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    /// Its `kid`.
    pub kid: Option<String>,
    /// Its `alg`.
    pub alg: Option<String>,
    /// Its RFC 7638 thumbprint.
    pub thumbprint: String,
    /// What it signs.
    pub signs: Signs,
    /// Where a key of the signing key ring stands in its rotation.
    pub state: Option<RotationState>,
}

impl From<PublishedKey> for Key {
    fn from(key: PublishedKey) -> Self {
        let (signs, state) = match key.role {
            KeyRole::Signing { state } => (Signs::Onward, Some(state)),
            KeyRole::PostQuantum => (Signs::PostQuantum, None),
            KeyRole::Client => (Signs::Client, None),
        };
        Self {
            kid: key.kid,
            alg: key.alg,
            thumbprint: key.thumbprint,
            signs,
            state,
        }
    }
}

/// What a certificate is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Used {
    /// The client listener's server certificate.
    ClientListener,
    /// The admin listener's server certificate.
    AdminListener,
    /// An anchor of the client listener's client certificates.
    ClientListenerAnchor,
    /// An anchor of the admin listener's client certificates.
    AdminListenerAnchor,
    /// The client identity the gateway presents to a member endpoint.
    Onward,
}

/// Where a certificate stands in its validity at the time of the read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Validity {
    /// Valid, and not ending within the expiring window.
    Valid,
    /// Valid, and ending within the expiring window.
    Expiring,
    /// Past its end.
    Expired,
    /// Before its start.
    NotYetValid,
    /// The gateway sent a validity that is no RFC 3339 instant.
    Unreadable,
}

/// One certificate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Certificate {
    /// What it is for.
    pub used: Used,
    /// The member endpoint it is presented to, for a client identity.
    pub endpoint: Option<String>,
    /// Its subject.
    pub subject: String,
    /// Its issuer.
    pub issuer: String,
    /// The algorithm of its key.
    pub key: String,
    /// Its SHA-256 fingerprint.
    pub sha256: String,
    /// The end of its validity, RFC 3339.
    pub not_after: String,
    /// Where it stands in its validity.
    pub validity: Validity,
    /// The whole days until its end, negative once it has passed; `None`
    /// for an unreadable validity.
    pub days_left: Option<i64>,
}

impl Certificate {
    /// `report` as it stands at `now`.
    #[must_use]
    pub fn of(report: CertificateReport, now: Timestamp) -> Self {
        let (used, endpoint) = match report.used {
            CertificateUse::ClientListener => (Used::ClientListener, None),
            CertificateUse::AdminListener => (Used::AdminListener, None),
            CertificateUse::ClientListenerAnchor => (Used::ClientListenerAnchor, None),
            CertificateUse::AdminListenerAnchor => (Used::AdminListenerAnchor, None),
            CertificateUse::Onward { endpoint } => (Used::Onward, Some(endpoint)),
        };
        let window = report.not_before.parse::<Timestamp>().and_then(|start| {
            report
                .not_after
                .parse::<Timestamp>()
                .map(|end| (start, end))
        });
        let (validity, days_left) = match window {
            Ok((start, end)) => {
                let days = end.duration_since(now).as_secs().div_euclid(86_400);
                let validity = if now < start {
                    Validity::NotYetValid
                } else if now >= end {
                    Validity::Expired
                } else if days < EXPIRING_DAYS {
                    Validity::Expiring
                } else {
                    Validity::Valid
                };
                (validity, Some(days))
            }
            Err(error) => {
                tracing::warn!(%error, "the trust report names a validity that is no instant");
                (Validity::Unreadable, None)
            }
        };
        Self {
            used,
            endpoint,
            subject: report.subject,
            issuer: report.issuer,
            key: report.key,
            sha256: report.sha256,
            not_after: report.not_after,
            validity,
            days_left,
        }
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::trust::{CertificateReport, CertificateUse};
    use jiff::Timestamp;

    use super::{Certificate, Validity};

    /// A certificate valid through 2026 into 2027-01-01.
    fn certificate() -> CertificateReport {
        CertificateReport {
            used: CertificateUse::ClientListener,
            subject: "CN=gateway.example.org".to_owned(),
            issuer: "CN=Example CA".to_owned(),
            not_before: "2026-01-01T00:00:00Z".to_owned(),
            not_after: "2027-01-01T00:00:00Z".to_owned(),
            key: "ecPublicKey".to_owned(),
            sha256: "AB:CD".to_owned(),
        }
    }

    /// The validity and days left of the certificate at `now`.
    fn at(now: &str) -> (Validity, Option<i64>) {
        let drawn = Certificate::of(certificate(), now.parse().expect("an instant"));
        (drawn.validity, drawn.days_left)
    }

    #[test]
    fn a_certificate_far_from_its_end_is_valid() {
        assert_eq!((Validity::Valid, Some(61)), at("2026-11-01T00:00:00Z"));
    }

    #[test]
    fn a_certificate_within_thirty_days_of_its_end_is_expiring() {
        assert_eq!((Validity::Expiring, Some(29)), at("2026-12-02T12:00:00Z"));
    }

    #[test]
    fn a_certificate_past_its_end_is_expired() {
        assert_eq!((Validity::Expired, Some(-1)), at("2027-01-01T00:00:01Z"));
    }

    #[test]
    fn a_certificate_before_its_start_is_not_yet_valid() {
        assert_eq!(
            Validity::NotYetValid,
            at("2025-12-31T23:59:59Z").0,
            "before its start"
        );
    }

    #[test]
    fn an_unreadable_validity_is_drawn_as_unreadable() {
        let mut report = certificate();
        report.not_after = "next year".to_owned();
        let drawn = Certificate::of(report, Timestamp::UNIX_EPOCH);
        assert_eq!(
            (Validity::Unreadable, None),
            (drawn.validity, drawn.days_left)
        );
    }
}
