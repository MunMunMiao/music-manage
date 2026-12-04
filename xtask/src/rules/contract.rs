use std::collections::BTreeSet;
use std::path::Path;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use serde_json::Value;

use crate::token::{Sources, ident, item_end, punct};
use crate::{Metadata, Report};

const ALLOWED_ROOTS: &[&str] = &[
    "crate",
    "self",
    "super",
    "std",
    "core",
    "alloc",
    "serde",
    "serde_json",
    "thiserror",
];

fn foreign_dependencies(metadata: &Value) -> BTreeSet<String> {
    let Some(core) = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|package| package["name"] == "mm-core")
    else {
        return BTreeSet::new();
    };
    let mut names = BTreeSet::new();
    for dependency in core["dependencies"].as_array().into_iter().flatten() {
        let Some(name) = dependency["name"].as_str() else {
            continue;
        };
        let name = name.replace('-', "_");
        if ALLOWED_ROOTS.contains(&name.as_str()) {
            continue;
        }
        names.insert(name);
        if let Some(alias) = dependency["rename"].as_str() {
            let alias = alias.replace('-', "_");
            if !ALLOWED_ROOTS.contains(&alias.as_str()) {
                names.insert(alias);
            }
        }
    }
    names
}

fn dependency_paths(
    tokens: &[TokenTree],
    foreign: &BTreeSet<String>,
    leaks: &mut Vec<(usize, String)>,
) {
    for (i, token) in tokens.iter().enumerate() {
        if let TokenTree::Ident(name) = token
            && foreign.contains(&name.to_string())
            && tokens.get(i + 1).is_some_and(|token| punct(token, ':'))
            && tokens.get(i + 2).is_some_and(|token| punct(token, ':'))
        {
            leaks.push((name.span().start().line, name.to_string()));
        }
        if let TokenTree::Group(group) = token {
            let nested: Vec<_> = group.stream().into_iter().collect();
            dependency_paths(&nested, foreign, leaks);
        }
    }
}

fn reexports(tokens: &[TokenTree], foreign: &BTreeSet<String>, leaks: &mut Vec<(usize, String)>) {
    for branch in tokens.split(|token| punct(token, ',')) {
        let branch = if branch.len() >= 2 && punct(&branch[0], ':') && punct(&branch[1], ':') {
            &branch[2..]
        } else {
            branch
        };
        match branch.first() {
            Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
                let nested: Vec<_> = group.stream().into_iter().collect();
                reexports(&nested, foreign, leaks);
            }
            Some(TokenTree::Ident(name))
                if foreign.contains(&name.to_string())
                    && branch.get(1).is_some_and(|token| punct(token, ':'))
                    && branch.get(2).is_some_and(|token| punct(token, ':')) =>
            {
                leaks.push((name.span().start().line, name.to_string()));
            }
            _ => {}
        }
    }
}

fn check_items(
    root: &Path,
    path: &Path,
    stream: TokenStream,
    foreign: &BTreeSet<String>,
    report: &mut Report,
) {
    let tokens: Vec<_> = stream.into_iter().collect();
    let mut i = 0;
    while i < tokens.len() {
        if punct(&tokens[i], '#') {
            i += 1;
            if tokens.get(i).is_some_and(|token| punct(token, '!')) {
                i += 1;
            }
            if matches!(tokens.get(i), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket)
            {
                i += 1;
            }
            continue;
        }
        let end = i + item_end(&tokens[i..]);
        let item = &tokens[i..end];
        let public = ident(&item[0], "pub")
            && !matches!(item.get(1), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis);
        let keyword = if ident(&item[0], "pub") {
            if public { 1 } else { 2 }
        } else {
            0
        };
        if item.get(keyword).is_some_and(|token| ident(token, "mod")) {
            if let Some(TokenTree::Group(body)) = item.last()
                && body.delimiter() == Delimiter::Brace
            {
                check_items(root, path, body.stream(), foreign, report);
            }
        } else if public {
            let is_use = item.get(1).is_some_and(|token| ident(token, "use"));
            let mut leaks = Vec::new();
            if is_use {
                reexports(&item[2..], foreign, &mut leaks);
            } else {
                // shortcut: syntactic item paths only, revisit type resolution when the pinned toolchain supports it.
                dependency_paths(item, foreign, &mut leaks);
            }
            for (line, dependency) in leaks {
                let surface = if is_use {
                    format!("`pub use {dependency}::…` re-exports a dependency")
                } else {
                    format!("`{dependency}::…` exposes a dependency in a public item")
                };
                report.error(root, path, line, format!(
                    "{surface} through the Tier 0 contract crate; return a crate-owned type instead"
                ));
            }
        }
        i = end;
    }
}

pub(crate) fn check(sources: &Sources, metadata: &Metadata, report: &mut Report) {
    let root = &sources.root;
    let base = root.join("crates/mm-core/src");
    if !base.is_dir() || !root.join("crates/mm-core/Cargo.toml").is_file() {
        return;
    }
    let foreign = foreign_dependencies(&metadata.cargo);
    if foreign.is_empty() {
        return;
    }
    let files = match sources.production("crates/mm-core/src") {
        Ok(files) => files,
        Err(err) => {
            report.errors.push(err.to_owned());
            return;
        }
    };
    for (path, source) in files {
        check_items(root, path, source.production_tokens(), &foreign, report);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::Source;
    use serde_json::json;

    fn report_for(relative: &str, text: &str) -> Report {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root");
        let metadata = Metadata {
            cargo: json!({"packages": [{"name": "mm-core", "dependencies": [
                {"name": "serde"}, {"name": "serde_json"}, {"name": "thiserror"},
                {"name": "rusqlite"}
            ]}]}),
            crate_dirs: Default::default(),
        };
        let sources = Sources {
            root: root.to_owned(),
            files: Ok([(
                root.join(relative),
                Source::parse(text).expect("valid Rust tokens"),
            )]
            .into()),
        };
        let mut report = Report::default();
        check(&sources, &metadata, &mut report);
        report
    }

    #[test]
    fn original_reexport_cases() {
        let clean = "pub use serde::Serialize;\n\
                     pub use crate::wire::*;\n\
                     pub use agent::*;\n\
                     // pub use rusqlite::Connection;\n";
        assert!(
            report_for("crates/mm-core/src/lib.rs", clean)
                .errors
                .is_empty()
        );
        let source = "pub use rusqlite::Connection;\n";
        let report = report_for("crates/mm-core/src/lib.rs", source);
        assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
        assert!(report.errors[0].contains("lib.rs:1:"));
        assert!(report.errors[0].contains("rusqlite"));
        assert!(
            report_for("crates/mm-core/src/lib.rs", "pub use crate::wire::*;\n")
                .errors
                .is_empty()
        );
        assert!(
            report_for("crates/mm-core/src/tests/fixture.rs", source)
                .errors
                .is_empty()
        );
    }

    #[test]
    fn every_public_signature_shape_reports_the_dependency_line() {
        for item in [
            "pub fn probe() -> rusqlite::Connection;",
            "pub fn probe() -> Result<rusqlite::Connection, Error>;",
            "pub fn probe(arg: rusqlite::Connection) {}",
            "pub struct Probe(rusqlite::Connection);",
            "pub struct Probe { field: rusqlite::Connection }",
            "pub type Probe = rusqlite::Connection;",
            "pub const PROBE: rusqlite::Connection = make();",
        ] {
            let report = report_for("crates/mm-core/src/lib.rs", &format!("// header\n{item}\n"));
            assert_eq!(report.errors.len(), 1, "{item}: {:?}", report.errors);
            assert!(report.errors[0].contains("lib.rs:2:"));
            assert!(report.errors[0].contains("rusqlite"));
        }
    }

    #[test]
    fn allowlist_scope_and_syntactic_limits_are_preserved() {
        for item in [
            "pub fn probe() -> serde_json::Value;",
            "pub fn probe<T: serde::Serialize>() -> thiserror::Error;",
            "pub use {serde::Serialize, crate::rusqlite::Connection};",
            "pub(crate) fn probe() -> rusqlite::Connection;",
            "fn private() -> rusqlite::Connection;",
            "pub const NOTE: &str = r#\"pub use rusqlite::Connection;\"#;",
            "#[cfg(test)] pub fn probe() -> rusqlite::Connection;",
            "#[cfg(test)] mod tests { pub use rusqlite::Connection; }",
            "use rusqlite::Connection; pub fn local_alias() -> Connection;",
            "pub fn generic<T>() -> T;",
            "pub fn unrelated() -> another_crate::Type;",
        ] {
            assert!(
                report_for("crates/mm-core/src/lib.rs", item)
                    .errors
                    .is_empty(),
                "{item}"
            );
        }
        for name in [
            "tests.rs",
            "model_tests.rs",
            "test_support.rs",
            "test_support/fixture.rs",
        ] {
            assert!(
                report_for(
                    &format!("crates/mm-core/src/{name}"),
                    "pub use rusqlite::Connection;"
                )
                .errors
                .is_empty()
            );
        }
        assert!(
            report_for("crates/mm-db/src/lib.rs", "pub use rusqlite::Connection;")
                .errors
                .is_empty()
        );
    }

    #[test]
    fn item_boundaries_nested_modules_and_multiline_reexports() {
        for source in [
            "fn private() { use rusqlite::Connection; }\npub fn probe() -> rusqlite::Connection;",
            "#[cfg(test)] pub fn fixture() -> rusqlite::Connection;\npub type Probe = rusqlite::Connection;",
            "pub mod nested {\npub use rusqlite::Connection; }",
            "mod nested {\npub struct Probe(rusqlite::Connection); }",
            "pub use\n ::rusqlite::Connection;",
            "pub use {serde::Serialize,\nrusqlite::Connection};",
            "pub const fn probe<const N: usize = { 2 }>()\n -> rusqlite::Connection { make() }",
            "pub fn probe() {\nlet _ = rusqlite::Connection::open(); }",
        ] {
            let report = report_for("crates/mm-core/src/lib.rs", source);
            assert_eq!(report.errors.len(), 1, "{source}: {:?}", report.errors);
            assert!(
                report.errors[0].contains("lib.rs:2:"),
                "{:?}",
                report.errors
            );
        }
    }

    #[test]
    fn dependencies_include_all_kinds_renames_and_rust_path_spelling() {
        let metadata = json!({"packages": [
            {"name": "mm-core", "dependencies": [
                {"name": "serde", "rename": "serialization"},
                {"name": "serde_json"}, {"name": "thiserror"},
                {"name": "foreign-crate", "kind": null, "rename": "foreign_alias"},
                {"name": "dev-dep", "kind": "dev"},
                {"name": "build-dep", "kind": "build"}
            ]},
            {"name": "mm-db", "dependencies": [{"name": "unrelated"}]}
        ]});
        assert_eq!(
            foreign_dependencies(&metadata),
            ["foreign_crate", "foreign_alias", "dev_dep", "build_dep"]
                .map(str::to_owned)
                .into()
        );
    }
}
