#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::process::Command;

fn rustc_version_command(rustc: Option<OsString>) -> Command {
    let mut command = Command::new(rustc.unwrap_or_else(|| "rustc".into()));
    command.arg("--version");
    command
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RUSTC");
    let output = rustc_version_command(std::env::var_os("RUSTC"))
        .output()
        .expect("rustc --version");
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text.split_whitespace().nth(1).unwrap_or("unknown");
    println!("cargo:rustc-env=MM_RUSTC_VERSION={version}");
}

#[cfg(test)]
#[test]
fn compiler_version_uses_the_configured_rustc_path() {
    let compiler = OsString::from("alternate toolchain/rustc");
    let command = rustc_version_command(Some(compiler.clone()));
    assert_eq!(command.get_program(), compiler);
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["--version"]);
    assert_eq!(rustc_version_command(None).get_program(), "rustc");
}
