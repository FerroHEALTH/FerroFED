- The imaging report is now validated against MyHealth@EU Medical Imaging
  Report 9.1.1: `hl7.fhir.eu.base` 2.0.0-gamma, which HL7 Europe serves
  outside the FHIR package registry, is pinned by sha256 and seeds the
  validator, so the guide resolves. The report stays invalid against it,
  for the category code system URL (#2134) and the Study Instance UID type
  (#2221) of the guide's HL7 Europe Imaging Report 1.0.0-alpha base (#2222).
