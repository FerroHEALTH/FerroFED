<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the FHIR packages the MyHealth@EU NCPeH API's dependency closure names beside the closures above

Vendored by `scripts/vendor/fhir-packages.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `054630d518a98b29d0ee238106adfdd0b6121610552c80ddfac6a11a9613e2a8`
- Fetched: 2026-12-18, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 0 committed, 2 cache only, 0 needing
  manual retrieval
- Files in this directory: 0 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`
- Read by: #1949 (each list entry the gateway writes, held to
  DocumentReference-minimal), and the testkit's NCPeH API closure

The FHIR packages the manifests of `myhealth.eu.fhir.ncp-api` 10.0.0-ci,
`ihe.rad.mado` 1.0.0, `ihe.iti.mhd` 4.2.5 and their dependencies name
that no closure above nor a committed package holds, each the tarball of `packages.fhir.org` at the
exact version a manifest names. The IHE packages declare CC-BY-4.0; they are
kept in the cache only, as the closures above are.

## Artefacts

### `ihe.formatcode.fhir-1.5.0.tgz` (cache only, not redistributed)

- Source: <https://packages.fhir.org/ihe.formatcode.fhir/1.5.0>
- Version: 1.5.0 (FHIR 4.0.1)
- sha256: `e178f9c5b793ca9df8111b4b660245613cdd7e201234a67fc568c6a743e5bb36`
- Licence: CC-BY-4.0: the license of the package manifest
- Not redistributed: the script fetches it into `.vendor-cache/fhir-packages-ncp-api/`, which git
  ignores; this repository carries none of its content.
- Note: The registry tarball as served, kept in the cache for its size. The version ihe.rad.mado 1.0.0 depends on.

### `ihe.formatcode.fhir-1.6.0.tgz` (cache only, not redistributed)

- Source: <https://packages.fhir.org/ihe.formatcode.fhir/1.6.0>
- Version: 1.6.0 (FHIR 4.0.1)
- sha256: `638f8e6caa39fced9e39a106d7e82064b07d78bd60892b74b812dfd40e6c5b06`
- Licence: CC-BY-4.0: the license of the package manifest
- Not redistributed: the script fetches it into `.vendor-cache/fhir-packages-ncp-api/`, which git
  ignores; this repository carries none of its content.
- Note: The registry tarball as served, kept in the cache for its size. The version ihe.iti.mhd 4.2.5 depends on.
