- FerroFED moves to `ferrohealth-smart` 0.45.0 and `ferrohealth-session`
  0.43.0, with `eehrxf` 0.71.0, `fhirconnect` 0.28.0,
  `openehr-mapping-core` 0.15.0, `ferrobridge-term` 0.38.0,
  `ferrobridge-validator` 0.39.0, `ihe-iti` 0.45.0, `nl-generic-functions`
  0.45.0 and `ferrohealth-ui` 0.6.12, so its build holds one copy of
  `ferrohealth-smart`. The console's `[oidc]` section takes the session
  crate's new keys: `private_key` or `private_key_file` with `kid`
  authenticate the console at the token endpoint by `private_key_jwt`, and
  `[oidc.launch]` takes SMART App Launch 2.2.0 EHR and standalone launches.
  A sign-in whose code the provider refuses with `invalid_grant` answers
  401 with a fresh sign-in offered, where it answered 502.
