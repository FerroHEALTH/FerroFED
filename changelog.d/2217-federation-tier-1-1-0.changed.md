- The gateway implements the Federation Tier with AQL specification 1.1.0
  (upstream commit `b40a29a`, untagged) and reports `spec_version` `"1.1"`
  in `OPTIONS {base}/` (§7a.2). A client that matched on `"1.0"` sees the
  new value. The `openehr-*` crates move to 0.6.1.
