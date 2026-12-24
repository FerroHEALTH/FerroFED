- **A patient with two records at one member can be read.** When the PIX
  Manager answers two `ehr_id`s for a patient at one member, which happens
  after a merge, every query for that patient failed with `424`. Now both
  records are read, and the member's entry in `meta.federation.endpoints[]`
  says how many there were (`ehr_count`). A patient summary says so in its
  narrative (#2602).
- A received document is written to the record the PIX Manager does not state
  as `old`. When there is no one such record it is refused with `409` and
  written nowhere, and the read of an EHR by subject answers `409` with the
  new code `subject-records` (#2602).
- A `patient/` grant keeps to the one EHR its token names. A query over a
  member that holds two records of the patient is refused `403` (#2602).
