// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The stored query of the discharge report, and the report the gateway
//! writes from one member's discharge composition.
//!
//! A discharge report is one document per hospital stay (Regulation (EU)
//! 2025/327 Art 14(1)(f)): the HL7 Europe Hospital Discharge Report's
//! `composition-eu-hdr` heads it. The openEHR side is one composition per
//! report, so the category has one stored query, held read-only under the
//! reserved namespace at [`VERSION`] (§12.7, N44), in the shape of
//! [`section_query`]: every whole composition of [`COMPOSITION`], with its
//! uid and its template id. The archetype is the root FerroBRIDGE's
//! discharge report template specialises (vendored under
//! `docs/specs/ferrobridge-discharge/`); the query names the composition
//! archetype, since the template's entries, a problem or diagnosis, a
//! procedure and a medication order, are those every other record holds too.
//!
//! [`Served`] writes one such composition as a MyHealth@EU Hospital
//! Discharge Report 9.2.0 `bundle-hdr-myhealtheu` document
//! (`MYHEALTHEU_DISCHARGE_REPORT_FORM`), the form a national contact point
//! sends, through the shipped discharge mapping
//! (`eehrxf::mappings::HDR`) compiled against the deployment's template, for
//! the document list of the FHIR face (Regulation (EU) 2025/327 Annex II
//! 2.1).

use eehrxf::document::discharge::{HDR_SLOTS, MYHEALTHEU_DISCHARGE_REPORT_FORM};
use eehrxf::document::section::Section;
use eehrxf::document::{Document, DocumentError};
use eehrxf::mapping::Mapping;
use eehrxf::mappings::HDR;
use ferrofed_registry::definition::{StoredDefinition, query_name};
use jiff::Timestamp;
use openehr_its::rest::stored_query::{QualifiedQueryName, QueryNameError, QueryVersion};
use openehr_query::printer;

use crate::prescriptions::mapped::Template;
use crate::report::{self, Author, Delivered, Report, ServedError, Transcoding, Writes};
use crate::reserved::NAMESPACE;
use crate::section_query;
use async_trait::async_trait;

/// The version the query is held at: 1.1.0, the version that selects what
/// the document list's entry reads in place of the whole composition.
// NOTE: §12.7, N44: a registered version never changes its definition, so the narrowed
// projection carries a version of its own, and 1.0.0 is no longer served.
pub const VERSION: QueryVersion = QueryVersion::new(1, 1, 0);

/// The ITS-REST `saved` instant of the query at [`VERSION`]: the day that
/// version was fixed, 2026-11-30T00:00:00Z.
pub const SAVED: Timestamp = Timestamp::constant(1_795_996_800, 0);

/// The query's name in the reserved namespace.
pub const SLUG: &str = "discharge-report";

/// The Xt-EHR element path of the report body the query feeds, the row of
/// the discharge report crosswalk.
pub const ELEMENT: &str = "EHDSDischargeReport.body";

/// The composition archetype a discharge report composition is of.
pub const COMPOSITION: &str = "openEHR-EHR-COMPOSITION.transfer_summary.v1";

/// The section slice of `composition-eu-hdr` the gateway writes the
/// hospital course in.
const COURSE: &str = "sectionHospitalCourse";

/// What the hospital course section says, since the template records no
/// course the mapping carries (our own design).
const COURSE_TEXT: &str = "The member's record holds no hospital course in a form the gateway writes; the member's own record holds the stay.";

/// Returns the query's qualified name,
/// `eu.ferrofed.eehrxf::discharge-report`.
///
/// # Errors
///
/// The [`QueryNameError`] of [`QualifiedQueryName::new`], which the name does not
/// meet.
pub fn name() -> Result<QualifiedQueryName, QueryNameError> {
    query_name(&format!("{NAMESPACE}::{SLUG}"))
}

/// Returns the query as AQL text, [`section_query::composed`] of
/// [`COMPOSITION`] printed from its syntax tree.
#[must_use]
pub fn aql() -> String {
    printer::to_aql(
        &section_query::described(section_query::composed(COMPOSITION)),
        None,
    )
}

/// Returns the query as the registry holds it: under its reserved name, at
/// [`VERSION`], saved at [`SAVED`].
///
/// # Errors
///
/// The [`QueryNameError`] of [`name`].
pub fn definition() -> Result<StoredDefinition, QueryNameError> {
    Ok(StoredDefinition::new(name()?, VERSION, aql(), SAVED))
}

/// The shipped discharge mapping compiled against a deployment's discharge
/// report template, which writes a member's composition as an HL7 Europe
/// Hospital Discharge Report 1.0.0 `bundle-eu-hdr` document.
#[derive(Debug)]
pub struct Served {
    mapping: Mapping,
}

impl Served {
    /// Compiles the shipped discharge mapping (`eehrxf::mappings::HDR`)
    /// against `template`.
    ///
    /// # Errors
    ///
    /// [`ServedError::Template`] when the template does not read and
    /// [`ServedError::Compile`] when the mapping does not compile against
    /// it.
    pub fn compile(template: Template<'_>) -> Result<Self, ServedError> {
        Ok(Self {
            mapping: report::compiled(template, &HDR)?,
        })
    }
}

#[async_trait]
impl Writes for Served {
    /// Writes `composition`, a discharge composition in canonical JSON, as
    /// the MyHealth@EU `bundle-hdr-myhealtheu` document `report` names, the
    /// one a national contact point sends.
    ///
    /// The document's `Composition` is authored by the author the record
    /// names (its identified composer, or else its health care facility),
    /// written in the language-region tag of the record's language and
    /// territory once `terminology` answers that eHDSILanguage holds it, its
    /// custodian the member's `Organization`, its subject the `Patient` the
    /// identifier names and its encounter the stay the mapping writes. It
    /// holds each section the mapping writes, with its entries, and a
    /// hospital course that says the record holds none the gateway writes,
    /// which `composition-eu-hdr` `cmp-hdr-2` requires. One `Provenance`
    /// names the member as the source of every mapped entry.
    ///
    /// # Errors
    ///
    /// [`ServedError::Composition`] when the composition is no JSON,
    /// [`ServedError::Language`] when its language is not held,
    /// [`ServedError::Author`] when it records no author,
    /// [`ServedError::Run`] when it does not map,
    /// [`ServedError::Translation`] when a translation the bindings ask for
    /// gets no answer, and
    /// [`ServedError::Document`] when the document cannot be assembled.
    async fn document(
        &self,
        composition: &str,
        report: Report<'_>,
        transcoding: Transcoding<'_>,
    ) -> Result<Delivered, ServedError> {
        let mut document = Document::of(
            &MYHEALTHEU_DISCHARGE_REPORT_FORM,
            report.base,
            report.identifier.to_owned(),
            report.timestamp.to_owned(),
            String::from("Discharge report"),
        );
        report::languaged(&mut document, composition, transcoding.terminology).await?;
        let mapped = report::authored(
            &mut document,
            report,
            Author::Record,
            (&self.mapping, composition),
        )?;
        let (run, unbound) = report::transcoded(mapped.bundle(), transcoding).await?;
        let withheld = report::withheld(&run);
        let sections = report::mapped_sections(&mut document, report, &run)?;
        // NOTE: HL7 Europe HDR 1.0.0 composition-eu-hdr cmp-hdr-2: a discharge summary or a
        // hospital course section is required, and the template records neither.
        let course = HDR_SLOTS
            .iter()
            .find(|slot| slot.slice == COURSE)
            .ok_or(ServedError::Document(DocumentError::Unmapped { found: 0 }))?;
        document
            .with_section(Section::new(
                course,
                std::iter::once(String::from(COURSE_TEXT))
                    .chain(withheld)
                    .collect(),
            ))
            .map_err(ServedError::Document)?;
        for section in sections {
            let paragraph = format!(
                "The {} as the member records them, written by the gateway.",
                section.slot.title.to_lowercase()
            );
            document
                .with_section(section.into_section(vec![paragraph]))
                .map_err(ServedError::Document)?;
        }
        Ok(Delivered {
            bundle: document.into_bundle().map_err(ServedError::Document)?,
            unbound,
        })
    }
}
