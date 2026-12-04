#!/usr/bin/env python3
import json, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
CONF = ROOT / "src-tauri" / "tauri.conf.json"
NEED = """
licenses/taglib/MPL-1.1.txt licenses/taglib/UTFCPP-LICENSE.txt licenses/taglib/NOTICE.txt
scripts/build-ffmpeg/LICENSES/LGPL-2.0.txt scripts/build-ffmpeg/LICENSES/LGPL-2.1.txt
scripts/build-ffmpeg/LICENSES/OPUS-COPYING.txt scripts/build-ffmpeg/LICENSES/LAME-NOTICE.md
scripts/build-ffmpeg/LICENSES/libopus-NOTICE.md scripts/build-ffmpeg/LICENSES/SOURCE_OFFER.md
scripts/build-ffmpeg/build.sh scripts/build-ffmpeg/build-windows.sh scripts/build-ffmpeg/versions.env
CC0-1.0.txt PUBLIC-DOMAIN.md
""".split()
ORIGIN = {NEED[0]: ROOT / "taglib/COPYING.MPL", NEED[1]: ROOT / "taglib/3rdparty/utfcpp/LICENSE"}
SHA = ("FFMPEG_SHA256", "LAME_SHA256", "OPUS_SHA256")

def main():
    res = json.loads(CONF.read_text()).get("bundle", {}).get("resources")
    if not isinstance(res, dict):
        print("FAIL bundle.resources is not an object", file=sys.stderr)
        return 1
    bad, got, files = 0, {}, {}
    for src, dest in res.items():
        if isinstance(src, str) and isinstance(dest, str) and dest and not dest.startswith(("/", "..")):
            got.setdefault(dest, []).append(src)
        else:
            bad += 1
            print(f"FAIL bad entry {src!r} -> {dest!r}", file=sys.stderr)
    for dest, srcs in got.items():
        path = (CONF.parent / srcs[0]).resolve() if len(srcs) == 1 else None
        if not (path and path.is_relative_to(ROOT) and path.is_file() and path.stat().st_size):
            bad += 1
            print(f"FAIL {dest} ({len(srcs)} sources)", file=sys.stderr)
            continue
        files[dest] = path
        if dest in NEED:
            canon = (ROOT / dest).resolve()
            if path != canon and not (canon.is_file() and path.read_bytes() == canon.read_bytes()):
                bad += 1
                print(f"FAIL {dest} source is not {dest}", file=sys.stderr)
        origin = ORIGIN.get(dest)
        if origin and path.read_bytes() != origin.read_bytes():
            bad += 1
            print(f"FAIL {dest} != {origin.relative_to(ROOT)}", file=sys.stderr)
    missing = [d for d in NEED if d not in got]
    if missing:
        bad += len(missing)
        print("FAIL missing " + " ".join(missing), file=sys.stderr)
    offer, env = files.get(NEED[8]), files.get(NEED[11])
    if offer and env:
        text = offer.read_text()
        pins = {k: v for ln in env.read_text().splitlines() if "=" in ln for k, v in [ln.split("=", 1)] if k in SHA}
        for key in SHA:
            if not pins.get(key) or pins[key] not in text:
                bad += 1
                print(f"FAIL SOURCE_OFFER missing {key}", file=sys.stderr)
    return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main())
