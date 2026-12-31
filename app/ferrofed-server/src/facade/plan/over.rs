// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! One resolution put to several queries: the node query that asks over the
//! records the patient resolved to, and a plan asked another query (§7.1).

use std::collections::BTreeMap;

use ferrofed_engine::dispatch::NodeQuery;
use ferrofed_engine::fanout::Plan;
use ferrofed_registry::id::{EhrId, EndpointId};
use ferrofed_registry::snapshot::RegistrySnapshot;
use openehr_federation::aql::{ColumnSource, PatientQuery};

use super::{Targets, TargetsError, sent};

/// The plan and the column sources of `query`, another query over the
/// patient `targets` resolved, over `snapshot`.
///
/// One resolution serves every query over the same patient: each endpoint
/// `targets` dispatches to is asked `query` scoped to every `ehr_id` the
/// patient resolved to at its member, every other status stays as
/// `targets` settled it, and the identifiers the resolution consumed stay
/// withheld from every request (§7.1, §5.4.1, N33).
///
/// # Errors
///
/// [`TargetsError::Unbound`] for a dispatched endpoint whose member the
/// resolution bound no `ehr_id` at.
pub fn retarget(
    snapshot: &RegistrySnapshot,
    targets: &Targets,
    query: &PatientQuery,
) -> Result<(Plan, Vec<ColumnSource>), TargetsError> {
    let mut sources = None;
    let plan = targets.plan.clone().requerying(|endpoint, _| {
        let held = snapshot
            .endpoint(endpoint)
            .into_iter()
            .flat_map(|declared| {
                let node = declared.node();
                targets
                    .records_at(node)
                    .map(move |ehr_id| (ehr_id, targets.is_former(node, ehr_id)))
            });
        asked_over(query, held, &mut sources)
    })?;
    Ok((plan, sources.unwrap_or_default()))
}

/// The plan and the column sources of `query` over the one record `at`
/// names for each endpoint, every other endpoint `targets` dispatches to
/// left out: as [`retarget`], for a question whose answer must say which
/// record it is about.
///
/// # Errors
///
/// None but those of [`retarget`].
pub(crate) fn retarget_at(
    snapshot: &RegistrySnapshot,
    targets: &Targets,
    query: &PatientQuery,
    at: &BTreeMap<EndpointId, EhrId>,
) -> Result<(Plan, Vec<ColumnSource>), TargetsError> {
    let mut plan = targets.plan.clone();
    for endpoint in targets.plan.dispatched() {
        if !at.contains_key(endpoint) {
            plan = plan.leaving_out(endpoint);
        }
    }
    let mut sources = None;
    let plan = plan.requerying(|endpoint, _| {
        let held = at.get(endpoint).into_iter().map(|ehr_id| {
            let former = snapshot
                .endpoint(endpoint)
                .is_some_and(|declared| targets.is_former(declared.node(), ehr_id));
            (ehr_id, former)
        });
        asked_over(query, held, &mut sources)
    })?;
    Ok((plan, sources.unwrap_or_default()))
}

/// The one node query that asks `query` over every record of `ehr_ids`
/// (§7.1), each with whether it is a former one, its column sources left in `sources` when none are there yet.
///
/// # Errors
///
/// [`TargetsError::Unbound`] when there is no record to ask it of.
pub(super) fn asked_over<'a>(
    query: &PatientQuery,
    ehr_ids: impl Iterator<Item = (&'a EhrId, bool)>,
    sources: &mut Option<Vec<ColumnSource>>,
) -> Result<NodeQuery, TargetsError> {
    let mut held = ehr_ids.map(|(ehr_id, former)| (ehr_id.hier_object_id(), former));
    let first = held.next().ok_or(TargetsError::Unbound)?;
    let rest: Vec<_> = held.collect();
    let others: Vec<_> = rest.iter().map(|(id, _)| *id).collect();
    let node = query.for_node_with(first.0, &others);
    sources.get_or_insert_with(|| node.columns().to_vec());
    Ok(std::iter::once(first)
        .chain(rest)
        .fold(sent(&node), |scoped, (id, former)| {
            if former {
                scoped.with_former_scope(id)
            } else {
                scoped.with_scope(id)
            }
        }))
}
