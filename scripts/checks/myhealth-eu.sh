#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The MyHealth@EU self-assessment guard (#1423), for FerroFED's reading of
# the MyHealth@EU Requirements Catalogue v10.0.0. How it checks is our own
# design: no specification governs it.
#
# conformance/myhealth-eu.tsv has one row for every requirement id of the
# catalogue and one for its exception handling. The guard holds:
#
#   the ids       every id of the catalogue has exactly one row, under its
#                 own section number, and no other id has one;
#   the status    met, partly-met, waits-art-15-1, not-met, not-assessed or
#                 not-applicable; a met or not-applicable row names no
#                 issue, a waits-art-15-1 row names #1425, every row
#                 states FerroFED's conclusion, and a not-applicable
#                 row's conclusion names the public provision that assigns
#                 the requirement elsewhere (an act by its number, eHDSI or
#                 Xt-EHR) or says no read text assigns it;
#   the tree      each evidence item is a file of the tree, and its anchor,
#                 when it has one, is a heading of a Markdown file or a test
#                 function of a Rust file;
#   the renders   the badge file, the README block and the book page block
#                 equal what scripts/conformance/myhealth-eu.sh renders, the
#                 badge carries the EU emblem on EU blue, and the book
#                 summary lists the page;
#   no text       the catalogue is privileged-access: a conclusion is short,
#                 carries no quotation mark, no requirement verb and none of
#                 the catalogue's own terms, the page carries no quotation
#                 mark either, and no file of the tree is a copy of the
#                 catalogue or named as one.
#
# Usage:
#   scripts/checks/myhealth-eu.sh
#   scripts/checks/myhealth-eu.sh --self-test
# Needs awk, git, grep, jq, sed and shasum or sha256sum. Exit 1 naming each
# refusal; 2 on a usage error; 0 otherwise.
set -euo pipefail
export LC_ALL=C

readonly MAPPING=conformance/myhealth-eu.tsv
readonly BADGE=conformance/myhealth-eu-badge.json
readonly README=README.md
readonly PAGE=website/book/src/evaluate/myhealth-eu.md
readonly SUMMARY=website/book/src/SUMMARY.md
readonly RENDER=scripts/conformance/myhealth-eu.sh
readonly HEADER=$'id\tsection\tstatus\tevidence\tissue\tnote'
readonly NOTE_MAX=300
# The catalogue's ids with their section numbers, read from its table of
# contents: identifiers and numbers only, never a title.
readonly IDS='01=1.9 01.01=1.9.1 01.02=1.9.2
02=1.10 02.01=1.10.1 02.01.01=1.10.1.1 02.01.02=1.10.1.2 02.01.03=1.10.1.3
03=1.11 03.01=1.11.1 03.02=1.11.2 03.03=1.11.3 03.04=1.11.4
04=1.12 04.01=1.12.1 04.02=1.12.2 04.03=1.12.3 04.04=1.12.4
05=1.13 05.01=1.13.1 05.02=1.13.2 05.03=1.13.3
06=1.14 06.01=1.14.1 06.02=1.14.2 06.03=1.14.3
07=1.15 07.01=1.15.1 07.02=1.15.2 07.03=1.15.3 07.04=1.15.4
08=1.16 08.01=1.16.1 08.02=1.16.2 08.03=1.16.3
09=1.17 09.01=1.17.1 09.01.01=1.17.1.1 09.02=1.17.2
10=1.18 10.01=1.18.1 10.02=1.18.2 10.03=1.18.3
11=1.19 11.01=1.19.1 11.01.01=1.19.1.1 11.01.02=1.19.1.2 11.01.03=1.19.1.3
11.01.04=1.19.1.4 11.01.04.01=1.19.1.4.1 11.01.04.02=1.19.1.4.2
11.02=1.19.2 11.03=1.19.3 11.04=1.19.4
12=1.20 12.01=1.20.1
13=1.21 13.01=1.21.1 13.02=1.21.2 13.03=1.21.3
14=1.22 14.01=1.22.1 14.02=1.22.2 14.03=1.22.3
15=1.23 15.01=1.23.1 15.02=1.23.2 15.03=1.23.3
16=1.24 16.01=1.24.1 16.02=1.24.2 16.03=1.24.3
1.25=1.25'
# The SHA-256 and byte size of the v10.0.0 PDF export, so a committed copy is
# refused without the guard holding any of its text.
readonly CATALOGUE_SHA256=4743869bbd57564a81b567c86619523f73f2ff0fabfec9a12f78127fd128408a
readonly CATALOGUE_BYTES=10005748
# A conclusion is FerroFED's own words: no requirement verb and none of the
# catalogue's own names for the parties, which FerroFED writes in lower case.
readonly REFUSED_VERBS='must|shall|should'
readonly REFUSED_TERMS='NCPeH|NCP-A|NCP-B|Country of affiliation|Country of treatment'
# A not-applicable conclusion names its provision: an act by its number
# (2026/2083, Regulation (EU) 2025/327), an eHDSI specification or an
# Xt-EHR deliverable, or the plain statement that no read text assigns it.
readonly PROVISION='[0-9][0-9][0-9][0-9]/[0-9]+|eHDSI|Xt-EHR|no read text assigns it; our own reading'
readonly QUOTES=$'"|\xe2\x80\x9c|\xe2\x80\x9d|\xe2\x80\x9e|\xc2\xab|\xc2\xbb|\xe2\x80\x98'

failures=0

fail() {
  echo "::error::myhealth-eu: $*" >&2
  failures=$((failures + 1))
}

usage() {
  sed -n '/^# Usage:/,/^# Needs/p' "$0" >&2
  exit 2
}

# rows OUT: writes to OUT every refusal of the mapping's rows, one a line, in
# row order and, within a row, in check order. The mapping is read in one pass,
# then each evidence path is looked up once: whether it exists, the headings
# of each Markdown file, and the functions of each Rust file a test
# attribute marks, walking back over the attributes and comments above the
# fn, a multi-line attribute included, to the end of the item before it.
rows() {
  local out="$1"
  local work path markdown rust pair status=0
  work="$(mktemp -d)"
  # Each evidence path, once.
  awk -F'\t' '
    /^#/ || $0 == "" { next }
    {
      for (n = 1; n <= NF; n++) {
        rest = $n
        while (rest != "") {
          cut = index(rest, "; ")
          if (cut) { item = substr(rest, 1, cut - 1); rest = substr(rest, cut + 2) } else { item = rest; rest = "" }
          anchor = index(item, "::")
          print (anchor ? substr(item, 1, anchor - 1) : item)
        }
      }
    }
  ' "$MAPPING" | sort -u > "$work/paths"
  : > "$work/present"
  while IFS= read -r path; do
    case "$path" in
    /* | *..* | '' | - ) continue ;;
    *) ;;
    esac
    [[ -f "$path" ]] && printf '%s\n' "$path" >> "$work/present"
  done < "$work/paths"
  markdown=()
  rust=()
  while IFS= read -r path; do
    case "$path" in
    *.md) markdown+=("$path") ;;
    *.rs) rust+=("$path") ;;
    *) ;;
    esac
  done < "$work/present"
  : > "$work/headings"
  : > "$work/tests"
  if ((${#markdown[@]} > 0)); then
    awk '
      FNR == 1 { fence = 0 }
      /^```/ { fence = !fence; next }
      !fence && /^#+ / { h = $0; sub(/^#+ /, "", h); print FILENAME "\t" h }
    ' ${markdown[@]+"${markdown[@]}"} > "$work/headings"
  fi
  if ((${#rust[@]} > 0)); then
    awk '
      FNR == 1 { delete line }
      { line[FNR] = $0 }
      /fn [A-Za-z0-9_]+\(/ {
        found = 0
        for (k = FNR - 1; k > 0 && line[k] !~ /^[[:space:]]*$/ && line[k] !~ /[;{}][[:space:]]*$/; k--)
          if (line[k] ~ /^[[:space:]]*#\[.*test(\]|\()/) found = 1
        if (!found) next
        rest = $0
        while (match(rest, /fn [A-Za-z0-9_]+\(/)) {
          print FILENAME "\t" substr(rest, RSTART + 3, RLENGTH - 4)
          rest = substr(rest, RSTART + RLENGTH)
        }
      }
    ' ${rust[@]+"${rust[@]}"} > "$work/tests"
  fi
  for pair in $IDS; do
    printf '%s\n' "$pair"
  done > "$work/ids"
  awk -F'\t' -v ids="$work/ids" -v header="$HEADER" -v note_max="$NOTE_MAX" -v quotes="$QUOTES" \
    -v verbs="$REFUSED_VERBS" -v terms="$REFUSED_TERMS" -v provision="$PROVISION" -v apos="'" \
    -v mapping="$MAPPING" -v present="$work/present" -v headings="$work/headings" -v tests="$work/tests" '
    BEGIN {
      while ((getline l < present) > 0) exists[l] = 1
      while ((getline l < headings) > 0) heading[l] = 1
      while ((getline l < tests) > 0) tested[l] = 1
      while ((getline pair < ids) > 0) {
        eq = index(pair, "=")
        id = substr(pair, 1, eq - 1)
        section[id] = substr(pair, eq + 1)
        order[++known] = id
      }
      nquotes = split(quotes, quote, "|")
      word = "[^A-Za-z0-9_]"
    }
    function refuse(text) { print text }
    function words(text, re) { return text ~ ("(^|" word ")(" re ")(" word "|$)") }
    # The fields bash read assigns from the row with a tab as IFS: runs of
    # tabs split, leading ones dropped, the last field the rest.
    function fields(row, out,    k, cut) {
      sub(/^\t+/, "", row)
      for (k = 1; k < 6; k++) {
        cut = match(row, /\t+/)
        if (cut) { out[k] = substr(row, 1, RSTART - 1); row = substr(row, RSTART + RLENGTH) } else { out[k] = row; row = "" }
      }
      sub(/\t+$/, "", row)
      out[6] = row
    }
    function evidence(line, rest,    item, cut, path, anchor, at) {
      if (rest == "-" || rest == "") { refuse(mapping " line " line " names no evidence."); return }
      while (rest != "") {
        cut = index(rest, "; ")
        if (cut) { item = substr(rest, 1, cut - 1); rest = substr(rest, cut + 2) } else { item = rest; rest = "" }
        at = index(item, "::")
        path = at ? substr(item, 1, at - 1) : item
        anchor = at ? substr(item, at + 2) : ""
        if (path ~ /^\// || index(path, "..") || path == "") { refuse(mapping " line " line ": \"" path "\" is not a path inside the tree."); continue }
        if (!(path in exists)) { refuse(mapping " line " line ": " path " does not exist."); continue }
        if (anchor == "") continue
        if (path ~ /\.md$/) {
          if (!((path "\t" anchor) in heading)) refuse(mapping " line " line ": " path " has no heading \"" anchor "\".")
        } else if (path ~ /\.rs$/) {
          if (!((path "\t" anchor) in tested)) refuse(mapping " line " line ": " path " has no test \"" anchor "\".")
        } else refuse(mapping " line " line ": " path " takes no anchor; only a Markdown heading or a Rust test does.")
      }
    }
    function note_check(line, note,    q) {
      if (note == "" || note == "-") { refuse(mapping " line " line " states no conclusion in its note."); return }
      if (length(note) > note_max) refuse(mapping " line " line ": the note is longer than " note_max " characters; state the conclusion, never the requirement.")
      for (q = 1; q <= nquotes; q++) if (index(note, quote[q])) { refuse(mapping " line " line ": the note carries a quotation mark; the catalogue is never quoted."); break }
      if (words(tolower(note), verbs) || words(note, terms))
        refuse(mapping " line " line ": the note uses a requirement verb or a catalogue term; write FerroFED" apos "s conclusion in its own words.")
    }
    {
      row = $0
      if (row ~ /^#/ || row == "") next
      if (NF != 6) { refuse(mapping " line " NR " has not six tab-separated columns."); next }
      fields(row, f)
      id = f[1]; sec = f[2]; status = f[3]; ev = f[4]; issue = f[5]; note = f[6]
      if (id == "id") {
        if (row != header) refuse(mapping " header is not id, section, status, evidence, issue, note.")
        next
      }
      if (!(id in section)) { refuse(mapping " line " NR ": " id " is not a requirement id of the catalogue."); next }
      if (sec != section[id]) refuse(mapping " line " NR ": " id " is section " section[id] " of the catalogue, not " sec ".")
      if (id in seen) refuse(mapping " line " NR ": " id " has a second row."); else seen[id] = 1
      evidence(NR, ev)
      note_check(NR, note)
      if (issue != "-" && issue !~ /^#[0-9]+( #[0-9]+)*$/) refuse(mapping " line " NR ": the issue is - or #N, several separated by one space.")
      if (status == "met" || status == "not-applicable") {
        if (issue != "-") refuse(mapping " line " NR ": a " status " row names no issue.")
        if (status == "not-applicable" && note !~ provision)
          refuse(mapping " line " NR ": a not-applicable row names the provision that assigns it elsewhere, or says no read text assigns it; our own reading.")
      } else if (status == "waits-art-15-1") {
        if (index(" " issue " ", " #1425 ") == 0) refuse(mapping " line " NR ": a waits-art-15-1 row names #1425.")
      } else if (status != "partly-met" && status != "not-met" && status != "not-assessed")
        refuse(mapping " line " NR ": status \"" status "\" is not met, partly-met, waits-art-15-1, not-met, not-assessed or not-applicable.")
    }
    END { for (i = 1; i <= known; i++) if (!(order[i] in seen)) refuse(mapping " has no row for " order[i] ".") }
  ' "$MAPPING" > "$out" || status=1
  rm -rf -- "$work"
  return "$status"
}

# sha256 FILE: the hex digest of FILE.
sha256() {
  local file="$1"
  if command -v sha256sum > /dev/null; then sha256sum "$file" | cut -c1-64; else shasum -a 256 "$file" | cut -c1-64; fi
}

# check_copies: no file of the tree is the catalogue or named as one.
check_copies() {
  local path
  while IFS= read -r path; do
    fail "$path is named as the Requirements Catalogue, which the repository never holds."
  done < <(git ls-files --cached --others --exclude-standard |
    grep -Ei 'requirements[^/]*catalog|ehdsi[^/]*requirement|myhealth[^/]*requirement' || true)
  while IFS= read -r -d '' path; do
    [[ "$(sha256 "$path")" == "$CATALOGUE_SHA256" ]] &&
      fail "${path#./} is a copy of the Requirements Catalogue, which the repository never holds."
  done < <(find . \( -name .git -o -name target -o -name node_modules \) -prune -o \
    -type f -size "${CATALOGUE_BYTES}c" -print0)
}

check_renders() {
  local fresh
  fresh="$(mktemp)"
  if bash "$RENDER" --badge > "$fresh" 2> /dev/null; then
    diff -q "$fresh" "$BADGE" > /dev/null 2>&1 ||
      fail "$BADGE is stale (run $RENDER --write)."
  else
    fail "$RENDER could not render the badge."
  fi
  jq -e '.namedLogo == "europeanunion" and .labelColor == "#003399"' "$BADGE" > /dev/null 2>&1 ||
    fail "$BADGE carries no EU emblem on EU blue."
  if bash "$RENDER" --readme-block > "$fresh" 2> /dev/null; then
    sed -n '/^<!-- myhealth-eu:begin -->$/,/^<!-- myhealth-eu:end -->$/p' "$README" | diff -q "$fresh" - > /dev/null ||
      fail "the $README myhealth-eu block is stale (run $RENDER --write)."
  else
    fail "$RENDER could not render the README block."
  fi
  if bash "$RENDER" --page-block > "$fresh" 2> /dev/null; then
    sed -n '/^<!-- myhealth-eu:begin -->$/,/^<!-- myhealth-eu:end -->$/p' "$PAGE" | diff -q "$fresh" - > /dev/null ||
      fail "the $PAGE block is stale (run $RENDER --write)."
  else
    fail "$RENDER could not render the page block."
  fi
  rm -f -- "$fresh"
  if grep -Eq "$QUOTES" "$PAGE"; then
    fail "$PAGE carries a quotation mark; the catalogue is never quoted."
  fi
  grep -Fq '(evaluate/myhealth-eu.md)' "$SUMMARY" || fail "$SUMMARY does not list $PAGE."
}

run() {
  local refusal refusals
  for f in "$MAPPING" "$BADGE" "$README" "$PAGE" "$SUMMARY" "$RENDER"; do
    [[ -f "$f" ]] || {
      fail "$f is missing."
      finish
      return
    }
  done
  refusals="$(mktemp)"
  if rows "$refusals"; then
    while IFS= read -r refusal; do
      fail "$refusal"
    done < "$refusals"
  else
    fail "could not read $MAPPING."
  fi
  rm -f -- "$refusals"
  check_renders
  check_copies
  finish
}

finish() {
  if [[ "$failures" -gt 0 ]]; then
    echo "myhealth-eu: $failures refusals." >&2
    exit 1
  fi
  echo "myhealth-eu: every catalogue id has its row, its evidence and its rendering, and no catalogue text is held."
}

self_test() {
  local script render status
  # Global, so the EXIT trap still sees it after the function returns.
  work="$(mktemp -d)"
  trap 'rm -rf -- "$work"' EXIT
  script="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
  render="$(cd "$(dirname "${BASH_SOURCE[0]}")/../conformance" && pwd)/myhealth-eu.sh"
  repo="$work/repo"
  flunk() {
    echo "myhealth-eu: self-test failed: $*" >&2
    cat "$work/out" >&2
    exit 1
  }
  expect() {
    local name="$1" want="$2" pattern="${3:-}"
    status=0
    (cd "$repo" && bash scripts/checks/myhealth-eu.sh) > "$work/out" 2>&1 || status=$?
    [[ "$status" -eq "$want" ]] || flunk "$name exited $status, wanted $want."
    [[ -z "$pattern" ]] || grep -Fq -- "$pattern" "$work/out" || flunk "$name did not say \"$pattern\"."
  }
  # The fixture: every id met on one page, the renders written, a page,
  # a summary, a heading and a test, in a git repository of its own.
  fixture() {
    rm -rf -- "$repo"
    mkdir -p "$repo/scripts/checks" "$repo/scripts/conformance" "$repo/conformance" \
      "$repo/docs" "$repo/website/book/src/evaluate" "$repo/tests"
    cp "$script" "$repo/scripts/checks/myhealth-eu.sh"
    cp "$render" "$repo/scripts/conformance/myhealth-eu.sh"
    cp -R "$(dirname "$render")/lib" "$repo/scripts/conformance/lib"
    cp -R "$(dirname "$script")/badge-logos" "$repo/scripts/checks/badge-logos"
    printf '# Evidence\n\n## The evidence\n' > "$repo/docs/evidence.md"
    printf '#[test]\nfn a_test() {}\n\nfn not_a_test() {}\n\n#[tokio::test]\n#[expect(\n    clippy::panic_in_result_fn,\n    reason = "a test asserts"\n)]\nasync fn an_expecting_test() {}\n' > "$repo/tests/it.rs"
    {
      printf '# a comment\n%s\n' "$HEADER"
      for pair in $IDS; do
        printf '%s\t%s\tmet\tdocs/evidence.md; docs/evidence.md::The evidence; tests/it.rs::a_test\t-\tThe gateway does its share.\n' \
          "${pair%%=*}" "${pair#*=}"
      done
    } > "$repo/$MAPPING"
    printf '# MyHealth@EU\n\n<!-- myhealth-eu:begin -->\n<!-- myhealth-eu:end -->\n' > "$repo/$PAGE"
    printf '# FerroFED\n\n<!-- myhealth-eu:begin -->\n<!-- myhealth-eu:end -->\n' > "$repo/$README"
    printf -- '- [MyHealth@EU](evaluate/myhealth-eu.md)\n' > "$repo/$SUMMARY"
    (cd "$repo" && bash scripts/conformance/myhealth-eu.sh --write > /dev/null &&
      git init -q . && git add -A)
  }
  # row ID FIELD VALUE: set one field of ID's row; a FIELD of 0 drops it.
  row() {
    local id="$1" field="$2" value="${3:-}"
    awk -F'\t' -v OFS='\t' -v id="$id" -v field="$field" -v value="$value" '
      $1 == id && field == 0 { next }
      $1 == id { $field = value }
      { print }
    ' "$repo/$MAPPING" > "$work/mapping" && mv "$work/mapping" "$repo/$MAPPING"
  }
  rerender() {
    (cd "$repo" && bash scripts/conformance/myhealth-eu.sh --write > /dev/null)
  }

  fixture
  expect "a complete mapping" 0 "every catalogue id has its row"

  row 07.04 0
  rerender
  expect "an id with no row" 1 "has no row for 07.04"
  fixture
  awk -F'\t' '$1 == "12"' "$repo/$MAPPING" > "$work/twelve"
  cat "$work/twelve" >> "$repo/$MAPPING"
  rerender
  expect "an id with two rows" 1 "12 has a second row"
  fixture
  row 03 1 '17'
  rerender
  expect "an id the catalogue does not have" 1 "17 is not a requirement id"
  fixture
  row 05.02 2 '1.13.3'
  rerender
  expect "an id under another section" 1 "05.02 is section 1.13.2 of the catalogue, not 1.13.3"
  fixture
  row 06 3 compliant
  rerender
  expect "an unknown status" 1 "status \"compliant\""
  fixture
  row 06 5 '#12'
  rerender
  expect "a met row naming an issue" 1 "a met row names no issue"
  fixture
  row 06 3 waits-art-15-1
  row 06 5 '#12'
  rerender
  expect "a waiting row without the act's issue" 1 "names #1425"
  row 06 5 '#12 #1425'
  rerender
  expect "a waiting row with the act's issue" 0
  fixture
  row 06 3 not-applicable
  rerender
  expect "a not-applicable row naming no provision" 1 "names the provision"
  row 06 6 'The contact points do it (2026/2083 Art 3(6)).'
  rerender
  expect "a not-applicable row naming an act" 0
  row 06 6 'No read text assigns it; our own reading.'
  rerender
  expect "a not-applicable row in another case" 1 "names the provision"
  row 06 6 'The contact point does it; no read text assigns it; our own reading.'
  rerender
  expect "a not-applicable row saying no text assigns it" 0
  fixture
  row 06 3 not-met
  row 06 5 '#12,#13'
  rerender
  expect "issues not separated by one space" 1 "the issue is - or #N"
  fixture
  row 06 6 -
  rerender
  expect "a row with no conclusion" 1 "states no conclusion"
  fixture
  row 06 6 'The gateway answers "as written" by the catalogue.'
  rerender
  expect "a quoted note" 1 "carries a quotation mark"
  fixture
  row 06 6 $'The gateway answers \xe2\x80\x9cas written\xe2\x80\x9d.'
  rerender
  expect "a note in curly quotes" 1 "carries a quotation mark"
  fixture
  row 06 6 'The national infrastructure shall make it available.'
  rerender
  expect "a requirement verb" 1 "requirement verb or a catalogue term"
  fixture
  row 06 6 'The NCPeH answers.'
  rerender
  expect "a catalogue term" 1 "requirement verb or a catalogue term"
  fixture
  row 06 6 "$(printf 'x%.0s' $(seq 1 301))"
  rerender
  expect "a long note" 1 "longer than 300 characters"
  fixture
  row 06 4 missing.md
  rerender
  expect "evidence that does not exist" 1 "missing.md does not exist"
  fixture
  row 06 4 'tests/it.rs::not_a_test'
  rerender
  expect "a function that is no test" 1 "has no test \"not_a_test\""
  row 06 4 'tests/it.rs::an_expecting_test'
  rerender
  expect "a test under a multi-line attribute" 0
  fixture
  row 06 4 "docs/evidence.md::No such heading"
  rerender
  expect "a heading that does not exist" 1 "has no heading \"No such heading\""
  fixture
  row 06 3 partly-met
  expect "a badge and blocks not rendered again" 1 "is stale"
  fixture
  printf 'The catalogue says "x".\n' >> "$repo/$PAGE"
  expect "a quotation on the page" 1 "$PAGE carries a quotation mark"
  fixture
  printf '\n' > "$repo/$SUMMARY"
  expect "a page the summary does not list" 1 "does not list"
  fixture
  printf 'x' > "$repo/docs/eHDSI Requirements Catalogue v10.0.0.txt"
  expect "a file named as the catalogue" 1 "is named as the Requirements Catalogue"
  echo "myhealth-eu: self-test passed."
}

case "${1:-}" in
--self-test)
  [[ $# -eq 1 ]] || usage
  self_test
  ;;
"")
  cd "$(dirname "$0")/../.."
  run
  ;;
*) usage ;;
esac
