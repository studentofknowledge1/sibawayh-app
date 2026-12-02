#!/usr/bin/env bash
# The local CI: every gate in order, stopping at the first failure; each gate's output in
# target/ci/<gate>.log. The same script is what GitHub Actions will run on the three OSes.
# The machine is shared: at most half of it, so cargo builds with 6 jobs.
# Mutation testing is deferred to the end of the project: not run here.
# Usage: tools/ci.sh            (from anywhere in the repo)
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=6
export CARGO_TERM_COLOR=never
log=target/ci
mkdir -p "$log"

gate() {
  local name=$1
  shift
  local start=$SECONDS
  printf '%-14s ' "$name"
  if "$@" >"$log/$name.log" 2>&1; then
    echo "ok ($((SECONDS - start)) s)"
  else
    echo "FAILED ($((SECONDS - start)) s), see $log/$name.log"
    tail -n 30 "$log/$name.log"
    exit 1
  fi
}

# coverage of 80 % of the lines or more per crate, not only on the whole: the tests run once, then
# each crate's report leaves out the files of the others
crates=(crates/sibawayh-db crates/sibawayh-api src-tauri)
coverage() {
  cargo llvm-cov --workspace --locked --no-report || return 1
  cargo llvm-cov report --summary-only || return 1
  local failed=0 crate other ignore
  for crate in "${crates[@]}"; do
    ignore=""
    for other in "${crates[@]}"; do
      [[ $other == "$crate" ]] || ignore+="${ignore:+|}$other/"
    done
    echo "== $crate"
    cargo llvm-cov report --summary-only --ignore-filename-regex "$ignore" --fail-under-lines 80 | tail -n 1 || failed=1
  done
  return "$failed"
}

# the frontend's bundle first: the Tauri shell's tests check the window's CSP against it (dist/)
gate build npm run build

# the Rust gates
gate fmt cargo fmt --check
gate clippy cargo clippy --workspace --all-targets --locked -- -D warnings
gate test cargo test --workspace --locked
gate doctest cargo test --workspace --doc --locked
gate coverage coverage
gate audit cargo audit
gate deny cargo deny check
gate machete cargo machete
gate shellcheck shellcheck tools/*.sh

# the frontend gates: svelte-check, Vitest, then Playwright in Chromium and WebKit against the
# loopback API on the test db (playwright.config.ts)
gate svelte-check npm run check
gate vitest npm test
# each run its own output folder (Playwright empties it at the start), removed once the run passes
export E2E_OUT="target/e2e/ci-$$"
gate playwright npx playwright test
rm -rf "$E2E_OUT"
echo "all gates passed"
