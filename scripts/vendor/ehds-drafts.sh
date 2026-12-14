#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# scripts/vendor/ehds-drafts.sh
#
# Vendors the draft implementing acts of Regulation (EU) 2025/327 that the
# Commission has published for feedback, one corpus each:
#
# - the draft EEHRxF specifications (Art 15(1)), Have your say initiative
#   17512, Ares(2026)10884928, published 2026-11-23, the act and Annexes I
#   to X (docs/specs/ehds-eehrxf-draft/);
# - the draft common specifications of the European digital testing
#   environment (Art 40(4)), initiative 17513, Ares(2026)10805685, published
#   2026-11-19, the act and its annex (docs/specs/ehds-testing-draft/);
# - the draft common specifications for the harmonised software components
#   of EHR systems (Art 36(1)), initiative 18579, Ares(2026)11533642,
#   published 2026-12-09, the act and Annexes I to VII
#   (docs/specs/ehds-common-specs-draft/).
#
# Each PDF is pinned by URL and sha256 (scripts/vendor/lib/pinned.sh), and
# its text is extracted beside it so code and documentation can cite an
# article or annex line. Both are Commission documents, reusable under
# Commission Decision 2011/833/EU (docs/specs/eu-ehds/), and are committed.
# A draft is not adopted: scripts/checks/ehds-acts.sh reports a new
# publication on either initiative, and the adopted act is a re-pin under
# scripts/vendor/eu.sh.
#
# Usage:
#   scripts/vendor/ehds-drafts.sh
#   PINNED_DIGESTS_ONLY=1 scripts/vendor/ehds-drafts.sh   # print each pin-set digest
#
# Requires: curl, shasum, awk, pdftotext (poppler).
#
# No specification governs this file; it is FerroFED's own design.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

# shellcheck source=scripts/vendor/lib/corpus.sh
# shellcheck disable=SC1091 # shellcheck is not run with -x; the library is checked on its own
. "$root/scripts/vendor/lib/corpus.sh"
# shellcheck source=scripts/vendor/lib/pinned.sh
# shellcheck disable=SC1091 # shellcheck is not run with -x; the library is checked on its own
. "$root/scripts/vendor/lib/pinned.sh"

corpus_require curl shasum awk pdftotext
pinned_begin

download=https://ec.europa.eu/info/law/better-regulation/api/download
reuse='Commission Decision 2011/833/EU on the reuse of Commission documents: reuse is authorised provided the source is acknowledged and the document is not distorted'
draft='A draft for feedback, not adopted: re-pin when the adopted text is published in the Official Journal.'

pin commit act.pdf "Draft, Ares(2026)10884928, 2026-11-23" "$download/090166e5374c0181" \
  58bcf64645fda2cf0e0914d3035afbbc27af4e98dee0ebe73f42c436eb85954a "$reuse" \
  "$draft Served as PART-2026-1023487V3.pdf."
pin pdftext act.txt "Draft, Ares(2026)10884928, 2026-11-23" act.pdf - "$reuse"
pin commit annexes.pdf "Draft, Ares(2026)10884928, 2026-11-23" "$download/090166e5374c0182" \
  7e3db6da13c7760b122691f466423dd57c5eb519457e3ca0dcae60f3565c00fb "$reuse" \
  "$draft Annexes I to X. Served as PART-2026-1023488V3.pdf."
pin pdftext annexes.txt "Draft, Ares(2026)10884928, 2026-11-23" annexes.pdf - "$reuse"
pinned_corpus ehds-eehrxf-draft "EHDS draft EEHRxF implementing act" \
  "the draft EEHRxF implementing act" \
  "The draft Commission Implementing Regulation laying down the European
electronic health record exchange format under Article 15(1) of Regulation
(EU) 2025/327, published for feedback on Have your say initiative 17512
(<https://ec.europa.eu/info/law/better-regulation/have-your-say/initiatives/17512>)
until 2026-12-21, committed under Commission Decision 2011/833/EU. A draft
is not adopted; FerroFED follows it where it decides something no adopted
text decides, and re-checks on adoption." "" \
  $'#2215 (the document metadata of Annex III Table 1, decisions A62 and\n  A81, and the book)'

pin commit act.pdf "Draft, Ares(2026)10805685, 2026-11-19" "$download/090166e537270100" \
  d970e4eb3705991b9bee18d44d5bea2375bf7977fb0753f56da0edfb18d0c9ca "$reuse" "$draft"
pin pdftext act.txt "Draft, Ares(2026)10805685, 2026-11-19" act.pdf - "$reuse"
pin commit annex.pdf "Draft, Ares(2026)10805685, 2026-11-19" "$download/090166e537270101" \
  c28a667e0d6a666f908f00ad50e50345795a7cfc1d6d88b71bb4028a3749c8c7 "$reuse" "$draft"
pin pdftext annex.txt "Draft, Ares(2026)10805685, 2026-11-19" annex.pdf - "$reuse"
pinned_corpus ehds-testing-draft "EHDS draft testing environment implementing act" \
  "the draft European digital testing environment implementing act" \
  "The draft Commission Implementing Regulation laying down the common
specifications of the European digital testing environment under Article
40(4) of Regulation (EU) 2025/327, published for feedback on Have your say
initiative 17513
(<https://ec.europa.eu/info/law/better-regulation/have-your-say/initiatives/17513>)
until 2026-12-17, committed under Commission Decision 2011/833/EU. A draft
is not adopted." "" \
  $'#940 (the Art 39 and Art 40 rows of the Chapter III conformance table)'

pin commit act.pdf "Draft, Ares(2026)11533642, 2026-12-09" "$download/090166e5385f9ba1" \
  c9e791fcba8d02817e32a0b141c597ef6e5490cda4229c9ba9ece2f327582826 "$reuse" \
  "$draft Served as PART-2026-1168511V2.pdf."
pin pdftext act.txt "Draft, Ares(2026)11533642, 2026-12-09" act.pdf - "$reuse"
pin commit annexes.pdf "Draft, Ares(2026)11533642, 2026-12-09" "$download/090166e5385f9ba2" \
  7e525b773ad539a0236fbbacad9f558312e52abbb948eddd946ebd85b2af4f04 "$reuse" \
  "$draft The annexes. Served as PART-2026-1168512V2.pdf."
pin pdftext annexes.txt "Draft, Ares(2026)11533642, 2026-12-09" annexes.pdf - "$reuse"
pinned_corpus ehds-common-specs-draft "EHDS draft common specifications implementing act" \
  "the draft common specifications implementing act" \
  "The draft Commission Implementing Regulation on common specifications for
the harmonised software components of electronic health record systems in
respect of the essential requirements set out in Annex II to Regulation (EU)
2025/327 (Article 36(1)), published for feedback on Have your say initiative
18579
(<https://ec.europa.eu/info/law/better-regulation/have-your-say/initiatives/18579>)
until 2027-01-20, committed under Commission Decision 2011/833/EU. A draft
is not adopted." "" \
  $'#799 (its Annex IV logging requirements read against decision A75)'

say "done"
