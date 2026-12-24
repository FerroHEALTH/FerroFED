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
            .flat_map(|declared| targets.records_at(declared.node()));
        let (node, columns) = asked_over(query, held)?;
        sources.get_or_insert(columns);
        Ok::<_, TargetsError>(node)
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
        let (node, columns) = asked_over(query, at.get(endpoint).into_iter())?;
        sources.get_or_insert(columns);
        Ok::<_, TargetsError>(node)
    })?;
    Ok((plan, sources.unwrap_or_default()))
}

/// The one node query that asks `query` over every record of `ehr_ids`, with
/// its column sources (§7.1).
///
/// # Errors
///
/// [`TargetsError::Unbound`] when there is no record to ask it of.
pub(super) fn asked_over<'a>(
    query: &PatientQuery,
    ehr_ids: impl Iterator<Item = &'a EhrId>,
) -> Result<(NodeQuery, Vec<ColumnSource>), TargetsError> {
    let ids: Vec<_> = ehr_ids.map(EhrId::hier_object_id).collect();
    let (first, others) = ids.split_first().ok_or(TargetsError::Unbound)?;
    let node = query.for_node_with(first, others);
    let scoped = ids
        .iter()
        .fold(sent(&node), |scoped, id| scoped.with_scope(id));
    Ok((scoped, node.columns().to_vec()))
}
