use std::collections::BTreeMap;
use std::path::Path;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use super::ui_roots::{KIT_COMPONENTS_DIR, THEME_FILE, production_files, ui_source_roots};
use crate::Report;
use crate::token::{Source, Sources, ident, punct};

const BANS: &[(&str, &str)] = &[
    (
        "deferred(",
        "use `mm_ui_kit::components::{ModalDialog, AnchoredPopover, ContextPopup}` or `gpui_kit::component::popover::Popover` instead of raw `deferred(...)`",
    ),
    (
        "anchored(",
        "use `mm_ui_kit::components::{AnchoredPopover, ContextPopup}` instead of raw `anchored(...)`",
    ),
    (
        "MODAL_SCRIM",
        "use `mm_ui_kit::components::{ModalDialog, ConfirmDialog}` instead of raw `MODAL_SCRIM` overlays",
    ),
    (
        "bounded_popover",
        "use `mm_ui_kit::components::AnchoredPopover` instead of legacy `bounded_popover`",
    ),
    (
        "checkbox_button",
        "use `gpui_kit::component::checkbox::Checkbox` instead of legacy `checkbox_button`",
    ),
    (
        "status_tag",
        "use `mm_ui_kit::components::StatusBadge` instead of legacy `status_tag`",
    ),
    (
        "chat_button",
        "use `mm_ui_kit::components::MonoButton` instead of legacy `chat_button`",
    ),
    (
        "confirm_danger_action(",
        "use `mm_ui_kit::components::InlineConfirm` instead of a hand-rolled inline confirmation",
    ),
    (
        "modal_scrim(",
        "use `mm_ui_kit::components::{ModalDialog, ConfirmDialog}` instead of painting a scrim colour",
    ),
];

/// The retired `mono_*` button helpers; every button is now `mm_ui_kit::components::MonoButton`.
const LEGACY_BUTTONS: &[&str] = &[
    "mono_button",
    "mono_icon_button",
    "mono_icon_button_without_tooltip",
    "mono_subtle_button",
    "mono_subtle_icon_button",
    "mono_compact_button",
    "mono_a11y_button",
    "mono_a11y_icon_button",
    "mono_a11y_shell",
    "mono_base_button",
    "mono_focus_base_button",
];

/// Scrim colour tokens. Only the theme (which defines them) and the Layer-2 overlay
/// components may paint a scrim; a business module that needs one wants a modal.
const SCRIM_TOKENS: &[&str] = &["scrim", "scrim_overlay"];
const SCRIM_OWNERS: &[&str] = &[THEME_FILE];

// Verified zero-growth caps; never raise counts or omit the domain rationale.
const CANVAS_EXCEPTION_CAPS: &[(&str, usize, &str)] = &[
    (
        "crates/plugins/chat/src/composer.rs",
        1,
        "[DOMAIN_EXCEPTION] Measures live slash-command composer bounds (`picker_anchor`) for `AnchoredPopover::resolve_anchor`; `gpui-kit 0.11.0` `div()` exposes no layout-bounds callback.",
    ),
    (
        "crates/mm-ui/src/library/mod.rs",
        1,
        "[DOMAIN_EXCEPTION] Virtualized `TrackTableView` RTL initial horizontal scroll snap; `gpui-kit 0.11.0` `ScrollHandle` has no layout-ready callback.",
    ),
];

const RAW_ROLE_EXCEPTION_CAPS: &[(&str, usize, &str)] = &[(
    "crates/mm-ui/src/dialogs/image_viewer_window.rs",
    1,
    "[DOMAIN_EXCEPTION] Full-bleed `0x08090c` zoom/pan image viewer overlay and optional native OS window sets `Role::Dialog` directly (incompatible with `ModalDialog`'s constrained centered card).",
)];

const WATCHED_GENERIC_ROLES: &[&str] = &[
    "Dialog",
    "AlertDialog",
    "Alert",
    "ProgressIndicator",
    "Menu",
    "RadioGroup",
    "RadioButton",
    // Navigation and form controls: `NavTabs`, `tab_strip`/`strip_tab`,
    // `MonoSegmentedTabs`, `MonoMenuRow`/`AnchoredPopover` list boxes, and gpui-kit
    // `Switch`, `Checkbox` and `Slider` own these roles.
    "Tab",
    "TabList",
    "ListBox",
    "Switch",
    "CheckBox",
    "Slider",
];
const LAYER2_ROLE_HOSTS: &[&str] = &[
    "ModalDialog",
    "ConfirmDialog",
    "AnchoredPopover",
    "ContextPopup",
    "AlertBanner",
    "MonoMenuRow",
];

#[derive(Default)]
struct Sites {
    banned: Vec<(usize, usize)>,
    legacy_buttons: Vec<(usize, &'static str)>,
    scrims: Vec<(usize, &'static str)>,
    glyphs: Vec<(usize, char)>,
    canvas: Vec<usize>,
    roles: Vec<(usize, String)>,
}

fn call_args(token: Option<&TokenTree>) -> bool {
    matches!(token, Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis)
}

fn scan_primitives(stream: TokenStream, sites: &mut Sites) {
    let tokens: Vec<_> = stream.into_iter().collect();
    for (i, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Group(group) => scan_primitives(group.stream(), sites),
            TokenTree::Ident(name) => {
                let line = name.span().start().line;
                let direct_call =
                    call_args(tokens.get(i + 1)) && !(i > 0 && punct(&tokens[i - 1], '.'));
                for (ban, &(pattern, _)) in BANS.iter().enumerate() {
                    let matches = if let Some(function) = pattern.strip_suffix('(') {
                        name == function && direct_call
                    } else {
                        name == pattern
                    };
                    if matches {
                        sites.banned.push((line, ban));
                    }
                }
                if name == "canvas" && direct_call {
                    sites.canvas.push(line);
                }
                if let Some(legacy) = LEGACY_BUTTONS.iter().find(|legacy| name == *legacy) {
                    sites.legacy_buttons.push((line, legacy));
                }
                // A token read (`theme.scrim`), not a local of the same name or a method.
                let field = i > 0 && punct(&tokens[i - 1], '.') && !call_args(tokens.get(i + 1));
                if field && let Some(scrim) = SCRIM_TOKENS.iter().find(|token| name == *token) {
                    sites.scrims.push((line, scrim));
                }
            }
            TokenTree::Literal(literal) => {
                let text = literal
                    .span()
                    .source_text()
                    .unwrap_or_else(|| literal.to_string());
                // proc_macro2 represents doc comments as synthetic #[doc = "..."] literals.
                if text.starts_with("//") || text.starts_with("/*") {
                    continue;
                }
                let mut line = literal.span().start().line;
                for ch in text.chars() {
                    if ch == '☑' || ch == '☐' {
                        sites.glyphs.push((line, ch));
                    } else if ch == '\n' {
                        line += 1;
                    }
                }
            }
            TokenTree::Punct(_) => {}
        }
    }
}

fn path_separator(tokens: &[TokenTree]) -> bool {
    matches!(tokens, [a, b, ..] if punct(a, ':') && punct(b, ':'))
}

fn host_path_len(tokens: &[TokenTree]) -> Option<usize> {
    let mut i = 0;
    for names in [&["crate", "super", "mm_ui_kit"][..], &["components"][..]] {
        if tokens
            .get(i)
            .is_some_and(|token| names.iter().any(|name| ident(token, name)))
            && path_separator(&tokens[i + 1..])
        {
            i += 3;
        }
    }
    if let Some(TokenTree::Ident(module)) = tokens.get(i)
        && module
            .to_string()
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        && path_separator(&tokens[i + 1..])
    {
        i += 3;
    }
    tokens
        .get(i)
        .filter(|token| LAYER2_ROLE_HOSTS.iter().any(|host| ident(token, host)))?;
    Some(i + 1)
}

fn is_host_type(mut tokens: &[TokenTree]) -> bool {
    if tokens.first().is_some_and(|token| punct(token, '&')) {
        tokens = &tokens[1..];
        if matches!(tokens, [quote, TokenTree::Ident(_), ..] if punct(quote, '\'')) {
            tokens = &tokens[2..];
        }
        if tokens.first().is_some_and(|token| ident(token, "mut")) {
            tokens = &tokens[1..];
        }
    }
    host_path_len(tokens).is_some_and(|end| {
        end == tokens.len() || tokens.get(end).is_some_and(|token| punct(token, '<'))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Unknown,
    Host,
    TypedHost,
}

fn is_host_receiver(tokens: &[TokenTree], vars: &BTreeMap<String, Binding>) -> bool {
    let mut i = if let Some(end) = host_path_len(tokens) {
        if !path_separator(&tokens[end..])
            || !matches!(tokens.get(end + 2), Some(TokenTree::Ident(_)))
            || !call_args(tokens.get(end + 3))
        {
            return false;
        }
        end + 4
    } else if let Some(TokenTree::Ident(name)) = tokens.first()
        && vars
            .get(&name.to_string())
            .is_some_and(|binding| *binding != Binding::Unknown)
    {
        1
    } else {
        return false;
    };
    while i < tokens.len() {
        // A field or unrelated expression is not proof that the receiver is a Layer-2 host.
        if !punct(&tokens[i], '.')
            || !matches!(tokens.get(i + 1), Some(TokenTree::Ident(_)))
            || !call_args(tokens.get(i + 2))
        {
            return false;
        }
        i += 3;
    }
    true
}

fn binding_name(tokens: &[TokenTree]) -> Option<(&proc_macro2::Ident, &[TokenTree])> {
    let tokens = if tokens.first().is_some_and(|token| ident(token, "mut")) {
        &tokens[1..]
    } else {
        tokens
    };
    let [TokenTree::Ident(name), rest @ ..] = tokens else {
        return None;
    };
    Some((name, rest))
}

fn record_binding(tokens: &[TokenTree], vars: &mut BTreeMap<String, Binding>) {
    let is_let = tokens.first().is_some_and(|token| ident(token, "let"));
    let Some((name, rest)) = binding_name(if is_let { &tokens[1..] } else { tokens }) else {
        return;
    };
    if !is_let && vars.get(&name.to_string()) == Some(&Binding::TypedHost) {
        return;
    }
    if let Some(eq) = rest.iter().position(|token| punct(token, '=')) {
        if !is_let && eq != 0 {
            return;
        }
        let typed = is_let
            && rest.first().is_some_and(|token| punct(token, ':'))
            && is_host_type(&rest[1..eq]);
        let binding = if typed {
            Binding::TypedHost
        } else if is_host_receiver(&rest[eq + 1..], vars) {
            Binding::Host
        } else {
            Binding::Unknown
        };
        vars.insert(name.to_string(), binding);
    } else if is_let {
        let host = rest.first().is_some_and(|token| punct(token, ':')) && is_host_type(&rest[1..]);
        vars.insert(
            name.to_string(),
            if host {
                Binding::TypedHost
            } else {
                Binding::Unknown
            },
        );
    }
}

fn bind_parameters(tokens: &[TokenTree], vars: &mut BTreeMap<String, Binding>) {
    for param in tokens.split(|token| punct(token, ',')) {
        if let Some((name, rest)) = binding_name(param) {
            let host =
                rest.first().is_some_and(|token| punct(token, ':')) && is_host_type(&rest[1..]);
            vars.insert(
                name.to_string(),
                if host {
                    Binding::TypedHost
                } else {
                    Binding::Unknown
                },
            );
        }
    }
}

fn closure_body(
    tokens: &[TokenTree],
    host: bool,
    vars: &mut BTreeMap<String, Binding>,
) -> Option<usize> {
    let start = usize::from(tokens.first().is_some_and(|token| ident(token, "move")));
    if !tokens.get(start).is_some_and(|token| punct(token, '|')) {
        return None;
    }
    let end = start
        + 1
        + tokens[start + 1..]
            .iter()
            .position(|token| punct(token, '|'))?;
    for (i, param) in tokens[start + 1..end]
        .split(|token| punct(token, ','))
        .enumerate()
    {
        if let Some((name, rest)) = binding_name(param) {
            let typed =
                rest.first().is_some_and(|token| punct(token, ':')) && is_host_type(&rest[1..]);
            let binding = if typed {
                Binding::TypedHost
            } else if host && i == 0 {
                Binding::Host
            } else {
                Binding::Unknown
            };
            vars.insert(name.to_string(), binding);
        }
    }
    Some(end + 1)
}

fn scan_roles(
    tokens: &[TokenTree],
    inherited: &BTreeMap<String, Binding>,
    role_arg: bool,
    when_host: bool,
    hits: &mut Vec<(usize, String)>,
) {
    let mut vars = inherited.clone();
    let mut expr_vars = vars.clone();
    let mut expr_start = 0;
    let mut stmt_start = 0;
    let mut initialize_expr = true;
    for (i, token) in tokens.iter().enumerate() {
        if initialize_expr {
            initialize_expr = false;
            expr_vars = vars.clone();
            if let Some(body) = closure_body(&tokens[i..], when_host, &mut expr_vars) {
                expr_start = i + body;
            }
        }
        if ident(token, "Role")
            && path_separator(&tokens[i + 1..])
            && let Some(TokenTree::Ident(role)) = tokens.get(i + 3)
            && WATCHED_GENERIC_ROLES.iter().any(|name| role == name)
            && !role_arg
        {
            hits.push((token.span().start().line, role.to_string()));
        }
        if let TokenTree::Group(group) = token {
            let method_host = i >= expr_start + 2
                && punct(&tokens[i - 2], '.')
                && is_host_receiver(&tokens[expr_start..i - 2], &expr_vars);
            let is_role = method_host && ident(&tokens[i - 1], "role");
            let is_when = method_host
                && (ident(&tokens[i - 1], "when") || ident(&tokens[i - 1], "when_some"));
            let mut child_vars = expr_vars.clone();
            if group.delimiter() == Delimiter::Brace
                && let Some(function) = tokens[stmt_start..i]
                    .iter()
                    .position(|token| ident(token, "fn"))
                && let Some(TokenTree::Group(params)) = tokens[stmt_start + function..i]
                    .iter()
                    .find(|token| call_args(Some(token)))
            {
                bind_parameters(
                    &params.stream().into_iter().collect::<Vec<_>>(),
                    &mut child_vars,
                );
            }
            scan_roles(
                &group.stream().into_iter().collect::<Vec<_>>(),
                &child_vars,
                group.delimiter() == Delimiter::Parenthesis && is_role,
                group.delimiter() == Delimiter::Parenthesis && is_when,
                hits,
            );
            if group.delimiter() == Delimiter::Brace {
                stmt_start = i + 1;
                expr_start = i + 1;
                initialize_expr = true;
            }
        } else if punct(token, ';') {
            record_binding(&tokens[stmt_start..i], &mut vars);
            stmt_start = i + 1;
            expr_start = i + 1;
            initialize_expr = true;
        } else if (punct(token, ',') && i >= expr_start)
            || (punct(token, '=')
                && !(i > 0
                    && ['=', '!', '<', '>']
                        .iter()
                        .any(|ch| punct(&tokens[i - 1], *ch)))
                && !tokens
                    .get(i + 1)
                    .is_some_and(|next| punct(next, '=') || punct(next, '>')))
        {
            expr_start = i + 1;
            initialize_expr = true;
        }
    }
}

fn scan(source: &Source) -> Sites {
    let tokens = source.production_tokens();
    let mut sites = Sites::default();
    scan_primitives(tokens.clone(), &mut sites);
    scan_roles(
        &tokens.into_iter().collect::<Vec<_>>(),
        &BTreeMap::new(),
        false,
        false,
        &mut sites.roles,
    );
    sites.banned.sort_by_key(|&(line, ban)| (ban, line));
    sites
}

fn check_caps(root: &Path, path: &Path, sites: &Sites, report: &mut Report) {
    let rel = path.strip_prefix(root).unwrap_or(path);
    for (is_canvas, caps, lines) in [
        (true, CANVAS_EXCEPTION_CAPS, sites.canvas.clone()),
        (
            false,
            RAW_ROLE_EXCEPTION_CAPS,
            sites.roles.iter().map(|(line, _)| *line).collect(),
        ),
    ] {
        let Some(&first) = lines.first() else {
            continue;
        };
        let count = lines.len();
        let desc = if is_canvas {
            format!(
                "line(s) {}",
                lines
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            sites
                .roles
                .iter()
                .map(|(line, role)| format!("Role::{role}@{line}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if let Some(&(_, cap, rationale)) = caps.iter().find(|(name, _, _)| rel == Path::new(name))
        {
            if count > cap {
                let label = if is_canvas {
                    "raw `canvas(`"
                } else {
                    "raw generic Role"
                };
                report.error(
                    root,
                    path,
                    lines[count - 1],
                    format!("{label} count {count} exceeds strict cap {cap} ({desc}; {rationale})"),
                );
            }
        } else if is_canvas {
            report.error(root, path, first, format!("unallowlisted raw `canvas(` call(s) (count={count}, {desc}); use `gpui-kit` / `mm_ui_kit::components` or document a `[DOMAIN_EXCEPTION]` if strictly impossible"));
        } else {
            report.error(root, path, first, format!("unallowlisted raw generic `Role::{}` ({desc}); use `mm_ui_kit::components::{{ModalDialog, ConfirmDialog, AlertBanner, ContextPopup, AnchoredPopover, MonoMenuRow, NavTabs, tab_strip, strip_tab, MonoSegmentedTabs}}` or gpui-kit `Switch`/`Checkbox`/`Slider`", sites.roles[0].1));
        }
    }
}

pub(crate) fn check(sources: &Sources, report: &mut Report) {
    let root = &sources.root;
    let ui_roots = ui_source_roots(sources);
    let Some(files) = production_files(sources, &ui_roots, "missing directory", report) else {
        return;
    };
    let mut counts = BTreeMap::new();
    for (path, source) in files {
        let rel = path.strip_prefix(root).unwrap_or(path);
        if rel.starts_with(KIT_COMPONENTS_DIR) {
            continue;
        }
        let sites = scan(source);
        for &(line, ban) in &sites.banned {
            let (pattern, guidance) = BANS[ban];
            report.error(
                root,
                path,
                line,
                format!("forbidden legacy/raw UI primitive `{pattern}`; {guidance}"),
            );
        }
        for &(line, legacy) in &sites.legacy_buttons {
            report.error(
                root,
                path,
                line,
                format!("retired button helper `{legacy}`; build every button with `mm_ui_kit::components::MonoButton`"),
            );
        }
        if !SCRIM_OWNERS.iter().any(|owner| rel == Path::new(owner)) {
            for &(line, scrim) in &sites.scrims {
                report.error(
                    root,
                    path,
                    line,
                    format!("scrim colour `{scrim}` outside the theme and Layer-2 overlays; use `mm_ui_kit::components::{{ModalDialog, ConfirmDialog}}`"),
                );
            }
        }
        for &(line, glyph) in &sites.glyphs {
            report.error(root, path, line, format!("forbidden unicode checkbox glyph `'{glyph}'`; use `gpui_kit::component::checkbox::Checkbox`"));
        }
        check_caps(root, path, &sites, report);
        counts.insert(rel, (sites.canvas.len(), sites.roles.len()));
    }
    let mut tracked = [0, 0];
    for (i, caps) in [CANVAS_EXCEPTION_CAPS, RAW_ROLE_EXCEPTION_CAPS]
        .iter()
        .enumerate()
    {
        for &(name, cap, _) in *caps {
            let Some(&(canvas, roles)) = counts.get(Path::new(name)) else {
                continue;
            };
            let actual = if i == 0 { canvas } else { roles };
            if actual < cap {
                let (label, table) = if i == 0 {
                    ("raw `canvas(`", "CANVAS_EXCEPTION_CAPS")
                } else {
                    ("raw generic Role", "RAW_ROLE_EXCEPTION_CAPS")
                };
                report.warnings.push(format!("{name}: {label} count dropped to {actual} (cap={cap}); lower or remove from {table}"));
            } else if actual == cap {
                tracked[i] += 1;
            }
        }
    }
    if tracked != [0, 0] {
        report.warnings.push(format!("{} raw `canvas(` and {} raw generic `Role::*` [DOMAIN_EXCEPTION] site(s) tracked under zero-growth caps (all within cap)", tracked[0], tracked[1]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::Fixture;

    fn report_for(fixtures: &[(&str, &str)]) -> Report {
        let (_fixture, sources) = Fixture::ui_sources(fixtures);
        let mut report = Report::default();
        check(&sources, &mut report);
        report
    }

    fn sites(text: &str) -> Sites {
        scan(&Source::parse(text).expect("valid Rust tokens"))
    }

    const WRAPPER: &str = r###"pub const MODAL_SCRIM: u8 = 1;
pub fn build() { deferred(anchored().child(canvas(|_,_,_|{},|_,_,_,_|{}))).role(Role::Dialog); let _ = "☑"; }
"###;

    const TEST_FILE: &str = r###"fn verify() { deferred(anchored()); let _ = "☑ ☐"; canvas(|_,_,_|{},|_,_,_,_|{}); div().role(Role::Dialog); }
"###;

    const CLEAN: &str = r###"// Replaced old deferred(anchored()) + MODAL_SCRIM + bounded_popover
fn ok(theme: MonoTheme, modal_param: ModalDialog) {
    let _note = "deferred(anchored())";
    let _a = AnchoredPopover::new("p", theme).open(true).role(Role::Menu);
    let mut _b = ModalDialog::new("m", theme);
    _b = _b.open(true).role(Role::AlertDialog);
    let _c = AnchoredPopover::new("q", theme).when(true, |p| p.role(Role::Menu));
    let _d = MonoMenuRow::new("r", "Row", theme).role(Role::MenuItemCheckBox);
    let _e = modal_param.role(Role::Dialog);
}
#[cfg(test)]
mod tests {
    fn in_cfg_test() { deferred(anchored()); let _ = "☑"; }
}
"###;

    const BANNED: &str = r###"fn bad() {
    let _ = deferred(gpui_kit::anchored());
    let _ = gpui_kit::deferred(anchored());
    let _ = MODAL_SCRIM;
    bounded_popover();
    checkbox_button();
    let _chk = "☑";
    let _uchk = '☐';
    status_tag();
    chat_button();
}
"###;

    const RAW_ROLES: &str = r###"fn bad_roles() {
    canvas(|_,_,_|{},|_,_,_,_|{});
    div().id("x").role(Role::Dialog);
    div().id("y").when(true, |d| d.role(Role::AlertDialog));
    div().role(Role::Alert);
    div().role(Role::ProgressIndicator);
    div().role(Role::Menu);
    div().role(Role::RadioGroup);
    div().role(Role::RadioButton);
    let mut local_div = div();
    local_div = local_div.role(Role::Dialog);
    Node::new(Role::Dialog);
    div().role(Role::Tab);
    div().role(gpui_kit::Role::TabList);
    div().role(Role::ListBox);
    div().role(Role::Switch);
    div().role(Role::CheckBox);
    div().role(Role::Slider);
}
"###;

    /// Roles the navigation/control extension of Rule 5 watches, with their fixture lines.
    const CONTROL_ROLES: [(&str, usize); 6] = [
        ("Tab", 13),
        ("TabList", 14),
        ("ListBox", 15),
        ("Switch", 16),
        ("CheckBox", 17),
        ("Slider", 18),
    ];

    const GROW_CANVAS: &str = r###"fn grow_canvas() {
    canvas(|_,_,_|{},|_,_,_,_|{});
    canvas(|_,_,_|{},|_,_,_,_|{});
}
"###;

    const GROW_ROLE: &str = r###"fn grow_role() {
    div().role(Role::Dialog);
    div().role(Role::Dialog);
}
"###;

    #[test]
    fn plugin_source_cannot_hand_roll_deferred_but_kit_components_can() {
        let report = report_for(&[
            (
                "crates/plugins/demo/src/view.rs",
                "fn view() { deferred(div()); mm_ui_kit::components::ModalDialog::new(\"m\", theme).role(Role::Dialog); }",
            ),
            (
                "crates/mm-ui-kit/src/components/x.rs",
                "fn view() { deferred(div()); }",
            ),
        ]);
        assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
        assert!(report.errors[0].starts_with(
            "crates/plugins/demo/src/view.rs:1: forbidden legacy/raw UI primitive `deferred(`"
        ));
    }

    #[test]
    fn original_clean_components_tests_and_layer2_builders() {
        let report = report_for(&[
            ("crates/mm-ui-kit/src/components/modal_dialog.rs", WRAPPER),
            ("crates/mm-ui/src/tests.rs", TEST_FILE),
            ("crates/mm-ui/src/clean_pane.rs", CLEAN),
        ]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        for path in [
            "crates/mm-ui-kit/src/components/mod.rs",
            "crates/mm-ui-kit/src/components/nested/wrapper.rs",
            "crates/mm-ui/src/tests.rs",
            "crates/mm-ui/src/parity_tests.rs",
            "crates/mm-ui/src/ui_tree_audit.rs",
            "crates/mm-ui/src/feature_tests.rs",
            "crates/mm-ui/src/test_support.rs",
            "crates/mm-ui/src/tests/fixture.rs",
            "crates/mm-ui/src/test_support/fixture.rs",
            "crates/mm-ui/tests/rendering.rs",
            "crates/mm-ui/examples/playground.rs",
        ] {
            assert!(report_for(&[(path, TEST_FILE)]).errors.is_empty(), "{path}");
        }
    }

    #[test]
    fn original_zero_allowlist_mutations_report_exact_lines() {
        let report = report_for(&[("crates/mm-ui/src/bad_overlay.rs", BANNED)]);
        assert_eq!(report.errors.len(), 11, "{:?}", report.errors);
        for (line, pattern) in [
            (2, "deferred("),
            (2, "anchored("),
            (3, "deferred("),
            (3, "anchored("),
            (4, "MODAL_SCRIM"),
            (5, "bounded_popover"),
            (6, "checkbox_button"),
            (7, "'☑'"),
            (8, "'☐'"),
            (9, "status_tag"),
            (10, "chat_button"),
        ] {
            assert!(
                report.errors.iter().any(|error| {
                    error.contains(&format!("bad_overlay.rs:{line}:")) && error.contains(pattern)
                }),
                "{pattern}: {:?}",
                report.errors
            );
        }
    }

    #[test]
    fn original_unallowlisted_canvas_and_every_generic_role() {
        let report = report_for(&[("crates/mm-ui/src/bad_roles.rs", RAW_ROLES)]);
        assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
        assert!(report.errors[0].contains("bad_roles.rs:2: unallowlisted raw `canvas(`"));
        let error = &report.errors[1];
        assert!(error.contains("bad_roles.rs:3: unallowlisted raw generic"));
        for role in WATCHED_GENERIC_ROLES {
            assert!(error.contains(&format!("Role::{role}@")), "{error}");
        }
        for (role, line) in CONTROL_ROLES {
            assert!(
                [",", ")"]
                    .iter()
                    .any(|end| error.contains(&format!("Role::{role}@{line}{end}"))),
                "{role}@{line}: {error}"
            );
        }
        assert!(
            error.contains("Role::Dialog@11") && error.contains("Role::Dialog@12"),
            "{error}"
        );
    }

    #[test]
    fn original_cap_growth_mutations() {
        let report = report_for(&[
            ("crates/plugins/chat/src/composer.rs", GROW_CANVAS),
            ("crates/mm-ui/src/dialogs/image_viewer_window.rs", GROW_ROLE),
        ]);
        assert_eq!(report.errors.len(), 2);
        for path in ["chat/src/composer.rs", "dialogs/image_viewer_window.rs"] {
            assert!(
                report
                    .errors
                    .iter()
                    .any(|error| error.contains(&format!("{path}:3:"))
                        && error.contains("exceeds strict cap 1")
                        && error.contains("[DOMAIN_EXCEPTION]")),
                "{:?}",
                report.errors
            );
        }
    }

    #[test]
    fn caps_pass_at_baseline_and_warn_when_reduced() {
        let baseline = report_for(&[
            ("crates/plugins/chat/src/composer.rs", "canvas();"),
            ("crates/mm-ui/src/library/mod.rs", "gpui_kit::canvas();"),
            (
                "crates/mm-ui/src/dialogs/image_viewer_window.rs",
                "div().role(gpui_kit::Role::Dialog);",
            ),
        ]);
        assert!(baseline.errors.is_empty());
        assert_eq!(
            baseline.warnings,
            [
                "2 raw `canvas(` and 1 raw generic `Role::*` [DOMAIN_EXCEPTION] site(s) tracked under zero-growth caps (all within cap)"
            ]
        );
        for (caps, table, source) in [
            (CANVAS_EXCEPTION_CAPS, "CANVAS_EXCEPTION_CAPS", GROW_CANVAS),
            (
                RAW_ROLE_EXCEPTION_CAPS,
                "RAW_ROLE_EXCEPTION_CAPS",
                GROW_ROLE,
            ),
        ] {
            for &(path, cap, rationale) in caps {
                assert_eq!(cap, 1);
                assert!(rationale.starts_with("[DOMAIN_EXCEPTION]"));
                assert_eq!(report_for(&[(path, source)]).errors.len(), 1);
                let reduced = report_for(&[(path, "")]);
                assert!(reduced.errors.is_empty());
                assert_eq!(reduced.warnings.len(), 1);
                assert!(reduced.warnings[0].contains("count dropped to 0 (cap=1)"));
                assert!(reduced.warnings[0].contains(table));
            }
        }
    }

    #[test]
    fn comments_literals_and_methods_are_not_code_bans() {
        let clean = sites(
            r###"
// deferred(anchored()); MODAL_SCRIM; ☑ ☐; canvas(); Role::Menu
/* outer /* ☑ */ ☐ */
/// ☑ ☐ deferred(anchored())
/** ☑ ☐ Role::Menu */
fn f<'a>(s: &'a str) {
    let _ = r##"deferred(anchored()) MODAL_SCRIM bounded_popover checkbox_button status_tag chat_button canvas() Role::Menu"##;
    let _ = b"deferred(anchored())";
    let _ = c"canvas() Role::Menu";
    node.deferred().anchored().canvas();
    node . deferred().anchored().canvas();
    deferred_extra(); Role::MenuItemCheckBox;
}
"###,
        );
        assert!(clean.banned.is_empty());
        assert!(clean.glyphs.is_empty(), "{:?}", clean.glyphs);
        assert!(clean.canvas.is_empty());
        assert!(clean.roles.is_empty());
        let imports = sites(
            "use old::{MODAL_SCRIM, bounded_popover, checkbox_button, status_tag, chat_button};",
        );
        assert_eq!(imports.banned.len(), 5);
    }

    #[test]
    fn glyph_literals_keep_multiline_source_locations() {
        let found = sites(
            "let s = r###\"☑\n☐\"###;\nlet c = '☑';\nlet s = c\"☐\";\n#[doc = \"☑\"] fn f() {}",
        );
        assert_eq!(
            found.glyphs,
            [(1, '☑'), (2, '☐'), (3, '☑'), (4, '☐'), (5, '☑')]
        );
        assert!(sites(r#"let escaped = "\u{2611}";"#).glyphs.is_empty());
    }

    #[test]
    fn cfg_test_items_fields_and_statements_keep_production_neighbors() {
        let found = sites(
            r#"#[cfg(test)] fn test() { deferred(); }
fn live() {
    #[cfg(test)] let test = "☑";
    #[cfg(test)] { canvas(); }
    #[cfg(test)] if a { div().role(Role::Menu); } else { anchored(); }
    #[cfg(test)] crate::fixture! { MODAL_SCRIM }
    deferred();
}
struct Fields { #[cfg(test)] field: checkbox_button, live: u8 }
#[cfg(test)] mod tests; fn neighbor() { canvas(); }
#[cfg(not(test))] fn normal() { div().role(Role::Menu); }
"#,
        );
        assert_eq!(found.banned, [(7, 0)]);
        assert!(found.glyphs.is_empty());
        assert_eq!(found.canvas, [10]);
        assert_eq!(found.roles, [(11, "Menu".to_owned())]);
    }

    #[test]
    fn layer2_paths_bindings_parameters_and_conditionals_are_resolved() {
        for host in LAYER2_ROLE_HOSTS {
            for prefix in [
                "",
                "crate::components::",
                "super::components::",
                "components::modal::",
                "mm_ui_kit::components::",
                "mm_ui_kit::",
            ] {
                let code = format!("{prefix}{host}::new().role(Role::Dialog)");
                assert!(sites(&code).roles.is_empty(), "{code}");
            }
        }
        for code in [
            "fn f(mut p: &crate::components::ModalDialog) { p.role(Role::Dialog); }",
            "fn f(p: &mm_ui_kit::components::ModalDialog) { p.role(Role::Dialog); }",
            "fn f<'a>(p: &'a mut ModalDialog<'a>) { p.open(true).role(Role::Dialog); }",
            "let p: ModalDialog = build(); p.role(Role::Dialog);",
            "let p: ModalDialog; p = build(); p.role(Role::Dialog);",
            "let p = ModalDialog::new(); let alias = p; alias.role(Role::Dialog);",
            "AnchoredPopover::new().when(true, |p| p.open(true).role(Role::Menu))",
            "AnchoredPopover::new().when(true, move |mut p| { p.role(Role::Menu) })",
            "AnchoredPopover::new().when_some(value, |p, value| p.role(Role::Menu))",
            "AnchoredPopover::new().when(true, |p| p.when_some(value, |p, v| p.role(Role::Menu)))",
            "let f = |p: ModalDialog| p.role(Role::Dialog);",
        ] {
            assert!(
                sites(code).roles.is_empty(),
                "{code}: {:?}",
                sites(code).roles
            );
        }
    }

    #[test]
    fn unknown_nested_shadowed_and_unrelated_hosts_fail_closed() {
        for code in [
            "unknown.role(Role::Menu)",
            "Node::new(Role::Dialog)",
            "ModalDialog::new().child(div().role(Role::Menu))",
            "ModalDialog::new().role(wrap(Role::Dialog))",
            "ModalDialog::new().role({ Role::Dialog })",
            "ModalDialog::new().when(true, |p| div().role(Role::Menu))",
            "ModalDialog::new().when_some(value, |p, v| v.role(Role::Menu))",
            "div().when(true, |p| p.role(Role::Menu))",
            "let p = ModalDialog::new(); let p = div(); p.role(Role::Menu);",
            "let p = ModalDialog::new(); p = div(); p.role(Role::Menu);",
            "let p = ModalDialog::new(); { let p = div(); p.role(Role::Menu); } p.role(Role::Dialog);",
            "let p = ModalDialog::new(); f(|p| p.role(Role::Menu));",
            "let p = ModalDialog::new(); fn f(p: Div) { p.role(Role::Menu); }",
            "let p: Option<ModalDialog> = None; p.role(Role::Menu);",
            "let p = ModalDialog::new(); p.child.role(Role::Menu);",
            "ModalDialog::new().when(true, |p| p.role(Role::Menu)); p.role(Role::Menu);",
        ] {
            assert_eq!(sites(code).roles.len(), 1, "{code}");
        }
    }

    #[test]
    fn navigation_and_control_roles_pass_only_through_layer2_hosts() {
        for (role, _) in CONTROL_ROLES {
            let raw = format!("fn f() {{ div().role(Role::{role}); }}");
            assert_eq!(sites(&raw).roles.len(), 1, "{raw}");
            let hosted = format!(
                "fn f() {{ AnchoredPopover::new(\"p\", theme).role(Role::{role}); MonoMenuRow::new(\"r\", \"Row\", theme).role(Role::{role}); }}"
            );
            assert!(sites(&hosted).roles.is_empty(), "{hosted}");
        }
        // Similar names are not the watched roles.
        assert!(
            sites("fn f() { div().role(Role::TabPanel); row.role(Role::ListBoxOption); div().role(Role::MenuItemCheckBox); }")
                .roles
                .is_empty()
        );
        let report = report_for(&[(
            "crates/mm-ui/src/settings/sidebar.rs",
            "fn f() { div().role(Role::Tab); }",
        )]);
        assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
        assert!(report.errors[0].contains("sidebar.rs:1: unallowlisted raw generic `Role::Tab`"));
        assert!(report.errors[0].contains("NavTabs"));
    }

    #[test]
    fn retired_button_helpers_and_scrims_are_rejected_outside_their_owners() {
        let report = report_for(&[(
            "crates/mm-ui/src/library/rows.rs",
            "use mm_ui_kit::components::mono_button;\nfn f() {\n    mono_icon_button(\"x\");\n    let s = theme.scrim;\n    div().bg(theme.scrim_overlay);\n    modal_scrim(&theme);\n    confirm_danger_action(a, b);\n}\n",
        )]);
        let errors = &report.errors;
        assert_eq!(errors.len(), 6, "{errors:?}");
        for (line, needle) in [
            (1, "retired button helper `mono_button`"),
            (3, "retired button helper `mono_icon_button`"),
            (4, "scrim colour `scrim`"),
            (5, "scrim colour `scrim_overlay`"),
            (6, "forbidden legacy/raw UI primitive `modal_scrim(`"),
            (
                7,
                "forbidden legacy/raw UI primitive `confirm_danger_action(`",
            ),
        ] {
            assert!(
                errors
                    .iter()
                    .any(|error| error.contains(&format!("rows.rs:{line}:"))
                        && error.contains(needle)),
                "{needle}: {errors:?}"
            );
        }
        // The theme defines the scrim tokens; components own the overlays.
        assert!(
            report_for(&[(
                "crates/mm-ui-kit/src/theme.rs",
                "fn map(mono: &MonoTheme) { colors.overlay = mono.scrim; }"
            )])
            .errors
            .is_empty()
        );
        assert!(
            report_for(&[(
                "crates/mm-ui-kit/src/components/modal_dialog.rs",
                "pub fn modal_scrim(theme: &MonoTheme) -> Hsla { theme.scrim }\npub fn mono_button() {}"
            )])
            .errors
            .is_empty()
        );
        // Strings, comments and look-alike names are not uses.
        assert!(
            report_for(&[(
                "crates/mm-ui/src/ui_tree_audit.rs",
                "// theme.scrim mono_button()\nconst IDS: &[&str] = &[\"settings-dialog-scrim\", \"mono_button\"];\nfn scrimmed() { let scrim = theme.viewer_surface; div().bg(scrim); MonoButton::new(\"a\", \"b\"); layer.scrim(); }"
            )])
            .errors
            .is_empty()
        );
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
