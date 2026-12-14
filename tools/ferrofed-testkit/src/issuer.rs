// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A test issuer: an authorization server the suites mint RFC 9068 access
//! tokens with, its key pairs generated per run so no private key is ever
//! committed.
//!
//! [`Issuer`] holds one or more signing keys, publishes their public halves
//! as a JWK Set (RFC 7517 §5), serves that set over HTTP from a mock
//! [`Server`] beside its RFC 8414 metadata, which names the set as its
//! `jwks_uri`, writes the set to a file, and signs whatever claims a test
//! chooses. [`Claims`] starts
//! from a token the gateway admits for every operation, so a test changes
//! only the claim it is about. No specification governs the harness: our own
//! design.

use std::fmt;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED_SIGNING, ECDSA_P384_SHA384_FIXED_SIGNING, EcdsaKeyPair,
};
use jsonwebtoken::jwk::{Jwk, JwkSet, KeyAlgorithm, PublicKeyUse};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::Serialize;
use serde_json::value::RawValue;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::mock::Server;

/// The path a served key set answers at.
pub const JWKS_PATH: &str = "/jwks.json";

/// The path a served issuer's metadata answers at (RFC 8414 §3).
pub const METADATA_PATH: &str = "/.well-known/oauth-authorization-server";

/// The scopes a default token grants: every family, every permission, every
/// resource, in the `user/` compartment.
pub const EVERY_SCOPE: &str = "user/aql-*.cruds user/composition-*.cruds user/template-*.cruds";

/// The HL7 v3 `ActReason` code system a purpose of use is coded in.
pub const ACT_REASON: &str = "http://terminology.hl7.org/CodeSystem/v3-ActReason";

/// A test issuer could not be set up or could not sign.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum IssuerError {
    /// A key pair could not be generated.
    #[error("a key pair could not be generated")]
    Generate,
    /// The key could not be described as a JWK, or the token not signed.
    #[error("the token or the key could not be written")]
    Sign(#[source] jsonwebtoken::errors::Error),
    /// The claims could not be written as JSON.
    #[error("the claims could not be written")]
    Json(#[source] serde_json::Error),
    /// The key set file could not be written.
    #[error("the key set file could not be written")]
    Io(#[source] std::io::Error),
}

/// One signing key of an issuer.
struct Key {
    /// The `kid` it is published under.
    kid: String,
    /// The algorithm it signs with.
    algorithm: Algorithm,
    /// The private half.
    encoding: EncodingKey,
    /// The public half, as published.
    jwk: Jwk,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Key")
            .field("kid", &self.kid)
            .field("algorithm", &self.algorithm)
            .finish_non_exhaustive()
    }
}

/// A test issuer: its identifier, its signing keys and the key it signs with.
#[derive(Debug)]
pub struct Issuer {
    /// The `iss` its tokens carry.
    name: String,
    /// Every key it publishes; the last one signs.
    keys: Vec<Key>,
}

impl Issuer {
    /// Returns an issuer named `name` with one ES256 key, `kid` `k1`.
    ///
    /// # Errors
    /// Returns [`IssuerError`] when the key pair cannot be generated.
    pub fn new(name: impl Into<String>) -> Result<Self, IssuerError> {
        let mut issuer = Self {
            name: name.into(),
            keys: Vec::new(),
        };
        issuer.add_key("k1", Algorithm::ES256)?;
        Ok(issuer)
    }

    /// Returns the `iss` its tokens carry.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Adds a key of `algorithm` (ES256 or ES384) published as `kid`, which
    /// signs from now on; the earlier keys stay published.
    ///
    /// # Errors
    /// Returns [`IssuerError`] when the key pair cannot be generated, or the
    /// algorithm is not one this issuer generates.
    pub fn add_key(&mut self, kid: &str, algorithm: Algorithm) -> Result<(), IssuerError> {
        let curve = match algorithm {
            Algorithm::ES256 => &ECDSA_P256_SHA256_FIXED_SIGNING,
            Algorithm::ES384 => &ECDSA_P384_SHA384_FIXED_SIGNING,
            _ => return Err(IssuerError::Generate),
        };
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(curve, &SystemRandom::new())
            .map_err(|_unspecified| IssuerError::Generate)?;
        let encoding = EncodingKey::from_ec_der(pkcs8.as_ref());
        let mut jwk = Jwk::from_encoding_key(&encoding, algorithm).map_err(IssuerError::Sign)?;
        jwk.common.key_id = Some(kid.to_owned());
        jwk.common.public_key_use = Some(PublicKeyUse::Signature);
        jwk.common.key_algorithm = Some(match algorithm {
            Algorithm::ES384 => KeyAlgorithm::ES384,
            _ => KeyAlgorithm::ES256,
        });
        self.keys.push(Key {
            kid: kid.to_owned(),
            algorithm,
            encoding,
            jwk,
        });
        Ok(())
    }

    /// Stops publishing every key but the one that signs.
    pub fn retire_old_keys(&mut self) {
        let keep = self.keys.len().saturating_sub(1);
        self.keys.drain(..keep);
    }

    /// Returns the published key set.
    #[must_use]
    pub fn jwks(&self) -> JwkSet {
        JwkSet {
            keys: self.keys.iter().map(|key| key.jwk.clone()).collect(),
        }
    }

    /// Returns the published key set as JSON.
    ///
    /// # Errors
    /// Returns [`IssuerError::Json`] when the set cannot be written.
    pub fn jwks_json(&self) -> Result<String, IssuerError> {
        serde_json::to_string(&self.jwks()).map_err(IssuerError::Json)
    }

    /// Writes the key set as it is now to `path`, for a resource server
    /// that reads it from a file.
    ///
    /// # Errors
    /// Returns [`IssuerError::Json`] when the set cannot be written, and
    /// [`IssuerError::Io`] when the file cannot.
    pub fn write_jwks(&self, path: &std::path::Path) -> Result<(), IssuerError> {
        std::fs::write(path, self.jwks_json()?).map_err(IssuerError::Io)
    }

    /// Starts a mock server that answers `GET` [`METADATA_PATH`] with this
    /// issuer's metadata and `GET` [`JWKS_PATH`] with the key set as it is
    /// now.
    ///
    /// The metadata names this issuer, so a resource server reads it only
    /// when the issuer is named for the server: [`Issuer::at`].
    ///
    /// # Errors
    /// Returns [`IssuerError::Json`] when the set cannot be written.
    pub async fn serve(&self) -> Result<Server, IssuerError> {
        let server = Server::start().await;
        self.publish(&server).await?;
        Ok(server)
    }

    /// Mounts the metadata and the key set as it is now on `server`, ahead
    /// of any mounted before.
    ///
    /// # Errors
    /// Returns [`IssuerError::Json`] when the set cannot be written.
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    pub async fn publish(&self, server: &Server) -> Result<(), IssuerError> {
        server.reset().await;
        let metadata = serde_json::json!({
            "issuer": self.name,
            "jwks_uri": format!("{}{JWKS_PATH}", server.uri()),
            "token_endpoint": format!("{}/token", server.uri()),
        });
        Mock::given(method("GET"))
            .and(path(METADATA_PATH))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_string(metadata.to_string()),
            )
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path(JWKS_PATH))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_string(self.jwks_json()?),
            )
            .mount(server)
            .await;
        Ok(())
    }

    /// Returns an issuer with one ES256 key, `kid` `k1`, named for a mock
    /// server it then serves its metadata and key set from, and that server.
    ///
    /// # Errors
    /// Returns [`IssuerError`] when the key pair cannot be generated or the
    /// set cannot be written.
    pub async fn at() -> Result<(Self, Server), IssuerError> {
        let server = Server::start().await;
        let issuer = Self::new(server.uri())?;
        issuer.publish(&server).await?;
        Ok((issuer, server))
    }

    /// Returns the header the signing key writes: its algorithm, its `kid`,
    /// and `typ` `at+jwt` (RFC 9068 §2.1).
    #[must_use]
    pub fn header(&self) -> Header {
        let Some(key) = self.keys.last() else {
            return Header::default();
        };
        let mut header = Header::new(key.algorithm);
        header.kid = Some(key.kid.clone());
        header.typ = Some(String::from("at+jwt"));
        header
    }

    /// Signs `claims` under the signing key's header.
    ///
    /// # Errors
    /// Returns [`IssuerError`] when the token cannot be signed.
    pub fn mint(&self, claims: &Claims) -> Result<String, IssuerError> {
        self.mint_with(&self.header(), claims)
    }

    /// Signs `claims` under `header`, which a test may have changed.
    ///
    /// # Errors
    /// Returns [`IssuerError`] when the token cannot be signed.
    pub fn mint_with(&self, header: &Header, claims: &Claims) -> Result<String, IssuerError> {
        let payload = serde_json::to_string(claims).map_err(IssuerError::Json)?;
        self.sign(header, &payload)
    }

    /// Signs the JSON text `payload`, whatever it holds, under `header`.
    ///
    /// # Errors
    /// Returns [`IssuerError`] when `payload` is no JSON or the token cannot
    /// be signed.
    pub fn sign(&self, header: &Header, payload: &str) -> Result<String, IssuerError> {
        let raw = RawValue::from_string(payload.to_owned()).map_err(IssuerError::Json)?;
        let Some(key) = self.keys.last() else {
            return Err(IssuerError::Generate);
        };
        jsonwebtoken::encode(header, &raw, &key.encoding).map_err(IssuerError::Sign)
    }
}

/// The claims of a test token: by default, every claim RFC 9068 §2.2
/// requires, every scope, and the purpose of use `TREAT` in the IHE IUA
/// extension.
#[derive(Debug, Clone)]
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: a test writes the confirmation and the eHDSI attributes it asserts as JSON"
)]
pub struct Claims {
    /// `iss`.
    pub iss: String,
    /// `sub`.
    pub sub: String,
    /// `aud`.
    pub aud: String,
    /// `exp`, in seconds since the epoch.
    pub exp: i64,
    /// `nbf`, when set.
    pub nbf: Option<i64>,
    /// `iat`.
    pub iat: i64,
    /// `jti`.
    pub jti: String,
    /// `client_id`.
    pub client_id: String,
    /// `scope`, when set.
    pub scope: Option<String>,
    /// The IHE IUA extension, when set.
    pub extensions: Option<Extensions>,
    /// RFC 9396 `authorization_details`, when set.
    pub authorization_details: Option<Vec<AuthorizationDetail>>,
    /// The SMART on openEHR `ehrId` of the launch context, when set.
    pub ehr_id: Option<String>,
    /// The RFC 8693 §4.1 `act` claim, the current actor's string claims by
    /// name, when set.
    pub act: Option<std::collections::BTreeMap<String, String>>,
    /// The RFC 7800 `cnf` claim, when set: the key or the certificate the
    /// token is bound to.
    pub cnf: Option<serde_json::Value>,
    /// The Keycloak `realm_access` claim, when set: the realm roles EHRbase
    /// reads a token's roles from.
    pub realm_access: Option<RealmAccess>,
    /// What a contact point's authorization server asserts, each value at
    /// its dotted field name (`professional.hp_identifier`); empty by
    /// default. A field `ferrohealth_smart::federation::EHDSI_IUA_CLAIMS`
    /// names is written as its claim under `extensions.ihe_iua`, every other
    /// under `ehdsi`, nested at the dots, as the `ehdsi` mapping reads them.
    pub ehdsi: Attributes,
    /// Any other string claim, by name: the claims a deployment maps in
    /// an `[auth.issuer.<name>.federation]` table, for instance.
    pub other: std::collections::BTreeMap<String, String>,
}

/// The attributes a test token asserts under `ehdsi`, each at its dotted
/// field name.
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: a test writes each attribute it asserts as JSON"
)]
pub type Attributes = std::collections::BTreeMap<String, serde_json::Value>;

/// The claims of [`Claims`] as they are signed: the asserted fields
/// placed by [`placed`], the rest as the fields hold them.
#[derive(Serialize)]
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: the placed attributes are JSON"
)]
struct Wire<'a> {
    iss: &'a str,
    sub: &'a str,
    aud: &'a str,
    exp: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    nbf: Option<i64>,
    iat: i64,
    jti: &'a str,
    client_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extensions: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    authorization_details: Option<&'a [AuthorizationDetail]>,
    #[serde(rename = "ehrId", skip_serializing_if = "Option::is_none")]
    ehr_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    act: Option<&'a std::collections::BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cnf: Option<&'a serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    realm_access: Option<&'a RealmAccess>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ehdsi: Option<serde_json::Value>,
    #[serde(flatten)]
    other: &'a std::collections::BTreeMap<String, String>,
}

impl Serialize for Claims {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (extensions, ehdsi) = placed(self).map_err(serde::ser::Error::custom)?;
        Wire {
            iss: &self.iss,
            sub: &self.sub,
            aud: &self.aud,
            exp: self.exp,
            nbf: self.nbf,
            iat: self.iat,
            jti: &self.jti,
            client_id: &self.client_id,
            scope: self.scope.as_deref(),
            extensions,
            authorization_details: self.authorization_details.as_deref(),
            ehr_id: self.ehr_id.as_deref(),
            act: self.act.as_ref(),
            cnf: self.cnf.as_ref(),
            realm_access: self.realm_access.as_ref(),
            ehdsi,
            other: &self.other,
        }
        .serialize(serializer)
    }
}

/// The `extensions` and `ehdsi` claims of `claims`: each asserted field
/// IHE ITI TF-2 3.71.4.2.2.1.1 has a claim for at that claim under
/// `extensions.ihe_iua`, over the IUA extension the claims set, and every
/// other under `ehdsi`, nested at the dots, as a MyHealth@EU contact
/// point's authorization server writes them
/// (`ferrohealth_smart::federation::Mapping::Ehdsi`).
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: the placed attributes are JSON"
)]
fn placed(
    claims: &Claims,
) -> Result<(Option<serde_json::Value>, Option<serde_json::Value>), serde_json::Error> {
    let mut extensions = claims
        .extensions
        .as_ref()
        .map(serde_json::to_value)
        .transpose()?;
    let mut rest = serde_json::Map::new();
    for (name, value) in &claims.ehdsi {
        let claim = ferrohealth_smart::federation::EHDSI_IUA_CLAIMS
            .iter()
            .find(|(field, _)| field.as_str() == name)
            .map(|(_, claim)| *claim);
        let Some(claim) = claim else {
            nest(&mut rest, name, value.clone())?;
            continue;
        };
        let root = extensions.get_or_insert_with(|| serde_json::json!({}));
        let iua = root
            .as_object_mut()
            .map(|object| {
                object
                    .entry("ihe_iua")
                    .or_insert_with(|| serde_json::json!({}))
            })
            .and_then(serde_json::Value::as_object_mut)
            .ok_or_else(|| serde::ser::Error::custom("the IUA extension is no object"))?;
        iua.insert(claim.to_owned(), value.clone());
    }
    let ehdsi = (!rest.is_empty()).then_some(serde_json::Value::Object(rest));
    Ok((extensions, ehdsi))
}

/// Inserts `value` into `root` at the dotted `name`, nested at the dots.
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: the placed attributes are JSON"
)]
fn nest(
    root: &mut serde_json::Map<String, serde_json::Value>,
    name: &str,
    value: serde_json::Value,
) -> Result<(), serde_json::Error> {
    let mut segments: Vec<&str> = name.split('.').collect();
    let Some(last) = segments.pop() else {
        return Ok(());
    };
    let mut at = root;
    for segment in segments {
        let entry = at
            .entry(segment.to_owned())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        let serde_json::Value::Object(next) = entry else {
            return Err(serde::ser::Error::custom("a field nests under a value"));
        };
        at = next;
    }
    at.insert(last.to_owned(), value);
    Ok(())
}

impl Claims {
    /// Returns the default claims of a token `issuer` issues for `audience`,
    /// valid for ten minutes from now.
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "a fixture id is non-key randomness, a random version 4 UUID"
    )]
    pub fn new(issuer: &str, audience: &str) -> Self {
        let now = jiff::Timestamp::now().as_second();
        Self {
            iss: issuer.to_owned(),
            sub: String::from("synthetic-caller"),
            aud: audience.to_owned(),
            exp: now.saturating_add(600),
            nbf: None,
            iat: now,
            jti: uuid::Uuid::new_v4().to_string(),
            client_id: String::from("synthetic-client"),
            scope: Some(EVERY_SCOPE.to_owned()),
            extensions: Some(Extensions::treatment()),
            authorization_details: None,
            ehr_id: None,
            act: None,
            cnf: None,
            realm_access: None,
            ehdsi: std::collections::BTreeMap::new(),
            other: std::collections::BTreeMap::new(),
        }
    }
}

/// The Keycloak `realm_access` claim: the realm roles of the token's
/// subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RealmAccess {
    /// `roles`.
    pub roles: Vec<String>,
}

/// The `extensions` claim of IHE IUA.
#[derive(Debug, Clone, Serialize)]
pub struct Extensions {
    /// `ihe_iua`.
    pub ihe_iua: IheIua,
}

impl Extensions {
    /// The IUA extension declaring the purpose `TREAT` for the synthetic
    /// organisation `urn:oid:2.999.7`.
    #[must_use]
    pub fn treatment() -> Self {
        Self {
            ihe_iua: IheIua {
                subject_organization_id: Some(String::from("urn:oid:2.999.7")),
                subject_name: None,
                national_provider_identifier: None,
                subject_organization: None,
                subject_role: Vec::new(),
                person_id: None,
                purpose_of_use: vec![Coding {
                    system: ACT_REASON.to_owned(),
                    code: String::from("TREAT"),
                }],
            },
        }
    }
}

/// The `ihe_iua` extension.
#[derive(Debug, Clone, Serialize)]
pub struct IheIua {
    /// `subject_organization_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject_organization_id: Option<String>,
    /// `subject_name`, the user's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject_name: Option<String>,
    /// `national_provider_identifier`, the professional's identifier from
    /// their national authority.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub national_provider_identifier: Option<String>,
    /// `subject_organization`, the name of the user's organisation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject_organization: Option<String>,
    /// `subject_role`, an array of FHIR `Coding`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subject_role: Vec<Coding>,
    /// `person_id`, a patient identifier, for a test that proves the
    /// gateway never reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person_id: Option<String>,
    /// `purpose_of_use`, an array of FHIR `Coding`.
    pub purpose_of_use: Vec<Coding>,
}

/// A FHIR `Coding`.
#[derive(Debug, Clone, Serialize)]
pub struct Coding {
    /// `system`.
    pub system: String,
    /// `code`.
    pub code: String,
}

/// One RFC 9396 authorization detail with a `purpose_of_use`.
#[derive(Debug, Clone, Serialize)]
pub struct AuthorizationDetail {
    /// `type`.
    #[serde(rename = "type")]
    pub kind: String,
    /// `purpose_of_use`, written `system|code`.
    pub purpose_of_use: String,
}

#[cfg(test)]
mod tests {
    use super::{Claims, Issuer};
    use jsonwebtoken::{DecodingKey, Validation};

    #[test]
    fn a_minted_token_verifies_under_the_published_key() {
        let issuer = Issuer::new("https://issuer.example").unwrap();
        let token = issuer
            .mint(&Claims::new(issuer.name(), "urn:example:gateway"))
            .unwrap();
        let jwks = issuer.jwks();
        let key = DecodingKey::from_jwk(jwks.find("k1").unwrap()).unwrap();
        let mut validation = Validation::new(jsonwebtoken::Algorithm::ES256);
        validation.set_audience(&["urn:example:gateway"]);
        let header = jsonwebtoken::decode_header(&token).unwrap();
        assert_eq!(Some("at+jwt"), header.typ.as_deref());
        jsonwebtoken::decode::<serde::de::IgnoredAny>(&token, &key, &validation).unwrap();
    }

    #[test]
    fn a_new_key_signs_and_the_old_one_stays_published_until_retired() {
        let mut issuer = Issuer::new("https://issuer.example").unwrap();
        issuer
            .add_key("k2", jsonwebtoken::Algorithm::ES384)
            .unwrap();
        assert_eq!(Some("k2"), issuer.header().kid.as_deref());
        assert_eq!(2, issuer.jwks().keys.len());
        issuer.retire_old_keys();
        assert_eq!(1, issuer.jwks().keys.len());
        assert!(issuer.jwks().find("k2").is_some());
    }
}
