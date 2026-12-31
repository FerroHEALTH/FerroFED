// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The fixed cross-reference the offline suites resolve patients through.
//!
//! FerroFED keeps no patient index: a deployment resolves patients through a
//! PIX Manager. A test still needs a fixed answer, so it writes the rows it
//! needs as `[[testkit.crossref]]` (and `[[testkit.consent_denied]]`)
//! tables in the configuration text it builds, and [`take`] reads them out
//! of the text into a [`Fixture`], which builds the [`StaticResolver`] and
//! [`StaticConsentPrefilter`] they describe. The server's tests inject those
//! through its `test-seam` injection point, which a production build does
//! not compile. No specification governs the fixture: our own design.
//!
//! As a resolver the fixture answers `Resolved` for a row of the table and
//! `Unknown` for every other member asked; as a localizer it names the
//! members that have a row for the patient, and answers `NoRecords` when none
//! has. The consent pre-filter denies the members a row names for the
//! patient.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use ferrofed_identity::role::behalf::OnBehalfOf;
use ferrofed_identity::role::consent::{ConsentDecision, ConsentPrefilter, Requester};
use ferrofed_identity::role::localizer::{Localization, Localizer};
use ferrofed_identity::role::patient::{IdentifierNamespace, PatientRef};
use ferrofed_identity::role::resolver::{Identification, Resolution, Resolver};
use ferrofed_registry::id::{EhrId, NodeId};
use ferrofed_registry::records::{Records, Stated};
use ferrofed_registry::snapshot::RegistrySnapshot;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;

/// The table a test writes the fixture's rows under, which the gateway's
/// configuration does not know.
pub const TABLE: &str = "testkit";

/// The mode `OPTIONS {base}/` declares the fixture's localizer and consent
/// pre-filter under.
pub const MODE: &str = "development-static";

/// One cross-reference row, as a test writes it.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryDoc {
    namespace: IdentifierNamespace,
    value: String,
    member: NodeId,
    ehr_id: EhrId,
    /// Whether the cross-reference states the identifier as `old`.
    #[serde(default)]
    old: bool,
}

/// One consent row, as a test writes it: the patient whose consent denies
/// asking `member`.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConsentDoc {
    namespace: IdentifierNamespace,
    value: String,
    member: NodeId,
}

/// The `[testkit]` rows of a test's configuration text.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rows {
    #[serde(default)]
    crossref: Vec<EntryDoc>,
    #[serde(default)]
    consent_denied: Vec<ConsentDoc>,
}

/// The fixed cross-reference and consent rows a test wrote.
#[derive(Clone)]
pub struct Fixture {
    crossref: Vec<EntryDoc>,
    consent: Vec<ConsentDoc>,
}

impl fmt::Debug for Fixture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fixture")
            .field("crossref", &self.crossref.len())
            .field("consent", &self.consent.len())
            .finish()
    }
}

impl Fixture {
    /// The resolver, which also localizes, over the rows, each naming a
    /// member of `registry`.
    ///
    /// # Errors
    ///
    /// The reason when a row names no member of `registry`, or two rows are
    /// the same.
    pub fn resolver(&self, registry: &RegistrySnapshot) -> Result<Arc<StaticResolver>, String> {
        StaticResolver::new(&self.crossref, registry).map(Arc::new)
    }

    /// Whether the test wrote a consent row, so the fixture has a consent
    /// pre-filter.
    #[must_use]
    pub fn denies(&self) -> bool {
        !self.consent.is_empty()
    }

    /// The consent pre-filter over the consent rows.
    ///
    /// # Errors
    ///
    /// The reason when a row names no member of `registry`.
    pub fn prefilter(
        &self,
        registry: &RegistrySnapshot,
    ) -> Result<Arc<StaticConsentPrefilter>, String> {
        StaticConsentPrefilter::new(&self.consent, registry).map(Arc::new)
    }
}

/// Takes the `[testkit]` table out of the configuration `text`, with the
/// fixture its rows describe.
///
/// A text with no `[testkit]` table, or one that is no TOML, comes back as it
/// is with no fixture, so a test of a refused configuration reads its own
/// error.
///
/// # Panics
///
/// Never: a table read from TOML text always writes back as TOML.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "a toml::Table parsed from text always serialises back to text"
)]
pub fn take(text: &str) -> (String, Option<Fixture>) {
    let Ok(mut table) = text.parse::<toml::Table>() else {
        return (text.to_owned(), None);
    };
    let Some(rows) = table.remove(TABLE) else {
        return (text.to_owned(), None);
    };
    let Ok(rows) = rows.try_into::<Rows>() else {
        return (text.to_owned(), None);
    };
    let fixture = Fixture {
        crossref: rows.crossref,
        consent: rows.consent_denied,
    };
    let text = toml::to_string(&table).expect("a parsed table should write back as TOML");
    (text, Some(fixture))
}

/// One row of the fixture.
struct Row {
    namespace: IdentifierNamespace,
    value: SecretString,
    member: NodeId,
    ehr_id: EhrId,
    old: bool,
}

/// The [`Resolver`] and the [`Localizer`] over the fixed cross-reference.
pub struct StaticResolver {
    rows: Vec<Row>,
}

impl StaticResolver {
    /// The resolver over `entries`, each naming a member of `registry`.
    fn new(entries: &[EntryDoc], registry: &RegistrySnapshot) -> Result<Self, String> {
        let mut rows: Vec<Row> = Vec::with_capacity(entries.len());
        for entry in entries {
            if entry.value.is_empty() {
                return Err(format!(
                    "a cross-reference row in namespace {} has an empty value",
                    entry.namespace
                ));
            }
            if registry.node(&entry.member).is_none() {
                return Err(format!(
                    "a cross-reference row names member {}, which is not in the registry",
                    entry.member
                ));
            }
            if rows.iter().any(|row| {
                row.namespace == entry.namespace
                    && row.member == entry.member
                    && row.ehr_id == entry.ehr_id
                    && row.value.expose_secret() == entry.value
            }) {
                return Err(format!(
                    "two cross-reference rows map one identifier in namespace {} at member {} to one ehr_id",
                    entry.namespace, entry.member
                ));
            }
            rows.push(Row {
                namespace: entry.namespace.clone(),
                value: entry.value.clone().into(),
                member: entry.member.clone(),
                ehr_id: entry.ehr_id.clone(),
                old: entry.old,
            });
        }
        Ok(Self { rows })
    }

    fn lookup(&self, patient: &PatientRef, member: &NodeId) -> Option<Records> {
        self.rows
            .iter()
            .filter(|row| {
                row.member == *member
                    && row.namespace == *patient.namespace()
                    && row.value.expose_secret() == patient.withheld().expose_secret()
            })
            .fold(None, |held, row| {
                let stated = if row.old {
                    Stated::Former
                } else {
                    Stated::Current
                };
                Some(Records::adding(held, row.ehr_id.clone(), stated))
            })
    }
}

impl fmt::Debug for StaticResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaticResolver")
            .field("rows", &self.rows.len())
            .finish()
    }
}

#[async_trait]
impl Resolver for StaticResolver {
    async fn resolve(
        &self,
        patient: &PatientRef,
        members: &[NodeId],
        _on_behalf: &OnBehalfOf,
        _deadline: Instant,
    ) -> BTreeMap<NodeId, Resolution> {
        members
            .iter()
            .map(|member| {
                let resolution = match self.lookup(patient, member) {
                    Some(records) => Resolution::Resolved(records),
                    None => Resolution::Unknown,
                };
                (member.clone(), resolution)
            })
            .collect()
    }

    async fn identify(
        &self,
        member: &NodeId,
        ehr_id: &EhrId,
        namespaces: &[IdentifierNamespace],
        _on_behalf: &OnBehalfOf,
        _deadline: Instant,
    ) -> Identification {
        let named: Vec<PatientRef> = self
            .rows
            .iter()
            .filter(|row| {
                row.member == *member
                    && row.ehr_id == *ehr_id
                    && namespaces.contains(&row.namespace)
            })
            // NOTE: no specification governs this: our own design; a row with an empty
            // value is refused when the fixture is built, so no row is skipped here.
            .filter_map(|row| PatientRef::new(row.namespace.clone(), row.value.clone()).ok())
            .collect();
        if named.is_empty() {
            Identification::Unknown
        } else {
            Identification::Named(named)
        }
    }
}

#[async_trait]
impl Localizer for StaticResolver {
    async fn localize(
        &self,
        patient: &PatientRef,
        members: &[NodeId],
        _on_behalf: &OnBehalfOf,
        _deadline: Instant,
    ) -> Localization {
        let candidates: BTreeSet<NodeId> = members
            .iter()
            .filter(|member| self.lookup(patient, member).is_some())
            .cloned()
            .collect();
        if candidates.is_empty() {
            Localization::NoRecords
        } else {
            Localization::Candidates(candidates)
        }
    }
}

/// One patient whose consent denies asking one member.
struct Denial {
    namespace: IdentifierNamespace,
    value: SecretString,
    member: NodeId,
}

/// The [`ConsentPrefilter`] over the fixture's consent rows (N27a).
pub struct StaticConsentPrefilter {
    denials: Vec<Denial>,
}

impl StaticConsentPrefilter {
    /// The pre-filter over `rows`, each naming a member of `registry`.
    fn new(rows: &[ConsentDoc], registry: &RegistrySnapshot) -> Result<Self, String> {
        let mut denials: Vec<Denial> = Vec::with_capacity(rows.len());
        for row in rows {
            if row.value.is_empty() {
                return Err(format!(
                    "a consent row in namespace {} has an empty value",
                    row.namespace
                ));
            }
            if registry.node(&row.member).is_none() {
                return Err(format!(
                    "a consent row names member {}, which is not in the registry",
                    row.member
                ));
            }
            if denials.iter().any(|denial| {
                denial.namespace == row.namespace
                    && denial.member == row.member
                    && denial.value.expose_secret() == row.value
            }) {
                return Err(format!(
                    "two consent rows deny one identifier in namespace {} at member {}",
                    row.namespace, row.member
                ));
            }
            denials.push(Denial {
                namespace: row.namespace.clone(),
                value: row.value.clone().into(),
                member: row.member.clone(),
            });
        }
        Ok(Self { denials })
    }

    fn denies(&self, patient: &PatientRef, member: &NodeId) -> bool {
        self.denials.iter().any(|denial| {
            denial.member == *member
                && denial.namespace == *patient.namespace()
                && denial.value.expose_secret() == patient.withheld().expose_secret()
        })
    }
}

impl fmt::Debug for StaticConsentPrefilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaticConsentPrefilter")
            .field("rows", &self.denials.len())
            .finish()
    }
}

#[async_trait]
impl ConsentPrefilter for StaticConsentPrefilter {
    async fn prefilter(
        &self,
        patient: &PatientRef,
        _requester: Option<&Requester>,
        candidates: &[NodeId],
        _deadline: Instant,
    ) -> ConsentDecision {
        let denied: BTreeSet<NodeId> = candidates
            .iter()
            .filter(|member| self.denies(patient, member))
            .cloned()
            .collect();
        if denied.is_empty() {
            ConsentDecision::NoSignal
        } else {
            ConsentDecision::Denied(denied)
        }
    }

    fn mode(&self) -> &'static str {
        MODE
    }

    fn budget(&self) -> Option<Duration> {
        None
    }
}
