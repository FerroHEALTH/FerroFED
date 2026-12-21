#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The gated-test placement guard: a test behind an opt-in gate lives in the
# module the CI job of that gate selects, because a gated test anywhere else
# returns early in every job and never runs (no specification governs this:
# our own design). The gate is FERROFED_E2E, the container tests. A gated
# file passes only at <dir>/<crate>/tests/it/e2e.rs or under
#                      <dir>/<crate>/tests/it/e2e/, the paths whose tests
#                      nextest names e2e::…, and the e2e job must set the gate
#                      and select test(/^e2e::/) across the workspace. It
#                      must also run on every pull request and push that
#                      reaches the server's tests, with no path filter on the
#                      triggers and no condition beyond the detect job's
#                      (scripts/checks/affected.sh, #2521) and the merge
#                      group's skip (the light merge queue, owner
#                      2026-11-25), and conclusion must need it, so a change
#                      to the auth, credentials or config code, the testkit,
#                      an e2e fixture or any input the detection does not
#                      know always runs the container tests (#1187).
# A Rust file is gated when a line outside a comment calls the gate's check
# (e2e_enabled) or names its variable or constant. The
# testkit's src/, which defines the e2e gate, is outside the rule.
#
# Usage:
#   scripts/checks/e2e-placement.sh              check every tracked .rs file
#   scripts/checks/e2e-placement.sh --self-test  prove the refusals and passes
# Exit 1 naming each misplaced file or a workflow that stopped selecting the
# gated tests; 0 otherwise.
set -euo pipefail
cd "$(dirname "$0")/../.."

readonly WORKFLOW=.github/workflows/ci.yml
readonly E2E_PATTERN='e2e_enabled[[:space:]]*\(|FERROFED_E2E|E2E_GATE'
readonly E2E_IF="github.event_name != 'merge_group' && needs.detect.outputs.cargo == 'true' && needs.detect.outputs.server == 'true'"

# is_gated FILE PATTERN: whether FILE matches PATTERN on a line that is not a
# comment.
is_gated() {
  local file="$1" pattern="$2"
  grep -q -E "$pattern" < <(grep -v -E '^[[:space:]]*//' "$file")
}

# may_be_e2e PATH: whether a file behind the e2e gate may sit at PATH.
may_be_e2e() {
  local path="$1"
  case "$path" in
    tools/ferrofed-testkit/src/*) return 0 ;;
    *) ;;
  esac
  [[ "$path" =~ ^[^/]+/[^/]+/tests/it/e2e(\.rs|/.+\.rs)$ ]]
}

# check_file PATH FILE: reports PATH when FILE is gated where it may not be.
check_file() {
  local path="$1" file="$2" fail=0
  if is_gated "$file" "$E2E_PATTERN" && ! may_be_e2e "$path"; then
    echo "::error file=$path::$path checks the FERROFED_E2E gate outside tests/it/e2e, so no CI job runs it; move it under the e2e module of its crate's test binary." >&2
    fail=1
  fi
  return "$fail"
}

# job_of FILE NAME: the lines of job NAME in workflow FILE.
job_of() {
  local file="$1" name="$2"
  awk -v name="  $name:" '$0 == name { inside = 1; next } inside && /^  [^ #][^ ]*:$/ { inside = 0 } inside' "$file"
}

# trigger_of FILE: the lines of the on: block of workflow FILE.
trigger_of() {
  local file="$1"
  awk '/^on:/ { inside = 1; next } inside && /^[^ #]/ { inside = 0 } inside' "$file"
}

# check_workflow FILE: whether the e2e job in FILE sets its gate, selects
# every crate's e2e module, runs on every change that has a workspace and
# feeds conclusion.
check_workflow() {
  local file="$1" fail=0 job
  job="$(job_of "$file" e2e)"
  if [[ -z "$job" ]]; then
    echo "::error file=$file::$file has no e2e job, so no gated test runs." >&2
    fail=1
  else
    if ! grep -q -E '^[[:space:]]*FERROFED_E2E: "1"' <<< "$job"; then
      echo "::error file=$file::the e2e job of $file no longer sets FERROFED_E2E to 1, so no gated test runs." >&2
      fail=1
    fi
    if ! grep -q -F -e '--workspace' <<< "$job" || ! grep -q -F 'test(/^e2e::/)' <<< "$job"; then
      echo "::error file=$file::the e2e job of $file no longer runs test(/^e2e::/) across the workspace, so a gated test this guard places under e2e:: may never run." >&2
      fail=1
    fi
    if grep -q -v -x -F "    if: ${E2E_IF}" < <(grep -E '^    if:' <<< "$job"); then
      echo "::error file=$file::the e2e job of $file runs on a condition other than ${E2E_IF}, so a change to the auth, credentials or config code, or to an e2e fixture, may skip it." >&2
      fail=1
    fi
  fi
  if ! grep -q -x -E '      - e2e' < <(job_of "$file" conclusion); then
    echo "::error file=$file::the conclusion job of $file no longer needs the e2e job, so a failed container test does not block a merge." >&2
    fail=1
  fi
  # The differential tests the e2e job leaves out run in e2e-differential,
  # held to the same gate, scope, condition and conclusion (#2279).
  if grep -q -F 'not test(/^e2e::differential::/)' <<< "$(job_of "$file" e2e)"; then
    job="$(job_of "$file" e2e-differential)"
    if [[ -z "$job" ]]; then
      echo "::error file=$file::the e2e job of $file leaves out e2e::differential:: and no e2e-differential job runs it." >&2
      fail=1
    else
      if ! grep -q -E '^[[:space:]]*FERROFED_E2E: "1"' <<< "$job"; then
        echo "::error file=$file::the e2e-differential job of $file no longer sets FERROFED_E2E to 1, so no differential test runs." >&2
        fail=1
      fi
      if ! grep -q -F -e '--workspace' <<< "$job" || ! grep -q -F -e "-E 'test(/^e2e::differential::/)'" <<< "$job"; then
        echo "::error file=$file::the e2e-differential job of $file no longer runs test(/^e2e::differential::/) across the workspace." >&2
        fail=1
      fi
      if grep -q -v -x -F "    if: ${E2E_IF}" < <(grep -E '^    if:' <<< "$job"); then
        echo "::error file=$file::the e2e-differential job of $file runs on a condition other than ${E2E_IF}." >&2
        fail=1
      fi
    fi
    if ! grep -q -x -E '      - e2e-differential' < <(job_of "$file" conclusion); then
      echo "::error file=$file::the conclusion job of $file no longer needs the e2e-differential job, so a failed differential test does not block a merge." >&2
      fail=1
    fi
  fi
  if grep -q -E '^[[:space:]]+paths(-ignore)?:' < <(trigger_of "$file"); then
    echo "::error file=$file::$file filters its triggers by path, so a change outside the filter runs no e2e job." >&2
    fail=1
  fi
  return "$fail"
}

check_tree() {
  local fail=0 count=0 path
  while IFS= read -r path; do
    count=$((count + 1))
    check_file "$path" "$path" || fail=1
  done < <(git ls-files -- '*.rs' ':(exclude)docs/specs/**' ':(glob,exclude)**/vendor/**')
  if [[ -f "$WORKFLOW" ]]; then
    check_workflow "$WORKFLOW" || fail=1
  fi
  if [[ "$fail" -eq 0 ]]; then
    echo "e2e-placement: $count Rust files, every gated test under e2e::."
  fi
  return "$fail"
}

# The self-test drives check_file and check_workflow against fixtures in a
# temporary directory: each refused form fails, each near miss passes.
self_test() {
  local work
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # expand $work now: the local is gone at EXIT.
  trap "rm -rf '$work'" EXIT
  local gated="$work/gated.rs" offline="$work/offline.rs" commented="$work/commented.rs"
  local by_name="$work/by_name.rs" by_const="$work/by_const.rs"
  printf 'async fn t() {\n    if !containers::e2e_enabled() {\n        return;\n    }\n}\n' > "$gated"
  printf 'fn t() {\n    assert_eq!(1, 1);\n}\n' > "$offline"
  printf '//! Behind the FERROFED_E2E gate, elsewhere.\n// e2e_enabled() is checked there.\nfn t() {}\n' > "$commented"
  printf 'fn t() {\n    if std::env::var("FERROFED_E2E").is_err() {}\n}\n' > "$by_name"
  printf 'fn t() {\n    let _gate = std::env::var(containers::E2E_GATE);\n}\n' > "$by_const"

  local failed=0
  # expect WANT PATH FILE: check_file over PATH holding FILE exits WANT.
  expect() {
    local want="$1" path="$2" file="$3" status=0
    check_file "$path" "$file" 2> /dev/null || status=$?
    if [[ "$status" -ne "$want" ]]; then
      echo "e2e-placement: self-test failed: $path ($(basename "$file")) exited $status, wanted $want." >&2
      failed=1
    fi
  }
  expect 1 app/ferrofed-server/tests/it/e2e_attributes.rs "$gated"
  expect 1 app/ferrofed-server/tests/it/attributes.rs "$gated"
  expect 1 app/ferrofed-server/tests/it/routing/e2e/attributes.rs "$gated"
  expect 1 app/ferrofed-server/tests/it/e2e_x/attributes.rs "$gated"
  expect 1 app/ferrofed-server/src/federation/build.rs "$gated"
  expect 1 app/ferrofed-engine/tests/it/dispatch.rs "$by_name"
  expect 1 crates/ihe-iti/tests/it/pixm.rs "$by_const"
  expect 0 app/ferrofed-server/tests/it/e2e/attributes.rs "$gated"
  expect 0 app/ferrofed-server/tests/it/e2e/mod.rs "$gated"
  expect 0 tools/ferrofed-testkit/tests/it/e2e.rs "$gated"
  expect 0 crates/ihe-iti/tests/it/e2e/pixm.rs "$by_const"
  expect 0 tools/ferrofed-testkit/src/containers/mod.rs "$by_const"
  expect 0 app/ferrofed-server/tests/it/track10/mod.rs "$commented"
  expect 0 app/ferrofed-server/tests/it/e2e_attributes.rs "$offline"

  local job="$work/ci.yml"
  # expect_workflow WANT NAME: check_workflow over $job exits WANT.
  expect_workflow() {
    local want=$1 status=0
    check_workflow "$job" 2> /dev/null || status=$?
    if [[ "$status" -ne "$want" ]]; then
      echo "e2e-placement: self-test failed: workflow $2 exited $status, wanted $want." >&2
      failed=1
    fi
  }
  # workflow ENV RUN [IF] [NEEDS] [TRIGGER]: a workflow whose e2e job sets ENV,
  # runs on IF and runs RUN, and whose conclusion job needs NEEDS, between
  # jobs that run every test offline and name the gate in a comment, on
  # TRIGGER.
  workflow() {
    local condition="${3:-if: ${E2E_IF}}" needs="${4:-e2e}"
    local trigger="${5:-  pull_request:\n    branches: [main]}"
    {
      printf 'on:\n%b\n' "$trigger"
      printf 'jobs:\n  test:\n    steps:\n      - run: cargo nextest run --workspace --locked\n'
      printf '  # Every gated test checks FERROFED_E2E first.\n  e2e:\n    needs: detect\n    %s\n    env:\n      %s\n' "$condition" "$1"
      printf '    steps:\n      - run: %s\n' "$2"
      printf '  doc:\n    if: github.event_name == '"'"'push'"'"'\n    steps:\n      - run: cargo doc --workspace -E '"'"'test(/^e2e::/)'"'"'\n'
      printf '  conclusion:\n    needs:\n      - test\n      - %s\n' "$needs"
    } > "$job"
  }
  local filter="'package(ferrofed-testkit) or test(/^e2e::/)'"
  local e2e_ok="cargo nextest run --locked --workspace -E $filter"
  local e2e_on='FERROFED_E2E: "1"'
  workflow "$e2e_on" "$e2e_ok"
  expect_workflow 0 "selecting e2e:: across the workspace"
  workflow "$e2e_on" "cargo nextest run --locked -p ferrofed-server -E $filter"
  expect_workflow 1 "selecting one package for e2e"
  workflow 'FERROFED_E2E: "0"' "$e2e_ok"
  expect_workflow 1 "without the e2e gate"
  workflow "$e2e_on" "cargo nextest run --locked --workspace -E 'test(/^e2e_/)'"
  expect_workflow 1 "with another e2e filter"
  workflow "$e2e_on" "$e2e_ok" '# Runs on every change.'
  expect_workflow 0 "with an e2e job that has no condition"
  workflow "$e2e_on" "$e2e_ok" "if: needs.changes.outputs.rust == 'true'"
  expect_workflow 1 "with an e2e job behind a changed-paths condition"
  workflow "$e2e_on" "$e2e_ok" "if: ${E2E_IF} && !contains(github.event.pull_request.labels.*.name, 'docs')"
  expect_workflow 1 "with an e2e job behind a second condition"
  workflow "$e2e_on" "$e2e_ok" "if: needs.detect.outputs.cargo == 'true'"
  expect_workflow 1 "with an e2e job that also runs in the merge queue"
  workflow "$e2e_on" "$e2e_ok" "" "e2e-placement"
  expect_workflow 1 "with a conclusion that does not need the e2e job"
  workflow "$e2e_on" "$e2e_ok" "" "" '  pull_request:\n    branches: [main]\n    paths:\n      - "app/**"'
  expect_workflow 1 "with a pull request trigger filtered by path"
  workflow "$e2e_on" "$e2e_ok" "" "" '  pull_request:\n    paths-ignore:\n      - "docs/**"'
  expect_workflow 1 "with a pull request trigger that ignores a path"
  local split="cargo nextest run --locked --workspace -E '(package(ferrofed-testkit) or test(/^e2e::/)) and not test(/^e2e::differential::/)'"
  local differential="cargo nextest run --locked --workspace -E 'test(/^e2e::differential::/)'"
  local both=$'e2e\n      - e2e-differential'
  workflow "$e2e_on" "$split" "" "$both"
  expect_workflow 1 "leaving out e2e::differential:: with no e2e-differential job"
  printf '  e2e-differential:\n    needs: detect\n    if: %s\n    env:\n      %s\n    steps:\n      - run: %s\n' "$E2E_IF" "$e2e_on" "$differential" >> "$job"
  expect_workflow 0 "leaving out e2e::differential:: for the e2e-differential job"
  workflow "$e2e_on" "$split"
  printf '  e2e-differential:\n    needs: detect\n    if: %s\n    env:\n      %s\n    steps:\n      - run: %s\n' "$E2E_IF" "$e2e_on" "$differential" >> "$job"
  expect_workflow 1 "with a conclusion that does not need the e2e-differential job"
  workflow "$e2e_on" "$split" "" "$both"
  printf '  e2e-differential:\n    needs: detect\n    if: %s\n    env:\n      %s\n    steps:\n      - run: %s\n' "$E2E_IF" 'FERROFED_E2E: "0"' "$differential" >> "$job"
  expect_workflow 1 "with an e2e-differential job without the gate"
  printf 'jobs:\n  test:\n    env:\n      FERROFED_E2E: "1"\n    steps:\n      - run: cargo nextest run --workspace -E %s\n' "$filter" > "$job"
  expect_workflow 1 "with no e2e job"

  if [[ "$failed" -ne 0 ]]; then
    exit 1
  fi
  echo "e2e-placement: self-test OK."
}

case "${1:-}" in
  --self-test) self_test ;;
  "") check_tree ;;
  *)
    echo "e2e-placement: unknown argument $1" >&2
    exit 2
    ;;
esac
