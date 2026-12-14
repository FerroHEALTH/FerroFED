// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `[[fhir.report]]` entries.
//!
//! Each names a category of report the gateway writes from the members'
//! compositions for the document list, `Laboratory-Reports`,
//! `Discharge-Reports` or `Medical-Imaging`, with the operational template those compositions
//! are of: an OPT 1.4, or an ADL 2 template with the archetypes it
//! specialises or fills a slot with. A laboratory report without an entry
//! is written with the template of its `[[fhir.receive]]` entry. The
//! `[fhir.vaccination]` table names the template of the members'
//! compositions that hold the immunisations section, which the vaccination
//! history is written from; without it the list offers none. No
//! specification governs the configuration: our own design.

#![cfg_attr(
    feature = "schema",
    expect(
        clippy::disallowed_types,
        reason = "the `schema` feature's schemars derive expands to serde_json::Map"
    )
)]

use std::path::PathBuf;

use eehrxf::category::Category;
use ferrofed_eehrxf::laboratory::Served;
use ferrofed_eehrxf::prescriptions::mapped::Template;
use ferrofed_eehrxf::report::{ServedError, Writes, Written};
use serde::Deserialize;

use super::{Fhir, FhirError, FhirSettings};

/// One `[[fhir.report]]` entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct ReportEntry {
    /// The category, by its HL7 Europe priority category code:
    /// `Laboratory-Reports`, `Discharge-Reports` or `Medical-Imaging`.
    pub category: String,
    /// The operational template the members' compositions of the category
    /// are of: an OPT 1.4 `.opt`, or an ADL 2 template beside `archetypes`.
    pub template: PathBuf,
    /// The archetypes an ADL 2 `template` specialises or fills a slot with,
    /// each an ADL file.
    pub archetypes: Vec<PathBuf>,
    /// The templates the members' compositions of the category may be of
    /// beside `template`, each an OPT 1.4 `.opt` that `template` specialises
    /// and the shipped mapping declares as its parent: `KDS_Laborbericht` for
    /// `Laboratory-Reports`, and none for any other category.
    pub parents: Vec<PathBuf>,
}

/// The `[fhir.vaccination]` table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct VaccinationEntry {
    /// The operational template of the members' compositions that hold the
    /// immunisations section: an OPT 1.4 `.opt`, or an ADL 2 template beside
    /// `archetypes`.
    pub template: PathBuf,
    /// The archetypes an ADL 2 `template` specialises or fills a slot with,
    /// each an ADL file.
    pub archetypes: Vec<PathBuf>,
}

/// Why a `[[fhir.report]]` entry is refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReportError {
    /// The entry names a category the gateway writes no report of.
    #[error(
        "fhir.report[{position}].category {category:?} is no category the gateway writes reports of"
    )]
    Category {
        /// The position of the entry.
        position: usize,
        /// The category as written.
        category: String,
    },
    /// Two entries name one category.
    #[error("fhir.report[{position}] names {category} a second time")]
    Twice {
        /// The position of the second entry.
        position: usize,
        /// The category.
        category: &'static str,
    },
    /// The entry names parent templates for a category whose shipped
    /// mapping reads none.
    #[error(
        "fhir.report[{position}].parents is set for {category}, whose shipped mapping reads no parent template"
    )]
    Parents {
        /// The position of the entry.
        position: usize,
        /// The category.
        category: &'static str,
    },
    /// A parent template of the entry is no OPT 1.4 `.opt`.
    #[error("fhir.report[{position}].parents names {}, which is no OPT 1.4 .opt", path.display())]
    ParentForm {
        /// The position of the entry.
        position: usize,
        /// The path.
        path: PathBuf,
    },
    /// A file of the entry cannot be read.
    #[error("fhir.report[{position}] {} cannot be read", path.display())]
    File {
        /// The position of the entry.
        position: usize,
        /// The path.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
}

/// A `[[fhir.report]]` entry's template, read.
#[derive(Debug)]
pub(super) struct Declared {
    /// The template's text.
    text: String,
    /// Each archetype, its file name and its text; none for an OPT 1.4.
    archetypes: Vec<(String, String)>,
    /// Whether the template is an OPT 1.4.
    opt14: bool,
    /// The text of each parent template, an OPT 1.4.
    parents: Vec<String>,
}

impl Declared {
    /// Reads `template` and its `archetypes` with `read`.
    fn read<E>(
        template: &PathBuf,
        archetypes: &[PathBuf],
        read: impl Fn(&PathBuf) -> Result<String, E>,
    ) -> Result<Self, E> {
        let archetypes = super::archetypes(archetypes, &read)?;
        // NOTE: no specification governs this: our own design; an OPT 1.4 is named `.opt`, and any
        // other template is read as ADL 2 with its archetypes, as `[[fhir.serve]]` reads one.
        let opt14 = template
            .extension()
            .is_some_and(|extension| extension == "opt");
        Ok(Self {
            text: read(template)?,
            archetypes,
            opt14,
            parents: Vec::new(),
        })
    }

    /// Returns this template with the parent templates `parents`, each read
    /// with `read`.
    fn with_parents<E>(
        mut self,
        parents: &[PathBuf],
        read: impl Fn(&PathBuf) -> Result<String, E>,
    ) -> Result<Self, E> {
        self.parents = parents.iter().map(read).collect::<Result<_, E>>()?;
        Ok(self)
    }

    /// The parent templates as the shipped mapping reads them.
    pub(super) fn parents(&self) -> Vec<Template<'_>> {
        self.parents
            .iter()
            .map(|text| Template::Opt14(text))
            .collect()
    }

    /// The template as the shipped mappings compile against it.
    pub(super) fn template(&self) -> Template<'_> {
        if self.opt14 {
            Template::Opt14(&self.text)
        } else {
            Template::Adl2 {
                template: &self.text,
                archetypes: &self.archetypes,
            }
        }
    }
}

impl Fhir {
    /// Reads the `[[fhir.report]]` entry of `category`, when there is one.
    ///
    /// # Errors
    ///
    /// [`ReportError::Category`] for an entry of a category the gateway
    /// writes no report of, [`ReportError::Twice`] for a category named
    /// twice, [`ReportError::Parents`] for parent templates of a category
    /// whose shipped mapping reads none, [`ReportError::ParentForm`] for a
    /// parent that is no OPT 1.4, and [`ReportError::File`] for a file that
    /// cannot be read.
    pub(super) fn declared(&self, category: Category) -> Result<Option<Declared>, FhirError> {
        let mut found = None;
        for (position, entry) in self.report.iter().enumerate() {
            let written =
                Written::of_category(&entry.category).ok_or_else(|| ReportError::Category {
                    position,
                    category: entry.category.clone(),
                })?;
            if written.code() != category.code() {
                continue;
            }
            if found.is_some() {
                return Err(ReportError::Twice {
                    position,
                    category: written.code(),
                }
                .into());
            }
            found = Some((position, entry));
        }
        let Some((position, entry)) = found else {
            return Ok(None);
        };
        // NOTE: no specification governs this: our own design; only the laboratory project of
        // eehrxf declares a parent template (Project::parents), so no other category takes one.
        if !entry.parents.is_empty() && category != Category::Laboratory {
            return Err(ReportError::Parents {
                position,
                category: category.code(),
            }
            .into());
        }
        if let Some(path) = entry
            .parents
            .iter()
            .find(|path| path.extension().is_none_or(|extension| extension != "opt"))
        {
            return Err(ReportError::ParentForm {
                position,
                path: path.clone(),
            }
            .into());
        }
        let read = |path: &PathBuf| {
            std::fs::read_to_string(path).map_err(|source| ReportError::File {
                position,
                path: path.clone(),
                source,
            })
        };
        Ok(Some(
            Declared::read(&entry.template, &entry.archetypes, read)?
                .with_parents(&entry.parents, read)?,
        ))
    }

    /// Compiles the shipped vaccination mapping against the template of the
    /// `[fhir.vaccination]` table, when there is one.
    ///
    /// # Errors
    ///
    /// [`FhirError::VaccinationFile`] for a file that cannot be read, and
    /// [`FhirError::Vaccination`] when the mapping does not compile against
    /// the template.
    pub(super) fn vaccination(
        &self,
    ) -> Result<Option<ferrofed_eehrxf::vaccination::Served>, FhirError> {
        let Some(entry) = &self.vaccination else {
            return Ok(None);
        };
        let read = |path: &PathBuf| {
            std::fs::read_to_string(path).map_err(|source| FhirError::VaccinationFile {
                path: path.clone(),
                source,
            })
        };
        let declared = Declared::read(&entry.template, &entry.archetypes, read)?;
        ferrofed_eehrxf::vaccination::Served::compile(declared.template())
            .map(Some)
            .map_err(|source| FhirError::Vaccination {
                source: Box::new(source),
            })
    }

    /// Compiles the shipped discharge mapping against the template of the
    /// `Discharge-Reports` `[[fhir.report]]` entry, when there is one.
    ///
    /// # Errors
    ///
    /// The [`FhirError::Report`] of an entry that is refused, and
    /// [`FhirError::Discharge`] when the mapping does not compile against
    /// the template.
    pub(super) fn discharge(
        &self,
    ) -> Result<Option<ferrofed_eehrxf::discharge::Served>, FhirError> {
        self.served(
            Category::Discharge,
            ferrofed_eehrxf::discharge::Served::compile,
            |source| FhirError::Discharge { source },
        )
    }

    /// Compiles the shipped imaging mapping against the template of the
    /// `Medical-Imaging` `[[fhir.report]]` entry, when there is one.
    ///
    /// # Errors
    ///
    /// The [`FhirError::Report`] of an entry that is refused, and
    /// [`FhirError::Imaging`] when the mapping does not compile against the
    /// template.
    pub(super) fn imaging(&self) -> Result<Option<ferrofed_eehrxf::imaging::Served>, FhirError> {
        self.served(
            Category::Imaging,
            ferrofed_eehrxf::imaging::Served::compile,
            |source| FhirError::Imaging { source },
        )
    }

    /// Compiles a shipped mapping with `compile` against the template of the
    /// `[[fhir.report]]` entry of `category`, when there is one, refused as
    /// `refused` says.
    fn served<T>(
        &self,
        category: Category,
        compile: impl FnOnce(Template<'_>) -> Result<T, ServedError>,
        refused: impl FnOnce(Box<ServedError>) -> FhirError,
    ) -> Result<Option<T>, FhirError> {
        let Some(declared) = self.declared(category)? else {
            return Ok(None);
        };
        compile(declared.template())
            .map(Some)
            .map_err(|source| refused(Box::new(source)))
    }

    /// Compiles the shipped laboratory mapping against the template of the
    /// `Laboratory-Reports` `[[fhir.report]]` entry, reading the compositions
    /// of its parent templates as well, else against the template of its
    /// `[[fhir.receive]]` entry, when there is one.
    ///
    /// # Errors
    ///
    /// [`FhirError::ReceiveTemplate`] when the template cannot be read, and
    /// [`FhirError::Laboratory`] when the mapping does not compile against it.
    pub(super) fn laboratory(&self) -> Result<Option<Served>, FhirError> {
        if let Some(declared) = self.declared(Category::Laboratory)? {
            return Served::compile(declared.template(), &declared.parents())
                .map(Some)
                .map_err(|source| FhirError::Laboratory {
                    source: Box::new(source),
                });
        }
        // NOTE: no specification governs this: our own design; the template a member's received
        // reports are written in is the one its laboratory compositions are of.
        let Some((position, entry)) = self
            .receive
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.category == Category::Laboratory.code())
        else {
            return Ok(None);
        };
        let opt = std::fs::read_to_string(&entry.template).map_err(|source| {
            FhirError::ReceiveTemplate {
                position,
                path: entry.template.clone(),
                source,
            }
        })?;
        Served::compile(Template::Opt14(&opt), &[])
            .map(Some)
            .map_err(|source| FhirError::Laboratory {
                source: Box::new(source),
            })
    }
}

impl FhirSettings {
    /// The mapping the document list writes a report of the category
    /// `written` with, or `None` when the face writes none of it.
    #[must_use]
    pub fn writes(&self, written: Written) -> Option<&dyn Writes> {
        let served: Option<&dyn Writes> = match written {
            Written::Laboratory => Some(self.laboratory.as_deref()?),
            Written::Discharge => Some(self.discharge.as_deref()?),
            Written::Imaging => Some(self.imaging.as_deref()?),
            Written::Vaccination => Some(self.vaccination.as_deref()?),
        };
        served
    }
}

#[cfg(test)]
mod tests {
    use eehrxf::category::Category;

    use super::{ReportEntry, ReportError};
    use crate::config::fhir::{Fhir, FhirError};

    fn fhir(category: &str, parent: &str) -> Fhir {
        Fhir {
            report: vec![ReportEntry {
                category: category.to_owned(),
                template: "template.opt".into(),
                parents: vec![parent.into()],
                ..ReportEntry::default()
            }],
            ..Fhir::default()
        }
    }

    #[test]
    fn parents_of_a_category_whose_mapping_reads_none_are_refused() {
        let refused = fhir("Discharge-Reports", "parent.opt").declared(Category::Discharge);
        assert!(
            matches!(
                refused,
                Err(FhirError::Report(ReportError::Parents {
                    position: 0,
                    category: "Discharge-Reports"
                }))
            ),
            "{refused:?}"
        );
    }

    #[test]
    fn a_laboratory_parent_that_is_no_opt_is_refused() {
        let refused = fhir("Laboratory-Reports", "parent.adlt").declared(Category::Laboratory);
        assert!(
            matches!(
                refused,
                Err(FhirError::Report(ReportError::ParentForm {
                    position: 0,
                    ..
                }))
            ),
            "{refused:?}"
        );
    }
}
