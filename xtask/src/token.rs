use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, Group, LexError, TokenStream, TokenTree};

pub(crate) struct Source {
    pub tokens: TokenStream,
    pub text: String,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Cached exact cfg(test) item ranges")
    )]
    pub excluded_lines: Vec<RangeInclusive<usize>>,
    production: OnceCell<TokenStream>,
}

impl Source {
    pub(crate) fn parse(source: &str) -> Result<Self, LexError> {
        let tokens: TokenStream = source.parse()?;
        let mut ranges = Vec::new();
        test_ranges(tokens.clone(), &mut ranges);
        ranges.sort_by_key(|range| *range.start());
        let mut excluded_lines: Vec<RangeInclusive<usize>> = Vec::new();
        for range in ranges {
            if let Some(last) = excluded_lines.last_mut()
                && *range.start() <= last.end() + 1
            {
                *last = *last.start()..=(*last.end()).max(*range.end());
            } else {
                excluded_lines.push(range);
            }
        }
        Ok(Self {
            tokens,
            text: source.to_owned(),
            excluded_lines,
            production: OnceCell::new(),
        })
    }

    pub(crate) fn production_tokens(&self) -> TokenStream {
        self.production
            .get_or_init(|| production_tokens(self.tokens.clone()))
            .clone()
    }
}

pub(crate) struct Sources {
    pub root: PathBuf,
    // Keep load failures available to each rule, preserving its existing failure precedence.
    pub files: Result<BTreeMap<PathBuf, Source>, String>,
}

impl Sources {
    pub(crate) fn read(root: &Path, crate_dirs: &BTreeSet<PathBuf>) -> Self {
        Self {
            root: root.to_owned(),
            files: read_sources(root, crate_dirs),
        }
    }

    pub(crate) fn all(&self) -> Result<&BTreeMap<PathBuf, Source>, &str> {
        self.files.as_ref().map_err(String::as_str)
    }

    pub(crate) fn under(
        &self,
        directory: &str,
    ) -> Result<impl Iterator<Item = (&Path, &Source)>, &str> {
        let directory = self.root.join(directory);
        Ok(self
            .all()?
            .iter()
            .filter(move |(path, _)| path.starts_with(&directory))
            .map(|(path, source)| (path.as_path(), source)))
    }

    pub(crate) fn production(
        &self,
        directory: &str,
    ) -> Result<impl Iterator<Item = (&Path, &Source)>, &str> {
        Ok(self
            .under(directory)?
            .filter(|(path, _)| !is_test_only_file(path.strip_prefix(&self.root).unwrap_or(path))))
    }
}

fn read_sources(
    root: &Path,
    crate_dirs: &BTreeSet<PathBuf>,
) -> Result<BTreeMap<PathBuf, Source>, String> {
    let mut files = BTreeSet::new();
    for dir in crate_dirs {
        rust_files(dir, &mut files).map_err(|err| format!("{}:1: {err}", dir.display()))?;
    }
    files
        .into_iter()
        .map(|path| {
            let relative = path.strip_prefix(root).unwrap_or(&path).display();
            let text = fs::read_to_string(&path).map_err(|err| format!("{relative}:1: {err}"))?;
            let source = Source::parse(&text).map_err(|err| {
                format!(
                    "{relative}:{}: cannot tokenize Rust: {err}",
                    err.span().start().line
                )
            })?;
            Ok((path, source))
        })
        .collect()
}

fn rust_files(dir: &Path, files: &mut BTreeSet<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() && entry.file_name() != "target" && entry.file_name() != ".git" {
            rust_files(&path, files)?;
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            files.insert(path);
        }
    }
    Ok(())
}

pub(crate) fn ident(token: &TokenTree, name: &str) -> bool {
    matches!(token, TokenTree::Ident(id) if id == name)
}

pub(crate) fn punct(token: &TokenTree, ch: char) -> bool {
    matches!(token, TokenTree::Punct(p) if p.as_char() == ch)
}

pub(crate) fn is_test_only_file(path: &Path) -> bool {
    path.parent().is_some_and(|parent| {
        parent
            .iter()
            .any(|part| part == "tests" || part == "test_support")
    }) || path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            matches!(
                name,
                "tests.rs" | "parity_tests.rs" | "test_support.rs" | "ui_tree_audit.rs"
            ) || name.ends_with("_tests.rs")
        })
}

pub(crate) fn production_tokens(stream: TokenStream) -> TokenStream {
    let tokens: Vec<_> = stream.into_iter().collect();
    let mut production = TokenStream::new();
    let mut i = 0;
    while i < tokens.len() {
        let start = i;
        let mut test_only = false;
        while i + 1 < tokens.len()
            && punct(&tokens[i], '#')
            && matches!(&tokens[i + 1], TokenTree::Group(g) if g.delimiter() == Delimiter::Bracket)
        {
            test_only |= cfg_test(&tokens[i + 1]);
            i += 2;
        }
        if test_only {
            i += item_end(&tokens[i..]);
            continue;
        }
        production.extend(tokens[start..i].iter().cloned());
        if let Some(token) = tokens.get(i) {
            let token = match token {
                TokenTree::Group(group) => {
                    let mut filtered =
                        Group::new(group.delimiter(), production_tokens(group.stream()));
                    filtered.set_span(group.span());
                    TokenTree::Group(filtered)
                }
                token => token.clone(),
            };
            production.extend([token]);
        }
        i += 1;
    }
    production
}

pub(crate) fn cfg_test(attribute: &TokenTree) -> bool {
    let TokenTree::Group(attribute) = attribute else {
        return false;
    };
    if attribute.delimiter() != Delimiter::Bracket {
        return false;
    }
    let tokens: Vec<_> = attribute.stream().into_iter().collect();
    let [cfg, TokenTree::Group(condition)] = tokens.as_slice() else {
        return false;
    };
    let condition_tokens: Vec<_> = condition.stream().into_iter().collect();
    ident(cfg, "cfg")
        && condition.delimiter() == Delimiter::Parenthesis
        && matches!(condition_tokens.as_slice(), [test] if ident(test, "test"))
}

fn test_ranges(stream: TokenStream, ranges: &mut Vec<RangeInclusive<usize>>) {
    let tokens: Vec<_> = stream.into_iter().collect();
    let mut i = 0;
    while i < tokens.len() {
        let start = i;
        let mut test_only = false;
        while i + 1 < tokens.len()
            && punct(&tokens[i], '#')
            && matches!(&tokens[i + 1], TokenTree::Group(g) if g.delimiter() == Delimiter::Bracket)
        {
            test_only |= cfg_test(&tokens[i + 1]);
            i += 2;
        }
        if test_only && i < tokens.len() {
            i += item_end(&tokens[i..]);
            ranges.push(tokens[start].span().start().line..=tokens[i - 1].span().end().line);
            continue;
        }
        if i == tokens.len() {
            break;
        }
        if let TokenTree::Group(group) = &tokens[i] {
            test_ranges(group.stream(), ranges);
        }
        i += 1;
    }
}

pub(crate) fn item_end(tokens: &[TokenTree]) -> usize {
    // Groups keep nested bodies/initializers intact; only item-level delimiters terminate a range.
    let prefix = tokens.iter().take_while(|token| {
        !punct(token, '=')
            && !punct(token, ':')
            && !matches!(token, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace)
    });
    let braced = prefix.clone().any(|token| {
        [
            "fn",
            "mod",
            "struct",
            "enum",
            "union",
            "trait",
            "impl",
            "macro",
            "macro_rules",
            "extern",
            "if",
            "match",
            "for",
            "while",
            "loop",
            "unsafe",
        ]
        .iter()
        .any(|name| ident(token, name))
    }) || matches!(tokens.first(), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace);
    let semicolon = prefix.clone().any(|token| {
        ["use", "const", "static", "type", "let"]
            .iter()
            .any(|name| ident(token, name))
    });
    let mut angles = 0_usize;
    for (i, token) in tokens.iter().enumerate() {
        if punct(token, '<') {
            angles += 1;
        } else if punct(token, '>') {
            angles = angles.saturating_sub(1);
        }
        if punct(token, ';') || (angles == 0 && !braced && !semicolon && punct(token, ',')) {
            return i + 1;
        }
        let macro_body = !semicolon && i > 0 && punct(&tokens[i - 1], '!');
        if (braced || macro_body)
            && angles == 0
            && matches!(token, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace)
            && !tokens.get(i + 1).is_some_and(|next| ident(next, "else"))
        {
            return i + 1;
        }
    }
    tokens.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_distinguish_literals_comments_and_lifetimes() {
        let source = Source::parse(
            "/* unsafe /* nested */ */\n\
             /// unsafe in documentation\n\
             fn f<'a>(s: &'a str) {\n\
                 let s = r###\"unsafe { \\\" } #[cfg(test)]\"###;\n\
                 let c = '\\''; let b = b'!'; let s = c\"unsafe\";\n\
             }\n",
        )
        .expect("valid Rust tokens");
        fn unsafe_lines(stream: TokenStream) -> Vec<usize> {
            stream
                .into_iter()
                .flat_map(|token| match token {
                    TokenTree::Group(group) => unsafe_lines(group.stream()),
                    TokenTree::Ident(id) if id == "unsafe" => vec![id.span().start().line],
                    _ => Vec::new(),
                })
                .collect()
        }
        assert!(unsafe_lines(source.tokens).is_empty());
        assert!(source.excluded_lines.is_empty());
    }

    #[test]
    fn test_items_include_attributes_and_stop_before_production_items() {
        let source = Source::parse(
            "fn production() {}\n\
             #[allow(dead_code)]\n\
             #[cfg(test)]\n\
             #[path = \"fixture.rs\"]\n\
             mod tests;\n\
             fn still_production() {}\n\
             #[cfg(test)]\n\
             mod inline {\n\
                 #[cfg(test)] fn nested() {}\n\
             }\n\
             fn last() {}\n",
        )
        .expect("valid Rust tokens");
        assert_eq!(source.excluded_lines, [2..=5, 7..=10]);
    }

    #[test]
    fn test_fields_initializers_generics_and_nested_blocks() {
        let source = Source::parse(
            "struct Foo {\n\
                 #[cfg(test)]\n\
                 field: Result<A, B>,\n\
                 production: u8,\n\
             }\n\
             #[cfg(test)] const VALUE: usize = { 1 };\n\
             fn production() {}\n\
             #[cfg(test)] fn generic<const N: usize = { 2 }>()\n\
             where A: B, C: D { }\n\
             fn more_production() {}\n\
             fn with_block() {\n\
                 #[cfg(test)] { nested(); }\n\
                 production();\n\
             }\n",
        )
        .expect("valid Rust tokens");
        assert_eq!(source.excluded_lines, [2..=3, 6..=6, 8..=9, 12..=12]);
    }

    #[test]
    fn braced_macro_items_do_not_hide_following_production_code() {
        let source = Source::parse(
            "#[cfg(test)] crate::fixture! { fn test() {} }\n\
             fn production() {}\n\
             fn block() {\n\
                 #[cfg(test)] unsafe { operation(); }\n\
                 production();\n\
             }\n",
        )
        .expect("valid Rust tokens");
        assert_eq!(source.excluded_lines, [1..=1, 4..=4]);
    }

    #[test]
    fn other_cfgs_and_lookalikes_are_not_test_exclusions() {
        let source = Source::parse(
            "#[cfg(not(test))] fn production() {}\n\
             #[cfg(feature = \"test\")] fn feature() {}\n\
             // #[cfg(test)] fn comment() {}\n\
             const TEXT: &str = \"#[cfg(test)] fn literal() {}\";\n",
        )
        .expect("valid Rust tokens");
        assert!(source.excluded_lines.is_empty());
    }

    #[test]
    fn malformed_source_reports_its_line() {
        let err = Source::parse("fn fine() {}\n}\n")
            .err()
            .expect("unmatched brace");
        assert_eq!(err.span().start().line, 2);
    }

    #[test]
    fn production_tokens_preserve_same_line_neighbors_and_spans() {
        let source = Source::parse(
            "#[allow(dead_code)] #[cfg(test)] fn fixture() {} fn live() {}\n\
             mod nested { #[cfg(test)] const TEST: u8 = { 1 }; pub const LIVE: u8 = 2; }\n",
        )
        .expect("valid Rust tokens");
        let tokens = production_tokens(source.tokens);
        assert_eq!(
            tokens.to_string(),
            "fn live () { } mod nested { pub const LIVE : u8 = 2 ; }"
        );
        let lines: Vec<_> = tokens
            .into_iter()
            .map(|token| token.span().start().line)
            .collect();
        assert_eq!(lines, [1, 1, 1, 1, 2, 2, 2]);
    }

    #[test]
    fn production_token_cache_preserves_filtering_and_original_source() {
        for text in [
            "fn live() {}",
            "#[cfg(test)] fn fixture() {} fn live() {}",
            "#[cfg(test)]",
        ] {
            let source = Source::parse(text).expect("valid Rust tokens");
            let original = source.tokens.to_string();
            assert!(source.production.get().is_none());
            let expected = production_tokens(source.tokens.clone()).to_string();
            assert_eq!(source.production_tokens().to_string(), expected);
            let cached = source.production.get().expect("cached production tokens");
            assert_eq!(source.production_tokens().to_string(), expected);
            assert!(std::ptr::eq(
                cached,
                source.production.get().expect("same cached tokens")
            ));
            assert_eq!(source.tokens.to_string(), original);
            assert_eq!(source.text, text);
        }
    }
}
