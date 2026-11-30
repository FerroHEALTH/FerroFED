<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the KDS_Laborbericht operational template

Vendored by `scripts/vendor/kds-laborbericht.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `f912510948c8f407557ebb4ed1bdc3189cb386c3d63792a8429560222e53b424`
- Fetched: 2026-11-30, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 2 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 2 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `b5b74d0943797baa7f1ef99b5d30f953c7555643d3efc9b3ed5aca4472dd3b48`
- Read by: #2177 (a laboratory report served from a member's KDS_Laborbericht
  composition, tools/ferrofed-testkit/src/laboratory.rs)

The published `KDS_Laborbericht` operational template, as the openFHIR
repository <https://github.com/openFHIR/openfhir> publishes it under its
Apache License 2.0, whose text is committed beside it. FerroBRIDGE's
`ferrobridge_laborbericht.v1.0.0` specialises it, and the laboratory project
the `eehrxf` crate ships (`mappings::LABORATORY`) declares it as its parent,
so the gateway reads a member's laboratory composition of either template.
The template carries an empty copyright detail and keeps its original
author, MHH Hannover. It is read by the test suites alone.

## Artefacts

### `KDS_Laborbericht.opt` (committed)

- Source: <https://raw.githubusercontent.com/openFHIR/openfhir/5e4d68007518fcddae1907b333a86f495791aa53/core/src/test/resources/kds/laborbericht/KDS_Laborbericht.opt>
- Version: openFHIR/openfhir commit 5e4d680, template KDS_Laborbericht
- sha256: `6c00892f282d192c79010e9e6f0ee7bf07cc2c2923ca78a93f3ef05fd301ca97`
- Licence: Apache-2.0: the licence of the openFHIR/openfhir repository that publishes the template, whose text is committed beside it
- Note: The published KDS_Laborbericht operational template.

### `LICENSE` (committed)

- Source: <https://raw.githubusercontent.com/openFHIR/openfhir/5e4d68007518fcddae1907b333a86f495791aa53/LICENSE>
- Version: openFHIR/openfhir commit 5e4d680
- sha256: `c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4`
- Licence: Apache-2.0: the licence of the openFHIR/openfhir repository that publishes the template, whose text is committed beside it
- Note: The Apache License 2.0 text of the repository.
