- The gateway builds on the FerroBRIDGE 0.0.35 crates: `eehrxf` 0.65.1 with
  `fhirconnect` 0.24.0, `ferrobridge-term` 0.34, `ferrobridge-validator` 0.35
  and `openehr-mapping-core` 0.12.0 on `fhir-types` 0.9.0 and the `openehr-*`
  crates 0.8.0, with `ihe-atna` and `ehds-logging` 0.43.0 and `ihe-iti` and
  `nl-generic-functions` 0.38.0. A received laboratory report with no
  `effective[x]` takes its results' time, and a panel result is carried as an
  event of its own.
