// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The resolution of a read by subject at its candidates, and the one member
//! that holds the subject's EHR (§5.2, §12.5.2).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use ferrofed_engine::conveyance::Conveyance;
use ferrofed_identity::role::behalf::OnBehalfOf;
use ferrofed_identity::role::patient::PatientRef;
use ferrofed_identity::role::resolver::Resolution;
use ferrofed_registry::id::{EhrId, EndpointId, NodeId};
use ferrofed_registry::records::Records;
use ferrofed_registry::snapshot::Endpoint;

use crate::facade::subject::unserved::Unserved;
use crate::federation::Federation;
use crate::health::dependencies;

/// What the cross-reference said about each candidate.
#[derive(Debug)]
pub(super) struct Resolved<'a> {
    /// The candidates that know the subject, with its records there, or none
    /// where the cross-reference names a former one.
    pub(super) holders: Vec<(&'a Endpoint, Option<Records>)>,
    /// The candidates the cross-reference could not answer for.
    silent: Vec<EndpointId>,
    /// The candidates the consent pre-filter denied, never resolved or
    /// contacted (N27a), in a deployment that discloses consent exclusions.
    denied: Vec<EndpointId>,
}

impl<'a> Resolved<'a> {
    /// Every record of the subject at every candidate that knows it, with
    /// its endpoint.
    pub(super) fn pairs(&self) -> Vec<(&'a Endpoint, EhrId)> {
        self.holders
            .iter()
            .flat_map(|(endpoint, records)| {
                records
                    .iter()
                    .flat_map(Records::iter)
                    .map(|ehr_id| (*endpoint, ehr_id.clone()))
            })
            .collect()
    }

    /// The one endpoint that holds the subject's EHR, with the `ehr_id` of
    /// its one record there.
    ///
    /// Two holders are a `400` whatever the others answered (N41). Otherwise a
    /// candidate the cross-reference could not answer for may hold it too,
    /// so neither one holder nor none is an answer then (§11.5). A candidate
    /// the consent pre-filter denied was never asked, so with no holder among
    /// the others the answer names the denial and never claims no EHR exists
    /// (N27a); with one holder among them, that holder answers.
    ///
    /// # Errors
    ///
    /// Returns [`Unserved::Several`], [`Unserved::Unresolved`],
    /// [`Unserved::ConsentDenied`], [`Unserved::Nowhere`], or
    /// [`Unserved::Records`] when it holds several records or a former one.
    pub(super) fn settled(self) -> Result<(&'a Endpoint, EhrId), Unserved> {
        let Self {
            mut holders,
            silent,
            denied,
        } = self;
        if holders.len() > 1 {
            // NOTE: §12.5.2, N41: the gateway never breaks a tie by where the patient
            // resolved, so several holders are listed for an explicit target and none is chosen.
            let endpoints = holders
                .iter()
                .map(|(endpoint, _)| endpoint.id().clone())
                .collect();
            return Err(Unserved::Several(endpoints));
        }
        if !silent.is_empty() {
            return Err(Unserved::Unresolved(silent));
        }
        if holders.is_empty() && !denied.is_empty() {
            return Err(Unserved::ConsentDenied(denied));
        }
        // NOTE: ITS-REST 1.1.0 answers 404 for a subject with no EHR; this is
        // one EHR resource, never the §11.3 result set, so §11.3's 200 does not apply.
        let (endpoint, records) = holders.pop().ok_or(Unserved::Nowhere)?;
        match records.as_ref().and_then(Records::current) {
            Some(ehr_id) => Ok((endpoint, ehr_id.clone())),
            None => Err(Unserved::Records(endpoint.id().clone())),
        }
    }
}

/// The subject a read names, the members the consent pre-filter denied, and
/// whom the read is on behalf of.
pub(super) type Unbound<'r> = (
    &'r PatientRef,
    &'r BTreeSet<NodeId>,
    (&'r OnBehalfOf, &'r Conveyance),
);

/// Resolves `patient` at every endpoint of `candidates` on behalf of
/// `on_behalf` before `deadline`, except where the consent pre-filter
/// `denied` the member and the request on behalf of `conveyance` is served
/// disclosing consent exclusions ([`Federation::discloses_consent_to`]).
///
/// Without a cross-reference service, every candidate is unanswered: the
/// gateway fails closed, as a federated query does. Where the request is not
/// served disclosing consent exclusions, a denied member is resolved with the
/// others and is never a holder, so it is answered for as a member that does
/// not know the subject, or as one the cross-reference could not answer for.
pub(super) async fn resolve<'a>(
    federation: &Federation,
    candidates: Vec<&'a Endpoint>,
    (patient, denied, (on_behalf, conveyance)): Unbound<'_>,
    deadline: Instant,
) -> Resolved<'a> {
    let disclosed = federation.discloses_consent_to(conveyance);
    let (refused, candidates): (Vec<&Endpoint>, Vec<&Endpoint>) = candidates
        .into_iter()
        .partition(|endpoint| disclosed && denied.contains(endpoint.node()));
    let members: Vec<NodeId> = candidates
        .iter()
        .map(|endpoint| endpoint.node().clone())
        .collect();
    let mut answers = match federation.resolver() {
        Some(resolver) if !members.is_empty() => {
            resolver
                .resolve(patient, &members, on_behalf, deadline)
                .await
        }
        Some(_) | None => BTreeMap::new(),
    };
    if let Some(observed) = dependencies::of_resolutions(&answers) {
        federation.dependencies().resolver(observed);
    }
    let mut resolved = Resolved {
        holders: Vec::new(),
        silent: Vec::new(),
        denied: refused
            .iter()
            .map(|endpoint| endpoint.id().clone())
            .collect(),
    };
    for endpoint in candidates {
        match answers.remove(endpoint.node()) {
            Some(Resolution::Resolved(records)) if !denied.contains(endpoint.node()) => {
                resolved.holders.push((endpoint, Some(records)));
            }
            Some(Resolution::Former) if !denied.contains(endpoint.node()) => {
                resolved.holders.push((endpoint, None));
            }
            Some(Resolution::Resolved(_) | Resolution::Former | Resolution::Unknown) => {}
            Some(Resolution::Unavailable(_)) | None => {
                resolved.silent.push(endpoint.id().clone());
            }
        }
    }
    resolved
}

#[cfg(test)]
mod tests {
    use super::Resolved;
    use crate::facade::subject::unserved::Unserved;
    use ferrofed_registry::id::EndpointId;

    fn endpoint(id: &str) -> EndpointId {
        EndpointId::new(id).unwrap()
    }

    #[test]
    fn nothing_resolved_and_nothing_silent_is_nowhere() {
        let resolved = Resolved {
            holders: Vec::new(),
            silent: Vec::new(),
            denied: Vec::new(),
        };
        assert!(matches!(resolved.settled(), Err(Unserved::Nowhere)));
    }

    #[test]
    fn a_silent_candidate_leaves_the_holder_unknown() {
        let resolved = Resolved {
            holders: Vec::new(),
            silent: vec![endpoint("node-b-pub")],
            denied: Vec::new(),
        };
        assert!(matches!(resolved.settled(), Err(Unserved::Unresolved(_))));
    }

    #[test]
    fn denied_candidates_and_no_holder_is_consent_denied() {
        let resolved = Resolved {
            holders: Vec::new(),
            silent: Vec::new(),
            denied: vec![endpoint("node-b-pub")],
        };
        assert!(matches!(
            resolved.settled(),
            Err(Unserved::ConsentDenied(ref endpoints)) if endpoints == &[endpoint("node-b-pub")]
        ));
    }
}
