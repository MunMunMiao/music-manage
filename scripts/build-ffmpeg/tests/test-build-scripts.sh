#!/usr/bin/env bash
# Structural regression checks for the build scripts.
#
# build-windows.sh cannot run on this host, and build.sh only reaches its
# configure/install code on a full rebuild, so the defects below are guarded at
# the level that is testable here: the script text that carries the fix. Each
# check names a defect that would come back if the line were reverted.
#
# Usage: ./scripts/build-ffmpeg/tests/test-build-scripts.sh
set -uo pipefail

HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
BUILD="$HERE/../build.sh"
WINDOWS="$HERE/../build-windows.sh"
VERIFY="$HERE/../verify.sh"

FAILED=0
fail() { FAILED=$((FAILED + 1)); printf 'FAIL  %s\n' "$*" >&2; }
pass() { printf 'ok    %s\n' "$*"; }

TREE=$(mktemp -d "${TMPDIR:-/tmp}/rv-build-scripts.XXXXXX")
trap 'rm -rf "$TREE"' EXIT

for script in "$BUILD" "$WINDOWS" "$VERIFY"; do
  [ -f "$script" ] || { printf 'error: missing %s\n' "$script" >&2; exit 2; }
  bash -n "$script" || fail "$(basename "$script"): syntax error"
done

# early_exit_block <script> <first line prefix>; prints the "already built"
# condition up to its terminating "then".
early_exit_block() {
  awk -v needle="$2" 'index($0, needle) > 0 { inside = 1 }
                      inside { print }
                      inside && /then$/ { exit }' "$1"
}

# ---------------------------------------------------------------------------
# build.sh: the fast path must include the configure-line stamp, otherwise a
# changed component list silently reuses stale binaries.
# ---------------------------------------------------------------------------
block=$(early_exit_block "$BUILD" 'if [ -f "$OUT_DIR/ffmpeg-$TRIPLE"')
case "$block" in
*CONFIG_SIGNATURE*) pass "build.sh: already-built fast path compares the configure stamp" ;;
*) fail "build.sh: already-built fast path ignores the configure stamp" ;;
esac
case "$block" in
*BUILD_INFO.txt*) pass "build.sh: fast path still checks the FFmpeg version" ;;
*) fail "build.sh: fast path lost the FFmpeg version check" ;;
esac

# ---------------------------------------------------------------------------
# build.sh: macOS is native arm64 only. Comment text does not count: a note
# that mentions -arch arm64 while the flags that compile stay Intel, or a host
# check that runs after mkdir, must fail this check.
# ---------------------------------------------------------------------------
arm64_target_problem() {
  # arm64_target_problem <file>; prints why the target constraint is incomplete.
  local code host_line mkdir_line
  code=$(sed 's/#.*//' "$1")
  printf '%s\n' "$code" | grep -qF -- '-arch arm64' || { printf 'missing -arch arm64'; return 0; }
  printf '%s\n' "$code" | grep -qF 'CMAKE_OSX_ARCHITECTURES=arm64' || {
    printf 'missing CMAKE_OSX_ARCHITECTURES=arm64'
    return 0
  }
  printf '%s\n' "$code" | grep -qF -- '--arch=arm64' || { printf 'missing --arch=arm64'; return 0; }
  printf '%s\n' "$code" | grep -qF 'uname -m' || { printf 'missing host arch check'; return 0; }
  if printf '%s\n' "$code" | grep -qF 'x86_64-apple-darwin'; then
    printf 'still names x86_64-apple-darwin'
    return 0
  fi
  if printf '%s\n' "$code" | grep -qF -- '-arch x86_64'; then
    printf 'still passes -arch x86_64'
    return 0
  fi
  if printf '%s\n' "$code" | grep -qF 'Rosetta'; then
    printf 'still has a Rosetta path'
    return 0
  fi
  host_line=$(printf '%s\n' "$code" | grep -nF 'uname -m' | head -1 | cut -d: -f1)
  mkdir_line=$(printf '%s\n' "$code" | grep -nF 'mkdir -p "$WORK_DIR"' | head -1 | cut -d: -f1)
  if [ -z "$host_line" ] || [ -z "$mkdir_line" ] || [ "$host_line" -ge "$mkdir_line" ]; then
    printf 'host arch check is not before mkdir'
    return 0
  fi
}

reason=$(arm64_target_problem "$BUILD")
if [ -z "$reason" ]; then
  pass "build.sh: native arm64 only, host check before mkdir"
else
  fail "build.sh: arm64 target constraint is incomplete ($reason)"
fi

# The check itself must reject a constraint that lives only in a comment.
cat >"$TREE/arm64-ok.sh" <<'EOS'
uname -m
ARCH_CFLAGS=(-arch arm64)
--arch=arm64
-DCMAKE_OSX_ARCHITECTURES=arm64
mkdir -p "$WORK_DIR"
EOS
if [ -z "$(arm64_target_problem "$TREE/arm64-ok.sh")" ]; then
  pass "arm64 check accepts a real target constraint"
else
  fail "arm64 check rejects a valid file: $(arm64_target_problem "$TREE/arm64-ok.sh")"
fi
cat >"$TREE/arm64-comment.sh" <<'EOS'
# uname -m -arch arm64 --arch=arm64 CMAKE_OSX_ARCHITECTURES=arm64
mkdir -p "$WORK_DIR"
EOS
if [ -n "$(arm64_target_problem "$TREE/arm64-comment.sh")" ]; then
  pass "arm64 check rejects a constraint that only appears in a comment"
else
  fail "arm64 check accepts a comment-only constraint"
fi

# verify.sh must refuse Intel before it creates work/verify-*.
verify_target_problem() {
  local code host_line mkdir_line
  code=$(sed 's/#.*//' "$1")
  printf '%s\n' "$code" | grep -qF 'aarch64-apple-darwin' || {
    printf 'does not name aarch64-apple-darwin'
    return 0
  }
  if printf '%s\n' "$code" | grep -qF 'x86_64-apple-darwin' ||
     printf '%s\n' "$code" | grep -qF 'arch -x86_64' ||
     printf '%s\n' "$code" | grep -qF 'Rosetta'; then
    printf 'still accepts Intel or Rosetta'
    return 0
  fi
  host_line=$(printf '%s\n' "$code" | grep -nF 'uname -m' | head -1 | cut -d: -f1)
  mkdir_line=$(printf '%s\n' "$code" | grep -nF 'mkdir -p "$VWORK"' | head -1 | cut -d: -f1)
  if [ -z "$host_line" ] || [ -z "$mkdir_line" ] || [ "$host_line" -ge "$mkdir_line" ]; then
    printf 'host arch check is not before mkdir'
    return 0
  fi
}

reason=$(verify_target_problem "$VERIFY")
if [ -z "$reason" ]; then
  pass "verify.sh: arm64 only, host check before mkdir"
else
  fail "verify.sh: arm64 target constraint is incomplete ($reason)"
fi

# ---------------------------------------------------------------------------
# build.sh: strip failures must abort, not be swallowed.
# ---------------------------------------------------------------------------
if grep -qF 'strip -x "$1" || die' "$BUILD"; then
  pass "build.sh: a failed strip aborts the build"
else
  fail "build.sh: strip failure is swallowed"
fi

# ---------------------------------------------------------------------------
# build.sh: the GPG check pins the signer, not just keyring membership.
# ---------------------------------------------------------------------------
if grep -qF 'VALIDSIG $FFMPEG_GPG_FINGERPRINT' "$BUILD"; then
  pass "build.sh: signature must carry the pinned fingerprint (VALIDSIG)"
else
  fail "build.sh: signature check does not pin the signer fingerprint"
fi

# ---------------------------------------------------------------------------
# build-windows.sh: MSVC/EXESUF specifics. --target-os=win32 means the make
# program targets are ffmpeg.exe and ffprobe.exe, and -lmp3lame resolves to
# mp3lame.lib under --toolchain=msvc.
# ---------------------------------------------------------------------------
if grep -qF 'make -C "$FFMPEG_BUILD_DIR" -j "$JOBS" ffmpeg.exe ffprobe.exe' "$WINDOWS"; then
  pass "build-windows.sh: make targets carry the .exe suffix"
else
  fail "build-windows.sh: make targets would not exist under EXESUF=.exe"
fi
if grep -qF 'cp "$LAME_SRC/output/libmp3lame-static.lib" "$PREFIX/lib/mp3lame.lib"' "$WINDOWS"; then
  pass "build-windows.sh: LAME is installed as mp3lame.lib for MSVC -lmp3lame"
else
  fail "build-windows.sh: LAME install name does not match MSVC -lmp3lame"
fi
if grep -qF 'for tool in curl tar make cmake pkg-config sha256sum cygpath nasm; do' "$WINDOWS"; then
  pass "build-windows.sh: nasm is a checked prerequisite"
else
  fail "build-windows.sh: configure needs nasm (x86asm) but it is not checked"
fi
if grep -qF 'VALIDSIG $FFMPEG_GPG_FINGERPRINT' "$WINDOWS"; then
  pass "build-windows.sh: verifies the FFmpeg signature against the pinned key"
else
  fail "build-windows.sh: no pinned-signer FFmpeg signature check"
fi
if grep -qF 'ffmpeg-$TRIPLE.exe" -L' "$WINDOWS"; then
  pass "build-windows.sh: license banner is read with -L (FFmpeg 9 has no License: line)"
else
  fail "build-windows.sh: license line would always be empty"
fi
block=$(early_exit_block "$WINDOWS" 'if [ -f "$OUT_DIR/ffmpeg-$TRIPLE.exe"')
case "$block" in
*CONFIG_SIGNATURE*) pass "build-windows.sh: already-built fast path compares the configure stamp" ;;
*) fail "build-windows.sh: already-built fast path ignores the configure stamp" ;;
esac

# ---------------------------------------------------------------------------
# Both build scripts: the configure stamp is written only after make and the
# install step, so a build whose configure succeeded and whose compile failed
# cannot leave a matching stamp beside the previous build's binaries. If the
# write moves back before make, the next run takes the already-built fast path
# and keeps stale output.
# ---------------------------------------------------------------------------
stamp_write_line() {
  grep -n '>"\$CONFIG_STAMP"' "$1" | head -1 | cut -d: -f1
}

first_line() {
  grep -nE -- "$2" "$1" | head -1 | cut -d: -f1
}

check_stamp_order() {
  # check_stamp_order <script> <label> <make regex> <install regex>
  local script=$1 label=$2 make_re=$3 install_re=$4
  local stamp make_line install_line
  stamp=$(stamp_write_line "$script")
  make_line=$(first_line "$script" "$make_re")
  install_line=$(first_line "$script" "$install_re")
  if [ -z "$stamp" ]; then
    fail "$label: no configure stamp write found"
  elif [ -z "$make_line" ] || [ "$stamp" -le "$make_line" ]; then
    fail "$label: configure stamp is written before make (a failed compile would leave a valid stamp)"
  elif [ -z "$install_line" ] || [ "$stamp" -le "$install_line" ]; then
    fail "$label: configure stamp is written before the binaries are installed"
  else
    pass "$label: configure stamp is written after make and install"
  fi
}

check_stamp_order "$BUILD" "build.sh" \
  '^make -C "\$FFMPEG_BUILD_DIR"' \
  '^mv "\$STAGE/ffprobe-\$TRIPLE" "\$OUT_DIR/ffprobe-\$TRIPLE"'
check_stamp_order "$WINDOWS" "build-windows.sh" \
  '^make -C "\$FFMPEG_BUILD_DIR"' \
  '^cp "\$FFMPEG_BUILD_DIR/ffprobe\.exe"'

# ---------------------------------------------------------------------------
# Both build scripts must configure the same component set; a format that
# works on macOS but not on Windows (or vice versa) is a packaging bug.
# ---------------------------------------------------------------------------
components() {
  grep -E '^  --enable-(demuxer|decoder|encoder|muxer|parser|filter)=' "$1"
}
mac=$(components "$BUILD")
win=$(components "$WINDOWS")
if [ -n "$mac" ] && [ "$mac" = "$win" ]; then
  pass "build.sh and build-windows.sh configure the same components"
else
  fail "component lists differ between build.sh and build-windows.sh"
fi

# tta and shorten are required by the desktop-redesign 6.1 import whitelist.
for name in tta shorten; do
  case "$mac" in
  *"$name"*) pass "component set includes $name (section 6.1 whitelist)" ;;
  *) fail "component set is missing $name (section 6.1 whitelist)" ;;
  esac
done

# ---------------------------------------------------------------------------
# verify.sh: a failing otool must not count as "only system libraries".
# ---------------------------------------------------------------------------
if grep -qF "OTOOL=\${OTOOL:-otool}" "$VERIFY" &&
   grep -qF "if ! deps=\$(\"\$OTOOL\" -L \"\$binary\"" "$VERIFY" &&
   grep -qF "reported no dependencies" "$VERIFY"; then
  pass "verify.sh: dylib check fails when otool fails or lists nothing"
else
  fail "verify.sh: dylib check can pass without inspecting the binary"
fi

# ---------------------------------------------------------------------------
# Workflows: no Intel mac target and no single-element matrix. The Windows
# job is not a matrix; a leftover matrix: means the macOS job was not flattened.
# ---------------------------------------------------------------------------
FFMPEG_YML="$HERE/../../../.github/workflows/ffmpeg.yml"
BUNDLE_YML="$HERE/../../../.github/workflows/bundle.yml"
for yml in "$FFMPEG_YML" "$BUNDLE_YML"; do
  base=$(basename "$yml")
  # The Windows job is compared separately and may mention Rosetta in a comment.
  # Only the macOS half (everything before the windows job) is under this check.
  macos_part=$(awk 'BEGIN { keep = 1 } /^  windows:$/ { keep = 0 } keep { print }' "$yml")
  if printf '%s\n' "$macos_part" | grep -qF 'x86_64-apple-darwin' ||
     printf '%s\n' "$macos_part" | grep -qF 'Rosetta'; then
    fail "$base: macOS job still mentions Intel or Rosetta"
  else
    pass "$base: macOS job has no Intel target"
  fi
  if printf '%s\n' "$macos_part" | grep -qE '^[[:space:]]+matrix:'; then
    fail "$base: macOS job is still a matrix"
  else
    pass "$base: macOS job is not a matrix"
  fi
  if printf '%s\n' "$macos_part" | grep -qF 'TRIPLE: aarch64-apple-darwin'; then
    pass "$base: macOS triple is fixed"
  else
    fail "$base: missing fixed TRIPLE"
  fi
done

printf '\n'
if [ "$FAILED" -ne 0 ]; then
  printf '%d build script check(s) failed\n' "$FAILED" >&2
  exit 1
fi
printf 'All build script checks passed\n'
