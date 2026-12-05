use std::path::PathBuf;

mod taglib_worktree;

/// Why the build failed. `main` returns it and Rust prints it through `Debug`, so `Debug` writes
/// the message as-is instead of a quoted, escaped string.
struct BuildError(String);

impl std::fmt::Debug for BuildError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn main() -> Result<(), BuildError> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=taglib_worktree.rs");
    println!("cargo:rerun-if-changed=native/rv_taglib.h");
    println!("cargo:rerun-if-changed=native/rv_taglib.cpp");
    println!("cargo:rerun-if-env-changed=RV_TAGLIB_SOURCE_DIR");

    let root = manifest.join("../..");
    if root.join(".git").is_file() {
        println!("cargo:rerun-if-changed={}", root.join(".git").display());
    }
    if root.join("taglib").exists() {
        println!("cargo:rerun-if-changed={}", root.join("taglib").display());
    }
    let explicit = std::env::var_os("RV_TAGLIB_SOURCE_DIR");
    let taglib_src =
        taglib_worktree::taglib_source(&root, explicit.as_deref()).map_err(BuildError)?;
    if explicit.is_none()
        && root.join(".git").exists()
        && let Some(path) = taglib_worktree::git(
            &taglib_src,
            &["rev-parse", "--path-format=absolute", "--git-path", "HEAD"],
        )
    {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-changed={}", taglib_src.display());
    // Use the same checkout for this crate's native test fixtures.
    println!(
        "cargo:rustc-env=RV_TAGLIB_SOURCE_DIR={}",
        taglib_src.display()
    );
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").expect("CARGO_CFG_TARGET_OS");
    let profile = std::env::var("PROFILE").expect("PROFILE");
    let target = std::env::var("TARGET").expect("TARGET");
    // Stay outside Cargo's build hash; CI caches target/taglib keyed on the submodule SHA.
    let out = root
        .join("target")
        .join("taglib")
        .join(target)
        .join(profile);
    std::fs::create_dir_all(&out).expect("taglib out dir");
    let mut config = cmake::Config::new(&taglib_src);
    config
        .out_dir(&out)
        .define("BUILD_SHARED_LIBS", "OFF")
        .define("BUILD_BINDINGS", "OFF")
        .define("BUILD_TESTING", "OFF")
        .define("BUILD_EXAMPLES", "OFF")
        .define("WITH_ZLIB", "OFF")
        .define("CMAKE_CXX_STANDARD", "17")
        .define("CMAKE_POSITION_INDEPENDENT_CODE", "ON")
        .define("CMAKE_POLICY_VERSION_MINIMUM", "3.5");
    if target_os == "macos" {
        config.define("CMAKE_OSX_DEPLOYMENT_TARGET", "13.0");
    }
    if target_os == "windows" {
        // The `cmake` crate passes `--config Debug` for a debug profile, and MSVC then builds
        // TagLib against the debug CRT (/MDd). rustc always links the release CRT (/MD), so the
        // debug-build objects reference `__imp__CrtDbgReport` and the link fails with LNK2001.
        // Pin the runtime for every configuration instead of trusting the profile.
        config.define("CMAKE_MSVC_RUNTIME_LIBRARY", "MultiThreadedDLL");
    }
    let dst = config.build();

    for lib_dir in ["lib", "lib64"] {
        let candidate = dst.join(lib_dir);
        if candidate.is_dir() {
            println!("cargo:rustc-link-search=native={}", candidate.display());
        }
    }
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .file(manifest.join("native/rv_taglib.cpp"))
        .include(manifest.join("native"))
        .include(dst.join("include"))
        .include(taglib_src.join("3rdparty/utfcpp/source"))
        .define("TAGLIB_STATIC", None)
        .warnings(true);
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        build.flag_if_supported("/EHsc");
    }
    build.compile("rv_taglib");
    // GNU ld resolves static archives in a single left-to-right pass, so the library that
    // satisfies the wrapper object symbols must come *after* the wrapper. Emitting `tag`
    // first leaves every `TagLib::*` reference unresolved on Linux.
    println!("cargo:rustc-link-lib=static=tag");
    Ok(())
}
