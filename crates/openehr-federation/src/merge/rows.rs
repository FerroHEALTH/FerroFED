// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The answer's rows as the merge hands them back: each with its ENDPOINT
//! attribute values and the endpoints that contributed it (§9.3, §9.5.1),
//! cut at the `LIMIT` and `OFFSET` (§11.6.1, §11.6.2).

use std::sync::Arc;

use openehr_its::rest::generated::query::ResultSetRow;

use super::{Merged, Refused, Suppressed};
use crate::order::ResultOrder;

/// One answered row: the row, its ENDPOINT attribute values, and the
/// endpoints that contributed it.
pub(super) type Shaped = (ResultSetRow, Vec<String>, Contributors);

/// The endpoints that contributed one row: the one it came from, and those a
/// `DISTINCT` row or a recombined aggregate gathered besides (§9.5.1). Most
/// rows have one, which this holds with no allocation of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Contributors {
    pub(super) first: Arc<str>,
    pub(super) more: Vec<Arc<str>>,
}

impl Contributors {
    /// The contributors of a row one endpoint alone produced.
    pub(super) fn one(endpoint: Arc<str>) -> Self {
        Self {
            first: endpoint,
            more: Vec::new(),
        }
    }

    /// The contributors in endpoint id order, each once.
    fn normalised(mut self) -> Self {
        if self.more.is_empty() {
            return self;
        }
        self.more.sort();
        self.more.dedup();
        self.more.retain(|endpoint| *endpoint != self.first);
        if let Some(least) = self.more.first_mut()
            && *least < self.first
        {
            std::mem::swap(least, &mut self.first);
            self.more.sort();
        }
        self
    }

    /// The endpoint ids, in endpoint id order.
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&*self.first).chain(self.more.iter().map(|endpoint| &**endpoint))
    }
}

impl Merged {
    /// The answer of the rows `rows`, already cut, with `refused` and
    /// `suppressed`.
    pub(super) fn shaped(rows: Vec<Shaped>, refused: Vec<Refused>, suppressed: Suppressed) -> Self {
        let mut merged = Self {
            refused,
            suppressed,
            ..Self::default()
        };
        merged.rows.reserve(rows.len());
        merged.attributes.reserve(rows.len());
        merged.row_endpoints.reserve(rows.len());
        for (row, attributes, contributors) in rows {
            merged.rows.push(row);
            merged.attributes.push(attributes);
            merged.row_endpoints.push(contributors.normalised());
        }
        merged
    }
}

/// Keeps the rows `[offset, limit)` of the ordered rows (§11.6.1, §11.6.2).
pub(super) fn cut<T>(rows: &mut Vec<T>, order: &ResultOrder) {
    if let Some(limit) = order.limit() {
        // NOTE: no specification governs this: our own design; a limit past
        // usize::MAX keeps every row.
        rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    }
    // NOTE: no specification governs this: our own design; an offset past
    // usize::MAX skips every row, as an offset past the row count does.
    let skip = usize::try_from(order.offset()).unwrap_or(usize::MAX);
    rows.drain(..skip.min(rows.len()));
}
