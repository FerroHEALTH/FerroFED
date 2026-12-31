// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The patient summary's section queries, run over the members as one
//! request for the FHIR face (Regulation (EU) 2025/327 Annex II 2.1).
//!
//! Each section query is the gateway's own stored query
//! ([`ferrofed_eehrxf::patient_summary`]), the text the stored-query registry
//! lists under the reserved namespace at its one version (§12.7, N44), read
//! here from the code that defines it, so the face runs with or without
//! `[stored_queries]`. Every query is read and analysed as the ITS-REST
//! façade reads a stored query (§7.1), with the patient bound through
//! `$patient` and `$namespace` alone. The patient is localized, checked
//! against the consent pre-filter and resolved once, for the first query,
//! and every other query is planned over that resolution
//! ([`plan::over::retarget`]), so the identity services are asked once per
//! summary and every query reaches the same `{node, ehr_id}` pairs. Every
//! query passes the rewrite and the outbound identifier-hygiene gate, so no
//! patient identifier reaches a node (§5.4.1, N33). The queries are sent
//! together under one budget (§11.5), and the summary is complete only when
//! every one is: under all-or-nothing, a member that does not answer one of
//! them fails the whole summary, naming it (§11.3, §11.4).

pub(crate) mod access;
pub(crate) mod own;
pub(crate) mod written;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use ehds_logging::classify::{Queried, RootObject};
use ferrofed_eehrxf::patient_summary::Section;
use ferrofed_eehrxf::stated::differing;
use ferrofed_eehrxf::summary::once::ListedOnce;
use ferrofed_eehrxf::summary::{
    Answer, Covered, Elsewhere, Held, Organisation, Origin, SectionAnswers,
};
use ferrofed_engine::fanout::reader::RowReader;
use ferrofed_engine::fanout::{FanOutError, FederatedAnswer, Plan};
use ferrofed_registry::id::{EhrId, EndpointId, NodeId};
use ferrofed_registry::snapshot::RegistrySnapshot;
use http::StatusCode;
use openehr_base::prelude::ObjectVersionId;
use openehr_base::v1_3::base_types::identification::lexical::{
    composite_id_key, composite_ids_equal,
};
use openehr_federation::aql::{Analysis, ColumnSource, PatientQuery};
use openehr_federation::dedup::DedupMode;
use openehr_federation::outcome::{EndpointOutcome, ErrorDetail};
use openehr_federation::status::EndpointStatus;
use openehr_its::rest::generated::query::ResultSetRow;
use tokio::task::JoinSet;

use crate::facade::answer::{self, Failure};
use crate::facade::located::{Located, located};
use crate::facade::mapped::Answered;
use crate::facade::native::{self, Native};
use crate::facade::request::Arrived;
use crate::facade::summary::access::queried;
use crate::facade::summary::own::{Own, Wanted};
use crate::facade::{cells, follow_up, plan};
use crate::federation::Federation;
use crate::security::logged;

/// The operation an access record names for a patient summary.
pub(crate) const OPERATION: &str = "Patient/$summary";

/// The operation an access record names for the document list.
pub(crate) const LIST: &str = "DocumentReference";

/// The operation an access record names for the patient lookup.
pub(crate) const LOOKUP: &str = "Patient";

/// The operation an access record names for the immunisation search.
pub(crate) const IMMUNIZATIONS: &str = "Immunization";

/// The rows each endpoint answered one section query with, read before the
/// merge.
type Rows = Arc<Mutex<BTreeMap<EndpointId, Vec<ResultSetRow>>>>;

/// One planned section query: its section, its plan, the column sources of
/// its node rows, and where the rows each endpoint answered are kept.
type Planned = (Section, Plan, Vec<ColumnSource>, Rows);

/// One answered section query.
type Ran = (Section, FederatedAnswer, Vec<ColumnSource>, Rows);

/// One member endpoint the section queries were dispatched to, or that the
/// resolver could not answer for, and what it showed.
#[derive(Debug, Clone)]
pub(crate) struct Reached {
    /// The endpoint.
    pub(crate) endpoint: EndpointId,
    /// The member behind it.
    pub(crate) node: NodeId,
    /// The member's `system_id`, as the answer named it.
    pub(crate) system_id: Option<String>,
    /// Its status: `active` when it answered every query, and otherwise the
    /// status of the first query it did not answer (§11.1).
    pub(crate) status: EndpointStatus,
    /// The compositions it answered with, over every section.
    pub(crate) compositions: usize,
    /// The archetype roots of what it answered with, for the access log.
    pub(crate) objects: Vec<RootObject>,
}

/// What the section queries gathered from the members.
#[derive(Debug)]
pub(crate) struct Gathered {
    /// Each member endpoint the queries were dispatched to, and each the
    /// resolver could not answer for, in endpoint order: the origins of the
    /// summary.
    pub(crate) reached: Vec<Reached>,
    /// The origins as the document names them, in the same order.
    pub(crate) origins: Vec<Origin>,
    /// Per section, what each origin answered.
    pub(crate) sections: Vec<SectionAnswers>,
    /// The `{node, ehr_id}` pairs the patient resolved to, one per record.
    pub(crate) resolved: Vec<(NodeId, EhrId)>,
    /// The endpoints a request left the gateway for.
    pub(crate) sent: BTreeSet<EndpointId>,
    /// The ids the section queries constrain their data to.
    pub(crate) queried: Queried,
    /// The members whose consent pre-filter denial was set aside for an
    /// emergency purpose.
    pub(crate) set_aside: BTreeSet<NodeId>,
    /// The Query API endpoint of each member the consent pre-filter
    /// excluded, in endpoint order, where the deployment discloses it.
    pub(crate) excluded: Vec<EndpointId>,
    /// The members that serve the patient summary themselves, each with
    /// what its own endpoint answered, in endpoint order.
    pub(crate) natives: Vec<Native>,
    /// The Query API endpoint of each member the resolver could not answer
    /// for, in endpoint order.
    pub(crate) unresolved: Vec<EndpointId>,
    /// What each member answered the stored query of each category the
    /// gateway writes reports of, for a list that lists them, by category
    /// and then in endpoint order.
    pub(crate) written: written::Answers,
    /// The members that serve laboratory, discharge or imaging documents
    /// themselves, each with what its own endpoint answered, for a list
    /// that lists them, by kind and then in endpoint order.
    pub(crate) own: Vec<Own>,
}

impl Gathered {
    /// How many records of the patient `node` was asked for.
    pub(crate) fn records_at(&self, node: &NodeId) -> usize {
        self.resolved
            .iter()
            .filter(|(held, _)| held == node)
            .count()
    }

    /// The elements `node`'s own answers for its records of the patient state
    /// differently: its patient summaries, and the `Patient` its other
    /// documents were found by.
    pub(crate) fn differing_at(&self, node: &NodeId) -> Vec<&'static str> {
        let natives = self.natives.iter().filter(|held| held.chosen.node == *node);
        let own = self.own.iter().filter(|held| held.chosen.node == *node);
        let stated: Vec<_> = natives
            .filter_map(|native| match &native.answer {
                native::Answer::Document(document) => Some(document.stated()),
                _ => None,
            })
            .chain(own.map(|own| &own.stated))
            .collect();
        differing(&stated)
    }
}

/// Why the section queries give no summary.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Unsummarised {
    /// The request or a query was refused before anything was sent, or the
    /// fan-out failed on the gateway's side.
    #[error(transparent)]
    Failure(#[from] Failure),
    /// No member was asked, because the localizer did not answer (§14.1).
    #[error("no member was asked, because the localizer did not answer")]
    Unlocalized(ErrorDetail),
    /// The consent pre-filter excluded every member that might hold the
    /// patient, in a deployment that discloses it (N27a).
    #[error("the consent pre-filter excluded every member that might hold the patient")]
    Excluded,
    /// The gateway could not run the section queries, for a reason of its
    /// own that names no value.
    #[error("the section queries could not be run: {0}")]
    Internal(&'static str),
    /// No member holds the patient, or none may say so (§11.3), with what
    /// was gathered when a consent denial was set aside, which its access
    /// record names.
    #[error("no member holds a patient summary for this identifier")]
    NotFound(Option<Box<Gathered>>),
    /// Under all-or-nothing, a member did not answer a section query
    /// (§11.3, §11.4); the answer names each such member.
    #[error("the summary is incomplete: {}", named(silent))]
    Incomplete {
        /// The status the answer takes.
        status: StatusCode,
        /// Each endpoint that did not answer, with its §11.1 status.
        silent: Vec<(String, String)>,
        /// What was gathered, for the access record of the requests that
        /// left the gateway.
        gathered: Box<Gathered>,
    },
}

impl Unsummarised {
    /// Whether node selection left no member in scope for the patient, as
    /// for a patient no member holds (§11.2, §11.3).
    pub(crate) fn reaches_no_member(&self) -> bool {
        matches!(self, Self::Failure(Failure::NoDestination))
    }
}

/// The silent members `silent` names, each with its §11.1 status, for a
/// message.
pub(crate) fn named(silent: &[(String, String)]) -> String {
    silent
        .iter()
        .map(|(endpoint, status)| format!("{endpoint} ({status})"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a request gathers from the members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// The patient summary: every section query, and every member that
    /// serves the summary itself.
    Summary,
    /// The document list: the members that serve the summary themselves
    /// alone, since the summary the gateway writes is listed, never written.
    List,
    /// The patient lookup: the patient located over the members, and no
    /// member asked anything, since the answer is the `Patient` the identity
    /// binding holds.
    Lookup,
    /// The immunisation search: the written vaccination histories alone, so
    /// no member that serves the summary itself is asked.
    Immunizations,
}

/// Runs every section query over the members for the patient
/// `system`|`value`, as `arrived` asks, or, for `scope` [`Scope::List`] or
/// [`Scope::Lookup`], none of them; a lookup asks no member's own endpoint
/// either, and a list gathers the documents `listed` names.
///
/// # Errors
///
/// The [`Unsummarised`] that says why no summary can be written.
pub(crate) async fn gather(
    federation: Arc<Federation>,
    arrived: Arrived<'_>,
    (system, value): (&str, &str),
    (scope, listed): (Scope, Wanted),
) -> Result<Gathered, Unsummarised> {
    let logged = arrived.outbound.to_string();
    let held = located(&federation, &arrived, (system, value)).await?;
    let listed = if matches!(scope, Scope::List | Scope::Immunizations) {
        listed
    } else {
        Wanted::default()
    };
    let (own, written) = written::queried(
        &federation,
        &arrived,
        (&held, listed.laboratory, &listed.written),
        (system, value),
    )
    .await?;
    let own = own::asking(federation.snapshot(), &held, own, &listed);
    let Located {
        completion,
        mut targets,
        analyses,
        disclosed,
    } = held;
    let dispatched = targets.plan.dispatched().next().is_some();
    // NOTE: § The four identifiers, N33: a member asked at its own exchange-format endpoint by
    // its ehr_id is asked no section query, so its data are never in the mapped document too.
    let mut chosen = native::chosen(federation.snapshot(), &targets);
    // NOTE: §5.4.1, N33: a lookup is answered from the identity binding, so no request about
    // the patient leaves the gateway for a member.
    if matches!(scope, Scope::Lookup | Scope::Immunizations) {
        chosen.clear();
    }
    for member in &chosen {
        targets.plan = targets.plan.leaving_out(&member.via);
    }
    let withheld = targets.plan.withheld();
    let mut planned = Vec::with_capacity(analyses.len());
    let run: &[(Section, Analysis)] = if scope == Scope::Summary {
        &analyses
    } else {
        &[]
    };
    for (position, (section, analysis)) in run.iter().enumerate() {
        let (plan, sources) = if position == 0 {
            (targets.plan.clone(), targets.sources.clone())
        } else {
            plan::over::retarget(federation.snapshot(), &targets, patient_query(analysis)?)
                .map_err(Failure::Plan)?
        };
        let plan = answer::planning::planned(
            disclosed,
            plan,
            analysis,
            (completion, DedupMode::None, analysis.attributes()),
        );
        let rows: Rows = Arc::default();
        let read = Arc::clone(&rows);
        let plan = plan.reading(RowReader::new(move |endpoint, answered| {
            read.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(endpoint.clone(), answered.to_vec());
        }));
        planned.push((*section, plan, sources, rows));
    }
    let (answers, natives, own) = tokio::join!(
        fanned_out(&federation, &arrived, planned),
        native::asked(&federation, &arrived, chosen, Arc::clone(&withheld)),
        own::asked(&federation, &arrived, own, withheld)
    );
    let (answers, natives, own) = (answers?, natives?, own?);
    let mut status = StatusCode::OK;
    for (_, answer, _, _) in &answers {
        answer::fan_out::observed(&federation, answer);
        follow_up::observe(&federation, answer.seen(), &logged);
        let settled =
            answer::fan_out::settled(answer.status(), targets.resolution_failed, completion);
        if status == StatusCode::OK {
            status = settled;
        }
    }
    // NOTE: no specification governs this (§11.3 covers only an answered lookup): our own
    // design; a list asks no section query, so its failed resolution is settled here.
    let status = answer::fan_out::settled(status, targets.resolution_failed, completion);
    let status = native::settled(&natives, status, completion);
    let status = written::written_settled(&written, status, completion);
    let status = own::settled(&own, status, completion);
    let mut gathered = collected(&federation, &targets, &answers, &analyses)?;
    gathered.set_aside = targets.set_aside;
    gathered.unresolved = targets.unresolved;
    if disclosed {
        gathered.excluded = excluded(federation.snapshot(), &targets.denied);
    }
    for native in &natives {
        if native.answer.contact().left() {
            gathered.sent.insert(native.chosen.native.clone());
        }
    }
    gathered.natives = natives;
    written::kept(&mut gathered, written, own);
    concluded(gathered, status, (scope, dispatched))
}

/// The summary `gathered` gives, the section queries and the members' own
/// endpoints having settled on `status`: every silent member named when it
/// is not `200`, and no summary when no member holds the patient (§11.3).
/// A list, which asks no section query, holds the summary the gateway
/// writes when the plan `dispatched` to a member.
fn concluded(
    gathered: Gathered,
    status: StatusCode,
    (scope, dispatched): (Scope, bool),
) -> Result<Gathered, Unsummarised> {
    if status != StatusCode::OK {
        let queried = gathered
            .reached
            .iter()
            .map(|reached| (&reached.endpoint, reached.status));
        let asked = gathered
            .natives
            .iter()
            .map(|native| (&native.chosen.native, native.answer.status()));
        let own = gathered
            .own
            .iter()
            .map(|own| (&own.chosen.native, own.held.status()));
        let mut silent: Vec<(String, String)> = queried
            .chain(asked)
            .chain(own)
            .filter(|(_, status)| *status != EndpointStatus::Active)
            .map(|(endpoint, status)| (endpoint.as_str().to_owned(), status.as_str().to_owned()))
            .collect();
        for (member, answered) in gathered.written.values().flatten() {
            let endpoint = member.via.as_str();
            if let Answered::Silent { status, .. } = answered
                && !silent.iter().any(|(named, _)| named == endpoint)
            {
                silent.push((endpoint.to_owned(), status.as_str().to_owned()));
            }
        }
        for endpoint in &gathered.unresolved {
            if !silent.iter().any(|(named, _)| named == endpoint.as_str()) {
                silent.push((
                    endpoint.as_str().to_owned(),
                    EndpointStatus::NotResolved.as_str().to_owned(),
                ));
            }
        }
        return Err(Unsummarised::Incomplete {
            status,
            silent,
            gathered: Box::new(gathered),
        });
    }
    let holds = match scope {
        Scope::Summary => !gathered.reached.is_empty() || !gathered.natives.is_empty(),
        // NOTE: §11.3, §11.4: a list or a lookup naming a member the resolver could not answer
        // for is never the empty answer of a patient no member holds.
        Scope::Lookup => dispatched || !gathered.unresolved.is_empty(),
        Scope::List | Scope::Immunizations => {
            dispatched || !gathered.unresolved.is_empty() || !gathered.excluded.is_empty()
        }
    };
    if !holds {
        if scope == Scope::Summary && !gathered.excluded.is_empty() {
            return Err(Unsummarised::Excluded);
        }
        let set_aside = (!gathered.set_aside.is_empty()).then(|| Box::new(gathered));
        return Err(Unsummarised::NotFound(set_aside));
    }
    Ok(gathered)
}

/// The endpoint each member of `denied` would have been asked through, in
/// endpoint order.
fn excluded(snapshot: &RegistrySnapshot, denied: &BTreeSet<NodeId>) -> Vec<EndpointId> {
    let endpoints: BTreeSet<EndpointId> = denied
        .iter()
        .filter_map(|member| snapshot.asked_through(member))
        .map(|endpoint| endpoint.id().clone())
        .collect();
    endpoints.into_iter().collect()
}

/// The patient query of `analysis`, which every section query is.
pub(crate) fn patient_query(analysis: &Analysis) -> Result<&PatientQuery, Unsummarised> {
    match analysis {
        Analysis::Patient(query) => Ok(query),
        Analysis::Unscoped(_) => Err(Unsummarised::Internal("a section query names no patient")),
    }
}

/// Sends every `planned` query at once under the request's budget, and
/// returns the answers in section order.
async fn fanned_out(
    federation: &Arc<Federation>,
    arrived: &Arrived<'_>,
    planned: Vec<Planned>,
) -> Result<Vec<Ran>, Failure> {
    let budget = federation.budget();
    let mut tasks = JoinSet::new();
    let mut kept = BTreeMap::new();
    for (position, (section, plan, sources, rows)) in planned.into_iter().enumerate() {
        kept.insert(position, (section, sources, rows));
        let federation = Arc::clone(federation);
        let conveyance = arrived.conveyance.clone();
        let (started, outbound) = (arrived.started, arrived.outbound);
        tasks.spawn(async move {
            let answer = answer::fan_out::fanned_out(
                &federation,
                plan,
                budget,
                (started, &conveyance, outbound),
            )
            .await;
            (position, answer)
        });
    }
    let logged = arrived.outbound.to_string();
    let mut answered = BTreeMap::new();
    while let Some(joined) = tasks.join_next().await {
        let (position, answer) =
            joined.map_err(|joined| Failure::FanOut(FanOutError::Task(joined)))?;
        let answer = answer.map_err(|error| {
            logged::fan_out(&error, &logged);
            Failure::FanOut(error)
        })?;
        answered.insert(position, answer);
    }
    Ok(kept
        .into_iter()
        .filter_map(|(position, (section, sources, rows))| {
            answered
                .remove(&position)
                .map(|answer| (section, answer, sources, rows))
        })
        .collect())
}

/// Adds each endpoint of `unresolved`, which the resolver could not answer
/// for, to `reached` as `not-resolved`, so every section names it.
fn unresolved_into(
    snapshot: &RegistrySnapshot,
    unresolved: &[EndpointId],
    reached: &mut BTreeMap<EndpointId, Reached>,
) -> Result<(), Unsummarised> {
    // NOTE: §11.1, §11.3: a member the resolver could not answer for is named in every section,
    // so no section reads as complete without it.
    for endpoint in unresolved {
        let Some(node) = snapshot.endpoint(endpoint).map(|held| held.node().clone()) else {
            return Err(Unsummarised::Internal(
                "an unresolved endpoint is one the registry does not hold",
            ));
        };
        reached.entry(endpoint.clone()).or_insert_with(|| Reached {
            endpoint: endpoint.clone(),
            node,
            system_id: None,
            status: EndpointStatus::NotResolved,
            compositions: 0,
            objects: Vec::new(),
        });
    }
    Ok(())
}

/// What the `answers` gathered, over the pairs `targets` resolved, with each
/// endpoint the resolver could not answer for silent in every section.
fn collected(
    federation: &Federation,
    targets: &plan::Targets,
    answers: &[Ran],
    analyses: &[(Section, Analysis)],
) -> Result<Gathered, Unsummarised> {
    let snapshot = federation.snapshot();
    let mut dispatched: BTreeMap<EndpointId, Reached> = BTreeMap::new();
    let mut sent = BTreeSet::new();
    for (_, answer, _, _) in answers {
        for (endpoint, contact) in answer.contacts() {
            if contact.left() {
                sent.insert(endpoint.clone());
            }
            let Some(node) = snapshot.endpoint(endpoint).map(|held| held.node().clone()) else {
                return Err(Unsummarised::Internal(
                    "an answer names an endpoint the registry does not hold",
                ));
            };
            let record = answer
                .federation()
                .endpoints()
                .iter()
                .find(|record| record.id().as_str() == endpoint.as_str());
            let reached = dispatched
                .entry(endpoint.clone())
                .or_insert_with(|| Reached {
                    endpoint: endpoint.clone(),
                    node,
                    system_id: None,
                    status: EndpointStatus::Active,
                    compositions: 0,
                    objects: Vec::new(),
                });
            if let Some(record) = record {
                if reached.system_id.is_none() {
                    reached.system_id = record.system_id().map(str::to_owned);
                }
                if reached.status == EndpointStatus::Active {
                    reached.status = record.status();
                }
            }
        }
    }
    unresolved_into(snapshot, &targets.unresolved, &mut dispatched)?;
    let reached: Vec<Reached> = dispatched.into_values().collect();
    let origins = reached
        .iter()
        .map(|reached| Origin {
            endpoint: reached.endpoint.as_str().to_owned(),
            organisation: organisation(snapshot, &reached.node),
            records: targets.records_at(&reached.node).count(),
        })
        .collect();
    let mut gathered = Gathered {
        reached,
        origins,
        sections: Vec::with_capacity(answers.len()),
        resolved: targets.resolved.clone(),
        sent,
        queried: queried(analyses),
        set_aside: BTreeSet::new(),
        excluded: Vec::new(),
        natives: Vec::new(),
        unresolved: Vec::new(),
        written: written::Answers::new(),
        own: Vec::new(),
    };
    for ran in answers {
        let section = answered(ran, &mut gathered.reached);
        gathered.sections.push(section);
    }
    Ok(gathered)
}

/// What each origin of `reached` answered the one section query `ran`: its
/// compositions, each held once, how many of its rows could not be read, or
/// the §11.1 status it stayed silent with.
fn answered((section, answer, sources, rows): &Ran, reached: &mut [Reached]) -> SectionAnswers {
    let held = rows.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut answers = Vec::with_capacity(reached.len());
    let mut unread = BTreeMap::new();
    for (index, reached) in reached.iter_mut().enumerate() {
        let status = if reached.status == EndpointStatus::NotResolved {
            EndpointStatus::NotResolved
        } else {
            answer
                .federation()
                .endpoints()
                .iter()
                .find(|record| record.id().as_str() == reached.endpoint.as_str())
                .map_or(EndpointStatus::Excluded, EndpointOutcome::status)
        };
        if status != EndpointStatus::Active {
            let status = status.as_str().to_owned();
            answers.push((index, Answer::Silent { status }));
            continue;
        }
        let rows = held.get(&reached.endpoint).map_or(&[][..], Vec::as_slice);
        reached
            .objects
            .extend(cells::node_root_objects(rows, sources).0);
        let held = compositions(rows, sources);
        if held.len() < rows.len() {
            unread.insert(index, rows.len().saturating_sub(held.len()));
        }
        answers.push((index, Answer::Answered(held)));
    }
    let listed_once = once(&mut answers, reached);
    SectionAnswers {
        section: *section,
        answers,
        listed_once,
        unread,
    }
}

/// Leaves in `answers` one copy of each composition two or more origins of
/// `reached` answered with under one full version id, counts what each
/// origin keeps, and returns what it left out.
// NOTE: Federation Tier §10.3, BASE §"Composite Identifiers and Case": the kept copy is the one at the member whose `system_id`
// equals the uid's `creating_system_id` apart from case, else the lowest `endpoint_id`.
fn once(answers: &mut [(usize, Answer)], reached: &mut [Reached]) -> Vec<ListedOnce> {
    let mut holders: BTreeMap<String, (String, BTreeSet<usize>)> = BTreeMap::new();
    for (index, answer) in answers.iter() {
        let Answer::Answered(held) = answer else {
            continue;
        };
        for composition in held {
            let Some((key, creating)) = version_key(&composition.uid) else {
                continue;
            };
            holders
                .entry(key)
                .or_insert_with(|| (creating, BTreeSet::new()))
                .1
                .insert(*index);
        }
    }
    let mut keepers: BTreeMap<String, usize> = BTreeMap::new();
    let mut listed = Vec::new();
    for (key, (creating, holding)) in holders {
        if holding.len() < 2 {
            continue;
        }
        let originating = holding.iter().copied().find(|index| {
            reached
                .get(*index)
                .and_then(|reached| reached.system_id.as_deref())
                .is_some_and(|system| composite_ids_equal(system, &creating))
        });
        let Some(kept) = originating.or_else(|| holding.first().copied()) else {
            continue;
        };
        listed.push(ListedOnce {
            kept,
            dropped: holding.into_iter().filter(|index| *index != kept).collect(),
        });
        keepers.insert(key, kept);
    }
    for (index, answer) in answers.iter_mut() {
        if let Answer::Answered(held) = answer {
            held.retain(|composition| {
                version_key(&composition.uid)
                    .and_then(|(key, _)| keepers.get(&key))
                    .is_none_or(|kept| kept == index)
            });
            if let Some(reached) = reached.get_mut(*index) {
                reached.compositions = reached.compositions.saturating_add(held.len());
            }
        }
    }
    listed
}

/// The case-folded key of the version `uid` names and its
/// `creating_system_id`, when `uid` is an `OBJECT_VERSION_ID`.
fn version_key(uid: &str) -> Option<(String, String)> {
    // NOTE: a uid that is no OBJECT_VERSION_ID names no version to compare, so the composition
    // is legitimately no copy of another and stays listed.
    let version = ObjectVersionId::new(uid).ok()?;
    Some((
        composite_id_key(version.value()),
        version.creating_system_id_str().to_owned(),
    ))
}

/// The compositions of `rows`, each read from the composition, uid and
/// template id columns `sources` places in a node row, with the
/// attestations of a fourth column when the query selects one. A row that
/// lacks one of the three gives none, which the caller counts.
pub(crate) fn compositions(rows: &[ResultSetRow], sources: &[ColumnSource]) -> Vec<Held> {
    let node = |column: usize| match sources.get(column) {
        Some(ColumnSource::Node(index)) => Some(*index),
        _ => None,
    };
    let (Some(composition), Some(uid), Some(template)) = (node(0), node(1), node(2)) else {
        return Vec::new();
    };
    let attestations = node(3);
    rows.iter()
        .filter_map(|row| {
            // NOTE: AQL §SELECT; a row without its composition, uid or template id holds
            // nothing a mapping can be chosen for, so it is legitimately no composition.
            Some(Held {
                composition: cells::json(row, composition)?,
                uid: cells::text(row, uid)?.to_owned(),
                template: cells::text(row, template)?.to_owned(),
                // NOTE: openEHR RM Common ORIGINAL_VERSION.attestations is 0..1; a version with
                // none legitimately has no cell, so the composition is kept with none.
                attestations: attestations.and_then(|column| cells::json(row, column)),
            })
        })
        .collect()
}

/// The compositions of `rows` of a described query
/// ([`ferrofed_eehrxf::section_query::described`]): the uid and template id
/// columns `sources` places first, then the context's start and end time,
/// the language and the territory, then the attestations when the query
/// selects them. Each composition holds only those values, at the paths the
/// document list's entry reads them from, since the list reads no more of
/// it; a read asks the member for the whole composition.
#[expect(
    clippy::expect_used,
    reason = "a struct of text fields always serializes to JSON"
)]
pub(crate) fn described(rows: &[ResultSetRow], sources: &[ColumnSource]) -> Vec<Held> {
    let node = |column: usize| match sources.get(column) {
        Some(ColumnSource::Node(index)) => Some(*index),
        _ => None,
    };
    let (Some(uid), Some(template)) = (node(0), node(1)) else {
        return Vec::new();
    };
    let [start, end, language, territory] = [node(2), node(3), node(4), node(5)];
    let attestations = node(6);
    rows.iter()
        .filter_map(|row| {
            // NOTE: AQL §SELECT; a row without its uid or template id holds nothing a mapping can
            // be chosen for, so it is legitimately no composition.
            let uid = cells::text(row, uid)?.to_owned();
            let text = |column: Option<usize>| column.and_then(|column| cells::text(row, column));
            let (start, end) = (text(start), text(end));
            let composition = Described {
                uid: Valued { value: &uid },
                context: (start.is_some() || end.is_some()).then_some(Context {
                    start_time: start.map(|value| Valued { value }),
                    end_time: end.map(|value| Valued { value }),
                }),
                language: text(language).map(|code_string| Coded { code_string }),
                territory: text(territory).map(|code_string| Coded { code_string }),
            };
            Some(Held {
                composition: serde_json::to_string(&composition)
                    .expect("a composition of four text values should serialize"),
                uid,
                template: cells::text(row, template)?.to_owned(),
                // NOTE: openEHR RM Common ORIGINAL_VERSION.attestations is 0..1; a version with
                // none legitimately has no cell, so the composition is kept with none.
                attestations: attestations.and_then(|column| cells::json(row, column)),
            })
        })
        .collect()
}

/// What a described query answers of a composition, at the paths of its
/// canonical JSON (openEHR RM 1.1.0 `COMPOSITION`).
#[derive(serde::Serialize)]
struct Described<'a> {
    uid: Valued<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<Context<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<Coded<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    territory: Option<Coded<'a>>,
}

/// An `EVENT_CONTEXT`'s start and end time.
#[derive(serde::Serialize)]
struct Context<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    start_time: Option<Valued<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_time: Option<Valued<'a>>,
}

/// A value under `value`, such as an `OBJECT_VERSION_ID` or a `DV_DATE_TIME`.
#[derive(serde::Serialize)]
struct Valued<'a> {
    value: &'a str,
}

/// A `CODE_PHRASE`'s `code_string`.
#[derive(serde::Serialize)]
struct Coded<'a> {
    code_string: &'a str,
}

/// The organisation that holds `node`'s data, as the registry names it.
pub(crate) fn organisation(snapshot: &RegistrySnapshot, node: &NodeId) -> Organisation {
    let held = snapshot
        .node(node)
        .and_then(|node| snapshot.organisation(node.organisation()));
    Organisation {
        id: held.map_or_else(
            || node.as_str().to_owned(),
            |held| held.id().as_str().to_owned(),
        ),
        name: held.and_then(|held| held.name().map(str::to_owned)),
        identifiers: held.map_or_default(|held| {
            held.identifiers()
                .iter()
                .map(|identifier| {
                    (
                        identifier.system().to_owned(),
                        identifier.value().to_owned(),
                    )
                })
                .collect()
        }),
    }
}

/// The members `gathered` asked at their own endpoint, and each the consent
/// pre-filter excluded, as the document names them.
pub(crate) fn elsewhere(snapshot: &RegistrySnapshot, gathered: &Gathered) -> Vec<Elsewhere> {
    let excluded = gathered.excluded.iter().filter_map(|endpoint| {
        Some(Elsewhere {
            endpoint: endpoint.as_str().to_owned(),
            organisation: organisation(snapshot, snapshot.endpoint(endpoint)?.node()),
            answer: Covered::Silent {
                status: EndpointStatus::ConsentDenied.as_str().to_owned(),
            },
            differing: Vec::new(),
        })
    });
    gathered
        .natives
        .iter()
        .map(|native| Elsewhere {
            endpoint: native.chosen.native.as_str().to_owned(),
            organisation: organisation(snapshot, &native.chosen.node),
            answer: match &native.answer {
                native::Answer::Document(_) => Covered::Document,
                native::Answer::Unread(ferrofed_engine::single_node::native::Answer::Absent) => {
                    Covered::Absent
                }
                silent => Covered::Silent {
                    status: silent.status().as_str().to_owned(),
                },
            },
            differing: gathered.differing_at(&native.chosen.node),
        })
        .chain(excluded)
        .collect()
}
