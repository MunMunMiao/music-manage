use std::path::Path;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use crate::token::{Sources, ident, punct};
use crate::{Metadata, Report};

fn has_forbid(stream: TokenStream) -> bool {
    // `forbid(unsafe_code)` cannot be overridden by inner allow/expect (E0453);
    // rustc enforces the body, so checking its declaration and the FFI surface is cheap.
    let tokens: Vec<_> = stream.into_iter().collect();
    tokens.windows(3).any(|tokens| {
        let [hash, bang, TokenTree::Group(attribute)] = tokens else {
            return false;
        };
        if !punct(hash, '#') || !punct(bang, '!') || attribute.delimiter() != Delimiter::Bracket {
            return false;
        }
        let attribute: Vec<_> = attribute.stream().into_iter().collect();
        let [forbid, TokenTree::Group(lint)] = attribute.as_slice() else {
            return false;
        };
        let lint_tokens: Vec<_> = lint.stream().into_iter().collect();
        ident(forbid, "forbid")
            && lint.delimiter() == Delimiter::Parenthesis
            && matches!(lint_tokens.as_slice(), [name] if ident(name, "unsafe_code"))
    })
}

fn public_unsafe_fn(tokens: &[TokenTree]) -> bool {
    let mut tokens = tokens.iter().peekable();
    if matches!(tokens.peek(), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis)
    {
        tokens.next();
    }
    let mut saw_unsafe = false;
    while let Some(token) = tokens.next() {
        if ident(token, "fn") {
            return saw_unsafe;
        }
        if ident(token, "unsafe") {
            saw_unsafe = true;
        } else if ident(token, "extern") {
            if matches!(tokens.peek(), Some(TokenTree::Literal(_))) {
                tokens.next();
            }
        } else if !["const", "async", "default"]
            .iter()
            .any(|name| ident(token, name))
        {
            return false;
        }
    }
    false
}

fn check_tokens(root: &Path, path: &Path, stream: TokenStream, ffi: bool, report: &mut Report) {
    let tokens: Vec<_> = stream.into_iter().collect();
    for (i, token) in tokens.iter().enumerate() {
        if !ffi && ident(token, "unsafe") {
            report.error(
                root,
                path,
                token.span().start().line,
                "`unsafe` keyword is forbidden outside `crates/rv-taglib`",
            );
        }
        if ffi && ident(token, "pub") && public_unsafe_fn(&tokens[i + 1..]) {
            report.error(root, path, token.span().start().line,
                "FFI wrapper crate `rv-taglib` must expose only safe public Rust functions (`pub unsafe fn` is forbidden)");
        }
        if let TokenTree::Group(group) = token {
            check_tokens(root, path, group.stream(), ffi, report);
        }
    }
}

pub(crate) fn check(sources: &Sources, metadata: &Metadata, report: &mut Report) {
    let root = &sources.root;
    let files = match sources.all() {
        Ok(files) => files,
        Err(err) => {
            report.errors.push(err.to_owned());
            return;
        }
    };
    let ffi = root.join("crates/rv-taglib");
    for dir in &metadata.crate_dirs {
        if *dir == ffi {
            continue;
        }
        let mut entrypoints = 0;
        for name in ["src/lib.rs", "src/main.rs"] {
            let path = dir.join(name);
            if let Some(source) = files.get(&path) {
                entrypoints += 1;
                if !has_forbid(source.tokens.clone()) {
                    report.error(
                        root,
                        &path,
                        1,
                        "missing crate-level `#![forbid(unsafe_code)]`",
                    );
                }
            }
        }
        if entrypoints == 0 {
            report.error(
                root,
                &dir.join("Cargo.toml"),
                1,
                "expected src/lib.rs or src/main.rs",
            );
        }
    }
    for (path, source) in files {
        check_tokens(
            root,
            path,
            source.tokens.clone(),
            path.starts_with(&ffi),
            report,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::Source;

    fn violations(text: &str, ffi: bool) -> Report {
        let source = Source::parse(text).expect("valid Rust tokens");
        let mut report = Report::default();
        let root = Path::new("repo");
        let path = root.join("src/lib.rs");
        if !ffi && !has_forbid(source.tokens.clone()) {
            report.error(
                root,
                &path,
                1,
                "missing crate-level `#![forbid(unsafe_code)]`",
            );
        }
        check_tokens(root, &path, source.tokens, ffi, &mut report);
        report
    }

    #[test]
    fn original_mutation_cases() {
        let report = violations(
            "// #![forbid(unsafe_code)]\npub fn bad() { unsafe { core::hint::unreachable_unchecked() } }\n",
            false,
        );
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("missing crate-level `#![forbid(unsafe_code)]`"))
        );
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("src/lib.rs:2: `unsafe` keyword is forbidden"))
        );
        assert!(
            violations("pub unsafe fn leaked() {}\n", true)
                .errors
                .iter()
                .any(|error| error.contains("pub unsafe fn"))
        );
    }

    #[test]
    fn forbid_must_be_an_inner_attribute_at_crate_level() {
        assert!(
            violations("#! [ forbid ( unsafe_code ) ]\nfn f() {}", false)
                .errors
                .is_empty()
        );
        for text in [
            "#[forbid(unsafe_code)] fn f() {}",
            "mod inner { #![forbid(unsafe_code)] }",
            "const TEXT: &str = r#\"#![forbid(unsafe_code)]\"#;",
        ] {
            assert!(
                violations(text, false)
                    .errors
                    .iter()
                    .any(|error| error.contains("missing crate-level"))
            );
        }
    }

    #[test]
    fn comments_literals_and_lifetimes_do_not_trigger_unsafe() {
        let text = "#![forbid(unsafe_code)]\n\
                    /* unsafe /* nested */ */\n\
                    /// unsafe\n\
                    fn f<'a>(s: &'a str) { let s = r#\"unsafe\"#; let c = 'u'; }";
        assert!(violations(text, false).errors.is_empty());
    }

    #[test]
    fn every_unsafe_ident_is_checked_including_test_items() {
        let text = "#![forbid(unsafe_code)]\n\
                    #[cfg(test)] mod tests { unsafe fn f() {} }\n\
                    unsafe impl Send for Foo {}\n\
                    unsafe trait Foo {}\n\
                    unsafe extern \"C\" { fn f(); }";
        let errors = violations(text, false).errors;
        assert_eq!(errors.len(), 4);
        for line in 2..=5 {
            assert!(
                errors
                    .iter()
                    .any(|error| error.starts_with(&format!("src/lib.rs:{line}:")))
            );
        }
    }

    #[test]
    fn ffi_public_functions_with_qualifiers_are_checked() {
        for signature in [
            "pub unsafe fn f() {}",
            "pub(crate) unsafe fn f() {}",
            "pub(in crate::ffi) const unsafe fn f() {}",
            "pub async unsafe fn f() {}",
            "pub unsafe extern \"C\" fn f() {}",
        ] {
            assert_eq!(violations(signature, true).errors.len(), 1, "{signature}");
        }
        assert!(
            violations("pub fn safe() { unsafe fn private() {} }", true)
                .errors
                .is_empty()
        );
        assert!(
            violations("unsafe extern \"C\" { fn private(); }", true)
                .errors
                .is_empty()
        );
        assert!(
            violations("pub struct Safe; unsafe fn private() {}", true)
                .errors
                .is_empty()
        );
    }
}
