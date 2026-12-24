// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `meta.federation`: everything the specification adds to an ITS-REST
//! `RESULT_SET`, under one unprefixed member (§9.1, N17, CP-35).

use std::collections::BTreeSet;

use serde::de::Deserializer;
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

use crate::error::WireError;
use crate::id::EndpointId;
use crate::object::{Extra, Members};
use crate::outcome::{EndpointOutcome, optional_entry};
use crate::status::EndpointStatus;

/// The effective timeout budget of one request, `meta.federation.timeout`
/// (§11.5, N38).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeoutBudget {
    /// The budget for one node's request, in milliseconds.
    pub per_node_ms: Option<u64>,
    /// The budget for the whole fan-out, in milliseconds.
    pub overall_ms: Option<u64>,
    /// The completion policy the budget applies under.
    pub policy: Option<String>,
    /// The members this type does not model.
    pub extra: Extra,
}

plain_record!(TimeoutBudget, "timeout", {
    per_node_ms: optional,
    overall_ms: optional,
    policy: optional,
});

/// The deduplication applied to one result set, `meta.federation.dedup`
/// (§10, N15, N36).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DedupRecord {
    /// The mode applied; `none` is the default.
    pub mode: Option<String>,
    /// The rows the mode suppressed.
    pub suppressed_rows: Option<u64>,
    /// The endpoints whose copies were dropped (§10.3, N36), so a client can
    /// tell that a write it issues will not update them.
    pub suppressed_endpoints: Option<Vec<EndpointId>>,
    /// The members this type does not model.
    pub extra: Extra,
}

plain_record!(DedupRecord, "dedup", {
    mode: optional,
    suppressed_rows: optional,
    suppressed_endpoints: optional,
});

/// What the order of the rows leaves unproven, `meta.federation.order`.
///
/// It is present only when a node wrote times without an offset, the registry
/// declares no time zone for it, and rows of the answer could stand in
/// another order for that reason. No specification governs the member: our
/// own design (§9.1 leaves `meta.federation` open).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderRecord {
    /// The endpoints whose times the order depends on.
    pub endpoints: Option<Vec<EndpointId>>,
    /// Whether a row the `LIMIT` or the `OFFSET` left out may belong to the
    /// answer in place of one it holds, which clears `complete`.
    pub cut_uncertain: Option<bool>,
    /// What is uncertain, in words.
    pub error: Option<String>,
    /// The members this type does not model.
    pub extra: Extra,
}

plain_record!(OrderRecord, "order", {
    endpoints: optional,
    cut_uncertain: optional,
    error: optional,
});

/// The name of the [`OrderRecord`] member.
const ORDER: &str = "order";

/// The `meta.federation` object (§9.1, §9.5, §9.5.1, §11.4).
///
/// `row_endpoints` attributes each row to the endpoints that contributed it
/// (§9.5.1, N45). It starts empty, the value of an answer with no rows, and
/// [`FederationMeta::with_row_endpoints`] sets it; every value is an endpoint
/// the record reports, and each entry lists its endpoints once, in the order
/// of `endpoints`. Its alignment with `rows` is checked where the two meet
/// ([`crate::envelope::aligned`]).
///
/// `complete` is never set by hand: it is true exactly when every in-scope
/// endpoint reached `active` (§11.4, N37), so it is derived from the
/// outcomes, and a reader refuses an envelope whose declared value disagrees.
/// An endpoint reported `excluded` or `not-localized` was never in scope and
/// does not clear it. An answer whose `LIMIT` may have left out a row that
/// belongs in it ([`OrderRecord::cut_uncertain`]) is not complete either
/// (our own design: §11.4 has `complete` `true` "only when" every in-scope
/// node reached `active`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FederationMeta {
    endpoints: Vec<EndpointOutcome>,
    row_endpoints: RowEndpoints,
    timeout: Option<TimeoutBudget>,
    dedup: Option<DedupRecord>,
    order: Option<OrderRecord>,
    extra: Extra,
}

impl FederationMeta {
    /// The member names this type models, as the schema spells them.
    pub const MEMBERS: &[&str] = &["complete", "endpoints", "row_endpoints", "timeout", "dedup"];

    /// The federation record of a query whose endpoints ended as `endpoints`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError::DuplicateEndpoint`] when two outcomes name the
    /// same endpoint (N16: every in-scope node appears with a status).
    pub fn new(endpoints: Vec<EndpointOutcome>) -> Result<Self, WireError> {
        let mut seen = BTreeSet::new();
        for outcome in &endpoints {
            if !seen.insert(outcome.id()) {
                return Err(WireError::DuplicateEndpoint {
                    id: outcome.id().as_str().to_owned(),
                });
            }
        }
        Ok(Self {
            endpoints,
            row_endpoints: RowEndpoints::default(),
            timeout: None,
            dedup: None,
            order: None,
            extra: Extra::default(),
        })
    }

    /// Attributes each row of the answer to the endpoints in `rows`, one entry
    /// per row in row order (§9.5.1, N45).
    ///
    /// An entry may list its endpoints in any order and more than once: each
    /// is kept once, in the order of [`FederationMeta::endpoints`], which is
    /// the order §9.5.1 gives a row several endpoints contributed.
    ///
    /// # Errors
    ///
    /// Returns [`WireError::RowWithoutEndpoint`] for an entry that lists no
    /// endpoint, and [`WireError::RowEndpointUnreported`] for one that names
    /// an endpoint the record does not report.
    pub fn with_row_endpoints<R, I, S>(mut self, rows: R) -> Result<Self, WireError>
    where
        R: IntoIterator<Item = I>,
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let rows = rows.into_iter();
        let (expected, _) = rows.size_hint();
        let mut attributed = RowEndpoints {
            positions: Vec::with_capacity(expected),
            ends: Vec::with_capacity(expected),
        };
        for (row, entry) in rows.enumerate() {
            let start = attributed.positions.len();
            let mut ordered = true;
            let mut previous = None;
            for id in entry {
                let position = self.position(row, id.as_ref())?;
                if previous.is_some_and(|before| before >= position) {
                    ordered = false;
                }
                previous = Some(position);
                attributed.positions.push(position);
            }
            if attributed.positions.len() == start {
                return Err(WireError::RowWithoutEndpoint { row });
            }
            if !ordered {
                let mut entry = attributed.positions.split_off(start);
                entry.sort_unstable();
                entry.dedup();
                attributed.positions.extend(entry);
            }
            attributed.ends.push(attributed.positions.len());
        }
        self.row_endpoints = attributed;
        Ok(self)
    }

    /// Drops the per-row attribution, for an answer that returns no rows
    /// after all (§9.5.1: `[]` when no rows are returned).
    pub fn clear_row_endpoints(&mut self) {
        self.row_endpoints = RowEndpoints::default();
    }

    /// The position of `id` in `endpoints`, for the entry of row `row`.
    fn position(&self, row: usize, id: &str) -> Result<usize, WireError> {
        self.endpoints
            .iter()
            .position(|outcome| outcome.id().as_str() == id)
            .ok_or_else(|| WireError::RowEndpointUnreported {
                row,
                id: id.to_owned(),
            })
    }

    /// Sets the effective timeout budget, which the envelope SHOULD carry
    /// (§11.5).
    #[must_use]
    pub fn with_timeout(mut self, timeout: TimeoutBudget) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Sets the deduplication record.
    #[must_use]
    pub fn with_dedup(mut self, dedup: DedupRecord) -> Self {
        self.dedup = Some(dedup);
        self
    }

    /// Sets what the order of the rows leaves unproven.
    #[must_use]
    pub fn with_order(mut self, order: OrderRecord) -> Self {
        self.order = Some(order);
        self
    }

    /// What the order of the rows leaves unproven, if anything.
    #[must_use]
    pub fn order(&self) -> Option<&OrderRecord> {
        self.order.as_ref()
    }

    /// Whether every in-scope endpoint reached `active` (§11.4, N37) and no
    /// row can be missing from a `LIMIT` for the order's sake.
    #[must_use]
    pub fn complete(&self) -> bool {
        let cut_certain = self
            .order
            .as_ref()
            .is_none_or(|order| order.cut_uncertain != Some(true));
        cut_certain
            && self
                .endpoints
                .iter()
                .map(EndpointOutcome::status)
                .filter(|status| status.is_in_scope())
                .all(|status| status == EndpointStatus::Active)
    }

    /// The per-endpoint record, in the order the gateway reported it.
    #[must_use]
    pub fn endpoints(&self) -> &[EndpointOutcome] {
        &self.endpoints
    }

    /// The endpoints that contributed each row, one entry per row in row
    /// order (§9.5.1, N45); empty for an answer with no rows.
    #[must_use]
    pub fn row_endpoints(&self) -> Vec<Vec<EndpointId>> {
        self.row_endpoints
            .rows()
            .map(|positions| {
                positions
                    .iter()
                    .filter_map(|position| self.endpoints.get(*position))
                    .map(|outcome| outcome.id().clone())
                    .collect()
            })
            .collect()
    }

    /// How many rows `row_endpoints` attributes.
    #[must_use]
    pub fn attributed_rows(&self) -> usize {
        self.row_endpoints.ends.len()
    }

    /// The effective timeout budget, if reported.
    #[must_use]
    pub fn timeout(&self) -> Option<&TimeoutBudget> {
        self.timeout.as_ref()
    }

    /// The deduplication record, if reported.
    #[must_use]
    pub fn dedup(&self) -> Option<&DedupRecord> {
        self.dedup.as_ref()
    }

    /// The members this type does not model.
    #[must_use]
    pub fn extra(&self) -> &Extra {
        &self.extra
    }

    /// The members this type does not model, for the federation-level
    /// diagnostics a deployment adds (§11.6.4, §14.1).
    pub fn extra_mut(&mut self) -> &mut Extra {
        &mut self.extra
    }
}

impl Serialize for FederationMeta {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("complete", &self.complete())?;
        map.serialize_entry("endpoints", &self.endpoints)?;
        map.serialize_entry(
            "row_endpoints",
            &Attribution {
                rows: &self.row_endpoints,
                endpoints: &self.endpoints,
            },
        )?;
        optional_entry(&mut map, "timeout", self.timeout.as_ref())?;
        optional_entry(&mut map, "dedup", self.dedup.as_ref())?;
        optional_entry(&mut map, ORDER, self.order.as_ref())?;
        self.extra.write(&mut map, "federation", Self::MEMBERS)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for FederationMeta {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut members = Members::read("federation", deserializer)?;
        read_meta(&mut members)
            .map(|mut meta| {
                meta.extra = members.into_extra();
                meta
            })
            .map_err(serde::de::Error::custom)
    }
}

/// The per-row attribution of `meta.federation.row_endpoints[]`, flat: the
/// positions in `endpoints` of every row's contributors in row order, and
/// where each row's run ends, so an answer of any size takes two buffers
/// (no specification governs the layout: our own design).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct RowEndpoints {
    positions: Vec<usize>,
    ends: Vec<usize>,
}

impl RowEndpoints {
    /// Each row's positions in `endpoints`, in row order.
    #[expect(
        clippy::expect_used,
        reason = "with_row_endpoints pushes each end as positions.len() after the row's positions, so the ends rise and none passes the buffer"
    )]
    fn rows(&self) -> impl Iterator<Item = &[usize]> {
        let starts = std::iter::once(0).chain(self.ends.iter().copied());
        starts.zip(self.ends.iter().copied()).map(|(start, end)| {
            self.positions
                .get(start..end)
                .expect("each run should lie inside the positions it was cut from")
        })
    }
}

/// `row_endpoints` as the wire spells it: an array per row of endpoint ids.
struct Attribution<'a> {
    rows: &'a RowEndpoints,
    endpoints: &'a [EndpointOutcome],
}

impl Serialize for Attribution<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.rows.rows().map(|positions| Row {
            positions,
            endpoints: self.endpoints,
        }))
    }
}

/// One row's entry of `row_endpoints`.
struct Row<'a> {
    positions: &'a [usize],
    endpoints: &'a [EndpointOutcome],
}

impl Serialize for Row<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            self.positions
                .iter()
                .filter_map(|position| self.endpoints.get(*position))
                .map(EndpointOutcome::id),
        )
    }
}

fn read_meta(members: &mut Members) -> Result<FederationMeta, WireError> {
    let declared: bool = members.required("complete")?;
    let mut meta = FederationMeta::new(members.required("endpoints")?)?;
    let rows: Vec<Vec<EndpointId>> = members.required("row_endpoints")?;
    let normalised = meta.clone().with_row_endpoints(&rows)?;
    // NOTE: §9.5.1, every contributor once in the order of `endpoints[]`; a reader refuses
    // another spelling, since the normalising constructor would otherwise hide it.
    if let Some(row) = rows
        .iter()
        .zip(normalised.row_endpoints())
        .position(|(sent, kept)| *sent != kept)
    {
        return Err(WireError::RowEndpointOrder { row });
    }
    meta.row_endpoints = normalised.row_endpoints;
    meta.timeout = members.optional("timeout")?;
    meta.dedup = members.optional("dedup")?;
    meta.order = members.optional(ORDER)?;
    let derived = meta.complete();
    if declared != derived {
        return Err(WireError::CompleteMismatch { declared, derived });
    }
    Ok(meta)
}
