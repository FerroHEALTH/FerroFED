#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# Whether a pull request's change reaches the Rust tier of CI (#2165). How it
# decides is our own design: no specification governs it.
#
# It reads the changed paths, one a line, on standard input and prints
# cargo=true or cargo=false. A change reaches the Rust tier unless every
# changed path is a scripts/checks/*.sh file that no Rust-tier input reads.
# The Rust-tier inputs are the detect job of .github/workflows/ci.yml, which
# selects the lanes, the jobs whose `if` reads its cargo output, the
# composite actions, and the Rust trees (app, crates, tools, fuzz, perf,
# Cargo.toml); a script any of them names is read, and so is each script a
# read script names. A bare file
# name names every script of that name, so a script can count as read when
# it is not, never the reverse; a script named only through a variable is
# not found, and none of the Rust-tier inputs names one so.
#
# Usage:
#   git diff --name-only BASE HEAD | scripts/checks/rust-tier.sh
#   scripts/checks/rust-tier.sh --self-test
# Needs git, grep, sort and yq (mikefarah, v4). Exit 2 on a usage error;
# 0 otherwise.
set -euo pipefail
export LC_ALL=C

readonly CI=.github/workflows/ci.yml
readonly REFERENCE='[A-Za-z0-9_./-]*[A-Za-z0-9_-]\.sh'

# rust_inputs: the text the Rust tier reads, other than the scripts.
rust_inputs() {
  local tree trees=()
  yq '.jobs | with_entries(select(.key == "detect" or ((.value.if // "") | test("outputs\.cargo"))))' "$CI"
  for tree in app crates tools fuzz perf Cargo.toml .github/actions; do
    [[ -e "$tree" ]] && trees+=("$tree")
  done
  if ((${#trees[@]} > 0)); then
    git grep -h -I -E -o -- "$REFERENCE" ${trees[@]+"${trees[@]}"} || true
  fi
}

# read_scripts: every tracked script the Rust tier reads, one a line,
# sorted. A reference, its leading ./, ../ and / taken off, names each
# script whose path is the reference or ends in / and the reference. A
# script's whole-line comments run nothing, so they name nothing.
read_scripts() {
  local work count=-1
  work="$(mktemp -d)"
  rust_inputs | grep -E -o -- "$REFERENCE" > "$work/references" || true
  git ls-files -- 'scripts/*.sh' 'scripts/**/*.sh' > "$work/scripts"
  : > "$work/read"
  # Each round adds the scripts the read scripts name, until none is new.
  while [[ "$(wc -l < "$work/read")" -ne "$count" ]]; do
    count="$(wc -l < "$work/read")"
    awk '
      NR == FNR {
        while (sub(/^(\.\.?\/|\/)/, "")) {}
        named[$0] = 1
        next
      }
      {
        rest = $0
        while (1) {
          if (rest in named) { print; break }
          cut = index(rest, "/")
          if (!cut) break
          rest = substr(rest, cut + 1)
        }
      }
    ' "$work/references" "$work/scripts" | sort -u > "$work/next"
    mv "$work/next" "$work/read"
    if [[ -s "$work/read" ]]; then
      tr '\n' '\0' < "$work/read" | xargs -0 cat | grep -v -E '^[[:space:]]*#' |
        grep -E -o -- "$REFERENCE" >> "$work/references" || true
    fi
  done
  cat "$work/read"
  rm -rf -- "$work"
}

# decide: cargo=true or cargo=false for the changed paths on stdin.
decide() {
  local path changed=() read
  while IFS= read -r path; do
    [[ -n "$path" ]] && changed+=("$path")
  done
  if ((${#changed[@]} == 0)); then
    echo "cargo=true"
    return
  fi
  for path in ${changed[@]+"${changed[@]}"}; do
    case "$path" in
    scripts/checks/*/*)
      echo "cargo=true"
      return
      ;;
    scripts/checks/*.sh) ;;
    *)
      echo "cargo=true"
      return
      ;;
    esac
  done
  read="$(read_scripts)"
  for path in ${changed[@]+"${changed[@]}"}; do
    if grep -Fxq -- "$path" <<< "$read"; then
      echo "cargo=true"
      return
    fi
  done
  echo "cargo=false"
}

self_test() {
  local script repo
  # Global, so the EXIT trap still sees it after the function returns.
  script="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
  work="$(mktemp -d)"
  trap 'rm -rf -- "$work"' EXIT
  repo="$work/repo"
  mkdir -p "$repo/.github/workflows" "$repo/scripts/checks" "$repo/app/server/src"
  cat > "$repo/$CI" << 'EOF'
jobs:
  guards:
    steps:
      - run: scripts/checks/tier-one.sh
  detect:
    steps:
      - run: echo
  validator:
    needs: detect
    if: needs.detect.outputs.cargo == 'true'
    steps:
      - run: scripts/checks/validator.sh
      - run: scripts/conformance/render.sh --check
EOF
  printf '#!/usr/bin/env bash\necho tier one\n' > "$repo/scripts/checks/tier-one.sh"
  printf '#!/usr/bin/env bash\nbash scripts/checks/helper.sh\n' > "$repo/scripts/checks/validator.sh"
  printf '#!/usr/bin/env bash\necho helper\n' > "$repo/scripts/checks/helper.sh"
  mkdir -p "$repo/scripts/conformance"
  cat > "$repo/scripts/conformance/render.sh" << 'EOF'
#!/usr/bin/env bash
# scripts/checks/render.sh holds what this renders.
source "$(dirname "${BASH_SOURCE[0]}")/../checks/shared.sh"
EOF
  printf '#!/usr/bin/env bash\necho shared\n' > "$repo/scripts/checks/shared.sh"
  printf '#!/usr/bin/env bash\necho the guard of the render\n' > "$repo/scripts/checks/render.sh"
  printf '#!/usr/bin/env bash\necho read by a test\n' > "$repo/scripts/checks/tested.sh"
  printf 'const SCRIPT: &str = "scripts/checks/tested.sh";\n' > "$repo/app/server/src/lib.rs"
  (cd "$repo" && git init -q . && git add -A)
  expect() {
    local name="$1" want="$2" got
    shift 2
    got="$(cd "$repo" && printf '%s\n' "$@" | bash "$script")"
    [[ "$got" == "cargo=$want" ]] || {
      echo "rust-tier: self-test failed: $name gave $got, wanted cargo=$want." >&2
      exit 1
    }
  }
  expect "a guard only tier one runs" false scripts/checks/tier-one.sh
  expect "a new guard nothing names" false scripts/checks/new.sh
  expect "a script a Rust-tier job runs" true scripts/checks/validator.sh
  expect "a script a Rust-tier script runs" true scripts/checks/helper.sh
  expect "a script a Rust file names" true scripts/checks/tested.sh
  expect "a guard beside a Rust file" true scripts/checks/tier-one.sh app/server/src/lib.rs
  expect "a file under scripts/checks that is no script" true scripts/checks/data.tsv
  expect "a file in a directory under scripts/checks" true scripts/checks/lib/x.sh
  expect "a guard a Rust-tier script names in a comment and its own name elsewhere" false scripts/checks/render.sh
  expect "a library a Rust-tier script sources by a relative path" true scripts/checks/shared.sh
  expect "no change" true
  echo "rust-tier: self-test passed."
}

case "${1:-}" in
"") cd "$(git rev-parse --show-toplevel)" && decide ;;
--self-test) self_test ;;
*)
  sed -n '/^# Usage:/,/^# Needs/p' "$0" >&2
  exit 2
  ;;
esac
