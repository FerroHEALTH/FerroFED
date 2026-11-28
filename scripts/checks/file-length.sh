#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# File-length guard: a hand-written Rust file is at most $HARD lines, and a
# file over $SOFT lines is split into a module folder before it grows further.
# A Markdown page of the book under website/book/src/ is held to the same
# limits and the same allow-list, and splits into pages of its chapter.
#
# Generated files (a `@generated` banner on the first line) and vendored trees
# are outside the rule. A file listed in scripts/checks/file-length-allow.txt
# is a known breach with the issue that splits it: it passes while it does not
# grow past the line count recorded beside it (the ratchet), and its entry is
# removed by the split. A listed file that shrank passes with a note, and
# --update lowers its entry; --update never raises an entry and never adds
# one, so the list only tightens (#1463). A file over $SOFT and under $HARD
# that is not listed is reported as a warning, never a failure.
#
# Usage:
#   scripts/checks/file-length.sh            check every tracked .rs file and
#                                            every tracked book page
#   scripts/checks/file-length.sh --files F…  check the named files
#   scripts/checks/file-length.sh --update    lower each entry to its file's
#                                            length and drop the entries of
#                                            files gone or back under $SOFT;
#                                            refused while a listed file grew
#   scripts/checks/file-length.sh --self-test prove each refusal and each pass
#                                            against fixture repositories
#   --root DIR                               check the git tree at DIR instead
#                                            of this repository (the self-test)
# Exit 1 on a hard breach or a listed file that grew; 0 otherwise.
set -euo pipefail
self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
root="$(dirname "$0")/../.."

SOFT=750
HARD=1000
ALLOW=scripts/checks/file-length-allow.txt

note() { printf '  %s\n' "$*"; }

# The self-test builds one fixture repository per case in a temporary
# directory and runs this guard over it: a Rust file and a book page over the
# limit fail, a listed page passes until it grows, and the near misses pass.
self_test() {
  local work failed=0 n=0
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # expand $work now: the local is gone at EXIT.
  trap "rm -rf '$work'" EXIT
  # fixture DIR PATH LINES [FIRST]: a tracked file of LINES lines at PATH.
  fixture() {
    local dir="$1" path="$2" count="$3" first="${4:-}"
    mkdir -p "$(dirname "$dir/$path")"
    {
      if [[ -n "$first" ]]; then
        printf '%s\n' "$first"
        count=$((count - 1))
      fi
      seq 1 "$count"
    } > "$dir/$path"
    git -C "$dir" add -- "$path"
  }
  # case_dir: a fresh git repository for one case, named in $d.
  case_dir() {
    n=$((n + 1))
    mkdir -p "$work/$n"
    git -C "$work/$n" init -q
    d="$work/$n"
  }
  # expect WANT NAME DIR: the guard over DIR exits WANT.
  expect() {
    local want="$1" name="$2" dir="$3" status=0
    bash "$self" --root "$dir" > /dev/null 2>&1 || status=$?
    if [[ "$status" -ne "$want" ]]; then
      echo "file-length: self-test failed: $name exited $status, wanted $want." >&2
      failed=1
    fi
  }
  # updates WANT NAME DIR: the guard's --update over DIR exits WANT.
  updates() {
    local want="$1" name="$2" dir="$3" status=0
    bash "$self" --root "$dir" --update > /dev/null 2>&1 || status=$?
    if [[ "$status" -ne "$want" ]]; then
      echo "file-length: self-test failed: $name exited $status, wanted $want." >&2
      failed=1
    fi
  }
  # entry_is NAME DIR WANT: the allow-list of DIR holds WANT as its entries.
  entry_is() {
    local name="$1" dir="$2" want="$3" got=""
    if [[ -f "$dir/$ALLOW" ]]; then
      got="$(grep -v '^#' "$dir/$ALLOW" || true)"
    fi
    if [[ "$got" != "$want" ]]; then
      echo "file-length: self-test failed: $name: the list holds '$got', wanted '$want'." >&2
      failed=1
    fi
  }
  # allow DIR LINES PATH: an allow-list entry for PATH at LINES.
  allow() {
    local dir="$1" lines="$2" path="$3"
    mkdir -p "$dir/scripts/checks"
    printf '%s %s #1\n' "$lines" "$path" > "$dir/$ALLOW"
  }
  local d
  case_dir; fixture "$d" crates/a/src/big.rs $((HARD + 1))
  expect 1 "a Rust file over $HARD lines" "$d"
  case_dir; fixture "$d" website/book/src/operate/big.md $((HARD + 1))
  expect 1 "a book page over $HARD lines" "$d"
  case_dir; fixture "$d" website/book/src/big.md $((HARD + 1))
  allow "$d" $((HARD + 1)) website/book/src/big.md
  expect 0 "a listed book page at its recorded count" "$d"
  case_dir; fixture "$d" crates/a/src/small.rs 10
  allow "$d" $((HARD + 1)) crates/a/src/gone.rs
  expect 1 "an entry for a file that does not exist" "$d"
  case_dir; fixture "$d" crates/a/src/big.rs $((HARD + 1))
  allow "$d" "$HARD" crates/a/src/big.rs
  expect 1 "a listed Rust file that grew" "$d"
  case_dir; fixture "$d" crates/a/src/big.rs $((HARD + 1))
  allow "$d" 'HARD+1' crates/a/src/big.rs
  expect 1 "an entry whose count is no number" "$d"
  case_dir; fixture "$d" crates/a/src/big.rs "$SOFT"
  allow "$d" $((HARD + 1)) crates/a/src/big.rs
  expect 1 "a listed Rust file back under $SOFT" "$d"
  case_dir; fixture "$d" crates/a/src/big.rs $((HARD + 1))
  allow "$d" $((HARD + 5)) crates/a/src/big.rs
  expect 0 "a listed Rust file that shrank" "$d"
  # The ratchet only tightens: --update lowers a shrunk entry, drops a gone
  # one, refuses a grown one with the list unchanged, and adds no new breach.
  case_dir; fixture "$d" crates/a/src/big.rs $((HARD + 1))
  allow "$d" $((HARD + 5)) crates/a/src/big.rs
  updates 0 "--update over a listed file that shrank" "$d"
  entry_is "--update lowers a shrunk entry" "$d" "$((HARD + 1)) crates/a/src/big.rs #1"
  expect 0 "the lowered entry" "$d"
  case_dir; fixture "$d" crates/a/src/small.rs 10
  allow "$d" $((HARD + 1)) crates/a/src/gone.rs
  updates 0 "--update over an entry whose file is gone" "$d"
  entry_is "--update drops a gone entry" "$d" ""
  case_dir; fixture "$d" crates/a/src/big.rs "$SOFT"
  allow "$d" $((HARD + 1)) crates/a/src/big.rs
  updates 0 "--update over a listed file back under $SOFT" "$d"
  entry_is "--update drops an entry back under $SOFT" "$d" ""
  case_dir; fixture "$d" crates/a/src/big.rs $((HARD + 2))
  allow "$d" $((HARD + 1)) crates/a/src/big.rs
  updates 1 "--update over a listed file that grew" "$d"
  entry_is "--update never raises an entry" "$d" "$((HARD + 1)) crates/a/src/big.rs #1"
  case_dir; fixture "$d" crates/a/src/big.rs $((HARD + 1))
  updates 1 "--update over an unlisted breach" "$d"
  entry_is "--update never adds an entry" "$d" ""
  case_dir
  fixture "$d" website/book/src/long.md $((SOFT + 1))
  fixture "$d" crates/a/src/long.rs $((SOFT + 1))
  fixture "$d" docs/big.md $((HARD + 1))
  fixture "$d" crates/a/vendor/big.rs $((HARD + 1))
  fixture "$d" crates/a/src/gen.rs $((HARD + 1)) '// @generated by a fixture'
  expect 0 "the near misses (over $SOFT only, outside the book, vendored, generated)" "$d"
  if [[ "$failed" -ne 0 ]]; then
    exit 1
  fi
  echo "file-length: self-test OK."
}

mode=check
files=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --files) mode=files; shift; while [[ $# -gt 0 ]] && [[ "${1#--}" = "$1" ]]; do files+=("$1"); shift; done ;;
    --update) mode=update; shift ;;
    --root) root="$2"; shift 2 ;;
    --self-test) self_test; exit 0 ;;
    *) printf 'file-length: unknown argument %s\n' "$1" >&2; exit 2 ;;
  esac
done
cd "$root"

if [[ "$mode" != "files" ]]; then
  while IFS= read -r f; do files+=("$f"); done < <(git ls-files -- '*.rs' 'website/book/src/*.md' ':(glob,exclude)**/vendor/**')
fi

fail=0
warn=0
# --update lowers the list to what the tree holds and never raises it.
if [[ "$mode" = "update" ]] && [[ -f "$ALLOW" ]]; then
  kept=()
  while IFS=' ' read -r recorded path tag; do
    case "$recorded" in
    '' | \#*) continue ;;
    *) ;;
    esac
    if [[ ! "$recorded" =~ ^[0-9]+$ ]]; then
      note "FAIL $path: its allow-list entry records '$recorded', not a line count"
      exit 1
    fi
    [[ -f "$path" ]] || { note "dropped $path: the file is gone"; continue; }
    n=$(wc -l < "$path" | tr -d " ")
    if [[ "$n" -gt "$recorded" ]]; then
      note "FAIL $path: $n lines, listed at $recorded; --update never raises an entry, split the file"
      exit 1
    elif [[ "$n" -le "$SOFT" ]]; then
      note "dropped $path: $n lines, under $SOFT"
      continue
    fi
    kept+=("$n $path $tag")
  done < "$ALLOW"
  {
    printf '# Known file-length breaches: "<lines> <path> #<issue>". A listed file passes\n'
    printf '# while it does not grow past its recorded count; the split removes the entry.\n'
    for k in ${kept[@]+"${kept[@]}"}; do printf '%s\n' "$k"; done | sort -k2
  } > "$ALLOW.tmp" && mv "$ALLOW.tmp" "$ALLOW"
  note "lowered $ALLOW to ${#kept[@]} entries"
fi
# An unlisted breach is never written down: the check below still fails it.
[[ "$mode" = "update" ]] && mode=check
# A listed path that no longer exists is a stale entry: the split removed the
# file, so the entry goes with it.
if [[ "$mode" = "check" ]] && [[ -f "$ALLOW" ]]; then
  while IFS=' ' read -r first path _; do
    case "$first" in
    '' | \#*) continue ;;
    *) ;;
    esac
    [[ -f "$path" ]] && continue
    note "FAIL $path is listed but does not exist; remove its allow-list entry"
    fail=1
  done < "$ALLOW"
fi
# A file under vendor/ is vendored, and a template under a generator's
# src/templates/ is the text of one generated file, embedded verbatim, so
# both are generated output in source form.
checked=()
for f in ${files[@]+"${files[@]}"}; do
  [[ -f "$f" ]] || continue
  case "$f" in
  */vendor/* | */src/templates/*) continue ;;
  *) ;;
  esac
  checked+=("$f")
done
# One pass over every file: the files whose first line carries a `@generated`
# banner, then the line count of each, as `wc -l` counts them.
work="$(mktemp -d)"
# shellcheck disable=SC2064 # expand $work now: the local is gone at EXIT.
trap "rm -rf '$work'" EXIT
: > "$work/generated"
: > "$work/counts"
: > "$work/checked"
if [[ ${#checked[@]} -gt 0 ]]; then
  printf '%s\n' ${checked[@]+"${checked[@]}"} > "$work/checked"
  # shellcheck disable=SC2016 # the awk program is single-quoted so the shell expands none of it.
  printf '%s\0' ${checked[@]+"${checked[@]}"} |
    xargs -0 awk 'FNR == 1 { if (index($0, "@generated")) print FILENAME; nextfile }' > "$work/generated"
  printf '%s\0' ${checked[@]+"${checked[@]}"} | xargs -0 wc -l > "$work/counts"
fi
allow_list=/dev/null
[[ -f "$ALLOW" ]] && allow_list="$ALLOW"
# Every verdict in the order the files are listed: a listed file against its
# recorded count, any other against $SOFT and $HARD. The last line is
# "<fail> <warn>".
verdicts="$(awk -v soft="$SOFT" -v hard="$HARD" -v allow="$allow_list" -v gen="$work/generated" -v counts="$work/counts" '
  BEGIN {
    while ((getline line < allow) > 0) {
      split(line, part, " ")
      if (part[1] ~ /^#/ || part[2] == "") continue
      if (!(part[2] in recorded)) { recorded[part[2]] = part[1]; tag[part[2]] = part[3] }
    }
    while ((getline line < gen) > 0) generated[line] = 1
    while ((getline line < counts) > 0) {
      sub(/^[ \t]+/, "", line)
      n = line; sub(/[ \t].*$/, "", n)
      name = line; sub(/^[0-9]+[ \t]+/, "", name)
      count[name] = n
    }
    fail = 0; warn = 0
  }
  {
    f = $0
    if (f in generated) next
    n = count[f] + 0
    if (f in recorded) {
      r = recorded[f]
      if (r !~ /^[0-9]+$/) {
        printf "  FAIL %s: its allow-list entry records \x27%s\x27, not a line count\n", f, r; fail = 1
      } else if (n > r + 0) {
        printf "  FAIL %s: %d lines, listed at %s (%s); a listed file may not grow, split it\n", f, n, r, tag[f]; fail = 1
      } else if (n <= soft) {
        printf "  FAIL %s: %d lines, under the limit; remove its allow-list entry\n", f, n; fail = 1
      } else if (n < r + 0) {
        printf "  note: %s shrank to %d lines from %s; --update lowers its entry\n", f, n, r
      }
      next
    }
    if (n > hard) {
      hint = (f ~ /\.md$/) ? "pages of its chapter in SUMMARY.md" : "a module folder"
      printf "  FAIL %s: %d lines, over the hard limit of %d; split it into %s\n", f, n, hard, hint; fail = 1
    } else if (n > soft) {
      printf "  warn %s: %d lines, over %d; split it before it grows\n", f, n, soft; warn++
    }
  }
  END { print fail, warn }
' "$work/checked")"
summary="${verdicts##*$'\n'}"
if [[ "$verdicts" == *$'\n'* ]]; then
  printf '%s\n' "${verdicts%$'\n'*}"
fi
read -r found_fail warn <<< "$summary"
[[ "$found_fail" -eq 1 ]] && fail=1

if [[ "$fail" -eq 0 ]]; then
  note "OK: no hand-written .rs file or book page over $HARD lines outside the allow-list ($warn over $SOFT unlisted)"
fi
exit "$fail"
