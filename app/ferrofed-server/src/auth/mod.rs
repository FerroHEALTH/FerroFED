// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Client authentication: every request to the ITS-REST surface and to
//! `OPTIONS {base}/` comes from a caller the gateway verified (§13.1, N25,
//! CP-17 inbound; §7a.2).
//!
//! `ferrohealth-smart` checks the credential. A caller presents an access
//! token in `Authorization: Bearer` (RFC 6750 §2.1), which the crate reads
//! and holds to the `b64token` syntax; its `iss` names an issuer `[auth]`
//! trusts, whose metadata and key set the crate reads (RFC 8414 §3) and
//! whose signature, `iss`, `aud`, `exp` and `nbf` it checks under the RFC
//! 9068 profile, with an asymmetric algorithm only; or the token is checked
//! by the one introspected issuer's RFC 7662 endpoint (`introspection`).
//! In the edge mode, a proxy authenticates the caller and the gateway
//! verifies the proxy's signed assertion, in the header the deployment
//! names, with the same checks (`verify`).
//!
//! The caller then needs what the operation requires ([`permission`]): a
//! SMART on openEHR resource scope, checked by the crate's
//! `Requirement::OpenEhr` with what the issuer's `[[trust.issuer]]` entry
//! lets count, and a purpose of use unless the deployment declared it
//! optional (§13.4). A request that reaches patient data also needs a
//! natural person behind the token, or a client its issuer declares as
//! acting for the professional the token names, and the authentication
//! assurance its issuer's entry requires (Regulation (EU) 2025/327 Annex II
//! 3.1). A national contact point, a `federation` issuer whose
//! `[auth.issuer.<name>.federation]` table sets `contact_point = true`, vouches for the
//! professional of another Member State whose request its connector relays
//! ([`contact_point`]): `ferrohealth-smart` holds its token to the
//! MyHealth@EU contact-point profile, and the token must be bound to the
//! client certificate of the connection it arrives on (RFC 8705 §3). A
//! request that
//! fails is answered `400`, `401`, `403` or `503` and reaches nothing behind
//! the gate; one that passes carries its [`Caller`] in its extensions. The
//! caller's credential is never forwarded to a node: the node dispatch sends
//! each endpoint its own onward credentials and copies no client header
//! without a rule naming it.
//!
//! The [`Gate`] in place is held by a [`trust::Trust`], which a reload of
//! the configuration replaces whole; each request takes it once at the
//! [`guard`](guard::guard) and is admitted against that gate alone.
//!
//! The health family and `GET {base}/` stay open: they describe the process
//! and the product, no patient and no member (no specification governs this:
//! our own design). The JSON Web Key Set the gateway publishes for its own
//! client assertions is public too (RFC 7517), and is served beside them,
//! outside the gate.

mod attributes;
pub mod caller;
pub mod contact_point;
pub mod face;
pub mod guard;
mod introspection;
pub mod operator;
pub mod permission;
mod reference;
pub mod refusal;
pub mod trust;
mod verify;

use std::fmt;
use std::sync::Arc;

use ferrofed_engine::conveyance::caller::Acting;
use ferrofed_identity::role::consent::{Requester, Systems};
use ferrofed_registry::id::EhrId;
use ferrohealth_smart::client::onward::SubjectToken as OnwardSubject;
use ferrohealth_smart::federation::{Attribute, Field};
use ferrohealth_smart::guard::{
    CredentialHeader, Gate as SmartGate, Requirement as SmartRequirement,
};
use ferrohealth_smart::kind::CallerKind;
use ferrohealth_smart::openehr::smart_scopes::{Permission, ResourceFamily, SmartScope};
use ferrohealth_smart::openehr::{self, granted};
use ferrohealth_smart::refusal::Reason;
use ferrohealth_smart::resource::{Access, Caller as SmartCaller, Honoured};
use ferrohealth_smart::sender::ClientCertificate;
use ferrohealth_smart::sender::proof::ProofCheck;
use ferrohealth_smart::sender::replay::{MemoryReplayStore, ReplayStore};
use http::HeaderMap;
use secrecy::SecretString;

use crate::auth::caller::{
    Actor, Caller, PatientContext, Professional, Representation, Stated, VerifiedBy,
};
use crate::auth::contact_point::ContactPoints;
use crate::auth::introspection::Introspected;
use crate::auth::permission::{Requirement, Resource};
use crate::auth::refusal::{MachineRefusal, Refusal, Refused};
use crate::auth::verify::Verifiers;
use crate::config::auth::{AuthMode, AuthSettings, IssuerSettings, Verification};
use crate::error::ncp::NcpError;
use ferrohealth_smart::federation::contact::EhdsiCode;

/// The verifier of every caller, built from `[auth]` and `[trust]`.
#[derive(Debug)]
pub struct Gate {
    /// Where the credential travels.
    mode: AuthMode,
    /// Whether a purpose of use is required.
    purpose_required: bool,
    /// The scope that admits a caller to the operator surface.
    product_scope: Option<String>,
    /// The realm every challenge names.
    realm: String,
    /// The issuers on the trust list, with their policy.
    issuers: Vec<IssuerSettings>,
    /// The crate's gate, which reads the credential from `Authorization`,
    /// or from the edge's header in the edge mode, and checks it with the
    /// issuers' verifiers.
    smart: SmartGate,
    /// The key the security log's caller references are made under, kept
    /// by every gate that succeeds this one, so a reference stays stable for
    /// the life of the process.
    references: Arc<reference::References>,
    /// The national contact points `OPTIONS {base}/` declares.
    contact_points: Arc<ContactPoints>,
    /// Where each accepted `DPoP` proof is recorded, kept by every gate that
    /// succeeds this one.
    replay: Replay,
}

/// The store a gate records each accepted `DPoP` proof in.
#[derive(Clone)]
struct Replay(Arc<dyn ReplayStore>);

impl fmt::Debug for Replay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Replay").finish_non_exhaustive()
    }
}

impl Gate {
    /// Returns the gate `settings` describe, its `DPoP` proofs recorded in
    /// the memory of this process alone; no metadata or key set is read yet.
    #[must_use]
    pub fn new(settings: &AuthSettings) -> Self {
        Self::replaying(settings, Arc::new(MemoryReplayStore::new()))
    }

    /// Returns the gate `settings` describe, its `DPoP` proofs recorded in
    /// `replay`; no metadata or key set is read yet.
    #[must_use]
    pub fn replaying(settings: &AuthSettings, replay: Arc<dyn ReplayStore>) -> Self {
        Self::keyed(
            settings,
            (Arc::new(reference::References::fresh()), Replay(replay)),
        )
    }

    /// Returns the gate `settings` describe in place of this one, with the
    /// same caller references and replay store; no metadata or key set is
    /// read yet, so each issuer's is read again.
    #[must_use]
    pub fn succeeding(&self, settings: &AuthSettings) -> Self {
        Self::keyed(
            settings,
            (Arc::clone(&self.references), self.replay.clone()),
        )
    }

    /// Returns the national contact points the gate's issuers declare, as
    /// `OPTIONS {base}/` declares them.
    #[must_use]
    pub fn contact_points(&self) -> &Arc<ContactPoints> {
        &self.contact_points
    }

    /// Returns the issuers on the trust list, in the order `[auth]` writes
    /// them.
    #[must_use]
    pub fn issuers(&self) -> &[IssuerSettings] {
        &self.issuers
    }

    /// Returns the realm every challenge names.
    #[must_use]
    pub fn realm(&self) -> &str {
        &self.realm
    }

    /// Returns the gate `settings` describe, its caller references made
    /// under `references` and its `DPoP` proofs recorded in `replay`.
    #[expect(
        clippy::expect_used,
        reason = "ferrohealth-smart's AuthSection::resolve validated the [auth.dpop] settings, the one check ProofCheck::new repeats"
    )]
    fn keyed(
        settings: &AuthSettings,
        (references, replay): (Arc<reference::References>, Replay),
    ) -> Self {
        let mut keyed = Vec::new();
        let mut introspected = None;
        for issuer in &settings.issuers {
            let trusted = Arc::new(issuer.clone());
            match &issuer.verification {
                Verification::KeySet(server) => keyed.push(((**server).clone(), trusted)),
                Verification::Introspection(settings) => {
                    introspected = Some(Introspected::new((**settings).clone(), trusted));
                }
            }
        }
        let edge = matches!(settings.mode, AuthMode::Edge(_));
        let bearer: Arc<dyn ferrohealth_smart::resource::Verifier> =
            Arc::new(Verifiers::new(keyed, introspected, edge));
        let smart = SmartGate::open()
            .with_bearer(bearer)
            .with_realm(settings.realm.clone());
        // NOTE: no specification governs the edge mode: our own design; the proxy's
        // assertion is the whole value of the header the deployment names.
        let smart = match &settings.mode {
            AuthMode::Token => smart,
            AuthMode::Edge(name) => {
                smart.with_credential_header(CredentialHeader::bare(name.clone()))
            }
        };
        // NOTE: RFC 9449 §7.1, §11.1: a DPoP request is admitted only with
        // [auth.dpop], and its proof is spent in the store every replica shares.
        let smart = match &settings.dpop {
            Some(proofs) => smart.with_dpop(Arc::new(
                ProofCheck::new(proofs.clone(), Arc::clone(&replay.0))
                    .expect("the DPoP settings should have been validated when [auth] resolved"),
            )),
            None => smart,
        };
        Self {
            mode: settings.mode.clone(),
            purpose_required: settings.purpose_required,
            product_scope: settings.product_scope.clone(),
            realm: settings.realm.clone(),
            issuers: settings.issuers.clone(),
            smart,
            references,
            contact_points: Arc::new(ContactPoints::of(settings)),
            replay,
        }
    }

    /// Verifies the caller of a request with `headers`, arriving on a
    /// connection whose client presented `certificate`, and checks it
    /// against `requirement`, where `named` is the resource the request path
    /// names.
    ///
    /// The caller keeps its verified access token only when `exchanging`, a
    /// node's grant exchanging it (RFC 8693 §2.1), and only when the gateway
    /// verified it by signature or introspection; otherwise the token is
    /// dropped with the request's headers.
    ///
    /// A refusal to a national contact point carries its Requirements
    /// Catalogue 10.0.0 §1.25 code: the one `ferrohealth-smart` gives a
    /// refused token, and [`NcpError::of`] the gateway's own refusal.
    ///
    /// # Errors
    /// Returns the [`Refused`] the request is answered with.
    pub async fn admit(
        &self,
        (headers, line): (&HeaderMap, Option<Line<'_>>),
        (requirement, named): (Requirement, Option<&str>),
        exchanging: bool,
    ) -> Result<Caller, Refused> {
        // NOTE: no specification governs this: our own design; an operation no
        // caller may reach is refused before any credential is read.
        if requirement == Requirement::Refused {
            return Err(Refusal::Operation.into());
        }
        let (smart, credential) = self.authenticate(headers, line).await?;
        // NOTE: no specification governs this: our own design; the verifier that
        // routed the token by its `iss` attached that issuer's trust entry.
        let entry = smart
            .extension::<Arc<IssuerSettings>>()
            .map(Arc::clone)
            .ok_or(Refused {
                refusal: Refusal::Invalid,
                check: Some(Reason::UntrustedIssuer),
                ncp: None,
            })?;
        let contact_point = entry.national_contact_point.is_some();
        self.policy(
            headers,
            (smart, credential),
            &entry,
            (requirement, named),
            exchanging,
        )
        .map_err(|refused| {
            if contact_point {
                refused.to_contact_point(NcpError::of(refused.refusal.code()))
            } else {
                refused
            }
        })
    }

    /// Holds the caller `smart` authenticates with `credential`, vouched for
    /// by `trusted`, to the gateway's policy for `requirement` on `named`.
    fn policy(
        &self,
        headers: &HeaderMap,
        (smart, credential): (SmartCaller, String),
        trusted: &IssuerSettings,
        (requirement, named): (Requirement, Option<&str>),
        exchanging: bool,
    ) -> Result<Caller, Refused> {
        let caller = self.caller(&smart, trusted)?;
        let correlation = match &trusted.national_contact_point {
            Some(declared) => contact_point::correlation(headers, declared)?,
            None => None,
        };
        let caller = caller
            .with_audience(trusted.verification.audience().first().cloned())
            .with_correlation(correlation);
        let mut caller = if exchanging {
            // NOTE: no specification governs this: our own design; a caller with no
            // bearer token of its own (Basic, or asserted by the edge) is legitimately
            // no onward subject, and a node's onward lane then refuses it.
            let onward =
                OnwardSubject::from_caller(&smart, SecretString::from(credential.clone())).ok();
            caller
                .with_token(SecretString::from(credential))
                .with_onward(onward)
        } else {
            caller
        };
        let access = Access::Caller(Arc::new(smart));
        let none = Honoured::default();
        match requirement {
            Requirement::Caller => return Ok(caller),
            Requirement::Refused => return Err(Refusal::Operation.into()),
            Requirement::Operator => {
                let admitted = self.product_scope.as_ref().is_some_and(|scope| {
                    SmartRequirement::Scope(scope.clone()).met_by(&access, none)
                });
                return admitted
                    .then_some(caller)
                    .ok_or_else(|| Refusal::Scope.into());
            }
            Requirement::Demographic => {
                let listed = SmartRequirement::Client {
                    client_ids: trusted.demographic_clients.iter().cloned().collect(),
                    basic_users: Vec::new(),
                };
                if !listed.met_by(&access, none) {
                    return Err(Refusal::Demographic.into());
                }
                // NOTE: SMART on openEHR master08 §Resource Scopes: a patient scope reaches "data
                // within that patient's EHR", so listing its client never widens it to parties.
                if openehr::patient_grant(caller.scopes()) {
                    return Err(Refusal::PatientDemographic.into());
                }
            }
            Requirement::Scope {
                family,
                permission,
                resource,
            } => {
                let resources: Vec<Option<String>> = match resource {
                    Resource::Unnamed => vec![None],
                    Resource::Path(_) => vec![named.map(str::to_owned)],
                    Resource::Sections => permission::sections()
                        .ok_or(Refusal::Scope)?
                        .into_iter()
                        .map(Some)
                        .collect(),
                };
                caller = scoped(caller, &access, trusted, (family, permission), &resources)?;
            }
        }
        if requirement.reaches_patient_data() {
            professional(&caller, trusted)?;
        }
        // NOTE: §13.4 authn-purpose-of-use, a node must never be left to infer
        // the purpose, so a request that reaches past the gate carries one.
        if self.purpose_required && caller.identity().purposes().is_empty() {
            return Err(Refusal::PurposeOfUse.into());
        }
        Ok(caller)
    }

    /// Returns the caller the credential of `headers` authenticates, its
    /// `cnf` held to `certificate` (RFC 8705 §3), and the credential itself:
    /// the bearer token `ferrohealth-smart` reads from `Authorization`, or
    /// the edge's assertion from the header the deployment names, sent
    /// exactly once.
    async fn authenticate(
        &self,
        headers: &HeaderMap,
        line: Option<Line<'_>>,
    ) -> Result<(SmartCaller, String), Refused> {
        let authenticated = match line {
            None => self.smart.authenticate(headers).await,
            Some(line) => {
                let (mut parts, ()) = http::Request::new(()).into_parts();
                line.method.clone_into(&mut parts.method);
                parts.uri = http::Uri::try_from(line.path).map_err(|_path| Refusal::Malformed)?;
                parts.headers = headers.clone();
                if let Some(certificate) = line.certificate {
                    parts.extensions.insert(certificate.clone());
                }
                self.smart.authenticate_request(&parts).await
            }
        };
        let access = authenticated.map_err(|denied| {
            let refused = Refused::from(&denied);
            // NOTE: MyHealth@EU RC 10.0.0 §1.25: the contact-point check's own code, else
            // ERROR_SEC_GENERIC for any other refused token, as `EhdsiCode::of` gives it.
            if denied.ehdsi().is_some() || self.names_contact_point(headers) {
                refused.to_contact_point(Some(NcpError::shared(
                    denied.ehdsi().unwrap_or(EhdsiCode::SecGeneric),
                )))
            } else {
                refused
            }
        })?;
        let Access::Caller(caller) = access else {
            return Err(Refusal::Missing.into());
        };
        // NOTE: RFC 6750 §2.1, the credential the crate verified is the one field's
        // text after its scheme, or the whole value of the edge's header.
        let credential = self
            .smart
            .credential(headers)
            .ok_or(Refusal::Malformed)?
            .to_owned();
        Ok((Arc::unwrap_or_clone(caller), credential))
    }

    /// Returns the gateway's caller of `smart`, the crate's, vouched for by
    /// `trusted`, with every claim the gateway reads.
    fn caller(&self, smart: &SmartCaller, trusted: &IssuerSettings) -> Result<Caller, Refused> {
        let invalid = |check: &'static str| Refused {
            refusal: Refusal::Invalid,
            check: Some(Reason::Other(check)),
            ncp: None,
        };
        // NOTE: RFC 9068 §2.2 requires `client_id`, and IHE IUA ITI TF-2 3.71.4.2.2.1
        // tells a client from a person by it, so a token without one does not hold.
        let client_id = smart
            .client_id()
            .filter(|client| !client.is_empty())
            .ok_or_else(|| invalid("client_id"))?
            .to_owned();
        let verified_by = match (&self.mode, &trusted.verification) {
            (AuthMode::Edge(_), _) => VerifiedBy::Edge,
            (_, Verification::Introspection(_)) => VerifiedBy::Introspection,
            (_, Verification::KeySet(_)) => VerifiedBy::Signature,
        };
        let subject = smart.subject().to_owned();
        let statement = attributes::Statement::of(smart);
        // NOTE: RFC 9068 §2.2 and the issuer's profile: `ferrohealth-smart` classifies an
        // app-only token as a system, which names no natural person.
        let acting = match smart.kind() {
            CallerKind::System => Acting::Client,
            _ => Acting::Person,
        };
        // NOTE: Regulation (EU) No 910/2014 Art 8(2); the level is the one
        // `ferrohealth-smart` assessed under the issuer's [auth.issuer.<name>.assurance].
        let assurance = smart.assurance().level;
        if trusted.national_contact_point.is_some() {
            return contact_point_caller(smart, trusted, (subject, client_id), verified_by)
                .map(|caller| caller.with_assurance(assurance));
        }
        let stated = Stated {
            issuer: trusted.issuer.clone(),
            subject,
            client_id,
            // NOTE: IHE ITI TF-2 3.71.4.2.2.1.1; the IUA `subject_organization_id` names the provider's organisation.
            organisation: statement.text(Field::ProviderHealthcareProviderIdentifier),
            granted: smart.scope().join(" "),
            purposes: statement.purposes(),
        };
        let caller = Caller::new(stated, verified_by)
            .with_launch_ehr_id(smart.ehr_id().map(str::to_owned))
            .with_requester(requester(smart.kind()))
            .with_professional(statement.professional())
            .with_assurance(assurance)
            .with_acting(acting)
            .with_representative(representative(smart));
        Ok(caller)
    }

    /// Admits a machine whose client-credentials token (RFC 6749 §4.4) a
    /// trusted issuer signed for one of `clients`, and returns its client.
    ///
    /// The token must classify as a system, a token with no person behind
    /// it, under its issuer's profile; a person's token is never a machine's.
    ///
    /// # Errors
    /// Returns [`MachineRefusal::Missing`] when the request carries no
    /// bearer token, [`MachineRefusal::Invalid`] for one that does not
    /// verify, and [`MachineRefusal::Unlisted`] for a token of no system or
    /// of a client not in `clients`.
    pub async fn admit_machine(
        &self,
        headers: &HeaderMap,
        clients: &[String],
    ) -> Result<String, MachineRefusal> {
        let access =
            self.smart
                .authenticate(headers)
                .await
                .map_err(|denied| match denied.refusal() {
                    ferrohealth_smart::refusal::Refusal::Missing(_) => MachineRefusal::Missing,
                    _ => MachineRefusal::Invalid,
                })?;
        let Access::Caller(caller) = access else {
            return Err(MachineRefusal::Missing);
        };
        // NOTE: RFC 6749 §4.4, a machine authenticates as a client alone, so only a
        // token classified as a system's is admitted on a machine lane.
        if *caller.kind() != CallerKind::System {
            return Err(MachineRefusal::Unlisted);
        }
        caller
            .client_id()
            .filter(|client| clients.iter().any(|listed| listed == client))
            .map(str::to_owned)
            .ok_or(MachineRefusal::Unlisted)
    }

    /// Whether the credential of `headers` names a national contact point as
    /// its issuer, read before anything is verified (RFC 7519 §7.2).
    fn names_contact_point(&self, headers: &HeaderMap) -> bool {
        self.smart
            .credential(headers)
            .and_then(verify::unverified_issuer)
            .is_some_and(|issuer| {
                self.issuers.iter().any(|trusted| {
                    trusted.issuer == issuer && trusted.national_contact_point.is_some()
                })
            })
    }

    /// Whether any caller can be admitted: some issuer is on the trust list.
    #[must_use]
    pub fn admits_any(&self) -> bool {
        !self.issuers.is_empty()
    }

    /// Whether `headers` carry the field a credential travels in, read or
    /// not: `Authorization`, or the edge's header.
    #[must_use]
    pub fn presents_credential(&self, headers: &HeaderMap) -> bool {
        headers.contains_key(self.smart.credential_header().name())
    }
}

/// Who acts for the patient as the representative `smart` names: the
/// current actor of a `Patient` token's RFC 8693 §4.1 `act` claim, as the
/// issuer asserts it, or a `RelatedPerson` user with the patient in context.
// NOTE: Regulation (EU) 2025/327 Art 4(2); ferrohealth-smart reads `act` as asserted and names
// a `RelatedPerson` with a patient in context that patient's representative.
fn representative(smart: &SmartCaller) -> Option<Representation> {
    match (smart.kind(), smart.actor()) {
        (CallerKind::Patient, Some(actor)) => Some(Representation::Actor(Actor {
            issuer: Some(actor.issuer.clone()).filter(|issuer| !issuer.is_empty()),
            subject: Some(actor.sub.clone()).filter(|sub| !sub.is_empty()),
        })),
        (CallerKind::RelatedPerson, _) if smart.represented().is_some() => {
            Some(Representation::RelatedPerson)
        }
        _ => None,
    }
}

/// Returns the caller a national contact point's token `smart` names,
/// vouched for by `trusted`: what `ferrohealth-smart` read under the
/// contact-point profile, never a claim the gateway reads itself.
///
/// The caller names the professional by the identifier the identity
/// assertion carries and by no name (GDPR Art 5(1)(c)), its organisation
/// is the provider's identifier, and its purposes of use are the token's;
/// its assurance level is read as for any issuer, by the caller.
///
/// # Errors
///
/// Returns [`Refusal::Invalid`] when the crate classified the token as no
/// professional of another party, and [`Refusal::ContactPoint`] when it
/// lacks what the gateway relays or the access record refuses it.
fn contact_point_caller(
    smart: &SmartCaller,
    trusted: &IssuerSettings,
    (subject, client_id): (String, String),
    verified_by: VerifiedBy,
) -> Result<Caller, Refused> {
    // NOTE: MyHealth@EU Requirements Catalogue 10.0.0 requirement 01: a contact point's
    // token names the professional, so the crate admits it as an external person alone.
    let CallerKind::ExternalPerson(external) = smart.kind() else {
        return Err(Refused {
            refusal: Refusal::Invalid,
            check: Some(Reason::Other("contact-point")),
            ncp: None,
        });
    };
    let relayed = contact_point::relayed(&trusted.issuer, external)
        .filter(|relayed| contact_point::record(relayed, external).is_ok())
        .ok_or(Refusal::ContactPoint)?;
    let professional = &relayed.professional;
    let stated = Stated {
        issuer: trusted.issuer.clone(),
        subject,
        client_id,
        organisation: Some(relayed.provider.identifier.clone()),
        granted: smart.scope().join(" "),
        purposes: contact_point::purposes(external),
    };
    let named = Professional {
        identifier: Some(professional.hp_identifier.clone()),
        name: None,
        issuing_authority: Some(professional.issuing_authority_name.clone()),
        roles: professional.hp_professional_role.clone(),
    };
    Ok(Caller::new(stated, verified_by)
        .with_professional(named)
        .with_acting(Acting::Person)
        .binding_trc_patient(contact_point::trc_patient(external))
        .relayed_by_contact_point(relayed, (**external).clone()))
}

/// The request line a caller's credential is held to: its method and path,
/// which a `DPoP` proof binds (RFC 9449 §4.3), and the client certificate of
/// its connection (RFC 8705 §3).
#[derive(Debug, Clone, Copy)]
pub struct Line<'a> {
    /// The method.
    pub method: &'a http::Method,
    /// The path as the gateway received it, without its query.
    pub path: &'a str,
    /// The client certificate of the connection, when there was one.
    pub certificate: Option<&'a ClientCertificate>,
}

/// Returns `caller`, admitted to `permission` on a resource of `family`
/// named each of `resources`, when the crate's `Requirement::OpenEhr` finds
/// every one granted, with the scopes that cover it, and confined to its
/// patient when only `patient/` grants do.
///
/// # Errors
///
/// Returns [`Refusal::Scope`] when a resource is not granted, and the
/// refusals of [`patient_context`].
fn scoped(
    mut caller: Caller,
    access: &Access,
    trusted: &IssuerSettings,
    (family, permission): (ResourceFamily, Permission),
    resources: &[Option<String>],
) -> Result<Caller, Refusal> {
    let honoured = Honoured {
        backend: trusted
            .backend_clients
            .contains(caller.identity().client_id()),
        patient: trusted.patient.is_some(),
    };
    let met = resources.iter().all(|name| {
        SmartRequirement::OpenEhr {
            family,
            permission,
            resource: name.clone(),
        }
        .met_by(access, honoured)
    });
    if !met {
        return Err(Refusal::Scope);
    }
    // NOTE: N26, RFC 8693 §2.1 scope: an exchanged token asks for the granted
    // scopes that cover the operation, never the whole grant.
    let covering: Vec<SmartScope> = caller
        .scopes()
        .iter()
        .filter(|scope| {
            resources.iter().any(|name| {
                granted(
                    std::slice::from_ref(*scope),
                    family,
                    permission,
                    name.as_deref(),
                    honoured,
                )
            })
        })
        .cloned()
        .collect();
    let confined = openehr::confined(&covering);
    let backend = openehr::backend_only(&covering);
    caller = caller.with_covering(SmartScope::format_all(&covering));
    // NOTE: SMART on openEHR master08 §Resource Scopes: a `system/` scope is
    // granted "to backend applications acting without a user context".
    if backend {
        caller = caller.with_acting(Acting::Client);
    }
    if confined {
        let context = patient_context(&caller, trusted)?;
        caller = caller.with_patient(context);
    }
    Ok(caller)
}

/// The patient `caller`'s `patient/` grant is confined to: its token's
/// `ehrId` at the member `trusted` is bound to.
///
/// # Errors
///
/// Returns [`Refusal::PatientContext`] when the token carries no `ehrId`, or
/// one that is no openEHR `HIER_OBJECT_ID`, and [`Refusal::Scope`] when the
/// issuer is bound to no member, whose `patient/` grants then count for
/// nothing.
fn patient_context(caller: &Caller, trusted: &IssuerSettings) -> Result<PatientContext, Refusal> {
    let binding = trusted.patient.as_ref().ok_or(Refusal::Scope)?;
    // NOTE: SMART on openEHR master04 §Capabilities conveys the context "via the `ehrId`
    // token claim"; one absent, or no HIER_OBJECT_ID, names no patient to confine to.
    let ehr_id = caller
        .launch_ehr_id()
        .and_then(|claim| EhrId::new(claim).ok())
        .ok_or(Refusal::PatientContext)?;
    Ok(PatientContext::new(
        binding.endpoint.clone(),
        binding.ehr_id_system.clone(),
        ehr_id,
    ))
}

/// Holds `caller`, admitted to patient data, to who acts and how they
/// authenticated, as `issuer`'s assurance table requires.
///
/// Regulation (EU) 2025/327 Annex II 3.1 asks for "reliable mechanisms for
/// the identification and authentication of health professionals", and
/// Implementing Regulation (EU) 2026/2099 Art 6(3) sets the assurance level
/// of that authentication for a cross-border exchange. Which claim values
/// stand for which level, and the least level, are the deployment's per
/// issuer, in `[auth.issuer.<name>.assurance]`: no specification governs this: our
/// own design.
///
/// # Errors
///
/// Returns [`Refusal::NaturalPerson`] when a client acts with no person
/// behind it, and [`Refusal::Assurance`] when the issuer requires a level
/// and the token states none at or above it.
fn professional(caller: &Caller, issuer: &IssuerSettings) -> Result<(), Refusal> {
    if caller.acting() == Acting::Client {
        return Err(Refusal::NaturalPerson);
    }
    if let Some(minimum) = issuer
        .verification
        .assurance()
        .and_then(|assurance| assurance.minimum)
        && caller.assurance().is_none_or(|level| level < minimum)
    {
        return Err(Refusal::Assurance);
    }
    Ok(())
}

/// Returns who asks for the data, as a professional of another domestic
/// party's federation field sources state it: the professional's
/// identifier and role and the organisation's identifier and type, when
/// every one is stated (§13.1, §13.4), each with the code system it was
/// stated in.
fn requester(kind: &CallerKind) -> Option<Requester> {
    let CallerKind::ExternalPerson(external) = kind else {
        return None;
    };
    let (professional, professional_system) =
        stated(external.field(Field::ProfessionalHpIdentifier))?;
    let (role, role_system) = stated(external.field(Field::ProfessionalHpProfessionalRole))?;
    let (organisation, organisation_system) =
        stated(external.field(Field::ProviderHealthcareProviderIdentifier))?;
    let (organisation_type, organisation_type_system) =
        stated(external.field(Field::ProviderFacilityType))?;
    Requester::new(professional, role, organisation, organisation_type).map(|requester| {
        requester.with_systems(Systems {
            professional: professional_system,
            role: role_system,
            organisation: organisation_system,
            organisation_type: organisation_type_system,
        })
    })
}

/// Returns the one value `attribute` states and the code system it names: a
/// string as written with none, or the code of its one coding with that
/// coding's system. Several codings state no one value.
fn stated(attribute: Option<&Attribute>) -> Option<(String, Option<String>)> {
    match attribute? {
        Attribute::Text(text) => Some((text.clone(), None)),
        Attribute::Codes(codes) => match codes.as_slice() {
            [code] => Some((code.code.clone(), code.system.clone())),
            _ => None,
        },
    }
}

#[cfg(test)]
mod representative_tests {
    use ferrohealth_smart::kind::{Actor as SmartActor, CallerKind};
    use ferrohealth_smart::resource::Caller as SmartCaller;

    use super::representative;
    use crate::auth::caller::{Actor, Representation};

    fn caller(kind: CallerKind, patient: Option<&str>, actor: Option<SmartActor>) -> SmartCaller {
        let caller = SmartCaller::new(
            String::from("synthetic-subject"),
            Some(String::from("synthetic-client")),
            "patient/*.rs",
            patient.map(str::to_owned),
            kind,
        );
        match actor {
            Some(actor) => caller.with_actor(actor),
            None => caller,
        }
    }

    fn actor() -> SmartActor {
        SmartActor {
            issuer: String::from("https://actor.example.test"),
            sub: String::from("synthetic-actor"),
        }
    }

    #[test]
    fn the_actor_of_a_patient_token_is_the_patients_representative() {
        assert_eq!(
            Some(Representation::Actor(Actor {
                issuer: Some(String::from("https://actor.example.test")),
                subject: Some(String::from("synthetic-actor")),
            })),
            representative(&caller(CallerKind::Patient, None, Some(actor())))
        );
    }

    #[test]
    fn a_related_person_with_the_patient_in_context_is_the_representative() {
        assert_eq!(
            Some(Representation::RelatedPerson),
            representative(&caller(
                CallerKind::RelatedPerson,
                Some("synthetic-context"),
                None
            ))
        );
        assert_eq!(
            None,
            representative(&caller(CallerKind::RelatedPerson, None, None))
        );
    }

    #[test]
    fn no_other_token_names_a_representative() {
        assert_eq!(
            None,
            representative(&caller(CallerKind::Patient, None, None))
        );
        for kind in [
            CallerKind::Practitioner,
            CallerKind::Person,
            CallerKind::User,
        ] {
            assert_eq!(
                None,
                representative(&caller(kind, Some("synthetic-context"), Some(actor())))
            );
        }
    }
}

#[cfg(test)]
mod kind_tests {
    use std::collections::BTreeMap;

    use ferrohealth_smart::federation::{Attribute, Code, External, Field};
    use ferrohealth_smart::kind::{CallerKind, IssuerKind};
    use ferrohealth_smart::resource::{Caller as SmartCaller, Settings as KeySetSettings};

    use super::{contact_point_caller, requester};
    use crate::auth::caller::VerifiedBy;
    use crate::auth::refusal::Refusal;
    use crate::config::auth::{IssuerSettings, Verification};

    /// A professional of another party, with each of `fields` stated.
    fn external(fields: &[(Field, &str)]) -> CallerKind {
        let fields = fields
            .iter()
            .map(|(field, value)| (*field, Attribute::Text((*value).to_owned())))
            .collect::<BTreeMap<_, _>>();
        CallerKind::ExternalPerson(Box::new(External::new("synthetic-remote", fields)))
    }

    // NOTE: §13.1 and §13.4; the requester of a domestic federation route is read from the
    // fields ferrohealth-smart's federation table sources stated, and from no claim.
    #[test]
    fn a_domestic_federation_token_states_its_requester_through_caller_kind_alone() {
        let partner = external(&[
            (Field::ProfessionalHpIdentifier, "synthetic-uzi-0042"),
            (Field::ProfessionalHpProfessionalRole, "01.015"),
            (
                Field::ProviderHealthcareProviderIdentifier,
                "synthetic-ura-7",
            ),
            (Field::ProviderFacilityType, "V4"),
        ]);
        assert!(requester(&partner).is_some(), "{partner:?}");
        for kind in [CallerKind::Person, CallerKind::System, CallerKind::Patient] {
            assert_eq!(
                None,
                requester(&kind),
                "{kind:?} is no partner's professional"
            );
        }
    }

    // NOTE: §13.1 and §13.4; a value read with its coding keeps the code and the
    // coding's system, so the consent pre-filter can hold it to the systems it asks in.
    #[test]
    fn a_coded_requester_value_keeps_its_system() {
        let coded = |code: &str, system: Option<&str>| {
            Attribute::Codes(vec![Code {
                system: system.map(str::to_owned),
                code: code.to_owned(),
            }])
        };
        let fields = BTreeMap::from([
            (
                Field::ProfessionalHpIdentifier,
                Attribute::Text(String::from("synthetic-uzi-0042")),
            ),
            (
                Field::ProfessionalHpProfessionalRole,
                coded("01.015", Some("urn:oid:2.16.840.1.113883.2.4.15.111")),
            ),
            (
                Field::ProviderHealthcareProviderIdentifier,
                coded("synthetic-ura-7", None),
            ),
            (
                Field::ProviderFacilityType,
                coded("V4", Some("urn:oid:2.999.1")),
            ),
        ]);
        let partner =
            CallerKind::ExternalPerson(Box::new(External::new("synthetic-remote", fields)));
        let stated = requester(&partner).expect("every value is stated");
        assert_eq!("01.015", stated.role());
        assert_eq!("V4", stated.organisation_type());
        let systems = stated.systems();
        assert_eq!(None, systems.professional);
        assert_eq!(
            Some("urn:oid:2.16.840.1.113883.2.4.15.111"),
            systems.role.as_deref()
        );
        assert_eq!(None, systems.organisation);
        assert_eq!(
            Some("urn:oid:2.999.1"),
            systems.organisation_type.as_deref()
        );
    }

    // NOTE: MyHealth@EU Requirements Catalogue 10.0.0 requirement 01; a contact point's
    // token is served only when ferrohealth-smart classified it as an external person.
    #[test]
    fn a_contact_point_token_is_served_only_as_the_external_person_caller_kind_names() {
        let issuer = "https://ncp.example.test";
        let trusted = IssuerSettings::new(
            issuer,
            Verification::KeySet(Box::new(KeySetSettings::new(
                issuer,
                "urn:example:ferrofed-under-test",
                IssuerKind::Federation,
            ))),
        );
        for kind in [CallerKind::Person, CallerKind::System] {
            let smart = SmartCaller::new(
                "synthetic-hp".to_owned(),
                Some("synthetic-ncp".to_owned()),
                "patient/*.rs",
                None,
                kind,
            )
            .with_issuer(issuer.to_owned());
            let refused = contact_point_caller(
                &smart,
                &trusted,
                ("synthetic-hp".to_owned(), "synthetic-ncp".to_owned()),
                VerifiedBy::Signature,
            )
            .err()
            .map(|refused| refused.refusal);
            assert_eq!(Some(Refusal::Invalid), refused);
        }
    }
}
