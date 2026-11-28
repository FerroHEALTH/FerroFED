- `POST {fhir-base}/Patient/$match` identifies a person by demographics or
  by the person identification data of an EU digital identity wallet. It
  takes the IHE PDQm Match Input Parameters with `onlyCertainMatches` set to
  `true`, asks the `[pdqm]` Supplier with ITI-119, and answers the one
  person the Supplier is certain of, graded `certain`, when a member holds
  that person; no person, several and a restricted patient answer the empty
  `searchset` alike. It needs `[pdqm] transaction = "iti-119"`, and is
  refused to a grant confined to one patient. `metadata` declares the
  operation, and a `patient-identification` extension on its `Patient`
  resource names the identifier systems and attributes the gateway
  identifies a patient by.
