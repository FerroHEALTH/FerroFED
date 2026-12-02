- A query may write `FROM ENDPOINT p CONTAINS …` with no node list to
  label its rows with ENDPOINT attributes (`p/id`, `p/organisation`,
  `p/system_id`, `p/url`) while localization still chooses the nodes: the
  query stays undirected, a member localization did not name is reported
  `not-localized`, and beside the `openEHR-federation-endpoint` header the
  header's node set applies with no conflict (Federation Tier 1.1.0 §8.1,
  §8.4.1, N10, N35, CP-41). `FROM ORGANISATION o CONTAINS …` with no list
  answers `400` with the new code `listless-organisation`, and an empty
  list `[ ]` stays a `400`. A stored query carrying either directive form
  is still refused for fan-out (§12.7, N44).
