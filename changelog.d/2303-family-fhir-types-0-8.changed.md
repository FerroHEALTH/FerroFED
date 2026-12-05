- FerroFED takes the FerroHEALTH family's releases on `fhir-types` 0.8.2
  and `ferrohealth-smart` 0.41.1: `ferrohealth-session` 0.39.0,
  `ferrohealth-server` 0.16.1, `ihe-iti` and `nl-generic-functions` 0.36.2,
  `ihe-atna` and `ehds-logging` 0.40.1, `ferrobridge-term` 0.32.0,
  `ferrobridge-validator` 0.33.0, `fhirconnect` 0.21.1 and `eehrxf` 0.62.0.
  `openehr-*` stays on 0.6.1, the line every one of them requires.
- A patient summary section with no entry carries its `emptyReason` as a
  code of HL7 Data Absent Reason, the binding the draft EEHRxF implementing
  act's Annex IV gives it: `unknown` when every member answered and none
  holds content for it (was `nilknown`), `error` when a member gave no
  answer, and `unsupported` when unmapped content or a member's own summary
  holds it and for the medical alert and functional status sections (each
  was `unavailable`).
