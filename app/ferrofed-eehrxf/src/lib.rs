// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The federation half of the European interoperability software component
//! (Regulation (EU) 2025/327 Art 2(2)(n)).
//!
//! The component itself, `eehrxf`, holds the format-neutral dataset, its
//! crosswalk and the mapping, and knows nothing of the gateway. This crate is
//! the gateway's side of it:
//!
//! - [`reserved`]: the namespace the gateway reserves for its own stored
//!   queries, which no `PUT` stores into and no store may hold;
//! - [`section_query`]: the shape every stored section query shares, the
//!   whole compositions that contain one of a set of archetypes, each with
//!   its template id, from every member (Federation Tier §12.7, N44);
//! - [`patient_summary`]: one stored query per patient summary section;
//! - [`laboratory`]: the stored query of the laboratory report;
//! - [`discharge`]: the stored query of the discharge report;
//! - [`imaging`]: the stored query of the imaging report;
//! - [`vaccination`]: the stored query of the vaccination history, and the
//!   persons who attested a record, its legal authenticators;
//! - [`report`]: what the reports the gateway writes from one member's
//!   composition share;
//! - [`medication`]: the stored queries of the medication orders and
//!   actions a member serves prescriptions and dispensations from;
//! - [`summary`]: the patient summary document assembled from what the
//!   members answer to the section queries, each composition mapped by the
//!   FHIRconnect mappings the deployment supplies;
//! - [`face`]: the FHIR R4 face that serves it (Regulation (EU) 2025/327
//!   Annex II 2.1): the summary request, the `CapabilityStatement` and the
//!   `OperationOutcome`;
//! - [`list`]: the document list of that face, a `DocumentReference` search
//!   answering the summary written on request and each member's own one;
//! - [`original`]: the checks a member's own document passes before that
//!   face serves it, its `DocumentReference` header and the format of its
//!   bytes;
//! - [`lookup`]: the patient lookup of that face, a `Patient` search by
//!   identifier answering the `Patient` the identity binding holds;
//! - [`matching`]: the demographic identification of that face, the input
//!   of `Patient/$match` read into the person a demographics service finds;
//! - [`receive`]: a document received in the exchange format, checked and
//!   mapped for the one member the deployment declares for its category
//!   (Annex II 2.2 and 2.3), its required bindings held to the expansions of
//!   its package and its codings displayed;
//! - [`serving`]: the members the deployment declares to serve electronic
//!   prescriptions and dispensations on that face, each on its own endpoint;
//! - [`dispensations`]: a dispensation received on that face, read for the
//!   prescription it names and the member that owns it;
//! - [`back_translation`]: that dispensation's codes translated back into
//!   the code systems its owner records;
//! - [`prescriptions`]: the search of a patient's prescriptions on that
//!   face, each member's page read and every prescription passed through
//!   with the `Provenance` that names its member;
//! - [`terminology`]: the FHIR terminology server the component asks, over
//!   HTTP;
//! - [`transformation`]: the code systems a coded element is transcoded
//!   into, for the report of each semantic transformation the face applies.
//!
//! Each query names its patient through `$patient` and `$namespace` alone,
//! so it passes the stored-query admission and the rewrite scopes it to each
//! member's own `ehr_id`; no patient identifier reaches a node (§5.4.1, N33).
//!
//! ```
//! use ferrofed_eehrxf::patient_summary::{self, Section};
//! use ferrofed_eehrxf::reserved;
//!
//! let held = Section::Problems.definition()?;
//! assert!(reserved::reserves(held.name()));
//! assert_eq!(patient_summary::VERSION, held.version());
//! assert!(held.aql().contains("openEHR-EHR-EVALUATION.problem_diagnosis.v1"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![doc(test(attr(deny(warnings))))]

pub mod back_translation;
pub mod bundles;
pub mod discharge;
pub mod dispensations;
pub mod face;
pub mod imaging;
pub mod immunizations;
pub mod laboratory;
pub mod list;
pub mod lookup;
pub mod matching;
pub mod medication;
pub mod original;
pub mod patient_summary;
pub mod prescriptions;
pub mod receive;
pub mod report;
pub mod reserved;
pub mod section_query;
pub mod serving;
pub mod stated;
pub mod summary;
pub mod terminology;
pub mod transformation;
pub mod vaccination;
