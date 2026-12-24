// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! How the rows a node query returns are ordered and cut at the Tier
//! (§11.6.1, §11.6.2, N13, N39).
//!
//! The rewrite of the `aql` feature describes, for the node query it builds,
//! which node columns or ENDPOINT attributes carry the `ORDER BY` keys, which
//! node columns carry the tie-break
//! after `endpoint_id`, the `LIMIT` every node was sent, and the rows the Tier
//! skips for an `OFFSET`; the merge of the `merge` feature reads the same
//! description. It is plain data, so neither feature
//! depends on the other.

use std::collections::BTreeSet;

/// The direction of one `ORDER BY` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `ASC`, the default.
    Ascending,
    /// `DESC`.
    Descending,
}

/// What one `ORDER BY` key reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    /// The node row's column at this index.
    Node(usize),
    /// The ENDPOINT attribute value at this index among the values each
    /// endpoint's rows carry (§9.3): one value per endpoint, which the Tier
    /// evaluates and no node is asked for (§8.1).
    Endpoint(usize),
}

/// One `ORDER BY` key: what it reads, and its direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortKey {
    column: SortColumn,
    direction: Direction,
}

impl SortKey {
    /// The key reading node column `column` in `direction`.
    #[must_use]
    pub fn new(column: usize, direction: Direction) -> Self {
        Self {
            column: SortColumn::Node(column),
            direction,
        }
    }

    /// The key reading the ENDPOINT attribute value at index `attribute` of
    /// the values each endpoint's rows carry, in `direction` (§8.1, §9.3).
    ///
    /// The value is one per endpoint, so the key never reorders the rows of
    /// one node, and each node's first `n` rows under the other keys stay
    /// its share of the federated first `n` (§11.6.1).
    #[must_use]
    pub fn endpoint(attribute: usize, direction: Direction) -> Self {
        Self {
            column: SortColumn::Endpoint(attribute),
            direction,
        }
    }

    /// What the key reads.
    #[must_use]
    pub fn column(&self) -> SortColumn {
        self.column
    }

    /// The key's direction.
    #[must_use]
    pub fn direction(&self) -> Direction {
        self.direction
    }
}

/// The Tier order of a federated answer, its `LIMIT` and its `OFFSET`.
///
/// Every node was sent one `LIMIT`, ordered by the keys that read a node
/// column and then by the tie-break columns ascending: the client's `n`, or
/// `k + n` for a page that starts at `OFFSET k` (§11.6.2). A key that reads
/// an ENDPOINT attribute ([`SortKey::endpoint`]) is the Tier's alone, and is
/// one value at each node. The Tier orders the merged rows by the
/// keys, then `endpoint_id`, then the tie-break columns (§11.6.1: "RECOMMENDED:
/// `endpoint_id`, then uid"), keeps the first [`ResultOrder::limit`] and drops
/// the first [`ResultOrder::offset`] of those, so the answer is the rows
/// `[k, k + n)`. With no keys, any `n` rows of the union are a correct answer
/// to a query with no `OFFSET`.
///
/// For `SELECT DISTINCT`, [`ResultOrder::distinct`] names the node columns
/// whose values make a row distinct, and the Tier removes the rows equal on
/// them before the `OFFSET` and the `LIMIT` (N13; AQL 1.1.0 §LIMIT: "the
/// `LIMIT` and `OFFSET` applies to remaining rows, after duplicates were
/// filtered out").
///
/// Under version-identity dedup (§10.2), [`ResultOrder::version_key`] names
/// the node column that holds each row's version uid, and the Tier breaks a
/// tie on the keys by the tie-break columns before `endpoint_id`.
///
/// The default is an answer with no Tier order and no limit: the rows of the
/// nodes in endpoint order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultOrder {
    keys: Vec<SortKey>,
    tie_break: Vec<usize>,
    limit: Option<u64>,
    offset: u64,
    distinct: Option<Vec<usize>>,
    version_key: Option<usize>,
    dates: BTreeSet<usize>,
}

impl ResultOrder {
    /// An answer ordered by `keys`, tie-broken after `endpoint_id` on the node
    /// columns `tie_break` ascending, and cut at `limit` rows.
    #[must_use]
    pub fn new(keys: Vec<SortKey>, tie_break: Vec<usize>, limit: Option<u64>) -> Self {
        Self {
            keys,
            tie_break,
            limit,
            offset: 0,
            distinct: None,
            version_key: None,
            dates: BTreeSet::new(),
        }
    }

    /// This answer ordered by `keys` in place of its keys, with its tie-break,
    /// `LIMIT`, `OFFSET`, `DISTINCT` and version key kept.
    #[must_use]
    pub fn with_keys(mut self, keys: Vec<SortKey>) -> Self {
        self.keys = keys;
        self
    }

    /// This answer under `SELECT DISTINCT`: the Tier keeps one row of every
    /// set of rows equal on the node columns `columns` (N13).
    ///
    /// `columns` are the node columns the client sees, so a column the gateway
    /// adds for its own use never makes two rows distinct. The ENDPOINT
    /// attributes the query selects are no node column, and the merge adds
    /// them to every row's tuple (§9.3). With no column and no attribute,
    /// every row is equal to every other, and the answer has at most one row.
    #[must_use]
    pub fn with_distinct(mut self, columns: Vec<usize>) -> Self {
        self.distinct = Some(columns);
        self
    }

    /// This answer deduplicated on version identity (§10.2): node column
    /// `column` holds each row's version uid, an `OBJECT_VERSION_ID`, and the
    /// merge keeps one endpoint's copy of every version.
    ///
    /// For a query with a `LIMIT`, the rewrite also orders every node on the
    /// column, as a key or a tie-break column, which keeps the Tier's top `n`
    /// exact after the suppression (§11.6.1).
    #[must_use]
    pub fn with_version_key(mut self, column: usize) -> Self {
        self.version_key = Some(column);
        self
    }

    /// This answer with the node columns `columns` known to hold a date or a
    /// date-time by the RM, so the merge places a partial one, such as `2024`,
    /// at its first moment instead of reading it as a string.
    #[must_use]
    pub fn with_dates(mut self, columns: impl IntoIterator<Item = usize>) -> Self {
        self.dates.extend(columns);
        self
    }

    /// Whether the node column `column` holds a date or a date-time by the RM.
    #[must_use]
    pub fn is_date(&self, column: usize) -> bool {
        self.dates.contains(&column)
    }

    /// This answer starting at row `offset` of the Tier order: the merge keeps
    /// the first [`ResultOrder::limit`] rows and drops the first `offset` of
    /// them (§11.6.2).
    ///
    /// For the page `LIMIT n OFFSET k`, every node was sent `LIMIT k + n`, so
    /// `limit` is `k + n` and `offset` is `k`.
    #[must_use]
    pub fn with_offset(mut self, offset: u64) -> Self {
        self.offset = offset;
        self
    }

    /// The `ORDER BY` keys, in order.
    #[must_use]
    pub fn keys(&self) -> &[SortKey] {
        &self.keys
    }

    /// The node columns that break a tie after `endpoint_id`, ascending: the
    /// row key (the row's uid, or the `ehr_id` of a row with no uid), or under
    /// `DISTINCT` the selected columns the keys do not read.
    #[must_use]
    pub fn tie_break(&self) -> &[usize] {
        &self.tie_break
    }

    /// The `LIMIT` every node was sent: the façade's `n`, or `k + n` for a
    /// page that starts at `OFFSET k` (§11.6.1, §11.6.2).
    #[must_use]
    pub fn limit(&self) -> Option<u64> {
        self.limit
    }

    /// The rows the Tier drops from the front of the cut answer: the façade's
    /// `OFFSET k`, zero when the query pages from the first row (§11.6.2).
    #[must_use]
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// The node columns that make a row distinct under `SELECT DISTINCT`, or
    /// `None` for a query that keeps duplicate rows (§10.1, N15).
    #[must_use]
    pub fn distinct(&self) -> Option<&[usize]> {
        self.distinct.as_deref()
    }

    /// The node column holding each row's version uid under version-identity
    /// dedup (§10.2), or `None` when the rows are not deduplicated: the mode
    /// is `none`, or the query reads no version.
    #[must_use]
    pub fn version_key(&self) -> Option<usize> {
        self.version_key
    }
}
