- The gateway implements the Federation Tier with AQL specification 1.1.0
  (upstream commit `b40a29a`, untagged) and reports `spec_version` `"1.1"`
  in `OPTIONS {base}/` (§7a.2). A client that matched on `"1.0"` sees the
  new value. The list-less `FROM ENDPOINT p CONTAINS …` of §8.1 is still
  refused `400`, as AQL the gateway's parser does not read yet; an empty
  list `[ ]` and a list-less `ORGANISATION` stay refused `400`, as §8.1
  and N10 require.
