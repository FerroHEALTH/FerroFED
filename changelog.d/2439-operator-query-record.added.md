- The gateway keeps a record of the federated queries each replica answered
  in the last 24 hours, at most 10,000, and the operator surface lists it:
  `GET {base}/operator/queries` answers a page of records, newest first, with
  `result` and `search` filters and the day's figures (counts by result and
  by hour, median and 95th percentile answer time), and
  `GET {base}/operator/queries/{query_id}` answers one record. A record names
  the stored query and version, the caller's client and purposes of use, the
  status, the duration against the budget, and each member's §11.1 status,
  answer time and row count; it keeps no patient identifier, no parameter
  value and no row, and keeps an ad hoc query's node AQL only when it bound
  no parameter (#2439).
