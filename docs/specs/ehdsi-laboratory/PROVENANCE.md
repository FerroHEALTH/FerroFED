<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the MyHealth@EU Laboratory Report FHIR IG myhealth.eu.fhir.laboratory

Vendored by `scripts/vendor/myhealth-eu.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `8525f2fbadaad5e50df7466f098f0a33e8ed57768f54738f65f34e7459c8a002`
- Fetched: 2026-12-06, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 1 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 1 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `ba6820b4f5c49eaa0cd79f97a092d84f2c6a657092afe8042336c7838a130a46`
- Read by: #1290 (the re-check of decisions A51, A60 to A72, A81 and A102 against
  the MyHealth@EU guides), and the testkit

The MyHealth@EU Laboratory Result Report service on FHIR, derived
from the HL7 Europe Laboratory Report, canonical
`http://fhir.ehdsi.eu/laboratory`, committed under CC0-1.0.

## Artefacts

### `myhealth.eu.fhir.laboratory-9.2.0.tgz` (committed)

- Source: <https://build-fhir.ehdsi.eu/laboratory/package.tgz>
- Version: 9.2.0, CI build (FHIR 4.0.1, 2026-12-02)
- sha256: `7616810e4e473aea9a849c45b96736dcf9ab89edf71374f886f940063f2953be`
- Licence: CC0-1.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The CI build https://build-fhir.ehdsi.eu/ serves, the line the family validates against by owner ruling of 2026-11-24 (#1951); not on packages.fhir.org, so a new build fails the pin loudly and scripts/checks/pin-freshness.sh reports it.
