use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::token::Sources;
use crate::{Metadata, Report};

const CRATE_TIERS: &[(&str, i8)] = &[
    ("xtask", -1),
    ("mm-core", 0),
    ("mm-taglib", 0),
    ("rig-sqlite", 0),
    ("mm-i18n", 1),
    ("mm-db", 1),
    ("mm-secrets", 1),
    ("mm-media", 2),
    ("mm-audio", 2),
    ("mm-ai", 2),
    ("mm-app", 3),
    ("mm-ui-kit", 4),
    ("mm-plugin-api", 5),
    ("mm-ui", 7),
];
const REQUIRED_NON_UI_CRATES: &[&str] = &[
    "mm-core",
    "mm-i18n",
    "mm-db",
    "mm-secrets",
    "mm-taglib",
    "mm-media",
    "mm-audio",
    "mm-ai",
    "mm-app",
];
const DOMAIN_ENGINE_CRATES: &[&str] = &["mm-media", "mm-audio", "mm-ai"];
const TOOLING_CRATES: &[&str] = &["xtask"];

fn tier(name: &str) -> Option<i8> {
    CRATE_TIERS
        .iter()
        .find(|(crate_name, _)| *crate_name == name)
        .map(|(_, tier)| *tier)
        .or_else(|| name.starts_with("mm-plugin-").then_some(6))
}

fn validate_metadata(meta: &Value) -> Vec<(PathBuf, String)> {
    let mut errors = Vec::new();
    let Some(packages) = meta["packages"].as_array() else {
        return vec![(
            "Cargo.toml".into(),
            "cargo metadata is missing packages".into(),
        )];
    };
    let packages: BTreeMap<_, _> = packages
        .iter()
        .map(|package| (package["name"].as_str().unwrap_or(""), package))
        .collect();
    let missing: BTreeSet<_> = REQUIRED_NON_UI_CRATES
        .iter()
        .copied()
        .chain(["mm-ui"])
        .filter(|name| !packages.contains_key(name))
        .collect();
    if !missing.is_empty() {
        errors.push((
            "Cargo.toml".into(),
            format!(
                "missing expected workspace crates in cargo metadata: {}",
                missing.into_iter().collect::<Vec<_>>().join(", ")
            ),
        ));
    }
    let mut edges: BTreeMap<&str, BTreeSet<&str>> = packages
        .keys()
        .map(|name| (*name, BTreeSet::new()))
        .collect();
    for (&name, package) in &packages {
        let manifest = PathBuf::from(package["manifest_path"].as_str().unwrap_or("Cargo.toml"));
        let src_tier = tier(name);
        if src_tier.is_none() {
            errors.push((manifest.clone(), format!(
                "workspace crate `{name}` has no architectural tier assigned in xtask/src/rules/dag.rs"
            )));
        }
        for dep in package["dependencies"].as_array().into_iter().flatten() {
            let dep_name = dep["name"].as_str().unwrap_or("");
            let kind = dep["kind"].as_str().unwrap_or("normal");
            if dep_name.starts_with("gpui") && !matches!(src_tier, Some(4..=7)) {
                errors.push((manifest.clone(), format!(
                    "{name} ({kind} dep) depends on `{dep_name}`; only UI-layer crates may depend on `gpui*`"
                )));
            }
            if TOOLING_CRATES.contains(&dep_name) && name != "xtask" {
                errors.push((
                    manifest.clone(),
                    format!("{name} ({kind} dep) must not depend on tooling crate `{dep_name}`"),
                ));
            }
            let dst_tier = tier(dep_name);
            if dst_tier.is_none() && !packages.contains_key(dep_name) {
                continue;
            }
            if packages.contains_key(dep_name) {
                edges.entry(name).or_default().insert(dep_name);
            }
            if name == "mm-core" {
                errors.push((manifest.clone(), format!(
                    "`mm-core` must have zero internal workspace dependencies, found `{dep_name}` ({kind})"
                )));
                continue;
            }
            if DOMAIN_ENGINE_CRATES.contains(&name) && dep_name == "mm-app" {
                errors.push((
                    manifest.clone(),
                    format!("`{name}` ({kind} dep) must not cross-depend on `mm-app`"),
                ));
                continue;
            }
            if let (Some(src), Some(dst)) = (src_tier, dst_tier)
                && (dst >= src || dep_name == "mm-ui")
            {
                let reason = if dep_name == "mm-ui" {
                    "no crate may depend on `mm-ui`"
                } else {
                    "dependencies must flow strictly downward"
                };
                errors.push((manifest.clone(), format!(
                    "layering violation: `{name}` (tier {src}) depends on `{dep_name}` (tier {dst}, kind={kind}); {reason}"
                )));
            }
        }
    }
    let mut done = BTreeSet::new();
    for &name in edges.keys() {
        cycles(name, &edges, &mut done, &mut Vec::new(), &mut errors);
    }
    errors
}

/// Whether a manifest inherits the workspace lints: a `[lints]` table holding `workspace = true`.
/// Cargo rejects a `[lints]` table that both inherits and overrides, so this is the whole check.
fn inherits_workspace_lints(manifest: &str) -> bool {
    let mut in_lints = false;
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with('[') {
            in_lints = line == "[lints]";
        } else if in_lints
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "workspace"
            && value.trim() == "true"
        {
            return true;
        }
    }
    false
}

fn cycles<'a>(
    node: &'a str,
    edges: &BTreeMap<&'a str, BTreeSet<&'a str>>,
    done: &mut BTreeSet<&'a str>,
    trail: &mut Vec<&'a str>,
    errors: &mut Vec<(PathBuf, String)>,
) {
    if let Some(start) = trail.iter().position(|name| *name == node) {
        let mut cycle = trail[start..].to_vec();
        cycle.push(node);
        errors.push((
            "Cargo.toml".into(),
            format!("crate dependency cycle detected: {}", cycle.join(" -> ")),
        ));
        return;
    }
    if done.contains(node) {
        return;
    }
    trail.push(node);
    for &next in &edges[node] {
        cycles(next, edges, done, trail, errors);
    }
    trail.pop();
    done.insert(node);
}

pub(crate) fn check(root: &Path, _sources: &Sources, metadata: &Metadata, report: &mut Report) {
    for (manifest, error) in validate_metadata(&metadata.cargo) {
        report.error(root, &manifest, 1, error);
    }
    // Every member, and the patched non-member compatibility crate, takes its lints from
    // `[workspace.lints]`; a crate that skips them would drift silently.
    let manifests = metadata.cargo["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| package["manifest_path"].as_str().map(PathBuf::from))
        .chain([root.join("crates/rig-sqlite-compat/Cargo.toml")]);
    for manifest in manifests {
        match fs::read_to_string(&manifest) {
            Ok(text) if inherits_workspace_lints(&text) => {}
            Ok(_) => report.error(
                root,
                &manifest,
                1,
                "crate must inherit the workspace lints: add `[lints]` with `workspace = true`",
            ),
            Err(err) => report.error(root, &manifest, 1, err.to_string()),
        }
    }
    let path = root.join("crates/rig-sqlite-compat/Cargo.toml");
    if path.is_file() {
        match fs::read_to_string(&path) {
            Ok(text) => {
                for forbidden in ["gpui", "mm-ui", "mm-app"] {
                    if let Some(line) = text.lines().position(|line| line.contains(forbidden)) {
                        report.error(
                            root,
                            &path,
                            line + 1,
                            format!("compatibility crate must not reference `{forbidden}`"),
                        );
                    }
                }
            }
            Err(err) => report.error(root, &path, 1, err.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn valid_meta() -> Value {
        json!({"packages": [
            {"name": "mm-core", "dependencies": []},
            {"name": "mm-taglib", "dependencies": []},
            {"name": "mm-i18n", "dependencies": [{"name": "mm-core", "kind": null}]},
            {"name": "mm-db", "dependencies": [{"name": "mm-core", "kind": null}]},
            {"name": "mm-secrets", "dependencies": [{"name": "mm-core", "kind": null}]},
            {"name": "mm-media", "dependencies": [{"name": "mm-core", "kind": null}, {"name": "mm-db", "kind": null}]},
            {"name": "mm-audio", "dependencies": [{"name": "mm-core", "kind": null}]},
            {"name": "mm-ai", "dependencies": [{"name": "mm-core", "kind": null}]},
            {"name": "mm-app", "dependencies": [{"name": "mm-core", "kind": null}, {"name": "mm-media", "kind": null}]},
            {"name": "mm-ui-kit", "dependencies": [
                {"name": "mm-core", "kind": null}, {"name": "mm-i18n", "kind": null}, {"name": "gpui-kit", "kind": null}
            ]},
            {"name": "mm-plugin-api", "dependencies": [
                {"name": "mm-ui-kit", "kind": null}, {"name": "gpui-kit", "kind": null}
            ]},
            {"name": "mm-ui", "dependencies": [
                {"name": "mm-app", "kind": null}, {"name": "mm-ui-kit", "kind": null}, {"name": "gpui-kit", "kind": null}
            ]}
        ]})
    }

    fn add_dep(meta: &mut Value, name: &str, dependency: &str, kind: Value) {
        let package = meta["packages"]
            .as_array_mut()
            .expect("packages")
            .iter_mut()
            .find(|package| package["name"] == name)
            .expect("fixture crate");
        package["dependencies"]
            .as_array_mut()
            .expect("dependencies")
            .push(json!({"name": dependency, "kind": kind}));
    }

    #[test]
    fn valid_metadata() {
        assert!(validate_metadata(&valid_meta()).is_empty());
    }

    #[test]
    fn ui_kit_may_use_gpui_and_sits_below_mm_ui() {
        let mut meta = valid_meta();
        let errors = validate_metadata(&meta);
        assert!(errors.is_empty(), "{errors:?}");

        add_dep(&mut meta, "mm-ui-kit", "mm-ui", Value::Null);
        let errors = validate_metadata(&meta);
        assert!(
            errors.iter().any(|(_, error)| error
                .contains("layering violation: `mm-ui-kit` (tier 4) depends on `mm-ui` (tier 7")),
            "{errors:?}"
        );
    }

    #[test]
    fn plugin_api_sits_between_kit_and_mm_ui() {
        let mut meta = valid_meta();
        let errors = validate_metadata(&meta);
        assert!(errors.is_empty(), "{errors:?}");

        add_dep(&mut meta, "mm-plugin-api", "mm-ui", Value::Null);
        let errors = validate_metadata(&meta);
        assert!(
            errors.iter().any(|(_, error)| error.contains(
                "layering violation: `mm-plugin-api` (tier 5) depends on `mm-ui` (tier 7, kind=normal)"
            )),
            "{errors:?}"
        );
    }

    #[test]
    fn plugin_crates_are_tier_six_and_isolated() {
        let mut meta = valid_meta();
        meta["packages"].as_array_mut().unwrap().extend([
            json!({"name": "mm-plugin-foo", "dependencies": []}),
            json!({"name": "mm-plugin-bar", "dependencies": []}),
        ]);
        for dependency in ["mm-plugin-api", "mm-ui-kit", "mm-media", "gpui-kit"] {
            add_dep(&mut meta, "mm-plugin-foo", dependency, Value::Null);
        }
        assert_eq!(tier("mm-plugin-foo"), Some(6));
        let errors = validate_metadata(&meta);
        assert!(errors.is_empty(), "{errors:?}");

        for (dependency, kind) in [
            ("mm-ui", "normal"),
            ("mm-plugin-bar", "normal"),
            ("mm-ui", "dev"),
        ] {
            add_dep(&mut meta, "mm-plugin-foo", dependency, json!(kind));
        }
        let errors = validate_metadata(&meta);
        assert_eq!(errors.len(), 3, "{errors:?}");
        for (dependency, kind) in [
            ("mm-ui", "normal"),
            ("mm-plugin-bar", "normal"),
            ("mm-ui", "dev"),
        ] {
            assert!(
                errors
                    .iter()
                    .any(|(_, error)| error.contains(&format!("`{dependency}`"))
                        && error.contains(&format!("kind={kind}"))),
                "{errors:?}"
            );
        }
    }

    #[test]
    fn gpui_leak() {
        for kind in [Value::Null, json!("dev"), json!("build")] {
            let mut meta = valid_meta();
            add_dep(&mut meta, "mm-app", "gpui-kit", kind);
            assert!(
                validate_metadata(&meta)
                    .iter()
                    .any(|(_, error)| error.contains("gpui-kit"))
            );
        }
    }

    #[test]
    fn core_dep() {
        let mut meta = valid_meta();
        add_dep(&mut meta, "mm-core", "mm-db", Value::Null);
        let errors = validate_metadata(&meta);
        assert!(
            errors
                .iter()
                .any(|(_, error)| error.contains("must have zero internal"))
        );
        assert!(
            errors
                .iter()
                .any(|(_, error)| error.contains("mm-core -> mm-db -> mm-core"))
        );
    }

    #[test]
    fn app_cross() {
        let mut meta = valid_meta();
        add_dep(&mut meta, "mm-media", "mm-app", Value::Null);
        assert!(
            validate_metadata(&meta)
                .iter()
                .any(|(_, error)| error.contains("must not cross-depend on `mm-app`"))
        );
    }

    #[test]
    fn engine_peers_and_upward_edges_are_rejected() {
        for (name, dep) in [
            ("mm-media", "mm-audio"),
            ("mm-audio", "mm-ai"),
            ("mm-ai", "mm-media"),
            ("mm-taglib", "mm-core"),
        ] {
            let mut meta = valid_meta();
            add_dep(&mut meta, name, dep, json!("dev"));
            assert!(
                validate_metadata(&meta)
                    .iter()
                    .any(|(_, error)| error.contains("layering violation"))
            );
        }
    }

    #[test]
    fn tooling_cannot_become_a_product_dependency() {
        let mut meta = valid_meta();
        meta["packages"]
            .as_array_mut()
            .expect("packages")
            .push(json!({
                "name": "xtask", "dependencies": [{"name": "proc-macro2"}, {"name": "serde_json"}]
            }));
        assert!(validate_metadata(&meta).is_empty());
        add_dep(&mut meta, "mm-ui", "xtask", json!("build"));
        assert!(
            validate_metadata(&meta)
                .iter()
                .any(|(_, error)| error.contains("must not depend on tooling crate `xtask`"))
        );
    }

    #[test]
    fn unknown_and_missing_crates_fail_closed() {
        let mut meta = valid_meta();
        meta["packages"][0]["name"] = json!("unknown");
        let errors = validate_metadata(&meta);
        assert!(errors.iter().any(
            |(_, error)| error.contains("missing expected workspace crates")
                && error.contains("mm-core")
        ));
        assert!(
            errors
                .iter()
                .any(|(_, error)| error.contains("`unknown` has no architectural tier"))
        );
    }

    #[test]
    fn crates_must_inherit_the_workspace_lints() {
        for accepted in [
            "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n",
            "[lints]  # shared\n  workspace=true   # from [workspace.lints]\n[dependencies]\n",
        ] {
            assert!(inherits_workspace_lints(accepted), "{accepted}");
        }
        for rejected in [
            "[package]\nname = \"a\"\n",
            "[lints]\nworkspace = false\n",
            "[lints]\n# workspace = true\n",
            "[lints]\n[dependencies]\nworkspace = true\n",
            "[lints.clippy]\nworkspace = true\n",
        ] {
            assert!(!inherits_workspace_lints(rejected), "{rejected}");
        }
    }

    #[test]
    fn ui_dependencies_are_forbidden_even_from_ui_itself() {
        for name in ["mm-ui", "mm-app"] {
            let mut meta = valid_meta();
            add_dep(&mut meta, name, "mm-ui", Value::Null);
            assert!(
                validate_metadata(&meta)
                    .iter()
                    .any(|(_, error)| error.contains("no crate may depend on `mm-ui`"))
            );
        }
    }
}
