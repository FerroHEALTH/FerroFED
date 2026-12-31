// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The patient summary document a federation assembles from what its members
//! answered to the section queries.
//!
//! Each [`Section`] query selects whole compositions from every member that
//! holds the patient ([`crate::patient_summary`]). [`assemble`] maps each
//! composition a section selected through every mapping the deployment
//! supplies for that section and the composition's template
//! ([`mappings`]), and writes the HL7 Europe Patient Summary document
//! ([`eehrxf::document`]) with these rules:
//!
//! - the composition is authored by the gateway's `Device`, which states that
//!   the summary is generated automatically (eHN PS A.1.4.3), and by the
//!   operator's `Organization` (A.1.5); no attester is named;
//! - each section is authored by the `Organization` of every member whose
//!   data it holds, and every mapped run carries one `Provenance` naming the
//!   source composition and that member;
//! - the `OperationOutcome` a lossy run returns is counted in that run's
//!   transformation report and never becomes an entry of the document;
//! - a term mapping a run wrote as no coding, because its `match` states a
//!   broader, a narrower or an unknown relation, is written into the
//!   section's narrative, naming the member it came from (eHN PS Art 10(3),
//!   [`eehrxf::terminology::withheld`]);
//! - with a terminology server configured, each code of a mapped resource
//!   in no preferred system gains every `equivalent` or `equal`
//!   translation into a preferred system after the original coding, and a
//!   server that refuses or does not answer fails the document
//!   ([`eehrxf::terminology::translation`]); with none, the code is
//!   transferred as recorded (eHN PS Art 10(7));
//! - a composition a context maps whole, the root context of `eehrxf`'s EPS
//!   project, is run once however many sections selected it, and each
//!   section takes the entries of its own slot
//!   ([`eehrxf::document::Document::with_mapped_section`]), each held to the
//!   profiles the crosswalk admits for the section, so a medication action
//!   under the medication summary section is a medication summary entry and
//!   one under the immunisations section an immunisation (hazard I-03 of the
//!   clinical safety risk file);
//! - a composition that holds a context's start archetype more than once,
//!   two medicines in two entries of one archetype, is mapped once per
//!   entry by the engine, and each entry is listed on its own, each placed
//!   by its context's condition (hazard I-03 of the clinical safety risk
//!   file);
//! - a member's data are listed as mapped, beside every other member's,
//!   never merged with them, and two members' medication entries that name
//!   the same medicine, strength and route are marked in the section's
//!   narrative as a probable duplicate, naming both members ([`duplicates`],
//!   hazard I-02 of the clinical safety risk file);
//! - each section's narrative is generated and says that it is not
//!   exhaustive, names every member that gave no answer, and counts every
//!   composition no mapping covers, by member and template, which is
//!   reported and never dropped;
//! - a member that serves its own patient summary is left out, and each
//!   section names it as one that does, or as one that gave no answer when
//!   its own endpoint did not answer;
//! - a section with no entry carries its `emptyReason` as a code of HL7
//!   Data Absent Reason, the binding the draft `EEHRxF` implementing act's
//!   Annex IV gives every patient summary section: `unknown` ("the value is
//!   expected to exist but is not known") when every member answered, none
//!   holds content for it and none serves its own summary; `error` ("some
//!   system or workflow process error means that the information is not
//!   available") when a member gave no answer; and `unsupported` ("the
//!   source system was not capable of supporting this element") when a
//!   composition no mapping covers or a member's own summary holds it
//!   (FHIR R4 `CodeSystem` `data-absent-reason`);
//! - the medical alert and the functional status, which no openEHR content
//!   is named to feed ([`crate::patient_summary::UNSELECTED`]), are written
//!   in every summary as `unsupported`, with a narrative saying the gateway
//!   does not supply them, so no reader takes their absence for "none"
//!   (hazard I-03 of the clinical safety risk file).
//!
//! No specification governs how a federation authors a summary: these are
//! our own design, against the eHealth Network guideline's header elements
//! and the EPS composition's author, section and empty-reason elements.

pub mod document;
pub mod duplicates;
pub mod error;
pub mod mappings;
pub(crate) mod narrative;
pub mod once;
pub mod resources;

use std::collections::{BTreeMap, BTreeSet};

use eehrxf::category::Category;
use eehrxf::document::form::Slot;
use eehrxf::document::section::DataAbsentReason;
use eehrxf::document::{Document, LOINC};
use eehrxf::mapping::{Mapping, MappingError};
use eehrxf::terminology::Terminology;
use eehrxf::terminology::ehn;
use eehrxf::terminology::translation::{Binding, Translator, Unbound};
use eehrxf::terminology::withheld::Withheld;
use eehrxf::transformation::{Direction, Pin, Report, Tally};
use ferrofed_identity::role::header::PatientHeader;
use fhir_types::codec::{Json, Value};
use fhir_types::r4::bundle::Bundle;
use fhir_types::r4::resource::Resource;
use fhirconnect::engine::context::CallContext;
use fhirconnect::engine::traverse::error::EngineError;
use fhirconnect::operations::error::OperationError;
use fhirconnect::operations::run::Settings;

use crate::patient_summary::{Reason, Section, UNSELECTED};
use crate::summary::error::AssemblyError;
use crate::summary::mappings::{Feed, Mappings, Writes, admitted, slot_of};
use crate::summary::narrative::{authors_shown, covered_elsewhere, narrative, several, unread};
use crate::summary::once::ListedOnce;
use crate::summary::resources::{device, organization, patient, reference};
use crate::transformation::preferred;

/// The Data Absent Reason of a section with no entry: `error` when a member
/// gave no answer, `unsupported` when unmapped content or a member's own
/// summary may hold it, `unknown` otherwise.
// NOTE: FHIR R4 CodeSystem `data-absent-reason` defines each code; which one a
// federation writes is our own design, a silent member taking precedence.
fn absent_because(silent: bool, unread: bool) -> DataAbsentReason {
    if silent {
        DataAbsentReason::Error
    } else if unread {
        DataAbsentReason::Unsupported
    } else {
        DataAbsentReason::Unknown
    }
}

/// The extension that says why a required element has no value (FHIR R4
/// `data-absent-reason`).
pub const DATA_ABSENT_REASON: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

/// The statement every section's narrative carries.
pub const NOT_EXHAUSTIVE: &str = "This section is not exhaustive: it holds what the members that answered record, mapped to the European exchange format.";

/// The statement the narrative of a section the gateway does not supply
/// carries.
pub const NOT_SUPPLIED: &str = "The gateway does not supply this section: no openEHR content is named to feed it, so the section says nothing about whether the patient has any. Ask the care providers who treat the patient.";

/// An organisation as the registry names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organisation {
    /// The registry's organisation id.
    pub id: String,
    /// Its display name, when the registry gives one.
    pub name: Option<String>,
    /// Its identifiers, each a system and a value.
    pub identifiers: Vec<(String, String)>,
}

impl Organisation {
    /// Returns the name a narrative shows: the display name, or the id.
    pub(crate) fn shown(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }
}

/// One member endpoint the section queries were sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The endpoint id.
    pub endpoint: String,
    /// The organisation that holds the member's data.
    pub organisation: Organisation,
    /// How many records of the patient the member was asked for.
    pub records: usize,
    /// How many of them are former ones, no longer in use there.
    pub former: usize,
}

/// One composition a member answered a section query with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// Its `OBJECT_VERSION_ID`.
    pub uid: String,
    /// Its template id.
    pub template: String,
    /// The composition, as canonical JSON.
    pub composition: String,
    /// The attestations of its version, as canonical JSON, for a query that
    /// selects them ([`crate::section_query::attested`]); none otherwise.
    pub attestations: Option<String>,
}

/// What one origin answered to one section query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// It answered, with these compositions.
    Answered(Vec<Held>),
    /// It gave no answer: the §11.1 status says why.
    Silent {
        /// The `meta.federation` status of the endpoint.
        status: String,
    },
}

/// A member that serves the patient summary itself, at its own endpoint:
/// its data are left out of the gateway's document, which says so in every
/// section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elsewhere {
    /// The member's own endpoint id.
    pub endpoint: String,
    /// The organisation that holds the member's data.
    pub organisation: Organisation,
    /// Whether it was asked for a former record of the patient, no longer in
    /// use there.
    pub former: bool,
    /// What its own endpoint answered.
    pub answer: Covered,
}

/// What a member's own endpoint answered the request for its summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Covered {
    /// Its own document.
    Document,
    /// That it holds no summary of the patient.
    Absent,
    /// Nothing: the §11.1 status says why.
    Silent {
        /// The `meta.federation` status of the endpoint.
        status: String,
    },
}

/// What every origin answered to one section query, by origin index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionAnswers {
    /// The section.
    pub section: Section,
    /// The answer of each origin that was asked, by its index in the
    /// origins.
    pub answers: Vec<(usize, Answer)>,
    /// The compositions two or more origins answered with under one full
    /// version id, each listed once, from the origin kept.
    pub listed_once: Vec<ListedOnce>,
    /// How many rows each origin answered with that name no version id or no
    /// template id, or hold no composition, by its index in the origins.
    pub unread: BTreeMap<usize, usize>,
}

/// Who writes the summary: the gateway and its operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    /// The gateway's product name.
    pub product: String,
    /// The gateway's version.
    pub version: String,
    /// The operator.
    pub operator: Organisation,
}

/// The document one request asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The absolute FHIR base the entries are named under.
    pub base: String,
    /// The document's identifier, a `urn:uuid:` URN.
    pub identifier: String,
    /// The `id` the patient entry takes.
    pub patient_id: String,
    /// When it is written, a FHIR `instant`.
    pub timestamp: String,
    /// The patient's identifier system.
    pub system: String,
    /// The patient's identifier value.
    pub value: String,
    /// What the identity binding holds of the patient for the header.
    pub header: PatientHeader,
}

/// The document, and what assembling it showed.
#[derive(Debug, Clone)]
pub struct Assembled {
    /// The document `Bundle`.
    pub bundle: Bundle,
    /// The compositions some mapping covered, by origin index and uid.
    pub mapped: BTreeSet<(usize, String)>,
    /// The compositions no mapping covered in some section, by origin index
    /// and uid.
    pub unmapped: BTreeSet<(usize, String)>,
    /// What each transformation did: one report per context mapping that
    /// ran, and one per template no mapping covers, in template order.
    pub transformations: Vec<Report>,
    /// Each concept at an element a requested binding names that no
    /// translation brought into the binding's systems, left as recorded.
    pub unbound: Vec<Unbound>,
}

/// Assembles the patient summary `request` asks for from the `sections`
/// the `origins` answered, mapping each composition with `mappings`, as
/// `author` writes it.
///
/// Each code in no preferred system is translated through `terminology`
/// when it names a server, and each concept at an element one of
/// `bindings` names with no coding in its systems is translated into them
/// too ([`Translator::with_bindings`]); a concept no translation reaches is
/// left as recorded and listed in [`Assembled::unbound`]. With `designations`
/// set, each coding a translation adds is given the server's designation in
/// that language, a BCP 47 tag, where the server holds one
/// ([`Translator::with_designations`]).
///
/// Every section names each member `elsewhere` lists as serving its own
/// summary, whose data it leaves out.
///
/// # Errors
///
/// [`AssemblyError::Unnamed`] for a header with no name,
/// [`AssemblyError::Mapping`] when a mapping refuses a composition, which
/// fails the document rather than leaving the composition out,
/// [`AssemblyError::Translation`] when the terminology server refuses or
/// does not answer a translation, and the other [`AssemblyError`] variants
/// for a document that cannot be written.
pub async fn assemble(
    request: &Request,
    author: &Author,
    (origins, sections, elsewhere): (&[Origin], &[SectionAnswers], &[Elsewhere]),
    (mappings, terminology, bindings, designations): (
        &Mappings,
        &Terminology,
        &[Binding],
        Option<&str>,
    ),
) -> Result<Assembled, AssemblyError> {
    if !request.header.named() {
        return Err(AssemblyError::Unnamed);
    }
    let mut document = Document::new(
        &request.base,
        request.identifier.clone(),
        request.timestamp.clone(),
        String::from("Patient Summary"),
    );
    let subject = document.with_patient(patient(request))?;
    let operator_url = document.full_url("Organization", "operator");
    let device_url =
        document.with_author(&Resource::Device(Box::new(device(author, &operator_url))))?;
    document.with_author(&Resource::Organization(Box::new(organization(
        "operator",
        &author.operator,
    ))))?;
    let mut assembly = Assembly {
        settings: Settings::new(device_url.clone(), request.timestamp.clone()),
        document,
        subject,
        device: device_url,
        members: BTreeMap::new(),
        mapped: BTreeSet::new(),
        unmapped: BTreeSet::new(),
        reports: BTreeMap::new(),
        composed: BTreeMap::new(),
    };
    let mut translator =
        Translator::new(terminology, &ehn::PATIENT_SUMMARY).with_bindings(bindings);
    if let Some(language) = designations {
        translator = translator.with_designations(language);
    }
    for answers in sections {
        let section = assembly
            .section(answers, (origins, elsewhere), (mappings, &mut translator))
            .await?;
        assembly.document.with_section(section)?;
    }
    for slot in not_supplied()? {
        assembly.document.with_section(
            eehrxf::document::section::Section::new(slot, vec![String::from(NOT_SUPPLIED)])
                .absent_because(DataAbsentReason::Unsupported),
        )?;
    }
    Ok(Assembled {
        bundle: assembly.document.into_bundle()?,
        mapped: assembly.mapped,
        unmapped: assembly.unmapped,
        transformations: assembly.reports.into_values().collect(),
        unbound: translator.unbound().to_vec(),
    })
}

/// The narrative line of the elements one run dropped, by path, never by
/// value, so a loss is never silent in the document (hazard I-03 of the
/// clinical safety risk file); `None` when it dropped none.
fn dropped_line(dropped: &Tally, writes: Writes) -> Option<String> {
    if dropped.count() == 0 {
        return None;
    }
    let paths: Vec<&str> = dropped.paths().keys().map(String::as_str).collect();
    let named = if paths.is_empty() {
        String::new()
    } else {
        format!(" ({})", paths.join(", "))
    };
    Some(match writes {
        Writes::Entries => format!(
            "{} element(s) of a record could not be carried into this section{named}, so the record holds more than the section shows",
            dropped.count()
        ),
        Writes::Composition => format!(
            "{} element(s) of a record this section takes from could not be carried into the summary{named}, so the record holds more than the summary shows",
            dropped.count()
        ),
    })
}

/// What one mapping run added: the `fullUrl` of each resource it mapped, one
/// per occurrence of the context's start archetype, the narrative line of
/// each term mapping it wrote as no coding, and the probable-duplicate key
/// of each medication entry.
type Run = (Vec<String>, Vec<String>, Vec<duplicates::Key>);

/// What running one mapping over one composition came to.
enum Outcome {
    /// The context's condition does not hold over the composition.
    NotApplicable,
    /// The context ran.
    Ran(Run),
}

/// Whether `refused` is the engine's answer that the context's own condition
/// does not hold over the composition (FHIRconnect 1.0.0
/// `basics/preprocessor.adoc`), which leaves the composition to the section's
/// other mappings.
fn not_applicable(refused: &MappingError) -> bool {
    let MappingError::Run { source } = refused else {
        return false;
    };
    let OperationError::Mapping { source } = &**source else {
        return false;
    };
    matches!(**source, EngineError::NotApplicable { .. })
}

/// The slots of the sections no openEHR content is named to feed, the gaps
/// of [`UNSELECTED`], which every summary writes as not supplied.
fn not_supplied() -> Result<Vec<&'static Slot>, AssemblyError> {
    UNSELECTED
        .iter()
        .filter(|unselected| matches!(unselected.reason, Reason::Gap { .. }))
        .map(|unselected| {
            eehrxf::crosswalk::patient_summary::PATIENT_SUMMARY
                .row(unselected.element)
                .and_then(|row| row.eps.strip_prefix("Composition.section:"))
                .and_then(eehrxf::document::form::slot)
                .ok_or(AssemblyError::Gap {
                    element: unselected.element,
                })
        })
        .collect()
}

/// The document as it is assembled, and what it took from whom.
struct Assembly {
    document: Document,
    settings: Settings,
    subject: String,
    device: String,
    members: BTreeMap<usize, String>,
    mapped: BTreeSet<(usize, String)>,
    unmapped: BTreeSet<(usize, String)>,
    reports: BTreeMap<(String, Option<String>), Report>,
    composed: BTreeMap<(usize, String, String), Option<Composed>>,
}

/// One composition a context mapped whole, its resources translated, and
/// the narrative lines of what the run withheld or dropped.
struct Composed {
    bundle: Bundle,
    lines: Vec<String>,
}

impl Assembly {
    /// The section `answers` fill, its entries mapped with `mappings`,
    /// translated by `translator` and added to the document, naming each
    /// member `elsewhere` lists.
    async fn section(
        &mut self,
        answers: &SectionAnswers,
        (origins, elsewhere): (&[Origin], &[Elsewhere]),
        (mappings, translator): (&Mappings, &mut Translator<'_>),
    ) -> Result<eehrxf::document::section::Section, AssemblyError> {
        let slot = slot_of(answers.section)?;
        let mut entries = Vec::new();
        let mut authors = BTreeSet::new();
        let mut silent: Vec<String> = elsewhere
            .iter()
            .filter_map(|member| match &member.answer {
                Covered::Silent { status } => {
                    Some(format!("{} ({status})", member.organisation.shown()))
                }
                Covered::Document | Covered::Absent => None,
            })
            .collect();
        let mut uncovered: BTreeMap<(usize, String), usize> = BTreeMap::new();
        let mut withheld = Vec::new();
        let mut keys = Vec::new();
        for (index, answer) in &answers.answers {
            let origin = origins
                .get(*index)
                .ok_or(AssemblyError::Origin { index: *index })?;
            let held = match answer {
                Answer::Answered(held) => held,
                Answer::Silent { status } => {
                    silent.push(format!("{} ({status})", origin.organisation.shown()));
                    continue;
                }
            };
            for composition in held {
                let runs = mappings.of(answers.section, &composition.template);
                if runs.is_empty() {
                    *uncovered
                        .entry((*index, composition.template.clone()))
                        .or_default() += 1;
                    self.unmapped.insert((*index, composition.uid.clone()));
                    self.uncovered(&composition.template);
                    continue;
                }
                let member = self.member(*index, origin)?;
                let mut applied = false;
                for feed in runs {
                    let ran = self
                        .feed(
                            feed,
                            composition,
                            &member,
                            (answers.section, slot),
                            translator,
                        )
                        .await?;
                    let (entry, lines, key) = match ran {
                        Outcome::Ran(ran) => ran,
                        Outcome::NotApplicable => continue,
                    };
                    applied = true;
                    entries.extend(entry);
                    keys.extend(
                        key.into_iter()
                            .map(|key| (origin.organisation.shown().to_owned(), key)),
                    );
                    withheld.extend(
                        lines
                            .into_iter()
                            .map(|line| format!("{line}, from {}.", origin.organisation.shown())),
                    );
                }
                if !applied {
                    // NOTE: FHIRconnect 1.0.0 `basics/preprocessor.adoc`: a context whose condition
                    // does not hold is not run, so a composition no context applies to is reported.
                    *uncovered
                        .entry((*index, composition.template.clone()))
                        .or_default() += 1;
                    self.unmapped.insert((*index, composition.uid.clone()));
                    self.uncovered(&composition.template);
                    continue;
                }
                authors.insert(member);
                self.mapped.insert((*index, composition.uid.clone()));
            }
        }
        let shown = authors_shown(&authors, &self.members, origins);
        let mut paragraphs = narrative(entries.len(), (&silent, &uncovered), origins, &shown);
        paragraphs.extend(several(&answers.answers, origins));
        paragraphs.extend(unread(&answers.unread, origins));
        paragraphs.extend(withheld);
        paragraphs.extend(duplicates::lines(&keys));
        paragraphs.extend(once::lines(&answers.listed_once, origins));
        paragraphs.extend(covered_elsewhere(elsewhere));
        let mut section = eehrxf::document::section::Section::new(slot, paragraphs);
        for author in authors {
            section = section.with_author(author);
        }
        if entries.is_empty() {
            section = section.absent_because(absent_because(
                !silent.is_empty(),
                !uncovered.is_empty() || !answers.unread.is_empty() || !elsewhere.is_empty(),
            ));
        }
        for entry in entries {
            section = section.with_entry(entry);
        }
        Ok(section)
    }

    /// Runs `mapping` over `composition` for the member at `member`,
    /// translates what it mapped with `translator`, adds it, and
    /// returns the `fullUrl` of the mapped resource and the narrative line
    /// of each term mapping the run wrote as no coding.
    async fn run(
        &mut self,
        mapping: &Mapping,
        composition: &Held,
        member: &str,
        translator: &mut Translator<'_>,
    ) -> Result<Outcome, AssemblyError> {
        let Some((bundle, mut withheld)) = self.mapped(mapping, composition, member)? else {
            return Ok(Outcome::NotApplicable);
        };
        let mut resources = Vec::with_capacity(bundle.entry.len());
        for resource in bundle.entry.into_iter().filter_map(|entry| entry.resource) {
            resources.push(translated(resource, translator, &composition.template).await?);
        }
        let dropped = self.transformed(mapping, &composition.template, &resources)?;
        withheld.extend(dropped_line(&dropped, Writes::Entries));
        // NOTE: HL7 Europe Patient Summary 1.0.0-ballot `bundle-eu-eps` slices `Bundle.entry` by the
        // document's content and names no `OperationOutcome`; the run's losses go to its report.
        let entries: Vec<Resource> = resources
            .into_iter()
            .filter(|resource| !matches!(resource, Resource::OperationOutcome(_)))
            .collect();
        let added = self.document.add(&entries)?;
        let mut urls = Vec::new();
        let mut keys = Vec::new();
        // NOTE: FerroHEALTH/FerroBRIDGE#1254: the engine runs a context once per occurrence of its
        // start archetype, so each resource the run writes, but a Medication it names, is one entry.
        for (url, resource) in added.into_iter().zip(&entries) {
            if matches!(resource, Resource::Provenance(_) | Resource::Medication(_)) {
                continue;
            }
            urls.push(url);
            keys.extend(duplicates::Key::of_entry(resource, &entries));
        }
        Ok(Outcome::Ran((urls, withheld, keys)))
    }

    /// Runs `mapping` over `composition` for the member at `member`, and
    /// returns the `Bundle` it answers and the narrative line of each term
    /// mapping the run wrote as no coding; `None` when the context's
    /// condition does not hold over the composition.
    fn mapped(
        &self,
        mapping: &Mapping,
        composition: &Held,
        member: &str,
    ) -> Result<Option<(Bundle, Vec<String>)>, AssemblyError> {
        let context = CallContext::new()
            .with_patient(reference(&self.subject))
            .with_who(reference(&self.device))
            .with_on_behalf_of(reference(member));
        let (answer, warnings) = match mapping.to_fhir_with_warnings(
            &composition.composition,
            &self.settings,
            context,
        ) {
            Ok(ran) => ran,
            Err(refused) if not_applicable(&refused) => return Ok(None),
            Err(source) => {
                return Err(AssemblyError::Mapping {
                    template: composition.template.clone(),
                    source,
                });
            }
        };
        let withheld = warnings
            .iter()
            .filter_map(Withheld::of)
            .map(|mapping| mapping.narrative())
            .collect();
        Ok(Some((answer.bundle().clone(), withheld)))
    }

    /// Runs `feed` over `composition` for the member at `member`, taking
    /// what it writes into the section `slot` of `section`.
    async fn feed(
        &mut self,
        feed: &Feed,
        composition: &Held,
        member: &str,
        placed: (Section, &'static Slot),
        translator: &mut Translator<'_>,
    ) -> Result<Outcome, AssemblyError> {
        match feed.writes() {
            Writes::Entries => {
                self.run(feed.mapping(), composition, member, translator)
                    .await
            }
            Writes::Composition => {
                self.take(feed, composition, member, placed, translator)
                    .await
            }
        }
    }

    /// Takes the section `slot` of `section` from the run of `feed`, a
    /// context that maps the whole composition, over `composition` for the
    /// member at `member`, running it the first time a section asks.
    ///
    /// The section's entries must each claim a profile the crosswalk admits
    /// for an entry of `section`; a run that writes no section in `slot` did
    /// not apply.
    async fn take(
        &mut self,
        feed: &Feed,
        composition: &Held,
        member: &str,
        (section, slot): (Section, &'static Slot),
        translator: &mut Translator<'_>,
    ) -> Result<Outcome, AssemblyError> {
        let key = (feed.id(), member.to_owned(), composition.uid.clone());
        if !self.composed.contains_key(&key) {
            let composed = self
                .compose(feed.mapping(), composition, member, translator)
                .await?;
            self.composed.insert(key.clone(), composed);
        }
        let Some(Some(composed)) = self.composed.get(&key) else {
            return Ok(Outcome::NotApplicable);
        };
        let resources: Vec<Resource> = composed
            .bundle
            .entry
            .iter()
            .filter_map(|entry| entry.resource.clone())
            .collect();
        let Some(entries) = section_entries(&resources, slot, &composition.template)? else {
            return Ok(Outcome::NotApplicable);
        };
        let admitted = admitted(section)?;
        let mut keys = Vec::new();
        for (resource, claimed) in &entries {
            if !claimed
                .iter()
                .any(|profile| admitted.contains(&profile.as_str()))
            {
                return Err(AssemblyError::EntryProfile {
                    section: section.slug(),
                    template: composition.template.clone(),
                    claimed: claimed.clone(),
                });
            }
            keys.extend(duplicates::Key::of_entry(resource, &resources));
        }
        let lines = composed.lines.clone();
        let Some(mapped) = self
            .document
            .with_mapped_section(&composed.bundle, slot.slice)?
        else {
            return Ok(Outcome::NotApplicable);
        };
        Ok(Outcome::Ran((mapped.entries, lines, keys)))
    }

    /// Runs `mapping`, a context that maps the whole composition, over
    /// `composition` for the member at `member`, translates every resource
    /// it wrote but the composition, its `Provenance` and its
    /// `OperationOutcome` with `translator`, and counts the run into its
    /// report; `None` when the context's condition does not hold.
    async fn compose(
        &mut self,
        mapping: &Mapping,
        composition: &Held,
        member: &str,
        translator: &mut Translator<'_>,
    ) -> Result<Option<Composed>, AssemblyError> {
        let Some((mut bundle, mut lines)) = self.mapped(mapping, composition, member)? else {
            return Ok(None);
        };
        for entry in &mut bundle.entry {
            if let Some(resource) = entry.resource.take() {
                entry.resource =
                    Some(translated(resource, translator, &composition.template).await?);
            }
        }
        let resources: Vec<Resource> = bundle
            .entry
            .iter()
            .filter_map(|entry| entry.resource.clone())
            .collect();
        let dropped = self.transformed(mapping, &composition.template, &resources)?;
        lines.extend(dropped_line(&dropped, Writes::Composition));
        Ok(Some(Composed { bundle, lines }))
    }

    /// Counts what `mapping` did to a composition of `template`, which it
    /// mapped to `resources`, into the report of its context.
    fn transformed(
        &mut self,
        mapping: &Mapping,
        template: &str,
        resources: &[Resource],
    ) -> Result<Tally, AssemblyError> {
        // NOTE: the mappings are keyed by the template their context maps, so a context
        // for `template` exists; the template alone is named should it not.
        let pin = mapping.pin(template).unwrap_or_else(|| Pin {
            template: template.to_owned(),
            ..Pin::default()
        });
        let key = (template.to_owned(), pin.context.clone());
        let mut report = Report::new(Direction::Provided, Category::PatientSummary, pin);
        for resource in resources {
            match resource {
                Resource::Provenance(_) | Resource::Composition(_) => {}
                Resource::OperationOutcome(outcome) => report.count_losses(outcome),
                other => {
                    report.count_coded(other, preferred).map_err(|source| {
                        AssemblyError::Report {
                            template: template.to_owned(),
                            source,
                        }
                    })?;
                }
            }
        }
        let dropped = report.dropped().clone();
        self.absorb(key, report);
        Ok(dropped)
    }

    /// Counts one composition of `template` no mapping covers as dropped
    /// whole, in the report of that template.
    fn uncovered(&mut self, template: &str) {
        let pin = Pin {
            template: template.to_owned(),
            ..Pin::default()
        };
        let mut report = Report::new(Direction::Provided, Category::PatientSummary, pin);
        report.count_uncovered();
        self.absorb((template.to_owned(), None), report);
    }

    /// Adds `report` to the report held under `key`, or holds it there.
    fn absorb(&mut self, key: (String, Option<String>), report: Report) {
        match self.reports.get_mut(&key) {
            Some(held) => held.absorb(&report),
            None => {
                self.reports.insert(key, report);
            }
        }
    }

    /// The `fullUrl` of the `Organization` of the origin at `index`, added
    /// the first time a section takes data from it.
    fn member(&mut self, index: usize, origin: &Origin) -> Result<String, AssemblyError> {
        if let Some(url) = self.members.get(&index) {
            return Ok(url.clone());
        }
        let id = format!("member-{index}");
        let added = self
            .document
            .add(&[Resource::Organization(Box::new(organization(
                &id,
                &origin.organisation,
            )))])?;
        let url = added
            .into_iter()
            .next()
            .ok_or(AssemblyError::Origin { index })?;
        self.members.insert(index, url.clone());
        Ok(url)
    }
}

/// `resource`, mapped from a composition of `template`, with each code in
/// no preferred system translated by `translator`; a `Composition`, a
/// `Provenance` and an `OperationOutcome` are kept as they are.
///
/// # Errors
///
/// [`AssemblyError::Translation`] when the terminology server refuses or
/// does not answer.
async fn translated(
    resource: Resource,
    translator: &mut Translator<'_>,
    template: &str,
) -> Result<Resource, AssemblyError> {
    match resource {
        Resource::Composition(_) | Resource::Provenance(_) | Resource::OperationOutcome(_) => {
            Ok(resource)
        }
        other => translator
            .translate(&other, preferred)
            .await
            .map_err(|source| AssemblyError::Translation {
                template: template.to_owned(),
                source,
            }),
    }
}

/// One entry a composition run writes into a section, with the profiles it
/// claims.
type Claimed = (Resource, Vec<String>);

/// The entries the section in `slot` of the one `Composition` among
/// `resources` names, each with the profiles it claims; `None` when the
/// composition holds no section in that slot.
///
/// # Errors
///
/// [`AssemblyError::Resource`] for a resource that cannot be read as JSON;
/// a run with no composition, or an entry it does not hold, is refused
/// when the document takes the section.
fn section_entries(
    resources: &[Resource],
    slot: &Slot,
    template: &str,
) -> Result<Option<Vec<Claimed>>, AssemblyError> {
    let Some(composition) = resources.iter().find_map(|resource| match resource {
        Resource::Composition(composition) => Some(composition),
        _ => None,
    }) else {
        return Ok(None);
    };
    let Some(section) = composition.section.iter().find(|section| {
        section
            .code
            .iter()
            .flat_map(|code| &code.coding)
            .any(|coding| {
                coding
                    .system
                    .as_ref()
                    .and_then(|system| system.value.as_deref())
                    == Some(LOINC)
                    && coding.code.as_ref().and_then(|code| code.value.as_deref())
                        == Some(slot.code)
            })
    }) else {
        return Ok(None);
    };
    let mut read = Vec::with_capacity(resources.len());
    for resource in resources {
        let object = Json::to_json(resource).map_err(|source| AssemblyError::Resource {
            template: template.to_owned(),
            source,
        })?;
        let text = |name: &str| object.get(name).and_then(Value::as_str).map(str::to_owned);
        let key = text("resourceType")
            .zip(text("id"))
            .map(|(kind, id)| format!("{kind}/{id}"));
        let claimed: Vec<String> = object
            .get("meta")
            .and_then(|meta| meta.get("profile"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        read.push((key, resource, claimed));
    }
    Ok(Some(
        section
            .entry
            .iter()
            .filter_map(|entry| entry.reference.as_ref()?.value.as_deref())
            .filter_map(|named| {
                read.iter()
                    .find(|(key, _, _)| key.as_deref() == Some(named))
                    .map(|(_, resource, claimed)| ((*resource).clone(), claimed.clone()))
            })
            .collect(),
    ))
}
