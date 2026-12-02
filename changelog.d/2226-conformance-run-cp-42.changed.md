- `ferrofed conformance run` scores CP-42 in its Track 1 scenario: by
  `POST` and by `GET`, the answer must carry `meta.federation.row_endpoints[]`
  with one non-empty entry per row, every value an id of
  `meta.federation.endpoints[]` listed once in that order, and each holding
  member attributed exactly the rows it contributed (Federation Tier 1.1.0
  §9.5.1, N45). A gateway that omits the member fails CP-42 and Track 1.
