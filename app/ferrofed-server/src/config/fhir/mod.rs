// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `[fhir]` table: the FHIR R4 face of the European exchange format
//! (Regulation (EU) 2025/327 Annex II 2.1).
//!
//! The face sits on a base of its own, `{fhir-base}`, beside `{base}`, so
//! no ITS-REST path changes (Federation Tier §4.1, N28). It names its
//! document's entries under the absolute URL of that base, which it takes
//! from `gateway.public_url`, and writes the document as the operator the
//! table names. Each `[[fhir.mapping]]` is one FHIRconnect context mapping
//! that feeds one patient summary section, compiled when the configuration
//! is read, so a mapping that does not compile, or maps to a profile the
//! section does not take, refuses the start and `config check`. Each
//! `[[fhir.receive]]` names the member that stores the documents of one
//! Art 14(1) category, with the package whose profiles a document of it is
//! checked against and the mapping that turns it into a composition, and
//! `receive_namespaces` the identifier systems its patient is resolved in;
//! a member the registry does not hold refuses the start. Each
//! `[[fhir.serve]]` names the members that serve electronic prescriptions
//! or dispensations, each on its own endpoint; a category no entry names is
//! answered as not served. The section
//! queries the face runs are the gateway's own, compiled into it, so the
//! face does not need `[stored_queries]`. No specification governs the
//! configuration: our own design.

#![cfg_attr(
    feature = "schema",
    expect(
        clippy::disallowed_types,
        reason = "the `schema` feature's schemars derive expands to serde_json::Map"
    )
)]

use ferrohealth_config::units;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use eehrxf::category::Category;
use eehrxf::terminology::Terminology;
use ferrofed_eehrxf::laboratory::Served;
use ferrofed_eehrxf::patient_summary::Section;
use ferrofed_eehrxf::prescriptions::mapped::{MapMode, MapModeError};
use ferrofed_eehrxf::receive::{Receivers, ReceiversError};
use ferrofed_eehrxf::report::ServedError;
use ferrofed_eehrxf::serving::{Serving, ServingError};
use ferrofed_eehrxf::summary::Organisation;
use ferrofed_eehrxf::summary::mappings::{Mappings, MappingsError, Source};
use ferrofed_eehrxf::terminology::BridgeTerminology;
use ferrofed_identity::role::patient::{IdentifierNamespace, PatientRefError};
use ferrohealth_secret::file::read_secret;
use ferrohealth_secret::secret::Secret;
use serde::Deserialize;

pub mod report;
pub mod serve;

use crate::config::Config;
use crate::config::base_path::{BasePath, BasePathError};
use crate::config::fhir::serve::{ServeEntry, ServeMember, ServeMode};
use crate::config::public_url::PublicUrl;
use crate::ids::{IdError, IdKeys};

/// The path segments directly under `{base}` the gateway serves itself,
/// which `{fhir-base}` may not start with when `{base}` is `/`.
const OWN_SEGMENTS: [&str; 4] = ["v1", "health", "operator", ".well-known"];

/// The `[fhir]` table as written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Fhir {
    /// The path the face is served under, `{fhir-base}`.
    pub base: Option<String>,
    /// The organisation that operates the gateway, which authors every
    /// summary beside the gateway itself.
    pub operator: Operator,
    /// The FHIRconnect context mappings, each feeding one section.
    pub mapping: Vec<MappingEntry>,
    /// The identifier systems a received document's patient is resolved
    /// in.
    pub receive_namespaces: Vec<String>,
    /// The categories the face receives documents of, one member each.
    pub receive: Vec<ReceiveEntry>,
    /// The members that serve electronic prescriptions and dispensations,
    /// one entry per category.
    pub serve: Vec<ServeEntry>,
    /// The categories the gateway writes reports of from the members'
    /// compositions, each with the template they are of.
    pub report: Vec<report::ReportEntry>,
    /// The template the vaccination history is written from, or none when
    /// the face writes none (`[fhir.vaccination]`).
    pub vaccination: Option<report::VaccinationEntry>,
    /// How long the URL of a member's document in the
    /// document list stays valid.
    pub document_url_lifetime: units::Duration,
    /// The secret the face derives its stable logical ids from, 32 bytes
    /// in base64url.
    pub id_key: Option<Secret>,
    /// The file `id_key` is read from.
    pub id_key_file: Option<PathBuf>,
    /// How long the store keeps the identifier a patient id stands for
    /// after the last answer that named it.
    pub id_lifetime: units::Duration,
}

impl Default for Fhir {
    fn default() -> Self {
        Self {
            base: None,
            operator: Operator::default(),
            mapping: Vec::new(),
            receive_namespaces: Vec::new(),
            receive: Vec::new(),
            serve: Vec::new(),
            report: Vec::new(),
            vaccination: None,
            document_url_lifetime: units::Duration::from_mins(5),
            id_key: None,
            id_key_file: None,
            id_lifetime: units::Duration::from_hours(24),
        }
    }
}

/// One `[[fhir.receive]]` entry: the member that stores the documents of
/// one Art 14(1) category, and how a document of it is checked and mapped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct ReceiveEntry {
    /// The category, by its HL7 Europe priority category code, such as
    /// `Patient-Summaries`.
    pub category: String,
    /// The node id of the member that stores the category's documents.
    pub member: String,
    /// The HL7 Europe package, a `.tgz`, whose profiles a document of the
    /// category is checked against.
    pub package: PathBuf,
    /// Every package of `package`'s dependency closure, each a `.tgz` or an
    /// unpacked directory, with any package of the value sets its profiles
    /// bind: the validator refuses a set that lacks one a manifest names.
    pub dependencies: Vec<PathBuf>,
    /// The operational template the composition is of: an OPT 1.4 `.opt`,
    /// or an ADL 2 template beside `archetypes`.
    pub template: PathBuf,
    /// The archetypes an ADL 2 `template` specialises or fills a slot with,
    /// each an ADL file.
    pub archetypes: Vec<PathBuf>,
    /// The model and context mapping files.
    pub files: Vec<PathBuf>,
    /// The `metadata.name` of the context mapping.
    pub context: String,
    /// The language each composition is written in, an ISO 639-1 code.
    pub language: String,
    /// The territory each composition is written in, an ISO 3166-1 code.
    pub territory: String,
}

/// The `[fhir.operator]` table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Operator {
    /// Its display name.
    pub name: Option<String>,
    /// The system of its identifier, with `identifier_value`.
    pub identifier_system: Option<String>,
    /// The value of its identifier, with `identifier_system`.
    pub identifier_value: Option<String>,
}

/// One `[[fhir.mapping]]` entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct MappingEntry {
    /// The section it feeds, by the slug of its section query, such as
    /// `allergies-and-intolerances`.
    pub section: String,
    /// The operational template it compiles against: an OPT 1.4 `.opt`, or an
    /// ADL 2 template beside `archetypes`.
    pub template: PathBuf,
    /// The archetypes an ADL 2 `template` specialises, each an ADL file.
    pub archetypes: Vec<PathBuf>,
    /// The model and context mapping files.
    pub files: Vec<PathBuf>,
    /// The `metadata.name` of the context mapping.
    pub context: String,
}

/// The face, resolved: its base, the operator and the compiled mappings.
#[derive(Debug, Clone)]
pub struct FhirSettings {
    /// `{fhir-base}`.
    pub base: BasePath,
    /// The absolute URL of `{fhir-base}`, the base of every `fullUrl`.
    pub absolute: String,
    /// The operator.
    pub operator: Organisation,
    /// The compiled mappings.
    pub mappings: Arc<Mappings>,
    /// The categories received, each with its member, profiles and mapping.
    pub receivers: Arc<Receivers>,
    /// The identifier systems a received document's patient is resolved in.
    pub receive_namespaces: Vec<IdentifierNamespace>,
    /// The members that serve electronic prescriptions and dispensations.
    pub serving: Arc<Serving>,
    /// The laboratory mapping the document list writes a member's laboratory
    /// composition with, compiled against the template of the
    /// `Laboratory-Reports` `[[fhir.receive]]` entry, or none when no entry
    /// receives laboratory reports.
    pub laboratory: Option<Arc<Served>>,
    /// The discharge mapping the document list writes a member's discharge
    /// composition with, compiled against the template of the
    /// `Discharge-Reports` `[[fhir.report]]` entry, or none when there is
    /// none.
    pub discharge: Option<Arc<ferrofed_eehrxf::discharge::Served>>,
    /// The imaging mapping the document list writes a member's imaging
    /// composition with, compiled against the template of the
    /// `Medical-Imaging` `[[fhir.report]]` entry, or none when there is none.
    pub imaging: Option<Arc<ferrofed_eehrxf::imaging::Served>>,
    /// The vaccination mapping the document list writes a member's
    /// immunisation list with, compiled against the template of
    /// `[fhir.vaccination]`, or none when there is none.
    pub vaccination: Option<Arc<ferrofed_eehrxf::vaccination::Served>>,
    /// The members that serve prescriptions in the map mode, each by its node
    /// id with its mapping.
    pub mapped: Arc<BTreeMap<String, MapMode>>,
    /// The code systems each member that receives dispensations records, by
    /// its node id, which a dispensation it owns is translated into.
    pub translating: Arc<BTreeMap<String, Vec<String>>>,
    /// How long the URL of a member's document in the document list stays
    /// valid.
    pub document_url_lifetime: std::time::Duration,
    /// The keys of the face's stable logical ids (`fhir.id_key`).
    pub ids: Arc<IdKeys>,
    /// How long the store keeps the identifier a patient id stands for.
    pub id_lifetime: std::time::Duration,
    /// The terminology server the receive path and the patient summary
    /// ask, or none (`[eehrxf.terminology]`).
    pub terminology: Terminology,
    /// The same terminology server, as the client FerroBRIDGE's validator
    /// asks the bindings of a received document it cannot decide, or none.
    pub validating: Option<BridgeTerminology>,
    /// The codings each summary and report gains through the terminology
    /// server, as `[eehrxf.terminology] transcode` names them.
    pub transcode: crate::config::eehrxf::Transcode,
    /// The language of the designations each MyHealth@EU coding a summary
    /// or a report gains, as `[eehrxf.terminology] designations` names it.
    pub designations: Option<String>,
    /// The `[eehrxf.terminology]` table as written, which a reload
    /// compares.
    pub terminology_written: Option<crate::config::eehrxf::TerminologyServer>,
    /// The table as written, which a reload compares.
    pub written: Fhir,
}

/// The `[fhir]` face a running process holds, which a reload's resolve keeps
/// ([`Config::keeping`]). Two are equal when they are the same face.
#[derive(Debug, Clone)]
pub struct RunningFace(pub Arc<FhirSettings>);

impl PartialEq for RunningFace {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Config {
    /// Returns this configuration with `running`, the face the process
    /// runs, which [`Config::resolve`] then keeps in place of compiling
    /// `[fhir]` while `[fhir]` and `[eehrxf.terminology]` are as `running`
    /// was resolved from.
    #[must_use]
    pub fn keeping(mut self, running: Option<RunningFace>) -> Self {
        self.running_fhir = running;
        self
    }

    /// The face the process runs, when `[fhir]` and `[eehrxf.terminology]`
    /// are as it was resolved from.
    pub(crate) fn kept_fhir(&self) -> Option<&FhirSettings> {
        self.running_fhir
            .as_ref()
            .map(|running| running.0.as_ref())
            .filter(|running| {
                self.fhir.as_ref() == Some(&running.written)
                    && self.eehrxf.terminology == running.terminology_written
            })
    }
}

impl FhirSettings {
    /// Returns the notes `config check` prints about the face: each Art
    /// 14(1) category received, with its member, then the categories this
    /// build carries that no member receives, then each category served
    /// resource by resource, with its members, and those no member serves.
    ///
    /// The categories are those the capability statement names, read from
    /// the same [`Receivers`] and [`Serving`].
    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        let mut notes: Vec<String> = self
            .receivers
            .members()
            .map(|(category, member)| {
                format!(
                    "[[fhir.receive]] {}: the FHIR face receives documents of this Art 14(1) category and writes them to the member {member}",
                    category.code()
                )
            })
            .collect();
        let unreceived: Vec<&str> = self.receivers.unreceived().map(Category::code).collect();
        if !unreceived.is_empty() {
            let which = if unreceived.len() == 1 {
                "this Art 14(1) category"
            } else {
                "any of these Art 14(1) categories"
            };
            notes.push(format!(
                "[[fhir.receive]] names no receiving member for {}: the FHIR face refuses a document of {which}",
                unreceived.join(", ")
            ));
        }
        notes.extend(self.serving_notes());
        notes
    }

    /// Returns the notes `config check` prints about the categories served
    /// resource by resource: each served category with its members, then the
    /// categories no member serves, which the face answers as not served.
    fn serving_notes(&self) -> Vec<String> {
        let mut notes: Vec<String> = self
            .serving
            .members()
            .map(|(category, members)| {
                let members: Vec<&str> = members.iter().map(String::as_str).collect();
                format!(
                    "[[fhir.serve]] {}: the FHIR face serves this Art 14(1) category from the members {}, each on its own endpoint",
                    category.code(),
                    members.join(", ")
                )
            })
            .collect();
        let unserved: Vec<&str> = self.serving.unserved().map(Category::code).collect();
        if !unserved.is_empty() {
            let which = if unserved.len() == 1 {
                "this Art 14(1) category"
            } else {
                "each of these Art 14(1) categories"
            };
            notes.push(format!(
                "[[fhir.serve]] names no member for {}: the FHIR face answers {which} as not served",
                unserved.join(", ")
            ));
        }
        notes
    }
}

/// Why the `[fhir]` table is refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FhirError {
    /// A required key is not set.
    #[error("[fhir] is set and {key} is not")]
    Missing {
        /// The key.
        key: &'static str,
    },
    /// `fhir.base` is no path.
    #[error("fhir.base is no path")]
    Base(#[source] BasePathError),
    /// `fhir.base` is `/`, or lies on a path of the ITS-REST face.
    #[error(
        "fhir.base {base} is {{base}} or lies on a path the gateway serves under it; give the face a base of its own"
    )]
    Overlaps {
        /// The base as written.
        base: String,
    },
    /// `gateway.public_url` does not take `fhir.base` as a path.
    #[error("gateway.public_url does not take fhir.base as a path")]
    Absolute(#[source] url::ParseError),
    /// The gateway federates nothing, so the face would serve nothing.
    #[error("[fhir] serves the patient summary from the members, and no [registry] is set")]
    NoRegistry,
    /// No demographics binding is set, so no summary could name its patient.
    #[error(
        "[fhir] writes the patient summary header from the demographics binding, and no [pdqm] is set"
    )]
    NoDemographics,
    /// One of the operator's identifier keys is set without the other.
    #[error("fhir.operator.identifier_system and fhir.operator.identifier_value are set together")]
    HalfIdentifier,
    /// A mapping names no section the face fills.
    #[error("fhir.mapping[{position}].section names no section of the patient summary")]
    Section {
        /// The position of the entry.
        position: usize,
    },
    /// A mapping's template cannot be read.
    #[error("fhir.mapping[{position}].template {} cannot be read", path.display())]
    Template {
        /// The position of the entry.
        position: usize,
        /// The path.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// A mapping does not compile, or maps to a profile its section does
    /// not take.
    #[error("a [[fhir.mapping]] is refused")]
    Mapping(#[from] MappingsError),
    /// A receive entry's template or one of its archetypes cannot be read.
    #[error("fhir.receive[{position}] cannot read its template or archetype {}", path.display())]
    ReceiveTemplate {
        /// The position of the entry.
        position: usize,
        /// The path.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// A receive entry names no language or no territory.
    #[error("fhir.receive[{position}] names no {key}")]
    ReceiveDefault {
        /// The position of the entry.
        position: usize,
        /// The key.
        key: &'static str,
    },
    /// A received namespace is empty.
    #[error("fhir.receive_namespaces holds an empty namespace")]
    ReceiveNamespace(#[source] PatientRefError),
    /// A received category cannot be checked or mapped.
    #[error("a [[fhir.receive]] is refused")]
    Receivers(#[from] ReceiversError),
    /// The shipped laboratory mapping does not compile against the template of
    /// the `Laboratory-Reports` `[[fhir.receive]]` entry.
    #[error("the laboratory mapping the document list writes reports with is refused")]
    Laboratory {
        /// Why.
        #[source]
        source: Box<ServedError>,
    },
    /// The shipped discharge mapping does not compile against the template of
    /// the `Discharge-Reports` `[[fhir.report]]` entry.
    #[error("the discharge mapping the document list writes reports with is refused")]
    Discharge {
        /// Why.
        #[source]
        source: Box<ServedError>,
    },
    /// The shipped imaging mapping does not compile against the template of
    /// the `Medical-Imaging` `[[fhir.report]]` entry.
    #[error("the imaging mapping the document list writes reports with is refused")]
    Imaging {
        /// Why.
        #[source]
        source: Box<ServedError>,
    },
    /// A file `[fhir.vaccination]` names cannot be read.
    #[error("fhir.vaccination {} cannot be read", path.display())]
    VaccinationFile {
        /// The path.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// The shipped vaccination mapping does not compile against the
    /// template of `[fhir.vaccination]`.
    #[error("the vaccination mapping the document list writes histories with is refused")]
    Vaccination {
        /// Why.
        #[source]
        source: Box<ServedError>,
    },
    /// A `[[fhir.report]]` entry is refused.
    #[error("a [[fhir.report]] is refused")]
    Report(#[from] report::ReportError),
    /// A served category cannot be declared as written.
    #[error("a [[fhir.serve]] is refused")]
    Serving(#[from] ServingError),
    /// A member is in the map mode for a category other than prescriptions.
    #[error(
        "fhir.serve[{position}] names {member} in the map mode; a member is mapped for Electronic-Prescriptions alone"
    )]
    MapCategory {
        /// The position of the entry.
        position: usize,
        /// The member.
        member: String,
    },
    /// A map-mode member names no template, or a native one names one.
    #[error(
        "fhir.serve[{position}] {member}: a member in the map mode names its template, and a native one names none"
    )]
    MapTemplate {
        /// The position of the entry.
        position: usize,
        /// The member.
        member: String,
    },
    /// A map-mode member's template or one of its archetypes cannot be read.
    #[error("fhir.serve[{position}] {member}: {} cannot be read", path.display())]
    MapFile {
        /// The position of the entry.
        position: usize,
        /// The member.
        member: String,
        /// The path.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// A map-mode member receives dispensations and names no language and
    /// territory to write their compositions in.
    #[error(
        "fhir.serve[{position}] {member}: a member in the map mode that receives dispensations names its language and territory"
    )]
    MapUndefaulted {
        /// The position of the entry.
        position: usize,
        /// The member.
        member: String,
    },
    /// A member names the code systems it records on an entry other than
    /// `Electronic-Dispensations`.
    #[error(
        "fhir.serve[{position}] {member}: code systems are named on an Electronic-Dispensations entry"
    )]
    SystemsCategory {
        /// The position of the entry.
        position: usize,
        /// The member.
        member: String,
    },
    /// A map-mode member names a language or a territory without the other.
    #[error("fhir.serve[{position}] {member}: language and territory are set together")]
    MapDefaults {
        /// The position of the entry.
        position: usize,
        /// The member.
        member: String,
    },
    /// The MPD project does not compile against a map-mode member's template.
    #[error("fhir.serve[{position}] {member}: the map mode is refused")]
    Mapped {
        /// The position of the entry.
        position: usize,
        /// The member.
        member: String,
        /// Why.
        #[source]
        source: Box<MapModeError>,
    },
    /// `fhir.document_url_lifetime` is under one second.
    #[error("fhir.document_url_lifetime is at least one second")]
    DocumentUrlLifetime,
    /// `fhir.id_lifetime` is under one second.
    #[error("fhir.id_lifetime is at least one second")]
    IdLifetime,
    /// `fhir.id_key` or its file cannot be read.
    #[error(transparent)]
    IdKeySecret(#[from] ferrohealth_secret::file::SecretError),
    /// `fhir.id_key` is not 32 bytes of base64url.
    #[error("fhir.id_key is refused")]
    IdKey(#[source] IdError),
    /// A route a binding serves lies on the face's base, or the base on it.
    #[error("fhir.base and {key} name overlapping routes; give each a path of its own")]
    Clash {
        /// The key of the binding's route, such as `pmir.path`.
        key: &'static str,
    },
}

impl Config {
    /// Resolves `[fhir]`, when it is set, for the gateway served under
    /// `server_base` at `public`.
    ///
    /// # Errors
    ///
    /// The [`FhirError`] of [`Fhir::resolve`].
    pub(crate) fn resolve_fhir(
        &self,
        server_base: &BasePath,
        public: Option<&PublicUrl>,
    ) -> Result<Option<FhirSettings>, FhirError> {
        #[cfg(feature = "binding-ihe")]
        let demographics = self.pdqm.is_some();
        #[cfg(not(feature = "binding-ihe"))]
        let demographics = false;
        self.fhir
            .as_ref()
            .map(|fhir| {
                fhir.resolve(
                    server_base,
                    public,
                    (self.registry.configured(), demographics),
                )
            })
            .transpose()
    }
}

impl Fhir {
    /// Resolves the table, the gateway served under `server_base` at
    /// `public`, federating when `federates`, and with a demographics
    /// binding to fill the summary header from when `demographics`.
    ///
    /// # Errors
    ///
    /// The [`FhirError`] that names the fault.
    pub fn resolve(
        &self,
        server_base: &BasePath,
        public: Option<&PublicUrl>,
        (federates, demographics): (bool, bool),
    ) -> Result<FhirSettings, FhirError> {
        let written = self
            .base
            .as_deref()
            .ok_or(FhirError::Missing { key: "fhir.base" })?;
        let base = written.parse::<BasePath>().map_err(FhirError::Base)?;
        if overlaps(&base, server_base) {
            return Err(FhirError::Overlaps {
                base: written.to_owned(),
            });
        }
        let public = public.ok_or(FhirError::Missing {
            key: "gateway.public_url",
        })?;
        let absolute = url::Url::parse(public.as_str())
            .and_then(|url| url.join(base.as_str()))
            .map_err(FhirError::Absolute)?;
        if !federates {
            return Err(FhirError::NoRegistry);
        }
        let name = self.operator.name.clone().ok_or(FhirError::Missing {
            key: "fhir.operator.name",
        })?;
        let identifiers = match (
            &self.operator.identifier_system,
            &self.operator.identifier_value,
        ) {
            (Some(system), Some(value)) => vec![(system.clone(), value.clone())],
            (None, None) => Vec::new(),
            _ => return Err(FhirError::HalfIdentifier),
        };
        if self.mapping.is_empty() {
            return Err(FhirError::Missing {
                key: "fhir.mapping",
            });
        }
        let mut sources = Vec::with_capacity(self.mapping.len());
        for (position, entry) in self.mapping.iter().enumerate() {
            let section =
                Section::from_slug(&entry.section).ok_or(FhirError::Section { position })?;
            let opt =
                std::fs::read_to_string(&entry.template).map_err(|source| FhirError::Template {
                    position,
                    path: entry.template.clone(),
                    source,
                })?;
            let archetypes = archetypes(&entry.archetypes, |path| {
                std::fs::read_to_string(path).map_err(|source| FhirError::Template {
                    position,
                    path: path.clone(),
                    source,
                })
            })?;
            sources.push(Source {
                section,
                opt,
                archetypes,
                files: entry.files.clone(),
                context: entry.context.clone(),
            });
        }
        let mappings = Arc::new(Mappings::compile(&sources)?);
        // NOTE: HL7 Europe EPS 1.0.0-ballot `patient-eu-eps` ips-pat-1 requires a name, and
        // the members federate none (Federation Tier §2.3, N32), so the binding gives it.
        if !demographics {
            return Err(FhirError::NoDemographics);
        }
        if self.document_url_lifetime.as_secs() == 0 {
            return Err(FhirError::DocumentUrlLifetime);
        }
        let ids = self.ids()?;
        Ok(FhirSettings {
            base,
            absolute: absolute.as_str().trim_end_matches('/').to_owned(),
            operator: Organisation {
                id: String::from("operator"),
                name: Some(name),
                identifiers,
            },
            mappings,
            receivers: Arc::new(self.receivers()?),
            receive_namespaces: self.namespaces()?,
            serving: Arc::new(self.serving()?),
            mapped: Arc::new(self.mapped()?),
            translating: Arc::new(self.translating()?),
            laboratory: self.laboratory()?.map(Arc::new),
            discharge: self.discharge()?.map(Arc::new),
            imaging: self.imaging()?.map(Arc::new),
            vaccination: self.vaccination()?.map(Arc::new),
            document_url_lifetime: std::time::Duration::from_secs(
                self.document_url_lifetime.as_secs(),
            ),
            ids: Arc::new(ids),
            id_lifetime: std::time::Duration::from_secs(self.id_lifetime.as_secs()),
            terminology: Terminology::none(),
            validating: None,
            transcode: crate::config::eehrxf::Transcode::None,
            designations: None,
            terminology_written: None,
            written: self.clone(),
        })
    }

    /// Derives the keys of the face's stable ids from `fhir.id_key`, and
    /// checks the window their record is kept.
    ///
    /// # Errors
    ///
    /// [`FhirError::Missing`] when no key is given, the secret errors of
    /// its file, [`FhirError::IdKey`] when it is not 32 bytes of base64url,
    /// and [`FhirError::IdLifetime`] for a window under one second.
    fn ids(&self) -> Result<IdKeys, FhirError> {
        if self.id_lifetime.as_secs() == 0 {
            return Err(FhirError::IdLifetime);
        }
        let key = read_secret(
            "fhir.id_key",
            self.id_key.clone(),
            self.id_key_file.as_deref(),
        )?
        .ok_or(FhirError::Missing { key: "fhir.id_key" })?;
        IdKeys::from_base64url(key.expose()).map_err(FhirError::IdKey)
    }

    /// Compiles the `[[fhir.receive]]` entries.
    ///
    /// # Errors
    ///
    /// The [`FhirError`] of the first entry that is refused.
    fn receivers(&self) -> Result<Receivers, FhirError> {
        let mut sources = Vec::with_capacity(self.receive.len());
        for (position, entry) in self.receive.iter().enumerate() {
            let read = |path: &PathBuf| {
                std::fs::read_to_string(path).map_err(|source| FhirError::ReceiveTemplate {
                    position,
                    path: path.clone(),
                    source,
                })
            };
            let opt = read(&entry.template)?;
            let archetypes = archetypes(&entry.archetypes, read)?;
            for (key, value) in [
                ("language", &entry.language),
                ("territory", &entry.territory),
            ] {
                if value.is_empty() {
                    return Err(FhirError::ReceiveDefault { position, key });
                }
            }
            sources.push(ferrofed_eehrxf::receive::Source {
                category: entry.category.clone(),
                member: entry.member.clone(),
                package: entry.package.clone(),
                dependencies: entry.dependencies.clone(),
                opt,
                archetypes,
                files: entry.files.clone(),
                context: entry.context.clone(),
                language: entry.language.clone(),
                territory: entry.territory.clone(),
            });
        }
        Ok(Receivers::compile(&sources)?)
    }

    /// The identifier systems a received document's patient is resolved in,
    /// which a face that receives any category or serves dispensations
    /// names.
    ///
    /// # Errors
    ///
    /// [`FhirError::Missing`] when a category is received, or dispensations
    /// are served or a member is in the map mode, and no system is named, and
    /// [`FhirError::ReceiveNamespace`] for an empty one.
    fn namespaces(&self) -> Result<Vec<IdentifierNamespace>, FhirError> {
        // NOTE: no specification governs this: our own design; a dispensation's patient is
        // resolved as a received document's is, and a mapped prescription's named in them.
        let dispensing = self.serve.iter().any(|serve| {
            serve.category == Category::Dispensation.code()
                || serve.members.iter().any(|member| {
                    matches!(member, ServeMember::Declared(declared) if declared.mode == ServeMode::Map)
                })
        });
        if (!self.receive.is_empty() || dispensing) && self.receive_namespaces.is_empty() {
            return Err(FhirError::Missing {
                key: "fhir.receive_namespaces",
            });
        }
        self.receive_namespaces
            .iter()
            .map(|namespace| {
                IdentifierNamespace::new(namespace.clone()).map_err(FhirError::ReceiveNamespace)
            })
            .collect()
    }
}

/// Refuses `route`, the absolute path a binding serves under the key `key`,
/// when it is `fhir`'s base, lies under it, or holds it, ASCII case ignored,
/// so the face and the binding never share a path.
///
/// # Errors
///
/// [`FhirError::Clash`] naming `key`.
pub fn apart(fhir: &FhirSettings, route: &str, key: &'static str) -> Result<(), FhirError> {
    let base = fhir.base.as_str().to_ascii_lowercase();
    let route = route.to_ascii_lowercase();
    let holds = |outer: &str, inner: &str| {
        inner == outer
            || inner
                .strip_prefix(outer)
                .is_some_and(|rest| rest.starts_with('/'))
    };
    if holds(&base, &route) || holds(&route, &base) {
        return Err(FhirError::Clash { key });
    }
    Ok(())
}

/// Whether `base` is the ITS-REST face's `server_base`, lies under it, or,
/// under the root, starts with a segment the gateway serves itself.
fn overlaps(base: &BasePath, server_base: &BasePath) -> bool {
    if base.is_root() || base == server_base {
        return true;
    }
    if server_base.is_root() {
        let first = base
            .as_str()
            .trim_start_matches('/')
            .split('/')
            .next()
            .unwrap_or_default();
        return OWN_SEGMENTS.contains(&first);
    }
    base.as_str()
        .strip_prefix(server_base.as_str())
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Reads each of `paths` with `read`, as its file name and its text, the
/// archetypes an ADL 2 template is built with.
///
/// # Errors
///
/// The first error `read` returns.
fn archetypes<E>(
    paths: &[PathBuf],
    read: impl Fn(&PathBuf) -> Result<String, E>,
) -> Result<Vec<(String, String)>, E> {
    paths
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            Ok((name, read(path)?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::overlaps;
    use crate::config::base_path::BasePath;

    fn path(text: &str) -> BasePath {
        text.parse().unwrap()
    }

    #[test]
    fn the_face_never_shares_a_path_with_the_its_rest_face() {
        for (fhir, base) in [
            ("/", "/"),
            ("/v1", "/"),
            ("/v1/fhir", "/"),
            ("/health", "/"),
            ("/operator", "/"),
            ("/.well-known", "/"),
            ("/ehr", "/ehr"),
            ("/ehr/fhir", "/ehr"),
        ] {
            assert!(overlaps(&path(fhir), &path(base)), "{fhir} under {base}");
        }
        for (fhir, base) in [
            ("/fhir", "/"),
            ("/fhir", "/ehr"),
            ("/ehrx", "/ehr"),
            ("/eu/fhir", "/rest/openehr"),
        ] {
            assert!(!overlaps(&path(fhir), &path(base)), "{fhir} beside {base}");
        }
    }
}
