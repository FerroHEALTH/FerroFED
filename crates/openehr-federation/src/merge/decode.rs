// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A node's rows as the Tier comparator reads them: the `ORDER BY` keys,
//! the tie-break, the `DISTINCT` tuple and the version uid, decoded once per
//! row (§11.6.1, N13, §10.2).

use std::sync::Arc;

use jiff::tz::TimeZone;
use openehr_base::v1_3::base_types::identification::lexical::composite_id_key;
use openehr_base::v1_3::base_types::identification::object_version_id::ObjectVersionId;
use openehr_its::rest::generated::query::ResultSetRow;

use super::Disagreement;
use super::cell::{self, Cell, canonical, decode, decode_date};
use super::place::in_zone;
use crate::order::{ResultOrder, SortColumn};

/// One row as the comparator reads it.
#[derive(Debug)]
pub(super) struct Decoded {
    pub(super) keys: Vec<Cell>,
    pub(super) tie: Vec<Cell>,
    pub(super) distinct: Vec<Cell>,
    pub(super) version: Option<ObjectVersionId>,
    pub(super) cells: Vec<String>,
    pub(super) attributes: Vec<String>,
    pub(super) absorbed: Vec<Arc<str>>,
}

/// One row as decoded, beside the row itself.
pub(super) type DecodedRow = (Decoded, ResultSetRow);

/// One accepted row: its endpoint, its decoded form, and the row itself.
pub(super) type Placed = (Arc<str>, Decoded, ResultSetRow);

/// Decodes the cells the order reads from every row of one node.
///
/// Under `DISTINCT` the endpoint's ENDPOINT attribute values `attributes`
/// close every row's tuple, since the client selected them too. A key on an
/// ENDPOINT attribute reads its value from `attributes`, as the string cell
/// the client receives (§9.3), and an endpoint that carries no value for it
/// is refused as a row that lacks a column the order reads.
pub(super) fn decode_node(
    rows: Vec<ResultSetRow>,
    (attributes, zone): (&[String], Option<&TimeZone>),
    order: &ResultOrder,
) -> Result<Vec<(Decoded, ResultSetRow)>, Disagreement> {
    rows.into_iter()
        .map(|raw| {
            let keys = order
                .keys()
                .iter()
                .map(|key| match key.column() {
                    SortColumn::Node(column) => placed(&raw, column, (order, zone)),
                    SortColumn::Endpoint(index) => attributes.get(index).map(|v| cell::text(v)),
                })
                .collect::<Option<Vec<Cell>>>()
                .ok_or(Disagreement::ShortRow)?;
            let tie = order
                .tie_break()
                .iter()
                .map(|column| placed(&raw, *column, (order, zone)))
                .collect::<Option<Vec<Cell>>>()
                .ok_or(Disagreement::ShortRow)?;
            let mut distinct = order
                .distinct()
                .unwrap_or_default()
                .iter()
                .map(|column| ordered(&raw, *column, order))
                .collect::<Option<Vec<Cell>>>()
                .ok_or(Disagreement::ShortRow)?;
            if order.distinct().is_some() {
                distinct.extend(attributes.iter().map(|value| cell::text(value)));
            }
            // NOTE: our own design; the node's malformed value is not carried, since the
            // refusal names the defect and a node-error never quotes the node's data.
            let version = match order.version_key() {
                Some(column) => cell::version(raw.get(column).ok_or(Disagreement::ShortRow)?)
                    .map_err(|_not_a_version| Disagreement::VersionId)?,
                None => None,
            };
            let cells = raw.iter().map(canonical).collect();
            Ok((
                Decoded {
                    keys,
                    tie,
                    distinct,
                    version,
                    cells,
                    attributes: attributes.to_vec(),
                    absorbed: Vec::new(),
                },
                raw,
            ))
        })
        .collect()
}

/// The cell of `raw` at `column` as the Tier order reads it, or `None` when
/// the row is too short.
///
/// Under version-identity dedup the version uid is read by its BASE
/// comparison key, so the copies of one version whose ids differ only in case
/// rank as one, in the Tier order and in the check of a node's order, and are
/// one value under `DISTINCT` (AQL master03-syntax §DISTINCT: "the same value
/// for each corresponding column expression"). The row itself keeps its text as
/// the node sent it.
// NOTE: BASE master05 §"Composite Identifiers and Case", §11.6.1: outside dedup the uid orders as
// sent, since a node that changes a uid's case is outside the containment argument of §11.6.1.
/// The decoded cell of `raw` at `column` as an order key: a date placed among
/// the instants of the answer, in the time zone `zone` of its node.
fn placed(
    raw: &ResultSetRow,
    column: usize,
    (order, zone): (&ResultOrder, Option<&TimeZone>),
) -> Option<Cell> {
    let cell = if order.is_date(column) {
        decode_date(raw.get(column)?)
    } else {
        ordered(raw, column, order)?
    };
    Some(in_zone(cell, zone))
}

fn ordered(raw: &ResultSetRow, column: usize, order: &ResultOrder) -> Option<Cell> {
    let cell = decode(raw.get(column)?);
    Some(match cell {
        Cell::Text(uid) if order.version_key() == Some(column) => {
            Cell::Text(composite_id_key(&uid))
        }
        other => other,
    })
}
