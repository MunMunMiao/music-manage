//! Per-file transcode results and follow-up actions.
use std::path::Path;

use mm_core::TranscodeOutcomeStatus;

use super::*;

impl TranscodeView {
    pub(super) fn render_result(
        &self,
        tab_id: &str,
        worklist_id: i64,
        result: &TranscodeTracksResult,
        theme: mm_ui_kit::theme::MonoTheme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let summary = self.host.t_args(
            "transcode.resultSummary",
            &[
                ("succeeded", &result.completed.to_string()),
                ("failed", &result.failed.to_string()),
            ],
            cx,
        );
        let can_import = self
            .host
            .services()
            .worklists(cx)
            .iter()
            .any(|list| list.id == worklist_id);
        let mut column = div().flex().flex_col().gap_1().child(
            AlertBanner::new(
                "transcode-result-banner",
                AlertTone::Info,
                summary,
                "",
                theme,
            )
            .compact(),
        );
        if result.skipped > 0 {
            column = column.child(observed_text(format!(
                "{}: {}",
                self.host.t("transcode.skipped", cx),
                result.skipped
            )));
        }
        for (index, outcome) in result.outcomes.iter().enumerate() {
            let (label_key, variant) = match outcome.status {
                TranscodeOutcomeStatus::Completed => {
                    ("transcode.status.completed", BadgeVariant::Ok)
                }
                TranscodeOutcomeStatus::Failed => ("transcode.status.failed", BadgeVariant::Err),
                TranscodeOutcomeStatus::Skipped => ("transcode.skipped", BadgeVariant::Warn),
            };
            let output = outcome.output_path.clone().unwrap_or_default();
            column = column.child(
                div()
                    .id(SharedString::from(format!(
                        "transcode-outcome-{tab_id}-{index}"
                    )))
                    .test_support()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(StatusBadge::new(
                        SharedString::from(format!("transcode-outcome-badge-{tab_id}-{index}")),
                        self.host.t(label_key, cx),
                        variant,
                        theme,
                    ))
                    .child(
                        div()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .font_family(mm_ui_kit::theme::mono_font_family(cx))
                            .text_size(metrics::FONT_SIZE_2XS)
                            .child(observed_text(outcome.source_path.clone())),
                    )
                    .child(
                        div()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .font_family(mm_ui_kit::theme::mono_font_family(cx))
                            .text_size(metrics::FONT_SIZE_2XS)
                            .child(observed_text(output.clone())),
                    )
                    .children(
                        outcome.error_message.clone().map(|message| {
                            div().text_color(theme.err).child(observed_text(message))
                        }),
                    )
                    .when(
                        outcome.status == TranscodeOutcomeStatus::Completed && !output.is_empty(),
                        |this| {
                            let reveal_path = output.clone();
                            let import_path = output.clone();
                            let reveal_host = self.host.clone();
                            let import_host = self.host.clone();
                            this.child(
                                div()
                                    .flex_row_dir(cx)
                                    .gap_1()
                                    .child(
                                        MonoButton::new(
                                            SharedString::from(format!(
                                                "transcode-reveal-{tab_id}-{index}"
                                            )),
                                            self.host.t(
                                                if cfg!(target_os = "macos") {
                                                    "transcode.revealMac"
                                                } else {
                                                    "transcode.revealOther"
                                                },
                                                cx,
                                            ),
                                        )
                                        .size(MonoButtonSize::Xs)
                                        .build(&theme, cx)
                                        .on_click(
                                            move |_, _, cx| {
                                                let services = reveal_host.services();
                                                if services
                                                    .app(cx)
                                                    .shell_hooks()
                                                    .reveal_in_file_manager(Path::new(&reveal_path))
                                                    .is_err()
                                                {
                                                    services.push_toast(
                                                        reveal_host.t("transcode.revealError", cx),
                                                        ToastTone::Err,
                                                        cx,
                                                    );
                                                }
                                            },
                                        ),
                                    )
                                    .child(
                                        MonoButton::new(
                                            SharedString::from(format!(
                                                "transcode-import-{tab_id}-{index}"
                                            )),
                                            self.host.t("transcode.importOutput", cx),
                                        )
                                        .variant(MonoButtonVariant::Primary)
                                        .size(MonoButtonSize::Xs)
                                        .build(&theme, cx)
                                        .disabled(!can_import)
                                        .on_click(
                                            move |_, _, cx| {
                                                import_host.services().import_paths_to_worklist(
                                                    vec![import_path.clone()],
                                                    Some(worklist_id),
                                                    cx,
                                                );
                                            },
                                        ),
                                    ),
                            )
                        },
                    ),
            );
        }
        column.into_any_element()
    }
}
