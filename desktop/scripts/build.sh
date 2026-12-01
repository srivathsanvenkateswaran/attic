#!/bin/bash
# Builds the desktop workspace and runs its tests: the gate for every merge into desktop/macos.
# Usage: desktop/scripts/build.sh [check|test|build|run] [cargo args...]   (default: test)
#   check  cargo check --workspace --all-targets, plus clippy and rustfmt --check
#   test   check, then cargo test --workspace (the merge gate)
#   build  cargo build of the app
#   run    builds and runs the app
# Every worktree shares one target folder so dependencies build once on this Mac (disk is tight).
# Cargo locks that folder, so builds from different worktrees wait their turn instead of
# running side by side. Set ATTIC_TARGET to use another folder, and ATTIC_SCOPE="-p attic-core"
# (or several -p flags) to check and test only those crates while iterating; the merge gate uses the whole workspace.
set -uo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${ATTIC_TARGET:-$HOME/.cache/attic-desktop-target}"
export CARGO_TERM_COLOR=never
if [ "$(uname -s)" = Darwin ]; then
  # The prebuilt ONNX Runtime objects that ort downloads have LC_BUILD_VERSION minos 13.4.
  # Keep rustc and cc on the same minimum as the bundle script and Info.plist.
  export MACOSX_DEPLOYMENT_TARGET=13.4
fi
action="${1:-test}"; shift || true
scope="${ATTIC_SCOPE:---workspace}"
mkdir -p .build
# Shared target folders can hold artifacts built from another worktree with older sources. ATTIC_FRESH=1
# touches this worktree's sources first so cargo rebuilds them from here (the merge gate always sets it).
if [ "${ATTIC_FRESH:-}" = 1 ]; then find crates -name '*.rs' -exec touch {} +; export CARGO_INCREMENTAL=0; fi
log=".build/last-$action.log"
run() { echo "+ $*" >>"$log"; "$@" >>"$log" 2>&1; }
: >"$log"
status=0
case "$action" in
  check|test)
    run cargo fmt --all -- --check || { echo "rustfmt: run 'cargo fmt --all' in desktop/"; status=1; }
    run cargo clippy $scope --all-targets "$@" -- -D warnings || status=1
    if [ $status = 0 ] && [ "$action" = test ]; then run cargo test $scope --no-fail-fast "$@" || status=1; fi
    ;;
  build) run cargo build -p attic-app "$@" || status=1 ;;
  run) run cargo build -p attic-app "$@" || status=1; [ $status = 0 ] && exec "$CARGO_TARGET_DIR/debug/attic" ;;
  *) echo "unknown action: $action"; exit 2 ;;
esac
grep -E "^(error|warning)(\[[A-Z0-9]+\])?:|^test result:|FAILED|panicked|^Diff in|could not compile" "$log" | sort | uniq -c | sort -rn | head -60
echo "Full log: desktop/$log (exit $status)"
exit $status
