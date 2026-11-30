#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# scripts/vendor/kds-laborbericht.sh
#
# Vendors the published KDS_Laborbericht operational template, the template
# FerroBRIDGE's laboratory report template `ferrobridge_laborbericht.v1.0.0`
# specialises and the laboratory project of `eehrxf` declares as its parent,
# with the Apache License 2.0 of the repository that publishes it. The tests
# of a laboratory report served from a member's composition read it as a
# deployment reads the template its members record reports under (#2177).
#
# The template is the file openFHIR/openfhir publishes at commit 5e4d680,
# the copy FerroBRIDGE derives its own template from, pinned by URL and
# sha256 (scripts/vendor/lib/pinned.sh) and committed verbatim.
# scripts/checks/pin-freshness.sh lists this script as unwatched: no file has
# a release feed.
#
# Usage:
#   scripts/vendor/kds-laborbericht.sh
#
# Requires: curl, shasum, awk.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

# shellcheck source=scripts/vendor/lib/corpus.sh
# shellcheck disable=SC1091 # shellcheck is not run with -x; the library is checked on its own
. "$root/scripts/vendor/lib/corpus.sh"
# shellcheck source=scripts/vendor/lib/pinned.sh
# shellcheck disable=SC1091 # shellcheck is not run with -x; the library is checked on its own
. "$root/scripts/vendor/lib/pinned.sh"

corpus_require curl shasum awk
pinned_begin

openfhir=https://raw.githubusercontent.com/openFHIR/openfhir/5e4d68007518fcddae1907b333a86f495791aa53
licence='Apache-2.0: the licence of the openFHIR/openfhir repository that publishes the template, whose text is committed beside it'
read_by=$'#2177 (a laboratory report served from a member\'s KDS_Laborbericht\n  composition, tools/ferrofed-testkit/src/laboratory.rs)'

pin commit KDS_Laborbericht.opt 'openFHIR/openfhir commit 5e4d680, template KDS_Laborbericht' \
  "$openfhir/core/src/test/resources/kds/laborbericht/KDS_Laborbericht.opt" \
  6c00892f282d192c79010e9e6f0ee7bf07cc2c2923ca78a93f3ef05fd301ca97 "$licence" \
  'The published KDS_Laborbericht operational template.'
pin commit LICENSE 'openFHIR/openfhir commit 5e4d680' \
  "$openfhir/LICENSE" \
  c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4 "$licence" \
  'The Apache License 2.0 text of the repository.'
pinned_corpus kds-laborbericht "KDS Laborbericht operational template" \
  "the KDS_Laborbericht operational template" \
  "The published \`KDS_Laborbericht\` operational template, as the openFHIR
repository <https://github.com/openFHIR/openfhir> publishes it under its
Apache License 2.0, whose text is committed beside it. FerroBRIDGE's
\`ferrobridge_laborbericht.v1.0.0\` specialises it, and the laboratory project
the \`eehrxf\` crate ships (\`mappings::LABORATORY\`) declares it as its parent,
so the gateway reads a member's laboratory composition of either template.
The template carries an empty copyright detail and keeps its original
author, MHH Hannover. It is read by the test suites alone." "" "$read_by"

say "done"
