//! Test-only helpers.
//!
//! In production `mm-app` resolves the FFmpeg sidecar once, through `mm-media`, and injects the
//! path. Tests stand in for that with the machine's `ffmpeg`: `MM_FFMPEG_PATH` (set by CI), then
//! `PATH`, then the Homebrew prefixes.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The `ffmpeg` the tests run. Panics when the machine has none.
pub(crate) fn ffmpeg() -> PathBuf {
    configured_ffmpeg().expect("ffmpeg binary is required: set MM_FFMPEG_PATH or put it on PATH")
}

/// `ffmpeg` when the machine has one, for players that may need the transcode path.
pub(crate) fn configured_ffmpeg() -> Option<PathBuf> {
    static FFMPEG: OnceLock<Option<PathBuf>> = OnceLock::new();
    FFMPEG
        .get_or_init(|| {
            std::env::var_os("MM_FFMPEG_PATH")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .or_else(path_ffmpeg)
                .or_else(|| {
                    ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
                        .into_iter()
                        .map(PathBuf::from)
                        .find(|path| path.is_file())
                })
        })
        .clone()
}

/// The first `ffmpeg` on `PATH` (a full system build, unlike the audio-only sidecar).
pub(crate) fn path_ffmpeg() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
