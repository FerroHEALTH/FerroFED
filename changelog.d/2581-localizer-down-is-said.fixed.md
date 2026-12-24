- The FHIR face no longer says that a patient has nothing when the localizer
  does not answer. The patient summary, the document list, the prescription
  and immunisation searches, the patient lookup, `Patient/$match` and a
  dispensation answer `424` with an `OperationOutcome` naming
  `localization-unavailable`, where they answered `404` or an empty
  `searchset` (Federation Tier §14.1, #2581).
