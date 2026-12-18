<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the IHE Mobile access to Health Documents profile ihe.iti.mhd

Vendored by `scripts/vendor/eehrxf.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `b0241b96baae38a5d5573bbe46d4d83dc5ca67a8ba4b13e11118f97de8a43e6b`
- Fetched: 2026-12-18, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 2 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 2 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `830ceed0a7e3cd70368ad8a7d14a05a1c23e6351c7e5edc96ae023f6de730645`
- Read by: #683 (the exchange-format proxies the gateway's FHIR face and its
  testkit are held to; the component itself moved to FerroHEALTH/FerroBRIDGE
  with #813)

The IHE ITI Mobile access to Health Documents profile, canonical
`https://profiles.ihe.net/ITI/MHD`, at the versions the MyHealth@EU NCPeH
API and the IHE MADO and HL7 Europe Imaging Report guides depend on, committed under CC-BY-4.0, which permits verbatim
redistribution with attribution.

## Artefacts

### `ihe.iti.mhd-4.2.3.tgz` (committed)

- Source: <https://packages.fhir.org/ihe.iti.mhd/4.2.3>
- Version: 4.2.3 (FHIR 4.0.1, 2025-10-31)
- sha256: `0a11808dd94c9eac87e4ee56f0f08c2e782f022df9554acf31a3bb64a2624f2e`
- Licence: CC-BY-4.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The registry tarball as served, package manifest included; the archive is committed whole so its sha256 stays the pin. The version ihe.rad.mado 1.0.0 and hl7.fhir.eu.imaging 1.0.0-ballot depend on.

### `ihe.iti.mhd-4.2.5.tgz` (committed)

- Source: <https://packages.fhir.org/ihe.iti.mhd/4.2.5>
- Version: 4.2.5 (FHIR 4.0.1, 2026-10-18)
- sha256: `bbd9204c66a254cd27b046ddb76485f286990f4e4c0994c25e6c45857b3baea7`
- Licence: CC-BY-4.0: the license of the package manifest and of the ImplementationGuide resource
- Note: The registry tarball as served, package manifest included; the archive is committed whole so its sha256 stays the pin. The version myhealth.eu.fhir.ncp-api 10.0.0-ci depends on since its build of 2026-12-17, whose DocumentReference-minimal-myhealtheu takes the ihe-HomeCommunityId extension 4.2.5 adds.
