#!/usr/bin/env bash
# Adversarial checks for verify.sh.
#
# These build throwaway sidecar pairs in a temporary directory and run the
# real verify.sh against them (via a symlink, so SCRIPT_DIR resolves to the
# throwaway tree). Each case asserts the exit status and the failure line that
# verify.sh is supposed to produce, so the checks would fail if verify.sh
# stopped catching the problem.
#
# Usage: ./scripts/build-ffmpeg/tests/test-verify-negative.sh
set -uo pipefail

HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
VERIFY="$HERE/../verify.sh"
REAL_FF="$HERE/../out/aarch64-apple-darwin/ffmpeg-aarch64-apple-darwin"
REAL_FP="$HERE/../out/aarch64-apple-darwin/ffprobe-aarch64-apple-darwin"

FAILED=0
fail() { FAILED=$((FAILED + 1)); printf 'FAIL  %s\n' "$*" >&2; }
pass() { printf 'ok    %s\n' "$*"; }

[ -f "$VERIFY" ] || { printf 'error: missing %s\n' "$VERIFY" >&2; exit 2; }
[ -x "$REAL_FF" ] && [ -x "$REAL_FP" ] || {
  printf 'error: reference binaries missing; run build.sh aarch64-apple-darwin first\n' >&2
  exit 2
}

WORK=$(mktemp -d "${TMPDIR:-/tmp}/mm-verify-negative.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

# verify.sh accepts only aarch64-apple-darwin. Each case still has its own
# throwaway tree; the out/ directory and the binary names are that triple.
ARM=aarch64-apple-darwin

# new_case <label> creates <work>/<label>/{verify.sh -> real script, out/$ARM}
new_case() {
  local dir="$WORK/$1"
  mkdir -p "$dir/out/$ARM"
  ln -s "$VERIFY" "$dir/verify.sh"
  printf '%s\n' "$dir"
}

# run_case <dir> <log>; records the exit status in CASE_STATUS
run_case() {
  "$1/verify.sh" "$ARM" >"$2" 2>&1
  CASE_STATUS=$?
}

expect_exit_nonzero() {
  [ "$CASE_STATUS" -ne 0 ] || fail "$1: verify.sh exited 0, expected failure"
  [ "$CASE_STATUS" -ne 0 ] || return
  pass "$1: verify.sh exited $CASE_STATUS"
}

expect_log() {
  grep -qF -- "$2" "$1" || fail "$(basename "$1"): missing expected line: $2"
}

# ---------------------------------------------------------------------------
# Control: the real binaries must pass, otherwise the negative cases prove
# nothing (a broken harness would "pass" every case by always failing).
# ---------------------------------------------------------------------------
dir=$(new_case control)
ln -s "$REAL_FF" "$dir/out/$ARM/ffmpeg-$ARM"
ln -s "$REAL_FP" "$dir/out/$ARM/ffprobe-$ARM"
run_case "$dir" "$WORK/control.log"
if [ "$CASE_STATUS" -eq 0 ]; then
  pass "control: real sidecars pass verify.sh"
else
  fail "control: real sidecars should pass but verify.sh exited $CASE_STATUS"
fi

# ---------------------------------------------------------------------------
# Missing encoder: a sidecar without libmp3lame must fail the MP3 presets.
# The non-MP3 presets still succeed, proving verify.sh is not failing blindly.
# ---------------------------------------------------------------------------
dir=$(new_case no-lame)
cat >"$dir/out/$ARM/ffmpeg-$ARM" <<WRAPPER
#!/usr/bin/env bash
for arg in "\$@"; do
  if [ "\$arg" = "libmp3lame" ]; then
    printf 'Unknown encoder libmp3lame\n' >&2
    exit 1
  fi
done
exec "$REAL_FF" "\$@"
WRAPPER
chmod +x "$dir/out/$ARM/ffmpeg-$ARM"
ln -s "$REAL_FP" "$dir/out/$ARM/ffprobe-$ARM"
run_case "$dir" "$WORK/no-lame.log"
expect_exit_nonzero "missing libmp3lame"
expect_log "$WORK/no-lame.log" "FAIL  mp3 320k: transcode failed"
expect_log "$WORK/no-lame.log" "FAIL  mp3 V0: transcode failed"
expect_log "$WORK/no-lame.log" "ok    aac 256k m4a: ffprobe reports aac"

# ---------------------------------------------------------------------------
# Homebrew dylib: a Mach-O sidecar that links a library outside /usr/lib and
# /System/Library must be caught by the otool check.
# ---------------------------------------------------------------------------
dir=$(new_case brew-dylib)
cp /bin/cp "$dir/out/$ARM/ffmpeg-$ARM"
cp /bin/cp "$dir/out/$ARM/ffprobe-$ARM"
for binary in "$dir/out/$ARM/ffmpeg-$ARM" "$dir/out/$ARM/ffprobe-$ARM"; do
  if ! install_name_tool -change /usr/lib/libSystem.B.dylib \
      /opt/homebrew/opt/example/lib/libSystem.B.dylib "$binary" 2>"$WORK/install_name_tool.err"; then
    fail "brew-dylib: could not rewrite $binary: $(cat "$WORK/install_name_tool.err")"
  fi
done
run_case "$dir" "$WORK/brew-dylib.log"
expect_exit_nonzero "Homebrew dylib"
expect_log "$WORK/brew-dylib.log" "non-system dylib '/opt/homebrew/opt/example/lib/libSystem.B.dylib'"

# ---------------------------------------------------------------------------
# Broken otool: when the link inspection itself fails, the portability check
# must fail instead of silently passing on empty output.
# ---------------------------------------------------------------------------
dir=$(new_case no-otool)
ln -s "$REAL_FF" "$dir/out/$ARM/ffmpeg-$ARM"
ln -s "$REAL_FP" "$dir/out/$ARM/ffprobe-$ARM"
OTOOL=/usr/bin/false "$dir/verify.sh" "$ARM" >"$WORK/no-otool.log" 2>&1
CASE_STATUS=$?
expect_exit_nonzero "broken otool"
expect_log "$WORK/no-otool.log" "FAIL  ffmpeg-$ARM: '/usr/bin/false -L' failed, cannot inspect links"

# ---------------------------------------------------------------------------
# GPL configuration: a build that enabled GPL (and reports the GPL banner)
# must be rejected even when every transcode works.
# ---------------------------------------------------------------------------
dir=$(new_case gpl)
cat >"$dir/out/$ARM/ffmpeg-$ARM" <<WRAPPER
#!/usr/bin/env bash
case "\${1-}" in
  -version) "$REAL_FF" -version; printf ' --enable-gpl\n' ;;
  -L)       printf 'GNU General Public License version 2 or later\n' ;;
  *)        exec "$REAL_FF" "\$@" ;;
esac
WRAPPER
chmod +x "$dir/out/$ARM/ffmpeg-$ARM"
ln -s "$REAL_FP" "$dir/out/$ARM/ffprobe-$ARM"
run_case "$dir" "$WORK/gpl.log"
expect_exit_nonzero "GPL build"
expect_log "$WORK/gpl.log" "FAIL  configuration contains --enable-gpl"
expect_log "$WORK/gpl.log" "FAIL  license banner does not name the GNU Lesser General Public License"
expect_log "$WORK/gpl.log" "ok    flac -8: ffprobe reports flac"

# ---------------------------------------------------------------------------
# Wrong codec: a transcode that succeeds but produces the wrong codec must be
# caught. The wrapper rewrites the AAC request to ALAC.
# ---------------------------------------------------------------------------
dir=$(new_case wrong-codec)
cat >"$dir/out/$ARM/ffmpeg-$ARM" <<WRAPPER
#!/usr/bin/env bash
args=()
for arg in "\$@"; do
  if [ "\$arg" = aac ]; then arg=alac; fi
  args+=("\$arg")
done
exec "$REAL_FF" "\${args[@]}"
WRAPPER
chmod +x "$dir/out/$ARM/ffmpeg-$ARM"
ln -s "$REAL_FP" "$dir/out/$ARM/ffprobe-$ARM"
run_case "$dir" "$WORK/wrong-codec.log"
expect_exit_nonzero "wrong codec"
expect_log "$WORK/wrong-codec.log" "FAIL  aac 256k m4a: ffprobe reports 'alac' instead of aac"

# ---------------------------------------------------------------------------
# Empty output: a transcode that exits 0 but writes nothing must be caught.
# ---------------------------------------------------------------------------
dir=$(new_case empty-output)
cat >"$dir/out/$ARM/ffmpeg-$ARM" <<WRAPPER
#!/usr/bin/env bash
last=\${!#}
case "\$last" in
  *preset-flac.flac) : >"\$last"; exit 0 ;;
esac
exec "$REAL_FF" "\$@"
WRAPPER
chmod +x "$dir/out/$ARM/ffmpeg-$ARM"
ln -s "$REAL_FP" "$dir/out/$ARM/ffprobe-$ARM"
run_case "$dir" "$WORK/empty-output.log"
expect_exit_nonzero "empty output"
expect_log "$WORK/empty-output.log" "FAIL  flac -8: output file is empty"

# ---------------------------------------------------------------------------
# Guards: unknown triple and missing binaries must exit non-zero.
# ---------------------------------------------------------------------------
"$VERIFY" no-such-triple >"$WORK/unknown-triple.log" 2>&1
if [ $? -eq 0 ]; then
  fail "unknown triple: verify.sh exited 0"
else
  pass "unknown triple: verify.sh rejects it"
fi
if grep -qF 'unsupported target triple' "$WORK/unknown-triple.log"; then
  pass "unknown triple: names the rejection"
else
  fail "unknown triple: missing unsupported-target line"
fi

"$VERIFY" x86_64-apple-darwin >"$WORK/intel.log" 2>&1
CASE_STATUS=$?
expect_exit_nonzero "Intel triple"
expect_log "$WORK/intel.log" "unsupported target triple x86_64-apple-darwin"
if grep -qF 'Rosetta' "$WORK/intel.log" || grep -qF 'arch -x86_64' "$WORK/intel.log"; then
  fail "Intel triple: verify.sh offered a Rosetta fallback"
else
  pass "Intel triple: no Rosetta fallback"
fi
if [ -d "$HERE/../work/verify-x86_64-apple-darwin" ]; then
  fail "Intel triple: verify.sh created a work directory"
else
  pass "Intel triple: no work directory was created"
fi

dir=$(new_case only-ffprobe)
ln -s "$REAL_FP" "$dir/out/$ARM/ffprobe-$ARM"
"$dir/verify.sh" "$ARM" >"$WORK/only-ffprobe.log" 2>&1
CASE_STATUS=$?
expect_exit_nonzero "missing ffmpeg"

printf '\n'
if [ "$FAILED" -ne 0 ]; then
  printf '%d negative check(s) failed\n' "$FAILED" >&2
  exit 1
fi
printf 'All verify.sh negative checks passed\n'
