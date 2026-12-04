//! Rule 9: every size, spacing, type size and colour in production UI code comes from
//! the design-token source (`mm_core` tokens projected by `mm_ui_kit::theme`).
//!
//! * `text_size(px(<literal>))` / `text_size(rems(<literal>))` is always rejected: use
//!   `mm_ui_kit::theme::metrics::FONT_SIZE_*`.
//! * Any other `px(<literal>)` / `rems(<literal>)` is rejected unless the literal is `0` or
//!   a `±1` hairline, or it initialises a named `const` / `static` item (a token definition in
//!   `mm_ui_kit::theme::metrics`, or a component-specific layout dimension declared next to its
//!   component).
//! * Raw colour constructors (`rgb(`, `rgba(`, `hsla(`, `hsl(`, `white()`, `black()`) are
//!   rejected everywhere except
//!   `crates/mm-ui-kit/src/theme.rs`, which projects `mm_core::ThemeTokens` onto GPUI.
//!   `transparent_black()` stays allowed: it is the absence of a colour, not a colour.
//!
//! Anything left on purpose is listed in [`TOKEN_EXCEPTION_CAPS`] under a zero-growth cap.

use std::collections::BTreeMap;
use std::path::Path;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use super::ui_roots::{THEME_FILE, production_files, ui_source_roots};
use crate::Report;
use crate::token::{Source, Sources, ident, punct};

const COLOR_FUNCTIONS: &[&str] = &["rgb", "rgba", "hsla", "hsl", "white", "black"];
const SIZE_FUNCTIONS: &[&str] = &["px", "rems"];

/// Verified zero-growth caps; never raise counts or omit the domain rationale.
///
/// Empty on purpose: every former literal now resolves to a token or a named component
/// constant. A future entry must read `[DOMAIN_EXCEPTION] <why no token can express it>`.
const TOKEN_EXCEPTION_CAPS: &[(&str, usize, &str)] = &[];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    TypeSize,
    Size,
    Color,
}

impl Kind {
    fn guidance(self) -> &'static str {
        match self {
            Self::TypeSize => {
                "raw type size; use `mm_ui_kit::theme::metrics::FONT_SIZE_*` (type scale in `mm_core::tokens`)"
            }
            Self::Size => {
                "raw size/spacing literal; use `mm_ui_kit::theme::metrics::{SPACE_*, CONTROL_H_*, ICON_SIZE_*, RADIUS_*}` or a named component `const` (only `px(0.)` and 1 px hairlines may stay literal)"
            }
            Self::Color => {
                "raw colour; add a semantic colour to `mm_core::ThemeTokens` and read it from `MonoTheme` (only `mm_ui_kit::theme` may build colours from channels)"
            }
        }
    }
}

#[derive(Default, Debug)]
struct Sites {
    violations: Vec<(usize, Kind, String)>,
    hairlines: usize,
    definitions: usize,
}

#[derive(Clone, Copy)]
struct Context {
    /// Inside a `const` / `static` item initializer: a named token definition.
    in_const: bool,
    /// Inside the arguments of `.text_size(...)`.
    type_size: bool,
    /// The token projection may build colours from channels.
    color_allowed: bool,
}

fn paren(token: Option<&TokenTree>) -> Option<&proc_macro2::Group> {
    match token {
        Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis => Some(group),
        _ => None,
    }
}

/// A token run that is exactly a (possibly negated) numeric literal.
fn numeric_literal(tokens: &[TokenTree]) -> Option<(f64, String)> {
    let (negative, literal) = match tokens {
        [TokenTree::Literal(literal)] => (false, literal),
        [minus, TokenTree::Literal(literal)] if punct(minus, '-') => (true, literal),
        _ => return None,
    };
    let text = literal.to_string();
    let digits = text
        .replace('_', "")
        .trim_end_matches("f32")
        .trim_end_matches("f64")
        .to_owned();
    let value: f64 = digits.parse().ok()?;
    Some((
        if negative { -value } else { value },
        format!("{}{text}", if negative { "-" } else { "" }),
    ))
}

/// Literal values a size call resolves to: its sole argument, or every branch value of a
/// conditional such as `px(if compact { 44. } else { 80. })`. Arithmetic on non-literal
/// operands (`px(width - 56.)`) is a computed size and is not reported.
fn size_literals(args: &proc_macro2::Group, found: &mut Vec<(f64, String)>) {
    let tokens: Vec<_> = args.stream().into_iter().collect();
    if let Some(literal) = numeric_literal(&tokens) {
        found.push(literal);
        return;
    }
    fn branches(tokens: &[TokenTree], found: &mut Vec<(f64, String)>) {
        for token in tokens {
            if let TokenTree::Group(group) = token {
                let inner: Vec<_> = group.stream().into_iter().collect();
                match (group.delimiter(), numeric_literal(&inner)) {
                    (Delimiter::Brace, Some(literal)) => found.push(literal),
                    (Delimiter::Brace, None) => branches(&inner, found),
                    _ => {}
                }
            }
        }
    }
    if tokens.first().is_some_and(|token| ident(token, "if")) {
        branches(&tokens, found);
    }
}

/// Length of a `const NAME ... = <init>;` / `static NAME ... = <init>;` item starting at `i`,
/// counted up to (and including) its `;`, or `None` when `i` is not such an item.
fn const_item_len(tokens: &[TokenTree], i: usize) -> Option<usize> {
    if !(ident(&tokens[i], "const") || ident(&tokens[i], "static")) {
        return None;
    }
    // `*const T` pointer types and `<const N: usize>` generics are not items.
    if i > 0 && (punct(&tokens[i - 1], '*') || punct(&tokens[i - 1], '<')) {
        return None;
    }
    let mut j = i + 1;
    if tokens.get(j).is_some_and(|token| ident(token, "mut")) {
        j += 1;
    }
    match tokens.get(j) {
        Some(TokenTree::Ident(name))
            if !["fn", "unsafe", "extern", "async", "move"]
                .iter()
                .any(|keyword| name == keyword) => {}
        _ => return None,
    }
    let end = tokens[j..].iter().position(|token| punct(token, ';'))?;
    let eq = tokens[j..j + end]
        .iter()
        .position(|token| punct(token, '='))?;
    (eq > 0).then_some(j + end - i + 1)
}

fn scan_stream(stream: TokenStream, context: Context, sites: &mut Sites) {
    let tokens: Vec<_> = stream.into_iter().collect();
    let mut const_until = 0;
    for (i, token) in tokens.iter().enumerate() {
        if i >= const_until
            && let Some(len) = const_item_len(&tokens, i)
        {
            const_until = i + len;
        }
        let context = Context {
            in_const: context.in_const || i < const_until,
            ..context
        };
        let TokenTree::Ident(name) = token else {
            if let TokenTree::Group(group) = token {
                let text_size_args = group.delimiter() == Delimiter::Parenthesis
                    && i >= 2
                    && punct(&tokens[i - 2], '.')
                    && ident(&tokens[i - 1], "text_size");
                let context = Context {
                    type_size: context.type_size || text_size_args,
                    ..context
                };
                scan_stream(group.stream(), context, sites);
            }
            continue;
        };
        let method = i > 0 && punct(&tokens[i - 1], '.');
        let Some(args) = paren(tokens.get(i + 1)) else {
            continue;
        };
        if method {
            continue;
        }
        let line = name.span().start().line;
        if COLOR_FUNCTIONS.iter().any(|function| name == function) {
            if !context.color_allowed {
                sites
                    .violations
                    .push((line, Kind::Color, format!("{name}(…)")));
            }
            continue;
        }
        if !SIZE_FUNCTIONS.iter().any(|function| name == function) {
            continue;
        }
        let mut literals = Vec::new();
        size_literals(args, &mut literals);
        for (value, text) in literals {
            if context.in_const {
                sites.definitions += 1;
            } else if context.type_size {
                sites
                    .violations
                    .push((line, Kind::TypeSize, format!("text_size({name}({text}))")));
            } else if value == 0.0 || (name == "px" && value.abs() == 1.0) {
                sites.hairlines += 1;
            } else {
                sites
                    .violations
                    .push((line, Kind::Size, format!("{name}({text})")));
            }
        }
    }
}

fn scan(source: &Source, color_allowed: bool) -> Sites {
    let mut sites = Sites::default();
    let context = Context {
        in_const: false,
        type_size: false,
        color_allowed,
    };
    scan_stream(source.production_tokens(), context, &mut sites);
    sites.violations.sort_by_key(|(line, _, _)| *line);
    sites
}

fn check_with_caps(sources: &Sources, caps: &[(&str, usize, &str)], report: &mut Report) {
    let root = &sources.root;
    let ui_roots = ui_source_roots(sources);
    let Some(files) = production_files(sources, &ui_roots, "missing directory", report) else {
        return;
    };
    let mut scanned = 0;
    let mut totals = [0; 2];
    let mut counts = BTreeMap::new();
    for (path, source) in files {
        scanned += 1;
        let rel = path.strip_prefix(root).unwrap_or(path);
        let sites = scan(source, rel == Path::new(THEME_FILE));
        totals[0] += sites.definitions;
        totals[1] += sites.hairlines;
        counts.insert(rel.to_owned(), sites.violations.len());
        if sites.violations.is_empty() {
            continue;
        }
        if let Some(&(_, cap, rationale)) = caps.iter().find(|(name, _, _)| rel == Path::new(name))
        {
            let count = sites.violations.len();
            if count > cap {
                let listed = sites
                    .violations
                    .iter()
                    .map(|(line, _, text)| format!("{text}@{line}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                report.error(
                    root,
                    path,
                    sites.violations[count - 1].0,
                    format!(
                        "raw design-token literal count {count} exceeds strict cap {cap} ({listed}; {rationale})"
                    ),
                );
            }
            continue;
        }
        for (line, kind, text) in &sites.violations {
            report.error(root, path, *line, format!("`{text}`: {}", kind.guidance()));
        }
    }
    let mut tracked = 0;
    for &(name, cap, _) in caps {
        let Some(&actual) = counts.get(Path::new(name)) else {
            continue;
        };
        if actual < cap {
            report.warnings.push(format!(
                "{name}: raw design-token literal count dropped to {actual} (cap={cap}); lower or remove from TOKEN_EXCEPTION_CAPS"
            ));
        } else if actual == cap {
            tracked += actual;
        }
    }
    let violations = report
        .errors
        .iter()
        .filter_map(|error| error.split_once(':'))
        .filter(|(path, _)| ui_roots.iter().any(|dir| Path::new(path).starts_with(dir)))
        .count();
    report.warnings.push(format!(
        "design tokens: {scanned} production UI file(s), {violations} raw literal violation(s), {} named size const definition(s), {} zero/hairline px site(s), {tracked} [DOMAIN_EXCEPTION] site(s) under zero-growth caps",
        totals[0], totals[1]
    ));
}

pub(crate) fn check(sources: &Sources, report: &mut Report) {
    check_with_caps(sources, TOKEN_EXCEPTION_CAPS, report);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::Fixture;

    fn report_with(fixtures: &[(&str, &str)], caps: &[(&str, usize, &str)]) -> Report {
        let (_fixture, sources) = Fixture::ui_sources(fixtures);
        let mut report = Report::default();
        check_with_caps(&sources, caps, &mut report);
        report
    }

    fn report_for(fixtures: &[(&str, &str)]) -> Report {
        report_with(fixtures, TOKEN_EXCEPTION_CAPS)
    }

    fn sites(text: &str) -> Sites {
        scan(&Source::parse(text).expect("valid Rust tokens"), false)
    }

    #[test]
    fn raw_pixel_literal_in_plugin_source_is_rejected() {
        let report = report_for(&[
            (
                "crates/plugins/demo/src/view.rs",
                "fn view() { div().px(px(12.)); }",
            ),
            (
                "crates/mm-ui-kit/src/theme.rs",
                "fn theme() { rgb(0x121216); }",
            ),
        ]);
        assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
        assert!(report.errors[0].starts_with("crates/plugins/demo/src/view.rs:1: `px(12.)`"));
        assert!(report.warnings[0].contains("2 production UI file(s), 1 raw literal violation(s)"));
    }

    const BAD: &str = r#"fn bad(theme: MonoTheme) {
    div().text_size(px(12.));
    div().text_size(gpui_kit::px(12.5)).line_height(px(18.));
    div().px(px(12.)).gap(px(6.)).h(px(28.)).w(gpui_kit::px(320.));
    div().top(px(-4.)).text_size(rems(0.875));
    div().bg(gpui_kit::rgb(0x121216)).border_color(rgba(0x00000080));
    div().bg(hsla(0., 0., 0., 0.55));
    div().size(px(12_f32)).line_height(rems(1.25));
    div().w(px(if compact { 44. } else { 80. })).text_size(px(if icon { 13.5 } else { 13. }));
    div().text_color(gpui_kit::component::white()).bg(black().opacity(0.4));
    TextStyleRefinement { font_size: Some(px(11.).into()), ..Default::default() };
}
"#;

    const CLEAN: &str = r#"use mm_ui_kit::theme::metrics;
// px(13.) text_size(px(12.)) rgb(0xffffff) in a comment
/// `hsla(0., 0., 0., 0.)` in docs
pub const DIALOG_WIDTH: Pixels = px(520.);
pub(crate) static POPOVER_MAX: Pixels = gpui_kit::px(360.);
const WINDOW: Size<Pixels> = size(px(1280.), px(820.));
impl Card { const GAP: Pixels = px(18.); }
fn ok(theme: MonoTheme, height: f32) {
    let _ = "px(13.) rgb(0x000000)";
    div()
        .text_size(metrics::FONT_SIZE_SM)
        .px(metrics::SPACE_12)
        .h(px(height))
        .w(px(theme.radius_sm))
        .min_w(px(0.))
        .border_b(px(1.))
        .mt(px(-1.))
        .bg(theme.bg_elev.opacity(0.5))
        .border_color(gpui_kit::transparent_black())
        .max_w(px(width - 56.))
        .w(px(if compact { 0. } else { 1. }))
        .flex_basis(px(0.0));
    color.rgb().to_hsla().white();
}
#[cfg(test)]
mod tests {
    fn fixture() { div().text_size(px(12.)).bg(gpui_kit::rgb(0x121216)); }
}
"#;

    #[test]
    fn raw_type_sizes_sizes_and_colours_report_exact_lines() {
        let report = report_for(&[("crates/mm-ui/src/pane.rs", BAD)]);
        let expected = [
            (2, "text_size(px(12.))", "FONT_SIZE_"),
            (3, "text_size(px(12.5))", "FONT_SIZE_"),
            (3, "px(18.)", "SPACE_"),
            (4, "px(12.)", "SPACE_"),
            (4, "px(6.)", "SPACE_"),
            (4, "px(28.)", "SPACE_"),
            (4, "px(320.)", "SPACE_"),
            (5, "px(-4.)", "SPACE_"),
            (5, "text_size(rems(0.875))", "FONT_SIZE_"),
            (6, "rgb(…)", "ThemeTokens"),
            (6, "rgba(…)", "ThemeTokens"),
            (7, "hsla(…)", "ThemeTokens"),
            (8, "px(12_f32)", "SPACE_"),
            (8, "rems(1.25)", "SPACE_"),
            (9, "px(44.)", "SPACE_"),
            (9, "px(80.)", "SPACE_"),
            (9, "text_size(px(13.5))", "FONT_SIZE_"),
            (9, "text_size(px(13.))", "FONT_SIZE_"),
            (10, "white(…)", "ThemeTokens"),
            (10, "black(…)", "ThemeTokens"),
            (11, "px(11.)", "SPACE_"),
        ];
        assert_eq!(report.errors.len(), expected.len(), "{:#?}", report.errors);
        for (line, text, guidance) in expected {
            assert!(
                report.errors.iter().any(|error| error
                    .starts_with(&format!("crates/mm-ui/src/pane.rs:{line}: `{text}`"))
                    && error.contains(guidance)),
                "{line} {text}: {:#?}",
                report.errors
            );
        }
        assert!(
            report.warnings[0].contains("21 raw literal violation(s)"),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn tokens_named_consts_hairlines_comments_and_tests_are_clean() {
        let report = report_for(&[("crates/mm-ui/src/pane.rs", CLEAN)]);
        assert!(report.errors.is_empty(), "{:#?}", report.errors);
        assert_eq!(
            report.warnings,
            [
                "design tokens: 1 production UI file(s), 0 raw literal violation(s), 5 named size const definition(s), 6 zero/hairline px site(s), 0 [DOMAIN_EXCEPTION] site(s) under zero-growth caps"
            ]
        );
        let found = sites(CLEAN);
        assert_eq!((found.definitions, found.hairlines), (5, 6));
    }

    #[test]
    fn theme_projection_may_build_colours_but_not_raw_sizes() {
        let theme = "pub fn rgba_to_hsla() -> Hsla { hsla(0., 0., 0.5, 1.) }\n\
                     fn overlay() { gpui_kit::rgb(0x000000); }\n\
                     fn font(theme: &mut Theme) { theme.font_size = px(13.); }\n";
        let report = report_for(&[("crates/mm-ui-kit/src/theme.rs", theme)]);
        assert_eq!(report.errors.len(), 1, "{:#?}", report.errors);
        assert!(report.errors[0].starts_with("crates/mm-ui-kit/src/theme.rs:3: `px(13.)`"));
        // Components are Layer-2 consumers of tokens, not a token source.
        let report = report_for(&[("crates/mm-ui-kit/src/components/modal_dialog.rs", theme)]);
        assert_eq!(report.errors.len(), 3, "{:#?}", report.errors);
    }

    #[test]
    fn test_only_files_and_cfg_test_items_are_out_of_scope() {
        for path in [
            "crates/mm-ui/src/tests.rs",
            "crates/mm-ui/src/theme_tests.rs",
            "crates/mm-ui/src/tests/fixture.rs",
            "crates/mm-ui/src/test_support.rs",
            "crates/mm-ui/src/ui_tree_audit.rs",
            "crates/mm-ui/tests/rendering.rs",
            "crates/mm-ui/examples/playground.rs",
        ] {
            assert!(
                report_for(&[(path, BAD)]).errors.is_empty(),
                "{path} should be out of scope"
            );
        }
        let mixed = format!("#[cfg(test)]\n{BAD}fn live() {{ div().w(px(7.)); }}\n");
        let report = report_for(&[("crates/mm-ui/src/pane.rs", &mixed)]);
        assert_eq!(report.errors.len(), 1, "{:#?}", report.errors);
        assert!(report.errors[0].starts_with("crates/mm-ui/src/pane.rs:14: `px(7.)`"));
    }

    #[test]
    fn const_detection_does_not_whitelist_lets_pointers_generics_or_const_fns() {
        for code in [
            "const fn width() -> Pixels { px(12.) }",
            "fn f() { let width: *const Pixels = px(12.); }",
            "fn f<const N: usize>() { div().w(px(12.)); }",
            "const WIDTH: Pixels = metrics::SPACE_8; fn f() { div().w(px(12.)); }",
            "fn f() { const { 1 }; div().w(px(12.)); }",
        ] {
            assert_eq!(sites(code).violations.len(), 1, "{code}");
        }
        for code in [
            "const WIDTH: Pixels = px(12.);",
            "pub(crate) const WIDTH: Pixels = px(12.);",
            "static mut WIDTH: Pixels = px(12.);",
            "fn f() { const LOCAL: Pixels = px(12.); div().w(LOCAL); }",
            "const POINT: Point<Pixels> = point(px(12.), px(-8.));",
        ] {
            let found = sites(code);
            assert!(found.violations.is_empty(), "{code}: {found:?}");
            assert!(found.definitions >= 1, "{code}");
        }
    }

    #[test]
    fn literal_forms_and_non_literal_arguments() {
        for (code, violations, hairlines) in [
            ("px(0.)", 0, 1),
            ("px(0)", 0, 1),
            ("px(0.0f32)", 0, 1),
            ("px(1.)", 0, 1),
            ("px(-1.)", 0, 1),
            ("rems(0.)", 0, 1),
            ("rems(1.)", 1, 0),
            ("px(0.5)", 1, 0),
            ("px(1.5)", 1, 0),
            ("px(2.)", 1, 0),
            ("px(1_000.)", 1, 0),
            ("px(value)", 0, 0),
            ("px(value * 2.)", 0, 0),
            ("px(2. * value)", 0, 0),
            ("px(-value)", 0, 0),
            ("div().text_size(px(size))", 0, 0),
            ("div().text_size(px(1.))", 1, 0),
            ("div().px(SPACE)", 0, 0),
            ("node.px(12.)", 0, 0),
            ("px(if a { 4. } else if b { 6. } else { 0. })", 2, 1),
            ("px(match a { _ => 4. })", 0, 0),
            ("px({ 4. })", 0, 0),
            ("div().text_size(px(if a { size } else { 12. }))", 1, 0),
        ] {
            let found = sites(code);
            assert_eq!(
                (found.violations.len(), found.hairlines),
                (violations, hairlines),
                "{code}: {found:?}"
            );
        }
    }

    #[test]
    fn exception_caps_hold_at_baseline_fail_on_growth_and_warn_when_reduced() {
        let caps: &[(&str, usize, &str)] = &[(
            "crates/mm-ui/src/viewer.rs",
            2,
            "[DOMAIN_EXCEPTION] synthetic fixture",
        )];
        let two = "fn f() { div().w(px(7.)).h(px(9.)); }";
        let baseline = report_with(&[("crates/mm-ui/src/viewer.rs", two)], caps);
        assert!(baseline.errors.is_empty(), "{:#?}", baseline.errors);
        assert!(
            baseline.warnings[0].contains("2 [DOMAIN_EXCEPTION] site(s)"),
            "{:?}",
            baseline.warnings
        );
        let grown = report_with(
            &[(
                "crates/mm-ui/src/viewer.rs",
                "fn f() { div().w(px(7.)).h(px(9.));\n div().gap(px(3.)); }",
            )],
            caps,
        );
        assert_eq!(grown.errors.len(), 1, "{:#?}", grown.errors);
        assert!(
            grown.errors[0].starts_with("crates/mm-ui/src/viewer.rs:2: raw design-token literal count 3 exceeds strict cap 2")
                && grown.errors[0].contains("[DOMAIN_EXCEPTION]"),
            "{:?}",
            grown.errors
        );
        let reduced = report_with(
            &[("crates/mm-ui/src/viewer.rs", "fn f() { div().w(px(7.)); }")],
            caps,
        );
        assert!(reduced.errors.is_empty());
        assert!(reduced.warnings[0].contains("count dropped to 1 (cap=2)"));
        // The live table only ever holds documented, non-empty caps.
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root");
        let ui_roots = ui_source_roots(&Sources::read(root, &Default::default()));
        for &(path, cap, rationale) in TOKEN_EXCEPTION_CAPS {
            assert!(
                ui_roots.iter().any(|dir| Path::new(path).starts_with(dir)) && cap > 0,
                "{path}"
            );
            assert!(rationale.starts_with("[DOMAIN_EXCEPTION]"), "{path}");
        }
    }

    #[test]
    fn missing_ui_directory_and_tokenization_errors_fail_closed() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let sources = Sources::read(root, &Default::default());
        let mut report = Report::default();
        check(&sources, &mut report);
        assert_eq!(report.errors, ["crates/mm-ui/src:1: missing directory"]);
        let root = root.parent().expect("workspace root");
        let sources = Sources {
            root: root.to_owned(),
            files: Err("crates/mm-ui-kit/src/probe.rs:2: cannot tokenize Rust".to_owned()),
        };
        let mut report = Report::default();
        check(&sources, &mut report);
        assert_eq!(
            report.errors,
            ["crates/mm-ui-kit/src/probe.rs:2: cannot tokenize Rust"]
        );
    }
}
