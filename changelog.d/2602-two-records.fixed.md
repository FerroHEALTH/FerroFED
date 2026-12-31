- **A patient with two records at one member can be read.** When the PIX
  Manager answers two `ehr_id`s in use for a patient at one member, every
  query for that patient failed with `424`. Now both records are asked, and
  the member's entry in `meta.federation.endpoints[]` says how many
  (`ehr_count`). The patient summary, the document list, the prescription
  search and each report the gateway writes say so too (#2602).
- The patient summary and the document list warn when a member's own
  documents for the patient's two records state a different name, birth date
  or sex (#2602).
- A received document for such a patient is refused with `409` and written
  nowhere, and the read of an EHR by subject answers `409` with the new code
  `subject-records` (#2602).
- **A member where the PIX Manager names a former record of the patient is
  not read.** An identifier stated as `old` that stood alone counted as the
  patient's record until now. The query answers `424` and says why, because
  the Manager may still name a record that was found to be another
  person's (#2602).
