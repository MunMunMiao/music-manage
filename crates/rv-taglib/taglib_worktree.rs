use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

fn complete_source(path: &Path) -> bool {
    path.join("CMakeLists.txt").is_file() && path.join("3rdparty/utfcpp/source/utf8.h").is_file()
}

pub(super) fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|text| text.trim_end().to_owned())
}

fn pinned_taglib(root: &Path) -> Option<String> {
    let entry = git(root, &["ls-tree", "HEAD", "--", "taglib"])?;
    let (reference, path) = entry.split_once('\t')?;
    if path != "taglib" {
        return None;
    }
    Some(reference.strip_prefix("160000 commit ")?.to_owned())
}

fn is_pinned_source(source: &Path, pin: &str) -> bool {
    complete_source(source)
        && git(source, &["rev-parse", "--show-prefix"]).is_some_and(|prefix| prefix.is_empty())
        && git(source, &["rev-parse", "HEAD"]).is_some_and(|head| head == pin)
        && git(
            source,
            &[
                "diff",
                "--quiet",
                "--no-ext-diff",
                "--ignore-submodules=none",
                "HEAD",
                "--",
            ],
        )
        .is_some()
}

/// Drop the Windows verbatim (`\\?\`) prefix that `Path::canonicalize` always produces.
///
/// CMake's Visual Studio generator copies the source directory verbatim into the generated
/// `.vcxproj`, and `cl.exe` cannot open a verbatim path:
///
/// ```text
/// error C1083: Cannot open source file:
///   '\\?\D:\a\music-manage\music-manage\taglib\taglib\mpeg\mpegfile.cpp': No such file or directory
/// ```
///
/// The files are present; only the prefix makes them unreachable to MSBuild. UNC paths survive
/// the conversion: `\\?\UNC\server\share` becomes `\\server\share`.
///
/// Paths longer than `MAX_PATH` would need the prefix, but CMake cannot build those anyway, so
/// stripping is strictly an improvement for the cases this module feeds.
#[cfg(windows)]
fn toolchain_visible(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path;
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

#[cfg(not(windows))]
fn toolchain_visible(path: PathBuf) -> PathBuf {
    path
}

pub(super) fn taglib_source(root: &Path, explicit: Option<&OsStr>) -> Result<PathBuf, String> {
    let local = root.join("taglib");
    let git_entry = root.join(".git");
    let source = if let Some(path) = explicit {
        root.join(path)
    } else if git_entry.exists() {
        let pin = pinned_taglib(root).ok_or("Cannot read the workspace's pinned TagLib gitlink")?;
        if is_pinned_source(&local, &pin) {
            return local
                .canonicalize()
                .map(toolchain_visible)
                .map_err(|error| error.to_string());
        }
        if git_entry.is_file()
            && let Some(common) = git(
                root,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            )
            && let Ok(common) = Path::new(&common).canonicalize()
            && common.ends_with(".git")
            && let Some(main) = common.parent()
            && git(main, &["rev-parse", "--show-prefix"]).is_some_and(|prefix| prefix.is_empty())
        {
            let main_source = main.join("taglib");
            if is_pinned_source(&main_source, &pin)
                && let Ok(canonical) = main_source.canonicalize()
                && canonical == main_source
            {
                return Ok(toolchain_visible(canonical));
            }
        }
        return Err(format!(
            "No complete TagLib checkout at the pinned commit {pin}. Initialize the pinned submodule and utf8cpp, or set RV_TAGLIB_SOURCE_DIR."
        ));
    } else {
        local
    };
    if !complete_source(&source) {
        return Err(format!(
            "TagLib CMakeLists.txt or utf8cpp header is missing at {}. Initialize the pinned submodule or set RV_TAGLIB_SOURCE_DIR.",
            source.display()
        ));
    }
    source
        .canonicalize()
        .map(toolchain_visible)
        .map_err(|error| error.to_string())
}

#[cfg(all(test, windows))]
mod verbatim_tests {
    use super::toolchain_visible;
    use std::path::PathBuf;

    #[test]
    fn strips_the_prefix_that_breaks_msbuild() {
        assert_eq!(
            toolchain_visible(PathBuf::from(r"\\?\D:\a\music-manage\taglib")),
            PathBuf::from(r"D:\a\music-manage\taglib")
        );
        assert_eq!(
            toolchain_visible(PathBuf::from(r"\\?\UNC\server\share\taglib")),
            PathBuf::from(r"\\server\share\taglib")
        );
    }

    #[test]
    fn leaves_ordinary_paths_alone() {
        assert_eq!(
            toolchain_visible(PathBuf::from(r"D:\a\music-manage\taglib")),
            PathBuf::from(r"D:\a\music-manage\taglib")
        );
        assert_eq!(
            toolchain_visible(PathBuf::from(r"\\server\share\taglib")),
            PathBuf::from(r"\\server\share\taglib")
        );
    }
}
