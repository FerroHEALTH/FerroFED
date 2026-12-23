// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The gateway's trust material as `GET {base}/operator/trust` answers it.
//!
//! It names the issuers whose tokens the gateway admits, the public keys it
//! publishes at `{base}/.well-known/jwks.json`, and the certificates of its
//! listeners and of the client identities it presents to member nodes, each
//! with its validity. It is public material only: no private key, no
//! secret and no file path. The configuration file sets all of it, so the
//! report is read-only. No specification governs the report: our own
//! design.

use serde::{Deserialize, Serialize};

/// The answer of `GET {base}/operator/trust`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustReport {
    /// The issuers on the trust list, in the order `[auth]` writes them.
    pub issuers: Vec<TrustedIssuer>,
    /// The public keys the gateway publishes, in the order of its JWK Set.
    pub keys: Vec<PublishedKey>,
    /// The certificates the gateway presents and the anchors its listeners
    /// check client certificates against.
    pub certificates: Vec<CertificateReport>,
    /// The replica that answered.
    pub replica: String,
}

/// What an issuer's tokens are, as `[auth.issuer.<name>] kind` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IssuerKind {
    /// A SMART on FHIR authorization server of the deployment.
    Smart,
    /// The issuer of another federation, such as a national contact point.
    Federation,
}

/// How the gateway verifies an issuer's tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "kebab-case")]
pub enum Verification {
    /// As signed JWTs, against the issuer's key set.
    KeySet {
        /// Where the key set comes from.
        source: KeySetSource,
    },
    /// By RFC 7662 introspection at the issuer.
    Introspection {
        /// The introspection endpoint, absent when the issuer's metadata
        /// names it.
        #[serde(skip_serializing_if = "Option::is_none")]
        endpoint: Option<String>,
    },
}

/// Where an issuer's key set comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeySetSource {
    /// Fetched from the `jwks_uri` the issuer's metadata names.
    Fetched,
    /// Read from a file handed over out of band.
    File,
}

/// One issuer on the trust list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedIssuer {
    /// The issuer identifier its tokens carry in `iss`.
    pub issuer: String,
    /// What its tokens are.
    pub kind: IssuerKind,
    /// How its tokens are verified.
    pub verification: Verification,
    /// The audiences a token of the issuer must name one of.
    pub audience: Vec<String>,
    /// Whether the issuer is a national contact point.
    pub contact_point: bool,
    /// Whether the issuer's `patient/` grants are honoured.
    pub patients: bool,
}

/// What a published key signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "kebab-case")]
pub enum KeyRole {
    /// A key of the gateway's signing key ring, which signs its onward
    /// requests while it is the ring's current key.
    Signing {
        /// Where the key stands in the ring's rotation.
        state: RotationState,
    },
    /// The post-quantum ML-DSA key of `[signing]`.
    PostQuantum,
    /// The client key of an outbound grant, which its authorization server
    /// checks the gateway's client assertions against.
    Client,
}

/// Where a key of the signing key ring stands in its rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RotationState {
    /// The key every onward request is signed with.
    Current,
    /// The key the current one replaced, published during the rotation's
    /// overlap window and signing nothing.
    Previous,
    /// The key published ahead of a rotation, signing nothing until it is
    /// made the current key.
    Next,
}

/// One public key the gateway publishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedKey {
    /// The key's `kid`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kid: Option<String>,
    /// The key's `alg`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alg: Option<String>,
    /// The key's RFC 7638 thumbprint, base64url.
    pub thumbprint: String,
    /// What it signs.
    #[serde(flatten)]
    pub role: KeyRole,
}

/// What a certificate is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "use", rename_all = "kebab-case")]
pub enum CertificateUse {
    /// The client listener's server certificate, `[server.tls]`.
    ClientListener,
    /// The admin listener's server certificate, `[metrics.tls]`.
    AdminListener,
    /// An anchor the client listener checks client certificates against.
    ClientListenerAnchor,
    /// An anchor the admin listener checks client certificates against.
    AdminListenerAnchor,
    /// The client identity the gateway presents to a member endpoint.
    Onward {
        /// The member endpoint.
        endpoint: String,
    },
}

/// One certificate, as public material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificateReport {
    /// What it is for.
    #[serde(flatten)]
    pub used: CertificateUse,
    /// Its subject, RFC 4514.
    pub subject: String,
    /// Its issuer, RFC 4514.
    pub issuer: String,
    /// The start of its validity, RFC 3339.
    pub not_before: String,
    /// The end of its validity, RFC 3339.
    pub not_after: String,
    /// Its public key as an operator names it: the algorithm by name where
    /// known, with the curve of an EC key or the bits of an RSA key, such as
    /// `EC P-256` and `RSA 4096`.
    pub key: String,
    /// The SHA-256 fingerprint of its DER, upper-case hex pairs joined by
    /// colons.
    pub sha256: String,
}

#[cfg(test)]
mod tests {
    use super::{CertificateReport, CertificateUse, KeyRole, PublishedKey, RotationState};

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    fn a_certificate_names_its_use_beside_its_facts() -> Result<(), serde_json::Error> {
        let written = serde_json::to_string(&CertificateReport {
            used: CertificateUse::Onward {
                endpoint: "node-a-pub".to_owned(),
            },
            subject: "CN=gateway.example.org".to_owned(),
            issuer: "CN=Example CA".to_owned(),
            not_before: "2026-01-01T00:00:00Z".to_owned(),
            not_after: "2027-01-01T00:00:00Z".to_owned(),
            key: "EC P-256".to_owned(),
            sha256: "AB:CD".to_owned(),
        })?;
        assert!(
            written.starts_with(r#"{"use":"onward","endpoint":"node-a-pub","subject""#),
            "{written}"
        );
        Ok(())
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    fn a_signing_key_names_its_rotation_state_beside_its_role() -> Result<(), serde_json::Error> {
        let written = serde_json::to_string(&PublishedKey {
            kid: Some("fed-2026-12".to_owned()),
            alg: Some("ES256".to_owned()),
            thumbprint: "dGh1bWI".to_owned(),
            role: KeyRole::Signing {
                state: RotationState::Next,
            },
        })?;
        assert_eq!(
            r#"{"kid":"fed-2026-12","alg":"ES256","thumbprint":"dGh1bWI","role":"signing","state":"next"}"#,
            written
        );
        let client = serde_json::to_string(&PublishedKey {
            kid: None,
            alg: None,
            thumbprint: "dGh1bWI".to_owned(),
            role: KeyRole::Client,
        })?;
        assert_eq!(r#"{"thumbprint":"dGh1bWI","role":"client"}"#, client);
        Ok(())
    }
}
