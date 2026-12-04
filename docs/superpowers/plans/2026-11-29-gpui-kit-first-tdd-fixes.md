# Music Manage GPUI Kit Component-First TDD 修复计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` (dispatched via `codex exec` under Tech Lead review per batch). Steps use checkbox (`- [ ]`) syntax for tracking. Every task obeys TDD Iron Law: **先写失败测试并亲眼确认 RED，再基于 `gpui-kit` 组件做最小实现至 GREEN，最后通过格式化与门禁检查。**

**Goal:** 基于 `gpui-kit 0.11.0` 官方三层架构（`gpui` = HTML + Tailwind CSS、`gpui-base` = Base UI 无头原语、`gpui-component` = shadcn 样式组件层）全面替换 `crates/mm-ui` 中引发低级排版与交互缺陷的手搓 UI，并在严格 TDD 下系统修复 1:1 CUA 实机与源码审计暴露的全部 P0 / P1 / P2 问题。

**Architecture:**
1. **Layer 1 (`gpui_kit::*`)**：仅负责容器 Flex / Grid 排版、间距与视觉层级，禁止手搓通用下拉、弹层、模态框、空态、分段控件与进度条。
2. **Layer 2 (`gpui_kit::{base, component}`)**：直接使用 `empty`、`menu`（`DropdownMenu` / `ContextMenuExt` / `PopupMenuItem`）、`popover::Popover`、`dialog::{Dialog, AlertDialog}`、`select::Select`、`tab::TabBar`、`alert::Alert`、`tag::Tag`、`badge::Badge`、`breadcrumb::Breadcrumb`、`clipboard::Clipboard`、`kbd::Kbd`、`progress::Progress`、`notification::Notification`、`Root`。
3. **Layer 3 (`crates/mm-ui/src/components/`)**：仅在组件库不满足业务语义或 Monochrome Pro 规则时做薄业务封装（例如 `EmptyState` 封装 `EmptyDensity`、`ConfirmDialog` 封装危险/未保存确认、`badges.rs` 映射 `TrackHealth`、`CoverArt` 封装封面缓存与预览）。同时将同步钥匙串/SQLite 操作移出 Settings UI 主线程。

**Tech Stack:** Rust (edition 2024), `gpui-kit 0.11.0` (`#[gpui_kit::test]`, `TestWindowExt`, `ui_tree_audit`, `tests/rendering.rs` Metal/WGPU offscreen pixel probes), `mm-app`, `mm-core`, `mm-i18n` (10 locales x 9 areas), `scripts/guardrails.sh`.

**Spec:** `/Users/munmunmiao/.gemini/antigravity/brain/91d78662-2f23-43b5-8e2b-5f962b647c7e/cua-1to1-audit-report.md`

---

## Global Constraints

- 所有 `cargo` 命令前置 `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`。
- `crates/mm-taglib` 外严格保持 `#![forbid(unsafe_code)]`；禁止持锁或 `RefCell` 跨 `.await`（`clippy::await_holding_lock = "deny"`）。
- `mm-ui` 所有带焦点的可交互元素必须先调用 `.test_support()` 再调用 `.track_focus(&handle)`。
- 严格遵守 `GOD_FILE_RATCHET_CEILINGS`，不新增 `> 1200` 行非测试文件，不抬高现有 ceiling。
- 所有新增/变更 i18n key 必须同步补全全部 10 个语种（`en-US`, `zh-Hans`, `zh-Hant-HK`, `zh-Hant-TW`, `ja`, `ko`, `ar`, `es`, `fr`, `ru`），保持 `<area>.` 前缀与一致 `{placeholder}`。
- 禁止在纯 GPUI 测试中使用 `std::thread::sleep`，使用 `TestAppContextExt::wait_for` 虚拟时钟；提交前必须通过 `cargo fmt --all -- --check` 与 `bash scripts/guardrails.sh`。

## Review Focus

1. `gpui-component` 主题色一致性：补齐 `overlay`、`success`、`warning`、`info`、`tab` 等语义 token 后，浅/深主题需通过 `tests/rendering.rs` 像素对比度探针。
2. `test-support` 查询兼容性：迁移到 `gpui-component` 组件后，原有测试 ID、`.test_support()` 顺序与 284+ 个现有测试零破坏。
3. 10 语种 + RTL (`ar`)：文案与布局变更在 `en-US`、`zh-Hans`、`ar` 下无裁切、重叠或占位符错配。
4. 多实例 / 多曲目 Element ID 隔离：多 `Transcode` 页签、AI 多曲目同字段 `WriteReceiptCard` 均无 ID 碰撞。
5. 焦点上下文与辅助功能：`Input` 内文本快捷键不被全局播放器快捷键劫持，`FocusId` 具备语义 `Role`。

---

## Component Replacement Matrix

| 现有手搓实现 | 替换为 `gpui-kit 0.11.0` 组件 | 业务二次封装 |
| :--- | :--- | :--- |
| 3 套分裂手搓菜单（`dock_panel`, `project_tabs_bar`, `library/context_menu`） | `component::menu::{DropdownMenu, ContextMenuExt, PopupMenu, PopupMenuItem}` | 仅保留业务菜单项装配 |
| AI 模型/思考强度、`+` 菜单、斜杠技能、历史下拉 | `component::popover::Popover` | `ai/model_effort.rs` 封装联动逻辑 |
| `ClearWorklistDialog` / `QuitGuardDialog` / `ImportPathDialog` / `SettingsDialog` / 脏标签确认 | `component::dialog::{Dialog, AlertDialog}` | `components/confirm_dialog.rs` 薄确认封装 |
| `components/empty_state.rs` 手写 `div()` | `component::empty::{Empty, EmptyHeader, EmptyMedia, EmptyTitle, EmptyDescription, EmptyContent}` | 保留 `EmptyDensity` 适配 |
| 下拉选择器（语言、缓存上限、非法字符策略、工作列表） | `component::select::Select` / `DropdownMenu` | 按需封装 `WorklistSelect` |
| 分段切换与子页签 | `component::tab::{TabBar, Tab, TabVariant}` | 直接消费 `TabBar` |
| `AlertBanner`、`StatusBadge`、面包屑、复制、快捷键徽章、进度条、Toast | `Alert` / `Tag` / `Badge` / `Breadcrumb` / `Clipboard` / `Kbd` / `Progress` / `Notification` | 仅保留领域状态色/文案映射 |

---

## Batch 1：主题基座对齐 + P0 阻塞问题 + 快捷键范围修正

### Task 0: 补齐 `gpui-component` Monochrome Pro 语义主题映射

**Files:**
- Modify: `crates/mm-ui/src/theme.rs:192-247`
- Test: `crates/mm-ui/src/tests.rs`

- [ ] **Step 1:** 在 `crates/mm-ui/src/tests.rs` 编写失败测试 `gpui_component_theme_maps_monochrome_overlay_and_status_tokens`，验证浅/深模式下 `cx.theme().colors` 的 `overlay`（Dark 下不透明度足以压暗背景）、`success` / `warning` / `info`、`tab*` / `popover` / `danger` 等字段已映射 `MonoTheme` token。
- [ ] **Step 2:** 运行测试确认 RED。
- [ ] **Step 3:** 更新 `theme.rs::paint_theme_colors` 映射 `gpui_kit::component::ThemeColor` 全部用到的语义色。
- [ ] **Step 4:** 运行该测试与 `tests/rendering.rs` 确认 GREEN。

### Task 1: 基于 `gpui_kit::component::empty::Empty` 重构空状态并修复窄分栏水平溢出（P0-1）

**Files:**
- Modify: `crates/mm-ui/src/components/empty_state.rs`
- Modify: `crates/mm-ui/src/library/mod.rs:2168-2255`
- Test: `crates/mm-ui/src/library/tests.rs`

- [ ] **Step 1:** 在 `library/tests.rs` 编写失败测试 `empty_worklist_stays_centered_within_narrow_viewport`（`boot(cx, 360.0, 420.0)` 加载空工作列表，断言空状态与导入按钮落在 `[0, 360]` 视口内并通过 `ui_tree_audit::assert_within_viewport`）。
- [ ] **Step 2:** 运行测试确认 RED（右边界超出 `360px`）。
- [ ] **Step 3:** 将 `components/empty_state.rs` 重构为 `gpui_kit::component::empty::{Empty, EmptyHeader, EmptyMedia, EmptyTitle, EmptyDescription, EmptyContent}` 的薄业务封装；修改 `library/mod.rs` 当 `rows_empty` 时不再把空状态容器宽设为 `total_width`，使其受视口宽度约束居中换行。
- [ ] **Step 4:** 运行 `library::tests::` 确认 GREEN。

### Task 2: 修复 `ImageViewerWindow` / `PopoutWindowView` 关窗竞态与主窗标题/A11y 角色（P0-2）

**Files:**
- Modify: `crates/mm-ui/src/dialogs/image_viewer_window.rs:235-260`
- Modify: `crates/mm-ui/src/dock/popout_window_view.rs:175-190, 240-250`
- Modify: `crates/mm-ui/src/app.rs:820-1040`
- Test: `crates/mm-ui/src/tests.rs`

- [ ] **Step 1:** 在 `tests.rs` 编写失败测试 `image_viewer_backdrop_closes_on_mouse_up_not_mouse_down` 与 `main_window_sets_localized_title_and_root_focus_has_role`。
- [ ] **Step 2:** 运行测试确认 RED。
- [ ] **Step 3:** 背景关闭迁移至 `on_mouse_up`（记录按下目标）+ `cx.defer` 延迟销毁；Escape/dock-back 延迟至事件收尾后清理窗口；主窗口配置本地化应用标题，初始焦点容器补充 `.role(...)` 消除 `FocusId` 警告。
- [ ] **Step 4:** 运行测试确认 GREEN。

### Task 3: 修复底部播放栏音量拖拽释放未持久化（P0-3）

**Files:**
- Modify: `crates/mm-ui/src/layout/unified_footer.rs:125-152`
- Test: `crates/mm-ui/src/tests.rs`

- [ ] **Step 1:** 在 `tests.rs` 编写失败测试 `footer_volume_slider_release_persists_volume`（`Change` 仅改内存预览，`Release` 落盘 `settings.playback.volume`）。
- [ ] **Step 2:** 运行测试确认 RED。
- [ ] **Step 3:** 在 `unified_footer.rs` `SliderEvent::Release` 补调 `state.set_volume(gain, cx)`。
- [ ] **Step 4:** 运行测试确认 GREEN。

### Task 4: 修复 `Cmd+Q` 双触发、输入框热键劫持、`Cmd+Shift+Z` 冲突并接入 `Kbd`（P1-8）

**Files:**
- Modify: `crates/mm-ui/src/app.rs:383-399`
- Modify: `crates/mm-ui/src/actions.rs:214-265`
- Modify: `crates/mm-ui/src/library/mod.rs:170-198`
- Modify: `crates/mm-ui/src/layout/top_titlebar.rs` & `crates/mm-ui/src/layout/command_center.rs`
- Test: `crates/mm-ui/src/tests.rs` & `crates/mm-ui/src/library/tests.rs`

- [ ] **Step 1:** 编写失败测试 `cmd_q_invokes_request_quit_once`、`cmd_left_right_inside_text_input_does_not_skip_track`、`cmd_shift_z_prefers_tag_edit_undo_over_playlist_redo`、`global_keybindings_cover_devtools_and_menu_actions`。
- [ ] **Step 2:** 运行测试确认 RED。
- [ ] **Step 3:** `QuitApp` 补 `cx.stop_propagation()`；在文本输入上下文屏蔽 `PlaybackPrev`/`PlaybackNext` 的 `cmd/ctrl-left/right`；绑定 `ToggleDevTools`；`library/mod.rs` 存在可撤销标签编辑时优先放行 `EditUndo`；顶栏/命令中心快捷键提示使用 `gpui_kit::component::kbd::Kbd`。
- [ ] **Step 4:** 运行测试与 `bash scripts/guardrails.sh` 确认 GREEN。

---

## Batch 2：播放队列解耦 + 响应式壳层 + `gpui-component` 菜单统一

### Task 5: 解耦播放队列与当前浏览工作列表/搜索过滤（P1-1）

**Files:**
- Modify: `crates/mm-ui/src/state.rs:540-555, 2195-2230, 2745-2910`
- Test: `crates/mm-ui/src/tests.rs`

- [ ] **Step 1:** 编写失败测试 `switching_to_empty_worklist_preserves_active_playback_queue`。
- [ ] **Step 2:** 运行确认 RED。
- [ ] **Step 3:** 移除 `apply_track_page`/`clear_tracks_for_worklist` 对活跃播放队列的无条件覆盖，仅在显式播放或空队列初始化时从来源工作列表分页安装队列。
- [ ] **Step 4:** 运行确认 GREEN。

### Task 6: 响应式顶栏、`⌘K` 命令模式隔离过滤、极窄宽 Footer 防裁切（P1-2 & P1-3）

**Files:**
- Modify: `crates/mm-ui/src/layout/top_titlebar.rs:90-125, 180-275`
- Modify: `crates/mm-ui/src/layout/unified_footer.rs`
- Modify: `crates/mm-ui/src/state.rs:4525-4565`
- Test: `crates/mm-ui/src/tests.rs`

- [ ] **Step 1:** 编写失败测试 `titlebar_command_trigger_does_not_collide_with_traffic_lights_when_narrow`、`command_center_prefixing_gt_clears_library_search_filter`、`unified_footer_keeps_volume_controls_within_viewport_at_narrow_width`。
- [ ] **Step 2:** 运行确认 RED。
- [ ] **Step 3:** 顶栏触发条改 Flex 弹性居中 `.flex_1().max_w(px(460.)).min_w(px(140.))` 与同行清除按钮；`>` 命令模式挂起搜索过滤；Footer 左侧曲目区可收缩并在极窄时降级次要副行保住音量控制。
- [ ] **Step 4:** 运行确认 GREEN。

### Task 7: 消灭手搓分裂菜单（迁入 `gpui_kit::component::menu`）+ 弹出空底栏自动折叠 + 播放行实心 `▶`（P1-4 & P2-1）

**Files:**
- Modify: `crates/mm-ui/src/state.rs:3986-4015`
- Modify: `crates/mm-ui/src/dock/dock_panel.rs`
- Modify: `crates/mm-ui/src/layout/project_tabs_bar.rs`
- Modify: `crates/mm-ui/src/library/{context_menu.rs,header_menu.rs,mod.rs}`
- Test: `crates/mm-ui/src/tests.rs` & `crates/mm-ui/src/library/tests.rs`

- [ ] **Step 1:** 编写失败测试 `popping_out_sole_bottom_dock_tab_auto_collapses_bottom_dock`、`dock_and_worklist_menus_use_left_aligned_popup_menu_with_icons`、`playing_row_indicator_distinguishes_active_playing_from_hover`。
- [ ] **Step 2:** 运行确认 RED。
- [ ] **Step 3:** `open_popout` 移出停靠区最后一个页签时自动关闭空停靠区；`dock_panel`、`project_tabs_bar`（及 `library` 菜单评估合并）全面改用 `gpui_kit::component::menu::{DropdownMenu, ContextMenuExt, PopupMenuItem}`，删除手写居中菜单；表格播放列区分正在播放实心 `▶` 与悬停空心 `▷`。
- [ ] **Step 4:** 运行测试与 `bash scripts/guardrails.sh` 确认 GREEN。

---

## Batch 3：`TrackProperties` / `ImportPathDialog` / `Transcode` / `AI Chat` 组件化与核心修复

### Task 8: `TrackProperties`（迁入 `TabBar` + 覆盖导出/i18n/草稿同步）与 `ImportPathDialog`（迁入 `Dialog` 防扫描误关 + 报告修复）（P1-5 & P1-9）

**Files:**
- Modify: `crates/mm-ui/src/dock_tools/track_properties.rs`
- Modify: `crates/mm-ui/src/dialogs/import_path_dialog.rs`
- Modify: `crates/mm-ui/src/state.rs:2339-2425`
- Modify: `messages/parts/library.*.json`（全部 10 语种）
- Test: `crates/mm-ui/src/dock_tools/tests.rs` & `crates/mm-ui/src/tests.rs`

- [ ] **Step 1:** 编写失败测试 `write_exported_cover_overwrites_existing_file`、`track_properties_renders_localized_labels_and_hides_save_bar_on_specs_tab`、`import_dialog_blocks_dismiss_while_scanning_and_shows_report_on_completion`。
- [ ] **Step 2:** 运行确认 RED。
- [ ] **Step 3:** 10 语种补齐 `library.properties.extractCover`、`library.properties.field.{trackTotal,discTotal,composer,lyricist,bpm}`、`library.import.fullRescan`；`track_properties` 子页签使用 `TabBar`/`Tab` 并仅在可编辑页签显示重置/保存按钮；`write_exported_cover` 改覆写写入并同步 `Common`/`AllTags`；`ImportPathDialog` 基于 `component::dialog::Dialog` 在扫描期禁止误关并在完成时展示 `import-report`。
- [ ] **Step 4:** 运行 `cargo test -p mm-i18n`、上述测试与 `bash scripts/guardrails.sh` 确认 GREEN。

### Task 9: `Transcode`（迁入 `Progress`/`Tag` + 并发池/预设文案修复）与 `AI Chat`（迁入 `Popover`/`Progress`/`Clipboard` + 回执 ID 修复）（P1-9 & P2-2）

**Files:**
- Modify: `crates/mm-ui/src/dock_tools/transcode.rs`
- Modify: `crates/mm-ui/src/ai/{write_receipt.rs,model_effort.rs,header.rs,message_list.rs}`
- Modify: `messages/parts/library.*.json`（全部 10 语种）
- Test: `crates/mm-ui/src/dock_tools/tests.rs` & `crates/mm-ui/src/ai/tests.rs`

- [ ] **Step 1:** 编写失败测试 `transcode_mp3_vbr0_not_labeled_lossless_and_add_btn_has_single_plus`、`transcode_preserves_enqueued_worklist_id_and_disables_add_while_running`、`write_receipt_multi_track_same_field_has_unique_element_ids`、`chat_message_list_shows_scroll_to_bottom_button_when_scrolled_up`。
- [ ] **Step 2:** 运行确认 RED。
- [ ] **Step 3:** 修复 `mp3-vbr-0` 仅当 `preset.lossless` 才标无损，补 10 语种 `library.transcode.presetVbr` 与 `library.transcode.skipped`；去重 `+ + 选中曲目`；队列锁定来源 `worklist_id`、运行中禁用添加且按钮带 `{tab_id}`、接入 `AppService::transcode_start` 4-worker 并发池并采用 `Progress` / `Tag`；`write_receipt` 拼入 `item.track_id`；`ai/model_effort`、`ai/header`、`ai/message_list` 分别接入 `Popover`、`Progress`、`Clipboard` 与回底悬浮 `↓` 按钮。
- [ ] **Step 4:** 运行 `cargo test -p mm-i18n`、`dock_tools::tests::`、`ai::tests::` 与 `bash scripts/guardrails.sh` 确认 GREEN。

---

## Batch 4：`Settings` 组件升级与异步化 + P2 收尾 + 护栏固化

### Task 10: `SettingsDialog` 迁入 `Select`/`TabBar`/`Breadcrumb`/`Alert` + 文案/布局修正 + 钥匙串异步化（P1-6 & P1-7）

**Files:**
- Modify: `messages/parts/settings.*.json`（全部 10 语种）
- Modify: `crates/mm-ui/src/settings/{mod.rs,chrome.rs,general.rs,playback.rs,providers.rs,mcp.rs}`
- Test: `crates/mm-ui/src/settings/tests.rs`

- [ ] **Step 1:** 编写失败测试 `playback_settings_uses_native_decoder_copy_without_webview_reference`、`mcp_header_name_enter_does_not_submit_server_form`、`provider_and_mcp_save_runs_asynchronously_without_blocking_render`。
- [ ] **Step 2:** 运行确认 RED。
- [ ] **Step 3:** 更新 10 语种 `settings.playback.transcode` 文案去除“网页视图”；去除冗余灰条；使用 `Select`/`TabBar::segmented()`/`Breadcrumb`/`Alert` 替换手搓下拉、分段与面包屑，搜索框补 `IconName::Search`；`providers`/`mcp` 无详情态改全宽列表 + 显著主按钮；钥匙串与 DB 读写迁至异步任务并缓存 MCP JSON 解析。
- [ ] **Step 4:** 运行 `cargo test -p mm-i18n`、`settings::tests::` 与 `bash scripts/guardrails.sh` 确认 GREEN。

### Task 11: 收尾双端历史逻辑缺陷（`AlertDialog` 脏标签关闭确认 + 空粘贴静默 + 整理去 500 截断）（P2）

**Files:**
- Create: `crates/mm-ui/src/components/confirm_dialog.rs`
- Modify: `crates/mm-ui/src/components/{mod.rs,badges.rs}`
- Modify: `crates/mm-ui/src/library/mod.rs:1000-1140`
- Modify: `crates/mm-ui/src/dock/dock_panel.rs:780-800` & `crates/mm-ui/src/state.rs:3715-3740`
- Modify: `crates/mm-ui/src/dock_tools/dedupe_organize.rs:580-595`
- Test: `crates/mm-ui/src/library/tests.rs`, `crates/mm-ui/src/dock_tools/tests.rs`, `crates/mm-ui/src/tests.rs`

- [ ] **Step 1:** 编写失败测试 `pasting_tracks_into_same_worklist_does_not_show_success_toast_when_noop`、`closing_dirty_properties_dock_tab_requires_confirmation`、`organize_scope_loads_all_pages_beyond_500_tracks`。
- [ ] **Step 2:** 运行确认 RED。
- [ ] **Step 3:** 同列表零变动粘贴不弹成功 Toast；基于 `AlertDialog` 新增 `confirm_dialog` 守护脏标签关闭；`DedupeOrganize` 改分页全量加载并用 `TabBar`/`Select`；`badges.rs` 底层改由 `Alert` & `Tag` 驱动。
- [ ] **Step 4:** 运行相关测试与 `bash scripts/guardrails.sh` 确认 GREEN。

### Task 12: 固化组件库优先规范与全仓最终验收门禁

**Files:**
- Modify: `AGENTS.md`
- Modify: `scripts/guardrails/ui_drift.py`（若 file ceilings 可收紧）

- [ ] **Step 1:** 清理迁入组件库后冗余的手搓辅助代码并收紧对应 ceiling；在 `AGENTS.md` 固化“禁止绕开 `gpui-component` / `gpui-base` 手搓通用组件，领域二次封装统一收敛在 `crates/mm-ui/src/components/`”。
- [ ] **Step 2:** 运行 `cargo test -p mm-ui --features test-support --test rendering` 与 `bash scripts/guardrails.sh --full` 验证零失败、零警告、零漂移。
