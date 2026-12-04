#![forbid(unsafe_code)]
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool: the guardrail report is its output"
)]

mod rules;
mod token;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use serde_json::Value;
use token::Sources;

struct Metadata {
    cargo: Value,
    crate_dirs: BTreeSet<PathBuf>,
}

impl Metadata {
    fn load(root: &Path) -> Result<Self, String> {
        let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("CARGO_PROFILE_TEST_DEBUG", "0")
            .env("CARGO_INCREMENTAL", "0")
            .current_dir(root)
            .output()
            .map_err(|err| format!("Cargo.toml:1: could not run cargo metadata: {err}"))?;
        if !output.status.success() {
            return Err(format!(
                "Cargo.toml:1: cargo metadata failed ({}):\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let cargo: Value = serde_json::from_slice(&output.stdout)
            .map_err(|err| format!("Cargo.toml:1: invalid cargo metadata: {err}"))?;
        let packages = cargo["packages"]
            .as_array()
            .ok_or("Cargo.toml:1: cargo metadata is missing packages")?;
        let mut crate_dirs = BTreeSet::new();
        for package in packages {
            let manifest = package["manifest_path"]
                .as_str()
                .ok_or("Cargo.toml:1: cargo metadata package is missing manifest_path")?;
            let dir = Path::new(manifest)
                .parent()
                .ok_or("Cargo.toml:1: invalid package manifest_path")?;
            crate_dirs.insert(dir.to_path_buf());
        }
        // The patched compatibility crate is not a workspace member.
        let compat = root.join("crates/rig-sqlite-compat");
        if compat.is_dir() {
            crate_dirs.insert(compat);
        }
        Ok(Self { cargo, crate_dirs })
    }
}

#[derive(Default)]
struct Report {
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl Report {
    fn error(&mut self, root: &Path, path: &Path, line: usize, message: impl AsRef<str>) {
        // Diagnostics are read by humans, by the rule self-tests and by cross-platform runs, so
        // they always use forward slashes: a Windows run must print the same line a Linux run does.
        let shown = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string()
            .replace('\\', "/");
        self.errors
            .push(format!("{shown}:{line}: {}", message.as_ref()));
    }
}

type Rule = fn(&Sources, &Metadata, &mut Report);
const RULES: &[(&str, Rule)] = &[
    ("rule1", |sources, metadata, report| {
        rules::dag::check(&sources.root, sources, metadata, report)
    }),
    ("rule2", rules::unsafe_attr::check),
    ("rule3", |sources, _, report| {
        rules::ui_drift::check(sources, report)
    }),
    ("rule4", |sources, _, report| {
        rules::i18n::check(&sources.root, sources, report)
    }),
    ("rule5", |sources, _, report| {
        rules::component::check(sources, report)
    }),
    ("rule7", |sources, _, report| {
        rules::process::check(sources, report)
    }),
    ("rule8", rules::contract::check),
    ("rule9", |sources, _, report| {
        rules::design_tokens::check(sources, report)
    }),
];

fn selected_rules(args: &[String]) -> Result<Vec<&str>, &'static str> {
    let only = match args {
        [command] if command == "guardrails" => return Ok(RULES.iter().map(|r| r.0).collect()),
        [command, flag, only] if command == "guardrails" && flag == "--only" => only,
        _ => {
            return Err(
                "usage: cargo xtask guardrails [--only rule1,rule2,rule3,rule4,rule5,rule7,rule8,rule9]",
            );
        }
    };
    let selected: Vec<_> = only.split(',').collect();
    if selected
        .iter()
        .any(|name| !RULES.iter().any(|r| r.0 == *name))
    {
        return Err("--only accepts rule1, rule2, rule3, rule4, rule5, rule7, rule8 and rule9");
    }
    Ok(selected)
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let selected = match selected_rules(&args) {
        Ok(selected) => selected,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    let start = Instant::now();
    let metadata = match Metadata::load(root) {
        Ok(metadata) => metadata,
        Err(err) => {
            eprintln!("[FAIL] {err}");
            return ExitCode::FAILURE;
        }
    };
    let step = Instant::now();
    let sources = Sources::read(root, &metadata.crate_dirs);
    if let Ok(files) = sources.all() {
        println!(
            "[xtask] loaded {} Rust source file(s) in {:.0} ms",
            files.len(),
            step.elapsed().as_secs_f64() * 1000.0
        );
    }
    let mut report = Report::default();
    for &(name, check) in RULES {
        if !selected.contains(&name) {
            continue;
        }
        let before = report.errors.len();
        let warnings_before = report.warnings.len();
        let step = Instant::now();
        check(&sources, &metadata, &mut report);
        let status = if report.errors.len() == before {
            "PASS"
        } else {
            "FAIL"
        };
        println!(
            "[{status}] {name} ({:.0} ms)",
            step.elapsed().as_secs_f64() * 1000.0
        );
        for error in &report.errors[before..] {
            eprintln!("       error: {error}");
        }
        for warning in &report.warnings[warnings_before..] {
            println!("       warn: {warning}");
        }
    }
    println!(
        "[xtask] {} violation(s) in {:.0} ms (including cargo metadata)",
        report.errors.len(),
        start.elapsed().as_secs_f64() * 1000.0
    );
    if report.errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_selection_rejects_empty_or_unknown_rules() {
        let args = |values: &[&str]| values.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            selected_rules(&args(&["guardrails"])),
            Ok(vec![
                "rule1", "rule2", "rule3", "rule4", "rule5", "rule7", "rule8", "rule9"
            ])
        );
        assert_eq!(
            selected_rules(&args(&["guardrails", "--only", "rule2"])),
            Ok(vec!["rule2"])
        );
        assert_eq!(
            selected_rules(&args(&["guardrails", "--only", "rule3"])),
            Ok(vec!["rule3"])
        );
        assert_eq!(
            selected_rules(&args(&["guardrails", "--only", "rule4"])),
            Ok(vec!["rule4"])
        );
        assert_eq!(
            selected_rules(&args(&["guardrails", "--only", "rule5"])),
            Ok(vec!["rule5"])
        );
        assert_eq!(
            selected_rules(&args(&["guardrails", "--only", "rule7,rule8"])),
            Ok(vec!["rule7", "rule8"])
        );
        assert_eq!(
            selected_rules(&args(&["guardrails", "--only", "rule9"])),
            Ok(vec!["rule9"])
        );
        for only in ["", "rule6", "rule1,", "rule1,unknown"] {
            assert!(selected_rules(&args(&["guardrails", "--only", only])).is_err());
        }
        assert!(selected_rules(&[]).is_err());
    }
}
