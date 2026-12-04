- Every AQL answer attributes each row to the endpoints that contributed it
  in `meta.federation.row_endpoints[]`, one entry per row after the Tier's
  `ORDER BY` and `LIMIT`: a `DISTINCT` row or a recombined aggregate lists
  every contributing endpoint in the order of `meta.federation.endpoints[]`,
  a row kept by version-identity dedup names the surviving copy, and an
  answer with no rows, a failing `504` or `424` included, carries `[]`
  (Federation Tier 1.1.0 §9.5.1, N45, CP-42). The rows themselves are
  unchanged (N17).
