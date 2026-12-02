<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: the Federation Tier with AQL specification source

The whole repository tree, vendored verbatim by
`scripts/vendor/federation-spec.sh`, less the dependency manifests listed
below. Never edit a file here: change the pin in docs/VERSIONS.md and re-run
the script.

- Source: <https://github.com/syntaric/openehr-federation-spec>
- Pin: commit `b40a29adb57f9c1631f19e9002f038f412a27f57`, which upstream has not tagged, by the owner's exception to the tag-only pin of this specification that docs/VERSIONS.md records
- Declared version: `spec-version: '1.1.0'`, status
  `Approved by the openEHR SEC`, dated `2026-11-01` (`antora.yml`)
- Fetched: 2026-12-02
- Upstream licence: Creative Commons Zero v1.0 Universal (CC0 1.0), the
  repository's `LICENSE` file, vendored beside this file
- Layout: the upstream paths, unchanged
- Files: 49, of which 25 are `modules/ROOT/pages/*.adoc`
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `6396b6e6a6465f4253b51618e4a53879acaa07a3b69da2e2c41fce6b96f29f12`
- Read by: #25 (the CP and N traceability of the conformance instrument), #33 (the wire types validated against both schemas) and #17 (the re-pin to 1.0) and #1478 (the re-pin to 1.0.1) and #2217 (the re-pin to 1.1.0)

## What is here

- `modules/ROOT/pages/`: the normative body (§1 to §18) and the two
  annexes (A, the IHE binding; B, the Dutch Generic Functions).
  The N# requirements are in `requirements.adoc` and the CP# conformance
  points in `conformance.adoc`.
- `modules/ROOT/attachments/`: the two published JSON schemas.
- `diagrams/` and `modules/ROOT/images/`: the PlantUML sources and the
  rendered figures.
- `tools/`: the upstream's own reference, anchor, schema and traceability
  checks, with the requirement-to-conformance-point table
  `traceability.tsv`.
- `.github/workflows/`: the upstream's site build. Inert here, since GitHub
  runs only the workflows at the repository root.

| Schema | sha256 |
|---|---|
| `modules/ROOT/attachments/options-root.schema.json` | `54f2bc4d8439d9e5b38086737b49a9280b5b0c8fe118765b9d2b7e6b32383af1` |
| `modules/ROOT/attachments/federated-result-set.schema.json` | `e3620714d8480898e7c2fa3ea073eba1cf56e46366457e116b5676641599143f` |

## What is left out

The upstream's npm manifests for its Antora site build. They are not
specification content, and a vendored manifest makes this repository's
dependency graph claim an npm toolchain it does not use.

| File | sha256 |
|---|---|
| `package-lock.json` | `4b49f2f3cc514de5e7c594a3f53b3c81ccfe9cb48be4b295baae371c2197611c` |
| `package.json` | `3351f9ebaf58ab949f19f3a7936a7ba8c0656da113baae7244e42ec0aeb5bde0` |

## The version

The pin is the untagged commit `b40a29adb57f9c1631f19e9002f038f412a27f57`, and the document at it declares
`spec-version: '1.1.0'` with status `Approved by the openEHR SEC`.
