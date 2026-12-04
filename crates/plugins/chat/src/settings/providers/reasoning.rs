use super::*;
use mm_ui_kit::components::Panel;
use mm_ui_kit::theme::metrics;

fn effort_label_key(effort: ReasoningEffort) -> &'static str {
    match effort {
        ReasoningEffort::Off => "agent.effort.off",
        ReasoningEffort::Minimal => "agent.effort.minimal",
        ReasoningEffort::Low => "agent.effort.low",
        ReasoningEffort::Medium => "agent.effort.medium",
        ReasoningEffort::High => "agent.effort.high",
        ReasoningEffort::Xhigh => "agent.effort.xhigh",
        ReasoningEffort::Max => "agent.effort.max",
    }
}

pub(super) fn reasoning_section(
    provider: &ProviderSummary,
    theme: &MonoTheme,
    text: &impl Fn(&str) -> String,
    cx: &App,
) -> AnyElement {
    let preview = reasoning_preview(provider.kind, &provider.default_model);
    let heading = text("agent.effort.label");
    let unsupported = preview.supported.is_empty();
    let note = text("agent.effort.unsupported");
    let summary = if unsupported {
        note.clone()
    } else {
        let efforts = preview
            .supported
            .iter()
            .map(|effort| text(effort_label_key(*effort)))
            .collect::<Vec<_>>()
            .join(" · ");
        format!("{heading} · {efforts}")
    };
    Panel::new(*theme)
        .id("provider-reasoning-preview")
        .aria_label(summary)
        .gap_1()
        .when(!unsupported, |this| {
            this.child(
                div()
                    .id("provider-reasoning-label")
                    .text_size(metrics::FONT_SIZE_SM)
                    .text_color(theme.fg)
                    .aria_label(heading.clone())
                    .child(heading)
                    .test_support(),
            )
        })
        .child(div().flex_row_dir(cx).flex_wrap().gap_1().children(
            preview.supported.iter().copied().map(|effort| {
                let active = preview.default_effort == Some(effort);
                let label = text(effort_label_key(effort));
                StatusBadge::new(
                    SharedString::from(format!("provider-effort-{}", effort.as_str())),
                    label,
                    if active {
                        BadgeVariant::Cue
                    } else {
                        BadgeVariant::Neutral
                    },
                    *theme,
                )
            }),
        ))
        .when(unsupported, |this| {
            this.child(
                div()
                    .text_size(metrics::FONT_SIZE_XS)
                    .text_color(theme.fg_2)
                    .child(note),
            )
        })
        .into_any_element()
}
