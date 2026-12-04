- FerroFED takes the FerroHEALTH family's releases on `ferrohealth-smart`
  0.40.0: `ferrohealth-session` 0.38.0, `ferrohealth-server` 0.15.0,
  `ihe-iti` 0.34.0, `nl-generic-functions` 0.34.0, `ferrobridge-term`
  0.30.0, `ferrobridge-validator` 0.31.0 and `eehrxf` 0.59.0, whose imaging
  report writes a display on its 1.0.0-alpha category and Study Instance UID
  type codings.
- A national contact point's token carries the eHDSI attributes IHE IUA
  names as its `extensions.ihe_iua` claims (IHE ITI TF-2 3.71.4.2.2.1.1), the
  TRC patient as `person_id`, and the rest under `ehdsi`; `mapping =
  "ehdsi"` reads them there, so the contact point's authorization server
  moves with the gateway.
