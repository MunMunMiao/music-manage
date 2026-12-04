#!/usr/bin/env bash
# Rule 6 must run before Cargo can try to install the pinned toolchain.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

toml_table() {
  sed -n "/^[[:space:]]*\[$2\]/,/^[[:space:]]*\[/p" "$1"
}

check_toolchain() (
  cd "$1"
  failed=0
  fail() {
    printf '[fail] Rule 6: %s\n' "$*" >&2
    failed=1
  }

  channel=$(toml_table rust-toolchain.toml toolchain 2>/dev/null |
    sed -nE "s/^[[:space:]]*channel[[:space:]]*=[[:space:]]*['\"]([^'\"]+)['\"][[:space:]]*(#.*)?$/\1/p" || true)
  msrv=$(toml_table Cargo.toml 'workspace\.package' 2>/dev/null |
    sed -nE "s/^[[:space:]]*rust-version[[:space:]]*=[[:space:]]*['\"]([^'\"]+)['\"][[:space:]]*(#.*)?$/\1/p" || true)
  numeric_version='^[0-9]+\.[0-9]+(\.[0-9]+)?$'
  if ! printf '%s\n' "$msrv" | grep -Eq "$numeric_version"; then
    fail 'Cargo.toml: workspace.package.rust-version must declare a numeric Rust version'
  fi
  if ! printf '%s\n' "$channel" | grep -Eq "$numeric_version"; then
    fail 'rust-toolchain.toml: toolchain.channel must pin a numeric Rust version'
  fi
  if [ "$failed" -ne 0 ]; then
    return 1
  fi
  msrv_minor=$(printf '%s\n' "$msrv" | cut -d. -f1,2)
  channel_minor=$(printf '%s\n' "$channel" | cut -d. -f1,2)
  # These are different concepts and must not be forced equal:
  #   rust-toolchain.toml = the toolchain developers build with
  #   rust-version        = the oldest toolchain the code still supports
  # Requiring equality would make the MSRV job re-test the same compiler and prove nothing.
  # The real invariant is that we never claim to support a version newer than the one we build on.
  msrv_num=$(printf '%s\n' "$msrv_minor" | awk -F. '{printf "%d%03d", $1, $2}')
  channel_num=$(printf '%s\n' "$channel_minor" | awk -F. '{printf "%d%03d", $1, $2}')
  if [ "$msrv_num" -gt "$channel_num" ]; then
    fail "workspace MSRV '$msrv' is newer than rust-toolchain.toml channel '$channel'; the pinned toolchain must be at least the MSRV"
  fi

  # The patched rig-sqlite-compat crate is not a workspace member.
  members=$(toml_table Cargo.toml workspace | sed 's/#.*//' |
    sed -n '/^[[:space:]]*members[[:space:]]*=/,/]/p' |
    grep -oE "['\"][^'\"]+['\"]" | tr -d "'\"" || true)
  if [ -z "$members" ]; then
    fail 'Cargo.toml: no workspace members found'
  fi
  for manifest in crates/*/Cargo.toml xtask/Cargo.toml; do
    member=${manifest%/Cargo.toml}
    is_member=0
    while IFS= read -r pattern; do
      case "$member" in
        $pattern) is_member=1 ;;
      esac
    done <<< "$members"
    [ "$is_member" -eq 1 ] || continue
    if ! toml_table "$manifest" package 2>/dev/null |
      grep -Eq '^[[:space:]]*rust-version\.workspace[[:space:]]*=[[:space:]]*true[[:space:]]*(#.*)?$'; then
      fail "$manifest: require rust-version.workspace = true instead of a missing or member-specific rust-version"
    fi
  done

  for workflow in .github/workflows/*.yml .github/workflows/*.yaml; do
    [ -f "$workflow" ] || continue
    # Emit line/version pairs; dynamic expressions and commented-out pins do not match.
    pins=$(sed -nE "/^[[:space:]]*(-[[:space:]]+)?(toolchain|rust-version)[[:space:]]*:[[:space:]]*['\"]?[0-9]+\.[0-9]+(\.[0-9]+)?['\"]?[[:space:]]*(#.*)?$/ {
      =
      s/^[[:space:]]*(-[[:space:]]+)?(toolchain|rust-version)[[:space:]]*:[[:space:]]*['\"]?([0-9]+\.[0-9]+(\.[0-9]+)?)['\"]?[[:space:]]*(#.*)?$/\3/p
    }" "$workflow")
    while IFS= read -r line && IFS= read -r version; do
      mismatch=0
      if [ "$(printf '%s\n' "$version" | cut -d. -f1,2)" != "$msrv_minor" ]; then
        mismatch=1
      fi
      case "$version:$channel" in
        *.*.*:*.*.*) [ "$version" = "$channel" ] || mismatch=1 ;;
      esac
      if [ "$mismatch" -eq 1 ]; then
        fail "$workflow:$line: Rust pin '$version' disagrees with workspace MSRV '$msrv' / toolchain channel '$channel'"
      fi
    done <<< "$pins"
  done

  [ "$failed" -eq 0 ] || return 1
  printf '[ok] Rule 6 (Toolchain & MSRV Parity) passed.\n'
)

selftest() (
  fixture=$(mktemp -d)
  trap 'rm -rf "$fixture"' EXIT
  trap 'exit 1' HUP INT TERM
  mkdir -p "$fixture/crates/mm-core" "$fixture/xtask" "$fixture/.github/workflows"
  cat > "$fixture/Cargo.toml" <<'EOF'
[workspace]
members = [
  "crates/mm-core",
  "xtask",
]
[workspace.package]
rust-version = "1.100"
EOF
  printf '[toolchain]\nchannel = "1.100.0"\n' > "$fixture/rust-toolchain.toml"
  printf '[package]\nrust-version.workspace = true\n' > "$fixture/crates/mm-core/Cargo.toml"
  cp "$fixture/crates/mm-core/Cargo.toml" "$fixture/xtask/Cargo.toml"
  check_toolchain "$fixture" >/dev/null

  expect_failure() {
    if output=$(check_toolchain "$fixture" 2>&1); then
      printf '[fail] Rule 6 selftest: accepted %s\n' "$1" >&2
      exit 1
    fi
    if ! printf '%s\n' "$output" | grep -Fq "$1"; then
      printf '[fail] Rule 6 selftest: missing %s in %s\n' "$1" "$output" >&2
      exit 1
    fi
  }

  for manifest in crates/mm-core/Cargo.toml xtask/Cargo.toml; do
    printf '[package]\n' > "$fixture/$manifest"
    expect_failure "$manifest: require rust-version.workspace = true"
    for bad_version in '"1.100"' '"1.99"' '{ workspace = false }'; do
      printf '[package]\nrust-version = %s\n' "$bad_version" > "$fixture/$manifest"
      expect_failure "$manifest: require rust-version.workspace = true"
    done
    printf '[package]\nrust-version.workspace = true\n' > "$fixture/$manifest"
  done

  rm "$fixture/rust-toolchain.toml"
  expect_failure 'rust-toolchain.toml'
  for bad_channel in 1.99.0 stable; do
    printf '[toolchain]\nchannel = "%s"\n' "$bad_channel" > "$fixture/rust-toolchain.toml"
    expect_failure 'channel'
  done
  printf '[toolchain]\nchannel = "1.100.0"\n' > "$fixture/rust-toolchain.toml"
  cp "$fixture/Cargo.toml" "$fixture/Cargo.toml.saved"
  sed '/^rust-version =/d' "$fixture/Cargo.toml.saved" > "$fixture/Cargo.toml"
  expect_failure 'workspace.package.rust-version'
  mv "$fixture/Cargo.toml.saved" "$fixture/Cargo.toml"

  cat > "$fixture/.github/workflows/ci.yml" <<'EOF'
with:
  toolchain: "1.100.0" # supported
  rust-version: 1.100
# toolchain: 1.99
  toolchain: ${{ matrix.toolchain }}
  toolchain: nightly
EOF
  check_toolchain "$fixture" >/dev/null
  for key in toolchain rust-version; do
    for version in 1.99.0 1.100.1; do
      printf "with:\n  %s: '%s' # drift\n" "$key" "$version" > "$fixture/.github/workflows/ci.yml"
      expect_failure '.github/workflows/ci.yml:2: Rust pin'
      expect_failure 'disagrees'
    done
  done
  printf '[ok] Rule 6 synthetic drift checks passed.\n'
)

case "${1:-}" in
  '') check_toolchain "$SCRIPT_DIR/../.." ;;
  --selftest) selftest ;;
  *) printf '[fail] Usage: bash toolchain_parity.sh [--selftest]\n' >&2; exit 2 ;;
esac
