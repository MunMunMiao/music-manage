pub(crate) mod component;
pub(crate) mod contract;
pub(crate) mod dag;
pub(crate) mod design_tokens;
pub(crate) mod i18n;
pub(crate) mod process;
pub(crate) mod ui_drift;
pub(crate) mod ui_roots;
pub(crate) mod unsafe_attr;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::ui_roots::ui_source_roots;
    use crate::token::Sources;
    use crate::{Metadata, RULES, Report};

    pub(super) struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!(
                "mm-shared-sources-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).expect("unique fixture directory");
            Self(root)
        }

        fn write(&self, relative: &str, text: &str) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().expect("parent")).expect("fixture directory");
            fs::write(path, text).expect("write fixture");
        }

        pub(super) fn ui_sources(files: &[(&str, &str)]) -> (Self, Sources) {
            let fixture = Self::new();
            for path in ["crates/mm-ui/src", "crates/mm-ui-kit/src"] {
                fs::create_dir_all(fixture.0.join(path)).expect("UI fixture directory");
            }
            for &(path, text) in files {
                fixture.write(path, text);
            }
            let sources = Sources::read(&fixture.0, &[fixture.0.join("crates")].into());
            (fixture, sources)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).expect("remove fixture");
        }
    }

    #[test]
    fn ui_source_roots_include_existing_plugin_sources_in_name_order() {
        let fixture = Fixture::new();
        let sources = Sources::read(&fixture.0, &BTreeSet::new());
        assert_eq!(
            ui_source_roots(&sources),
            ["crates/mm-ui/src", "crates/mm-ui-kit/src"]
        );
        for dir in [
            "crates/mm-plugin-api/src",
            "crates/plugins/zeta/src",
            "crates/plugins/demo-extra/src",
            "crates/plugins/demo/src",
            "crates/plugins/no-src/tests",
            "crates/plugins-sibling/extra/src",
        ] {
            fs::create_dir_all(fixture.0.join(dir)).expect("fixture directory");
        }
        fixture.write("crates/plugins/file-src/src", "");
        assert_eq!(
            ui_source_roots(&sources),
            [
                "crates/mm-ui/src",
                "crates/mm-ui-kit/src",
                "crates/mm-plugin-api/src",
                "crates/plugins/demo/src",
                "crates/plugins/demo-extra/src",
                "crates/plugins/zeta/src",
            ]
        );
    }

    #[test]
    fn shared_sources_preserve_the_union_and_do_not_reread_files() {
        let fixture = Fixture::new();
        let included = [
            "crates/mm-ui/build.rs",
            "crates/mm-ui/examples/playground.rs",
            "crates/mm-ui-kit/src/components/button.rs",
            "crates/mm-ui/src/lib.rs",
            "crates/mm-ui/src/test_support/helper.rs",
            "crates/mm-ui/src/tests.rs",
            "crates/mm-ui/tests/rendering.rs",
            "crates/rig-sqlite-compat/src/lib.rs",
            "xtask/src/main.rs",
        ];
        for path in included {
            fixture.write(path, "fn live() {}\n#[cfg(test)]\nfn fixture() {}\n");
        }
        for path in [
            "crates/mm-ui/target/generated.rs",
            "crates/mm-ui/.git/ignored.rs",
            "crates/mm-ui/src/ignored.txt",
            "unlisted/src/lib.rs",
        ] {
            fixture.write(path, "}");
        }
        let crate_dirs = [
            "crates/mm-ui",
            "crates/mm-ui-kit",
            "crates/rig-sqlite-compat",
            "xtask",
        ]
        .map(|dir| fixture.0.join(dir))
        .into();
        let sources = Sources::read(&fixture.0, &crate_dirs);
        let files = sources.all().expect("read union");
        assert_eq!(
            files.keys().cloned().collect::<BTreeSet<_>>(),
            included.map(|path| fixture.0.join(path)).into()
        );
        assert_eq!(sources.under("crates/mm-ui").expect("UI files").count(), 6);
        for (dir, expected) in [
            ("crates/mm-ui/src", "crates/mm-ui/src/lib.rs"),
            (
                "crates/mm-ui-kit/src",
                "crates/mm-ui-kit/src/components/button.rs",
            ),
        ] {
            assert_eq!(
                sources
                    .production(dir)
                    .expect("production UI files")
                    .map(|(path, _)| path.strip_prefix(&fixture.0).expect("relative path"))
                    .collect::<Vec<_>>(),
                [std::path::Path::new(expected)]
            );
        }
        for path in included {
            fs::remove_file(fixture.0.join(path)).expect("remove source from disk");
        }
        for dir in ["crates/mm-ui", "crates/mm-ui-kit"] {
            for (path, source) in sources.under(dir).expect("cached UI files") {
                assert!(std::ptr::eq(source, &files[path]));
                assert_eq!(source.excluded_lines.len(), 1);
                assert_eq!(source.excluded_lines[0], 2..=3);
                assert_eq!(source.text, "fn live() {}\n#[cfg(test)]\nfn fixture() {}\n");
                assert_eq!(source.production_tokens().to_string(), "fn live () { }");
            }
        }
    }

    #[test]
    fn shared_sources_keep_unit16_17_18_negative_probes_and_rule_scopes() {
        let fixture = Fixture::new();
        for path in [
            "xtask/src/main.rs",
            "crates/mm-ui/src/lib.rs",
            "crates/mm-ui-kit/src/lib.rs",
            "crates/mm-core/src/lib.rs",
        ] {
            fixture.write(path, "#![forbid(unsafe_code)]\n");
        }
        fixture.write("crates/mm-core/Cargo.toml", "");
        fixture.write("xtask/src/probe.rs", "fn probe() { unsafe {} }\n");
        fixture.write(
            "crates/mm-ui/src/probe.rs",
            "fn focus() { div().track_focus(&handle).test_support(); }\n\
             fn overlay() { deferred(div()); }\n\
             const CHECKBOX: &str = \"☑\";\n\
             fn process() { std::process::Command::new(\"ffmpeg\"); }\n\
             fn size() { div().w(px(13.)).bg(gpui_kit::rgb(0x121216)); }\n",
        );
        fixture.write(
            "crates/mm-core/src/probe.rs",
            "pub use regex::Regex;\npub fn probe() -> regex::Regex { make() }\n",
        );
        let scoped = "fn focus() { div().track_focus(&handle).test_support(); }\n\
                      fn overlay() { deferred(div()); }\n\
                      fn process() { std::process::Command::new(\"ffmpeg\"); }\n\
                      fn unchecked() { unsafe {} }\n";
        for path in [
            "crates/mm-ui/src/tests.rs",
            "crates/mm-ui/tests/probe.rs",
            "crates/mm-ui/examples/probe.rs",
            "crates/mm-ui/build.rs",
            "crates/mm-ui-kit/src/components/probe.rs",
        ] {
            fixture.write(path, scoped);
        }
        fixture.write(
            "crates/mm-ui/src/cfg.rs",
            &format!("#[cfg(test)]\n{scoped}"),
        );
        let metadata = Metadata {
            cargo: serde_json::json!({"packages": [{
                "name": "mm-core", "dependencies": [{"name": "regex"}]
            }]}),
            crate_dirs: [
                "xtask",
                "crates/mm-ui",
                "crates/mm-ui-kit",
                "crates/mm-core",
            ]
            .map(|dir| fixture.0.join(dir))
            .into(),
        };
        let sources = Sources::read(&fixture.0, &metadata.crate_dirs);
        let mut findings = BTreeSet::new();
        for &(name, check) in RULES {
            if ["rule1", "rule4"].contains(&name) {
                continue;
            }
            let mut report = Report::default();
            check(&sources, &metadata, &mut report);
            for error in report.errors {
                let mut fields = error.splitn(3, ':');
                findings.insert((
                    fields.next().expect("file").to_owned(),
                    name,
                    fields
                        .next()
                        .expect("line")
                        .parse::<usize>()
                        .expect("number"),
                ));
            }
        }
        let mut expected = BTreeSet::from([
            ("xtask/src/probe.rs".to_owned(), "rule2", 1),
            ("crates/mm-ui/src/probe.rs".to_owned(), "rule3", 1),
            ("crates/mm-ui/src/probe.rs".to_owned(), "rule5", 2),
            ("crates/mm-ui/src/probe.rs".to_owned(), "rule5", 3),
            ("crates/mm-ui/src/probe.rs".to_owned(), "rule7", 4),
            ("crates/mm-ui/src/probe.rs".to_owned(), "rule9", 5),
            ("crates/mm-core/src/probe.rs".to_owned(), "rule8", 1),
            ("crates/mm-core/src/probe.rs".to_owned(), "rule8", 2),
            (
                "crates/mm-ui-kit/src/components/probe.rs".to_owned(),
                "rule7",
                3,
            ),
            ("crates/mm-ui/src/cfg.rs".to_owned(), "rule2", 5),
            ("crates/mm-ui/src/cfg.rs".to_owned(), "rule3", 2),
            ("crates/mm-ui/src/cfg.rs".to_owned(), "rule5", 3),
            ("crates/mm-ui/src/cfg.rs".to_owned(), "rule7", 4),
        ]);
        for path in [
            "crates/mm-ui/src/tests.rs",
            "crates/mm-ui/tests/probe.rs",
            "crates/mm-ui/examples/probe.rs",
            "crates/mm-ui/build.rs",
            "crates/mm-ui-kit/src/components/probe.rs",
        ] {
            expected.insert((path.to_owned(), "rule2", 4));
            expected.insert((path.to_owned(), "rule3", 1));
        }
        assert_eq!(findings, expected);
    }
}
