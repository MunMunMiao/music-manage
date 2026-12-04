#!/usr/bin/env bash
# Points this clone at the repository hooks in `.githooks/`:
#   pre-commit  -> bash scripts/guardrails.sh         (Rules 1-9, rustfmt, actionlint)
#   pre-push    -> bash scripts/guardrails.sh --lint  (all Clippy configurations, cargo-machete)
#
# Hooks that were in effect before (a global or local `core.hooksPath`, or `.git/hooks`) keep
# running first: their directory is recorded as `mm.chainedHooksPath` and every repository hook
# calls it through `.githooks/run-chained`. Re-running this script is safe.
#
# Undo: git config --unset core.hooksPath && git config --unset mm.chainedHooksPath
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
current="$(git config --type=path --get core.hooksPath || true)"
case "$current" in
  .githooks|"$PWD/.githooks")
    ;;
  "")
    git config --unset mm.chainedHooksPath || true
    ;;
  *)
    git config mm.chainedHooksPath "$current"
    ;;
esac
git config core.hooksPath .githooks

chained="$(git config --get mm.chainedHooksPath || true)"
printf '[ok] core.hooksPath = .githooks (pre-commit: guardrails; pre-push: guardrails --lint)\n'
printf '[ok] previous hooks still run first from: %s\n' "${chained:-$(git rev-parse --git-common-dir)/hooks}"
