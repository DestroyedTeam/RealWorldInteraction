<!-- RWI_TICKET_20261214_008_R3_AUDIT_20261214_013 -->
## [PR #66 R3（`AUDIT-20261214-013` 2 项 P1 闭环）：`layered_text` `AXParent` IPC 错误不再折算为树顶（fail-closed + 取消/截止透传）与 `visual_fallback` 保留码全量覆盖 `FaultClass` / batch hard-abort]（2026-12-15，PR #66，branch `feat/rwi-ticket-008-macos-shared-and-pr61-followups`）

- **状态与职责边界（离线 R3 全量 10/10 双端门禁通过；AUDIT-20261215-007 `APPROVE_WITH_CONDITIONS`；合入/锁步 live 复验待执行）**：R3 原始基线 `origin/main @ 621cd0740701`，合入前已并入最新 `origin/main @ dadad55`（合并提交 `1350b87`），零修改 `crates/rwi-windows/`、`integrations/`、`Cargo.toml`/`Cargo.lock`，严格不混入后续 `RWI-TICKET-20261214-010`；全部非债务文件 `<= 600` 行，`0` 架构违规。
- **`AUDIT-20261214-013` P1-1 [`crates/rwi-macos/src/native/label_hit/layered_text.rs`, `layered_text_tests.rs`]**：引入 `ParentStep<K> { Parent(K), RootEnd, Unavailable }`；仅 `ffi::attribute_is_absent(&err, "AXParent")`（`AXError -25205/-25212`）视为合法树顶 `RootEnd`，`operation_cancelled` / `operation_deadline` / `operation_finishing` / `lease_expired_during_dispatch` / `label_ancestry_deadline` / `label_provider_changed` 直接 `Err` 透传，其余 `AXParent` 读取失败（`-25204` 超时、IPC 故障、`label_timeout_configuration` 等）返回 `Unavailable` 并在 Step 1（`original` 链）与 Step 2（`hit` 链）立即 fail-closed 返回 `Ok(false)`，不再 `Err(_) => Ok(None)` 导致 Step 1 提前 `break` 后由 `hit -> original` 放行 `Ok(true)`；补齐 `Dialog -> G -> original -> hit` 在 `parent(G)`/`parent(original)` 读取失败、`hit` 链读取失败及 6 类取消/截止/提供者变更错误透传负例单测。
- **`AUDIT-20261214-013` P1-2 [`crates/rwi-core/src/visual_fallback_code.rs`（新增）, `engine_observation.rs`, `engine_observation_tests.rs`]**：将 `visual_fallback` 错误码校验抽离至 `visual_fallback_code.rs`（`engine_observation.rs` 降到 528 行）；`is_reserved_visual_fallback_code` 通过 `crate::fault_class::class_for_code(code).is_some()` 保留全部 `FaultClass` 分类码（`user_active`、`native_input_resources_held`、`physical_input_active`、`user_input_active`、`target_blocked`、`window_blocked_by_modal`、`blocked_by_owned_popup`、`secure_event_input_active`、`secure_event_input_enabled`、各类权限/策略码等），并补齐 `batch::hard_abort_code` 及窗口/会话/输入围栏码（`drag_interrupted_user_active`、`input_domain_fenced`、`batch_window_geometry_changed`、`lease_expired`、`session_mismatch`、`session_or_process_changed`、`window_epoch_changed`、`desktop_locked`、`screen_locked`、`target_excluded`、`excluded_application` 等），命中一律回退 `"ax_binding_unavailable"` 且完整原始 `ax_error` 仍保留于 `diagnostic`；`ax_attribute_unavailable` 与 `window_missing` 仍正常透出；补齐覆盖全部分类码与真实观测链路负例单测。
- **离线门禁（R3，10/10 PASS）**：`cargo fmt --all -- --check`、`tools/check_architecture.py`（0 违规）、`python3 -m unittest discover -s tools -p "test_*.py"`（34/34）、`node --test crates/rwi-mcp/tests/live_ui.test.mjs`（69/69）、`cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings`（0 告警）、`cargo clippy -p rwi-agent --no-default-features --all-targets --locked --offline -- -D warnings`、`cargo xwin clippy --target aarch64-pc-windows-msvc -p rwi-windows --all-targets --locked --offline -- -D warnings`、`cargo xwin clippy --target x86_64-pc-windows-msvc -p rwi-windows --all-targets --locked --offline -- -D warnings`、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline`（R3 原始基线 **2,708 passed**；合并 `origin/main @ dadad55` 后复验 **2,715 passed, 0 failed, 11 ignored**）、`cargo test -p rwi-native-link --all-features --test catalog_budget --locked --offline`（7/7 passed，1 项需预编 `RCU_NATIVE_TEST_WORKER` worker 的测试按 Track C 口径跳过）。

<!-- RWI_TICKET_20261214_008_WAVE_C_MACOS_SHARED_AND_PR61_FOLLOWUPS -->
## [PR #66 R2（`AUDIT-20261214-011` 3 P1 + 1 P2 + 2 P3 全量闭环）：Wave C2/C3b 缺陷工单 `RWI-TICKET-20261214-008`（`BUG-C3B-02` P1、`BUG-C3B-01` P2、`C2-F01` P2）+ PR #61 终审 3 项跟进（`PR61-R5-C1` / `P3-1` / `P3-2`）离线实现与单测回归，待终审复核与合流部署] 多窗 `-25204` 有界 `AXChildren` 精确中继（含 `window_state`/`resize_window` 最小化兼容）、视觉兜底帧底层 `ax_error` 强校验透传、Draft.js `AXTextArea` 被动子级等价与对称祖先守卫、`objects::exact` 500ms 截止预算贯穿与 `AXIdentifier` 连续性加固（2026-12-14，PR #66，branch `feat/rwi-ticket-008-macos-shared-and-pr61-followups`）

- **状态与职责边界（离线实现与 R2 全量 10/10 双端离线门禁通过；尚未合入 `main`、尚未热部署、待终审复核合流后实机复验）**：基于 `origin/main @ 621cd0740701`，零修改 `crates/rwi-windows/`、`integrations/`、`Cargo.toml`/`Cargo.lock`，严格不混入后续 `RWI-TICKET-20261214-010`，全部非债务文件 `<= 600` 行，`0` 架构违规。
- **核心纯 Rust 落地与 `AUDIT-20261214-011` R2 全量闭环**：
  1. **`BUG-C3B-02` + `AUDIT-20261214-011` P1-2 / P1-3 / P3-1 [P1 · `rwi-macos/src/native/metadata/{chromium_ax.rs, exact_relay.rs, exact_relay_tests.rs, windows.rs, window_geometry.rs}`]**：
     - 在 `AXWindows` 返回 `AXError -25204`（`observation_read_can_settle`）时，除 `resolve_window_element_traced` 别名/库存中继外，同步向 `window_geometry.rs::resolve_exact_ax_window`（`window_state`/`resize_window`）接入同源 5 字段零微信预检 + 有界 `application.AXChildren` 精确中继（`exact_app_children_window_relay`，`<= 64` 子项、500ms 总预算、逐项 50ms 超时与 `operation::checkpoint`，精确匹配 `(native_type, pid, CGWindowID, AXWindow)` + `CFEqual` 去重唯一性并兼容最小化窗恢复，返回前恢复 `1.0s` 窗口超时；同步修正 `window_geometry.rs:210` `(localized_name, bundle_id)` 解构顺序，P1-2）；
     - 统一 `relay_error_must_propagate` 与 `classify_app_children_relay_outcome`，在 `try_app_children_relay_with_note` 与 `windows.rs` 库存重试分支直接透传 `"excluded_application" | "operation_cancelled" | "operation_deadline" | "operation_finishing" | "lease_expired_during_dispatch"`（不再错配 `"cancelled"` 吞没取消/超时码，P1-3）；
     - `exact_app_children_relay_inner` 设超时后先执行本地 `child.0.pid() == Some(self.pid)` 剪枝，对异 PID 零 AX IPC（P3-1）；拆出 `exact_relay_tests.rs` 补齐多窗兄弟前台、最小化恢复、去重、歧义、零微信、预算耗尽与 5 类真实错误码透传单测。
  2. **`BUG-C3B-01` + `AUDIT-20261214-011` P2-1 [P2 · `rwi-core/src/{lib.rs, engine_observation.rs, checked_action.rs, engine_observation_tests.rs}`]**：在 `Snapshot` 中于 `observe_with_options` 零额外 IPC 缓存 `visual_fallback`（分别读取 `fixed_binding` 与 `window_selected`，避免 `Some(false).or_else(...)` 屏蔽 `window_selected == Some(true)`，仅当任一为 `Some(true)` 时启用）；`missing_binding_fault` 对 `ctx.ax_error["code"]` 执行 `1..=64` 严格 ASCII snake_case 校验并排除保留认证/策略/租约/日志/取消错误码，非法或保留码回退 `"ax_binding_unavailable"`（完整原始 `ax_error` 保留在 `diagnostic`），普通未绑定帧维持 `target_binding_unknown`，补齐组合与负例单测。
  3. **`C2-F01` + `AUDIT-20261214-011` P1-1 [P2 · `rwi-macos/src/native/label_hit/{layered_text.rs, layered_text_tests.rs}`]**：恢复 Step 1 先完整走完 `original` 6 跳祖先链（收集 `original_ancestors`，遇 foreign/`Dialog`/`!passive_overlay` 立即 `Ok(false)`，遇被动 `AXWebArea`/`Other` 边界 `break`），再执行 Step 2 走 `hit` 6 跳（不因 `original_ancestors.is_empty()` 提前返回，遇 `p == *original` 直接 `Ok(true)`，否则校验同 PID/同窗被动允许容器并匹配 `original_ancestors`）；将测试中 `WebArea(10)` 改为真实被动 `OverlayRole::Other`，补齐 `Dialog -> TextArea -> ChildGroup`、`InteractiveButton -> TextArea -> ChildGroup` 与 `InteractiveButton/Dialog -> PassiveGroup -> {original, hit}` 负例单测。
  4. **PR #61 R5 终审 3 项跟进 + `AUDIT-20261214-011` P3-2（`PR61-R5-C1`、`PR61-R5-P3-1`、`PR61-R5-P3-2`）**：
     - **`PR61-R5-C1` + `P3-2`（`objects/native.rs`）**：`objects::exact` 贯穿单一 `start: Instant` 跨越 `revalidate_retained_element`，并在 25ms 纯平移重试 sleep 前后均强验 500ms `check_ancestry_deadline(start)?`；
     - **`PR61-R5-P3-1` + `P3-2`（`continuation.rs`, `anchor_native.rs`, `continuation/{tests.rs, resize_tests.rs}`）**：`Facts<K>` 维护 `hit_identifier: Option<String>`（`AXIdentifier`），补齐 `None -> None`（放行）、`Some("a") -> Some("b")`、`Some("a") -> None` 与 `None -> Some("a")`（均 fail-closed）回归单测；
     - **`PR61-R5-P3-2`（`anchor_native.rs`, `anchor_native/tests.rs`）**：抽离纯泛型可注入 `resolve_anchor_original`，补齐 3 批次 `Kind::Text`（exact 1 次 + retained 2 次）及 `Kind::DoubleClick` 单测。
- **离线验证状态（PR #66 R2 全量 10/10 双端离线门禁实测 PASS）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全部非债务文件 `<= 600` 行）、`python3 -m unittest` **`34/34 OK`**、macOS 全量 / `rwi-agent --no-default-features` / Windows ARM64 / Windows x86_64 4 路 `clippy -D warnings` 均 `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,704 passed, 0 failed, 11 ignored`**（70 suites）、`rwi-native-link --all-features --test catalog_budget` 离线 **`7/7 passed`**、`live_ui.test.mjs` **`69/69 passed`**。
<!-- RWI_TICKET_20261214_007_WIN_WAVE_C1 -->
## [Track C `RWI-TICKET-20261214-007` PR #65 R2（`AUDIT-20261214-010` 2 P1 + 2 P2 全量闭环）：Layer B 实机 QA Wave C1 三项 Windows 缺陷包（`BUG-C1-04` + `BUG-C1-02` + `BUG-C1-03`；`BUG-C1-01` 已于 PR #64 独立收口）· 双端离线门禁通过，待终审与锁步部署复验] LibreOffice `SALFRAME` 懒加载 UIA 唤醒与饱和不误汰、VS Code 深层 Monaco 同窗被动叠层文本等价（观测+前台点击双路径对齐）、Obsidian 透明包装无名行容器 `UIAText` 保护与尾部交互控件配额预留（2026-12-14，PR #65，branch `fix/rwi-ticket-20261214-007-win-wave-c1`）

- **职责边界与验证阶段（仅改 `crates/rwi-windows/` 与本文档，零修改 `crates/rwi-macos/`、`rwi-core`、`rwi-agent`、`rwi-mcp`、`rwi-native-link`、`Cargo.toml`/`Cargo.lock`；严格离线收口，未触碰任何 VM/实体机桌面或重启服务）**：基于 `origin/main @ 621cd0740701`（含 PR #64），承接 Track C `RWI-TICKET-20261214-007` Wave C1 缺陷包中的剩余 3 项 Windows 缺陷（`BUG-C1-01` / GitHub Issue #63 已合入 `origin/main`），一并闭环 `AUDIT-20261214-007` 附带的 2 项非阻断 P3（`PR64-P3-1`：`recovery.rs`/`input.rs` 透出 `last_input_matches_own_send_input`；`PR64-P3-2`：`recovery_policy/tests.rs` 补齐 `finish_own_send_input` 越界 `post_tick` 清除与 `u32::MAX -> 0` 回绕直测）以及 `AUDIT-20261214-010` PR #65 R1 全部 4 项整改（2 P1 + 2 P2）；**当前仅代表离线门禁与单测通过，真实 `win-phys-x64` 与 `win11-vm` 热部署及实机复验待 Track C 终审通过合流后按三机同 SHA 锁步窗口统一执行**。
- **核心纯 Rust 落地与新增离线单测（含 `AUDIT-20261214-010` R2 全部 4 项闭环）**：
  1. **`BUG-C1-04` + `AUDIT-010` `P2-2`（P1 · `uia_walk/wake.rs`, `uia/wake_host.rs`, `uia_walk/wake_tests.rs`）**：将 fail-closed 有界最多一次的 `WM_GETOBJECT(0, OBJID_CLIENT)` 懒加载唤醒扩展至 LibreOffice VCL `SALFRAME` 窗口（严格限定类名为 `SALFRAME` 且可执行文件名在 LibreOffice 白名单 `soffice.bin`/`soffice.exe`/`swriter.exe`/`scalc.exe`/`simpress.exe`/`sdraw.exe`/`smath.exe`/`sbase.exe` 内，同 PID 子窗口收集同步纳入 `SALSUBFRAME` 且上限 `<= 5`；在进程身份、窗口类名与窗口标题三字段前置微信排除，`GetWindowTextW` 使用 4096 UTF-16 缓冲、清零 `LastError` 区分真无标题与 Win32 错误并对截断/错误/不可读进程全部 fail-closed；复用单次 `200ms` `CHROMIUM_WAKE_SETTLE_MS` settle 与 `should_adopt_wake_retry` 采纳门禁）；**R2 `P2-2`**：256 条唤醒缓存满载时仅清理确认失效 HWND 或已正证 PID 变化的条目（`GetWindowThreadProcessId` 返回 0/未知时 fail-closed 保留），若全部 256 条仍存活则严格 fail-closed 拒探（零任意淘汰、绝不导致同 epoch 活窗口重复发送 `WM_GETOBJECT`），补齐饱和后 256 活身份零重探与死窗回收单测。
  2. **`BUG-C1-02` + `AUDIT-010` `P1-1`（P1 · `uia_layered_text.rs`, `uia_layered_text/tests.rs`, `uia_ancestry.rs`, `uia_semantics.rs`, `uia/layered_text_native.rs`, `uia.rs`, `uia/input.rs`, `uia/observation.rs`, `uia/walk_ext.rs`, `uia/target.rs`, `uia/actions.rs`, `uia/actions/win32_text.rs`, `lib.rs`）**：对称落地 macOS PR #61 `layered_text.rs` 的 fail-closed 同窗被动叠层文本等价机制（仅允许同窗口、同提供方 PID、在屏 `CurrentIsOffscreen == false`、含目标点击点的非密码启用可写 `UIAEdit` 与被动 `UIAText`/`UIAGroup` 叠层共享被动编辑器局部容器；`MAX_ANCESTOR_HOPS = 6`、`HashSet` `O(1)` 环路检测、双向对称被动容器守卫，区分 `ParentStep::RootEnd` 与 COM 失败 `ParentStep::Unavailable` 杜绝父节点读错掩盖外层对话框/按钮，同时解析 `CurrentAriaRole` 与 `CurrentLocalizedControlType` 跨语言识别 ARIA `alert`/`dialog`/`button`，区分 `UIADocument` 与外层交互控件，采用空属性缓存 `Client::with_identity_cache()` 仅做至多 3 次 `under_root_until` + 公共祖先 `CompareElements` 防 80ms 超时，并覆盖跨 PID Win32 密码编辑框校验）；**R2 `P1-1`**：新增可移植 `should_check_layered_text_overlay` 将 `Client::hit_matches` 扩展覆盖 `HitMatch::OtherElement | HitMatch::Unknown`（修复真实 VS Code / Electron 深层 `.view-line` > 16 层触及 Pass 1 上限返 `HitMatch::Unknown` 被跳过的问题），并在 `InputScope::check` 抽离 `try_layered_text_fallback` 同步对齐 >32 层（至 `UIA_TREE_RAW_MAX_DEPTH = 96`）深层 Monaco 前台指针点击验证且贯穿 1,500ms 统一截止时间至 `locate_exact_element_within`/`resolve_element_under_root_within`（普通控件仍严守 `PointerAncestry` 32 层红线），补齐 39 层深层 DOM 正负例、COM 父读错 fail-closed 与 `PointerAncestry` 回归单测。
  3. **`BUG-C1-03` + `AUDIT-010` `P1-2` / `P2-1`（P2 · `uia_walk/passive_text.rs`, `uia_walk.rs`, `uia_walk/scoped_root.rs`, `uia_walk/row_label_tests.rs`）**：在 `UIADocument` 无作用域遍历与 `resolve_scoped_root_bfs` 对称新增无名行容器（`UIAGroup`/`UIATreeItem`/`UIAListItem` 等无自身可访问名容器，排除 `UIADocument` 与命名容器）的可见（`offscreen == Some(false)`）非空 `UIAText` 标签保护（`PassiveTextDecision::KeepUnnamedRowLabel`）；**R2 `P1-2`**：抽离 `resolve_unnamed_row_container_id` 在 `uia_walk.rs` 与 `scoped_root.rs` 透明及非透明分支统一生效，确保非透明语义行容器（如展开文件夹下的子 `UIATreeItem`）及经无名透明外层 `.nav-files-container` 与 `<div class="tree-item-self">` 包装的 29 个兄弟行各获独立行配额，同时令已发射直接标签的行内嵌透明 div 沿用同一 ID 不得绕过单容器上限 `2`；**R2 `P2-1`**：将全局行标签上限收紧至 `UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES = 64` 并以 `queued_emitted_nodes` 全量计入已发射+全队列非透明待发射节点精确守卫 `UIA_TREE_ROW_LABEL_ELEMENT_RESERVE = 80` 配额预留（`384 - 80` / `512 - 80`），确保 48 正文 + 208 行后多层命名页脚容器及 64 个尾部页脚按钮 100% 存活；`row_label_tests.rs` 全面调用真实生产函数 `is_transparent_web_wrapper(...)` 并补齐外层无名透明列表包装、嵌套语义子行、嵌套透明防绕过、208 行后深层 64 页脚按钮全量存活与 `ScopedRootHost::budget()` 超时回归单测。
<!-- RWI_LAYER_B_WAVE_A_TICKETS_001_002 -->
## [PR #61 R5（`AUDIT-20261214-001` / `003` / `004` / `008` R5 整改提交，待终审复核与合流部署）：Layer B Wave A 缺陷离线实现与单测回归（`RWI-TICKET-20261214-001`、`RWI-TICKET-20261214-002`、`RWI-TICKET-20261214-005` + PR #60 2 P3）] `continuing_text` 保留锚点句柄实时复验恢复 `text_resized_in_place`、ViewBridge 三拓扑托管 XPC 面板窗口解耦与 `anchor_native` 贯通、写后 `a == b` 前景文档/几何 epoch 防绕过、全链 40ms 剩余预算钳制（2026-12-14，PR #61，branch `fix/rwi-wave-a-macos-tickets-001-002`）

- **状态与职责边界（离线实现与离线门禁完成；尚未合入 `main`、尚未热部署生产 `rwi-agent`、待合流部署后由 Layer B 实机复验 Wave A）**：基于最新 `origin/main`，零修改 `crates/rwi-windows/`、`Cargo.toml`/`Cargo.lock`，全程严格离线（0 热部署、0 桌面接触、0 微信接触、0 VM 唤醒），全部非债务文件 `<= 600` 行，`0` 架构违规。
- **核心纯 Rust 落地与 `AUDIT-20261214-001`/`003`/`004`/`008` R2–R5 全量闭环**：
  1. **`RWI-TICKET-20261214-001`（3 P1 + `001` P1-1 / P2-1）**：
     - **BUG-1（`rwi-core/src/semantic_focus.rs`, `semantic_focus/tests.rs`）**：对齐 macOS AppKit `NSTextView`（`AXTextArea`）合法缺失 `AXEnabled`（`None`），仅 `FocusPlatform::Macos` 且 `original.enabled == fresh.enabled` 非 `Some(false)` 放行（Windows UIA 仍强验 `Some(true)`；macOS 原生保留 `classify_enabled_attr_read` 拒 `-25204`/`Some(false)`）。
     - **BUG-3（`rwi-macos/src/native/hotkey.rs`）**：`triggers_secondary_fn_latch(keycode)` 将 `note_own_arrow_hid_post()` 扩展至全部 9 个锁存 `SecondaryFn` 的导航键（`115|116|117|119|121|123..=126`）。
     - **BUG-4（`rwi-macos/src/native/input/{foreground_hit.rs, foreground_hit_tests.rs, foreground_move.rs, anchor_native.rs}`, `occlusion.rs`）**：仅精确 `ax_error == -25208`（绝不含 `-25204`）进入受控兜底；先执行非安全控件与有界 `element_at_point` 分类，再紧邻返回前执行 `IsSecureEventInputEnabled` + `on_screen_windows()` + 零 `<2%` 豁免 CGWindowList 点遮挡 + `desktop_system_modals` + 最终 `foreground_state() == *expected`（P2-1）；遮挡诊断命中 5 字段微信/企业微信排除时保持 fail-closed 并脱敏 `occluding_window`/`occluding_pid`/`occluding_owner` 为 `null` 且标 `"redacted_excluded_app": true`（P1-1）。
  2. **`RWI-TICKET-20261214-002`（2 P1 + 3 P2 + PR #60 2 P3 + `001`/`003`/`004`/`008` 全量闭环）**：
     - **BUG-A2-5（`rwi-macos/src/native/{label_hit.rs, label_hit/layered_text.rs, input/continuation.rs, input/anchor_native.rs}`）**：仅限普通非安全可写未禁用 `AXTextArea` 与同 PID/同窗被动 `AXStaticText`/`AXGroup` 命中在 6 跳内共享编辑器局部容器（`AXGroup`/`AXScrollArea`/`AXLayoutArea`，排除整页 `AXWebArea`），且 `hit` 链上全部中间祖先均为被动容器（`passive_actions == true`，P1-2）；`type_text`/`press_key` 仍强验 `AXFocusedUIElement == original`；`label_hit.rs` 切换 `metadata::same_owning_window(node, window, owner) == Some(true)`（`004` P1-R3-NEW-1）。
     - **BUG-A2-6 & BUG-A2-1（`rwi-macos/src/native/metadata/{chromium_ax.rs, chromium_ax/settle.rs, chromium_ax_tests.rs}`, `metadata.rs`）**：`metadata.rs` 传入 CG `window` 在任何 AX IPC 之前执行统一 5 字段微信排除守卫（P1-3），新增 `ChromiumAxMode::GeckoBrowser`（`AXEnhancedUserInterface = true`）；冷启动 `settle_cold_activation` 入口与 sleep 后立检取消、按 `dispatch_budget` 钳制 sleep、取消不消耗重试次数也不写 `cold_activated_at`，且仅 `readback_active && window_has_materialized_children` 同时成立才缓存完全就绪（P2-2）。
     - **BUG-A2-7（`rwi-macos/src/native/semantic_focus/{post_write.rs, post_write_tests.rs, custody.rs, set_text.rs}`, `semantic_focus.rs`）**：仅 `set_text` 写后读回/settlement 容忍纯标题变更，强制校验 `AXDocument` 未变或非空连续标题（拒止空标题与无关文档/标签页切换）；`004` P2-R3-1 移除 `post_write_foreground_compatible` 中盲目 `if a == b { return true; }` 旁路，即使 `a == b` 也始终校验非 `Unknown` 连续 `DocumentIdentity` 且 `a.native_epoch` 强绑定 `ctx.guard_rect`（封堵伪造/几何漂移 `native_epoch` 复写）。
     - **BUG-2 & `AUDIT-20261214-008` `P1-R4-NEW-1`（`rwi-macos/src/native/{delegation.rs, native.rs, metadata/settled_hit.rs, objects.rs, objects/native.rs, input.rs, input/{continuation.rs, continuation/tests.rs, anchor_native.rs, anchor_native/tests.rs, foreground_click.rs, key_preparation.rs, text_effect.rs, move_pointer/tests.rs}}`）**：收紧托管 `NSRemoteView` 宿主角色（`004` P1-R3-NEW-2 纳入 `"AXSplitGroup"`，非对话框窗仍拒裸 `AXWindow`），校验 `xpc_hit` 有效、包含 `point` 且被 `host_hit`/`window` 边界包含；`004` P1-R3-NEW-1 将 `HostedPanelHit` 拆分为 `hosted_panel_verified: bool` 与 `verified_label_window: Option<Cf>`，通过 `classify_xpc_panel_window_topology` 完整支持 `DedicatedXpcWindow` / `HostBridgedWindow` / `ExactCrossPidParent` 三种 ViewBridge 拓扑且无关外窗仍 fail-closed；`004` P1-R3-NEW-2 将 `delegation::hosted_panel_hit_test` + `label_window_for_hit` + `validate_hosted_descendant(self.pid, focused_pid)` 贯通至 `anchor_native.rs` 默认点击/输入锚点路径；`004` P3-R3-1 在 `native.rs` 按 `probe_deadline.saturating_duration_since(Instant::now())` 钳制 `label_hit::equivalent` 剩余预算；`008` P1-R4-NEW-1 在 `objects/native.rs` 抽离 `revalidate_retained_element` 并由 `Sequence::pair`/`pair_with_final_guard` 透传 `continuing_hit: Option<&AxObject>` 至 `anchor_native.rs`，令 `Kind::Text` 后续批次直接对保留锚点句柄执行全量实时安全校验（50ms 超时/托管签名/非隐藏/同窗或父链/进程 epoch）而不比对旧几何哈希 ID，完整恢复原位扩高 `text_resized_in_place` 契约并补齐回归单测。
     - **PR #60 P3-1 & P3-2（`rwi-mcp/src/gateway/{tools.rs, image_delivery_tests.rs}`）**：Compact `snapshot` 与 Full `image` 分别独立阐明设备只读、`include_image=false`（省略内联图）与可选 `save_path`（Host 原子写盘，P3-2）；补齐 Unix `/private/tmp/shot.jpg` 断言。
- **离线验证状态（PR #61 R5 全量 10/10 双端离线门禁实测 PASS；尚未合流与热部署，实机 Wave A 复验待合流部署后执行）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全部非债务文件 `<= 600` 行）、`python3 -m unittest` **`34/34 OK`**、macOS 全量 `clippy -D warnings` `0` 告警、`rwi-agent --no-default-features` `clippy -D warnings` `0` 告警、Windows ARM64 与 x86_64 `xwin clippy -p rwi-core -p rwi-windows --all-targets -D warnings` 均 `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,692 passed, 0 failed, 11 ignored`**（70 suites）、`rwi-native-link --all-features --test catalog_budget` 离线 **`7/7 passed`**、`live_ui.test.mjs` **`69/69 passed`**。

<!-- RWI_ISSUE_63_WIN_STALE_KEY_LATCH -->
## [Track A Run 14 GitHub Issue #63（`RWI-TICKET-20261214-006` · P1）· 双端离线门禁通过，待实机复验] Windows `GetAsyncKeyState` 单普通键陈旧锁存空闲豁免与自身 `SendInput` 结转（对称 macOS PR #50，零伪造 `KEYUP`）（2026-12-14，branch `fix/issue-63-win-stale-key-latch`）

- **职责边界与验证阶段（仅改 `crates/rwi-windows/` 与本文档，零修改 `crates/rwi-macos/`、`rwi-core`、`rwi-agent`、`rwi-mcp`、`rwi-native-link`、`Cargo.toml`/`Cargo.lock`；严格离线开发与验证，未触碰任何 VM/实体机桌面或重启服务）**：基于 `origin/main @ f6152c996941`，针对 `win11-vm` 实战验收中捕获的 `VK_SPACE (32)` 在 `GetAsyncKeyState` 陈旧锁存导致 `press_hotkey` 与 `recover_input` 持续死锁 11 分 37 秒的问题（GitHub Issue #63），完成对称 macOS PR #50 的纯 Rust fail-closed 策略落地与离线回归验证；**实机部署与真机复验待 Track C 独立终审通过合流且 QA Wave C 结束后再统一部署至 `win11-vm` / `win-phys-x64` 执行**。
- **核心纯 Rust 落地与离线单测（`recovery_policy.rs`, `recovery_policy/tests.rs`, `desktop/activity.rs`, `input.rs`, `input/trajectory.rs`, `native/drag_between.rs`, `recovery.rs`, `lib.rs`）**：
  - 新增可移植策略模块与状态机 `recovery_policy.rs`（`STALE_VK_LATCH_IDLE_SECS = 10.0`、`idle_seconds_from_ticks`、`StaleLatchState`）：防 `LASTINPUTINFO.dwTime > GetTickCount64()` `u32` 下溢（`0..=250ms` 前倾钳位为 `0.0s`、`251ms..=1h` 异常未来时间戳拒为 `None`）；仅当 `GetAsyncKeyState(1..=254)` 严格仅报单一白名单普通键（排除鼠标/修饰/`VK_ESCAPE`/锁态/系统/IME/媒体及保留未定义键）、`GetLastInputInfo` 可读且有限，且满足原始空闲 `>= 10.0s` 或同会话同键已证陈旧且 `dwTime` 精确等于 RWI 自身紧邻完整 `SendInput` 的 `post_last_input_tick`（发送前先证连续性防中止拖拽/人类插手洗白，发送中检查 `<= 5000ms` 跨度与 `15s` 超期，区分 `KEYEVENTF_UNICODE` 与真实 `wVk`，中止拖拽 `release_left` 置 `allow_carry_over = false`）时放行，**严守绝不注入伪造 `KEYEVENTF_KEYUP`**；
  - `physical_input_clear` 与 `recovery::input_resources` 统一经单锁会话绑定的 `desktop::activity::evaluate_held_virtual_keys` 判定（`PairedDragSink::guard_point` 先验会话/端点身份再检物理输入），命中单一陈旧锁存普通键时放行并在 `recover_input` 回执诚实上报 `stale_latched_virtual_keys` / `stale_latched_virtual_key_names` / `waived_stale_virtual_key_count` / `idle_seconds`（保留 `input_sent: false`、`automatic_release_events: false`）；其余所有场景维持 `user_input_active` / `physical_input_active` fail-closed 拒绝；`recovery_policy/tests.rs` 补齐 `-1..=256` 全量枚举分区、前倾/未来时钟/回绕、自身 `SendInput` 连续性/精确 tick/中止拖拽/会话切换离线单测。

<!-- RWI_TICKET_20261214_003_WIN_QA_WAVE_B -->
## [Track C `RWI-TICKET-20261214-003` / `RWI-TICKET-20261214-006` Layer B 实机 QA Wave B 三项 Windows 稳健性修复与 `AUDIT-20261214-002` R2 整改（`QA-BUG-WIN-01` + `QA-BUG-WIN-02` + `QA-BUG-WIN-03`）· 双端离线门禁通过，待实机复验] `set_text` 结算超时结构化零持键证明免误围栏、未激活深层 `<iframe>` `ElementFromPoint` 同窗祖先命中防环分类、`focus_window` 零输入前台锁拒止与解绑审计（2026-12-14，PR #62，branch `fix/rwi-ticket-20261214-003-win-qa-wave-b`）

- **职责边界与验证阶段（仅改 `crates/rwi-windows/` 与本文档，零修改 `crates/rwi-macos/`、`rwi-core`、`rwi-agent`、`rwi-mcp`、`rwi-native-link`、`Cargo.toml`/`Cargo.lock`；严格离线收口，未触碰任何 VM/实体机桌面或重启服务）**：基于 `origin/main @ 576c7dd8b591`，针对 Layer B 实机 QA Wave B 在 `win-phys-x64 @ f75496212d82` 捕获的 3 项 Windows P2/P3 稳健性项与 `AUDIT-20261214-002`（`RWI-TICKET-20261214-006`）6 项整改意见完成纯 Rust 修复与双端离线回归验证（全部非债务 `.rs` 源文件实测 `<= 600` 行，`0` 架构违规）；**当前仅代表离线门禁与单测通过，实机部署与真机复验待 Track C 终审通过合流且 QA Wave C 结束后再统一部署至 `win-phys-x64` / `win11-vm` 执行**。
- **核心纯 Rust 落地与新增离线单测（含 R2 整改）**：
  1. **`QA-BUG-WIN-01`（P2 + `AUDIT-002` P2-2 · `set_text_settlement.rs`, `uia/actions/{text_focus,text_settlement,win32_text}.rs`, `uia/actions.rs`）**：抽离可移植 `set_text_unconfirmed_fault` 对齐 macOS `set_text.rs` 与 `rwi-agent` `fence.rs::set_text_no_held_input_proof` 契约，将 `IUIAutomationValuePattern::SetValue`（`S_OK` 后只读结算触发 `set_text_settlement_budget_expired` 等错误）包装为 `set_text_unconfirmed` 并携带完整 `version: 1`、`operation_kind: "set_text"`、`api: "IUIAutomationValuePattern::SetValue"`、`attribute: "UIAValue"`、`native_dispatch_count_{before,after}`、`held_input_resources: false`、`replay_allowed: false`、`initial_readback` 与原始 `readback_error`，避免 100% 遮挡后台 Chromium AXTree 节流超时被误围栏；同时抽离可移植 `remaining_text_probe_budget` 与 `context_changed_unless_aborted`，使 `verify_windows_text_context` 各返回路径（含 `probe_deadline == None` 初始快路径与 `desktop::record` / `CurrentIsEnabled()` / Win32 类检查后的早期返回）在降级为 `set_text_settlement_context_changed` 或返 `Ok(())` 前均复核 `checkpoint` 与活跃租约预算，保留已捕获的中止/租约故障；Win32 `WM_SETTEXT` 保留自身 API/属性绝不伪冒 `ValuePattern`；补齐证明字段、快路径取消/租约过期与 Win32 隔离离线单测。
  2. **`QA-BUG-WIN-02`（P2 + `AUDIT-002` P2-1 / P3-1 · `uia_ancestry.rs`, `uia_ancestry/hit_match_tests.rs`, `uia.rs`, `uia/observation.rs`）**：抽离可移植 `classify_hit_match`（Pass 1 采用含端点 `0..=HIT_DESCENDANT_MAX_STEPS` 即 `0..=16` 跳，Pass 2 上限 `HIT_ANCESTOR_MAX_STEPS = UIA_TREE_RAW_MAX_DEPTH = 96` 跳）接入 `Client::hit_matches`（仅作用于 `WindowFromPoint == w` 同窗命中路径，不改变既有异窗后台观测语义；对齐遍历 `UIA_TREE_MAX_DURATION_MS = 2500ms` 与单次 `400ms` 预算，每次正证返回、环路检测及 Pass 2 过渡前均复核取消与截止时间）：使用基于 `runtime_id` 的 `O(1)` `HashSet` 节点身份去重（不新增 `CompareElements` COM 调用，深层 96 跳比较次数严格 `O(N)`），且 Pass 1 非零跳 `Matched` 与 Pass 2 尚未触根的 `AncestorContainer` 返回前均验证残余父链无环可达根（阻断自环、`H -> T -> H` 双节点环与 18 跳长环/跨 Pass 环）；Desktop 根（`!hit_has_parent`）、同窗兄弟遮罩/模态（`HitMatch::OtherElement`）、窗口阻塞/离屏/越界、密码控件与深度/环路/超时/COM 失败均 fail-closed；拆出 `hit_match_tests.rs` 补齐自环、双节点环、18 跳长环、跨 Pass 环、15/16/17 跳边界与 `O(N)` 比较计数离线单测。
  3. **`QA-BUG-WIN-03`（P3 + `AUDIT-002` P1-1 / P2-3 · `window_ready_policy.rs`, `window_ready_policy/focus_tests.rs`, `native/foreground_ops.rs`）**：将 `focus_window_impl` 的 `native_call("windows_explicit_foreground")` 严格收窄至 Win32 `SetForegroundWindow` + RAII `ThreadInputAttach` 派发块内，二次 `AttachThreadInput` 升级前复核 `checkpoint` 与非零租约预算，并以 `rwi_core::operation::CleanupAudit` + 显式 `detach_failed` 标记经 `require_focus_cleanup_released` 区分归因：`AttachThreadInput(..., false)` 解绑失败返回 `Err(foreground_detach_uncertain)`，其他原生清理不确定返回 `Err(resource_release_uncertain)`（均 `held_input_resources: true`, `replay_allowed: false`，绝不进入轮询或发射干净回执）；抽离基于单调时钟 `elapsed()` 的可移植 `poll_focus_window_settle`（`set_ok=true` `1200ms` / `set_ok=false` `250ms`，`checkpoint_step` 先于 `session_ok`，且在命中目标接受 `Observed` 前复核 `checkpoint_step` 与非零 `dispatch_budget()`，将采样期间取消/租约到期收口为 `BudgetStopped`）与 `build_focus_window_activation`：保留真实 `focus_requests += 1` 计账与持久不可重放回执，前台锁拒止/超时/预算止步/用户活动/他窗夺焦返回显式非收敛态 `activation.state`（`settled: false`, `foreground_observed: false`, `input_sent: false`, `held_input_resources: false`, `goal_verified: false`；`bring_to_front_returned()` 仍为 `false`）；真实 `session_mismatch` 仍 fail-closed；补齐采样中取消/租约过期、双归因清理审计、慢探针与顺序离线单测。

<!-- RWI_RUN13_SNAPSHOT_SAVE_PATH_AND_FOREGROUND_CLICK -->
## [Track A Run 13 收口 PR #60（R2 `AUDIT-20261213-029` + R3 `AUDIT-20261213-030` / `RWI-TICKET-20261213-030` 全量闭环）：Issue #54（P1 · `RWI-PROP-20261213-007` Host 侧 `include_image=false` + 纯 Rust 原子 `save_path`）+ Issue #55（P2 · `RWI-TICKET-20261213-029` `ClickDeliveryOptions::ForegroundSystem` 对称补齐）] 慢采集后紧邻最终前台守卫、多击中断路由感知与派发后诚实错误、完整 PNG/JPEG 校验、去除写盘工具 `readOnlyHint: true` 与规范化 UNC 防线（2026-12-14，PR #60，branch `feat/rwi-run13-snapshot-save-path-and-foreground-click`）

- **职责边界（零修改 `crates/rwi-windows/`、`rwi-agent`、`Cargo.toml`/`Cargo.lock`；严格当前版本收口；0 微信接触；0 VM 唤醒）**：基于 PR #56 合后 `origin/main` `f75496212d82`，全量闭环 `AUDIT-20261213-029` 与 `AUDIT-20261213-030`（`computer.snapshot`/`image` 绝不标 `readOnlyHint: true`、`fs::canonicalize` 后规范化 UNC 拒止与 `format_saved_path` UNC 格式化、JPEG `SOF`/`SOS` 分量长度与非空熵流校验、Full 模式 `convenience.rs` 描述对齐），全部非债务文件 `<= 593` 行，`0` 架构违规，Compact `tools/list <= 40,960 B`、`targets_budget <= 16,384 B`。
- **核心纯 Rust 落地与 R2 整改闭环**：
  1. **Issue `#54`（`RWI-PROP-20261213-007` + `AUDIT-20261213-029` P1-3 / P2-1..3 / P3-1..2 · `crates/rwi-mcp/src/gateway/{image_delivery.rs, image_delivery/format_check.rs, image_delivery_tests.rs, repl.rs, tools.rs, convenience/{schema.rs, dispatch.rs, snapshot_encoding.rs, tests/snapshot_image_delivery.rs}}`, `gateway.rs`）**：
     - 在平台无关的 Host 侧 `rwi-mcp` 为 `computer.snapshot` 与 `computer.image` 新增向后兼容可选参数 `include_image: Option<bool>`（默认 `true`）与 `save_path: Option<String>`，并在转发至 `rwi-agent` 前彻底剥离（`rwi-agent` 零接触 Host 路径）；`cache.remember_view` 延后至 `image_delivery.apply` 成功且 `!result.is_error` 后提交（P2-3）。
     - `computer.snapshot` 在 `include_image == false && save_path == None` 时跳过远端 `computer.image` 编码并返 `artifact_id` + `image_included: false` + 零 `Content::image`；降级 AX 快照经 `apply_degraded` 遵守 `save_path` / `include_image=false`，落盘失败或无图时保留原 `observation_error`/`visual_read`/`operation` 并附加 `save_error`（P2-1）。
     - 纯 Rust 原子落盘（同目录 `.rwi-img-<pid>-<uuid>.tmp` + `create_new` + Unix `0o600` + RAII 清理 + `write_all` + `sync_all` + pre-rename 复检 + `rename`），`format_check.rs` 校验完整 PNG 块链（`IHDR`+`IDAT`+`IEND`）与 JPEG（`SOF`+`SOS`+`EOI`）并返 `saved_image`（Windows 剥离 `\\?\` 扩展前缀，P1-3 / P2-2）；fail-closed 拒止目录尾斜杠/`/.`/`\.`、相对路径/`..`/控制字符、UNC（`\\`/`//`）、Windows 保留设备名与 NTFS ADS、symlink、非普通文件、只读父目录、双端敏感目录（含 Windows `AppData/{Roaming,Local}/RealWorldInteraction` 与 `Startup`）及 `computer.js` `save_path`（`js_filesystem_disabled`）。
  2. **Issue `#55`（`RWI-TICKET-20261213-029` + `AUDIT-20261213-029` P1-1 / P1-2 / P3-2 · `crates/rwi-core/src/{click_delivery_options.rs, click_delivery_options/{touch_policy_tests.rs, foreground_tests.rs}, pointer_dispatch.rs}`, `crates/rwi-macos/src/{native/{input.rs, input/{continuation.rs, dispatch.rs, foreground_click.rs}, backend.rs}, background/skylight/appkit_click.rs, desktop/backend/click_capability_tests.rs}`, `crates/rwi-mcp/src/gateway/{convenience/{click.rs, tests/click_foreground.rs}, presentation/{targets_budget_tiers.rs, targets_budget_tests.rs}}`）**：
     - 对称扩展 `ClickDeliveryOptions::ForegroundSystem { expected_foreground, click_count (1..=3), modifiers }`，经 `pointer_click.foreground_system.{implemented, available}` 门控（Windows/未就绪端 fail-closed 返 `capability_unavailable`）；
     - 新增 `Sequence::pair_with_final_guard` 确保先完成慢 `read_input_batch_for_kind` + 锚点验证，再紧邻 `CGEventPost(HID)` 前执行 `foreground_move::guard`（P1-1）；`balanced_sequence_stopped_failure` 路由感知透传真实 API `"CGEventPost(HID)"` 绝不伪报 `"CGEventPostToPid"` 绕过代理围栏，且第 2/3 击命中 `user_active` 转为派发后专用错误 `click_interrupted_user_active`（`native_input_dispatched: true`, `partial_input_dispatched: true`, `replay_allowed: false`，P1-2）；
     - `targets_budget_tiers.rs` 纳入 `"foreground_system"` 保持 `<= 16 KiB`；对齐 `tools.rs` 与 `schema.rs` 注释（P3-2）。

<!-- RWI_DESKTOP_SYSTEM_MODALS_SHARED_AND_MACOS_P2 -->
## [当前版本收口 PR #56：`RWI-PROP-20261213-006` 跨屏 `desktop_system_modals` OS 模态雷达 + Win/Mac 5 项共享层契约对齐 + Mac P2（`RWI-TICKET-20261213-025`）+ `AUDIT-20261213-022` P3 + `AUDIT-20261213-024` R2 & `AUDIT-20261213-026` R3（4 P1 + 2 P2 + 1 P3）全量闭环 · 9/9 双端离线门禁全绿] 5 字段微信前置排除与 CG 缺省零标题脱敏、3 层单调合并防遮蔽、`omitted_sections` 闭环 16 KiB 边界、同窗校验 `pid` 回退与精确目标窗冷等待（2026-12-13，PR #56，branch `feat/rwi-desktop-system-modals-shared-and-macos-p2`）

- **职责边界（零修改 `crates/rwi-windows/`、`Cargo.toml`/`Cargo.lock`；严格当前版本收口，零混入 vNext 宽松化或 `rwi-text-v1`；仓内 Skills 仅更新源真相目录，绝不直写 `~/.config/magpie/` 或外部 Harness 目录）**：基于最新 `origin/main` `a0237d7`（含 PR #52 与 Windows PR #53：Windows 原生已在 `discover` Page-0 与 `observe`/`snapshot` 发射 `desktop_system_modals`，`computer.targets` `live_desktop_facts` 当前由 macOS 发射、Windows `Describe` 后续补齐），全量闭环 `AUDIT-20261213-024`（1 P0 + 4 P1 + 5 P2 + 2 P3）与 `AUDIT-20261213-026`（4 P1 + 2 P2 + 1 P3），全部非债务文件 `<= 597` 行，`0` 架构违规。
- **核心纯 Rust、部署工具与源 Skills 落地（含 R2/R3 全部阻断与非阻断收口）**：
  1. **`RWI-PROP-20261213-006` + `AUDIT-20261213-024`/`026` P0-1/P1-1..4/P2-1/P2-5/P3-2（`rwi-macos/src/{catalog.rs, catalog/tests.rs, desktop/backend.rs, native.rs, native/backend.rs, native/occlusion.rs, native/occlusion/chrome.rs, native/occlusion/desktop_modals.rs, native/occlusion/desktop_modals_tests.rs, native/occlusion_comprehensive_tests.rs}`, `rwi-agent/src/runtime/capabilities.rs`, `rwi-mcp/src/gateway/{convenience/snapshots.rs, convenience/tests/snapshots.rs, convenience/wait_for.rs, convenience/wait_for/polls.rs, presentation/targets_budget.rs, presentation/targets_budget_tiers.rs, presentation/targets_budget_tests.rs, presentation/targets_budget_modals_tests.rs}`, `integrations/codex/.../SKILL.md` ×4）**：
     - **P0-1 & `026` P1-4 安全红线**：`desktop_modals.rs` 在 `title_indicates_security_auth` 之前即执行 `owner_name`/`title`/`exec_path`/`localized`/`bundle_id` 5 字段微信/企业微信排除、同 UID 核验（仅核心 Apple 系统安全守护如 `SecurityAgent` UID 92 在 `EPERM` 下允许放行并严格脱敏 `title: None`），`elevated_security_title` 分支严格要求非空 CG `row.owner_name`（绝不回退 `localized` basename 或 `"unknown"`、绝不泄露原始标题），补齐 8 场景纯合成负例 + `SecurityAgent` EPERM 脱敏单测（`desktop_modals_tests.rs`）。
     - **`024` P1-1 & `026` P1-3 语义解耦与 3 层单调合并**：`occlusion.rs` 与 `snapshots.rs` 严格解耦跨屏建议雷达与目标阻塞态（仅实际遮挡或 `requires_human_action == true` 抬升 `system_modal_present: true`，副屏普通 `dismissible_os_dialog` 不阻断 `wait_for(unblocked)`）；`snapshots.rs` 全量扫描 3 层按 `window` 去重并保留更高严重度与优先排序（上限 8 条），杜绝首层 `[]` 或普通对话框遮蔽后层 `requires_human_action: true` 安全弹窗，补跨层遮蔽 + 真实 Windows `hwnd:`/`elevated_uipi_modal` + `eval_unblocked` 单测。
     - **`024` P1-2/P1-3 & `026` P1-1 双端 `12 KiB / 16 KiB` 预算闭环**：`catalog.rs::replace_with_modals` 仅在 `discover` Page-0 动态裁剪/保底省略（绝不写 `self.header`、0 `catalog_page_budget` 硬失败、游标后续页不重复携带，补 8 CJK 压力测试）；`targets_budget*.rs` 去除 `targets[*].capabilities` 重复副本并保留单份 `live_desktop_facts.values.desktop_system_modals`，Stage 1 在判 `<= budget` 前即计入 `omitted_sections`（+121 B）包装体积以防边界溢写（自动进 Stage 2 摘要对象并留 `details_pointer`，不牺牲故障键与 `version_drift_warnings`，补 3 机 × 8 CJK 及 `16,300..16,380 B` 精确边界单测）；`LiveChromeEnv::with_displays` 复用已枚举显示器（P3-2）。
     - **源 Skills 同步（`026` P2-1）**：4 份仓内源 `SKILL.md` 同步记录 Page-0、单份 `live_desktop_facts.values`（诚实标注 Windows `discover`+`snapshot` 现状与 `targets` 差异）与非阻塞/人工确认分级处置语义，合入 `main` 后交由 Magpie 主会话统一全 Harness 分发。
  2. **5 项双端共享层契约对齐 + `AUDIT-20261213-024`/`026` P1-2/P1-4/P2-2/P2-3/P3-1（`rwi-core/src/{lib.rs, checked_action.rs, engine_observation.rs, engine_observation_tests.rs, engine_window.rs, engine_window_tests.rs, set_text.rs}`, `rwi-macos/src/native/metadata/{window_geometry.rs, window_geometry/state_ops.rs}`, `rwi-agent/src/{executor.rs, runtime.rs}`, `rwi-mcp/src/gateway/convenience/{controls.rs, tests/controls.rs}`）**：
     - ① **帧级敏感缓存 & 计时修正（`024` P2-2 + `026` P3-1）**：`observe_with_options` 观测时提取 `uia.walk.details` 密码 ID 存入 `Snapshot.sensitive_element_ids`（`checked_action.rs` 复验同步继承，`snapshot_retention_ms` 包裹真实 `push_back`/淘汰循环），`resolve_action` 零实时 `capabilities()` IPC 判定 `sensitive_target_refused`，区分 `element_not_found`/`ambiguous_target` 与平台感知 `retained_metadata_pointer`（补 0 额外 `capabilities()` 计数断言）；
     - ② **真实 `pid` 回填与同窗校验（`024` P1-4 + `026` P1-2）**：macOS `resize_window_to` 与 `apply_window_state` 全 5 分支返回真实 `"pid": self.pid`；`engine_window.rs` 仅在 `detail["window"]` 匹配 `cached_scope.window`（或为空）时才回退 `cached_scope.pid`（绝不将旧窗 PID 拼接到新窗），拆出 `engine_window_tests.rs` 覆盖真实 macOS、Windows 同窗回退/去重、无缓存、跨窗不拼接与拒止；
     - ③ **锁外构造与无双重探测（`024` P2-3）**：`rwi-agent/src/runtime.rs` 将阻塞 `Describe`/`OpenContext` 卸载至 `tokio::task::spawn_blocking`，并通过 `Executor::with_targets(engine, targets)` 在 `self.contexts.lock()` 前构造并复用目录；
     - ④ `set_text.rs` 中性化跨端报错文案；`controls.rs` 纳入显式声明 `"UIAScroll"` 的 `UIAPane` 并为 `controls(query=...)` 支持 `"value"` 匹配。
  3. **Mac P2（`RWI-TICKET-20261213-025`）+ `AUDIT-20261213-024`/`026` P2-2/P2-4/P3-1 + `AUDIT-20261213-022` P3（`rwi-macos/src/native/{metadata/chromium_ax.rs, metadata/chromium_ax_tests.rs, metadata/window_geometry_policy.rs, activation.rs}`, `rwi-mcp/src/gateway/presentation/cache.rs`, `tools/{sync_rwi_macos_prod.py, test_sync_rwi_macos_prod.py}`）**：
     - `chromium_ax.rs` 严格绑定目标 `self.window` 并贯穿 `settle_deadline`（`026` P2-2：移除未匹配窗任意回退），拒止仅 3 交通灯（`AXButton` ×3）冷首帧提前短路并设 `600 ms` 回退等待；`activation.rs::focus_exact_window` 1000ms settle 循环重试瞬态 `-25204` 并在循环头与接受前复核 `deadline`；`cache.rs` 显式区分 `semantic_only.as_bool()`；`display_for_window` 守卫 `!rect.valid()`；`sync_rwi_macos_prod.py` `--verify-only`/`--dry-run` 互斥组与源根目录 symlink 防护。
- **全量 9/9 双端离线门禁实测（PASS · 0 `crates/rwi-windows/` 修改 · 0 微信接触 · 0 VM 唤醒）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`python3 -m unittest` **`34/34 OK`**、macOS 全量 `clippy -D warnings` `0` 告警、`rwi-agent` 无 fixture `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,643 passed, 0 failed, 11 ignored`**（70 suites）、`rwi-native-link --all-features --test catalog_budget` 离线 **`7/7 passed`**、`live_ui.test.mjs` **`69/69 passed`**。

<!-- RWI_AUDIT019_WIN_P1_MAXIMIZED_HUNG_AND_SYSTEM_MODALS -->
## [Track C `AUDIT-20261213-019` / `021` / `023`（R3 · `RWI-TICKET-20261213-027`）Windows 专属全量闭环（`RWI-TICKET-20261213-024` + `RWI-PROP-20261213-006` + `RWI-TICKET-20261213-025` + `AUDIT-20261213-012` P3 + `AUDIT-20261213-023` 2 P1 / 3 P2 / P3-1）· 8/8 双端离线门禁全绿] 单屏最大化 DWM 外溢安全钳制与 WGC 钳制原点 ROI 对齐、跨屏系统弹窗与遮挡同源零微信脱敏、`move_window` 派发后零误围栏 settle 收敛与 `ERROR_INVALID_WINDOW_HANDLE` `window_gone` 分类（2026-12-13，PR #53，branch `fix/audit019-win-p1-maximized-hung-modals`）

- **职责边界（100% 限于 `crates/rwi-windows/` 与本文档，零修改 `crates/rwi-macos/`、`rwi-core`、`rwi-agent`、`rwi-mcp`、`rwi-native-link`、`Cargo.toml`/`Cargo.lock`）**：基于最新 `origin/main` `3f49e3de`，与 Mac/共享主线完成 `desktop_system_modals` 同构 JSON 契约与共享层分工对齐，全部非债务文件 `<= 595` 行，`native.rs` 在 `700` 债务上限内，`0` 架构违规。
- **核心纯 Rust 落地与新增离线单测**：
  1. **`RWI-TICKET-20261213-024` + `AUDIT-20261213-021`/`023` P2-1 / P2-2 / P3-2（`capture_policy.rs`、`capture_policy/tests.rs`、`capture.rs`、`capture_wgc.rs`、`desktop.rs`、`native/{observation,visual,drag_between}.rs`、`live/native.rs`、`desktop/activity.rs`）**：① `resolve_single_monitor_capture_rect`（`MAX_MAXIMIZED_BORDER_OVERHANG_PX = 32`）补充归属屏宽高 `>= 50%` 覆盖守卫（P3-2），对真最大化窗口标准 DWM 边框外溢安全钳制至归属物理屏，非最大化/小窗带 `WS_MAXIMIZE` 跨边/真正跨屏均 fail-closed；② 透传 `dpi_virtualized_window(w)` 与已钳制全窗基准矩形 `clamped_window_rect` 至 `capture_wgc::capture_hwnd_rgb` → `capture_policy::convert_or_crop_wgc_bgra_with_policy`，DPI 虚拟化窗口恒走缩放裁剪且非虚拟化最大化负外溢窗口在 WGC 纹理等于钳制尺寸时按钳制原点计算 ROI，保证整帧裁剪与直接局部 ROI 逐像素一致（补 `capture_policy/tests.rs` 全量回归单测）。
  2. **`RWI-PROP-20261213-006` + `AUDIT-20261213-021`/`023` P1-2 / P1-3 / P1-4 / P2-2 / P2-3 / P3-1（`system_modal_policy.rs`、`system_modal_policy/{tests.rs, occlusion_tests.rs}`、`desktop/modals.rs`、`popup_policy.rs`、`native.rs`、`native/{observation,visual}.rs`、`live/native.rs`）**：① `resolve_non_host_owner` 严禁经 `sec.process_name` 复活 `ApplicationFrameHost.exe`；`classify_desktop_system_modal` 对 `owner_name == None`/未解析 UWP 仅放行 4 类精确原生安全类且强制省略未验 `title`，要求 `display.is_some()` 且 `>= 32×32`；桌面级 `capture_protected_modal` 收紧至原生安全类/已知 OS 安全进程/`Shell_Dialog`/`Shell_SystemDialog`/`TaskDialog`（消除 Zoom/Teams/Feishu 浮条及第三方 `#32770` + WDA 误报）；② 抽离纯 Rust `build_redacted_occlusion_entry` 令 `occluding_windows` 与 `desktop_system_modals` 共享同一套零微信红线脱敏（命中微信/企业微信保留 `window_occluded: true` 但输出匿名脱敏项 `window/pid/process_name/class/title: null, redacted_excluded_app: true`）与 `resolved_owner_name == None` 未验标题屏蔽（`occlusion_tests.rs` 离线序列化零泄漏回归）；③ `catalog_page_with_optional_modals` 基于 `rows[..1]` 动态预算与保底省略（`tests.rs` 补显式 `desktop_system_modals` 缺失断言）；④ `collect_from_records`/`collect_occlusion_and_modals`/`capture::occluding_windows` 全程返回 `Result` 透传协同中止。
  3. **`RWI-TICKET-20261213-025` + `AUDIT-20261213-021`/`023` P1-1 / P2-1 / P2-2 / P3-1（`window_ready_policy.rs`、`window_ready_policy/tests.rs`、`window_geometry_policy.rs`、`window_geometry_policy/tests.rs`、`native.rs`、`native/{semantic,foreground_ops,drag_between,window_ops}.rs`、`capture.rs`、`desktop.rs`、`desktop/activity.rs`）**：① 移除通用只读 `revalidate`/`window_local_revalidate_impl` 急切 `WM_NULL`，仅在写路径于 `grant`/`grant_deadline`/`grant.allows`/`require_uipi_compatible` 之后探测；`window_ready_policy` 将 `ERROR_ACCESS_DENIED (5)` 映射 `uipi_blocked`、`ERROR_INVALID_WINDOW_HANDLE (1400)` 映射 `window_gone`（补单测）；② 抽离可移植 `window_geometry_policy::poll_move_settle` 接入 `move_window_impl`：`SetWindowPos(..., SWP_ASYNCWINDOWPOS)` 成功后只读 settle 轮询遇 `dispatch_budget()` 耗尽或取消仅提前 `break` 永不抛错（杜绝把已成功移动误翻为 `uncertain` 围栏输入域），且 `settled` 一律由最终同身份 `after_rect` 计算（`after == null` 或回退恒 `settled: false`，补 5 场景离线单测）；③ `capture.rs::print_window_skip_reason` 接入 `checkpoint`/`native_call`/`dispatch_budget`/`SetLastError(0)`/`GetLastError()`；④ `desktop::displays()` 经 `sort_and_assign_display_ids` 按 `(!primary, device, x, y)` 确定性排序后分配 1-based `id`。
  4. **`AUDIT-20261213-012` 非阻断 P3 收口（`window_ready_policy/tests.rs`）**：补齐 `windows_after_responsive_probe` 探测后检查点失败与探测后 `grant_remaining_ms() == Some(0)` 优先返回 `input_grant_expired` 2 组离线单测。

<!-- RWI_AUDIT019_P1_DRAG_TARGETS_SETTEXT_DISPLAY2_GATEKEEPER -->
## [四端全量实机终审 `AUDIT-20261213-019` Mac/共享层全部 4 项 P1 阻断（`RWI-TICKET-20261213-020`–`023`）、`sync_rwi_macos_prod.py` Magpie 治理去越权与 `AUDIT-20261213-020` R2（1 P0 + 5 P1 + 3 P2/P3 · `RWI-TICKET-20261213-026`）全量闭环 · 9/9 双端离线门禁全绿] 单阶段 `semantic_only` `AXPress`（单租约原 `request_id`）、非 `AXWindow` 精确窗号拖拽放行、拆分 `pointer_anchor_facts`、退化 `pointer_click` `reason` 保留、`placement_confirmed` 门控与严格 `AXEnabled` 属性缺失分类（2026-12-13，PR #52，branch `fix/rwi-audit019-p1-drag-targets-settext-display2-gatekeeper`）

- **职责边界（零修改 `crates/rwi-windows/`、`Cargo.toml`/`Cargo.lock`，仅修改 `crates/rwi-macos/`、`crates/rwi-mcp/`、`tools/sync_rwi_macos_prod.py`、`tools/test_sync_rwi_macos_prod.py` 与本文档）**：基于 `origin/main` `b05aa51`（PR #51 合流基线），一次性收口 Track C `AUDIT-20261213-019` 全部 4 项 Mac/共享层 P1 阻断、Magpie 唯一 Skills 分发权治理校正，以及 `AUDIT-20261213-020` R2 全部 1 P0 + 5 P1 + 3 P2/P3 发现项；全部非债务文件 `<= 597` 行，`0` 架构违规。
- **核心纯 Rust 与工具治理落地（+10 项判别离线单测）**：
  1. **`RWI-TICKET-20261213-020` + `AUDIT-20261213-020` P1-1/P1-2（`rwi-macos/src/native/input/{continuation.rs, anchor_native.rs, anchor_native/hit_evidence.rs, input.rs, drag.rs, drag_between.rs}`）**：① `continuation.rs` 新增 `Kind::Drag` 映射 `Intent::Drag(_)`；`hit_evidence::require_canvas` 仅对拖拽且明确非 `AXWindow` 窗内控件（`role.is_some_and(|r| r != "AXWindow")`）并正证 `exact_window_number == true` 的 `application_hit` 放行 `AXSlider`/`AXGroup`/`AXWebArea`（`AXWindow`/`None`/窗号未证/普通像素点击/回退命中全部严格 fail-closed）；② 拆出 `pointer_anchor_facts`（`Kind::Pointer`）专供 `input.rs::dispatch_native_action` 完整保留 `AXSheet`/`AXDialog` 按钮标签 `label_hit::equivalent`，`drag_anchor_facts`（`Kind::Drag`）统一仅用于 `drag.rs` 与 `drag_between.rs`。
  2. **`RWI-TICKET-20261213-021` + `AUDIT-20261213-020` P1-3（`rwi-mcp/src/gateway/presentation/{targets.rs, targets_budget.rs, targets_budget_tiers.rs, targets_budget_tests.rs}`）**：将 `pointer_click` 及其 4 个实验路由纳入 Stage-0/Tier-1/Tier-3 压缩，**仅当支路明确健康（`available == Some(true)`）时剥离信息性 `"reason"`**，`available != Some(true)` 退化支路在 Tier-1 与 Tier-3 均完整保留原 `"reason"` 诊断；补齐 3 机 + `window_selected=true` + 附着子窗 `<= 16 KiB` 及真实 SPI 不可用退化回归单测。
  3. **`RWI-TICKET-20261213-022` + `AUDIT-20261213-020` P1-4/P1-5/P2-1（`rwi-macos/src/native/{semantic_focus.rs, semantic_focus/{probes.rs, set_text.rs, element_facts_tests.rs}, metadata.rs, metadata/{window_geometry.rs, window_geometry_policy.rs, window_geometry_policy_tests.rs}}`, `rwi-macos/src/{native.rs, desktop.rs, desktop/backend.rs, desktop/window_ops.rs}`）**：① `probes::classify_enabled_attr_read` 对 `enabled == None` 经 `ffi::attribute_is_absent` 严格区分 `-25205/-25212` 属性缺失（AppKit `NSTextView` 放行）与 `-25204` 超时/非布尔值/显式 `false`（fail-closed）；② `display_for_window` 统一用于绑定期 `bound_display_id` 与几何操作（单屏贴边放行、多屏跨界返回 `None` fail-closed），且 `move_window_op` 仅在 `placement_confirmed == true` 时更新 `bound_display_id`；`place_on_bind == false` 放行已绑 Display 2，`None`/漂移/`place_on_bind == true` 继续严格 fail-closed。
  4. **`RWI-TICKET-20261213-023` + `AUDIT-20261213-020` P0-1/P2-2/P3-1（`rwi-macos/src/native/backend.rs`, `rwi-mcp/src/gateway/{presentation/cache.rs, convenience/{dispatch.rs, click.rs}}`, `tools/{sync_rwi_macos_prod.py, test_sync_rwi_macos_prod.py}`）**：① 废除两阶段重试与派生键，改为 `backend.rs` 显式标 `semantic_only: true` + `Presentation::semantic_only_press_available` 单阶段只读预判（覆盖 Gatekeeper 与 `direct_sheet`），对满足 `semantic_only` 且唯一元素声明 `AXPress` 的普通元素点击，以**单租约、单次 `act_checked`、调用方原 `request_id`** 首跳直发 `AXPress`（底层 raw `act_checked` 保持 fail-closed）；② 彻底移除 `sync_rwi_macos_prod.py` 对 `~/.config/magpie/` 与外部 Harness `skills/` 目录的发现/写入逻辑，捕获源目录符号链接 `ValueError` 记入 `drifts`，并在 `--dry-run` 源 Skills 缺失/违规时返回非零退出码 `1`。
- **全量 9/9 双端离线门禁实测（PASS · 0 `crates/rwi-windows/` 修改 · 0 微信接触 · 0 VM 唤醒）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`python3 -m unittest` **`34/34 OK`**、macOS 全量 `clippy -D warnings` `0` 告警、`rwi-agent` 无 fixture `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,617 passed, 0 failed, 11 ignored`**（70 suites）、`rwi-native-link --all-features --test catalog_budget` **`7/7 passed`**、`live_ui.test.mjs` **`69/69 passed`**。

<!-- RWI_RUN12_TARGETS_BUDGET_SNAPSHOT_COMPAT_AND_AUDIT015_P2 -->
## [Track A Run 12 两项 P1（`RWI-TICKET-20261213-016` 三机全在线 `computer.targets` 16 KiB 预算回归 + `RWI-TICKET-20261213-017` 旧版 Agent `snapshot(format/quality)` 只读回退）、`AUDIT-20261213-015` 4 项 P2/P3 与 `AUDIT-20261213-016` R2（P1-1/P2-1..2/P3-1..3）全量闭环 · 9/9 双端离线门禁全绿] 局部限定 `executor_features` 静态文档键、退化态不折叠 `pointer_feedback`、Tier-4 预算压缩、旧版 `rwi-agent` 只读编码回退与拖拽中途真实 post-dispatch `user_active` 故障（2026-12-13，PR #51，branch `fix/rwi-run12-targets-budget-snapshot-compat-and-audit015-p2`）

- **职责边界（零修改 `crates/rwi-windows/`、`Cargo.toml`/`Cargo.lock`，仅修改 `crates/rwi-core/`、`crates/rwi-macos/`、`crates/rwi-mcp/` 与本文档）**：基于 `origin/main` `a80153d`（已合入 PR #50 并完成 Mac 生产锁步部署与 C1 复验），全量闭环 Track A Run 12 派发的 2 项 P1 工单、`AUDIT-20261213-015` 全部 4 项非阻塞 P2/P3 加固及 `AUDIT-20261213-016` R2 全部 P1-1（`RWI-TICKET-20261213-018`）、P2-1/P2-2（`RWI-TICKET-20261213-019`）与 P3-1..3；全部非债务文件 `<= 597` 行，`0` 架构违规。
- **核心纯 Rust 落地与新增离线单测（+7 项判别单测）**：
  1. **`RWI-TICKET-20261213-016` + `AUDIT-20261213-016` P2-1/P2-2/P3-1（`rwi-mcp/src/gateway/presentation/{targets_budget.rs, targets_budget_tiers.rs, targets_budget_tests.rs}`）**：① 保持全局 `is_fault_key` 对 `unavailable_error` 严格 fail-closed，新增限定于 `executor_features` 的 `executor_features_has_fault` 仅豁免静态元数据文档串 `unavailable_error`（修复 2,283 B 泄漏同时保留运行期故障键）；② 对 `runtime_status.pointer_feedback` 复用空闲折叠并显式拒绝对 `stopped == true`、`capture_state.resource_release_uncertain == true` 或 `capture_state.visibility_known == false` 的退化态折叠；③ 新增 Tier-4 预算回退压缩，仅在确认数组后将 `available_tools`/`selected_window_required_tools` 收敛为精确计数（保留非数组值、`restricted_or_unavailable`、设备/目标 ID、4/4 TCC、Win `token_privilege` 与 `version_drift_warnings`）；补齐三机全在线 `<= 16 KiB`、退化 `pointer_feedback` 保留、非数组保留与外部 `unavailable_error` 回归单测。
  2. **`RWI-TICKET-20261213-017` + P3-2（`rwi-mcp/src/gateway/convenience/{snapshot_encoding.rs, dispatch.rs}`, `convenience.rs`）**：在 `computer.snapshot` 的纯只读 `computer.image` 与降级 AX `computer.capture_visual` 两条路径接入 `call_preview_with_legacy_encoding_fallback`（内置 `is_readonly_preview_tool` 严格只读白名单守卫）：仅当调用方传入 `format`/`quality` 且旧版 `rwi-agent` 返回 `invalid_arguments` 明确报未知 `` `format` ``/`` `quality` `` 字段时无损省略编码字段重试至多一次，并透出 `encoding_fallback` 标注（零变异、非白名单/非编码错误绝不重试、保留 `version_drift_warnings` + 异步单测）。
  3. **`AUDIT-20261213-015` 4 项 P2/P3 + `AUDIT-20261213-016`/`017` R3 P1-1 & P3-3**：① P2-1 & P1-1（`rwi-macos/src/native/input/drag.rs`、`rwi-mcp/src/gateway/convenience/batch/text_steps.rs`）：`ForegroundHid` held `guard_point` 经 O(1) `seconds_since_hid_input()` 检出拖拽中途人类活动时返回专用 post-dispatch 错误码 **`drag_interrupted_user_active`**（并接入 `batch::hard_abort_code`，不落入 `FaultClass::UserActive` 注入；明确 `"native_input_dispatched": true`、`"partial_input_dispatched": true`、`"release_scheduled": true`、`"replay_allowed": false`，不含 `"without sending"` 或盲目重试引导 + 穿通 `annotate_fault`/`annotate_error_data` 端到端单测）；② P2-2 & P3-3（`rwi-macos/src/{recovery.rs, recovery_comprehensive_tests.rs}`）：保留 `pressed_keys: 0` 同时新增 `waived_stale_hid_key_count` 并补齐 `input_resources_receipt` 序列化单测；③ P3-1（`rwi-core/src/drag_delivery_options.rs`）：`ForegroundSystem::require_capability` 同步校验顶层 `pointer_drag.implemented == true`；④ P3-2（`rwi-core/src/device/catalog.rs`）：底层 `computer.act`/`act_checked` 补齐可选拖拽 `delivery` JSON 说明（0 B compact 影响）。
- **全量 9/9 双端离线门禁实测（PASS · 0 `crates/rwi-windows/` 修改 · 0 微信接触 · 0 VM 唤醒）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`python3 -m unittest` **`36/36 OK`**、macOS 全量 `clippy -D warnings` `0` 告警、`rwi-agent` 无 fixture `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,609 passed, 0 failed, 11 ignored`**（70 suites）、`rwi-native-link --all-features --test catalog_budget` **`7/7 passed`**、`live_ui.test.mjs` **`69/69 passed`**。

<!-- RWI_RUN11_MACOS_HID_LATCH_AND_CHROMIUM_DRAG -->
## [Track A Run 11 Mac 工单（`RWI-TICKET-20261213-001` HID 单普通键静默锁存死锁 + `OgnjenAdzic28/hush#486` Chromium/Electron 前台 HID 拖拽）与 `AUDIT-20261213-014` 3 项非阻塞 P3 闭环 · 全量双端离线门禁全绿] 持续静默 `>=10s` 单普通键只读识别（零合成释放）、opt-in `foreground_system` HID 拖拽与 `down_posted` 防误发 RAII 释放（2026-12-13，branch `feat/rwi-run11-macos-hid-latch-and-chromium-drag`）

- **职责边界（零修改 `crates/rwi-windows/`、`Cargo.toml`/`Cargo.lock`，仅修改 `crates/rwi-core/`、`crates/rwi-agent/`、`crates/rwi-macos/`、`crates/rwi-mcp/` 与本文档）**：基于 `origin/main` `3eaf439`（已合入 PR #49 并完成 Mac 生产锁步部署与 C1 复验），全量闭环 Track A Run 11 派发至 Mac 端的 P1 实战逃逸工单 **`RWI-TICKET-20261213-001`**、`OgnjenAdzic28/hush#486`（`macos:chromium_electron_drag:post_to_pid_zero_pressed_mouse_buttons`）以及 Track C `AUDIT-20261213-014` 全部 3 项非阻塞 P3 卫生项；全部非债务文件 `<= 600` 行，既有债务上限不变，`0` 架构违规。
- **核心纯 Rust 落地与新增离线单测（+7 项判别单测）**：
  1. **`RWI-TICKET-20261213-001`（P1 · `rwi-macos/src/{recovery_policy.rs, recovery.rs, recovery_comprehensive_tests.rs, activity.rs}`）**：① 抽离 `recovery_policy.rs`，仅当全表 `0` 鼠标键、`0` 阻断修饰键、`HIDSystemState` 仅单枚非修饰/非 Fn 普通键（`<= 126` 且排除 `54..=63`）、且持续 HID 静默 `>= 10.0s`（原始 `kCGEventKeyDown >= 10.0s` 或同键承接跨 RWI 自发 `press_hotkey`，人类按键/不可读/多键/修饰键/鼠标键恒 fail-closed）时，将其诚实记录为 `stale_hid_latched_keys` 而不再永久死锁 `computer.press_hotkey` 与 `computer.recover_input`（严守只读，永不注入任何 key-up）；② `native_input_resources_held` 诊断补充可读键名 `hid_key_names`、`hid_idle_seconds` / `hid_key_down_idle_seconds` 与面向附着窗口的 `computer.press_key` 引导。
  2. **`OgnjenAdzic28/hush#486`（`rwi-core/src/{drag_delivery_options.rs, lib.rs, engine_mutation.rs}`、`rwi-macos/src/{desktop.rs, native/input.rs, native/input/drag.rs}`、`rwi-mcp/src/gateway/{tools.rs, convenience.rs, convenience/schema.rs, convenience/drag.rs, convenience/batch/tests.rs}`）**：① 保持默认无抢焦后台 `CGEventPostToPid` 投递与原有无 `value` 线协议不变，在能力与描述中诚实披露其不更新全局 `NSEvent.pressedMouseButtons`；② 新增 `DragDeliveryOptions::ForegroundSystem { expected_foreground }`（`rwi-core::Engine::act_inner` 统一按 `pointer_drag.foreground_system.implemented` 门控，Windows 与旧后端自动 fail-closed 报 `capability_unavailable` 且零修改 `crates/rwi-windows/`），在 macOS 经 `foreground_move::guard` 验前景/单未旋转屏/空闲 HID/精确 AX 命中后走 `CGEventPost(HID)`（包装 `PostScope::HidAndCombined`）并在 `drag.rs` 引入 `down_posted` 守卫防止 primer 后、down 前失败误发多余 `LeftMouseUp`；精简 compact `tools/list` 描述以严格守住 `<= 40 KiB` 预算。
  3. **`AUDIT-20261213-014` 3 项非阻塞 P3 收口（`rwi-agent/src/runtime/live_image.rs`、`rwi-macos/src/native/metadata/chromium_ax_tests.rs`）**：① 收紧 `live_image.rs:4-5` `#[cfg(all(test, feature = "fixture"))]`，消除无 `--features fixture` 构建 `rwi-agent` 测试时的 dead-import 告警；② `chromium_ax_tests.rs` 补齐无租约回退精确 `stage == "macos_chromium_ax_action_ready"` 断言、真实 `operation::run` 取消调用 `wait_for_cold_action_readiness` 保留 `cold_activated_at` 断言，并将 75ms 短租约墙钟上界收紧至 `< 250ms`。
- **全量双端离线门禁实测（PASS · 0 `crates/rwi-windows/` 修改 · 0 微信接触 · 0 VM 唤醒）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`python3 -m unittest` **`36/36 OK`**、macOS 全量 `clippy -D warnings` `0` 告警、`rwi-agent` 无 fixture `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,601 passed, 0 failed, 11 ignored`**（70 suites，含 compact `tools/list <= 40 KiB` 回归通过）、`rwi-native-link --all-features --test catalog_budget` **`7/7 passed`**、`live_ui.test.mjs` **`69/69 passed`**。

<!-- RWI_WAVE11_MACOS_COLD_AX_GATE_AND_PLACEHOLDER -->
## [Wave 11 Mac 专属高 ROI 提案全量闭环（`RWI-PROP-20261213-001` 冷激活 Chromium/Electron 动作就绪门禁 + `RWI-PROP-20261213-003` 零额外 Mach IPC `AXPlaceholderValue` 回退）+ `AUDIT-20261213-011` P3 + `AUDIT-20261213-013` B1/P2-1/P3-1 · 全量 7/7 离线门禁全绿] 合作租约感知的 2.3s 可取消冷激活门禁、13 属性批量 AX 读取（绝不混入 `Element.value`）、`HostScopeCache` 未解析 5s 重试 TTL 与排序同 PID 窗口 ID 集合缓存键（2026-12-13，PR #49，branch `feat/wave11-macos-cold-ax-gate-and-placeholder`）

- **职责边界（100% 限于 `crates/rwi-macos/` 16 个文件与本文档，零修改 `crates/rwi-windows/`、`rwi-core`、`rwi-agent`、`rwi-mcp`、`rwi-native-link`、`Cargo.toml`/`Cargo.lock`）**：基于 `origin/main` `5d62a95`（已合入 PR #47 与 Win PR #48），全量闭环 Track B Run 9 Wave 11 派发至 Mac 端的全部 2 项纯 Rust 提案、`AUDIT-20261213-011` 2 项非阻塞 P3 与 `AUDIT-20261213-013` B1（`RWI-TICKET-20261213-014`）/ P2-1 / P3-1（`RWI-TICKET-20261213-015`），全部非债务文件 `<= 600` 行、`native.rs` 净缩减 3 行（`962/1020`）、`0` 架构违规。
- **核心纯 Rust 落地与新增离线单测（+5 组判别单测）**：
  1. **`RWI-PROP-20261213-001` + `AUDIT-20261213-013` B1 & P2-1（`chromium_ax.rs`、`chromium_ax_tests.rs`、`metadata.rs`、`input.rs`、`semantic_focus.rs`、`semantic_focus/set_text.rs`）**：在 `ActivationEntry` 仅对实际执行冷激活写入的 Chromium/Electron 进程记录 `cold_activated_at: Option<Instant>`（已激活暖进程与原生 AppKit/SwiftUI/Qt 保持 `None`，严格 0ms 开销）；导出 `wait_for_cold_action_readiness(pid, process)`，每轮睡眠前与返回 `Ok` 前均经 `live_dispatch_budget()` 校验 `rwi_core::operation::dispatch_budget()`（按 `remaining.min(poll_step).min(budget)` 严格钳制步长；仅 `dispatch_budget_unavailable` 回退 `checkpoint("macos_chromium_ax_action_ready")`；`lease_expired_during_dispatch` 与取消错误立即透传且**严保 `cold_activated_at` 不被清除**），完成等待后清除标记确保单进程终身至多生效一次；于 `dispatch_native_action`、`dispatch_set_text` 与 `dispatch_semantic_focus`（P2-1）三处写路径前置调用（零派发前取消、零重放、微信零触碰预检不变式完整保留）；拆出 `chromium_ax_tests.rs` 并补齐暖路径/分步等待/已过窗/取消中断/已过期租约零睡眠保留标记/短租约步长钳制/无租约回退回归单测。
  2. **`RWI-PROP-20261213-003`（`ax_batch.rs`、`ax_batch_tests.rs`、`native.rs`）**：将 `"AXPlaceholderValue"` 作为第 13 项加入 `BATCH_ATTR_NAMES` 复用既有单次 `AXUIElementCopyMultipleAttributeValues` Mach IPC（零额外 IPC；`AXValue`/`AXSelectedText`/`AXSelectedTextRange` 仍严禁进入批量列表），单属性回退路径仅在 `title`/`description`/`help` 全空时按需补读；新增 `resolve_description_fallback` 在 `name` 空白时按 `AXDescription -> AXHelp -> AXPlaceholderValue` 顺序取首项有界截断（`<= 64` 字符）写入 `Element.description`，**绝不混入 `Element.value`**，并补齐 13 槽解码、64 字符截断与优先级单测。
  3. **`AUDIT-20261213-011` 2 项 P3 收口（`live/host_scope.rs`、`live.rs`、`live/{presenter.rs, remote_companion.rs, companion.rs}`、`native/live_family.rs`、`native/live_family/owner_root_tests.rs`）**：① `State.host_scope` 升级为 `HostScopeCache { client_pid, app_pid, resolved_at }`，已解析 `Some(app_pid)` 永久缓存、未解析 `None` 经 5s `UNRESOLVED_RETRY_TTL` 自动重试并补单测；② `LiveFamilyCapture.empty_sheets_checked` 缓存键由同 PID 窗口计数升级为排序 `Vec<u32>` 窗口 ID 集合，防止同帧关一窗开一 Sheet 计数不变导致漏检并补单测。
- **全量 7/7 离线门禁实测（PASS · 0 `crates/rwi-windows/` 修改 · 0 微信接触 · 0 VM 唤醒）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,594 passed, 0 failed, 11 ignored`**（70 suites，基于 `5d62a95` 全量实测）、`live_ui.test.mjs` **`69/69 passed`**。

<!-- RWI_WAVE11_WIN_HUNG_GUARD_AND_TICKET009 -->
## [Wave 11 Windows 侧 `RWI-PROP-20261213-002`（`SendInput`/`hotkey_impl`/`drag_between` 派发前无响应窗口守卫）与 `AUDIT-20261213-007` C3（`RWI-TICKET-20261213-009`）闭环 · 6/6 双端离线门禁全绿] `IsHungAppWindow` + 有界 `150 ms` `WM_NULL` 派发前零入队守卫、Win32 密码发现阶段绝对 `deadline` 贯穿与容器 `rel=0` 边界防误报状态机（2026-12-13，branch `feat/wave11-win-hung-guard-and-ticket009`）

- **职责边界（仅修改 `crates/rwi-windows/` 10 个文件与状态文档，零修改 `rwi-core`/`rwi-agent`/`rwi-mcp`/`rwi-macos`/`rwi-native-link`）**：基于 `origin/main` `a90b11c`（含锁步合流的 PR #46 与 PR #45），闭环 Track B Run 9 Windows 高 ROI 提案 **`RWI-PROP-20261213-002`**（4.45/5，源自 `trycua/cua#9522`）及 Track C `AUDIT-20261213-007` C3 非阻塞工单 **`RWI-TICKET-20261213-009`**，全部非债务文件 `<= 600` 行，既有债务上限不变，0 架构违规。
- **核心纯 Rust 落地与离线单测**：
  1. **`RWI-PROP-20261213-002` + `AUDIT-20261213-010` B1/B2 & `RWI-TICKET-20261213-013`（`window_ready_policy.rs`、`desktop/activity.rs`、`input.rs`、`native/foreground_ops.rs`、`native/drag_between.rs`）**：① 在 `window_ready_policy.rs` 抽离可移植常量 `WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS = 150`、`WIN32_ERROR_TIMEOUT = 1460`、枚举 `ResponsiveProbe`（含 `WmNullTimeout`/`WmNullError` 区分）、纯组合器 `classify_window_responsiveness`、`check_window_responsive`（无响应严返 `window_unresponsive`，附实际有效 `timeout_ms`/`win32_error`/`probe`/`input_sent: false`/`replay_allowed: false`）与编排状态机 `run_window_responsive_probe` 并补齐前后租约/错误单测；② 在 `desktop/activity.rs` 实现 `ensure_window_responsive_within(w, window, grant_deadline)`：先按序校验 `checkpoint`、`grant_deadline` 与合作租约 `dispatch_budget()` 再调用 `IsHungAppWindow`，以三者最小值发送有界 `SendMessageTimeoutW(WM_NULL, SMTO_ABORTIFHUNG | SMTO_BLOCK)` 并经 `SetLastError(0)`/`GetLastError()` 捕获真实 Win32 错误，探针后复验 `checkpoint`、`dispatch_budget()` 与 `grant_deadline` 防租约/授权过期误报为 `window_unresponsive`；③ 接入 `input.rs::NativeSink::document_precondition()` 开头（仅 `self.first_batch`，先验 PID/纪元并完成响应探测，随后完整重跑 UIA `exact_input_scope()` 与无阻塞 `final_native_state()`）、`native/foreground_ops.rs::hotkey_impl`（`verify_ready` 纳入 `desktop::identity` 并在 `WM_NULL` 前后双向复验）及 `native/drag_between.rs::drag_surface_impl`（源/目标初始端点各一次），卡死窗口 0 事件入队直接拒止。
  2. **`RWI-TICKET-20261213-009`（`text_effect_policy.rs`、`text_effect_policy/tests.rs`、`uia.rs`、`uia/actions/win32_text.rs`）**：① `uia.rs` 新增 `Client::transaction_timeout()`，`win32_text.rs` 新增 RAII `ScopedUiaTxTimeout`（查询或下钳失败严格返回 `None` fail-closed；遵循 Windows `IUIAutomation2::SetTransactionTimeout` 50ms 系统下限并在 `Drop` 尝试还原旧值）；② 在 `text_effect_policy.rs` 抽离纯 Rust 发现状态机 `collect_win32_text_hwnd_candidates` 与 `win32_control_may_wrap_child_edit`（仅 `Edit=50004`/`Document=50030`/未知 `None` 查首子 `rel=0`，`Pane`/`Window`/`Group`/`Button` 等非文本容器跳过 `rel=0` 仅查自身与父 `rel=2`，消除首子为密码 `Edit` 的登录容器误判），`win32_text_hwnd_candidates_until` 将同一绝对 `deadline` 贯穿全部 COM 跳步与空候选末位校验（超时 fail-closed）；③ 拆出 `text_effect_policy/tests.rs` 补齐 7 场景发现状态机离线单测，并收窄下方 PR #45 条目措辞以明确区分离线/静态验证与合后真机验证（`C2`）。
- **验证与 VM 合规**：6/6 双端离线门禁（含 macOS + Win ARM64 + Win x86_64 三架构 `clippy -D warnings` 0 告警）与 Win11 ARM64 `release/rwi-agent.exe` 交叉编译通过（离线/静态核验；真机主流应用零误报兼容性验证与热部署待获准唤醒 `suspended` `Windows 11` VM 后随 `C2` 一并实测）。

<!-- RWI_TICKET_20261213_003_LIVE_SCOPE_AND_LATENCY -->
## [`AUDIT-20261213-002` P1 `RWI-TICKET-20261213-003` + `AUDIT-20261213-009` B1–B5（`RWI-TICKET-20261213-010`）& P2/P3（`RWI-TICKET-20261213-011`）闭环 · 全量 10/10 双端离线门禁全绿] Companion Live 默认 `RemoteOrBackground` 防本地前台侵入、macOS `NSPanel` 宿主/源 App 激活态绑定、独立 `live` 通道隔离、`AbortOnDrop` 防心跳泄漏与原生 Apple ImageIO JPEG q68 低延迟帧管线（2026-12-13，PR #47，branch `fix/rwi-ticket-20261213-003-live-scope-and-latency`）

- **职责边界（零修改 `crates/rwi-windows/`，仅修改 `crates/rwi-core/`、`crates/rwi-native-link/`、`crates/rwi-agent/`、`crates/rwi-macos/`、`crates/rwi-mcp/`、`integrations/codex/`、`tools/` 与本文档）**：基于 `origin/main` `a90b11c`（含双端已锁步合流的 PR #46 与 PR #45），全量闭环 `AUDIT-20261213-002` 派发的 P1 工单 `RWI-TICKET-20261213-003` 与 `AUDIT-20261213-009` 全部 5 项 P1 阻断（B1–B5，`RWI-TICKET-20261213-010`）及 4 项 P2/P3 收口（`RWI-TICKET-20261213-011`）。
- **核心纯 Rust 与工具/Skills 落地（全仓非债务文件 `<= 600` 行，`0` 架构违规）**：
  1. **防全局置顶侵入与宿主/源 App 激活态绑定（`rwi-native-link/src/device.rs`、`rwi-core/src/live.rs`、`rwi-mcp/src/gateway/{companion_live.rs, companion_live/config.rs, companion_live_tests.rs, native_live.rs, presence/component.rs}`、`rwi-macos/src/live/{host_scope.rs, live.rs, presenter.rs, remote_companion.rs, companion.rs}`）**：
     - 新增 `CompanionLiveScope`（默认 `RemoteOrBackground`，支持 `RemoteOnly` / `All` 及 `RWI_COMPANION_LIVE` / `RWI_COMPANION_LIVE_SCOPE` 覆盖）：默认仅在跨端远端操作或本地后台/被遮挡/虚拟屏窗口自动启用原生浮动 Companion Live，静默本地前台操作，且从远端切回本地前台时自动停止陈旧远端 relay；
     - `LiveOptions` 新增适配器专属 `host_client_pid`（`#[schemars(skip)]`）与 `pinned` 字段，并在网关 `native_live.rs` 与 `presence/component.rs` 严拒外部伪造（`host_view_reserved`，B5）；macOS `live/host_scope.rs` 全程包裹 `objc2::rc::autoreleasepool` 并按 `host_client_pid` 在 `State.host_scope` 缓存解析结果（零 5 FPS 重复查表与 ObjC 泄漏，B4），同时将本地 `source.pid` 纳入 `host_scope_visible`（切至本机被控 App 前台保持 Live 与完成动效可见，P2-2）。
  2. **10–20s 冻结与延迟止血 + B1/B2/B3/B5/P2-3 加固（`rwi-native-link/src/device/{client.rs, client/pool.rs}`、`rwi-agent/src/runtime/{companion_live.rs, companion_live_tests.rs, companion_live/remote.rs, live_image.rs}`、`rwi-core/src/live_image.rs`、`rwi-macos/src/{desktop.rs, live/{companion.rs, hud_render.rs, image.rs, view_gate.rs}, native/live_family.rs}`、`rwi-mcp/src/gateway/{companion_live/{relay.rs, relay_tests.rs}, live_ui.html, live_ui/image.rs}`、`tests/{live_ui.test.mjs, live_image_transport.rs}`）**：
     - **独立 `live` 通道与无锁快路径（B3 + B2 + B5）**：`rwi-native-link` 为 `computer.companion_live` / `computer.live_image` 分配独立 `live: Lane::new(2)`（并在 `retire_locked` 同步清理 `live.idle`），与 `control`（`Cancel`/`Describe`/`CloseContext`）完全隔离不互饿；`rwi-agent` 两处 `live_gate` 快路径在 `spawn_blocking` 内经 `check_context_open` 复验 `context.closed`；macOS `refresh_companion_deadline_native` 严守 `:window:cgwindow:<id>` 精确匹配（移除 `!contains(":window:")` 兜底，防 `bind_window` 切窗锁死旧窗，B2）；
     - **远端 relay `AbortOnDrop` 防心跳泄漏（B1）**：`relay.rs` 用 `AbortOnDrop` RAII 守卫包裹 1 Hz `renew_task` 并在每次 tick 复核当前活跃 `view_id`，外层任务 abort 时立即中止心跳（补 1.25s 零新增 `view_update` 回归单测）；
     - **原生 Apple ImageIO JPEG q68 与热路径缓存（P2-3）**：`validate_live_image_bytes` 统一支持 PNG/JPEG；`hud_render.rs` 无 HUD 直转 JPEG q68、有 HUD 单次合成直出 JPEG q68；`live_family.rs` 缓存 `LiveChromeEnv`（2500ms）与空 `live_sheets`（2000ms，并将同 PID 窗口数纳入缓存键确保新弹 Sheet 立即失效，P2-3）；`VIEW_LEASE` 1500ms→4000ms、`MAX_LIVE_IMAGE_AGE_MS` 2000ms→5000ms、`SOURCE_RECOVERY_DELAY` 1000ms→250ms、`live_image` 限流 250ms→120ms。
  3. **Skills 同步与部署脚本（P2-1，`integrations/codex/.../SKILL.md` ×4、`tools/sync_rwi_macos_prod.py`、`tools/test_sync_rwi_macos_prod.py`）**：4 份 Skills 同步记录 `RemoteOrBackground`、宿主激活态绑定与 JPEG Live 帧；`sync_rwi_macos_prod.py` 放行严格位于 `home` 内的合法符号链接且在 `sync_skills` 中保留 Magpie 管理的家目录内技能目录符号链接（`~/.gemini/config/skills/<skill> -> ~/.config/magpie/library/skills/<skill>`），继续严格拒止逃逸 `home` 外的符号链接（36/36 Python 单测全过）。
- **全量 10/10 双端离线门禁实测（PASS · 0 `crates/rwi-windows/` 修改 · 0 微信接触 · 0 VM 唤醒，P3-1）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`python3 -m unittest discover -s tools -p 'test_*.py'` **`36/36 OK`**、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`cargo test -p rwi-native-link --features legacy-workflow --locked --offline` **`138 passed, 0 failed`**、`cargo test -p rwi-native-link --all-features --test catalog_budget --locked --offline -- --skip actual_worker_schema_handshake_precedes_full_usable_ready_clock` **`7/7 passed, 0 failed`**、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,587 passed, 0 failed, 11 ignored`**（基于 `origin/main` `a90b11c` 全量实测）、`live_ui.test.mjs` **`69/69 passed`**。

<!-- RWI_TICKET_20261213_002_WIN_CATALOG_TTL_AND_PR41_P3 -->
## [`RWI-TICKET-20261213-002` Windows 侧只读目录 TTL 协同对齐（`90s` / `90_000 ms`）、`PR41-P3-001`/`PR41-P3-002` 与 `AUDIT-20261213-005`（`B1`/`B2` + `RWI-TICKET-20261213-006`）全量闭环 · 6/6 双端离线门禁全绿] 统一 `CATALOG_TTL = 90s`（保留 `ACTIVATION_CATALOG_TTL = 30s` 独立激活门禁）、首跳即过期 `deadline` 单测与全路径 Win32 `ES_PASSWORD`/`EM_GETPASSWORDCHAR` Fail-Closed 纵深防御（2026-12-13，branch `fix/rwi-ticket-20261213-002-win-catalog-ttl-and-p3`）

- **职责边界（仅修改 `crates/rwi-windows/` 14 个文件与状态文档，零修改 `rwi-core`/`rwi-agent`/`rwi-mcp`/`rwi-macos`/`rwi-native-link`）**：基于 `origin/main` `48aef71`（已含 PR #38/#40/#41/#42/#43/#44），响应 Track A Run 11 跨端协同工单 `RWI-TICKET-20261213-002`（已与 Mac 端明确对齐统一只读窗口目录 TTL 为 `90s` 并保留 `validate_activation` 独立 `30s` 门禁），顺手闭环 `AUDIT-20261211-011` 仅余的 2 项非阻断 P3（`PR41-P3-001`、`PR41-P3-002`），并全量整改 Track C `AUDIT-20261213-005` 检出的 `B1`/`B2`（`RWI-TICKET-20261213-005`）及读路径对称补齐 `RWI-TICKET-20261213-006`；全部非债务文件 `<= 600` 行，既有债务上限不变，0 架构违规。
- **跨 Crate 耦合核验（`B3` 协同合流门禁）**：逐行复核确认 `crates/rwi-native-link/src/orchestration/control.rs:618,700` 强校验 `value["catalog_ttl_ms"] == CATALOG_TTL_MS`（当前 `30_000`），且 `control.rs:297` 共用该常量控制预激活过期；已向 Mac + 共享层线程同步该耦合点（将 `control.rs:618` 只读目录升级至 `90_000` 并在 `:297` 保留独立 `30_000` 激活常量、对齐边界约定），PR #45 严禁早于 Mac PR 2 合入 `origin/main`，须待 Mac PR 2 同步对齐并获 Track C 终审放行后再协同合流。
- **核心纯 Rust 落地与离线单测**：
  1. **`RWI-TICKET-20261213-002`（`contract.rs`、`native.rs`、`native/selection.rs`、`native/attachment.rs`）**：在 `contract.rs` 抽离单一数据源常量 `CATALOG_TTL = 90s`、`CATALOG_TTL_MS = 90_000`、`ACTIVATION_CATALOG_TTL = 30s` 与纯函数 `catalog_is_expired`/`activation_catalog_is_expired`；`discover_with` 游标分页、`catalog_header.catalog_ttl_ms`、`bind_selected` 与 `resolve_discovered_window` 统一对齐 `90s`（覆盖高推理模型 35–90s 思考窗口，保持绑定瞬间实时 `desktop::record()` 全等身份复验与零重放不变），`validate_activation` 独立保持 `30s` 严格激活新鲜度并修正过时 `"within 10 seconds"` 报错文案；补齐 `40.2s`/`90s`/`90.001s` 与 `30s`/`30.001s` 双向边界单测。
  2. **`PR41-P3-001`（`uia_ancestry.rs`）**：新增 `walk_under_root_until_fails_immediately_when_deadline_already_expired_on_first_hop` 单测，验证首跳已过期 `deadline` 在 `0` 次 `is_root`/`parent_of` 调用下直接返回 `uia_ancestry_budget_expired`。
  3. **`PR41-P3-002` + `AUDIT-20261213-005` `B1`/`B2` + `RWI-TICKET-20261213-006`（`text_effect_policy.rs`、`uia/actions/win32_text.rs`、`uia/actions.rs`、`uia/actions/text_focus.rs`、`uia/value.rs`、`uia/observation.rs`、`uia.rs`、`uia/input.rs`）**：
     - **`B2`（实时 HWND 对称 + `GetWindowLongW` Fail-Closed + 有界 `EM_GETPASSWORDCHAR`）**：在 `win32_text.rs` 抽离单一实时候选解析器 `win32_text_hwnd_candidates`（仅使用 `CurrentNativeWindowHandle()` 并过滤空句柄，彻底消除 `CachedNativeWindowHandle` `Ok(HWND(0))` 盲区）供 `is_win32_password_edit_hwnd` 与 `native_win32_text_hwnd` 共用；`probe_win32_edit_sensitivity` 在 `GetWindowLongW(GWL_STYLE)` 前清零 `SetLastError(0)` 并在 `0 && GetLastError() != 0` 时按 fail-closed 拒止，同时叠加有界 `SendMessageTimeoutW(EM_GETPASSWORDCHAR, <= 50 ms)` 拦截运行时掩码字符与超时/失败；在 `text_effect_policy.rs` 抽离 `decode_win32_window_style`、`win32_edit_is_sensitive` 与 `any_win32_text_hwnd_is_sensitive` 并补齐全矩阵跨平台离线单测（离线/静态策略核验对无原生 `Edit`/`RichEdit*` HWND 控件零误报，主流 Windows 真机应用兼容性待合后部署实测）。
     - **`B1` + `RWI-TICKET-20261213-006`（读写与输入全路径统一接管）**：在 `uia/actions.rs::verify_actionable_element` 统一叠加 `|| is_win32_password_edit_hwnd(client, e, pid)`，覆盖 `set_text_execute` 主路径 `ValuePattern::SetValue`、`WM_SETTEXT`、`focus_element` 及全部 UIA 语义动作；同步接线至 `uia/actions/text_focus.rs::verify_windows_text_context`（且 `pre_ok == false` 时跳过 `CurrentValue` 回读）、`win32_text.rs::read_hwnd_text_once`、`uia/value.rs::bounded_document_value`（`observation.rs` 传入 `client/pid`）、`uia.rs::value_matches` 及 `uia/input.rs::InputScope::check` 键鼠双分支，彻底消除读写与输入路径策略割裂。
- **验证与 VM 合规**：6/6 双端离线门禁（含 macOS + Win ARM64 + Win x86_64 三端 `clippy -D warnings` 0 告警）、离线/静态独立盲审与 Win11 ARM64 `release/rwi-agent.exe` 交叉编译均通过（真机主流应用兼容性待合后部署实测）；本机 `Windows 11` Parallels VM 当前处于 `suspended` 状态，严守 `AGENTS.md` 不擅自唤醒，待双端合流且获准唤醒 VM 后执行实机热部署复验。
<!-- RWI_TICKET_20261213_002_004_BIND_REFRESH_TTL_HARDENING -->
## [`AUDIT-20261213-002` P1 `RWI-TICKET-20261213-002` + `AUDIT-20261213-004` P2/P3 `RWI-TICKET-20261213-004` + `AUDIT-20261213-006` B1–B4 & P2（`RWI-TICKET-20261213-007`/`008`）闭环 · 离线门禁全绿（默认 2,580 passed + `rwi-native-link --features legacy-workflow` 138 passed + `catalog_budget` 7/7 离线全绿 + Python 35/35）] `computer.bind_window` (`relation=Initial`) 同源只读 `selection_refresh`、Mac/共享层 90s 只读窗口目录 TTL（保留 30s 独立激活门禁及主干 Windows 30s 过渡兼容）、严格 `>` 边界统一、契约错误自愈引导、C1–C4/P2 加固、3 份规范 Skills 同步与 Rubric v1.16-2（2026-12-13，PR #46，branch `fix/rwi-ticket-20261213-002-004-bind-refresh-ttl-hardening`）

- **职责边界（仅修改 Mac + 共享层：`crates/rwi-core/`、`crates/rwi-macos/`、`crates/rwi-mcp/`、`crates/rwi-native-link/`、`integrations/codex/`、`tools/` 及治理/状态文档，零修改 `crates/rwi-windows/`）**：基于 `origin/main` `48aef71`（含 PR #44 与 PR #42），闭环 `RWI-TICKET-20261213-002`、`RWI-TICKET-20261213-004`（C1–C4 & P3）及 `AUDIT-20261213-006` 全部 4 项 P1 阻断（B1–B4）与 5 项 P2 加固项（`RWI-TICKET-20261213-007`/`008`），并与已获 `AUDIT-20261213-007` 放行的 Windows 端 PR #45 锁步待合流（`rwi-native-link` 过渡期同时支持 `90_000 ms` 与主干旧版 Windows `30_000 ms` 且拒止其他任意值，确保合入顺序任一时刻不破坏主干 Windows）。
- **核心纯 Rust 与工具/Skills 落地**：
  1. **`RWI-TICKET-20261213-002` + B1 + B2 + P2-#4 (`selection_refresh.rs`、`selection_refresh_tests.rs`、`invocation.rs`、`rwi-macos/src/catalog.rs`、`desktop.rs`、`registry_tests.rs`、`rwi-native-link/src/orchestration/control.rs`、`control_ttl_tests.rs`、`tests/catalog_budget.rs`、`rwi-core/src/lib.rs`、`catalog.rs`、`tools.rs`)**：
     - 泛化 `selection_refresh` 为 `invoke_or_refresh_selection`，为 `computer.bind_window`（严格限定 `relation == Initial`、零输入派发、同上下文 `(window, pid, native_epoch)` 精确等值校验）补齐同源只读 `catalog_expired` 自动刷新（`owned_popup` 等非 `Initial` 关系仍严格透传 `catalog_expired`），并为 `bind_window` 补工具感知文案与中性 `fresh_selection_attempted`/`tool` 字段（保留 `attach_window` 兼容键）。
     - macOS `catalog.rs` 导出单一常量 `CATALOG_TTL_MS = 90_000` 并由 `desktop.rs:372` `window_discovery.catalog_ttl_ms` 同源引用（补 `native_capabilities` 断言单测）；`rwi-native-link/src/orchestration/control.rs` 将 `push_at`/`finish_at`/`collect_catalog` 与独立激活门禁 `ACTIVATION_CATALOG_TTL_MS = 30_000` 全部统一为严格 `>`（`elapsed <= TTL` 有效、`elapsed > TTL` 过期），兼容当前 `90_000` 与主干 Windows 过渡期 `30_000`（`catalog_budget.rs` 7/7 离线用例补齐 `90.000/90.001s`、`30.000/30.001s` 与 `60_000` 拒止验证）。
     - 在 `WindowSelection`、`computer.bind_window` 描述及 `validation_error`（`invalid_arguments` `unknown field`）中显式提示仅传 `{window, pid, native_epoch, relation}`（剔除 `owner_name`/`title`/`bounds`）并引导独立窗口优先使用 `computer.attach_window`。
  2. **`RWI-TICKET-20261213-004` C1–C4 + B3 + B4 + P2-#1/#2/#3/#5**：
     - **C1 + B3 + P2-#1 (`tools/sync_rwi_macos_prod.py`、`tools/test_sync_rwi_macos_prod.py`)**：先完成 `RWI Agent.app` staging、签名、严格验签（`--strict --deep`）与证书 SHA-1 指纹核验、旧版归档，再通过 `atomic_swap_mcp_and_app` 联合事务替换 `rwi-mcp` 与 `RWI Agent.app`（任一步失败联合回滚两者，零分脑）；`--verify-only` 无法解析预期证书时严格 fail-closed 记入 `expected_cert_unavailable`；禁止 `installPath == ~/.claude/plugins` 并对全部 Harness 根防 symlink 越出 `home`（35/35 Python 单测通过）。
     - **C2 + P2-#2 (`crates/rwi-core/src/device/build_info.rs`)**：`git_shas_compatible` 对空串、空白及非法非 `7..=40` ASCII hex 串（如 `abc`/`abc`）全部 fail-closed（返回 `false`）并补单测。
     - **C3 + P2-#3 (`crates/rwi-core/build.rs`)**：仅对磁盘实际存在路径（`.git`/`commondir`/`HEAD`/存在松散 ref/`packed-refs` 或缺失松散 ref 时的已有父目录）输出 `cargo:rerun-if-changed`，消除 worktree 永久重编。
     - **C4 + P2-#5 (`crates/rwi-mcp/src/gateway/presentation/targets_budget.rs`、`version_drift.rs`)**：16 KiB 预算压力下两阶段压缩 `version_drift_warnings`（一阶去冗余文案 `message`/`remediation`，二阶截断超长 `agent_only_features`/`mcp_only_features` 数组与 `adapter_runtime.features` 并留 `details_pointer`），补 2 设备漂移与 40 元素超长特性数组 `<= 16 KiB` 回归单测。
     - **B4 + P3 + Rubric v1.16-2 (`integrations/codex/plugin/real-world-interaction/skills/{real-world-interaction,rwi-macos,rwi-windows}/SKILL.md`、`integrations/codex/skills/real-world-interaction/SKILL.md`、`docs/governance/independent-audit-rubric.md`、`tools.rs`)**：同步更新全部 3 份规范 Skills 与独立镜像反映 `bind_window` 四字段防呆、自动刷新与 90s TTL；补 compact `tools/list` 完整 JSON-RPC 封包 `<= 40 KiB` 断言单测；Rubric 合入 `v1.16-2` 条款。
- **全量离线门禁实测（PASS · 0 `crates/rwi-windows/` 修改 · 0 微信接触 · 0 VM 唤醒）**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`python3 -m unittest discover -s tools -p 'test_*.py'` **`35/35 OK`**、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`cargo test -p rwi-native-link --features legacy-workflow --locked --offline` **`138 passed, 0 failed`**、`cargo test -p rwi-native-link --all-features --test catalog_budget --locked --offline -- --skip actual_worker_schema_handshake_precedes_full_usable_ready_clock` **`7/7 passed, 0 failed`**（唯一跳过项依赖历史冻结 19-tool M3a worker）、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`2,580 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
  - 生产同步说明：按 `AUDIT-20261213-006` B4 要求，待 PR #46 获 Track C 复审放行并与 PR #45 锁步合入 `origin/main` 后，再在主仓重跑 `python3 tools/sync_rwi_macos_prod.py` 与 `--verify-only` 使本机生产二进制与 8 处 Harness Skills 精确对齐至合并后 `origin/main` SHA。

<!-- RWI_TICKET_20261213_001_VERSION_HANDSHAKE_SKILLS_SYNC -->
## [`AUDIT-20261213-001` P1 `RWI-TICKET-20261213-001` 闭环 · 6/6 双端离线门禁全绿、30/30 Python 单测通过、本机 Mac 生产二进制与 8 处 Harness Skills 原子锁步对齐 PASS] `rwi-mcp`↔`rwi-agent` 构建版本/短 SHA/特性握手与 `computer.targets` 漂移告警、全 3 份中英双语高命中 Skills + MCP 描述重写、单一原子同步校验脚本与 Rubric v1.16（2026-12-13，branch `fix/rwi-ticket-20261213-001-version-handshake-skills-sync`）

- **职责边界（零修改 `crates/rwi-windows/`，仅修改 `crates/rwi-core/`、`crates/rwi-agent/`、`crates/rwi-mcp/`、`integrations/codex/`、`tools/` 及治理/状态文档）**：基于 `origin/main` `0e359e9`（含已合入的 PR #40 `85ca08e` 与 PR #43 `0e359e9`），全量闭环 `AUDIT-20261213-001` 派发的 P1 工单 `RWI-TICKET-20261213-001`（含 Rubric **v1.16** `v1.16-1` 永久门禁）。
- **核心纯 Rust 落地与单测**：
  1. **构建版本/短 SHA/协议特性位同源嵌入与 `--version` CLI（`crates/rwi-core/build.rs`、`crates/rwi-core/src/device/build_info.rs`、`crates/rwi-agent/src/main.rs`、`crates/rwi-mcp/src/main.rs`）**：纯 Rust 无子进程读取 `.git/HEAD`（兼容 worktree `gitdir`/`commondir`/`packed-refs` 与 `RWI_BUILD_GIT_SHA` 覆盖）在编译期嵌入 12 位短 SHA 与 6 项协议/UX 特性位（`device_wire_v2`, `fault_classification_v1`, `snapshot_diff_last_v1`, `snapshot_element_budget_v1`, `snapshot_jpeg_q70_v1`, `targets_build_handshake_v1`）；双端二进制均支持 `--version`/`-V`。
  2. **`Describe` 握手暴露与 `computer.targets` 顶层漂移告警（`crates/rwi-agent/src/runtime/capabilities.rs`、`crates/rwi-mcp/src/gateway/version_drift.rs`、`gateway.rs` 551/600、`gateway/serve.rs` 55/600、`result_tests.rs`、`tests/gateway_stdio.rs`）**：`rwi-agent` 在 `Describe` 暴露 `build_info`，`rwi-mcp` 在 MCP `initialize` `serverInfo.version` 暴露 `+git.<sha>` 并在 `computer.targets` 暴露 `adapter_runtime` 与顶层受保护 `version_drift_warnings`（覆盖 `agent_missing_build_info`/`agent_ahead_of_mcp`/`mcp_ahead_of_agent`/`version_mismatch`/`git_sha_mismatch`/`protocol_version_mismatch`，经单测实证在 16 KiB 压缩与 `structured_summary_v1` 投影中严格保留；同步时省略 `version_drift_warnings` 零额外告警字节）。
  3. **全 3 份中英双语高命中 Skills + 动作导向 MCP 描述与 Schema 边界（`integrations/codex/plugin/real-world-interaction/skills/{real-world-interaction,rwi-macos,rwi-windows}/SKILL.md`、`integrations/codex/skills/real-world-interaction/SKILL.md`、`catalog.rs`、`convenience.rs`、`schema.rs`、`press_hotkey.rs`、`tools.rs`）**：全部 3 份 Skill frontmatter 重写为中英双语高频桌面动作触发词，正文对齐 JPEG q70 `1280px` 默认值、`diff_from="last"`、`max_element_bytes`、`limit(1..=128)`、`version_drift_warnings`、`diagnostic.classification` 三分法、SubAgent 隔离与 Wave 5–10 双端能力；`SnapshotArgs`/`ControlsArgs` Schema 显式标注 `limit` `1..=128` 与 `max_edge` `64..=2048` 范围。
  4. **单一原子部署与全端 Skills 同步校验脚本 + Rubric v1.16（`tools/sync_rwi_macos_prod.py`、`tools/test_sync_rwi_macos_prod.py`、[independent-audit-rubric.md](../governance/independent-audit-rubric.md)）**：一键原子构建/替换 `rwi-mcp`、构装并严签洁净 4 文件 `RWI Agent.app`（归档旧版防 LaunchServices 重复）、重启 launchd、原子同步 8 处 Harness Skills（Claude plugin cache / Claude local marketplace / Codex plugin cache / Gemini CLI / T3 Code / 2× Antigravity / Magpie Library，不碰无关 Skill），并以 `--verify-only` 输出 SHA-256 + `--version` 闭环报告。
- **6/6 双端离线门禁 + 30/30 Python 单测 + 生产原子对齐与活体 `rwi-mcp` 实证（PASS · 0 微信接触 · 0 VM 唤醒）**：
  - 离线门禁全绿：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`python3 -m unittest discover -s tools -p 'test_*.py'` **`30/30 OK`**、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`1,898 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
  - 本机原子部署与活体 `rwi-mcp` 实测：`python3 tools/sync_rwi_macos_prod.py` 与 `--verify-only` 均返回 `ok: true, drifts: []`（8/8 Harness × 3 份 Skill SHA-256 100% 匹配）；`RWI Agent.app` `codesign --verify --strict --deep` PASS（4 洁净文件、launchd `running`、`stderr 0 B`、4/4 macOS 27.3 TCC 全 `true`）；活体 `rwi-mcp` `tools/list` 已生效 `format`/`quality`/`max_element_bytes`/`diff_from`/`limit(1..=128)`，`computer.targets {}` `15,551 B <= 16 KiB`、`adapter_runtime` 与 `mac-host.state.build_info` 一致且无 `version_drift_warnings`、`input_domain_fenced=false`。（合并进 `origin/main` 后将再跑一次 `sync_rwi_macos_prod.py` 使生产二进制内嵌精确合流提交短 SHA。）

<!-- RWI_AUDIT_20261209_010_WIN_C2_P3_CLOSURE -->
## [`AUDIT-20261209-010` Windows 侧非阻断条件项 `C2`（`RWI-TICKET-20261209-015`）与 `P3-014..P3-017` 全量收口 · 6/6 双端离线门禁全绿、跨模型盲审 0 缺陷] 拖拽 `inserted == 0` 跳过合成 `LEFTUP`、`text_effect` 有界祖先遍历 `under_root_until`、`CreateProcessW` `vars_os()` 防 panic、语义写路径禁用窗对称守卫与 `ES_PASSWORD` 纵深防御（2026-12-11，branch `fix/audit-20261209-010-win-c2-p3`）

- **职责边界（仅修改 `crates/rwi-windows/` 14 个文件与状态文档，零修改 `rwi-core`/`rwi-agent`/`rwi-mcp`/`rwi-macos`/`rwi-native-link`）**：基于 `origin/main` `18b5ad6`（含 PR #37 `C1` `UIAScrollPattern` 围栏白名单与 Rubric v1.15），全量闭环 `AUDIT-20261209-010` 留存的 Windows 专属 `C2`（`RWI-TICKET-20261209-015`）全部 3 项及 `P3-014..P3-017` 全部 4 项，所有改动文件严格 `<= 593` 行，既有债务上限不变，零架构违规。
- **核心纯 Rust 落地与新增离线回归单测（+6 组离线用例）**：
  1. **`C2` · `RWI-TICKET-20261209-015`（#1 拖拽零插入跳过 `LEFTUP` · `input.rs`、`input/trajectory.rs`、`native/drag_between.rs`、`window_ready_policy.rs`）**：在 `NativeSink` 与 `PairedDragSink` 中显式追踪 `left_press_dispatched`（仅当 `press_left` 实际 `SendInput` 返回 `inserted > 0` 时置位）；当 `press_left` 前置于 `SendInput` 失败或 `inserted == 0` 时，`release_left` 通过 `should_release_drag_left(false)` 跳过合成 `MOUSEEVENTF_LEFTUP`；补齐基于 `rwi_core::input_trajectory::execute` 的 4 场景离线单测（前置失败、`inserted==0`、部分 `inserted==1`、全插后移动失败）。
  2. **`C2` · `RWI-TICKET-20261209-015`（#2 `text_effect` 有界祖先遍历 · `uia_ancestry.rs`、`uia.rs`、`uia/text_effect.rs`）**：抽离跨平台可测 `walk_under_root_until` 并新增 `Client::under_root_until(root, element, deadline)` 供 `uia/text_effect.rs` 透传 `Budget::deadline()`（取代硬编码 1,500 ms 循环）；`Budget::query` 将 `uia_ancestry_budget_expired` / 期限耗尽精确映射为 `UnknownReason::ReadbackBudgetExpired`（不再误归类为 `NativeIdentityChanged`）；补齐离线早停与取消/孤儿/深度边界单测。
  3. **`C2` · `RWI-TICKET-20261209-015`（#3 `vars_os()` 防 panic · `application_env.rs`）**：`current_sanitized_environment_block()` 改用 `std::env::vars_os()` + `build_sanitized_environment_block_os` 安全过滤非法 Unicode / Windows 孤立 UTF-16 代理项环境变量，杜绝 `std::env::vars()` 触发守护进程 panic；补齐双平台（Unix 非 UTF-8 / Windows 孤立 `0xD800`）离线单测。
  4. **`P3-014..P3-017` 全量收口**：① `P3-014`：更正本文档与 `REPORT.zh-CN.md` 中 `RWI-TICKET-20261208-013` 表述，并在 `native/semantic.rs` 的 `focus_element_impl`/`set_text_impl`/`select_window_local_impl` 第二次 `self.current()` 后补齐 `check_semantic_window_enabled` 实现 TOCTOU 对称；② `P3-015`：`input.rs` 两处 cleanup `SendInput(&releases)` 短写捕获独立 `release_win32_error`，`application_env.rs` 补大小写折叠排序（`Path < PATHEXT < ProgramData < PROGRAMFILES`）单测，`input_plan/keyboard.rs` 补 `LWin+L`/`RWin+L` 显式 `unsupported_chord` 单测；③ `P3-016`：`uia/actions/win32_text.rs` + `text_effect_policy.rs` + `uia/actions/text_focus.rs` 仅在元素具备同进程 `Edit`/`RichEdit*` `CurrentNativeWindowHandle` 时叠加 `GWL_STYLE & ES_PASSWORD` 纵深防御（带编译期 `ES_PASSWORD` 常量一致性断言，零影响 Chromium/Edge/WinUI 控件）；④ `P3-017`：`native/observation.rs` `control_channels.native_semantic.capabilities` 补齐 `"uia_scroll"`。
- **6/6 双端离线门禁（全绿）、跨模型盲审与 ARM64 交叉编译产物**：
  - `cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`live_ui.test.mjs` **`68/68 passed`**、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `cargo xwin clippy --cross-compiler clang --target aarch64-pc-windows-msvc -p rwi-windows -p rwi-agent --all-targets --locked --offline -- -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`1,858 passed, 0 failed, 11 ignored`**。
  - 跨模型盲审（`magpie-codex:codex/gpt-5.6-luna`, `high`）对本次 Windows 侧全部改动 0 缺陷。
  - Win11 ARM64 `release/rwi-agent.exe` 已基于 `18b5ad6` + 本分支交叉编译通过（`7,916,544 B`，SHA-256 `1c78da44b6935fdf80747a40e9cf20e31c4e2f06ac71f9d0ada72ea709bc74b1`）；因本机 `Windows 11` Parallels VM 当前处于 `suspended` 状态，严守 `AGENTS.md` 不擅自唤醒 VM，实机热部署待 VM 恢复后执行。

<!-- RWI_WAVE10_MACOS_AX_BATCH_CATALYST_KEYUP_AND_P2_P3 -->
## [Wave 10 Mac + 共享层闭环（`RWI-PROP-20261210-001` 单次批量 AX 读取 + `RWI-PROP-20261210-002` Mac Catalyst PID 组合键 `key-up` 剥离 `Command` + `AUDIT-20261209-010` `C1`/`RWI-TICKET-20261209-014` + `P3-013` + Rubric v1.15）· Mac 生产已原子重签重部署并完成 AppKit/Mac Catalyst 实机验收 PASS] 单次 `AXUIElementCopyMultipleAttributeValues` 批量非敏感属性读取、PID 定向 `Command` 组合键单次触发、共享围栏补列 `UIAScrollPattern` 与嵌套 Electron/CEF Helper 识别（2026-12-10，branch `feat/wave10-macos-ax-batch-catalyst-keyup`）

- **职责边界（仅修改 `crates/rwi-macos/`、`crates/rwi-agent/src/runtime/dispatch/fence.rs` 与治理/状态文档，零修改 `crates/rwi-windows/`、`rwi-core`、`rwi-mcp`）**：基于 `origin/main` `5916a67`（PR #36）一次性闭环 Track B Run 8 Wave 10 全部 2 项 Mac 高 ROI 纯 Rust 提案（`RWI-PROP-20261210-001` 4.66/5、`RWI-PROP-20261210-002` 4.37/5）、Track C `AUDIT-20261209-010` 共享层非阻断条件项 `C1`（`RWI-TICKET-20261209-014`）与 Rubric **v1.15** 升级，以及 `AUDIT-20261209-009` 顺手项 `P3-013`。
- **核心纯 Rust 落地与离线单测（全部改动/新增非债务文件 `<= 546` 行，`native.rs` 净缩减至 `965/1020`，0 架构违规）**：
  1. **`RWI-PROP-20261210-001`（`crates/rwi-macos/src/native/ax_batch.rs` 313、`ax_batch_tests.rs` 275、`native.rs` 965）**：① 新增独立子模块声明 Apple 公开 `AXUIElementCopyMultipleAttributeValues(options=0)` 与 `CFNullGetTypeID`，线程级缓存 12 项非敏感标量/几何属性键组（`AXRole`/`AXSubrole`/`AXPosition`/`AXSize`/`AXIdentifier`/`AXTitle`/`AXDescription`/`AXEnabled`/`AXHelp`/`AXSelected`/`AXExpanded`/`AXDisclosing`），**严禁包含 `AXValue`/`AXSelectedText`**（必须先完成 `TextClass::classify` 再由既有 `read_classified_value` 仅对 `readable()` 元素按需单读）；② 严格解码 `kAXValueTypeAXError (5)` 哨兵与 `kCFNull`（`-25205`/`-25212`/`kCFNull` 保留 `ReadStatus::absent` 与 Rubric v1.10 `AXExpanded -> AXDisclosing` 回退，`-25204`/`-25202`/`-25200` 及畸形哨兵/空指针严格 fail-closed 保留 `failed`），并在批量不受支持或输出异常时自动 fail-soft 回退至既有单属性读取（`-25202`/`-25211` 快速失败免多余 IPC）；③ 补齐离线原位内存 `AXValueCreate(5)`/`kCFNull` 判别单测、安全字段 0 `AXValue` 预读单测与回退编排单测。
  2. **`RWI-PROP-20261210-002`（`crates/rwi-macos/src/native/keyboard.rs` 546、`keyboard_tests.rs` 59、`input/key_preparation.rs` 116）**：在 `keyboard.rs` 新增 `pid_chord_key_events(key, flags)` 供 `key_preparation.rs` 两处 PID 定向组合键构造使用（保留 `key_events` 及 `F27`/`F28`/`F29` Unicode 契约零破坏）；`down` 保留全部 `flags`、`up` 仅剥离 `CGEventFlagCommand`（保留 `Shift`/`Alternate`/`Control`），根治 Mac Catalyst UIKit 丢弃带 `Command` 的 PID 定向 `key-up` 导致 `UIKeyCommand` 连发；补齐 `cmd+c`/`cmd+shift+]`/`ctrl+alt+shift+a`/`cmd+ctrl+alt+shift+f`/`enter` 离线单测。
  3. **`C1` (`RWI-TICKET-20261209-014`)、`P3-013` & Rubric v1.15（`crates/rwi-agent/src/runtime/dispatch/fence.rs` 280、`webkit_guard.rs` 416、`webkit_guard_tests.rs` 489、[independent-audit-rubric.md](../governance/independent-audit-rubric.md)）**：① `fence.rs::needs_input_fence` 在 `semantic_without_held_input` 白名单补列 `"UIAScrollPattern"` 并于 `windows_uia_fence_tests` 补正/反可判别回归单测；② `webkit_guard.rs::is_known_non_webkit_browser_executable` 改用 `.filter(...).any(...)` 遍历全部 `Contents` 祖先匹配外层 Electron/CEF Framework 并补嵌套 Helper 目录树单测；③ Rubric 升级至 **v1.15** 正式合入 `AUDIT-20261209-010` §4 两条永久门禁条款（`v1.15-1`、`v1.15-2`）。
- **6/6 双端离线门禁（全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `cargo xwin clippy --target aarch64-pc-windows-msvc -p rwi-windows --all-targets --all-features --locked --offline -- -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" cargo test --workspace --locked --offline` **`1,852 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
- **Mac 生产原子重部署与 macOS 27.3 AppKit + Mac Catalyst 实机复验（PASS · 严格 0 微信接触 · 0 VM 唤醒）**：
  - **生产二进制核验**：`rwi-mcp` SHA-256 `2103f60673f24860b54861b63a48c3865182cb4540f21d216e55f5a4a7d3df5f`；证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8`（`flags=0x10000(runtime)`）重签 `agent-mac-v1/RWI Agent.app` SHA-256 **`12a606a880ac1f4da450390039d9f4874b595cdbe5687d08e824e8d2685c8a5c`**（`codesign --verify --strict --deep` PASS，4 洁净文件 0 残留，launchd `PID 21292`，`stderr 0 B`，**4/4 macOS 27.3 TCC 全 `true`**，`computer.targets({})` `14,524–14,676 B <= 16 KiB`）。
  - **实机复验实证**：① 隔离 AppKit 窗口（`NSSecureTextField` + 明文 `NSTextField` + `NSCheckBox` + `Cmd+K`/`Cmd+Shift+]` 计数器）：批量 AX `snapshot`（`7 elems, 206.7 ms`）严守 `secret_leaked=false`（0 密码字段 `AXValue` 预读）、准确读回明文与复选框值；PID 定向 `cmd+k`（`cmd_k=1`）与 `cmd+shift+]`（`cmd_shift_rb=1`）均单次精准触发零回归；② Mac Catalyst（`Maps.app`）：批量 AX `snapshot` 连续三轮 `36–51 elems, 275.5–611.4 ms`，点击聚焦搜索框后经 PID 定向 `computer.press_key(key="cmd+n")` 实测 `dispatch=returned (273.6 ms), before=1 -> after=2, delta=1`（精准单次触发，零 `UIKeyCommand` 连发）；测后 0 残留测试进程、`input_domain_fenced=false`、`stderr 0 B`。

<!-- RWI_WAVE8_9_WINDOWS_UIASCROLL_TEXTEFFECT_CLOSURE -->
## [Wave 8 + Wave 9 Windows 11 ARM64 全量闭环（`RWI-PROP-20261209-002` `UIAScroll` + `RWI-PROP-20261209-003` `TextEffect` + `AUDIT-20261208-006`/`Track A` 5 项遗留工单）· Win11 ARM64 生产已部署并完成 5/5 实机验收 PASS] 后台纯 UIA `IUIAutomationScrollPattern` 零抢焦滚动、有界只读 UIA `TextEffect` 证据回读、`Win+L` 全别名拒止、禁用窗/弹窗守卫、`SendInput` 错误诊断与 `CreateProcessW` 洁净环境块（2026-12-09，branch `feat/wave8-9-windows-uiascroll-texteffect-hardening`）

- **职责边界（仅修改 `crates/rwi-windows/` 24 个文件与状态文档，零修改 `rwi-core`/`rwi-agent`/`rwi-mcp`/`rwi-macos`/`rwi-native-link`）**：基于 `origin/main` `279f8fa`（PR #35）一次性闭环 Windows 端全部 7 项待办（Wave 8 `RWI-PROP-20261209-002`、Wave 9 `RWI-PROP-20261209-003`、`RWI-TICKET-20261208-016`、`P3-003`、`RWI-TICKET-20261208-013`、`RWI-TICKET-20261208-014`、`RWI-TICKET-20261209-002`），全部新增/非债务文件 `<= 600` 行，既有债务文件保持在上限内（`native.rs` 675 `<= 700`、`application.rs` 1530 `<= 1627`），零架构违规。
- **核心纯 Rust 落地与离线单测**：
  1. **`RWI-PROP-20261209-002`（Wave 8 · `uia_scroll_policy.rs`、`uia.rs`、`uia_semantics.rs`、`uia/observation.rs`、`uia/actions.rs`、`uia/walk_ext.rs`、`native/capabilities.rs`、`native/semantic.rs`、`uia_walk/passive_text*.rs`）**：`CacheRequest` 零额外 COM IPC 缓存 `UIA_IsScrollPatternAvailablePropertyId`，`Element.actions` 通告 `"UIAScroll"`（保持 `PROP-006` 被动 `UIAText` 与透明包装跳层不变式），`(Some("UIAScroll"), Intent::Scroll)` 经 UIPI/根祖先/非密码/启用态/轴可滚性前置校验后执行单次原子 `pat.Scroll(horiz, vert)`，任何 HRESULT 失败严格 fail-closed 为 `native_action_unconfirmed` + `replay_allowed: false`（零 `SendInput` 回退、零跨意图替换）。
  2. **`RWI-PROP-20261209-003`（Wave 9 · `text_effect_policy.rs`、`uia/text_effect.rs`、`native.rs`、`native/attachment.rs`、`lib.rs`）**：落地 Windows `Intent::Text` 有界只读 `TextEffect` 证据回读（`GetFocusedElementBuildCache(&client.cache)` 单 IPC 归属查验、`classify_editable_and_writable` 严格密码/非明文拒止 `NotPlainField`、复用 `IUIAutomationTextPattern`/`IUIAutomationValuePattern` 双读漂移校验、`100 ms` prepare / `150 ms` readback 有界预算含最多 1 次 `25 ms` 只读 settle、零逐块轮询、零重放、零原文泄漏）；实机捕获初版 50 ms 预算在 60 次未缓存 COM IPC 下的边缘超时并完成缓存/句柄复用优化。
  3. **5 项 P2/P3 加固工单全量收口**：① `RWI-TICKET-20261208-016`（`input_plan/keyboard.rs`）：即使 `desktop_keys = true` 仍严拒 `Win+L`/`Windows+L`/`Super+L`/`Meta+L`/`Cmd+L`/`Win+Shift+l` 返回 `unsupported_chord`；② `P3-003`（`uia/actions/text_focus.rs`）：事务超时底线收口至 `Client::MIN_TRANSACTION_TIMEOUT_MS`；③ `RWI-TICKET-20261208-013`（`window_ready_policy.rs`、`native/foreground_ops.rs`、`native/semantic.rs`）：`hotkey_impl` 前置拒止 `!IsWindowEnabled` 及活跃 owned popup（附 `active_owned_popup` 诊断），`dispatch_native_action` 及语义写路径前置拒止 `!window.enabled`；④ `RWI-TICKET-20261208-014`（`input.rs`、`input/trajectory.rs`、`native/drag_between.rs`）：`SendInput` 短插入捕获 `SetLastError(0)`/`GetLastError()` 至 `win32_error`，`inserted == 0` 跳过冗余释放、`inserted > 0` 保持逆序释放不重放；⑤ `RWI-TICKET-20261209-002`（`application_env.rs`、`application.rs`）：`CreateProcessW` 改用显式白名单排序 UTF-16 环境块 + `CREATE_UNICODE_ENVIRONMENT`，剥离 `RWI_*`/代理/凭证环境变量。
- **6/6 双端离线门禁（全绿）与独立跨模型盲审（0 P0/P1）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、`live_ui.test.mjs` **`68/68 passed`**、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -p rwi-agent --all-targets --locked --offline -- -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`1,846 passed, 0 failed, 11 ignored`**；跨模型盲审（`magpie-codex:codex/gpt-5.6-luna`, `high`）0 P0 / 0 P1。
- **Win11 ARM64 生产热部署与 5/5 实机验收（PASS · 严格 0 微信接触 · 产物见 `outputs/validation/rwi-wave8-9-win11-acceptance-2026-12-09/`）**：
  - **生产二进制核验**：Mac Host `rwi-mcp` SHA-256 `2103f60673f24860b54861b63a48c3865182cb4540f21d216e55f5a4a7d3df5f`；Win11 ARM64 `rwi-agent.exe`（`7,899,136 B`，SHA-256 **`81c851458b83670fd238d03709a4a02baf2224c046730bc4237ebb3923a055cd`**，Session 1 `PID 2444`），`computer.targets({})` **`14,588 B <= 16 KiB`**（`over_budget: null`），`UIAScroll` 已通告。
  - **实机 5/5 实证**：① Check 2（`PROP-002`）：被前台 Notepad 遮挡的后台 Edge 经 `UIAScroll` 连续滚动 `SCROLL_Y: 0 -> 670 -> 710 -> 670`，非法水平轴前置严拒 `uia_scroll_axis_unavailable`，**0 抢焦**（前台 Notepad `PID 8868 / hwnd:190408` 不变）、**0 物理光标漂移**（Session 1 `[585, 201] -> [585, 201]`）；② Check 3（`PROP-003`）：Edge 明文追加（`14/14` `value_matches_expected`, `HELLO_WAVE9_OK`）、Edge 中段选区替换（`11/11` `value_matches_expected`, `PRE_NEW_SUF`）、Edge 密码框严拒（`PW_LEN:0`）与 Win11 Notepad `TextPattern` 单通道（`15/15` `value_matches_expected`, `>RWI_NOTEPAD_W9`）全绿且零原文泄漏；③ Check 4（`TICKET-016`）：`Win+L`/`Windows+L`/`Super+L`/`Meta+L`/`Cmd+L` 5/5 前置拒止 `unsupported_chord`；④ Check 5：测后 `leftover_apps=0, leftover_tasks=0, temp_exists=false`，3/3 WGC 截图 PIL `BAD=0` 并全部完成视觉核验。

<!-- RWI_AUDIT_20261209_008_WEBKIT_GUARD_FAIL_CLOSED -->
## [`AUDIT-20261209-008` 驳回全量整改闭环（`B1`/`RWI-TICKET-20261209-012`、`C1`/`RWI-TICKET-20261209-013`、`P3-012` 与 Rubric v1.14）· Mac 生产已原子重签重部署并完成隔离 `WKWebView`/AppKit 实机复验 PASS] 修复 `webkit_guard.rs` 不完整/超时/`AXParent` 缺失遍历 Fail-Open、RAII `Drop` 全路径超时还原、精准窗口边界收紧与异常 `Rect` fail-closed（2026-12-09，branch `fix/audit-20261209-008-webkit-guard-fail-closed`）

- **职责边界（仅修改 `crates/rwi-macos/` 与治理/状态文档，零修改 `rwi-core`/`rwi-mcp`/`crates/rwi-windows/`）**：基于 `origin/main` `81294f2`（PR #34，已被 Track C `AUDIT-20261209-008` 驳回并检出 `B1`/`C1`），全量闭环 `RWI-TICKET-20261209-012`（`B1`）、`RWI-TICKET-20261209-013`（`C1`）、`RWI-PROP-20261209-004`、`P3-012` 及 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.14** 升级。
- **核心纯 Rust 整改与离线单测（全部 6 个改动/新增 `.rs` 文件 `<= 492` 行，0 架构违规）**：
  1. **`B1` · `RWI-TICKET-20261209-012`（`set_text/webkit_guard.rs` 418、`set_text/webkit_guard_tests.rs` 437、`set_text/tests.rs` 291）**：① `AXParent` 缺失（`-25205`/`-25212`）与跨 PID/非 AX 均改为 `break` 落入不完整遍历兜底，绝不直接短路返 `NotWebArea`；② 兜底读取 `element_attrs`（及 `AXWebArea` 属性不可读时回退读取）使用独立 `0.05s` 超时，不再受已耗尽的 100ms 遍历 `deadline` 门控；③ `classify_incomplete_parent_walk` 在 `element_attrs.is_none()` 且非已知非 WebKit 浏览器（Chrome/Edge/Electron/Firefox）时严格返回 `WebAreaEngine::WebKit("incomplete_walk_unclassified_fail_closed")`；④ 拆出可注入 `ParentWalkOps` 的 `detect_webkit_web_area_with_ops` 并在 `webkit_guard_tests.rs` 补全 `Mail.app` 不可读属性、`AXParent` 缺失、遍历超时与跨 PID fail-closed 单测。
  2. **`C1` · `RWI-TICKET-20261209-013`（`set_text/webkit_guard.rs`, `set_text.rs` 492, `webkit_guard_tests.rs`）**：① 在 `detect_webkit_web_area_native` 入口增设 RAII `Drop` 守卫 `RestoreElementTimeout`（并在 `detect_webkit_web_area_with_ops` 出口同步还原），确保任意退出路径均无条件将共享 `sample.element.0` AX 超时还原至 `0.05s`，杜绝后续 `AXUIElementSetAttributeValue` 继承 1ms 残余超时触发假 `-25204`；② 传入 `&sample.window`，仅当 `CFEqual(parent.0, window.0) != 0` 或 `AXRole` 为 `"AXWindow" | "AXApplication"` 时才终止为 `NotWebArea`，移除 `"AXDialog" | "AXPopover" | "AXSheet"` 角色截断以防 HTML `<dialog>`/ARIA popover 绕过 WebKit 守卫，并补齐单测。
  3. **`P3-012` & Rubric v1.14（`occlusion/chrome.rs` 406、`occlusion/chrome_tests.rs` 458、[independent-audit-rubric.md](../governance/independent-audit-rubric.md)）**：`classify_nc_ax_node` 对显式模态子角色无子项节点仅放行有限非负 `0×0` 空壳为 `Skip`，对 `None` 及 `NaN`/`Infinity`/负宽高异常 `Rect` 严格返回 `NcNodeDecision::FailClosed` 并补单测；Rubric 升级至 **v1.14** 合入「AX 祖先遍历安全守卫与共享元素超时 RAII 还原门禁」。
- **6/6 双端离线门禁（全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `xwin clippy -p rwi-windows -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`1,835 passed, 0 failed, 11 ignored`**（`set_text::tests 9`, `webkit_guard_tests 3`, `chrome_tests 4`）、`live_ui.test.mjs` **`68/68 passed`**。
- **Mac 生产原子重部署与实机复验（PASS · 严格 0 微信接触 · 0 VM 唤醒 · `WAVE9_PASS elapsed_ms=5151.293`）**：
  - `rwi-mcp` SHA-256: `2103f60673f24860b54861b63a48c3865182cb4540f21d216e55f5a4a7d3df5f`；证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `agent-mac-v1/RWI Agent.app` SHA-256: **`c905bcd93faa5587e2d7d75fe57b30791618dc4f86b3d1e92e259a3eaa601463`**（`codesign --verify --strict --deep` PASS，4 洁净文件 0 残留，launchd `PID 25954`，`stderr 0 B`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - 隔离 `WKWebView` 双框未聚焦严拒 `webkit_set_text_requires_focus`（零跨框污染）+ 显式聚焦后替换成功、隔离 AppKit 双框未聚焦替换成功（零回归），测后 `CLEAN_ZERO_FIXTURE_PROCS=true`、`input_domain_fenced=false`。

<!-- RWI_WAVE9_MACOS_WEBKIT_SET_TEXT_GUARD_AND_P3 -->
## [初版 `81294f2` 中 `B1`/`C1` 缺陷已由上方 `AUDIT-20261209-008` 整改闭环修复] Wave 9 Mac 端 `RWI-PROP-20261209-004` + `AUDIT-20261209-006` 3 项 P3 初版（2026-12-09，PR #34 `81294f2`）

- **职责边界（仅修改 `crates/rwi-macos/` 与状态文档，零修改 `rwi-core`/`rwi-mcp`/`rwi-windows`）**：基于 `origin/main` `0059db9`（PR #33，`AUDIT-20261209-006 APPROVE 8/8 PASS`）闭环 Track B Run 7 高 ROI Mac 专属提案 **`RWI-PROP-20261209-004`**（`macos:webkit-safari-unfocused-set-text-wrong-field-guard`，4.35/5，源自 `AmrDab/clawdcursor#511` 并在本机 macOS 27.3 `WKWebView` 实机 100% 复现跨字段静默误写），并顺手收口 `AUDIT-20261209-006` 全部 3 项非阻断 P3（`P3-009` / `P3-010` / `P3-011`）。
- **核心纯 Rust 落地与离线单测（全部 10 个改动/新增 `.rs` 文件 `<= 584` 行，0 架构违规）**：
  1. **`RWI-PROP-20261209-004`（`ffi.rs` 584、`set_text.rs` 479、`set_text/webkit_guard.rs` 317、`set_text/tests.rs` 455）**：① `ffi.rs` 新增 `AXUIElementCopyAttributeNames` 声明，`webkit_guard.rs` 以严格 CoreFoundation 所有权平衡与上限 256 严格解码实现 `copy_attribute_names_strict`；② 基于 macOS 27.3 实机对比（Chromium/Electron `AXWebArea` 暴露 `ChromeAXNodeId`，WebKit `AXWebArea` 暴露 `AXPreventKeyboardDOMEventDispatch`/`AXCaretBrowsingEnabled`/`AXLayoutCount`/`AXPerformsOwnTextStitching`/`AXPostsOwnLiveRegionAnnouncements`/`AXChildrenInNavigationOrder`/`AXLinkUIElements`），在 `set_text.rs::require_eligibility` 与最终写前门控（含 TOCTOU 复读 `AXFocused`）中：已聚焦（`AXFocused == true`）走零回溯快路径；未聚焦或焦点未知时执行有界只读 `AXParent` 回溯（`<= 64` 跳 / `<= 100ms` / 每跳钳制超时并还原元素超时），对确认位于 WebKit/Safari/`WKWebView`（或不可判别的非 Chromium/Firefox `AXWebArea` / 截断 Web DOM）的目标在调用 `AXUIElementSetAttributeValue` 前严格 fail-closed 拒止返回 **`webkit_set_text_requires_focus`**（`native_setter_attempted: false`、`native_setter_attempts: 0`、`replay_allowed: false`，提示先显式调用 `computer.focus_element` 再重试，绝不隐式写 `AXFocused`），AppKit/SwiftUI/Chromium/Electron/Firefox 未聚焦 `set_text` 零回归；③ `set_text/tests.rs` 新增全矩阵离线判别单测（10 passed）。
  2. **`AUDIT-20261209-006` 全部 3 项非阻断 P3 收口（`chrome.rs` 398、`chrome_tests.rs` 413、`occlusion.rs` 574、`visual.rs` 371、`visual/tests.rs` 239、`live_family.rs` 521）**：① **`P3-009`**：`classify_nc_ax_node` 对 `rect == None` 的显式 `AXNotificationCenter*`/`AXDialog`/`AXSheet`/`AXPopover`/`AXSystemFloatingWindow` 节点不再静默 `Skip`，有子节点走 `Descend`、无子节点走 `NcNodeDecision::FailClosed`；② **`P3-010`**：新增 `remaining_ax_timeout` 将每个节点 `AXUIElementSetMessagingTimeout` 钳制在剩余预算内（`>= 1ms` 避免 `0.0` 重置 macOS 默认 6s），并在 `probe_notification_center_regions` 返回 `Some(regions)` 前补末位 `Instant::now() >= deadline` 检查；③ **`P3-011`**：导出 `occlusion::LiveChromeEnv` 与 `inspect_window_with_env`，拆出 `visual/tests.rs` 守住 `visual.rs <= 600` 行，并在 `live_visual_capture_with_additional` 单帧内复用同一 `LiveChromeEnv` 覆盖 root + sheets + additional sources，避免多层 Live 帧同帧重复查 `NotificationCenter` AX；补齐 `chrome_tests.rs`（4 passed）与 `visual::tests`（8 passed）。
- **6/6 双端离线门禁（全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS `clippy -D warnings` `0` 告警、Windows ARM64 `cargo xwin clippy --target aarch64-pc-windows-msvc -p rwi-windows --all-targets --all-features --locked --offline -- -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline` **`1,833 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
- **Mac 生产原子重部署与隔离 `WKWebView`/AppKit 双框实机复验（PASS · 严格 0 微信接触 · 0 VM 唤醒 · `CLEAN_ZERO_FIXTURE_PROCS=true`）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `2103f60673f24860b54861b63a48c3865182cb4540f21d216e55f5a4a7d3df5f`）+ 证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `agent-mac-v1/RWI Agent.app`（SHA-256 `f14e34c377709c11ea9583b9445c79ddc5956a17c164ea26c354f90b477affa2`，`codesign --verify --strict --deep` PASS，4 洁净文件 0 残留，launchd `PID 54105`，`stderr 0 B`，`targets` `14,000 B <= 16 KiB`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **实机双框复验实证（总耗时 `5,304.453 ms`）**：
    - **WebKit (`WKWebView` 双框 `name="init_name"` / `email="init_email"`)**：焦点位于 `email` 时对未聚焦 `name` 调 `computer.set_text` 严拒 **`webkit_set_text_requires_focus`**（`native_setter_attempted=false`, `replay_allowed=false`, `webkit_evidence="webkit_web_area_attributes"`），独立 DOM JS 回读证明 **`["init_name","init_email","email"]`**（零跨字段污染）；显式 `computer.focus_element(name)` 后再调 `computer.set_text` 成功（`observed_ax_replacement=true`），DOM 回读 **`["Alice_Focused_OK","init_email","name"]`**。
    - **AppKit (`NSTextField` 双框 `field_a="appkit_a"` / `field_b="appkit_b"`)**：焦点位于 `field_b` 时对未聚焦 `field_a` 调 `computer.set_text` 成功（`observed_ax_replacement=true`），独立回读 **`["AppKit_Unfocused_OK","appkit_b"]`**（原生 AppKit 零回归）；测后 `CLEAN_ZERO_FIXTURE_PROCS=true`、`input_domain_fenced=false`。

<!-- RWI_AUDIT_20261209_005_MACOS_CHROME_AX_BOUNDS -->
## [`AUDIT-20261209-005` 驳回全量整改与 `RWI-TICKET-20261209-009`/`010`/`011` 闭环 · Mac 生产已原子重签重部署并完成三向实机复验 PASS] 彻底移除 `kCGWindowMemoryUsage` 伪判别、拆分 `occlusion/chrome.rs` 落地 `<= 250ms` 有界只读 AX `NotificationCenter` 可见子区域精确裁剪、`MenuBarAgent`/`Dock` 活跃显示器全屏几何约束与 Rubric v1.13（2026-12-09，branch `fix/audit-20261209-005-macos-chrome-ax-bounds`）

- **职责边界（仅修改 `crates/rwi-macos/` 与治理/状态文档，零修改 `crates/rwi-windows/`）**：基于 `origin/main` `f95c245`（PR #32，已被 `AUDIT-20261209-005` 驳回并指出 `kCGWindowMemoryUsage` 在 macOS 27.3 全机恒为 `2448 B` 不可作渲染判别），一次性闭环全部 2 项 P1 阻断（`B1`/`RWI-TICKET-20261209-010`、`B2`/`RWI-TICKET-20261209-011`）、原始工单 `RWI-TICKET-20261209-009`、`C1`/`P3-008` 及 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.13** 升级。
- **核心纯 Rust 落地与模块拆分（`occlusion.rs` 564、`chrome.rs` 376、`tests.rs` 444、`chrome_tests.rs` 351，均 `<= 600` 行）**：
  1. **`B1` · `RWI-TICKET-20261209-010`（彻底移除 `kCGWindowMemoryUsage` + 有界只读 AX `NotificationCenter` 子区域精确裁剪 — `occlusion.rs`, `occlusion/chrome.rs`）**：① 完全移除 `OnScreenWindow.memory_bytes` 及 `kCGWindowMemoryUsage` 伪判别与相关假前提单测；② 对核验过内核 `libc::proc_pidpath`（`/System/Library/CoreServices/NotificationCenter.app/Contents/MacOS/NotificationCenter`）+ `owner_name` + `layer == 23` + 宿主标题 + 活跃显示器全屏几何的宿主壳，执行 `<= 250ms` 有界短超时只读 AX 探针（按 `_AXUIElementGetWindow == Some(window_id)` 精准锚定，跳过透明 `AXHostingView`/`AXScrollArea`/`0×0` 空包装层，精确提取 `AXNotificationCenterAlert` 等可见卡片矩形）：空闲返回 0 区域放行、可见卡片仅按精确子矩形参与遮挡判定（中心/左侧无重叠窗口放行、横幅下窗口严报遮挡）、任何 AX 故障/超时/未授权/未匹配窗口一律 fail-closed 保留完整全屏壳。
  2. **`B2` · `RWI-TICKET-20261209-011`（`MenuBarAgent`/`Dock` 活跃显示器全屏几何边界约束与高层窄条 fail-closed）**：`matches_active_display_fullscreen` 要求匹配 `CGDisplay::active_displays()` 活跃显示器完整全屏几何（活跃显示器列表为空亦 fail-closed），严格拦截局部 Dock 栏 `(300,1080,1200×80)` 与局部 `MenuBarAgent` 浮层 `(1200,39,320×420)`；`classify_interruption` 对 `layer >= 20` 且源窗口达标的外部高层窗在窄条重叠时亦维持 `DismissibleOsDialog` fail-closed。
  3. **`C1` / `P3-008`（独立模块、单次调用按 PID 缓存、一致性与边界单测 — `occlusion/chrome.rs`, `occlusion/chrome_tests.rs`）**：`LiveChromeEnv` 单次调用内按 PID 缓存 `proc_pidpath`、一次拉取 `active_display_rects()`、按 `(pid, window_id)` 缓存 AX 裁剪结果；校验 `owner_name` 与内核路径一致防 PID 复用；补齐 `chrome_tests.rs` 全矩阵单测（含空闲壳、可见横幅重叠/不重叠、AX 失败 fail-closed、非全屏 Dock/浮层、伪造路径、`proc_pidpath` 边界与 `owner_name` 失配）。
  4. **Rubric v1.13（[independent-audit-rubric.md](../governance/independent-audit-rubric.md)）**：Pillar 3 & Pillar 8 正式写入「macOS 系统透明壳豁免实机属性核验、禁止 `kCGWindowMemoryUsage` 伪判别与三向实机验真门禁」。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS & Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,831 passed, 0 failed, 11 ignored`**（`occlusion::tests 7 passed`, `chrome_tests 3 passed`）、`live_ui.test.mjs` **`68/68 passed`**。
- **Mac 生产原子重部署与 macOS 27.3 三向实机复验（PASS · 严格 0 微信接触 · 0 VM 唤醒 · `CLEAN_ZERO_FIXTURE_PROCS=true`）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `2103f60673f24860b54861b63a48c3865182cb4540f21d216e55f5a4a7d3df5f`）与证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `agent-mac-v1/RWI Agent.app`（SHA-256 `dae3739be6e2df6b7bd317498cfa35f61cb67e52303dde69bbe5312b66e44d3e`，`codesign --verify --strict --deep` PASS，4 文件 0 残留，launchd `PID 98586`，`stderr 0 B`，**4/4 macOS 27.3 TCC 全 `true`**，`computer.targets` `15,771 B <= 16 KiB`）。
  - **三向实机复验实证（实机在线 `Notification Centre PID 848 layer=23` 正渲染真实可见横幅 `AXNotificationCenterAlert [1440, 47, 344×90]`）**：
    - **Test A（无重叠区 `[120, 120, 600×420]`）**：`snapshot` `window_occluded=false, system_modal_present=false`；`wait_for(unblocked)` **`matched=true, blocked=false, window_occluded=false, system_modal_present=false, input_sent=false`**；
    - **Test B（真实横幅正下方 `[1420, 38, 360×172]`）**：`snapshot` 精准裁剪出 **`occluding_windows[0].bounds = [1440, 47, 344, 90]`**（非全屏 `1800×1169`），`window_occluded=true, system_modal_present=true, primary_class=dismissible_os_dialog`；`wait_for(unblocked)` 严格拒止返回 **`wait_condition_timeout`**（`input_sent=false`）；
    - **Test C（对抗性外部 `layer=26` 无标题浮层 `[800, 300, 300×200]` 覆盖目标窗 `[600, 200, 600×400]`）**：`snapshot` 报 `window_occluded=true, system_modal_present=true, primary_class=dismissible_os_dialog`，`wait_for(unblocked)` 严格超时拒止；测后 `matching_windows=0`、`input_domain_fenced=false`。

<!-- RWI_TICKET_20261209_009_MACOS_SYSTEM_CHROME_OCCLUSION -->
## [历史已由上方 `AUDIT-20261209-005` 整改取代] PR #32 初版 `RWI-TICKET-20261209-009` 实现（2026-12-09，`f95c245`，已于 `AUDIT-20261209-005` 驳回：其中基于 `kCGWindowMemoryUsage` 的判别假设已被实机证伪并彻底移除，由上方有界只读 AX 子区域裁剪与活跃显示器全屏几何边界约束取代）

<!-- RWI_AUDIT_20261209_003_C1_UIA_SCROLL_CONTAINERS -->
## [`AUDIT-20261209-003` C1 条件收口（`RWI-TICKET-20261209-008` + Rubric v1.12）· Mac `rwi-mcp` 生产已原子部署并复验 PASS] Windows 原生滚动容器角色（`UIAList`/`UIADataGrid`/`UIATree`/`UIATable`）通告 `"UIAScroll"` 准入投影与 12 KiB 装饰噪声预算守卫（2026-12-09，branch `fix/audit-20261209-003-c1-uia-scroll-containers`）

- **职责边界（零修改 `crates/rwi-windows/`）**：基于 `origin/main` `bb12b25`（PR #30，`AUDIT-20261209-003 APPROVE_WITH_CONDITIONS`）彻底收口共享层条件 **C1（`RWI-TICKET-20261209-008`）** 与 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.12** 升级（`RWI-PROP-20261209-002` 的 Mac + 共享层侧 100% 闭环，仅余 Windows 侧 C2 待 Win 端合流 `IUIAutomationScrollPattern`）。
- **核心落地与离线单测（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-TICKET-20261209-008`（`rwi-mcp/src/gateway/convenience/{controls.rs, tests/controls.rs}`）**：新增 `uia_scrollable_container` 准入谓词，使通告 `"UIAScroll"` 的 Windows 原生滚动容器角色（`UIAList`/`UIADataGrid`/`UIATree`/`UIATable`，不依赖生产 `Element` 不存在的 `control_type` 字段）通过 `eligible_control` 投影并在 `snapshot`/`controls` 保留 `"UIAScroll"`；未通告 `"UIAScroll"` 的静态容器及 80 项装饰性 `UIAImage`/`UIAText`/`UIAPane`（含 `["UIAScroll","UIAScrollIntoView"]`）仍严格过滤以守住 12 KiB 显示预算；新增 `uia_scrollable_containers_qualify_with_uia_scroll_without_breaking_12_kib_budget` 覆盖 `compact_controls`、`control_page` 与 `< 12 KiB` 断言。
  2. **Rubric v1.12（[independent-audit-rubric.md](../governance/independent-audit-rubric.md)）**：Pillar 2 正式写入「容器级原生动作（`UIAScroll`）与子项装饰动作（`UIAScrollIntoView`）投影资格区分门禁」。
- **6/6 双端离线门禁与 Mac 生产复验（PASS · 严格 0 微信接触 · 0 VM 唤醒）**：
  - 6/6 离线门禁全绿：`fmt` PASS、`check_architecture.py` `0` 违规、macOS & Windows ARM64 `xwin clippy -D warnings` `0` 告警、`T3CODE_THREAD_ID="thread:delegated-task:test" cargo test --workspace --locked --offline` **`1,828 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
  - Mac 生产核验：`rwi-mcp` 已原子部署（SHA-256 `9b2cddb79aba0f758f9bc62a992cd0520a8b31ab122e4e7dc802fe365117da47`），`agent-mac-v1/RWI Agent.app` 维持已验签名版本（SHA-256 `2754733fd77da278da43191b55c7eb6faf54ef6cb5586e03cf75ab0bbe38a8de`，`codesign --verify --strict --deep` PASS，launchd `PID 54747`，`stderr 0 B`）；实机复验 `tools/list` 全量 `55 tools / 91,617 B` vs compact `24 tools / 37,222 B <= 40 KiB`，`computer.targets({"device_id":"mac-host"})` `13,992 B <= 16 KiB`、`unlocked`、4/4 macOS 27.3 TCC 全 `true`、`input_domain_fenced=false`。

<!-- RWI_WAVE8_MAC_SHARED_UIA_SCROLL_CONTRACT_AND_P3 -->
## [Wave 8 Mac + 共享层闭环（`RWI-PROP-20261209-002` `UIAScroll` 共享契约与噪声预算守卫 + `AUDIT-20261209-002` 全部 3 项非阻断 P3）· Mac 生产已原子重部署并完成 macOS 27.3 实机复验 PASS · 共享契约已向 Win 端就绪] `Intent::Scroll` 原生 `"UIAScroll"` 后台语义滚动绑定与跨意图防替换、`controls.rs` 滚动噪声过滤、`windows.rs` relay 超时加固与 compact `wait_for` 契约对齐（2026-12-09，branch `feat/wave8-mac-shared-uia-scroll-contract-and-p3`）

- **职责边界（零修改 `crates/rwi-windows/`）**：基于 `origin/main` `8d2ba4b`（PR #29，`AUDIT-20261209-002 APPROVE 8/8 PASS`）闭环 Track B Run 6 高 ROI 提案 `RWI-PROP-20261209-002`（`windows-core:uia-scroll-pattern-background-scroll`，4.65/5）的 Mac + 共享层（`rwi-core` + `rwi-mcp`）契约与预算守卫，同步顺手收口 `AUDIT-20261209-002` 全部 3 项非阻断 P3（`P3-005` / `P3-006` / `P3-007`）；Windows 端实施已由 Track B 登记至 `work/governance/dispatch-queue-win.md`，待共享层合流后直接接入 `IUIAutomationScrollPattern`；Windows ARM64 `xwin clippy -D warnings` 保持 0 告警。
- **核心纯 Rust 落地与可判别离线单测（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-PROP-20261209-002` — `rwi-core` 共享契约（`rwi-core/src/{scroll_options.rs, lib.rs, checked_action.rs, engine_mutation.rs, checked_action/native_action_tests.rs}`）**：① 导出统一常量 `NATIVE_SCROLL_ACTION = "UIAScroll"`；② `checked_action.rs` 在 `Intent::Scroll` 仅当后端 `capabilities()["native_semantic_actions"]` 显式通告 `"UIAScroll"` **且** 观测快照中唯一目标元素通告 `"UIAScroll"` 时，校验 `ScrollDelta::parse(value, 2000)` 并绑定 `native_action = Some("UIAScroll")`（经 `action_revision(Some("UIAScroll"))` 豁免指针 `visible`/`occluded` 漂移，同时保持 `enabled != Some(false)`、语义字段与 `point` 复核及持久不重放）；③ `lib.rs` `Intent::validate` 严拒 `Intent::Click` 携带 `"UIAScroll"`（`native_action_mismatch`），`engine_mutation.rs` 严禁 `"UIAScroll"` 引用跨意图派发 `Click`/`Text` 或非法 `ScrollDelta`，且未通告 `"UIAScroll"` 的后端/元素（含 macOS `CGEvent` 滚轮与 Windows 前景像素滚动）维持 `native_action = None` 零回归；④ 新增全矩阵离线单测覆盖遮挡态垂直/水平滚动、去重不重放、跨意图替换拒止、缺能力/缺动作/禁用/复核掉动作 fail-closed 及可见指针滚动兼容。
  2. **`RWI-PROP-20261209-002` — `rwi-mcp` 噪声预算守卫（`rwi-mcp/src/gateway/convenience/{controls.rs, tests/controls.rs}`）**：将 `"UIAScroll"` 纳入 `standard_action` 白名单并在 `qualifying_action` 中参照 `UIAScrollIntoView` 同步排除，确保仅暴露 `"UIAScroll"`/`"UIAScrollIntoView"` 的装饰性 `UIAImage`/`UIAText`/`UIAPane` 不挤占 12 KiB 控件预算，而具交互角色的 `UIADocument`（Chromium/Edge/Electron/WebView2）或含主动作的自定义控件完整保留 `"UIAScroll"` 动作列表并补离线单测。
  3. **`AUDIT-20261209-002` 全部 3 项非阻断 P3 收口**：① `P3-005`（`rwi-macos/src/native/metadata/windows.rs`）：在 `AXFocusedWindow`/`AXMainWindow`/`AXFocusedUIElement`/`AXTopLevelUIElement` relay 候选探测前补有限 `AXUIElementSetMessagingTimeout(..., 0.25)`；② `P3-006`（`rwi-mcp/src/gateway/convenience/wait_for/unblocked_tests.rs`）：补 1 组组合回归单测（layer 0 普通 `interruption` + layer 1 人工介入 `occluding_windows` 行），直接锁死 `snapshots.rs` 合成中断覆盖分支；③ `P3-007`（`rwi-mcp/src/gateway/tools.rs`）：将 `compact_description("computer.wait_for")` 条件名对齐真实 Schema tag（`window`, `foreground`, `control`, `visual (changed/settled)`, `unblocked`，移除 `text_present`）并在 `surface_tests` 断言。
  4. **设计备忘（`trycua/cua#9300`）**：macOS `NSWorkspaceOpenConfiguration.environment` 为合并而非替换语义；未来接入 `rwi-macos` `LifecycleDriver`（当前 `native.rs:351` `launch_background` 为 `dead_code`）时须避免直接从守护进程透传环境变量。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全仓非债务文件 `<= 600` 行）、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,827 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 27.3 生产原子重部署与实机复验（PASS · 严格 0 微信接触 · `CLEAN_ZERO_FIXTURE_PROCS`）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `de7a253f84d012a42117c0309b8721e53dd431d2b4a5ff7b9389d7bfabbd8d80`）与证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `agent-mac-v1/RWI Agent.app`（SHA-256 `2754733fd77da278da43191b55c7eb6faf54ef6cb5586e03cf75ab0bbe38a8de`，`codesign --verify --strict --deep` PASS，4 个合法 bundle 文件 0 残留，launchd `PID 54747`，`rwi-agent.stderr.log: 0 B`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **实机复验实证**：① `tools/list` 全量 `55 tools / 91,617 B` vs `--tool-surface compact` **`24 tools / 37,222 B`**（**-59.37%**，`<= 40 KiB`；`computer.wait_for` 契约含 `window`/`foreground`/`control`/`visual`/`unblocked` 且不含 `text_present`）；② `computer.targets({"device_id":"mac-host"})` 结构化载荷 **`13,990 B <= 16 KiB`**、`lock_state=unlocked`、4/4 TCC 全 `true`、`input_domain_fenced=false`、0 VM 唤醒；③ 隔离 AppKit 窗口（`PID 62076`）在 compact 模式下跑通 `discover -> attach_window -> snapshot -> wait_for(unblocked)`（`matched=true, blocked=false, window_occluded=false, input_sent=false`），未通告 `UIAScroll` 的不可见滚动区严拒 `visibility_unknown`（0 输入、0 原生派发），测后 `input_domain_fenced=false`、`CLEAN_ZERO_FIXTURE_PROCS=true`。

<!-- RWI_AUDIT_20261209_001_MAC_SHARED_FIX -->
## [`AUDIT-20261209-001` 驳回全量整改闭环（`B1`/`B2`/`B3` + `C1`/`C2` + `P3-004` + Rubric v1.11）· Mac 生产已原子重部署并完成 macOS 27.3 实机复验 PASS] `action_names_checked` `-25206` 与严格 `CFString` fail-closed、紧凑工具面保真契约（`37,230 B` / `-59.36%`）与 `computer.scroll` 跨端水平方向纠偏、`wait_for(unblocked)` 三层单调升级、AX 候选循环超时与 macOS 注销热键拒止（2026-12-09，branch `fix/audit-20261209-001-mac-shared`）

- **职责边界（零修改 `crates/rwi-windows/`）**：基于 `origin/main` `63feacc`（PR #28 Wave 7）逐项闭环 Track C `AUDIT-20261209-001` 全部 3 项 P1 阻断（`B1`/`B2`/`B3`）、2 项 P2 条件（`C1`/`C2`）、1 项 P3 卫生项（`P3-004`）及 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.11** 升级；Windows 侧本轮 0 源码改动，`xwin clippy -D warnings` 0 告警。
- **核心整改与可判别离线单测（全仓非债务文件 `<= 600` 行）**：
  1. **`B1` · `RWI-TICKET-20261209-003`（`rwi-macos/src/native/ax_walk/passive_text.rs`）**：修正 `classify_action_names_status` 对齐 Apple SDK `AXError.h`（仅放行 `0`、`kAXErrorActionUnsupported = -25206`、`kAXErrorNoValue = -25212`，严拒 `kAXErrorAttributeUnsupported = -25205`）；非零返回且非空 `names` 显式释放 `Cf::owned(names)`；新增 `decode_action_name_rows` 以全量 `collect::<Result<Vec<_>, _>>()` 严格解码，任意非 `CFString`/解码失败立即 fail-closed 为 `(Vec::new(), false)`，并补 `-25205` 拒止与非法条目离线单测。
  2. **`B2` · `RWI-TICKET-20261209-004`（`rwi-mcp/src/gateway/{tools.rs, convenience.rs}`）**：移除 compact 模式占位句覆写循环，新增 `compact_description` 为全部 24 个紧凑工具提供精炼保真契约（完整保留 `computer.js` 运行时 API `rwi`/`state.*`/`emit(data)`/`emitImage`/`rwi.call`/`computer.result`/`rwi.window`/`64 calls / 60s`/`never replay` 及 `attach_window`/`result`/`snapshot`/`operation`/`cancel` 不变式），compact `tools/list` 实测 **`24 tools / 37,230 B`**（**-59.36%** vs 全量 `55 tools / 91,617 B`，稳低于 `40 KiB`）；修正 `convenience.rs` `computer.scroll` `delta_x` 水平方向说明与 `schema.rs:282-284` 及原生实现同源（macOS `CGEvent wheel2` 负向右/正向左；Windows `MOUSEEVENTF_HWHEEL` 正向右/负向左），并在 `surface_tests` 补齐契约词表与方向断言。
  3. **`B3` · `RWI-TICKET-20261209-005`（`rwi-mcp/src/gateway/convenience/{wait_for/polls.rs, snapshots.rs, wait_for/unblocked_tests.rs}`）**：`observed_window_occluded` 改为三层单调升级（任一层 `Some(true)` 胜过他层 `Some(false)`）；`promote_snapshot_occlusion` 跨三层选取最高危 `interruption`（优先 `requires_human_action == true` 及最高 `primary_class`），且独立扫描三层 `occluding_windows[*]`（即使 `window_occluded != true`）提升任意人工介入模态；`unblocked_tests.rs` 新增 3 组跨层冲突可判别单测。
  4. **`C1` · `RWI-TICKET-20261209-006`（`rwi-macos/src/native/{metadata/window_geometry.rs, metadata/windows.rs, keyboard.rs}`）**：在 `resolve_exact_ax_window` 与 `resolve_window_element`（含顶层 `AXWindows`、`app_children` 与 BFS `node`）发出首个 `_AXUIElementGetWindow`/`ax_rect`/`AXChildren` 前即设置有限 `AXUIElementSetMessagingTimeout`（`1.0s`/`0.25s`）；`keyboard.rs::parse_chord` 同步拒止 macOS 注销组合键 `Cmd+Shift+Q` 与 `Cmd+Opt+Shift+Q`（全别名覆盖，返回 `unsupported_chord`，保留 `cmd+q`/`shift+q`/`opt+shift+q`）并补单测。
  5. **`C2` · `RWI-TICKET-20261209-007` 与 `P3-004`（`rwi-core/src/device/{catalog.rs, api.rs}`、`rwi-mcp/src/gateway/convenience/{convenience.rs, schema.rs, press_hotkey.rs, batch/schema.rs}`、`rwi-link-trust/tests/{provision_cli.rs, renewal_cli.rs}`）**：更正 Wave 7 状态文档为 Mac + 共享层侧收口（保留 Win 侧 `TICKET-016 Win+L` 与 `P3-003` 待 Win 端合流）；键名词表全量显式标注 `f1..f20 (f21..f24 Windows)`、`plus (keypad)`、`win (Windows)`；`rwi-link-trust` CLI 测试改为优先 `CARGO_TARGET_DIR` / `configured.parent()` 推导并已实测自定义 `CARGO_TARGET_DIR` 通过。
  6. **Rubric v1.11（[independent-audit-rubric.md](../governance/independent-audit-rubric.md)）**：正式合入 `AUDIT-20261209-001` 第 4 节全部 2 条永久门禁条款（Pillar 2/5 紧凑工具面契约保真与跨端方向同源 + Pillar 2/3 `AXError` SDK 常数/严格解码/多层级遮挡单调升级与 macOS 注销热键拒止）。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,825 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 27.3 生产原子重部署与实机复验（PASS · 严格 0 微信接触 · `CLEAN_ZERO_FIXTURE_PROCS`）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `3a983ef2532d7f19b2d93ade667068e9372bbde3b2945e164ef4afab71679c26`）与证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `RWI Agent.app`（SHA-256 `9f273d42317056d392eb87b90ee716ca0bebeb2f3c0a4e8b47175a438b483b06`，`codesign --verify --strict --deep` PASS，4 个合法 bundle 文件 0 残留，`PID 35398`，`rwi-agent.stderr.log: 0 B`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **实机复验实证**：① `tools/list` 全量 `55 tools / 91,617 B` vs `--tool-surface compact` **`24 tools / 37,230 B`**（**-59.36%**，`<= 40 KiB`，全量契约/API/方向/键名校验通过）；② `computer.targets({"device_id":"mac-host"})` 结构化载荷 **`13,990 B <= 16 KiB`**、`lock_state=unlocked`、4/4 TCC 全 `true`、`input_domain_fenced=false`；③ 5/5 高危系统热键（`cmd+opt+esc`/`cmd+ctrl+q`/`cmd+shift+q`/`cmd+opt+shift+q`/`super+alt+shift+q`）经 `computer.press_hotkey` 全部前置拒止（`unsupported_chord`, `dispatch=rejected_before_dispatch`, `native_dispatch_entered=false`），测后未围栏；④ 隔离 AppKit 窗口在 compact 模式下跑通 `discover -> attach_window -> snapshot -> wait_for(unblocked)`（`matched=true, blocked=false, window_occluded=false, input_sent=false`），测后 `CLEAN_ZERO_FIXTURE_PROCS=true`。

<!-- RWI_WAVE7_MAC_SHARED_COMPACT_SURFACE_AND_HARDENING -->
## [Wave 7 Mac + 共享层闭环（`RWI-PROP-20261209-001` + `RWI-TICKET-20261209-001` + `AUDIT-20261208-006` Mac + 共享层侧项收口与 Rubric v1.10）· Mac 生产已原子重部署并完成 macOS 27.3 实机复验 PASS] 可选紧凑工具面（`--tool-surface full|compact` 瘦身 `62.87%` 至 `33.1 KiB`）、跨端工具描述与规范键名词表、`wait_for(unblocked)` 独立中断/缺失遮挡 fail-closed、macOS 高危会话热键拒止、`action_names_checked`/`AXExpanded` 严苛回退及子窗口 `AXUIElementSetMessagingTimeout`（2026-12-09，branch `feat/wave7-mac-shared-compact-surface-and-hardening`）

- **职责边界（零修改 `crates/rwi-windows/`）**：基于 `origin/main` `6ef5f01`（`AUDIT-20261208-006` 双端批准基线）一站式闭环 Track A Run 7 高 ROI 提案（`RWI-PROP-20261209-001`）与 P2 契约修复（`RWI-TICKET-20261209-001`）、`AUDIT-20261208-006` Mac + 共享层侧非阻断条件/卫生项（`TICKET-015`/`TICKET-016` macOS 侧/`P3-001`/`P3-002`/`TICKET-012`；Windows 侧 `TICKET-016` `Win+L` 与 `P3-003` 仍待 Win 端合流）及 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.10** 升级；Windows ARM64 `xwin clippy -D warnings` 保持 0 告警。
- **核心纯 Rust 落地与可判别离线单测（全仓非债务文件 `<= 600` 行，`native.rs` 净减 31 行至 983/1020）**：
  1. **`RWI-PROP-20261209-001`（可选紧凑工具面与 Schema 瘦身 — `rwi-native-link/src/device.rs`、`rwi-mcp/src/{main.rs, gateway.rs, gateway/{tools.rs, convenience.rs}}`）**：① `AdapterProfile` 新增可选 `tool_surface: Option<ToolSurfaceMode>`（`full` 默认 / `compact`，100% 向后兼容），`rwi-mcp` CLI 新增 `--tool-surface full|compact`（支持 `--tool-surface=...` 覆盖 Profile）；② `tools::advertised_tools_for_surface` 在 `compact` 模式下仅广告 24 个高频便利/发现/绑定/观察/REPL/控制工具，隐藏 26 个底层原语与未配置 `browser.*`（底层能力仍在 `full` 模式与 `computer.js` REPL 完整可用）；③ 同步精简 `computer.hover` 冗长实验性内部说明，实测 `tools/list` 由 **`55 tools / 91,287 B`** 降至 **`24 tools / 33,896 B`**（**-62.87%**，稳低于 `40 KiB`），并补齐离线字节预算回归单测 `surface_tests`。
  2. **`RWI-TICKET-20261209-001`（跨端工具描述纠偏与规范物理键词表 — `rwi-core/src/device/{catalog.rs, api.rs}`、`rwi-mcp/src/gateway/{convenience.rs, convenience/{schema.rs, press_hotkey.rs, batch/schema.rs}, tools.rs}`）**：修正 `computer.hotkey`/`focus_window` 过时 macOS-only 描述，更新 `computer.click`（`1..=3` + `modifiers`）与 `computer.scroll`（`delta_x`），并在 `press_key`/`press_hotkey`/`hotkey`/`batch` 暴露规范物理键词表（`backspace`/`enter`/`return`/`delete`/`del`/`insert`/`ins`/`page_up`/`page_down`/`home`/`end`/`up`/`down`/`left`/`right`/`f1..f20`/`plus` 及修饰键 `cmd`/`ctrl`/`shift`/`alt`/`win`）并补单测。
  3. **`RWI-TICKET-20261208-015`（`wait_for(unblocked)` 独立中断/缺失遮挡 fail-closed 与 `snapshot_diff` 单测 — `rwi-mcp/src/gateway/convenience/{snapshots.rs, wait_for/polls.rs, wait_for/unblocked_tests.rs, snapshot_diff.rs}`）**：① `promote_snapshot_occlusion` 不再依赖 `window_occluded == true` 早返，三层独立提取 `system_modal_present` 与 `interruption`；② `eval_unblocked` 直接从原始观察读取 `observed_window_occluded -> Option<bool>`，默认严格模式对缺失/`null` 的 `window_occluded` 严格 fail-closed（仅 `Some(false)` 可放行）；③ `snapshot_diff.rs` 补显式 `expanded`/`focused` delta 回归单测。
  4. **`RWI-TICKET-20261208-016`（macOS 高危会话系统快捷键拒止 — `rwi-macos/src/native/keyboard.rs`）**：在 `parse_chord` 单一入口拒止 `Cmd+Opt+Esc`（强制退出）与 `Cmd+Ctrl+Q`（锁屏）及其全部修饰键/键名别名（`unsupported_chord`），同步覆盖 `computer.press_key` 与 `computer.hotkey`/`press_hotkey`，补齐 10 组危险别名 + 4 组相邻安全键单测。
  5. **`P3-001` & `P3-002`（`rwi-macos/src/{native.rs, native/ax_walk.rs, native/ax_walk/passive_text.rs}`）**：新增 `action_names_checked` 区分真实 AX IPC 错误（如 `-25204`）与合法空动作（`0`/`-25205`/`-25212`），令 `passive_text` 与透明包装跳过在动作不可读时 fail-closed；`read_ax_expanded` 仅在 `ffi::attribute_is_absent(&err, "AXExpanded")` 时回退 `AXDisclosing`（真实 AX 错误或非布尔值 fail-closed 为 `None`），并补纯 Rust 离线单测。
  6. **`RWI-TICKET-20261208-012`（子窗口 `AXUIElementSetMessagingTimeout` — `rwi-macos/src/native/{activation.rs, metadata/window_geometry.rs, metadata/window_geometry/state_ops.rs}`）**：在 `focus_exact_window`、`resolve_exact_ax_window`、`probe_sheet_surface_on_bind`、`cached_or_probe_is_ax_sheet` 与 `apply_window_state` 解析子 `window.0` 后立即设置有限 AX 通信超时（`0.25s`/`1.0s`），避免卡死窗退化至 macOS 默认 6s 阻塞。
  7. **Rubric v1.10（[independent-audit-rubric.md](../governance/independent-audit-rubric.md)）**：正式合入 `AUDIT-20261208-006` 第 4 节 2 条永久门禁条款（Pillar 4 Windows COM/UIA & Win32 硬件契约 + Pillar 2/3 `wait_for(unblocked)` 独立中断/缺失遮挡 fail-closed 与双端高危系统热键拒止）。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全仓非债务文件 `<= 600` 行）、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,824 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 27.3 生产原子重部署与实机复验（PASS · 严格 0 微信接触 · `CLEAN_ZERO_FIXTURE_PROCS`）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `1d531366b73d3ad2ce34de9c1bd185be361f548b5bcf4647e538ec849bf8b76c`）与证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `RWI Agent.app`（SHA-256 `7e7ada90e2b5753bb33e90b062d961bb6037d978b4f06104a31b21743f0029d0`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，`PID 86990`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **实机复验实证**：① `tools/list` 全量 `55 tools / 91,287 B` vs `--tool-surface compact` **`24 tools / 33,896 B`**（**-62.87%**，`<= 40 KiB`）；② `computer.targets({"device_id":"mac-host"})` **`13,982 B <= 16 KiB`**、4/4 macOS 27.3 TCC 全 `true`、`lock_state=unlocked`；③ `TICKET-016` 实机调 `computer.press_hotkey` 发送 `cmd+opt+esc` 与 `cmd+ctrl+q` 均前置拒止（`isError=true, code=unsupported_chord, dispatch=rejected_before_dispatch, native_dispatch_entered=false`）；④ 隔离 AppKit 窗口实机 `computer.wait_for(unblocked)` 实证 `matched=true, blocked=false, window_occluded=false, input_sent=false`。

<!-- RWI_WAVE6_WINDOWS_PROP_005_008_CLOSURE -->
## [Wave 6 Windows 侧全量闭环（`RWI-PROP-20261208-005` + `006` + `008` + `AUDIT-20261208-003/004` P3 + `W13`）· Win11 ARM64 生产已原子部署并完成 6/6 真机独立回读 PASS · 双端 Wave 6 全量就绪] 零额外 COM IPC `expanded`/`focused` 语义投影、Chromium/Electron 被动 `UIAText` 叶子免命中测试与预算保护、`rwi_core::key_names` + `VK_INSERT` 扩展键/`VK_ADD` 对称对齐、`state_transition_settled` fail-closed 收口及 `set_text` 150ms 只读稳定确认（2026-12-08，branch `feat/wave6-windows-prop-005-006-008-w13-p3`，PR #27）

- **职责边界（仅修改 `crates/rwi-windows/` 与状态文档，零触碰 `rwi-core`/`rwi-agent`/`rwi-mcp`/`rwi-macos`/`rwi-native-link`）**：基于 `origin/main` `a79a8e3`（PR #26 已合入共享层 `Element.{expanded,focused}`、`rwi_core::key_names` 与 `WaitCondition::Unblocked`），完整闭环 Track B Run 5（Wave 6）全部 Windows 侧提案及 `AUDIT-20261208-003/004` P3 / `W13` 收口，全仓非债务文件 `<= 584` 行。
- **核心纯 Rust 落地、真机暴露 3 项 OS 缺陷当场修复与可判别离线单测**：
  1. **`RWI-PROP-20261208-005`（`rwi-windows/src/{uia_semantics.rs, uia/observation.rs}`）**：① 新增 `expand_collapse_state(i32) -> Option<(Option<bool>, &'static str)>`（`0=Collapsed -> Some(false)`、`1=Expanded -> Some(true)`、`2=PartiallyExpanded -> None` 诚实三态匹配 `ToggleState::Indeterminate`、`3=LeafNode -> None`）与 `sparse_focused_flag(Option<bool>)`（仅权威焦点匹配时输出 `Some(true)`，绝不发 `Some(false)` 冗余字节）；② **零额外 COM IPC** 复用 `CacheRequest` 已缓存的 `UIA_ExpandCollapseExpandCollapseStatePropertyId` 与既有 `GetFocusedElementBuildCache`，在 `pass == Some(false)` 时即使 `transport_value` 非空仍独立写入 `Element.expanded`（保留空值控件的 `value` 兼容标签）；③ `observation.rs` `state_revision` 纳入 `expanded`/`expand_collapse_state` 并移除瞬态 `focus`，与 `rwi_core::Element::action_revision()` 焦点非身份契约 100% 对齐，避免后台焦点变化误伤 `act_checked` 单元素复验。
  2. **`RWI-PROP-20261208-006`（`rwi-windows/src/{uia_walk.rs, uia_walk/{passive_text.rs, scoped_root.rs, wake.rs, passive_text_tests.rs, wake_tests.rs}, uia.rs, uia/{observation.rs, target.rs, walk_ext.rs, wake_host.rs}}`）**：① 树遍历阶段（`depth.is_some()`）对非聚焦、非密码、`actions_known == true`（任意非滚动 `Is*PatternAvailable` 缓存缺失一律 fail-closed）且无交互动作的被动 `UIAText` 跳过 `WindowFromPoint`/`ElementFromPoint`/`CompareElements` 命中测试，采用保守三态 `passive_text_occluded`（仅 `window_blocked || offscreen == Some(true) || inside_window == Some(false)` 才为 `Some(true)`，其余 `None`，绝不伪造 `Some(false)`），定向复验（`depth == None`）仍完整命中测试；② **真机验收当场捕获修复 1**：`IUIAutomationElement::GetCachedPropertyValueEx(UIA_Is*PatternAvailablePropertyId, true)` 会将 UIA 默认 `VARIANT_FALSE` 转为 `UiaGetReservedNotSupportedValue` 导致 `actions_known = false`，遂在 `uia/{observation.rs, walk_ext.rs}` 新增 `cached_pattern_available(..., false)`（仅作用于 `Is*PatternAvailable`，保留其他属性 `ignoreDefaultValue = true`）；③ 非作用域 `UIADocument` 子树内对已证实为叶子（`first_child == Ok(None)`）的被动 `UIAText` 剔除被具名交互父控件覆盖的冗余文本与空白段，并对独立被动 `UIAText` 实施 `UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES = 48`（单容器扫描上限 `UIA_TREE_MAX_PASSIVE_TEXT_SCANNED = 2048`）预算保护，保留聚焦节点、`root_element` 钻取、非叶子、未知动作、独立状态徽章及非 `UIADocument` 窗口，且与 `resolve_scoped_root_bfs` 保持等价；④ 裁剪后诚实记录 `passive_text_nodes_omitted`、置所属父节点 `children_truncated = true` 与 `Walk::complete = false`（维护 `wait_for(present=false)` fail-closed），并使 `should_adopt_wake_retry` / Chromium 唤醒门控不将纯裁剪截断误判为错误。
  3. **`RWI-PROP-20261208-008`（`rwi-windows/src/{input_plan/keyboard.rs, input.rs, input/tests.rs}`）**：① 接入 `rwi_core::key_names::{split_chord_tokens, canonical_key_token}` 统一支持 `page_up`/`page_down`/`pgup`/`pgdn`/`arrow_*`/`del`/`forward_delete`/`ins`/`insert`（`VK_INSERT = 0x2D`）与无歧义物理 `plus`/`+`/`ctrl++`/`numpad_add`（`VK_ADD = 0x6B`，与 `equal` `0xBB` 区分并对齐 macOS `kVK_ANSI_KeypadPlus`），保留 Windows `F1..=F24`（`0x70..=0x87`）；② **真机验收当场捕获修复 2**：`SendInput` 缺少 `VK_INSERT`（`0x2D`）的 `KEYEVENTF_EXTENDEDKEY` 标志会在 Windows 下落为 `Numpad0`，已在 `input.rs` 补齐 `0x2d` 扩展键并在 `input/tests.rs` 新增可判别单测 `vk_insert_sets_extended_key_and_vk_add_stays_non_extended`；③ 全别名严格维护 `Ctrl+Alt+Delete`（含 `Control+Alt+Del`/`Ctrl+Option+Forward_Delete`）拒止、`!desktop_keys` 门禁（`Win`/`Windows`/`Super`/`Meta`/`Cmd`、`Alt/Option+Tab`、`Ctrl+Esc`）、重复键/孤立修饰键拒止及布局依赖 Shift 符号（`asterisk`/`*`/`!`/`?`/`_`）拒止并补全离线单测。
  4. **`AUDIT-20261208-003/004` P3 与 `W13` 收口（`rwi-windows/src/{window_geometry_policy.rs, window_geometry_policy/{tests.rs, attestation_tests.rs}, set_text_settlement.rs, uia.rs, uia/actions/{text_focus.rs, win32_text.rs}, lib.rs}`）**：① `state_transition_settled` 在 `after_rect == None` 时改为 fail-closed `_ => false` 并补单测；② `W13` 落地共享常量驱动的 `collect_set_text_settlement`（`150ms` / 最多 `3` 次额外只读读取 / `20ms` 步进，初读一致零睡眠零额外 IPC，绝不重放写操作），初读对与每次稳定读取前后均完整执行 `verify_windows_text_context` 复核；③ **真机验收当场捕获修复 3**：Windows `IUIAutomation2::SetTransactionTimeout` 强制 50ms 硬件下限（`< 50ms` 返 `E_INVALIDARG 0x80070057`），已在 `uia.rs` 新增 `Client::MIN_TRANSACTION_TIMEOUT_MS = 50` 并在 `text_focus.rs` 钳位 UIA 事务超时（同时保留 Win32 `SendMessageTimeoutW` 精确子预算与退出恢复 `250ms`）。
- **6/6 双端离线门禁与跨模型盲审**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全仓修改/新增非债务文件 `<= 584` 行）、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` 全绿、`live_ui.test.mjs` **`68/68 passed`**；跨模型家族盲审（`magpie-codex:codex/gpt-5.6-luna`, `high`）对 Batch 1（Round 2）与 Batch 2（Round 1）均给出 **APPROVE（0 遗留）**。
- **Win11 ARM64 生产原子部署与 Wave 6 全套 6/6 真机独立回读验收（`overall_pass=true` · 严格 0 微信接触）**：
  - **生产二进制核验**：Win11 ARM64 `rwi-agent.exe`（SHA-256 `444a51c5398bce49108e8e927709d180b4dd1356094dc0c16b081daa4a13d7c3`，`PID 2088`，`Session 1`）+ macOS Host `rwi-mcp`（SHA-256 `2689547a85b40e929afae4c3dbe04f43084591156e9b36de14e4db3b03bdbfeb`）。
  - **6/6 真机实证（4/4 张 `2048×1379` 原生 WGC PNG 经 PIL `BAD=0` 与人工视觉复核无黑边，残留 `0`；报告与指标位于 `outputs/validation/rwi-wave6-win11-acceptance-2026-12-08/{REPORT.zh-CN.md,metrics.json}`）**：① `computer.targets({})` **`16,118 B <= 16 KiB`**（`69.11 ms`, `over_budget=null`，双端 `available`）；② **`PROP-006`**：非作用域 Edge 整窗实测 `passive_text_nodes_omitted=258`、`complete=false`、`truncation="passive_text_nodes_omitted"`、`49/49` 保留被动文本 `occluded=None`（零命中测试）、`WAVE6_DISTINCT_BADGE` 保留、`60/60` 下游按钮全发现并点击 `Wave6Btn-60` 确认 `BTN60_CLICKED`，显式 `root_element` 钻取完整保留 `256` 段 `Word*`（`omitted=0`）；③ **`PROP-005`**：`Wave6DetailsToggle` `expanded: false -> true`（`diff_from` 返回 `delta`）、`Wave6FocusA` 稀疏 `focused=true`、零 `focused=false` 冗余且焦点精准迁至 `Wave6FocusB`；④ **`PROP-008`**：`Page_Down`/`Arrow_Right`/`Shift+Insert`/`Ctrl+Ins`/`plus` DOM 实测回读 **`PD,AR,S+Insert,C+Insert,+NumpadAdd`**，`Ctrl+Alt+Delete`/`Control+Alt+Del`/`asterisk`/`*` 严拒 `unsupported_chord`；⑤ **`W13` + `PROP-007` + `P3`**：常规 `set_text` 零额外 IPC 快路径（`WAVE6_SETTLED_OK`）；受控回弹输入框实测 `W13` 150ms 只读稳定窗 **`setter_attempts=1`、`3/3` 次只读（`129.63 ms <= 150 ms`, `0.16–0.19 ms/read`）、`context_verified=true`、`state="partial"`、`raw_error=null`**（零 `0x80070057`、零误围栏、`CONTROLLED_LOCKED`）；`wait_for(unblocked)` 首轮命中（`polls=1, imgs=0`）；`window_state` `maximize -> restore` 均 `settled=true`；⑥ 测后清理 `leftover_apps=0, leftover_tasks=0, temp_exists=false`，`rwi-agent.exe` 在线健康（`PID 2088`, `Session 1`）。

<!-- RWI_WAVE6_MAC_SHARED_PROP_005_008_CLOSURE -->
## [Wave 6（Track B Run 5 全部 4 项高 ROI 纯 Rust 提案 `RWI-PROP-20261208-005` ~ `008`）+ `AUDIT-20261208-004` 全部 4 项非阻断收口（`TICKET-011` / `P3-A` / `P3-B` / `W13`）· Mac + 共享层全量闭环并完成 macOS 27.3 实机复验 PASS · 共享契约已向 Win 端就绪] `Element.{expanded,focused}` 语义投影与差分、macOS 被动 `AXStaticText` 零 `hit_test` 与 `AXWebArea` 64 节点预算守卫、只读 `wait_for(unblocked)` 阻塞等待、跨端 `key_names` 键名规范化与 `F13..F20`/`KeypadPlus`（2026-12-08，branch `feat/wave6-mac-shared-prop-005-008`）

- **职责边界（`crates/rwi-windows/` 仅含 4 处编译期占位 `expanded: None, focused: None`，零 Windows 行为改动）**：基于 `origin/main` `6707d82`（`AUDIT-20261208-004` 批准基线）完整落地 Wave 6 Mac + 共享层全部 4 项高 ROI 提案与 4 项遗留收口，确保 Windows ARM64 `xwin clippy -D warnings` 0 告警且共享契约（`Element.{expanded,focused}` 与 `rwi_core::key_names`）合入 `main` 后即刻供 Win 端直接接线 UIA `ExpandCollapseState` / `HasKeyboardFocus` / `VK_INSERT`。
- **Wave 6 四项提案与 `AUDIT-20261208-004` 收口明细（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-PROP-20261208-005`（`Element.expanded` & `Element.focused` — `rwi-core/src/{lib.rs, tests/contracts.rs, fixture.rs, drag_between/tests.rs, semantic_focus/tests.rs}`、`rwi-macos/src/{native.rs, native/ax_walk.rs}`、`rwi-mcp/src/gateway/convenience/{controls.rs, tests/controls.rs}`）**：① `rwi_core::Element` 新增稀疏字段 `expanded: Option<bool>` 与 `focused: Option<bool>`（`skip_serializing_if = "Option::is_none"`），严格遵守不变量——`Element::action_revision()` 清空瞬态 `focused = None`（后台焦点切换绝不破坏 `act_checked` 复核）而保留语义状态 `expanded`；② macOS 仅对可展开角色（`AXDisclosureTriangle | AXRow | AXPopUpButton | AXComboBox | AXMenuButton | AXOutline`）读取 `AXExpanded`（`AXRow | AXOutline` 兼容 `AXDisclosing`），零普通按钮额外 IPC，并直接将既有 `focused_ax` `CFEqual` 投影为 `element.focused = Some(true)`；③ `controls.rs` 完整保留 `expanded: true/false` 区分折叠与不可展开控件、稀疏保留 `focused: true`，并自动流入 `snapshot(diff_from)` 语义差分。
  2. **`RWI-PROP-20261208-006`（macOS 被动 `AXStaticText` `hit_test` 跳过与 `AXWebArea` 预算守卫 — `rwi-macos/src/native/{ax_walk/passive_text.rs, ax_walk.rs, coverage.rs, native.rs}`）**：① 新增 `ax_walk/passive_text.rs` 识别非焦点、无真实交互动作（空、`AXScrollToVisible` 或 WebKit/Chromium 被动 `AXShowMenu`）的 `AXStaticText` 叶节点，在 `observed_element_for_walk` 跳过 `AXUIElementCopyElementAtPosition`/`label_hit`（窗口内未阻塞时保守置 `visible: None, occluded: None`，单元素精准复核 `observed_element` 仍保留完整 `hit_test`）；② 在未指定 `root_element` 且非焦点时，对 `AXWebArea` 子树内被同名交互父节点（`AXButton`/`AXLink`/`AXMenuItem`/`AXTab`）覆盖的冗余 `AXStaticText` 与超过 `AX_WEB_MAX_PASSIVE_TEXT_NODES = 64` 上限的独立被动文本叶节点如实裁剪，不消耗 512 节点配额，严格累计 `coverage.passive_text_nodes_omitted`、置父节点 `children_truncated = true` 并以 `"passive_text_nodes_omitted"` 令 `complete = false`。
  3. **`RWI-PROP-20261208-007`（纯 `rwi-mcp` 只读 `WaitCondition::Unblocked` — `rwi-mcp/src/gateway/convenience/wait_for{,.rs,/schema.rs,/polls.rs,/unblocked_tests.rs}`）**：新增 `WaitCondition::Unblocked { allow_ordinary_occlusion?: bool }`，零 FFI 轮询只读 `computer.observe(inline_image=false)`（零 PNG、零租约、零抢焦），复用 `snapshots::promote_snapshot_occlusion` 严格 fail-closed：要求 `scene.blocked == Some(false)`（`null`/未知绝不匹配）、无 `system_modal_present`、无 `requires_human_action`，且默认拒绝 `window_occluded == true`（仅当 `allow_ordinary_occlusion = true` 放行普通非模态遮挡，仍严拒安全弹窗）。
  4. **`RWI-PROP-20261208-008`（跨端键名规范化 + macOS `F13..F20`/`KeypadPlus` + `live_hud` 对齐 — `rwi-core/src/{key_names.rs, lib.rs}`、`rwi-macos/src/native/keyboard.rs`、`rwi-pointer/src/live_hud.rs`）**：① 新增零平台依赖 `rwi_core::key_names::{split_chord_tokens, canonical_key_token, keycap_label}` 规范化明确物理键别名（`page_down`/`page_up`/`pgup`/`pgdn`/`arrow_*`/`del`/`plus`/`ins`/`cmd++`/`f13..f20` 等），严拒布局依赖 Shift 符号（`asterisk`/`*`/`!` 等）；② `rwi-macos/src/native/keyboard.rs` 接入 `key_names` 并补齐 Carbon HIToolbox `kVK_ANSI_KeypadPlus` (`69`) 与 `kVK_F13..kVK_F20`（`105/107/113/106/64/79/80/90`），`insert`/`ins` 在 macOS 如实返 `unsupported_key`；③ `rwi-pointer/src/live_hud.rs` 保持零工作区依赖同时对齐键帽格式化，并在 `rwi-macos` 补跨 crate 键帽一致单测。
  5. **`AUDIT-20261208-004` 遗留收口与 `W13`（`rwi-mcp/src/gateway/{repl/trace/summary.rs, hotkey_result.rs, shutdown.rs, gateway.rs, tool_surface.rs, convenience/set_text.rs}`、`rwi-macos/src/native/metadata/window_geometry.rs`、`rwi-core/src/device/catalog.rs`）**：① `TICKET-011`：`repl/trace/summary.rs` 扩展 `copy_nested_receipt_fields` 与 `classify_mutation_call`，如实区分 `browser.act`（`state == "input_sent"` / `browser_input_not_dispatched`）、`computer.launch_application`（`LaunchReceipt`）与 `computer.activate_window`（`ActivationReceipt`）的返回/前拒/未确认并补真实信封单测；② `P3-A`：`window_geometry.rs` 改用 `.and_then(|val| val.string().map(Some))` 令非 `CFString` `AXRole`/`AXSubrole` 严格 fail-closed；③ `P3-B`：抽离 `hotkey_result::is_readonly_query_tool` 并通过 `shutdown::mcp_result_for_tool` 贯通 `gateway.rs` 与 `tool_surface.rs`，统一豁免 5 项只读查询工具；④ `W13`：修正 `set_text.rs` 与 `catalog.rs` 过时 "macOS-only" 工具描述，双端并列说明 macOS `AXValue` 与 Windows UIA `ValuePattern`。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全仓非债务文件 `<= 600` 行）、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,811 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 27.3 生产原子重部署与全套实机复验（`WAVE6_LIVE_ALL_PASS` · 严格 0 微信接触）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `2689547a85b40e929afae4c3dbe04f43084591156e9b36de14e4db3b03bdbfeb`）与证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `RWI Agent.app`（SHA-256 `68f4f83486051599a421c34847bcfd10bc6795c36ddb5f878c960bfb3ea55fe1`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，`PID 12043`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **实机复验实证（隔离 AppKit+WKWebView 夹具，已清理 `CLEAN_ZERO_FIXTURE_PROCS`）**：① `computer.targets({"device_id":"mac-host"})` **`14,003 B <= 16 KiB`**、4/4 macOS 27.3 TCC 全 `true`；② **`PROP-005`**：`AXDisclosureTriangle` 初始 `expanded=false`、`AXTextField` `focused=true`，点击展开后 `snapshot(diff_from)` delta 精确返回旧文本框 `focused: null` 及展开控件 `expanded: true, focused: true, value: "1"`；③ **`PROP-006`**：85 段 `WKWebView` 文本 + 同名 `Redundant Link` 实测 `passive_text_nodes_omitted=23`、`complete=false`、`reasons=["passive_text_nodes_omitted"]`、`redundant_link_text=0`、保留 66 个被动 `AXStaticText` 零 `hit_test`（`hit_true=0`）、下游按钮 `Downstream Web Action` 完整可发现；④ **`PROP-007`**：`computer.wait_for(condition: {kind:"unblocked"})` 零租约/零截图首轮命中（`polls=1, blocked=false, input_sent=false`）；⑤ **`PROP-008`**：`computer.press_key` 连续送达 `page_down` (`121`)、`arrow_down` (`125`)、`cmd+plus` (`cmd+69`)、`f13` (`105`) 全部实机回读吻合。

<!-- RWI_AUDIT_20261208_003_MAC_SHARED_CLOSURE -->
## [独立终审 `AUDIT-20261208-003` Mac + 共享层全部 5 项 P1 阻断（`RWI-TICKET-20261208-006`～`010`）、3 项 P2 与 3 项 P3 + Rubric v1.9 全量闭环 · Mac 生产已原子重部署并完成 7/7 实机复验 PASS] 结构化嵌套回执围栏/错误提升/REPL 目录派生、macOS `AXSheet` 严苛属性读取与 Live 零每帧 AX IPC、`authorized_display(None)` 无条件 fail-closed 与目标矩形严格收敛（2026-12-08，branch `fix/audit-20261208-003-mac-shared`）

- **职责边界（零修改 `crates/rwi-windows/`）**：Windows 端 PR #21（`C1`）已在 `AUDIT-20261208-003` 正式 PASS 闭环；本分支基于 `origin/main` `64b8265` 定点收口全部 5 项 Mac + 共享层 P1 阻断、3 项 P2、3 项 P3 与 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.9** 升级（合流后通知 Win 端热同步 `rwi-agent.exe` 以摄入 `fence.rs` 共享修复）。
- **核心纯 Rust 整改与可判别离线单测（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-TICKET-20261208-006`（P1 · `rwi-agent/src/runtime/dispatch/{fence.rs, window_geometry_fence_tests.rs, semantic_focus_fence_tests.rs}`）**：`needs_execution_input_fence` 取消 5 工具硬编码白名单，改为对**所有** `writes == true` 且含嵌套 `result.data["receipt"]` 的工具结构化解包并围栏（仅 `no_held_input` 豁免限定 3 项语义工具）；补齐 `computer.hotkey`/`focus_window`/`move_window`/`resize_window`/`window_state` 可判别离线单测。
  2. **`RWI-TICKET-20261208-007`（P1 · `rwi-macos/src/native/{metadata.rs, metadata/{window_geometry.rs, window_geometry_policy.rs}}`）**：移除 `.unwrap_or(false)` 吞错包装 `ax_element_is_sheet`，`metadata.rs` 改调 `ax_element_is_sheet_strict(&focused)?`（仅 `Ok(is_sheet)` 写入 `sheet_surface` 缓存，`AXRole`/`AXSubrole` 真实 AX IPC 错误如 `-25204` fail-closed 透传，严禁把故障缓存为 `false`）；补 `classify_sheet_attr_read` 离线单测。
  3. **`RWI-TICKET-20261208-008`（P1 · `rwi-macos/src/native/{visual.rs, live_family.rs, metadata/window_geometry.rs}`）**：`visual_copy()` 通过 `copy_sheet_surface_from(self)` 透传同窗缓存；`live_family.rs` 在每帧 sheet 捕获前显式 `child.record_sheet_surface(true)` 实现 Live 热路径每帧零 AX IPC；`cached_or_probe_is_ax_sheet()` 返回 `(is_sheet, sheet_ax_probed)` 并在 `visual.rs` 如实输出 `"sheet_ax_probed"` 遥测；补 `sheet_cache_tests` 单测。
  4. **`RWI-TICKET-20261208-009`（P1 · `rwi-macos/src/native/metadata/{window_geometry.rs, window_geometry/state_ops.rs, window_geometry_policy.rs}`）**：抽离 `check_authorized_display_policy(Option<AuthorizedDisplay>, Option<&Display>)`，`state_ops.rs` 无条件校验 `check_authorized_display(...)`，令最小化/离屏/旋转屏（`display == None`）在配置了 `authorized_display` 时一律 fail-closed 返回 `unauthorized_display`；补单测。
  5. **`RWI-TICKET-20261208-010`（P1 · `rwi-macos/src/native/metadata/{window_geometry_policy.rs, window_geometry/state_ops.rs}`）**：`state_transition_settled` 对 `Maximize`/`RestoreMaximized` 严格要求 `minimized_after == Some(false)` 且收敛至 `target_rect`（移除 `|| !after.same(before)` 1px 假阳性捷径）；`state_ops.rs` 如实输出可空 `minimized_after`、按实测 `after` 计算 `maximized_after` 且 `"restored_from_maximize": settled`；补单测。
  6. **P2 / P3 & Rubric v1.9 收口（`rwi-mcp/src/gateway/{hotkey_result.rs, repl/trace/summary.rs, convenience/{schema.rs, window_manage.rs}}`、`rwi-macos/src/native/metadata/window_geometry.rs`、`docs/`）**：① `hotkey_result::promote_current_error` 泛化至所有非历史查询工具（仅排除 `historical_lookup == true` 与 5 项只读查询工具），使 `companion_live`/`tool_surface`/`convenience` 均在 `mcp_result` 前即见 `is_error == true`；② `repl/trace/summary.rs` 改由 `rwi_core::device::catalog::definitions()` 的 `d.writes` 派生变更工具集；③ `ns_screen_visible_frame_cg` 包裹 `objc2::rc::autoreleasepool` 与 `Option<Retained<AnyObject>>`；④ `schema.rs` 为 `computer.resize_window`/`window_state` 补专属 MCP `Tool.title` 并补 `minimum==64`/`maximum==16384` 单测；⑤ `window_manage.rs` 多设备 `device_id == None` 改查真实 `devices[*].state.targets[*].target` 并移除测试虚构字段；⑥ 修正下方状态文档路径笔误并将 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.9**。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全仓非债务文件 `<= 600` 行）、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,801 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产原子重部署与 7/7 实机复验（PASS · 严格 0 微信接触）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `64bfe042052202a562a08682a3e4a570e3cde309ac194f8d94a8a993ea256fb7`）与证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `RWI Agent.app`（SHA-256 `bd10e6ab4740af903abae7fc637776e0595a6439f0a0533e7e82d00cbe5ddd0e`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，`PID 42446`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **7/7 实机复验实证（隔离 AppKit 夹具，已清理 `CLEAN_ZERO_FIXTURE_PROCS`）**：① `tools/list` 实证专属 `title`（`'Resize selected window'` / `'Change selected window state'`）与 `width`/`height` `[64, 16384]`；② `computer.targets({})` **`14,598 B <= 16 KiB`**（`over_budget=None`、4/4 TCC 全 `true`、`61.9 ms`）；③ 主窗 `capture_visual` 实证 **`ax_walk=False, sheet_ax_probed=False`**（`57.7 ms`）；④ `maximize`（`settled=True, min_after=False, max_after=True, work_area.y=38.0`）→ 最大化态 `resize` 严拒 `window_maximized` → `restore`（`settled=True, restored=True, max_after=False, min_after=False`，精确还原 `{180,397,640,452}`）；⑤ `minimize`/`restore` 有界收敛全过；⑥ REPL `computer.js` 实证 `dispatch_returned=1, rejected_before_dispatch=1, dispatch_unconfirmed=0`（`115.0 ms`）；⑦ 真实 `AXSheet` `capture_visual` 实证 **`ax_walk=False, sheet_ax_probed=False, size=[520, 280]`**（`73.5 ms`）。

<!-- RWI_AUDIT_20261208_002_MAC_SHARED_CLOSURE -->
## [独立终审 `AUDIT-20261208-002` Mac + 共享层全部 4 项阻断（`B1`/`B2`/`B3`/`B4`）与 P2/P3 + Rubric v1.8 全量闭环 · Mac 生产已原子重部署并完成 7/7 实机对抗复验 PASS] `rwi-agent` 嵌套回执围栏补齐、`rwi-macos` 零前置 IPC 微信排除/全鉴权/真实 `NSScreen.visibleFrame`/600ms 状态收敛/`AXSheet` 绑定期缓存 fail-closed、`rwi-mcp` 嵌套错误翻转与 REPL 统计修复（2026-12-08，branch `fix/audit-20261208-002-mac-shared`）

- **职责边界（零修改 `crates/rwi-windows/`）**：基于 `origin/main` `07e7f43` 完整闭环 Track C `AUDIT-20261208-002` 分配至 Mac 与共享层的全部 4 项阻断单（`RWI-TICKET-20261208-001`～`004`）、附带 P2/P3 项与 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.8** 治理升级；Windows ARM64 `xwin clippy -D warnings` 保持 0 告警。
- **核心纯 Rust 整改与可判别离线单测闭环（全仓非债务文件 `<= 600` 行）**：
  1. **`B1`（`RWI-TICKET-20261208-001` · `rwi-agent/src/{runtime/dispatch/{fence.rs, window_geometry_fence_tests.rs}, observed_backend.rs, runtime/{capabilities.rs, capabilities/window_geometry_capability_tests.rs}}`）**：将 `"computer.resize_window" | "computer.window_state"` 纳入 `fence.rs` 嵌套 `receipt` 解包路径（`entered == true && dispatch != "returned"` 必置输入域围栏，`rejected_before_dispatch` 不围栏）；`observed_backend.rs` 改用 `entered.swap(true, AcqRel)` 防止覆盖先验进入标记；补齐 `window_geometry_fence_tests.rs` 与 `window_geometry_capability_tests.rs` 离线单测。
  2. **`B2`（`RWI-TICKET-20261208-002` · `rwi-macos/src/{native.rs, desktop.rs, desktop/backend.rs, native/backend.rs, native/visual.rs, native/metadata.rs, native/metadata/{chromium_ax.rs, window_geometry.rs, window_geometry/state_ops.rs, window_geometry_policy.rs}}`）**：① 复通 `chromium_ax` 在首个 `AXUIElementCreateApplication` 前执行零前置 IPC 微信/企业微信排除（8 词根 `target_excluded` + 路径不可读 `target_identity_unavailable`）；② `resize_window_to`/`apply_window_state` 完整强制 `allow_input`、`AXIsProcessTrusted()`、`console_identity()`+`process_epoch()`、`!semantic_only` 与 `authorized_display.allows` 守卫，并在 `desktop.rs`/`backend.rs` 补齐 `window_geometry.{available, coordinate_space}`；③ 新增 `WindowGeometryState.sheet_surface` 绑定/观察期权威缓存（高频 `capture_visual`/`wait_for(visual)` 轮询零 AX IPC，`capture_visual` 诚实声明 `sheet_classification: "bind_time_cached_after_zero_ipc_exclusion"`），冷路径探针经 `ax_element_is_sheet_strict` + `classify_sheet_probe_error` 对 AX 超时/截断/歧义严格 fail-closed（`sheet_classification_unavailable`，绝不静默降级至父窗截屏）。
  3. **`B3`（`RWI-TICKET-20261208-003` · `rwi-mcp/src/gateway/{shutdown.rs, repl/trace.rs, repl/trace/summary.rs, convenience/{dispatch.rs, window_manage.rs}}`、`rwi-core/src/engine_window.rs`）**：① `shutdown.rs::mcp_result` 兼容解包 `/receipt/dispatch_error` 并翻转为 `isError: true` 与顶层 `code`/`message`（同时保留 `historical_lookup == true` 只读历史查询为 `isError: false`）；② `repl/trace.rs` 借 `summary::copy_nested_receipt_fields` 解包嵌套 `receipt.{dispatch,dispatch_error}` 根治 REPL 恒误判 `dispatch_unconfirmed`；③ `window_manage.rs` 新增租约前 `computer.targets` 能力预检（旧版 Agent 混部直返 `capability_unavailable` 零拿租约，不再报 `prepare_not_supported`），并全量改用真实 `rwi_core::Receipt` 结构体替换伪造 Mock 且补齐经 `mcp_result` 传播单测；④ `engine_window.rs` 新增 `WindowGeometryJournal` 在去重回放保留 `window_geometry`，且 `rejected_before_dispatch` 不清空 `snapshots`/`refs`，补齐成功/前拒/派发后不确定失败 3 类单测。
  4. **`B4` & P2/P3 + Rubric v1.8（`rwi-core/src/{window_geometry.rs, device/{api.rs, catalog/window_tools.rs}}`、`rwi-macos/src/native/metadata/{window_geometry.rs, window_geometry/state_ops.rs, window_geometry_policy.rs}`、`rwi-imaging/src/compare.rs`、`rwi-mcp/src/gateway/{presentation/targets_budget.rs, convenience/batch/snapshot_after.rs}`、`docs/governance/independent-audit-rubric.md`）**：① 共享 Schema 与工具描述如实标注跨端单位（macOS 逻辑点 vs Windows PMv2 物理像素）、补齐 `#[schemars(range(min = 64, max = 16384))]` 与 Windows `ShowWindowAsync` 焦点说明；② macOS `window_geometry` 拆分为 `window_geometry.rs` + `state_ops.rs` + `window_geometry_policy.rs`（均 `< 490` 行），改用真实 `NSScreen.visibleFrame` 工作区（避让 38pt 刘海与 Dock）、写前严格 `_AXUIElementGetWindow == Some(self.window)` 零几何回退、写前复核 `process_epoch`、对齐 Windows 状态机（最大化拒 `window_maximized`、最小化 `maximize` 拒 `window_minimized`/`resize` 拒 `window_not_visible`、幂等短回路 `dispatched: false`、写成功后提交/清空 `pre_maximize_rect`、不吞 `AXMinimized` AX 故障）及 600ms/20ms 有界收敛轮询；③ `rwi-imaging/src/compare.rs` 零面积栅格 fail-closed（`invalid_image_dimensions`）、`targets_budget.rs` Tier-1 补 `"window_geometry"`、`batch/snapshot_after.rs` 补齐 `window_epoch_changed`/`root_element_changed`/重复 ID/`observe` 与 `image` 故障单测；④ 修正下方 Wave 5 状态文档子模块行数表述并将 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.8**。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全仓非债务文件 `<= 600` 行）、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,793 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产原子重部署与 7/7 实机对抗复验（PASS · 严格 0 微信接触）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `e2486fec6a3544292722af4da75007dd8c53dafb4ffb55876fa29f08b9c28677`）与证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 重签 `RWI Agent.app`（SHA-256 `6b67ff2a28d6bb3b246133d60f1cc7f8ed82942d06cbf799b5960fb534a3bccd`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，`PID 1593`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **7/7 实机对抗实证（隔离 AppKit 夹具，已清理 `CLEAN_ZERO_FIXTURE_PROCS`）**：① `computer.targets({})` **`14,539 B <= 16 KiB`**（`over_budget=None`，`window_geometry` 已纳入 Tier-1 压缩）；② 复现 Track C B3：`resize_window(16000×16000)` 严返 **`isError=True`、`code=resize_exceeds_display`、`dispatch=rejected_before_dispatch`**（`58.3 ms`）；③ `resize(640×420)` + `maximize` 实读真实 `NSScreen.visibleFrame` **`work_area={x:0, y:38, width:1800, height:1131}`**（38pt 刘海精确避让，`settled=True`, `maximized_after=True`），最大化态调 `resize(600×400)` 严拒 **`isError=True, code=window_maximized`**，重复 `maximize` 幂等短回路 `dispatched=False, already_maximized=True`，`restore` 精确还原 `640×420`；④ `minimize` 有界收敛实证 **`settled=True, minimized_after=True`**（`541.9 ms`），最小化态 `maximize` 严拒 **`isError=True, code=window_minimized`**、`resize` 严拒 **`isError=True, code=window_not_visible`**，`restore` 收敛实证 **`settled=True, was_minimized=True, minimized_after=False`**（`499.3 ms`），重复 `restore` `dispatched=False, already_normal=True`，紧接 `snapshot` `native_complete=True`；⑤ REPL `computer.js` 调 `resize_window` 实证 **`dispatch_returned=1, dispatch_unconfirmed=0`**（`54.1 ms`）；⑥ `batch(set_text, diff_from, snapshot_after=true)` 实证 `mode="delta", unchanged=17, changed=1`、`wait_for(visual)` 实证 `changed(polls=5, imgs=0)` + `settled(polls=4, imgs=0)`；⑦ 真实 AppKit `AXSheet`（`260×140 pt`）经绑定期缓存 `capture_visual` 实证 **`image_size=[520, 280]`、`source_pixel_size=[520, 280]`、`ax_walk=False`**（`64.5 ms`）。

<!-- RWI_WAVE5_WINDOWS_PROP_003_CLOSURE -->
## [Wave 5 Windows 侧全量闭环（`RWI-PROP-20261208-003` + `AUDIT-20261207-009` P3）· Win11 ARM64 生产已重部署并完成 5/5 真机独立回读 PASS · 双端 Wave 5 全部合流] Windows 原生无抢焦 `SetWindowPos` 尺寸调整与 `ShowWindowAsync` 窗口状态管理、内核句柄先固定防 TOCTOU、实机捕获并根治的 DWM 最大化/恢复几何竞态及唤醒重试超时防降级（2026-12-08，branch `feat/wave5-windows-prop-003-window-ops`）

- **职责边界（仅修改 `crates/rwi-windows/` 与状态/Win 治理文档，零触碰 `rwi-core`/`rwi-agent`/`rwi-mcp`/`rwi-macos`/`rwi-native-link`）**：基于 PR #19（`e932c80`）合入的 `rwi-core::WindowSize`/`WindowStateAction`/`Backend::{resize_window,set_window_state}` 与 `rwi-agent` 动态 `native_capabilities["window_geometry"]["implemented"]` 门控，完成 Windows 侧全部 Wave 5 纯 Rust 落地与 `AUDIT-20261207-009` 非阻断 P3 收口；经跨模型家族盲审（`magpie-codex:codex/gpt-5.6-luna`, `high`）与 Win11 真机验收当场闭环全部发现项。
- **核心纯 Rust 落地与离线回归单测（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-PROP-20261208-003`（Windows 窗口尺寸与状态管理原语 — `rwi-windows/src/{window_geometry_policy.rs, native/window_ops.rs, native.rs, native/capabilities.rs, input.rs, lib.rs}`）**：① 新增跨平台可测策略模块 `window_geometry_policy.rs`（`469` 行）：`select_owning_display`（优先全包含、兜底最大相交面积，支持边缘半出屏窗）、`validate_resize_within_bounds`（PMv2 物理工作区边界 `rcWork` 校验，越界拒止 `resize_exceeds_display`）、`validate_resize_window_state`（隐藏/最小化/遮盖拒止 `window_not_visible`、最大化拒止 `window_maximized`）、`plan_window_state`（对最小化窗显式放行 `restore`、最小化时 `maximize` 拒止 `window_minimized`、已达目标态诚实短回路 `already_minimized`/`already_maximized`/`already_normal`）及 `state_transition_settled`；② `native/window_ops.rs`（`311` 行）按盲审建议实现「先 `pinned_process_image_path_for_pid` 固定内核句柄 + 0 微信校验 → 再 `self.current()` 复核完整 `HWND/PID/process_created/native_epoch/class` 与 `grant.allows` → 再 `require_uipi_compatible`」彻底消除 TOCTOU；③ 派发 `SetWindowPos(SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)` / 单次 `ShowWindowAsync(SW_MINIMIZE | SW_MAXIMIZE | SW_RESTORE)` 前先递增 `input_counters.window_geometry_ops`（计入 `total_dispatches()`，保障 `Engine` `rejected_before_dispatch` 与不可重放契约），`ShowWindowAsync` 诚实返回 `activated: null` + 采样 `foreground_before`/`foreground_after`（绝不虚构因果激活证明）与 `goal_verified: false`；④ **实机验收捕获并当场修复的 Win32 DWM 真实缺陷**：初版 `ShowWindowAsync(SW_MAXIMIZE)` 后仅判 `IsZoomed` 即退出 settle，撞上 DWM 异步更新 `GetWindowRect` 竞态返回旧尺寸，遂升级 `state_transition_settled` 对最大化/恢复同时要求 `after_rect != before_rect` 并补齐离线回归单测；⑤ `capabilities.rs` 声明 `"window_geometry": {"implemented": true, "available": ..., "operations": ["resize_window","minimize","maximize","restore"], "coordinate_space": "device_physical_pixels_pmv2"}` 自动点亮双工具。
  2. **`AUDIT-20261207-009` P3 收口（`rwi-windows/src/{uia_walk.rs, uia/walk_ext.rs, uia_walk/wake_tests.rs}`）**：`should_adopt_wake_retry` 升级接收 `&WalkOutcome`，当初始遍历未因预算/错误截断而重试触发共享 2.5s 预算截断时，拒绝所有节点数少于初始遍历的重试（即使看到空 `UIADocument` 壳）以及所有未物化 `UIADocument` 的预算截断重试（即使节点数略多），仅允许已物化 `UIADocument` 且展开节点 `>= initial.len()` 的大型网页覆盖，并补齐可判别回归单测。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规（全部非债务文件 `<= 600` 行）、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,779 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **Win11 ARM64 生产重部署与 Wave 5 全套 5/5 真机独立回读验收（PASS · 严格 0 微信接触）**：
  - **生产二进制核验**：Win11 ARM64 `rwi-agent.exe`（SHA-256 `dfaf33f4c12e264105500913bbbe9d7967f90fdf72997b0f4342e1f2bbe63f77`，`PID 8320`，`Session 1`）+ macOS Host `rwi-mcp`（SHA-256 `5aefdbe2baa5e1bb0b5c8d886eea78aa7202b2846c85172777b4f2ff010c8350`）。
  - **5/5 真机验收实证（`overall_pass=true`，4/4 张 `3600×2182` 实拍截图 PIL `BAD=0`，残留 `0`；原始报告与指标位于 `outputs/validation/rwi-wave5-win11-acceptance-2026-12-08/{REPORT.zh-CN.md,metrics.json}`）**：
    1. **双机在线与 `<= 16 KiB` 预算**：`computer.targets({})` 耗时 **`37.27 ms`**、体积 **`14,597 B <= 16 KiB`**、`over_budget=null`；
    2. **`PROP-003` `computer.resize_window`**：后台 Edge 调尺寸至 `1280×840` 精确回读 `{x:20, y:20, width:1280, height:840}`、`activated=false`、前台保持不变（`no_focus_steal=true`）；跨租约复用同 `request_id` 严格报 `operation_payload_conflict` 零重放；`50×50` 拒止 `invalid_window_size`、`9999×9999` 拒止 `resize_exceeds_display`（`rejected_before_dispatch`）；
    3. **`PROP-003` `computer.window_state`**：`maximize` 稳定收敛至 `3626×2112`（`maximized_after=true`）且最大化态调 `resize` 拒止 `window_maximized`；`restore` 精确还原 `1280×840`；`minimize`（`minimized_after=true`）且最小化态 `maximize` 拒止 `window_minimized`；无前置截图 `restore`（`was_minimized=true, minimized_after=false, settled=true`）紧接 `computer.snapshot` 即刻通过；
    4. **跨端 `PROP-001` & `PROP-004` Win11 实证**：`computer.batch(set_text("WAVE5_DELTA_OK"), diff_from, snapshot_after=true)` 实测 `mode="delta"`、`unchanged_count=19`；`computer.wait_for(visual)` 纯像素画布重绘实测 `changed(polls=2, imgs=0)` + `settled(polls=3, imgs=0)`；
    5. **环境清零与 PIL 校验**：`leftover_apps=0`、`leftover_tasks=0`、`temp_exists=false`、`rwi-agent` 在线（`PID 8320`, `Session 1`），4/4 PNG 严格 PIL `BAD=0`。
- **独立终审 `AUDIT-20261208-002` Windows 专属 `C1`（`RWI-TICKET-20261208-005`）整改闭环（branch `fix/audit-20261208-002-win-c1` · 仅改 `crates/rwi-windows/`）**：
  1. **C1.1 非阻塞 `SetWindowPos` 与卡死窗守卫**：`resize_window_impl` 改用 `SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS` + `IsHungAppWindow` 前置拒止（`window_unresponsive`）+ 有界只读 `600ms/20ms` 稳定轮询（`resize_transition_settled`），并收紧 `native_call` RAII 作用域仅包裹 Win32 派发瞬间（不覆盖只读轮询）；
  2. **C1.2 派发前完整纪元 / 屏幕边界漂移与早返复核**：`verify_dispatch_epoch` 统一覆盖 `resize_window_impl` 与 `set_window_state_impl`（含 `already_minimized`/`already_maximized`/`already_normal` 早返路径），派发前复核 `HWND/PID/process_created/native_epoch/class` + `PinnedProcessHandle::process_created()` + 实时显示器工作区漂移校验（`validate_resize_monitor_freshness` -> `resize_exceeds_display` / `window_monitor_changed`），轮询与 post-dispatch 观测亦按纪元匹配过滤；
  3. **C1.3 UWP `ApplicationFrameHost.exe` 托管 `CoreWindow` 与 UIPI 双向 fail-closed**：`app_icon::resolve_hosted_uwp_core_window_for_hwnd` 返回精确 `(core_hwnd, core_pid)`，与内核句柄固定后的 `core_birth`、`image_path` 及 `aumid` 组成 `UwpCoreWindowAttestation` 在固定后与派发前双重复核；未解析 `ApplicationFrameHost.exe`（含 `owner_name=None`）与未知 UIPI 探针（`uipi_blocked=None`）一律 fail-closed（`target_identity_unavailable` / `target_uipi_unknown`），AUMID/路径含微信变体一律拒止 `target_excluded`；6/6 离线门禁全绿（`cargo test` **`1,782 passed, 0 failed`**，6 文件均 `<= 583` 行）并经跨模型盲审两轮验证 **APPROVE（0 P0–P3）**。

<!-- RWI_WAVE5_MAC_SHARED_PROP_001_004_CLOSURE -->
## [Wave 5（Track B Run 4 全部 4 项高 ROI 纯 Rust 提案 `RWI-PROP-20261208-001` ~ `004`）+ `AUDIT-20261207-009` 3 项非阻断 P3 收口 · Mac + 共享层全量闭环并完成 6/6 实机独立回读 PASS · 共享契约已向 Win 端就绪] `batch` 内联语义差分与 `observation_ref`、macOS `AXLink` 角色对称与 `AXSheet` 显示过滤器精确截屏、窗口尺寸/状态管理原语、`wait_for(visual)` 纯 Rust 像素变化/稳定等待（2026-12-08，branch `feat/wave5-mac-shared-prop-001-004`）

- **职责边界（零修改 `crates/rwi-windows/`）**：在 `AUDIT-20261207-009` 8/8 PASS 双端稳定基线（`origin/main` `da93669`）上完成全部 Mac + 共享层 Wave 5 提案及 3 项 P3 收口；`rwi-core::Backend` 提供默认 `capability_unavailable` 退化实现且 `rwi-agent/src/runtime/capabilities.rs` 按 Win 端协同建议以 `native_capabilities["window_geometry"]["implemented"]` 动态声明能力，确保 Windows ARM64 `xwin clippy -D warnings` 0 告警且 Win 侧后续只需纯改 `crates/rwi-windows/` 即可接线 `PROP-003`。
- **Wave 5 四项提案与 `AUDIT-20261207-009` P3 明细（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-PROP-20261208-001`（`computer.batch` `snapshot_after` 内联语义差分与 `observation_ref` — `rwi-mcp/src/gateway/convenience/{batch/schema.rs, batch/snapshot_after.rs, batch.rs, dispatch.rs}`）**：① `BatchArgs` 新增可选 `diff_from`（`1..=128 B`，`snapshot_after=false` 时拒止）与 `snapshot_limit`（`1..=128`，默认 `64` 与 `computer.snapshot` 对齐）；② 新增 `batch/snapshot_after.rs` 与 `BatchPresentation` 契约，在 `snapshot_after=true` 时调用 `Presentation::retain_observation` 输出 `observation_ref`/`native_complete`/`elements`/`available_controls`，传入 `diff_from` 时复用 `snapshot_diff::apply_snapshot_diff` 全部 Rubric v1.7 守卫（`target`/`window`/`pid`/`native_epoch`/`root_element`/`projected_limit`/唯一 ID 与成本自适应 `full_fallback`）；补齐离线单测。
  2. **`RWI-PROP-20261208-002`（macOS `AXLink` 角色对称 + `AXSheet` 显示过滤器精确截屏 — `rwi-mcp/src/gateway/convenience/{controls.rs, tests/controls.rs}`、`rwi-macos/src/{capture/sheet_filter.rs, capture.rs, native.rs, native/metadata.rs, native/backend.rs, native/visual.rs}`）**：① `controls.rs` 新增 `ax_interactive_role` 补齐 `AXLink`/`AXButton`/`AXCheckBox`/`AXRadioButton`/`AXPopUpButton`/`AXMenuButton`/`AXSlider`/`AXMenuItem`/`AXTab` 等（严守不放行未探查 `AXTextField`/`AXTextArea`/`AXComboBox` 保护密码框，排除 `AXStaticText`/`AXGroup`/`AXImage` 防噪声）；② 新增 `capture/sheet_filter.rs` 为已验证 `AXSheet` 启用 `SCContentFilter(initWithDisplay:includingWindows:@[selected])` + 显示局部逻辑 `sourceRect` 截屏（严守单屏包含、PID/边界与 `pointPixelScale` 校验，跨屏 fail-closed），消除 `initWithDesktopIndependentWindow:` 截取附着 Sheet 误返父窗缩放图缺陷并补单测。
  3. **`RWI-PROP-20261208-003`（双端窗口尺寸与状态管理共享契约 + macOS 纯 Rust 实现 — `rwi-core/src/{window_geometry.rs, engine_window.rs, backend.rs, device/{api.rs, catalog.rs, catalog/window_tools.rs}}`、`rwi-agent/src/{observed_backend.rs, executor.rs, runtime/capabilities.rs}`、`rwi-mcp/src/gateway/{tools.rs, convenience.rs, convenience/{window_manage.rs, dispatch.rs}, companion_live/config.rs, repl/trace/summary.rs}`、`rwi-macos/src/{desktop.rs, desktop/{backend.rs, window_ops.rs}, native.rs, native/{backend.rs, metadata/window_geometry.rs}}`）**：① 新增租约+持久化不可重放 `request_id` 账本驱动的 `computer.resize_window`（`64..=16384`）与 `computer.window_state`（`minimize`/`maximize`/`restore`，无需前置截屏）；② macOS 纯 Rust 落地 `AXSize`（先验 `attribute_settable("AXSize")` 与屏宽边界）、`AXMinimized`（最小化与经 `_AXUIElementGetWindow` 遍历 `AXWindows` 恢复最小化窗）、安全 `Maximize`（不进入原生 FullScreen Space 且记忆 `pre_maximize_rect` 供 `restore` 还原）及实机捕获修复的 `display_for_window`（支持贴底/Dock 边缘窗口按最大交集面积解析所属未旋转屏）。
  4. **`RWI-PROP-20261208-004`（只读 `WaitCondition::Visual` 纯 Rust 像素变化/稳定等待 — `rwi-imaging/src/{compare.rs, lib.rs}`、`rwi-mcp/src/gateway/convenience/{wait_for.rs, wait_for/{schema.rs, polls.rs, visual.rs}}`）**：① `rwi-imaging` 新增带取消检查点的 `compare_rasters` 计算像素变化率与尺寸变更；② 拆解 `wait_for.rs` 为 4 个 `<= 304` 行子模块（`wait_for.rs` / `schema.rs` 266 行 / `polls.rs` 254 行 / `visual.rs` 304 行）并新增 `WaitCondition::Visual { mode: "changed" | "settled", min_changed_ratio, settle_ms, max_edge }`，轮询只读 `computer.capture_visual(feedback="exclude")` 零租约、零抢焦、绝不向 LLM 回传中间 PNG，补齐离线单测。
  5. **`AUDIT-20261207-009` 3 项非阻断 P3 收口**：① `table_rows.rs` 新增 `classify_attr_result` 经 `ffi::attribute_is_absent` 区分真实 AX 读取错误（`-25204` 等计入 `child_reads_failed` + `children_truncated = true`）与正常属性缺席；② `ax_walk.rs` 抽取共享 `is_absent_ax_children` 由 `ax_tree` 与单测共同调用；③ `rwi-core/src/lib.rs` 精简 `Element::action_revision` 注释行。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,775 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产原子重部署与 Wave 5 全套 6/6 实机独立回读验收（PASS · 严格 0 微信接触）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `5aefdbe2baa5e1bb0b5c8d886eea78aa7202b2846c85172777b4f2ff010c8350`）与原证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 签名 `RWI Agent.app`（SHA-256 `1e66aa6b0665eb7105c648774e26b18832677070c3d8e648dc0e3cb6a24d9110`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，PID `28625`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **6/6 实机验收实证（隔离 AppKit 夹具，已彻底清理 `CLEAN_ZERO_FIXTURE_PROCS`）**：① `computer.targets({})` **`14,564 B <= 16 KiB`**（`over_budget=None`、4/4 macOS 27.3 TCC 全 `true`）；② `PROP-002` 无动作禁用 `AXLink`（`Wave5-Inline-Link`）成功出现在 `snapshot` 且 `native_complete=True`；③ `PROP-001` `computer.batch(set_text, diff_from=obs1, snapshot_after=true)` 实测 **`mode="delta"`、`unchanged=13`、`changed_len=1`、`observation_ref` 经 `computer.controls` 回读通过（`327.2 ms`）**；④ `PROP-003` `resize_window(640×420)` 实证窗口精确变为 `[180, 577, 640, 420]`（`54.4 ms`），`window_state` 完整闭环 **`maximize(1800×1131) → restore(640×420) → minimize → restore(post_snapshot=OK)`**；⑤ `PROP-004` 延迟纯像素画布重绘（零 AX 变化）实测 `wait_for(visual, changed)` 精准捕获（`ratio=0.230`, `polls=2`, `221.8 ms`, `imgs=0`）+ `settled`（`stable_ms=450`, `491.1 ms`, `imgs=0`）；⑥ `PROP-002` 真实 AppKit `AXSheet`（`260×140 pt`）显示过滤器截屏实测 **`captured_original_size=[520, 280]`**（精确 2x Retina Sheet 尺寸，零父窗缩放）、`Sheet-OK` 精准锚定（`60.9 ms`）。

<!-- RWI_AUDIT_20261207_008_MAC_SHARED_CLOSURE -->
## [独立终审 `AUDIT-20261207-008` Mac + 共享层全部整改项（`B1` / `C1` / P3 / Rubric v1.7）+ 实机捕获双缺陷全量闭环 · Mac 生产已原子重部署并完成 6/6 实机独立回读 PASS] `diff_from` 投影等价全链 fail-closed、`table_rows` 256 上限截断诚实计账、`Element::action_revision` 与叶子 `AXChildren` 实机缺陷修复（2026-12-07，branch `fix/audit-20261207-008-mac-shared`）

- **职责边界（零修改 `crates/rwi-windows/`）**：基于 `origin/main`（`a6a9398`）全量关闭 Track C `AUDIT-20261207-008` 分配至 Mac 与共享层的 `B1`（`RWI-TICKET-20261207-020` · P1 BLOCKER）、`C1`（`RWI-TICKET-20261207-021` · P2 CONDITION）、两项 P3 顺手优化与 [independent-audit-rubric.md](../governance/independent-audit-rubric.md) **v1.7** 治理升级；Windows 专属 `C2`（`RWI-TICKET-20261207-022`）由长驻 Win 端线程独立分支闭环。
- **核心纯 Rust 代码与离线回归单测闭环（严守 Rubric v1.7 与非债务文件 `<= 600` 行门禁）**：
  1. **`B1`（`RWI-TICKET-20261207-020` · `rwi-mcp/src/gateway/{presentation/cache.rs, presentation.rs, convenience/{dispatch.rs, snapshot_diff.rs}}`）**：① **`B1a` & `B1b`**：在 `Presentation` 缓存 `Entry` 原始 `data` 外侧新增 `root_element: Option<String>` 与 `projected_limit: Option<usize>`（新增 `DiffObservation` 返回结构，保持 `computer.result` 与 `metadata_sha256` 100% 字节不变），`apply_snapshot_diff` 严格校验 `prev.root_element == current_root_element`（覆盖 Windows/旧版 Agent `adapter_status` 缺省 `root_element` 形态）及 `prev.projected_limit == Some(limit)`，跨 `limit`（如 `limit=2 → limit=64`）必须 `full_fallback("limit_changed")` 杜绝前次未交付控件静默蒸发；② **`B1c`**：强制要求前后 `scene.binding.native_epoch` 非空且严格相等（否则 `full_fallback("window_epoch_changed")`），并拒止前后重复或空元素 `id`（`full_fallback("unstable_element_ids")`）；补齐全量离线单测覆盖跨 `limit`、Windows 无元数据跨 `root_element`、`metadata_sha256` 不变性、`native_epoch` 变更/空白及前后重复 ID。
  2. **`C1`（`RWI-TICKET-20261207-021` · `rwi-macos/src/native/{ax_walk/table_rows.rs, ax_walk.rs}`）**：`TableChildren` 新增 `dropped_children: usize`，抽离纯函数 `merge_table_children` 对超 256 上限被截断的唯一结构子节点（及超 256 的 `AXColumns` 读取失败）精确计账，并在 `ax_walk.rs` 根与节点循环同步累加 `coverage.dropped_queue_nodes += tbl.dropped_children` 及置父节点 `children_truncated = true`（确保 `complete: false`）；补齐 255 可见行 + 5 结构子项（含重复项）单测。
  3. **实机验收顺带捕获并当场修复的两处真实缺陷（`rwi-core/src/{lib.rs, tests/contracts.rs}`、`rwi-macos/src/native/ax_walk.rs`）**：① `Element::action_revision` 剥离纯遍历期提示字段 `children_truncated`（单元素 `act_checked` 复核不重走子树，避免对截断容器/叶子按钮误报 `revision_matches_reference: false`），保留全部语义与几何字段并补单测；② `ax_walk.rs` 对 `node.children()` 返回的 `AXError -25205/-25212`（叶子 `NSButton` 等天然无 `AXChildren`）通过 `ffi::attribute_is_absent(err, "AXChildren")` 区分于真实 AX 读取故障（`-25204`/`native_array_budget` 等仍严格 fail-closed 计 `child_reads_failed` 并标 `children_truncated = true`），令健康 AppKit 窗口恢复真实 `native_complete = true` 并补单测。
  4. **P3 顺手收口与 Rubric v1.7（`rwi-core/src/scroll_options.rs`、`rwi-mcp/src/gateway/convenience/schema.rs`、`docs/governance/independent-audit-rubric.md`）**：`ScrollDelta::parse` 标量分支补 `.trim()` 与单测；`ScrollArgs.delta_x` 文档明确双端正负方向约定（macOS 负值右滚 / Windows 正值右滚）；[independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.7**（Pillar 2 & 8 缓存投影增量等价门禁、Pillar 4 虚拟表截断计账、Pillar 5 值语义故障谓词）。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,759 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产原子重部署与 6/6 实机独立回读验收（PASS · 严格 0 微信接触）**：
  - **生产二进制核验**：`rwi-mcp`（SHA-256 `af6f4df1f550fbe05d119c6b24404f9b1b0ef6f36171ee11973ea8395ee797e0`）与原证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 签名 `RWI Agent.app`（SHA-256 `7db3a5f341cd74f8114f6a04c835a5d8d984e63db19c370d9b181efd990f0739`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，PID `88886`，**4/4 macOS 27.3 TCC 全 `true`**）。
  - **6/6 实机验收实证（隔离 AppKit 夹具，已彻底清理 `CLEAN_ZERO_FIXTURE_PROCS`）**：① 双机在线 `computer.targets({})` **`14,503 B <= 16 KiB`**（`51.5 ms`、`over_budget=None`、`mac-host` & `win11-vm` 均 `available`）；② `snapshot(limit=2)` 返回 `2/11` 控件且健康窗口实证 **`native_complete=True`**；③ 直接复现 Track C `B1b` 场景 `snapshot(limit=64, diff_from=obs1)` 实测 **`mode="full_fallback"`、`fallback_reason="limit_changed"`、完整返回全部 11 控件（`93.1 ms`）**；④ `computer.click(at: {kind:"element", action:"AXPress"})` 点击 `AuditBtn-1` 一次通过（`185.5 ms`）；⑤ 同 `limit=64` 增量 `snapshot(diff_from=obs2)` 实测 **`mode="delta"`、`unchanged=10`、精准捕获 `AuditBtn-1 (clicked 1)` 变更、体积 `1,985 B → 264 B`（-86.7%，`96.8 ms`）**；⑥ 跨 `root_element=AXScrollArea` 传 `diff_from=obs3` 实测 **`mode="full_fallback"`、`fallback_reason="root_element_changed"`、完整返回 `['SubPanel-Alpha', 'SubPanel-Beta']`（`91.9 ms`）**。

<!-- RWI_WAVE4_WINDOWS_PROP_006_009_CLOSURE -->
## [Wave 4 Windows 侧全量闭环（`RWI-PROP-20261207-006` / `008` / `009` + `AUDIT-20261207-007` 2 项 P3 加固）· Win11 ARM64 生产已重部署并完成 6/6 真机独立回读 PASS · 双端 Wave 4 全部合流] Windows UIA 零额外 COM IPC 离屏虚拟行剪枝、修饰键与 1..=3 连击平衡编码、`MOUSEEVENTF_HWHEEL` 水平/双轴滚轮及内核句柄 PID 固定与回调空指针防御（2026-12-07，branch `feat/wave4-windows-prop-006-009`）

- **职责边界（仅修改 `crates/rwi-windows/` 与状态/Win 治理文档，零触碰 `rwi-core`/`rwi-macos`/`rwi-mcp`/`rwi-native-link`）**：基于 PR #15（`39dbde1`）合入的 `rwi-core` 共享契约（`ClickGestureOptions` / `KeyModifier` / `ScrollDelta`），完成全部 Windows 侧 Wave 4 纯 Rust 落地与 `AUDIT-20261207-007` 两条非阻断 P3 加固；跨模型家族盲审（`magpie-codex:codex/gpt-5.6-luna`, `high`）0 P0 / 0 P1。
- **核心纯 Rust 落地与离线回归单测（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-PROP-20261207-006`（Windows UIA 离屏虚拟行剪枝 — `rwi-windows/src/{uia_semantics.rs, uia_walk.rs, uia/walk_ext.rs, uia.rs, uia/target.rs, uia_walk/offscreen_tests.rs}`）**：① 新增 `RowContainerScope`、`row_container_scope` 与 `is_prunable_offscreen_row`，严格仅在 `CachedIsOffscreen == Some(true)`（零额外 COM IPC）时跳过 `UIAList`/`UIATable`/`UIADataGrid`/`UIATree`/`UIATreeItem` 下的离屏行（`UIAListItem`/`UIADataItem`/`UIATreeItem`），保留结构列头与 `None`/可见行，跨透明 Web 包装器继承容器作用域；② `run_bounded_uia_walk` 与 `resolve_scoped_root_bfs` 双路径同源剪枝（`UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED = 2048` 防 DoS 上限），保证超过 256 兄弟上限的滚屏可见行既可被发现也可被 `root_element`/`click` 命中；③ 与 Mac 统一输出 `offscreen_rows_omitted`、标记父容器 `children_truncated = true`、诚实置 `complete = false` 与截断原因 `"offscreen_rows_omitted"`（不阻断 Chromium 惰性唤醒）；新增 5 项离线单测（覆盖 500 行滚屏至第 300–311 行、兄弟工具栏零饿死、2048 上限、聚焦行保留与 `resolve_scoped_root_bfs` 一致性）。
  2. **`RWI-PROP-20261207-008`（Windows 修饰键点击与 `click_count: 1..=3` — `rwi-windows/src/{input_plan.rs, input_plan/tests.rs, input.rs, input/tests.rs}`）**：① 消费 `rwi_core::parse_click_value` 解析 `click_count: 1..=3` 与 `modifiers`（`Control`→`0x11`、`Alt`→`0x12`、`Shift`→`0x10`、`Command`→`0x5b` 且要求 `desktop_keys` 策略门禁），诚实拒止 macOS 实验 `ClickDeliveryOptions`（`capability_unavailable`）与普通字符串；② 每次 `Batch::Click { right, modifiers }` 为单次平衡原子 `SendInput` 批次（`move → mod_downs → mouse down/up → rev mod_ups`），`releases` 完整包含鼠标抬起与全部逆序修饰键抬起（含 `0x5b` `KEYEVENTF_EXTENDEDKEY`），杜绝部分插入卡键并与 `physical_input_clear` 兼容；拆出 `input_plan/tests.rs` 与 `input/tests.rs` 补齐跨平台与原生 `encode_batch` 回归单测。
  3. **`RWI-PROP-20261207-009`（Windows `MOUSEEVENTF_HWHEEL` 水平与双轴滚轮 — `rwi-windows/src/{input_plan.rs, input_plan/tests.rs, input.rs, input/tests.rs}`）**：消费 `rwi_core::ScrollDelta::parse(value, 1200)` 并校验双轴 `120` 整数倍与至少一轴非零，在 `Batch::Wheel { delta_x, delta_y }` 中按非零分量发出原生 `MOUSEEVENTF_WHEEL` 与 `MOUSEEVENTF_HWHEEL (0x01000)`，保持纯垂直标量整数协议 100% 向后兼容并补单测。
  4. **`AUDIT-20261207-007` 2 项非阻断 P3 加固（`rwi-windows/src/{desktop/integrity.rs, uia/walk_ext.rs, app_icon/shell.rs, desktop.rs}`）**：① 新增 `PinnedProcessHandle` 与 `pinned_process_image_path_for_pid`，`NativeWakeHost` 在打开内核句柄后二次校验 `GetWindowThreadProcessId` 并全程持有只读句柄直至 `send_wm_getobject` 结束（发送前逐窗复查 `IsWindow` 与 PID），从内核层消除微秒级 PID 复用窗口；② `app_icon/shell.rs`（3 处）与 `desktop.rs`（2 处）历史 `extern "system"` 枚举回调全部统一为 `as_mut()` 空指针防御（`desktop.rs` 严守 600 行）。
  5. **`AUDIT-20261207-008` Win 专属条件项 `C2`（`RWI-TICKET-20261207-022`）与 2 项 P3 补强（`rwi-windows/src/{uia_walk.rs, uia/walk_ext.rs, uia.rs, uia/target.rs, uia_walk/{wake_tests.rs,offscreen_tests.rs}}`，branch `fix/audit-20261207-008-win-c2`）**：① 抽离纯 Rust 判定 `should_adopt_wake_retry` 保护 `walk_ext.rs` 唤醒重试不因 UIA 重建瞬态空/单节点帧覆盖更丰富的初始遍历或静默丢失 `offscreen_rows_omitted` / 误置 `complete=true`，新增可判别回归单测 `should_adopt_wake_retry_preserves_richer_initial_walk_during_uia_rebuild`；② 命中 `2048` 离屏扫描上限改用独立截断文案 `"2048 offscreen-row scan budget; coverage incomplete"` 与 `512` 节点预算区分；③ `uia::Walk` 新增 `#[serde(skip_serializing_if = "Option::is_none")] pub root_element: Option<String>`，全窗遍历零额外字节、局部 `root_element` 钻取精准透出并与 `rwi-mcp` 差分 `root_element_changed` 隔离对齐。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,757 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **Win11 ARM64 生产重部署与 Wave 4 全套 6/6 真机独立回读验收（PASS · 严格 0 微信接触）**：
  - **生产二进制核验**：Win11 ARM64 `rwi-agent.exe`（SHA-256 `01bd9524c937e92ddc6b7fb4225bf17d185ef1c157d3a69bbe4264735baa8fcd`，`PID 7840`，`Session 1`）+ macOS Host `rwi-mcp`（SHA-256 `8ce8a6d61c46918dfde8f3451acbc6acf4bd10e3f36695a740b9fc81db22ece6`）。
  - **6/6 真机验收实证（`overall_pass=true`，3/3 张 `4096×2228` 实拍截图 PIL `BAD=0`，残留 `0`；原始报告与指标位于 `outputs/validation/rwi-wave4-win11-acceptance-2026-12-07/{REPORT.zh-CN.md,metrics.json}`）**：
    1. **双机在线与 `<= 16 KiB` 预算**：`computer.targets({})` 耗时 **`265.82 ms`**、体积 **`14,482 B <= 16 KiB`**、`over_budget=null`；
    2. **`PROP-006` 400 行虚拟列表离屏剪枝与 `Walk.root_element` 透出**：隔离 Edge 加载滚动至第 302–307 行的 400 行 `<div role="list">` + 兄弟工具栏，实测 **`offscreen_rows_omitted=392`**、`complete=false`、`truncation="offscreen_rows_omitted"`、`Wave4VirtualList.children_truncated=true`、`RowItem-0` 已剪枝，超过 256 上限的 **`RowItem-305` 成功发现、`root_element` 钻取 PASS（全窗不输出 `root_element`、钻取精确透出 `Walk.root_element == row_305.id`）且点击回读 `ROW_CLICKED:305`**，兄弟 `Toolbar Action` 完整保留；
    3. **`PROP-007` Win11 `snapshot(diff_from)` 与 `root_element_changed` 隔离**：点击 `Toolbar Action` 后实测 `mode="delta"`、`unchanged_count=29`、体积 **`7,066 B → 1,566 B`（-77.8%）**，未知基线诚实 `mode="full_fallback"`，跨 `root_element` 差分实测 `mode="full_fallback"`（`fallback_reason="root_element_changed"`）；
    4. **`PROP-008` 三击与修饰键点击 + 零卡键**：`click_count=3, modifiers=["control","shift"]` 独立回读 **`CLICK:detail=3,ctrl=1,shift=1,alt=0`**，`modifiers=["alt"]` 独立回读 **`CLICK:detail=1,ctrl=0,shift=0,alt=1`**，两次操作后 `computer.recover_input` 均实证 **0 卡键**；
    5. **`PROP-009` 水平与双轴滚轮 + 负例拒止**：`delta_x=360, delta_y=0` 独立回读 **`SCROLL:x=300,y=0,wx=300,wy=0`**，`delta_x=-120, delta_y=-240` 独立回读 **`SCROLL:x=200,y=115,wx=-100,wy=0`**；非 120 倍数 `delta_x=100` 严守 `invalid_scroll`，双零 `(0,0)` 严守 `invalid_arguments`；
    6. **环境清零与 PIL 校验**：`leftover_apps=0`、`leftover_tasks=0`、`temp_exists=false`、`rwi-agent` 在线（`PID 7840`），3/3 PNG 严格 PIL `BAD=0`。

<!-- RWI_WAVE4_MAC_SHARED_2026_12_07 -->
## [Wave 4（Track B Run 3 全部 4 项高分纯 Rust 提案 `RWI-PROP-20261207-006` ~ `009`）+ `AUDIT-20261207-007` P3 加固 · Mac + 共享层全量闭环并完成 5/5 实机独立回读 PASS · Win 侧已同步共享契约并并行推进] macOS `AXVisibleRows` 虚拟表/大纲剪枝、`SnapshotArgs.diff_from` 语义差分与自适应回退、修饰键点击与 1..=3 连击、水平滚动 `delta_x` 及 P3 故障守卫加固（2026-12-07，branch `feat/wave4-mac-shared-prop-006-009`）

- **职责边界与并行协同（零改动 `crates/rwi-windows/`）**：在 `AUDIT-20261207-007` 全双端 `APPROVE`（8/8 PASS）基线（`origin/main` `aee0c76`）上，本端落地全部属于 Mac（`rwi-macos`）与共享层（`rwi-core`/`rwi-mcp`）的 Wave 4 提案与两条 P3 加固；不修改 `Intent` 枚举变体、零破坏 `rwi-windows` 编译（Windows ARM64 `xwin clippy -D warnings` 0 告警），并已提前向长驻 Win 端线程同步共享契约（`KeyModifier` / `ClickGestureOptions` / `ScrollDelta`）以支持 Win 侧并行推进 `PROP-006` 并在合流后直接接线 `PROP-008` / `PROP-009`。
- **Wave 4 四项提案与 P3 加固明细（全仓非债务文件 `<= 600` 行）**：
  1. **`RWI-PROP-20261207-006`（macOS `AXVisibleRows` 虚拟表/大纲剪枝 — `rwi-macos/src/{ffi.rs, native/coverage.rs, native/ax_walk.rs, native/ax_walk/table_rows.rs}`）**：① `ffi.rs` 新增零物化 `Cf::array_len()`（`CFArrayGetCount`），读取 500+ 行 `AXRows`/`AXChildren` 总数不再触发 `native_array_budget`；② `table_rows.rs` 对 `AXTable`/`AXOutline` 优先读取 `AXVisibleRows` 并保留去重后的 `AXHeader`/`AXColumns` 结构子节点（缺失或为空时回退 `AXChildren`），诚实计入 `coverage.offscreen_rows_omitted`、置父表 `children_truncated = true` 并将 `complete` 诚实置为 `false`（`reasons` 含 `"offscreen_rows_omitted"`）；③ 补齐 500 行 `CFArray` 真实 CoreFoundation 长度单测与截断算术单测。
  2. **`RWI-PROP-20261207-007`（`SnapshotArgs.diff_from` 平台无关语义差分 — `rwi-mcp/src/gateway/{presentation.rs, presentation/cache.rs, convenience/{schema.rs, dispatch.rs, snapshot_diff.rs}}`）**：① 拆出 `presentation/cache.rs`（`presentation.rs` 降至 473 行），在 `Entry` 侧存储不改变 `entry.data`/`metadata_sha256` 的 `target` 标记与非续期 `observation_for_diff`；② `computer.snapshot` 在传入 `diff_from` 时仍始终采集新鲜 `frame`/`view_id`/`observation_ref`/遮挡状态，按稳定 `element.id` 计算 `added`/`removed`/`changed`/`unchanged_count`，在缓存过期、跨 `target`/跨窗/跨 `root_element` 或差分体积 `>=` 全量 `elements` 时自动 `mode: "full_fallback"` 诚实返回全量；未传 `diff_from` 100% 字节级向后兼容。
  3. **`RWI-PROP-20261207-008`（双端共享契约 + macOS 修饰键点击与 `click_count: 1..=3` — `rwi-core/src/{click_options.rs, lib.rs, engine_mutation.rs, checked_action.rs}`、`rwi-mcp/src/gateway/convenience/{schema.rs, click.rs, batch/{schema.rs, batch.rs}}`、`rwi-macos/src/{background.rs, native/input/{request.rs, mouse_gesture.rs, continuation.rs, input.rs}}`）**：① 新增 `KeyModifier` / `ClickGestureOptions` / `parse_click_value`，保持普通单/双击 `value: None` 字节级兼容且与 `ClickDeliveryOptions` / 原生 AX 动作严格互斥；② 扩展 `ClickArgs` 与 `BatchAction::Click` 支持 `click_count: 1..=3` 与 `modifiers`；③ 实机验收捕获并修复两处 macOS 真实缺陷：`read_input_batch_for_kind` 按 `Kind::for_click_count(intent, click_count)` 采样 `AXFocusedUIElement` 解决三击 `focus_unknown`，以及新增 `background::prepare_pointer_with_flags` 仅写入显式请求的修饰标志（解决 `stamp()` 硬清空 `CGEventFlags::empty()` 致修饰键丢失，且仍绝不继承宿主残留键）。
  4. **`RWI-PROP-20261207-009`（双端共享契约 + macOS 水平滚动 `delta_x` — `rwi-core/src/scroll_options.rs`、`rwi-mcp/src/gateway/convenience/{schema.rs, inputs.rs, batch/{schema.rs, batch.rs}}`、`rwi-macos/src/native/input.rs`）**：① 新增 `ScrollDelta`（`delta_x == 0` 沿用原有标量整数字符串编码，`delta_x != 0` 编码 JSON `{"delta_x", "delta_y"}`，拒止双零与越界）；② macOS `delta_x != 0` 时发出 2 轴像素滚轮事件 `CGEvent::new_scroll_event(..., 2, delta_y, delta_x, 0)`；同步支持 `ScrollArgs` 与 `BatchAction::Scroll`。
  5. **`AUDIT-20261207-007` P3 加固（`targets_budget.rs` + `batch/text_steps.rs` + `batch/focus_tests.rs`）**：① `targets_budget.rs` 按 `_` 分词匹配故障词根（排除 `ax_error_preserved`）并经 `is_truthy_fault_value` 忽略 `Bool(false)` / `0` / `""` / `[]` 等健康假值，统一 5 处调用点；② `text_steps.rs` `rejected_before_dispatch` 增加 `&& receipt["dispatch"] != "returned"` 防御矛盾回执。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,749 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产重部署与 Wave 4 全套 5/5 实机独立回读验收（PASS · 严格 0 微信接触）**：
  - 生产二进制：`rwi-mcp`（SHA-256 `8ce8a6d61c46918dfde8f3451acbc6acf4bd10e3f36695a740b9fc81db22ece6`）与原证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 签名 `RWI Agent.app`（SHA-256 `4d333342ba6725d2f0cbd3dbbe996f18a00ca0e7fe963d3aff324cce79ec8893`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，PID `29918`，**4/4 macOS 27.3 TCC 完整**）。
  - 5/5 实机独立回读实证（隔离 AppKit 夹具，已清理）：① 双机在线 `computer.targets({})` **`14,497 B <= 16 KiB`**（`75.9 ms`、`over_budget=None`）；② `PROP-006` 500 行虚拟 `NSTableView` 实测 `observe` `175.5 ms`、**`offscreen_rows_omitted=493`**、`complete=false`、`AXTable.children_truncated=true`、`total_els=29` 且兄弟按钮/控件无饿死；③ `PROP-007` 点击按钮变更标题后 `snapshot(diff_from)` 实测 `124.7 ms`、`mode="delta"`、`unchanged=8`、精准检出 `Wave4 Sibling Action (1)` 变更且体积 **`1,737 B → 250 B`（-85.6%）**，未知基线诚实 `mode="full_fallback"`；④ `PROP-008` `computer.click(click_count=3, modifiers=["command","shift"])` 实测 `222.3 ms`、AppKit 独立回读 **`click=3,cmd=1,shift=1`**；⑤ `PROP-009` `computer.scroll(delta_x=-240, delta_y=0)` 实测 `203.7 ms`、AppKit 独立回读 **`scrollX=240`**。

<!-- RWI_AUDIT_20261207_005_006_WIN11_CLOSURE -->
## [独立终审 `AUDIT-20261207-005` / `006` Windows 专属全部阻断项（B3 Win / B4 Win）与高运维生产同步（C2）全量闭环 · Win11 ARM64 生产已重部署并完成 6/6 真机验收 PASS · 主干双端阻断归零] Fail-Closed 微信/企业微信零消息唤醒、Edge 子渲染窗 UIA 唤醒、透明容器跳过/动作 BFS/局部 `root_element` 统一与故障传播、`application.rs` `catch_unwind` 收口及 Win11 ARM64 实机终验（2026-12-07，PR #13 `fix/rwi-windows-audit-005-b3-b4`）

- **职责边界（仅修改 `crates/rwi-windows/` 与状态/Win 治理文档，零触碰 `rwi-macos`/`rwi-mcp`/`rwi-native-link`）**：响应 Track C 独立终审 `AUDIT-20261207-005` 与 `AUDIT-20261207-006` 留存的最后 3 项 Windows 专属工单（`B3 Win` `RWI-TICKET-20261207-015`、`B4 Win` `RWI-TICKET-20261207-016`、`C2` `RWI-TICKET-20261207-004`），并完整验证 PR #7–#14 累积全部 Windows 能力（UWP 归属穿透、长路径扩容、Chromium/Edge 惰性 UIA 唤醒与透明容器跳过、`root_element` 子树钻取、`computer.batch` 文本/按键/`set_text`、双机在线 `<= 16 KiB` 预算）。
- **核心纯 Rust 代码与离线回归单测闭环（严守 Rubric v1.6 与非债务文件 `<= 600` 行门禁）**：
  1. **`B3 Win`（`crates/rwi-windows/src/{uia_semantics.rs, desktop/integrity.rs, uia_walk.rs, uia/walk_ext.rs, uia_walk/wake_tests.rs}`）**：① `is_excluded_wechat_process` 补齐 Unicode 小写子串匹配覆盖全部 8 组名称（`wechat`/`weixin`/`wxwork`/`wework`/`wecom`/`微信`/`企业微信`/`企業微信`，拦截完整路径与辅助子进程）；② 新增 `process_image_path_for_pid`（`ERROR_INSUFFICIENT_BUFFER` 有界扩容 `512→32768`），`NativeWakeHost::process_identity` 在发任何 Win32 消息前先复核实时 `GetWindowThreadProcessId` 并按完整路径 fail-closed（`None => return false`，严格零消息接触未知/提权/微信进程）；③ `run_chromium_uia_wake` 校验 `SendMessageTimeoutW != 0` 后才 settle 与重试；④ 真机实测发现常规无 `--force-renderer-accessibility` Microsoft Edge 已暴露约 25 个外框 Views 控件但 Web `UIADocument` 仍休眠，遂新增 `needs_chromium_uia_wake(&elements)`（缺 `UIADocument` 或 `<=2` 即触发）并向同 PID `self.w` 及最多 4 个子 `Chrome_RenderWidgetHostHWND`/`LegacyRenderWidgetHostHWND`（`EnumChildWindows` 包裹 `catch_unwind` + `cpid == expected_pid`）发送 `OBJID_CLIENT` 与 `UiaRootObjectId (-25)`。
  2. **`B4 Win`（`crates/rwi-windows/src/{uia_walk.rs, uia/walk_ext.rs, uia/actions.rs, uia.rs, uia_focus.rs, uia/observation.rs, revalidation.rs, native/observation.rs, application.rs, uia_walk/{walk_tests.rs,edge_tests.rs}}`）**：① 抽离跨平台可测纯 Rust 遍历引擎 `uia_walk.rs`（`resolve_scoped_root_bfs` / `run_bounded_uia_walk` / `run_scoped_walk_sequence`），将 `resolve_scoped_root`、`walk_once` 及 `actions.rs::find_by_bfs`（并同步将 `Client::under_root` 与点提示上溯上限对齐至 `UIA_TREE_RAW_MAX_DEPTH=96`）统一到同一套透明 Web 容器跳过 BFS，根治深层节点钻取报 `stale_reference` 及 `computer.click` 报 `current_found: false`；② 透明包装器触及 `raw_depth >= 96` 或 `enqueue_children` Provider 报错改用 `continue` 保留剩余兄弟子树，并在 Provider 报错时调用 `mark_children_truncated(idx)`；③ 局部 `root_element` 钻取仅在聚焦元素位于目标子树内时记录焦点（绝不泄露子树外聚焦元素），且强制先 `resolve_scoped_root` 再读 `root_window_state`；④ `Scope::propagates_semantic_fault` 令 `Scope::RootElement(_)` 故障（跨窗劫持/伪造 ID）严格向上传播 `stale_reference` 与 macOS 对齐，不再吞成空场景；⑤ `application.rs` `EnumDesktopWindows` 回调将 `LPARAM` 指针空校验与解引用完整移入 `std::panic::catch_unwind`；新增 +18 项跨平台确定性离线回归单测（`wake_tests.rs` / `walk_tests.rs` / `edge_tests.rs` / `revalidation.rs`，均 `< 600` 行）。
- **6/6 双端离线门禁（合流 `origin/main` `c3de9a9` 后 `T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,734 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **Win11 ARM64 生产重部署与 `C2` 6/6 全链路真机验收（PASS · 严格 0 微信接触）**：
  - **生产二进制核验**：Win11 ARM64 `rwi-agent.exe`（由 `b4ae6b4` 编译部署，与 PR #13 HEAD `crates/rwi-windows/`/`rwi-agent/` 完全一致；SHA-256 `b8133ba2276765575242fbe7e548d482572bd69ae136647744c65545693e01b8`，`PID 2936`，`Session 1`），协同 macOS 宿主机生产 `rwi-mcp`（SHA-256 `45225f90a9f3d140a2c2763acc5e93e2caa5ee8d511e8dee8f41f503bacb2017`）。
  - **6/6 真机验收实证（`overall_pass=true`，4/4 张 `4096×2228` 实拍截图 PIL `BAD=0`，残留 `0`；原始报告与指标位于 `outputs/validation/rwi-audit-005-win11-c2-acceptance-2026-12-07/{REPORT.zh-CN.md,metrics.json}`）**：
    1. **双机在线与 `<= 16 KiB` 预算**：`mac-host` + `win11-vm` 均 `available`，`computer.targets({})` 耗时 **`35.88 ms`**、体积 **`14,492 B <= 16 KiB`**、`over_budget=null`；
    2. **`discover(owner_contains)` UWP 穿透与 Pillar 2 完整链路**：准确穿透 `ApplicationFrameHost.exe` 识别 `CalculatorApp.exe` 与 `SystemSettings.exe`，`explorer` 命中 8 窗，空过滤拒止 `invalid_discovery_query`；UWP Calculator 全链路 `discover → attach → observe → snapshot(37 controls, native_complete=true) → controls("Eight") → click(UIAInvoke) → detach → bind → observe` PASS（屏幕显示 `8`）；
    3. **常规 Edge 惰性 UIA 唤醒与 45 层透明容器穿透**：未传 `--force-renderer-accessibility` 的独立配置 `msedge.exe`（`Chrome_WidgetWin_1`）实测 **`chromium_uia_wake_attempted=true`**、**`skipped_transparent_wrappers=69`**，穿透 45 层 `<div role="group">` 点击 `Beta Action` 实证状态变为 **`BETA_CLICKED`** 并聚焦 `BetaInput`；
    4. **`B4 Win` `root_element` 局部钻取与焦点/跨窗隔离**：`Panel Alpha` 钻取仅返 2 元素（零泄露子树外聚焦的 `BetaInput`），45 层深处 `Panel Beta` 成功钻取返 3 元素（零 `stale_reference`、零泄露 Alpha），跨窗传入 Calculator 及伪造 ID 均严格返回 **`stale_reference`**；
    5. **`computer.batch` 文本/按键（含省略 `element`）与 `#32770` `set_text`**：Win11 Notepad 单次 `batch([type_text, press_key("Return"), type_text])` 3/3 PASS（后两步省略 `element` 验证 Windows `focused_element_ids` 自动焦点传递）；Win32 `#32770` Run 对话框 `batch([set_text("rwi-audit005-settext-ok")])` 独立 `observe` 权威回读完全一致并 `Cancel` 安全关闭（零执行）；
    6. **环境清零与截图完备性**：`leftover_apps=0`、`leftover_tasks=0`、`temp_exists=false`、`rwi-agent` 在线（`PID 2936`），4/4 PNG 严格 PIL `BAD=0`。

<!-- RWI_AUDIT_20261207_006_MAC_SHARED_P2_CLOSURE -->
## [独立终审 `AUDIT-20261207-006` Mac + 共享层全部 P2 条件项（C1 / C3）闭环 · Rubric v1.6 · Mac 生产已重部署并完成双机与 `focused_element_ids` 实机验收 PASS · Win 专属项继续交 Win 端 Session（PR #13）] `is_fault_key` 词边界精确化与统一压缩守卫、`Call::Describe` 建连超时保健康池、macOS `AXFocusedUIElement` `focused_element_ids` 采集与 `batch` 省略 `element` 语义补全（2026-12-07，branch `fix/audit-20261207-006-mac-p2-polish`）

- **职责边界（零 `crates/rwi-windows/` 改动）**：`AUDIT-20261207-006` 已确认 Mac + 共享层 **0 P1 阻断项**；本轮仅关闭 Mac + 共享层剩余 P2 条件项（`C1`、`C3`、Rubric v1.6、`implementation-status.md` 精确表述修订）以及实机验收新捕获的一处 `targets_budget` 健康字段误判缺陷。Windows 专属项（`B3 Win` / `B4 Win` / `C2`）由长驻 Win 端线程在 PR #13 独立闭环。
- **核心代码与单测闭环（全部非债务文件 `<= 600` 行，严格满足 Rubric v1.6 分支可达与可判别门禁）**：
  1. **`C1` — `targets_budget.rs` 故障守卫统一与 `"default"` 子串误判修复（`rwi-mcp/src/gateway/presentation/targets_budget.rs` + `tests/targets_budget.rs`）**：① `compact_section_object` 统一复用 `is_fault_key` + `has_fault_field`，取消硬编码 10 键清单以完整保留 `dispatch_error`/`reconnect_failure`/`original_failure` 及嵌套故障对象；② 修复实机双机 `targets` 验收捕获的真实隐蔽缺陷：`is_fault_key` 原 `k.contains("fault")` / `k.contains("error")` 将健康配置键 `"default"` / `"default_duration_ms"` / `"default_delivery"` 及静态能力布尔 `"ax_error_preserved"` 误判为故障导致双机 `targets` 达 `16,454 B`（超 16 KiB 70 B），收紧为精确键名与 `_error`/`error_`/`_fault`/`fault_` 词边界匹配后实机立降至 **`14,492 B`**，并补齐 Tier 1/2/3 全链路回归单测。
  2. **`C1` — `app_icon.rs` 缓冲区截断边界与 `client.rs` 建连超时保健康池（`rwi-macos/src/native/app_icon.rs`、`rwi-native-link/src/device/client.rs`、`client/tests/{reconnect.rs,describe_deadline.rs}`）**：① `app_icon.rs:152` `proc_pidpath` 缓冲区检查由 `> buf.len()` 收紧至 `>= buf.len()` 与 `chromium_ax.rs` 对齐；② `client.rs:367` 在 `Call::Describe` 的 `connect_with_timeout` 耗尽剩余预算时（匹配 `invalid()` 的 `io::ErrorKind::Other` + `"device_connect_timeout"`）直接返回 `Failure::local_not_sent(invalid("device_connect_timeout_not_sent"))` 且不触发 `retire(&generation)`；③ 将 6 项共享截止单测拆入新模块 `describe_deadline.rs`（保持 `reconnect.rs` 314 行 `<= 600`），新增可判别回归单测 `describe_connect_timeout_after_permit_wait_reaches_local_not_sent_and_preserves_work_pool`（两轮复测稳定通过，并实证拦截了初稿 `ErrorKind::InvalidData` 不可达分支）。
  3. **`C3` — macOS 实时 `focused_element_ids` 采集与 `batch` 平铺前置错误识别（`rwi-macos/src/native/ax_walk.rs`、`rwi-mcp/src/gateway/convenience/batch/{text_steps.rs,mixed_tests.rs}`）**：① `ax_walk.rs` 遍历前仅作一次只读 `AXFocusedUIElement` 查询，遍历过程中用 `CFEqual` 匹配窗口子树内聚焦元素并经 `ax_coverage_after.focused_element_ids` 透出（零额外每节点 IPC、严格限定当前绑定窗口子树）；② `text_steps.rs` 在 `focused_element()` 兼容读取 `adapter_status.observation_consistency.ax_coverage_after.focused_element_ids`，并在 `rejected_before_dispatch` 增加 `result.is_error && result.data["native_dispatch_entered"] == false` 覆盖 `rwi-agent/src/runtime/dispatch.rs:213` 真实平铺前置错误包络；补齐双项回归单测。
  4. **Rubric v1.6 与历史口径校准**：[independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.6**，吸收 `AUDIT-20261207-006` 两条自进化提案（`targets` 压缩与 `batch` 错误包络单测必须覆盖全层实时键；新增「分支可达与可判别时序门禁」），并修正下方 PR #12 两条过度概括表述。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,716 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产重部署与双机 + `focused_element_ids` 实机验收（PASS · 严格排除微信）**：
  - 已原子部署 `rwi-mcp`（SHA-256 `45225f90a9f3d140a2c2763acc5e93e2caa5ee8d511e8dee8f41f503bacb2017`）与原证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 签名 `RWI Agent.app`（SHA-256 `4763538b563b06a6a950939fe8f799dcea5a0a3dafa88cca63dab3e077933aea`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，PID `8851`，**4/4 macOS 27.3 TCC 完整**）。
  - 实机验收：① 双机在线（`mac-host` + `win11-vm`）`computer.targets({})` 体积 **`14,492 B <= 16 KiB`**、`over_budget=None`、`lock_state='unlocked'`、Windows `service_process_status` 12 键完整保留；② 隔离原生 AppKit `NSTextField` 窗口 `computer.observe` 实机产出 `ax_coverage_after.focused_element_ids` 精确命中聚焦输入框；③ 实测 `computer.batch([type_text(element=None), hover])` 成功消费 macOS `focused_element_ids`（不再报 `missing_focused_element`），抵达原生派发后因宿主当时处于系统安全输入态严格按 `secure_event_input_active` fail-closed 且零明文泄露；④ 实测 `computer.batch([set_text, hover])` **`2/2` PASS**（`812.3ms`，零明文泄露），独立 `computer.observe` + `computer.result` 回读确认精确值 `['AUDIT06_SET_TEXT_OK']`；夹具与临时目录已彻底清理。

<!-- RWI_AUDIT_20261207_005_MAC_SHARED_REMEDIATION -->
## [独立终审 `AUDIT-20261207-005` Mac + 共享层全部阻断与条件项闭环 · Rubric v1.5 · Mac 生产已重部署并完成真实 `set_text` 混合批次与双机实测 PASS · Win 专属项（B3 Win / B4 Win / C2）仍交 Win 端 Session] `SetText` 嵌套 `receipt` 解包、`view_id` 变更前预校验、`targets` 精确相等折叠与 Windows 故障保护、macOS 零前置 AX IPC 微信/WeCom 排除与 `ScreenLockObservation`、可判别超时单测与连接池保护（2026-12-07，branch `fix/audit-20261207-005-mac-shared`）

- **职责边界（保持未改 `crates/rwi-windows/`）**：本轮 Mac 端主控 Session 完整关闭 `AUDIT-20261207-005` 中全部属于 **`rwi-macos` 与共享层（`rwi-mcp` / `rwi-native-link` / 治理与状态文档）**的阻断项与条件项（`B1`、`B2`、`B3 Mac`、`B5`、`C1`）；Windows 专属项（`B3 Win` / `B4 Win` / `C2`）继续保持零改动，留交 Win 端 Session 按 `work/governance/dispatch-queue-win.md` 闭环。
- **Mac + 共享层全量整改（严守 Rubric v1.5 防伪 Mock 与可判别时序单测门禁）**：
  1. **`B1`（`rwi-mcp/src/gateway/presentation/targets_budget.rs` + `tests/targets_budget.rs`）**：① `service_process_status` 改为**仅在 `runtime_status == Some(service)` 精确相等时折叠**，完整保留 Windows 独有的 `pid`/`user_sid`/`session_id`/`token_privilege` 字段以及 macOS 安全/TCC/锁屏分歧；② `collapse_idle_pointer_feedback` 改用通用 `has_fault_field` 守卫（覆盖 `error`/`last_error`/`last_error_detail`/`reason`/`code` 等故障键，彻底保留 Windows `pointer_feedback["error"]`）；③ Tier 1 故障 `adapter_transport`、Tier 2 非字符串 `reason`、Tier 3 顶层与嵌套 `pointer_move/*/last_error` 故障保护（注：PR #12 中 `compact_section_object` 仍保留 10 键白名单，已于上方 PR #14 统一为 `is_fault_key` + `has_fault_field`），非字符串 `adapter` 与含未知 `adapter` 的锁屏设备均不触碰；补全回归单测。
  2. **`B2` & `C1`（`rwi-mcp/src/gateway/convenience/batch/{.rs,grounding.rs,text_steps.rs,schema.rs,mixed_tests.rs,tests.rs}`）**：① `text_steps.rs` 准确解包 `computer.set_text` 真实嵌套 `{"receipt":{"dispatch":...,"dispatch_error":...}}`（`rwi-core/src/set_text_route.rs:234`），恢复 `returned` 成功判定、`rejected_before_dispatch` 识别及 `receipt.dispatch_error.code` 硬中止提取；② `grounding.rs` 新增 `prevalidate_view_baseline`，文本优先混合批次在 Step 0 变更前先调只读 `computer.resolve_view(view_id)` 核验 `view_id` 有效性并建立权威 `(pid, window)` 基线，废弃盲采纳变更后窗口；③ 修正帧优先级（`step_frame > latest_frame > (!mutated) args.frame`）并在坐标步 `mutated = true` 同步清零 `latest_frame = None`；④ `batch/schema.rs` 补齐文本变更后首坐标步 settle 时间预算，`batch.rs` 拖拽容差收紧至 `1e-4`；全部 `set_text` 单测替换为真实嵌套 `receipt` 包络并覆盖同尺寸切窗、`rejected_before_dispatch`、帧优先级与 3 步基线变更。
  3. **`B3 Mac` & `C1`（`rwi-macos/src/{native/metadata/chromium_ax.rs, session.rs}`）**：① `chromium_ax.rs` 补齐 `wecom`/`企業微信`，在发送任何 `AXTitle` 等 AX IPC 之前前置 `should_attempt_activation` + 只读 `proc_pidpath`（收紧 `len >= buf.len()`）+ `app_icon::process_identity_for_pid(pid)`（校验 `bundle_id` 如 `com.tencent.WeWorkMac` 与 `localized_name`），对微信/企业微信/不可读 PID 实现严格零前置 AX IPC fail-closed；② `session.rs` 引入 `ScreenLockObservation { Absent, Unlocked, Locked, Unparseable }` 保留 `!raw.is_null()` 键存在性，键存在但类型不可解析时返回 `"unknown"` 与 `Err("desktop_lock_state_unknown")` 绝不回退 `"unlocked"`，并补真 CoreFoundation（`CFBoolean`/`CFNumber(i64/f64)`/`CFString`/`NULL`）单测。
  4. **`B5` & `C1` & Rubric v1.5（`rwi-native-link/src/device/client.rs` + `client/tests/reconnect.rs` + `independent-audit-rubric.md`）**：① `client.rs` 为本地未发送超时增加 `Failure::local_not_sent`，`Call::Describe` 在 permit 获取阶段及发送前预算检查耗尽时不再 `retire(&generation)` 清空健康 `work`/`control` 连接池，也不误标 `effect_unknown`（注：`connect_with_timeout` 建连超时保护已于上方 PR #14 补齐）；② `reconnect.rs` 将共享截止回归单测升级为数学可判别（首段睡 `1100ms` + 断言 `< 1900ms`），新增重连 TLS 握手卡死、首段超时跳过重连、permit 耗尽保健康 `work` 池 3 项回归单测；③ [independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.5** 吸收 `AUDIT-20261207-005` 全部 3 条自进化提案并校正下文 PR #11 表述。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,710 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产重部署与真实 `set_text` 混合批次 + 双机实机验收（PASS · 严格排除微信）**：
  - 已原子部署 `rwi-mcp`（SHA-256 `eef4077b45d2f87f0ecb2c91858986b515f178853bae601ae7310beb3d38cd07`）与原证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 签名 `RWI Agent.app`（SHA-256 `53c2fcf5d44d66bbf1e394e73b4fd89fc82e6c4924f3fc9fb4b7c53416299674`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，PID `78351`，**4/4 macOS 27.3 TCC 完整**）。
  - 实机验收：① 双机在线（`mac-host` + `win11-vm`）`computer.targets({})` 耗时 **`56.8ms`**、体积 **`15,684 B <= 16 KiB`**、`over_budget=None`、`lock_state='unlocked'`、`secure_event_input_enabled=false`、零 `ENOENT`，且完整保留 Windows `service_process_status` 全部 12 个进程/令牌键（含 `pid`/`user_sid`/`session_id`/`token_privilege`）；② 隔离原生 AppKit `NSTextField` 窗口全链路 `discover(5.4ms) → attach(20.4ms) → snapshot(112.2ms)` 后，实测**真实 `computer.batch([set_text, hover], view_id+frame)` `2/2` PASS**（`649.3ms`，step 0 `status="returned"`，零明文泄露），独立 `snapshot` + `computer.result` 回读确认精确替换值 `['RWI_AUDIT05_SET_TEXT_LIVE_OK']`；③ 非法 `view_id` 在变更前即被 `batch_view_mapping_unavailable` 拦截，伪造 `root_element` 严格 `stale_reference`，测试夹具与临时目录已彻底清理。

<!-- RWI_AUDIT_20261207_004_MAC_SHARED_REMEDIATION -->
## [独立终审 `AUDIT-20261207-004` Mac + 共享层全部阻断与条件项闭环 · Rubric v1.4 · Mac 生产已重部署并双机实测 PASS · Win 专属项（B3 Win / B4 / C2）已明确留交 Win 端 Session] `Call::Describe` 共享 1.5s 截止、`targets` 故障态保护与预算闭环、`batch` 文本优先混合批次与帧配对、macOS 微信路径优先 fail-closed 与 `CFNumber` 锁屏兼容（2026-12-07，branch `fix/audit-20261207-004-mac-shared`）

- **职责边界（已与用户明确约定）**：本轮 Mac 端主控 Session 严格闭环 `AUDIT-20261207-004` 中属于 **`rwi-macos` 与共享层（`rwi-native-link`/`rwi-mcp`/治理与状态文档）**的全部阻断项与条件项，**未改动 `crates/rwi-windows/`**；Windows 专属项（`B3 Win` `walk_ext.rs` 唤醒 fail-closed、`B4` `walk_ext.rs` 5 项结构修补、`C2` Win11 ARM64 `rwi-agent.exe` 重编部署与真机验收）已登记于 `work/governance/dispatch-queue-win.md` 交由 Win 端 Session 独立闭环。
- **Mac + 共享层首轮整改（注：`AUDIT-20261207-005` 随后指出本轮单测判别度/嵌套 `set_text` Mock/窗口身份预校验/`service_process_status` 精确相等与前置 `AXTitle` IPC 缺口，已全部于上方 PR #12 闭环）**：
  1. **`B1`（`rwi-native-link/src/device/client.rs` + `client/tests/reconnect.rs` + `rwi-mcp/src/gateway/presentation{,.rs,/targets_budget.rs,/tests/targets_budget.rs}`）**：① `Call::Describe` 通过统一 `remaining_budget()` 在 permit、建连、收发与单次断连重连间共享单一 `DESCRIBE_CONNECT_TIMEOUT`（`1500ms`）总截止时间，新增黑洞陈旧 keepalive 与断连后重连卡死两项快败单测；② `targets_budget.rs` 仅在 `service_process_status` 与 `runtime_status` 相等或确认健康无故障（`status`/`availability` 为 `"available"`、`running != false` 且 `error`/`last_error`/`last_error_detail`/`reason`/`dispatch_error` 全为空）时折叠，保留不健康服务诊断；③ 每阶压缩后立即同步写回 `data["presentation"]["omitted_sections"]` 再判 `json_bytes(data) > budget` 消除 `(16,114 B, 16,384 B]` 溢出盲区，且按 `state.platform` 纳入无 `targets[]` 的锁屏/不可用原生设备（同时仍严格不碰任何未知/未来命名适配器）。
  2. **`B2`（`rwi-mcp/src/gateway/convenience/batch{,.rs,/grounding.rs,/text_steps.rs,/mixed_tests.rs}`）**：① 拆出 `batch/grounding.rs` 支持文本优先混合批次（该轮采用变更后 `observe` 初始化基线，未对 `view_id` 做变更前 `resolve_view` 校验，已于 PR #12 补齐）；② `text_steps.rs` 在拉取新焦点元素时同步更新 `frame = Some(observed_frame)`；③ `hard_abort_code` 补齐 `"window_epoch_changed"`（`SetText` 真实嵌套 `receipt` 解包与 `latest_frame` 失效已于 PR #12 闭环）。
  3. **`B3 Mac`（`rwi-macos/src/{native/metadata/chromium_ax.rs, session.rs}`）**：① `chromium_ax.rs` `is_excluded_name` 补齐 `"wxwork"`/`"wework"`/`"企业微信"`，新增 fail-closed `classify_process_for_ax(exec_path, app_title)` 强制先校验 `proc_pidpath` 可执行路径（读取失败 `None` 直接拒止，绝不被伪造 `AXTitle` 绕过）并补单测；② `session.rs` 新增 `parse_screen_locked` 同时兼容 `CGSSessionScreenIsLocked` 的 `CFBoolean` 与非零 `CFNumber` 并补单测。
  4. **`C1` & Rubric v1.4（`wait_for.rs` + `independent-audit-rubric.md` + `implementation-status.md`）**：① `wait_for.rs` 游标判空收紧为 `!next.trim().is_empty()` 拒止纯空白 `"   "` 游标（附单测）；② [independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.4**，补齐 v1.3 遗漏的 Pillar 8「Zero-Test-Fix Ban」正文条款并纳入 `AUDIT-20261207-004` 全部 3 条自进化门禁；③ 修正下文 Wave 3 关于 `batch` 与 `root_element` 兼容性的精确表述。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测一次全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,706 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产重部署与双机在线实机验收（PASS · 严格排除微信）**：
  - 已原子部署 `rwi-mcp`（SHA-256 `07d4b52dd4c82168815a24e1c64b9b4d3940df94246f0b9f5d766a72a619bbf0`）与原证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 签名 `RWI Agent.app`（SHA-256 `bbeea8031773d95aabd86e3aa27ec04762ea78f3bff31c2edde4d9be0045496d`，`codesign --verify --strict --deep` PASS，`.app` 0 残留，PID `37794`，**4/4 macOS 27.3 TCC 完整**）。
  - 实机验收：① 双机在线（`mac-host` + `win11-vm`）`computer.targets({})` 耗时 **`40.1ms`**、体积 **`12,470 B`**、`over_budget=None`、`lock_state='unlocked'`、`secure_event_input_enabled=false`、零 `ENOENT`；② 隔离后台 `TextEdit` 全链路 `discover(9.2ms) → attach(12.8ms) → snapshot(217.2ms)` 后，实测**文本优先混合批次 `computer.batch([type_text, hover], view_id+frame)` `2/2` PASS**（步骤回执零明文泄露），独立 `snapshot` + `computer.result` 回读确认 `AXTextArea` 写入 `'RWI_AUDIT04_MIXED_OKseed'`；③ `root_element=AXScrollArea` 钻取成功（`74.8ms`），伪造 `root_element` 严格 `stale_reference`，已彻底清理退出。

<!-- RWI_WAVE3_AND_AUDIT_003_REMEDIATION_2026_12_07 -->
## [Wave 3（Track B 全部 5 项高分纯 Rust 提案）+ `AUDIT-20261207-003` 全量阻断闭环 · Mac 生产已重部署双机实测 PASS · Win11 虚拟机已唤醒待 Win 端拉取重编真机验收] 双端 Chromium/Electron 惰性 AX/UIA 激活与透明 Web 容器跳过、`computer.batch` 文本/按键原语、macOS 真实锁屏与安全输入探测、`root_element` 子树钻取、双机 16 KiB 预算与审计加固（2026-12-07，branch `feat/wave3-uia-ax-batch-security`）

- **响应 Track C 独立终审 `AUDIT-20261207-003`（`REJECT (BLOCK)`）全部 `B1`–`B3` / `C1` 与 Rubric v1.3 升级**：
  1. **`B1`（`rwi-mcp/src/gateway/presentation{,.rs,/targets.rs,/targets_budget.rs}` + `rwi-native-link/src/device/client.rs`）**：将 `presentation` 包装体积纳入 `16 KiB` 预算判定并落地三阶跨端（macOS + Windows）渐进压缩（严格不碰未知/未来适配器、绝不抹除 `last_error`/`last_error_detail`/`reason` 等故障字段、`active_targets[*].device_id` 按权威设备表前缀匹配支持含 `:` ID）；`Call::Describe` 对 permit/建连/收发全链路应用 `1500ms` 短超时防陈旧 keepalive 回退 90s 卡死。实测双机在线（`mac-host` + `win11-vm`）`computer.targets({})` 由 **`31,926 B (over_budget=true)` 降至 `12,470 B (over_budget=None)`**（`61.5ms`）。
  2. **`B2`（`rwi-macos/src/native/occlusion.rs` + `rwi-agent/src/browser_content.rs` + `rwi-mcp/src/gateway/convenience/wait_for.rs`）**：独立追踪全局最高优先级 `primary_interrupter`（并在满 5 窗时占位替换最低级别项，补「5 普通窗 + 第 6 安全模态」单测）；`BrowserRuntime::call()` 与 `capability()` 统一走 `policy_disabled_reason()` 消除 `ENOENT`；`wait_for` 严格仅认 JSON `null`/缺省为终页，空串 `""` 及非字符串 `next_cursor` 一律 fail-closed。
  3. **`B3`（`rwi-windows/src/{app_icon/shell.rs, app_icon.rs, desktop.rs}`）**：补齐 `find_visible_hwnd_for_pid::enum_top` `std::panic::catch_unwind`（全仓 100% `extern "system"` 枚举回调受护）；`ApplicationFrameHost.exe` 发现归属仅认权威 `Windows.UI.Core.CoreWindow`，未解析时诚实置 `owner_name=None` 计入 `missing_owners` 降低 `enumeration_complete`。
  4. **`C1` & Rubric v1.3**：`rwi-macos/src/native/metadata/windows.rs` 将 `AXFocusedUIElement` 与弹窗/菜单 `app_children` 置于 `AXWindows` 深度展开前防 192 节点截断；`objects/identity.rs` 同时报告 `pure_translation` 与 `pure_geometry_shift`；[independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.3**。
- **落地 Track B 全球 TOP 10 竞品雷达全部 5 项高分纯 Rust 提案（`RWI-PROP-20261207-001` ~ `005`，严守 ADR 0002 & 仅排除微信）**：
  1. **`PROP-001`（双端 Chromium/Electron/Flutter 惰性 AX/UIA 激活）**：macOS `chromium_ax.rs` 接受 `0` 与 `kAXErrorNotImplemented (-25208)`、执行只读属性回读与有界冷启动就绪轮询（已激活进程 0ms 等待，校验通过后再写缓存）；Windows `uia/walk_ext.rs` 按 `(hwnd, pid, epoch)` 有界执行纯 Win32 `SendMessageTimeoutW(WM_GETOBJECT, 0, OBJID_CLIENT)` 惰性 UIA 唤醒（零激活、严排微信）。
  2. **`PROP-002`（双端 AX/UIA 透明 Web 容器逻辑深度跳过）**：新增 `rwi-macos/src/native/ax_walk.rs` 与 `rwi-windows/src/{uia_semantics.rs, uia/walk_ext.rs}`，跳过匿名无交互 `AXGroup`/`AXGenericElement`/`UIAGroup`/`UIACustom`/`UIAPane` 包装器且保留 `RAW_MAX_DEPTH=96`、总访问上限与诚实 `complete: false` 语义（透出 `skipped_transparent_wrappers` 计数；同时将 `rwi-macos/src/native.rs` 缩减至 936 行、`rwi-windows/src/uia.rs` 缩减至 544 行退出架构债务表）。
  3. **`PROP-003`（`computer.batch` 文本与按键原语）**：`batch/{schema.rs, text_steps.rs}` 新增 `type_text`、`press_key`、`set_text` 与顶层共享 `frame`，纯语义/键盘批次无需 `view_id`，单租约内保持 `{request_id}:s{i}` 不可重放、变更后自动只读刷新 `frame`、遵循 `stop_on_error` 策略、零明文输入回显脱敏及 `desktop_locked`/`secure_event_input_active`/`window_epoch_changed` 等关键状态硬中止（注：文本优先混合批次基线初始化与焦点帧配对已于 `AUDIT-20261207-004` 整改中补齐）。
  4. **`PROP-004`（macOS 真实锁屏态 + `IsSecureEventInputEnabled`）**：`rwi-macos/src/{ffi.rs, session.rs, desktop.rs, native/{input.rs, hotkey.rs}}` 读取 `CGSSessionScreenIsLocked` 输出真实 `lock_state`（锁屏 fail-closed `desktop_locked`）并经纯 Rust `Carbon.framework` FFI 探测 `IsSecureEventInputEnabled()`（在合成键盘派发前拦截并报 `secure_event_input_active`）。
  5. **`PROP-005`（双端 `root_element` 有界子树钻取 + `children_truncated`）**：`rwi-core` 新增 `Element.children_truncated`（零额外 IPC 标记被深度/队列/节点预算截断的父容器）与 `ObserveArgs.root_element` / `Backend::observe_root_element`；双端先严格重校验同窗/同 PID/同 epoch 归属（失配即 fail-closed `stale_reference`），`rwi-mcp` `computer.snapshot` 透传 `root_element`（`None` 时省略字段以兼容旧版 Agent；旧版 Agent 收到 `root_element=Some(...)` 会诚实报 `unknown field`），`computer.controls` 通过 `observation_ref` 消费对应局部快照。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,697 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产重部署与双机在线实机验收（PASS · 严格排除微信）**：
  - 已部署 `rwi-mcp`（SHA-256 `adce1424...`）与原证书 `24B346A9...` 签名 `RWI Agent.app`（SHA-256 `06b67a8c...`，PID `79563`，**4/4 macOS 27.3 TCC 完整**）；Parallels `Windows 11` 虚拟机（`{1d91ce65-...}`）已按用户指令唤醒在线（待 Win 端拉取重编 ARM64 `rwi-agent.exe` 并做 Win 侧真机验收）。
  - 实机验收：① 双机在线 `computer.targets({})` 耗时 **`61.5ms`**、体积 **`12,470 B`**、`over_budget=None`、`active_targets` 置顶、`lock_state='unlocked'`、`secure_event_input_enabled=false`、`browser_policy_not_configured`（零 `ENOENT`）；② 隔离后台 `TextEdit` `observe` 透出 `skipped_transparent_wrappers=1`；③ `computer.snapshot(root_element=AXScrollArea)` 精准钻取成功，非法 `root_element` 立即 fail-closed 报 `stale_reference`；④ 单次 `computer.batch(type_text → press_key("Return") → wait(50ms), 无 view_id)` 3/3 成功（步骤回执零明文泄露），独立 `observe` 回读确认 `AXTextArea` 写入 `' RWI_WAVE3_BATCH_OK_2026\ninitial'`，并已彻底清理退出。

<!-- RWI_WAVE2_TELEMETRY_AND_AUDIT_HARDENINGS_2026_12_07 -->
## [Wave 2 · Track A 全量实战遥测工单（`006`–`009`）+ Track C 终审加固（`010` & Win UWP/FFI）全量落地 · Mac 生产已重部署实机验收 PASS · Win11 待拉取同步] `computer.targets` 16 KiB 预算收口与 1.5s 离线超时、macOS `AXMenu`/纯平移身份/遮挡主分类修复、Windows UWP 归属与 `catch_unwind` 加固（2026-12-07，branch `fix/wave2-telemetry-and-audit-hardenings`）

- **响应 Track A 实战遥测（`RWI-TICKET-20261207-006` ~ `009`）与 Track C `AUDIT-20261207-002` 非阻断加固（`010` + Win UWP/FFI）**：
  1. **`RWI-TICKET-20261207-006`（`rwi-macos/src/native/metadata{,.rs,/windows.rs}`）**：`dialog_semantics` 补齐 `"AXMenu"`，并在 `ax_window` BFS 初始队列种子中加入 `application.attr("AXChildren")`（按弹窗/菜单 subrole 过滤）与 `application.attr("AXFocusedUIElement")`，消除右键菜单/弹出面板 `window_missing` 误拒。
  2. **`RWI-TICKET-20261207-007`（`rwi-mcp/src/gateway/presentation{,.rs,/targets.rs}` + `rwi-native-link/src/device{,.rs,/client.rs}` + `rwi-agent/src/browser_content{,.rs,/snapshot.rs}` + `rwi-mcp/src/gateway/{routing.rs, convenience/{controls.rs, dispatch.rs}}` + `rwi-macos/src/desktop.rs` + `rwi-core/src/device/catalog.rs`）**：① `computer.targets` 顶层置顶 `active_targets` 句柄摘要并补全超预算二次分支折叠（保留全部 ID/权限/能力布尔与 `computer.result` 原始数据），默认 `computer.targets({})` 由 **`19,826 B` (`over_budget=true`) 降至 `14,691 B` (`over_budget=false`)**；② `Call::Describe` 使用 `DESCRIBE_CONNECT_TIMEOUT=1500ms`，离线从机等待由 **`5.02s` 降至 `1.50s`**；③ 浏览器未配置策略统一返回洁净 `browser_policy_not_configured`（消除原始 OS `ENOENT`）；④ `computer.controls` 透传真实布尔 `native_complete`；⑤ `resource_unknown` / `window_selection_required` / `bind_window` 文档补齐可操作自愈指引。
  3. **`RWI-TICKET-20261207-008`（`rwi-macos/src/native/objects/{identity.rs, native.rs}`）**：在 `objects::native::exact()` 写注册表前先执行只读 `element_description_observed` 检测，识别仅发生纯平移的 `Evidence::pure_translation_from` 并执行 1 次 25ms 有界稳定回读，消除纯几何移动误报 `object_serial: true`（同时完整保留既有 `f413` 身份判定不变量）。
  4. **`RWI-TICKET-20261207-009`（`rwi-macos/src/native/occlusion.rs`）**：修正 `top_interrupter` 严格按最高优先级 `primary_class` 选取遮挡窗口（杜绝主分类与 `top_interrupter` 矛盾），并过滤面积 `< 2%` 的普通应用边角微浮层（`OrdinaryAppInterruption`），所有安全/OS/应用弹窗在任意尺寸下仍严格保留。
  5. **Track C `RWI-TICKET-20261207-010` & Windows UWP/FFI 加固 + 审查宪章 v1.2**：`wait_for.rs` 补齐翻页间 `deadline` 检查与 `visited_cursors` 循环守卫（附回归单测）；macOS `catalog.rs` 收紧 `missing_owners` 统计；Windows `app_icon/shell.rs` & `desktop.rs` 为 `enum_top`/`enum_child` 补齐 `std::panic::catch_unwind`、优先匹配 `Windows.UI.Core.CoreWindow` 并在 `process_created == None` 时跳过 `OwnerCache` 缓存；[independent-audit-rubric.md](../governance/independent-audit-rubric.md) 升级至 **v1.2**。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,678 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产重部署与实机验收（PASS · 严格排除微信）**：
  - 已部署 `rwi-mcp`（SHA-256 `fee936e5...`）与原证书 `24B346A9...` 签名 `RWI Agent.app`（SHA-256 `c4600060...`，PID `5068`，**4/4 macOS 27.3 TCC 完整**）。
  - 实机验收：① 未过滤 `computer.targets({})`（含离线 `win11-vm`）耗时 **`1,504.5ms`**、体积 **`14,691 B`**、`over_budget=false`、`active_targets` 位于首位、零 `ENOENT`；② `computer.targets(device_id="mac-host")` 耗时 **`13.4ms`**（`14,165 B`）；③ `resource_unknown` 与 `window_selection_required` 均返回明确指引；④ 隔离后台 `Calculator` 全链路 `discover → attach_window → snapshot → controls` 返回真实布尔 `native_complete=false`（与 `snapshot` 一致，27 个匹配控件）且已彻底清理退出。

<!-- RWI_AUDIT_20261207_001_REMEDIATION -->
## [独立终审 `AUDIT-20261207-001` 阻断项全量闭环 · Mac 生产已重部署实机反转 PASS · Win11 待拉取同步] `wait_for` 分页/可见性/Unicode 修复、macOS 归属对齐与生产禁 `PartialEq`、子会话单测隔离、Windows UWP/长路径补齐（2026-12-07，branch `fix/audit-20261207-001-remediation`）

- **响应独立终审裁决书 `AUDIT-20261207-001`（`REJECT (BLOCK)`）全量整改**：
  1. **B1（`rwi-mcp/src/gateway/convenience/wait_for.rs` + `rwi-core/src/lib.rs`）**：`contains_ci` 改为 Unicode `to_lowercase()` 与双端 `discover` 对齐；`Window` 轮询新增有界多页遍历（`MAX_WAIT_DISCOVER_PAGES=32` 跟随 `next_cursor`），`present=false` 严格要求全分页扫完且 `enumeration_complete == true`（废弃 `!= false`）；平台未提供布尔 `visible`（macOS）时立即 fail-closed 返回 `capability_unavailable` 杜绝误报缺席；`eval_control` `present=false` 严格要求 `snapshot_native_complete == true`；`owner_contains` 拒止纯空白输入。
  2. **B2（`rwi-macos/src/{catalog.rs, desktop/backend.rs}`）**：统一 `effective_app_identity` 与 `matches_effective_query`，确保过滤真值源与输出行字段 100% 一致、空白 `kCGWindowOwnerName` 计入 `missing_owners`、`focused_dialog_window` 路径对齐、`pid_identities` 改以 `(pid, process_epoch)` 为键防 PID 复用串名；`WindowRecord` 改为 `#[cfg_attr(test, derive(PartialEq))]`，由编译器在生产构建中强制所有身份比对走 `same_authoritative_observation`。
  3. **B3（`rwi-mcp/src/gateway/companion_live{,.rs,/relay_tests.rs}`）**：新增测试专用 `Controller::from_profile_without_env` 隔离宿主 `T3CODE_THREAD_ID=delegated-task` / `RWI_COMPANION_LIVE=off`，根治子会话环境单测确定性失败。
  4. **C1/C2（`rwi-windows/src/{desktop/integrity.rs, desktop.rs, app_icon.rs}`）**：`query_process_name` 对 `ERROR_INSUFFICIENT_BUFFER` 做 `512 → 2048 → 8192 → 32768` 有界扩容重试；发现层识别 `ApplicationFrameHost.exe` 时复用轻量只读 `resolve_hosted_uwp_pid_for_hwnd`（零 COM / 零光栅化）解析托管 UWP 真实进程名，并以 `(pid, process_created)` 为缓存键。
  5. **C4 / L1 / 审查体系自进化**：`controls.rs::standard_action` 显式白名单化 5 项 Windows `UIA*` 动作；修复下文 Win11 报告死链并明确 PR #7 Win11 生产待同步；[independent-audit-rubric.md](../governance/independent-audit-rubric.md) 吸收终审官全部 3 条自进化提案升级至 **v1.1**。
- **6/6 双端离线门禁（`T3CODE_THREAD_ID="thread:delegated-task:test"` 隔离复测全绿）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 告警、`cargo test --workspace --locked --offline` **`1,677 passed, 0 failed, 11 ignored`**（49 suites）、`live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产重部署与 `AUDIT-20261207-001` 全套 PoC 反转实机验收（PASS · 严格排除微信）**：
  - 已部署 `rwi-mcp`（SHA-256 `58f1c40b...`）与原证书 `24B346A9...` 签名 `RWI Agent.app`（SHA-256 `3cd40278...`，PID `61147`，**4/4 macOS 27.3 TCC 完整**）。
  - 隔离 `TextEdit` `Äpfel_PoC_Fix.txt` 实机验证：`POC1` `wait_for(title_contains="äpfel_poc_fix")` 命中 `matched=true`；`POC2`/`POC3` `visible=true`（`present=true/false`）均立即返回 `capability_unavailable`；`L1` 空白 `owner_contains="   "` 在 `discover`/`wait_for` 均立即拒止；完整跨工具链 `discover → attach_window → detach_window → bind_window → observe` PASS 且已彻底清理。

<!-- RWI_DISCOVER_OWNER_ATTRIBUTION_2026_12_06 -->
## [Mac 生产已部署并实机验收 PASS · Win11 生产待拉取同步 · 双端代码与离线门禁全绿] `computer.discover` 补齐应用归属（`owner_name`/`bundle_id`）与按应用过滤（`owner_contains`/`app_contains`）（2026-12-06，PR #7 `feat/rwi-discover-owner-attribution`，commits `9c1acd1` / `2ef85c3`，merged `06f9cca`）

- **问题根因（Nexus 跨项目实测双盲复现）**：macOS `parse_window_inventory` 原先未读取 `kCGWindowOwnerName`，且双端 `WindowRecord` 与 `DiscoveryQuery` 仅包含 `pid` / `title` / `title_contains`；对于 T3 Code (Beta)、VS Code、Cursor、浏览器等以当前项目/文档作标题的应用（如 `title="Nexus / Resume Update and AI Harness Design"`），`computer.discover(title_contains="T3")` 返 0，分页遍历也无法分辨窗口归属。
- **纯 Rust 双端落地（`9c1acd1` + `2ef85c3`，严守 ADR 0002）**：
  1. **共享查询契约与工具层（`rwi-core` / `rwi-agent` / `rwi-mcp`）**：`DiscoveryQuery`、`TargetArgs` 与 `computer.wait_for`（`WaitCondition::Window`）新增可选 `owner_contains`（支持 `app_contains` 别名，1..=256 字节，严格与 `cursor` 互斥）；`selection_refresh` 拒绝非空 `owner_contains` 同时向后兼容旧版不带该字段的 Agent 响应；更新 `computer.discover` 工具描述提示模型优先按 `pid` / `owner_contains` / `title_contains` 过滤。
  2. **macOS（`rwi-macos/src/{native.rs, native/app_icon.rs, catalog.rs, desktop/backend.rs, native/visual.rs, native/live_family.rs}`）**：在 `parse_window_inventory` 直接读取 `kCGWindowOwnerName`，新增无光栅化轻量 `process_identity_for_pid(pid)` 按 PID 去重缓存解析 `bundle_id` 与回退应用名；每条 `windows[]` 输出有界 `owner_name`（`<=256 B`）与 `bundle_id`（`<=256 B`）；`owner_contains` 同时不区分大小写匹配 `owner_name` 与 `bundle_id`，且在 `missing_owners > 0` 时诚实将 `enumeration_complete` 置 `false`。**回归修复（`2ef85c3`）**：发现 `9c1acd1` 部署后 macOS `validate_selection` 将已填充 `bundle_id` 的 catalog 行与未填充 `bundle_id` 的 `WindowRecord::from_native` 通过 `PartialEq` 直接比较，导致 `attach_window`/`bind_window` 必报 `window_epoch_changed`；已改为显式 `same_authoritative_observation` 仅比对 9 项权威观测字段（忽略发现期富化字段 `owner_name`/`bundle_id`），并覆盖 `require_same`、`Catalog::select`、`visual.rs`、`live_family.rs` 与单测。
  3. **Windows 对齐（`rwi-windows/src/{desktop/integrity.rs, desktop.rs, contract.rs, native.rs}`）**：新增按 PID 去重缓存的轻量 `process_name_for_pid`（`OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW`，提权/受保护进程 fail-soft 为 `None`），每条 `windows[]` 输出 `owner_name`（可执行文件名如 `Code.exe` / `Notepad.exe`）并支持 `owner_contains` 过滤与诚实 `enumeration_complete` 语义。
- **6/6 双端离线门禁（`2ef85c3`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64（`cargo xwin clippy --target aarch64-pc-windows-msvc`）`clippy -D warnings` 均 `0` 告警、`cargo test --workspace --locked --offline` **`1,674 passed, 0 failed, 11 ignored`**（49 suites）、`node --test crates/rwi-mcp/tests/live_ui.test.mjs` **`68/68 passed`**。
- **macOS 生产部署与真机验收（PASS · 严格排除微信）**：
  - 已部署 `rwi-mcp`（SHA-256 `1b0bcb33...`）与原证书 `24B346A9...` 签名 `RWI Agent.app`（SHA-256 `c2d78782...`，launchd PID `33622`，**4/4 macOS 27.3 TCC 完整**）。
  - 真实 stdio 端到端验证：① `computer.discover(owner_contains="T3 Code")` 1 次命中 **T3 Code (Beta)**（`cgwindow:18119`，`pid=50453`，`owner_name="T3 Code (Beta)"`，`bundle_id="com.t3tools.t3code"`）；② 后台启动 **Calculator**（`com.apple.calculator`，`cgwindow:20489`，`pid=36270`）后全链路 `computer.discover(owner_contains="com.apple.calculator")` → `computer.attach_window`（`attached=true`，8.5ms）→ `computer.detach_window`（`detached=true`，3.3ms）→ `computer.bind_window`（`bound.bundle_id="com.apple.calculator"`）→ `computer.observe` 全部 PASS，已清理关闭 Calculator。

<!-- RWI_SESSION_COMPANION_LIVE_2026_12_04 -->
## [操控方跨设备无头推流架构已落地 · 双端生产已部署 · Mac ↔ Win11 跨端 6/6 实机终验全通] 跨 Harness 会话级自动随行 Live View（Companion Live，2026-12-04，PR #6 `feat/rwi-session-companion-live`，commits `da7d260` / `d87c08b` / `951c94a` / `41e2a07`）

- **用户核准设计与架构遵守**：100% 纯 Rust 双端实现（严守 ADR 0002：`rwi-mcp` 保持平台无关零 OS FFI，设备端 `rwi-agent` 持有原生 Live 调度与反堆叠槽位守卫；`computer.companion_live` 为私有内部 RPC，不进入 `tools/list`，零 LLM Token 开销；离线单测默认关闭确保既有测试确定性）。
- **核心能力与防堆叠/防打扰护栏**：
  1. **主会话 1 面板自动随行（零模型提示词依赖）**：在 `AdapterProfile.companion_live`（生产默认 `enabled: true, idle_complete_ms: 120000`）开启后，普通对话在首次 `attach_window`/`bind_window` 或目标窗口操作时自动在主屏拉起浮动 Live 面板；`computer.targets`/`discover` 绝不误弹。单会话锚定不可拆卸的 Context Root Target，跨多个 `attach_window` 窗口（如 Calculator → Podman Desktop）在**同一 `session_id` 上原位热切换**，同窗口连续点击/快照 30s 内零额外 RPC 且不闪烁清帧。
  2. **自动 `✓ RWI DONE` 收位与唤醒**：① 最后一个活动窗口 `detach_window` 立即异步播放 900ms 翠绿 `✓ RWI DONE` 完成态收位（非最后窗口则自动切回剩余窗口）；② 无 RWI 工具调用空闲 **120 秒（2 分钟）**自动收位（任意工具在途期间严格暂停倒计时）；③ 同会话后续再次操作窗口自动无缝唤醒；④ 若用户手动点击面板 `✕` 关闭或调用 `computer.live(hide/stop)`，当前会话不再反复弹回；若显式调用 `show_native_live`/`show_live`，自动礼让退出绝不叠出双面板。
  3. **子会话双层强隔离（绝不绑定父会话、绝不叠窗）**：第一层 `rwi-mcp` 识别 `T3CODE_THREAD_ID`（含 `delegated-task`/`subagent`）、`CODEX_SUBAGENT`/`CLAUDE_CODE_SUBAGENT`/`ANTIGRAVITY_SUBAGENT`/`RWI_SUBAGENT` 或 `RWI_COMPANION_LIVE=off` 直接抑制；第二层双端设备代理全局 `SESSIONS` 强制**每块屏幕同时最多 1 个 `companion` 面板**，即使未知 Harness 启动无标识子会话亦返回 `companion_live_slot_occupied` 静默退避（零报错、零叠窗），不影响手动 `show_native_live` 4 槽位上限。
- **2026-12-04 架构纠偏（操控方宿主机跨设备随行 Live，`951c94a`）与实机驱动加固（`41e2a07`）**：
  - **角色分离**：按用户明确澄清，Live View 永远属于**操控方（当前为 Mac 宿主机及各类 AI Harness）**而非被控端桌面。操作远端/虚拟机（如 `win11-vm`）时，被控端以无头模式（`companion: true, host_image_only: true, host_view_id`，`NoopPresenter`）抓帧推流，**不在 Win11 桌面自动弹出本地 Win32 浮窗**；平台无关 `rwi-mcp`（`companion_live/relay.rs`，默认自动解析本机回环设备为操控方）将有界 PNG 帧、窗口标题与原生应用图标经 `present_remote` 推送至 `mac-host`（`rwi-macos/src/live/remote_companion.rs`），在 Mac 单个 Liquid Glass `NSPanel` 内无缝跨设备热切换（Mac ↔ Win11）并在最后窗口摘除或空闲时并发停止远端抓帧 + 在 Mac 侧播放 900ms 翠绿 `✓ RWI DONE` 完成动画。
  - **跨端真机复测暴露并当场落地修复（`41e2a07`）**：① 跨设备切回清除对端源状态缓存并补齐 `yield_remote_relay_for_manual`，确保 `<30s` 折返 `Win11 → Mac → Win11` 立即原位热切换；② 双端 `follow_companion` 排除无头远端源（`!host_image_only`）且 `retire_headless_remote` 先隐藏 `ViewGate` 再发 `complete`（终止态 `stop_reason="completed"`），根治跨端折返误报 `companion_live_user_dismissed`；③ `RELAY_VIEW_RENEW_INTERVAL` 由 `4s` 调至 `800ms`（匹配 `1500ms` `VIEW_LEASE`）并仅在 `present_remote` 成功后推进 `last_cursor`，根治周期性 `presentation_suspended` 停流；④ 修复 `rwi-windows` `windows_companion_slot_blocks_second_companion_but_allows_manual` 后台抓帧竞态（10/10 确定性通过）并补齐双端无头停止回归断言。
  - **多端路线图**：**Windows 作为操控方**及**远端 Windows/Linux/macOS 主机互联**归档至 [roadmap-multi-os-operator-remote.md](roadmap-multi-os-operator-remote.md)（`d87c08b` 已完成 `Win32PanelPresenter` 面积加权缩放与竖屏等比适配，留作后续复用）。
- **6/6 双端离线门禁（`41e2a07`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64（`cargo xwin clippy --target aarch64-pc-windows-msvc`）`clippy -D warnings` 均 `0` 告警、`cargo test --workspace --locked --offline` **`1,670 passed, 0 failed, 11 ignored`**（49 suites）、`node --test crates/rwi-mcp/tests/live_ui.test.mjs` **`68/68 passed`**。
- **双端生产部署与全链路真机终验（PASS · 严守仅排除微信红线）**：
  - **macOS 生产部署**：已部署新版 `rwi-mcp`（SHA-256 `8c185957...`）、launchd 托管签名 `RWI Agent.app`（SHA-256 `c45926d2...`，证书 `24B346A9...`，PID `66904`，**4/4 macOS 27.3 TCC 完整**；已清理历史 `.app` 回滚目录并刷新 LaunchServices 消除系统设置中 `RWI Agent.before-*` 别名），`profile.json` 启用 `companion_live: { enabled: true, idle_complete_ms: 120000 }`。
  - **Mac 本机随行 8/8 + 真实空闲自动收位与唤醒 PASS**：Layer-1 `delegated-task` 抑制（0 面板）→ `targets/discover`（0 面板）→ 零 Live 调用 `attach_window(Calculator)` 自动拉起 → Layer-2 并发无标识子会话 0 报错零叠窗 → 切换 `Podman Desktop` 原位热切换 → 摘除最后窗口 `✓ RWI DONE` 清零 → 同会话再操作自动唤醒；5s 临时空闲配置实测 `T+1.5s (panels=1)` → `T+7.3s (panels=0)` → 后续 `snapshot` 自动唤醒 `(panels=1)`。
  - **Win11 ARM64 生产部署与 7/7 验收 PASS**：ARM64 `rwi-agent.exe`（SHA-256 `3b8a979c...`，PID `7860`，Session 1），无头推流全程 `0` 个 `RWI.LivePanel.v1` 本地浮窗，16 张 PIL 校验截图 `BAD=0`，环境清零（跨端汇总证据归档于 [results.json](../../outputs/validation/rwi-v2.6-mac-win11-companion-live-2026-12-04/results.json)）。
  - **Mac Operator ↔ `win11-vm` 跨端 6/6 真机终验 PASS（5/5 PIL 校验 `NSPanel` 实拍 `BAD=0`）**：
    1. 4/4 Mac TCC 完整、`mac-host` & `win11-vm` 在线、初始双端 `0` 面板；
    2. 零 Live 调用 `attach_window(win11-vm, Notepad)` → Mac 自动弹出 Liquid Glass 面板（`session_id: live:12`，`win11-vm · a6...` + Fluent Notepad 图标，`200×153 pt`，`win11_local=0`）；
    3. `attach_window(win11-vm, Calculator)` → **同一 `live:12`** 原位切为 Win11 Calculator（`200×191 pt` + Fluent Calculator 图标），静置 **`2.2s`（超过 `1500ms` ViewGate 租约）持续推流 `2 → 5` 帧且 `presentation_suspended=false`**，`win11_local=0`；
    4. `attach_window(mac-host, Calculator)` → **同一 `live:12`** 原位切为 Mac 本地竖屏 Calculator（`160×200 pt`，`pid=96030`，`remote_device=null`），Win11 无头源即刻归零（`win11_active=0`）；
    5. `<30s` 内 `computer.snapshot(win11_calc)` → **同一 `live:12`** 在 **`1.31s`** 内无缝折返 `win11-vm` Calculator（`win11_local=0`）；
    6. 部分 `detach_window` 保持在播，摘除最后窗口后 Mac 侧实拍捕获 900ms 翠绿 `✓ RWI DONE` 完成态动画并以 `stop_reason="completed"` 干净收位（双端面板归零）。实拍证据与 JSON 归档于 [results.json](../../outputs/validation/rwi-v2.6-mac-win11-companion-live-2026-12-04/results.json)。

<!-- RWI_MCP_WINDOWS_UIA_CONTROLS_FIX_2026_12_04 -->
## Windows UIA 控件投影修复（`computer.snapshot` / `computer.controls`，2026-12-04，PR #5 `fix/rwi-mcp-windows-uia-controls`，`8f04fd5`）

- **问题根因**：实机操作 Win11 Settings（`Apps > Startup`）与 `#32770` Run 对话框时发现，生产 `rwi-mcp` 的 `computer.snapshot` / `computer.controls` 在 Windows 上返回 `available_controls: 0, elements: []` 且 `native_complete: "unknown"`。根因为 `crates/rwi-mcp/src/gateway/convenience/controls.rs` 中 `standard_action` 仅放行 macOS `AX*` 动作，且 `eligible_control` 仅检查未合并到原始 `scene.elements` 的 `control_type`；同时 `snapshots.rs::snapshot_native_complete` 未读取 Windows `native_details.uia.walk.complete`。
- **修复与验证（`8f04fd5`）**：在保持 macOS `AX*` 零回归的前提下，让 `standard_action` 兼容 `UIA*` 动作、`eligible_control` 通过主要 UIA 动作（`UIAInvoke`/`UIAToggle`/`UIASelect`/`UIAExpandCollapse`）或 Windows 交互角色（含无 `actions` 的 `#32770` `UIAEdit` / `UIADocument` 等）筛选控件，同时过滤仅带 `UIAScrollIntoView` 的装饰性 `UIAImage`/`UIAText`/`UIAPane` 噪声防挤占 12 KiB 显示预算，并透出 Windows `native_complete`。6/6 离线门禁全绿（`cargo test` **`1,658 passed, 0 failed, 11 ignored`**、`live_ui.test.mjs` `68/68`、`check_architecture.py` `0` 违规、双端 `clippy -D warnings` `0` 警告）；实机验证 Win11 Settings（`available_controls=36/48`、直接返还全部 8 个 `UIAToggle`、`native_complete=true`、`computer.controls` 精准命中 `Apps`/`Startup`）与 `#32770` Run（`available_controls=8`，直接含无 `actions` 的 `Open:` `UIAEdit`）全通。

<!-- RWI_BACKLOG_P2_P3_APP_ICON_2026_12_03 -->
## [双端已落地并实机全通 · Codex 对话流每步图标已实拍验收] 目标应用原生图标极速缩略图提取与跨 Harness 呈现（P2/P3 UI/UX，2026-12-03/04，commits `5033d67` / `1e83d7f` / `codex/toolSurface`）

- **落地范围与架构遵守（`5033d67` + 合流 Win11 `1f00edf` → `1e83d7f` + 每步 `_meta["codex/toolSurface"]`，PR #4 `feat/rwi-core-ux-perf-parity`）**：100% 纯 Rust 双端实现（零脚本/PowerShell/.NET 桥接），严守 ADR 0002（`rwi-mcp` 保持平台无关零 OS FFI，设备端 `rwi-agent` 持有原生图标提取与有界 LRU 缓存；仅取静态 App/EXE 图标，绝不以窗口截屏冒充图标）。
- **核心模块与跨平台能力**：
  1. **共享 HUD 图标合成器（`crates/rwi-pointer/src/live_hud/{icon.rs, draw.rs, font.rs, overlays.rs}`）**：新增 `AppIconBadge`（`1..=64` px、16 位内容哈希）、双线性缩放 + 圆角 SDF 抗锯齿 `blit_rounded_rgba`，在 Live HUD 顶栏磨砂胶囊渲染 `[AppIcon] ● APPNAME · LIVE / CLICK / DRAG / KEY / ✓ DONE`（同时补齐位图字体 `'·'` 中点字形；双端均单独保留未叠层原始帧供 `Mode::Completing` 使用，彻底消除完成态残影；用户已明确确认双端保留 Live View 图标徽章）。
  2. **双端纯 Rust 原生提取器与有界 128 项 LRU 缓存**：
     - **macOS（`crates/rwi-macos/src/native/app_icon.rs`）**：`NSRunningApplication(pid).icon` + `bundleIdentifier`（含 `NSBundle` 回退）→ 回退 `NSWorkspace.sharedWorkspace.iconForFile`，纯 CoreGraphics `CGBitmapContext` 栅格化 `48×48` 直通 RGBA8 + 快速 PNG（`~2.3–4.1 KB`）；同时在 macOS 原生 Liquid Glass PiP 顶栏（`panel.rs` / `presenter.rs`）展示 `16×16` 圆角原生应用图标（不改变 `preview_layout` 既有几何契约）。
     - **Windows（`crates/rwi-windows/src/app_icon{,.rs,/shell.rs,/gdi.rs}` + `rwi-imaging::{encode_rgba_icon, compact_icon_png, resize_visual_rgb}`，合流 Win11 `1f00edf` → `1e83d7f`）**：短超时 `SendMessageTimeoutW(WM_GETICON)` → `GetClassLongPtrW` → `EnumChildWindows`/`EnumWindows` 消歧 `ApplicationFrameHost.exe` 至真实托管 UWP `CoreWindow` 子进程 PID 并通过 `GetApplicationUserModelId` + `SHCreateItemFromParsingName("shell:AppsFolder\\<AUMID>")` + `IShellItemImageFactory::GetImage(48, 48, SIIGBF_ICONONLY)` 获取 Fluent 48×48 图标及 `SIGDN_NORMALDISPLAY` 本地化名称；移除 `SHGetFileInfoW` 误带 `SHGFI_USEFILEATTRIBUTES`，对 `soffice.bin` 等非 `.exe` PE 进程及通用运行时宿主（`python.exe`/`javaw.exe`/`node.exe`）优先经可见窗口或同目录兄弟 `.exe` 提取真实图标，配预乘 BGRA 反预乘与双线性预乘重采样；Live 侧先 `resize_visual_rgb` 再 1:1 叠层并保存 `completing_clean_rgb` 彻底消除 Windows 完成态双层重影。
  3. **零 LLM Token 的跨 Harness 协议与 Codex 对话流每步应用图标（`rwi-agent/src/runtime/app_icon.rs` + `rwi-imaging/src/icon.rs` + `rwi-mcp/src/gateway/{app_icons.rs, tool_surface.rs, live_ui.rs, live_ui/image.rs, live_ui.html}`）**：
     - **Codex / T3 Code 对话流每步前端应用图标（`tool_surface.rs`）**：在网关内按 `target`/`lease`/`(device_id, pid)` 有界 LRU 跟踪当前操作应用，在每次目标窗口工具调用（`attach_window`/`bind_window`/`snapshot`/`click`/`type_text`/`batch`/`live`/`live_view`/`detach_window` 等）的 `CallToolResult._meta["codex/toolSurface"]` 中零 Token 输出 `{ "kind": "computerUse", "app": { "kind": "appId", "appId": "<bundle_id>" } | { "kind": "displayName", "displayName": "<name>" }, "logoUrl": "data:image/png;base64,..." }`（`compact_icon_png` 自动确保 `logoUrl <= 4096` 字符；错误响应严禁触发网络 RPC 仅查内存缓存；与现有 `rwi/live_view` `_meta` 合并互不覆盖；零 `content`/`structuredContent` 污染）。
     - 标准只读 MCP Resource Templates：`rwi://icon/{device_id}/pid/{pid}` 与 `rwi://icon/{icon_id}`（返回 `image/png` 二进制 `blob`，`<= 16 KiB`）；`computer.discover` 顶层去重 `app_icon_uris`、`attach_window`/`bind_window` 顶层 `app_icon_uri`；MCP Apps `live_ui.html` 通过 `_meta["rwi/live_image"]["app_icon"]` 渲染 `22×22` 圆角应用图标。
- **6/6 双端离线门禁 & 双端 + Codex 真机实拍验收（仅排除微信）**：
  - 离线门禁：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 Windows ARM64 `xwin clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,655 passed, 0 failed, 11 ignored`**（49 suites）、`node --test crates/rwi-mcp/tests/live_ui.test.mjs` **`68/68 passed`**。
  - **macOS 生产部署与实机验收**：已部署新版 `rwi-mcp`（SHA-256 `54f46baa...`）与 launchd 托管签名 `RWI Agent.app`（SHA-256 `5e4f4217...`，原证书 `24B346A9...`，**4/4 macOS 27.3 TCC 完整**）。stdio 端到端实测 `mac-host`（`appId: "com.t3tools.t3code"`, `logoUrl: 3,138 chars <= 4096`）与远程 `win11-vm`（`displayName: "explorer"`, `logoUrl: 3,450 chars <= 4096`）全通。
  - **真实 Codex T3 线程对话流步骤图标实拍（PASS）**：拉起真实 `magpie-codex`（`group/chatgpt-auto`）线程在同一轮内依次操作 **Calculator** 与 **Finder**，通过 RWI 实拍并目检展开态截图（`outputs/validation/rwi-v2.5-codex-step-icons-2026-12-04/{02_codex_expanded_steps.png, 04_codex_steps_closeup.png, 06_codex_steps_finder_closeup.png}`，PIL 校验 `BAD=0`）：确认步骤组前亮出原生 Finder 图标，展开列表上半段 Calculator 全部步骤（`attach_window`/`snapshot`/`click`/`detach_window`）显示真实 **macOS 计算器原生图标**，下半段切换至 Finder 后全部步骤立即自动切换为真实 **macOS 蓝色 Finder 原生图标**；Claude Code / Antigravity 上游暂不支持单步图标，用户确认暂不提交 `t3_feedback`。
  - **Windows 11 ARM64 生产部署与实机验收（PR #3 `1f00edf` / `ce6bc5a`）**：ARM64 `rwi-agent.exe`（SHA-256 `b9cea35b...`，Session 1）。`9/9` 真实应用原生 `48×48` 透明 PNG 全通过且 `9/9` 哈希唯一（零白纸回退），MCP 热缓存 **`0.12–0.34 ms`**，Agent 热缓存 `0.65–2.09 ms`，`4/4` Live View HUD 实拍与 `23/23` PIL 校验 PNG `BAD=0`，`computer.snapshot` grounding 帧 100% 洁净，实验目录与计划任务已彻底清零。

<!-- RWI_V23_DUAL_OS_FULL_ECOSYSTEM_2026_12_03 -->
## 双端统一 RWI v2.3 全谱系应用生态、系统表面与 Live View 全生命周期伴随 HUD 验收（30/30 PASS · 23+ 框架与形态 · 仅排除微信，2026-12-03，`feat/rwi-core-ux-perf-parity`）

- **范围澄清与安全红线**：本轮严格按用户要求**仅排除微信（`WeChat.app` / `WeChat.exe` / `Weixin.exe` / `企业微信`，双端 0 启动/0 附加/0 截图/0 点击）**，绝不排除原生应用；全量覆盖 macOS 与 Windows 11 的原生、跨平台、WebView 混合、JVM、脚本 UI、菜单栏/任务栏/溢出托盘、CLI/CMD/TUI、真实系统安全弹窗、纯 Rust Live View 全生命周期 HUD 与零配置自主 Skills 闭环。
- **实测驱动落地并合流 6 项纯 Rust 双端底层产品升级与修复至 PR #4（HEAD `488f453`，5/5 离线门禁全绿）**：
  1. **UI Quality OS 跨平台 Live View 全生命周期 HUD（`258cdff`）**：新增共享 `crates/rwi-pointer/src/live_hud.rs`（含 `font.rs`/`draw.rs`/`overlays.rs`）与 `LiveAction::Complete`，落地青色虚拟光标与点击波纹、多段拖拽轨迹、底部磨砂虚拟键盘遥测胶囊（6×2 发光键阵 + 自动琥珀色 `•••••• PROTECTED` 密码脱敏）、900ms 翠绿 `✓ RWI DONE` 完成态动画及 Win11 `DWMWCP_ROUND` 原生圆角。
  2. **全套 5 份 RWI 捆绑 `SKILL.md` 固化 Live View 全生命周期规范（`725a7e2`）**：要求 Agent 执行桌面/窗口任务前自主开启 Live View、收尾调用 `computer_live(action="complete")` 播放完成动画退出，并同步更新 Codex / Claude Code 生产插件缓存。
  3. **macOS Qt5/PyQt5、Flutter/Electron 自动 AX、菜单栏扩展探测与 `LiveAction` 扁平 Schema（`dbbc655`）**：`ax_window.rs` 新增 16 跳同 PID `AXParent` 回溯根治 `QCocoaAccessibility` 缺失 `AXWindow` 引发的 `ax_hit_not_stable`；`chromium_ax.rs` 基于 `libc::proc_pidpath` 探测 `Contents/Frameworks/` 中的 `FlutterMacOS.framework` / `Electron Framework.framework` 自动启用无障碍（显式排除微信）；新增只读 `AXExtrasMenuBar` 探测（`menubar_extras.rs`）；展平 `LiveAction` 为纯字符串 `enum`。
  4. **Electron 45+ 加强激活 & MCP Apps 完成态视图续期（`fbd21fa`）**：为 Electron 45+ 同步启用 `AXEnhancedUserInterface`；`rwi-mcp/src/gateway/presence.rs` 在 `LiveAction::Complete` 时续期 2,000ms，防止 900ms 完成动画被提前移除。
  5. **Live HUD 真实 AX 标签脱敏与 MCP Apps 完成态流式推帧（`43471e2`）**：新增 `Objects::attributes_for` 还原真实 AX 控件角色/标签并叠加 `live_hud::is_sensitive_value`（拦截 `sk-`/`ghp_`/`gho_`/`github_pat_`/`AKIA`/`Bearer `）；双端 `host_image_only`（MCP Apps）支持完整流式输出 900ms `Mode::Completing` 完成动画帧。
  6. **合流 Win11 PR #3 `3062472`（`488f453`）**：修复 DPI 虚拟化窗口后台抓帧策略（`capture_policy.rs` 自动切至 `WGC D3D11`）、JavaFX 21 Prism `GlassWndClass` UIA 命中定位（`uia_semantics.rs`/`uia.rs`），以及 Win11 真实防火墙 `Shell_SystemDialog` / `Shell_SystemDim` 跨带识别与分级（`popup_policy.rs`/`desktop.rs`）。
- **离线全量门禁与生产部署（`488f453`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 `aarch64-pc-windows-msvc`（`cargo xwin`）双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,639 passed, 0 failed, 11 ignored`（49 suites）**；macOS 生产已部署 `rwi-mcp`（SHA-256 `8759a0e5...`）与签名 `RWI Agent.app`（SHA-256 `3a84510b...`，证书 `24B346A9...`，**4/4 macOS 27.3 TCC 完整**）。
- **双端 30/30 主验收套件 PASS（含嵌入 SP01/SP02 共 32 项命名实测 · 94 张 PIL 校验截图 `BAD=0`）**：
  - **macOS 13/13 PASS**：`M-F01` Swift/SwiftUI（纯后台 + `SecureField` 诚实拒止）、`M-F02` ObjC/AppKit+顶栏 `NSMenu`（纯后台 `Cmd+E` 导出）、`M-F03` Mac Catalyst `Maps.app`（50 节点纯后台切换 `diff=12.12%`）、`M-F04` Electron 45.6+React 19.3+Node 24 IPC（21 DOM 节点）、`M-F05` Hybrid `WKWebView`（26 节点纯后台）、`M-F06` PyQt5（验证 `dbbc655` 根治 `ax_hit_not_stable` 切 Tab 提交）、`M-F07` Flutter Desktop `AweSun.app`（验证 `dbbc655` 自动解锁 `3 → 30` Dart Semantics 节点）、`M-F08` Java 21 Swing、`M-F09` Tcl/Tk（诚实记录 TkCocoa 忽略后台 `CGEvent` 后前台键控+归还）、`M-F10` 菜单栏常驻 `LSUIElement`+`NSPopover`（记录 macOS 27 `_HIHideMenuBar=1` 虚拟 `STATUS_ITEM_WIN=4294967296` 并纯后台操控 Popover）、`M-F11` Headless CLI+`Terminal.app`+`curses` TUI 纯后台、`M-F12` Live View v2.3 **7/7 关键帧实拍**（含琥珀密码脱敏、900ms 翠绿完成态与 Display 1 原生 Liquid Glass PiP）、`M-F13` **零配置 `/tmp` 启动 Codex CLI 自主 Live View 全生命周期**（Prompt 零提工具名，`143.59s` 自主 `computer_show_native_live` → 纯后台完成 ObjC 表单 → `computer_live(action="complete")` 收尾）。
  - **Windows 11 ARM64 17/17 PASS（协同 PR #3，含嵌入 SP01/SP02 共 19 项）**：`FW01` Classic Win32 + `SP02` `HMENU`/右键/`#32770`、`FW02` .NET WinForms + `SP01` 任务栏 `Shell_TrayWnd`（32 UIA）& XAML 溢出托盘 `NotifyIcon`、`FW03` .NET WPF DirectX、`FW04a` Electron 45+React 19+Node IPC、`FW04b` VS Code（142 UIA + Command Palette）、`FW05` EdgeWebView2+React 19、`FW06` PyQt6 Widgets、`FW07` PyQt6 QML D3D11、`FW08` Flutter Skia（视觉锚点闭环）、`FW09a` Java 21 Swing、`FW09b` JavaFX 21 Prism（验证 `488f453`/`3062472` UIA 命中修复）、`FW10a` Tkinter（WGC 后台抓帧修复）、`FW10b` wxPython、`FW11` Avalonia 11 Skia、`SP03` Classic CMD + Windows Terminal TUI + CLI↔WPF 双向联动 `CLI2GUI-5350`、`SP04` 真实 Win11 防火墙 `Shell_SystemDialog`（`PickerHost.exe`）精准分级 `protected_security_modal` 并显式授权 `Allow` 关闭、`LV01` Win11 Live View HUD 5/5 帧 + `945ms` 完成态闭环。
- **统一交付物与 42 图自包含画廊**：[RWI v2.3 双端全谱系中文报告](../../outputs/validation/rwi-v2.3-dual-os-full-ecosystem-2026-12-03/REPORT.zh-CN.md) · [双端指标 JSON](../../outputs/validation/rwi-v2.3-dual-os-full-ecosystem-2026-12-03/metrics.json) · [100% 自包含 Base64 WebP 交互画廊](../../outputs/validation/rwi-v2.3-dual-os-full-ecosystem-2026-12-03/dashboard.html)。

<!-- RWI_V22_DUAL_OS_MULTIAPP_2026_12_03 -->
## 双端统一 RWI v2.2 非绘图多应用生态补充验收（17/17 PASS · 11 大 UI 框架 · 严格排除微信，2026-12-03，`feat/rwi-core-ux-perf-parity`）

- **安全红线核验**：双端全程 100% 严格排除微信（`WeChat.app` / `WeChat.exe` / `Weixin.exe`，零启动/零附加/零截图/零点击）；所有浏览器、文件管理器与文档测试均在本地隔离沙盒/Profile 内执行并已彻底清理（`sandbox_cleanup_leftover_exists: false`）。
- **实测暴露并当场落地合流 3 项双端底层 Rust 产品修复至 PR #4（代码 HEAD `b1d27c2`，GitHub CI `2/2 GREEN`）**：
  1. **macOS Chromium/Electron 惰性无障碍一次性激活（`f5c265d` + `f8ff07d`）**：新增 `crates/rwi-macos/src/native/metadata/chromium_ax.rs`（按 `(pid, process_epoch)` 有界 `HashSet` 仅设置一次 `AXManualAccessibility`/`AXEnhancedUserInterface`，匹配短名 `Chrome`/`Edge`/`Brave`/`Arc`，显式排除原生 AppKit/SwiftUI 与微信）。复测隔离 Google Chrome Web DOM AX 节点由 **`17 → 62`**，解锁纯后台填表提交与 HTTP 回执校验。
  2. **Windows 11 WinUI 3 XAML Island 穿透误判遮挡修复（Win11 `8587ab4` → 合流 PR #4 `b1d27c2`）**：在 `crates/rwi-windows/src/{uia_semantics.rs, desktop/activity.rs, uia/observation.rs}` 增加同顶层 `GA_ROOT` `InputSiteWindowClass` 穿透判定（保留同 HWND 模态与跨窗口遮挡严格 fail-closed），彻底解决 Win11 Notepad `Ctrl+H` 查找替换浮层被误标 `occluded: true` 阻塞 `set_text`。
  3. **Windows 端启用 `Backend::local_pixel_anchor()` 对齐 macOS（`8587ab4` → `b1d27c2`）**：修复 Windows Settings 滚轮与 LibreOffice Writer 跨 `550ms` 光标闪烁周期点击工具栏触发 `stale_reference (backend_not_opted_in)`。
- **离线全量门禁与生产部署（`b1d27c2`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 主机与 `aarch64-pc-windows-msvc`（`cargo xwin`）双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,628 passed, 0 failed, 11 ignored`（49 suites）**；已部署签名 macOS `RWI Agent.app`（SHA-256 `f9cbf4c7...`，原证书 `24B346A9...`，**4/4 TCC 完整**）与 Win11 ARM64 `rwi-agent.exe`（SHA-256 `2e58eacd...`，PID `17808`）。
- **双端 17/17（100% PASS）实机验收结果（36 张 PIL 校验截图 `BAD=0`）**：
  - **macOS 9/9 PASS**：8 款跨框架确定性实测（`A1` TextEdit 纯后台中英写入+选区拖拽存盘、`A2` Clock SwiftUI 纯后台秒表 Start/Lap/Stop、`A3` Finder 隔离沙盒建夹、`A4` Preview PDFKit 纯后台翻页 `diff=62.65%`、`A5` Dictionary WebKit 纯后台查词、`A6` 隔离 Chrome 纯后台填表+HTTP 回执、`A7` Microsoft Excel 动态公式 `D2/D3/D4` 实时算出 `5000`/`1200`/`6200`、`A8` Zed GPUI Metal 关 Restricted 弹窗写码存盘）+ **`LLM-MA-1` 自主 LLM 3 应用纯后台联动**（Claude Code `codex/gpt-5.6-luna`，`412.0s` / 50 次纯 RWI 调用 / 0 Shell，全程 `fg_unchanged=True`，Display 1 Live View `196` 帧，TextEdit→Calculator `1,875`→Chrome 精确 HTTP 回执）。
  - **Windows 11 ARM64 8/8 PASS（PR #3 `c2b87cc`）**：7 款跨框架确定性实测（`A1` Notepad 后台写 27 行+查找替换 `2/2` 落盘、`A2` Calculator 纯后台科学模式 `12²+8×7=200`、`A3` File Explorer 建夹改名 `RWI-Verified-Folder` 导航、`A4` 隔离 Edge 5 类 DOM 控件+滑块+`confirm()`+回执 `RWI-RCPT-1001`、`A5a` Settings 103 节点只读+滚轮、`A5b` Snipping Tool 双模式切换、`A5c` LibreOffice Writer 局部锚点加粗+`#32770` 保存 `.odt` XML 实盘校验 `Rwi 2026`）+ **`A6` 自主 Agent 3 应用端到端闭环**（Antigravity `gemini-4-neon`，70 次纯 RWI 调用，Win32 非激活 Live `35/35` 帧 0 抢焦，Notepad→Calculator `6,120`→Edge `RWI-RCPT-1001`→Notepad 回写落盘）。
- **统一总报告与 36 图自包含画廊**：[RWI v2.2 双端多应用补充验收中文总报告](../../outputs/validation/rwi-v2.2-dual-os-multiapp-2026-12-03/REPORT.zh-CN.md) · [双端指标 JSON](../../outputs/validation/rwi-v2.2-dual-os-multiapp-2026-12-03/metrics.json) · [36 图 100% 自包含 Base64 WebP 交互画廊](../../outputs/validation/rwi-v2.2-dual-os-multiapp-2026-12-03/dashboard.html)。

<!-- RWI_V22_DUAL_OS_COMPREHENSIVE_2026_12_03 -->
## 双端统一 RWI v2.2 工程缺陷根治、无上限公平全矩阵、全生态弹窗、后台拖拽、Live View 与 13 大 CUA 生态总验收（2026-12-03，`feat/rwi-core-ux-perf-parity`）

- **先行落地并合流 6 项工程级修复至 PR #4（HEAD `4f3f481`，CI `2/2 GREEN`）**：
  1. **Antigravity 原生下划线工具名通告（`ebf4ab2`）**：`rwi-mcp` 握手层识别 strict-regex 宿主后在 `tools/list` 原生发布 53/53 无点号 `computer_*`/`browser_*` 工具名（Codex/Claude 保持点号），3 个全新 Antigravity 线程实机 3/3 自动发现全部 53 个工具。
  2. **Apple ID/钥匙串安全模态扩展 + 同进程 `owned_popups` 顶层透出（`a9be9f7`）**：补齐 `FollowUpUI`/`AuthKit`/`CoreServicesUIAgent`/`LocalAuthenticationRemoteUI` 中英文安全模态分类（`protected_security_modal` + `requires_human_action: true`）；并在 `computer.snapshot` 顶层透出同 PID 跨屏/不重叠弹窗（如 Krita `PNG image` 导出窗）。
  3. **`computer.batch` 步间稳定等待与严格派发前单次刷新（`8dab19f`）**：新增 `step_settle_ms`（`0..=2000ms`）与严格派发前 180ms 稳定刷新（绝不重放已发输入），消除 Qt 延迟重绘引发的 `local_pixel_surface_changed`；E2 实机 1 批 3 曲线 3/3 通关。
  4. **合流 Win11 跨带 Toast 发现与安全弹窗分类修复（`bf192c8` → `9d28b13`）**：通过 `FindWindowExW` 补齐 `EnumWindows` 遗漏的 `ZBID_IMMERSIVE_NOTIFICATION` 通知带窗口，实机发现并 `UIAInvoke Dismiss` Win11 原生 Toast（`hwnd:203b6`）。
  5. **macOS Powerbox `NSSavePanel` / 同 PID Sheet / `osascript` 告警精确分级（`1d108e1`）**：补强 `crates/rwi-macos/src/native/occlusion.rs`，匹配跨进程 `Open and Save Panel Service`、标准保存/覆盖/未保存 Sheet 标题（零误判普通文件名）及 `osascript` 系统告警为 `dismissible_os_dialog`（安全标题仍优先升级 `protected_security_modal`）。
  6. **合流 Win11 5 级全生态弹窗、UIPI 提权边界、反截屏 WDA 与穿透 HUD 过滤（`30d2549` → `4f3f481`）**：引入可移植 `crates/rwi-windows/src/popup_policy.rs`（`protected_security_modal > elevated_uipi_modal > dismissible_os_dialog > app_popup_overlay > ordinary_app_interruption`）、`QueryFullProcessImageNameW`、`E_ACCESSDENIED` UIPI fail-closed、`GetWindowDisplayAffinity` 双层透出 `capture_protected` 与 `WS_EX_TRANSPARENT` 穿透浮层零误报过滤。
- **离线全量门禁（`4f3f481`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 主机与 `aarch64-pc-windows-msvc`（`cargo xwin`）双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,625 passed, 0 failed, 11 ignored`（49 suites）**。
- **生产部署**：Mac 宿主 `rwi-mcp`（SHA-256 `4c3ae273...`，保留回滚包）、签名 `RWI Agent.app`（SHA-256 `a92be59b...`，原证书 `24B346A9...`，**4/4 macOS 27.3 TCC 完整**）；Win11 ARM64 `rwi-agent.exe`（SHA-256 `90816efd...`）。
- **双端 20 类全生态弹窗与全屏合规审计**：
  - **Mac 8 类（`E1–E4` + `M-P1–M-P5`）**：100% 最大化 TextEdit 覆盖下后台计算 `256×16=4,096`（`M-P1`）与 Krita 100% 覆盖 `7×8=56`（`E1`）、Krita 未保存确认框 Cancel/No 闭环（`M-P2`）、跨进程 Powerbox `NSSavePanel` 精确归类 `dismissible_os_dialog` + 独立截屏 + Cancel（`M-P3`）、macOS 27.3 `Notification Centre` 通知横幅发现与 AX 文本解析（`M-P5`）、`owned_popups` Cancel/OK/Close 三连（`E3`）、TextEdit 突袭恢复 + `batch` 3/3 曲线（`E2`）、macOS 27.3 TCC/Apple ID/钥匙串 0 自动点击（`E4`）；`M-P4` 跨进程 `osascript` LSUIElement 告警实现发现/独立截屏/`dismissible_os_dialog` 分级，并如实记录无 AX 树窗口的 `input_domain_fenced` 安全护栏。
  - **Win11 12/12 PASS（PR #3 `7cb0b11`）**：100% `F11` Edge 全屏背后零抢焦 Notepad/Calc `4,096` + 显式破全屏、`#32770`/WinUI 3/Confirm Save As/跨带 Toast（`hwnd:203b6`）、空标题角落广告与促销弹窗关闭、High-IL 防火墙/管理员安装器 UIPI 拒止、被遮挡提权 `Taskmgr.exe` 自动 WGC D3D11 回退截屏、`WDA_EXCLUDEFROMCAPTURE` 反截屏双层告警、真实空标题 `OpenWith.exe` 及穿透 HUD 0 误报对照。
- **后台拖拽 4/4 零抢焦点实证 & RWI Live View 实机验收**：
  - **后台拖拽**：Mac 实证 4/4 零抢焦点 PASS——无遮挡副屏 Krita 曲线（`B1`）、被前景 TextEdit 物理覆盖 29.4% 正下方穿透落笔（`B2`）、暴露区续画（`B3`）以及**原生 AppKit `TextEdit` (`NSTextView`) 文本选区拖拽保持灰红绿灯 0 抢焦点**（`B4`），反超 `trycua/cua`（代码硬拒绝 macOS 后台拖拽 `background_unavailable`）；Win11 诚实拒止被遮挡像素拖拽（拒绝静默丢失的 `PostMessageW` 与 8/8 抢焦点伪触控笔）同时保持后台语义全通。
  - **RWI Live View**：实机验证 macOS `computer.show_native_live`（`RWI_Agent_native_nonactivating_panel` `NSPanel` Popover 材质，258.4ms 启动、16/16 帧、0 抢焦点、`hide→resume→stop` 全通）+ Win11 `RWI.LivePanel.v1`（`WS_EX_NOACTIVATE` + `WDA_EXCLUDEFROMCAPTURE`）+ MCP Apps `v9.html`，并对比 T3 Code / ChatGPT / `trycua/cua` / Claude Cowork / ZCode / UFO² 给出 v2.3 尺寸与自动触发优化建议。
- **双端无 360s 截断全量模型矩阵（保留全部历史优质产物）**：
  - **Mac Krita（Display 3 纯后台 `Size: 9.61 px`，新增 14 项无上限 v2.2 + 留存 10 项 v2/v2.1）**：取消 360s 硬截断后 5/7 原被截断模型纯后台零抢焦点完整落盘——`G-CDX-KIM`（`645.3s` / 38 calls / **`110.3 KB`**）、`G-CDX-TER`（`677.2s` / 36 calls / **`102.8 KB`**）、`G-CDX-DSF`（纯文本盲画双色 **`95.5 KB`**）、`G-CDX-AST`（`804.3s` / 多色 **`92.0 KB`**）、`G-CDX-AUTO`（`320.7s` / 22 calls / **`66.8 KB`**）；联同 Antigravity `gemini-4-carbon`（**`119.8 KB`** 细节冠军）、`claude-opus-5-5`（29 calls / **`109.0 KB`**）、`gemini-4-hydrogen`（**`102.4 KB`**）、Claude Code `gpt-5.6-terra`（**`79.3 KB`**）、`gpt-5.6-luna`（**`75.2 KB`**）、`gpt-6.2-sol`（**`62.6 KB`**）以及留存 `M-V21-5`（`deepseek-v4.1-flash` 4 色 **`127.9 KB`**）与 `M-V21-6`（`gemini-4-neon` **`116.9 KB`**）；另如实记录 `G-CDX-GLM`（`computer.js` 41KB 超大参数触发 `max_output_tokens`）与 `G-CC-KIM`（保存时误点 Open 触发 `NSOpenPanel` 循环）的真实自然行为。
  - **Win11 Paint（`1400×900`，扩展至 17/17 100% PASS，PR #3 `7cb0b11`）**：新增 `V2.1-M14` `deepseek-v4.1-flash`（**32 calls 全场最少** / `42.3 KB`）、`V2.1-M15` `glm-5.4`（`55.5 KB`）、`V2.1-M16` `glm-5.3`（`recover_input` 自恢复 `26.4 KB`）、`V2.1-M17` `step-5`（`49.4 KB`），联同原 13 项（`gemini-4-carbon` **`64.4 KB`** 最高、`gemini-4-hydrogen` **`334.1s`** 最快）。
- **T3 Code 拆包、全球 13 大 CUA 生态调研与无上限竞品实测**：
  - 实证拆包 `T3 Code 0.1.13`（85 MCP 工具含 14 网页 `preview_*` + 12 FPS Web PiP 与 4 移动设备 `device_*`，0 个桌面 OS CUA 工具，`local-cua` 为未接线 `@cursor/sdk`），并完成 UI-TARS / Agent-S / UFO² / OmniParser / Claude / Codex / cua / Midscene / Cursor / Peekaboo / Automator / OS-Atlas / AutoGLM 13 大生态横评。
  - 取消超时限制重测 **`C-WB-2`**（WorkBuddy CUA v0.0.3 / `deepseek-v4.1-flash[1m]`）：自然跑满 `1,196.0s` / **`173 calls`（同模型 RWI `M-V21-5` 48 calls 的 3.6×）** / `exit=0`，最终因缺乏持续前台激活且无法寻址 macOS XPC `Saving As` 面板导致 6 轮保存全败（**`0 B` 落盘** vs RWI 同模型纯后台 4 色 **`127.9 KB`**）。
- **总报告与 100% 自包含 Base64 WebP 画廊**：[RWI v2.2 双端全面总报告](../../outputs/validation/rwi-v2.2-dual-os-comprehensive-2026-12-03/REPORT.zh-CN.md) · [全量指标 JSON](../../outputs/validation/rwi-v2.2-dual-os-comprehensive-2026-12-03/metrics.json) · [64 图自包含 Base64 WebP 交互画廊](../../outputs/validation/rwi-v2.2-dual-os-comprehensive-2026-12-03/dashboard.html)。

<!-- RWI_V21_DUAL_OS_UNIFIED_BENCHMARK_2026_12_03 -->
## 双端统一 RWI v2.1 升级、核心特性实机验证、3-Harness 对称多模型矩阵与竞品横评（2026-12-03，`feat/rwi-core-ux-perf-parity`）

- **统一基线与双端增强**：在 PR #4（`feat/rwi-core-ux-perf-parity`）合流 PR #3（`c8bc9c3`）及本轮 Win11 专项修复（`e7927dd` → `91561b3`），纯 Rust 落地 6 项核心升级：
  1. **统一双端指针反馈 HUD（`052621f`）**：`crates/rwi-pointer/src/coords.rs` 实现 4×6 清晰像素字体右下角实时 `(x,y)` 磨砂坐标胶囊与边缘自动防裁切翻转；双端对齐 `3200ms` 驻留 + `450ms` 硬件淡出，并修复 Mac 标签坐标偏移与毫秒时钟 BUG。
  2. **多会话协作租约 FIFO 排队与占用者归因（`74d2cb9`）**：`rwi-core/src/lease.rs` 引入原子 `.holder.json` 与 `claim_cooperative(wait_ms)` FIFO 排队，严格区分协同 RWI 会话与物理人工输入（对人类 HID 始终立即让行）。
  3. **3 级意外中断/弹窗分级 + macOS 27.3 分裂 TCC 遥测 + `control_channels`（`f23f1af`、`b2c851b`、`eb6f890`）**：双端统一透出 `ordinary_app_interruption` / `dismissible_os_dialog` / `protected_security_modal`（`requires_human_action: true`）；实机捕获 macOS 27.3 `UserNotificationCenter` 录屏 TCC 同意窗后即时升级为 `protected_security_modal`；暴露 `native_semantic` 与 `synthetic_input` 控制通道及 macOS 27.3 分裂 TCC 模型。
  4. **实战摩擦消除与 Windows Z-order 遮挡对齐（`49afad6`、`91561b3`）**：`CATALOG_TTL_MS` 扩至 `30s`、修复 Mac `bring_to_front` 同 PID 竞态与 Krita 动态 `(N.N MiB)` 标题防抖；Win11 升级全 Z-order 矩形相交遮挡遍历并解耦窗口内 `element.occluded`，打通外部前台覆盖 `>59%` 下的后台 `Notepad` `WM_SETTEXT` 写入。
- **离线门禁（`91561b3`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 主机与 `aarch64-pc-windows-msvc`（`cargo xwin`）双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,613 passed, 0 failed, 11 ignored`（49 suites）**。
- **双端 7 项新特性实机验收（7/7 PASS）**：Mac `M-COOP`（`waited_ms=1210`）、`M-HUD`（`[1858,243]` 3200ms 驻留/淡出）、`M-INT`（33.9% 遮挡分级 + 1 次 `bring_to_front` 夺回）；Win11 `W-HUD`（`1501,998` 坐标牌 + 边缘左翻）、`W-COOP`（`waited_ms=1825` + 像素新鲜度防盲写）、`W-INT`（Calculator + `#32770` 分级恢复）、`W-BG-TRUE`（客体内部前景 Paint 物理覆盖 Notepad `59.52%` 与 Calculator `71.26%` 下 0 抢焦并行写入与算得 `8,712`）。
- **对称 3-Harness × 多模型矩阵 & 竞品控制变量横评**：
  - **Win11 Paint（`1400×900`）**：8/8 全通且 `#32770` 一次落盘，`antigravity / claude-opus-5-5 (medium)` 以 `407.9s` / 40 次调用夺魁；零视觉 `auto/deepseek-v4-pro` 靠 UIA 精确成画较 v1 提速 `4.53×`。
  - **Mac Krita（`1200×800` Display 3 全程 0 抢前台）**：5/7 完整成图（`antigravity / gemini-4-neon (xhigh)` 37 次调用画出扶把踩踏四色成图并无 `*` 落盘 `116,929 B`；`deepseek-v4.1-flash` `127,892 B`；`gpt-5.6-luna` `97,814 B`；`gpt-6-luna` 双宿主 34/64 次调用）；另如实归档 `casa/gpt-6.2-sol (medium)` 在纯视觉色轮下的保守退缩/滑条像素守卫复盘。
  - **控制变量竞品实测**：Mac `WorkBuddy CUA v0.0.3`（`C-WB-1` 同模型同宿主：87 次调用 = RWI 的 `2.56×`、六边形车轮 + 杂线、抢前台且触发 macOS 27.3 Host TCC 录屏弹窗）；Mac `Codex SkyComputerUseClient`（`C-OAI-1` 副屏全报 `-10005`、`C-OAI-1b` 主屏仅留 4 黑斑、抢前台、非 Codex 宿主报 `-10000`）；Win11 `OpenAI.Codex @oai/sky v0.7.26`（实机受审批弹窗阻塞、结构性 `activate_window` 抢前台、无曲线/无 batch）。
- **报告与自包含画廊**：[RWI v2.1 双端统一中文报告](../../outputs/validation/rwi-v2.1-dual-os-benchmark-2026-12-03/REPORT.zh-CN.md) · [统一指标 JSON](../../outputs/validation/rwi-v2.1-dual-os-benchmark-2026-12-03/metrics.json) · [100% 自包含 Base64 WebP 可视化画廊](../../outputs/validation/rwi-v2.1-dual-os-benchmark-2026-12-03/dashboard.html)（前序 v2 画廊亦已重写为自包含版：[rwi-v2 dashboard.html](../../outputs/validation/rwi-v2-dual-os-benchmark-2026-12-02/dashboard.html)）。

<!-- RWI_V2_DUAL_OS_UNIFIED_BENCHMARK_2026_12_03 -->
## 双端统一 RWI v2 升级、Antigravity MCP 兼容修复与全量实机对比验收（2026-12-03，`feat/rwi-core-ux-perf-parity`）

- **双端合流与升级上线**：将 PR #3（`feat/rwi-windows-arm64-parity`, `941e9e7`）与 PR #4（`feat/rwi-core-ux-perf-parity`, `c89a44f`）合流为统一基线 `69e5b64`；随后在共享宿主机 `rwi-mcp` 落地两项 Antigravity 关键兼容修复：
  1. **`23c2f66`（预初始化探测处理）**：新增 `crates/rwi-mcp/src/gateway/handshake.rs`（`PreInitTransport`），在 `initialize` 前收到 `server/discover` 等探测请求时返回标准 JSON-RPC `-32601 Method not found`（`ping` 返回 `{}`）而不关闭 stdio，并补齐真实 stdio 集成测试。
  2. **`d977777`（下划线工具别名归一）**：`gateway.rs::call_tool()` 将 Antigravity 发送的下划线别名（`computer_*`/`browser_*`/`terminal_*`）归一到点号规范名（`computer.*`/`browser.*`/`terminal.*`），并补齐真实 stdio 集成测试。
- **生产部署与双端同步**：
  - 共享宿主机 `rwi-mcp`：原子升级至 `d977777`（SHA-256 `09794a2db3ec356f71566f3651f6f85c548179fa5bc7a2b1fae75aefa751e91c`，保留回滚包，同步 Codex/Claude/Gemini 全部插件目录）；
  - macOS `RWI Agent.app`：以原证书（叶 SHA-1 `24b346a95ec8f450f7d8433a2e1876568dbcb2f8`）签名升级至 `69e5b64`（SHA-256 `5e2c606c6421da39f8401f42233c8fe43bd9e4ba90eb925cfcf29ace0e74487d`，TCC 4/4 完整，保留回滚包）；
  - Windows 11 ARM64 `win11-vm`（协同线程 `feat/rwi-windows-arm64-parity`）：合入 `69e5b64` 并修复 3 项 Win11 运行时问题（`drag(points)` `<1ms` 中间点守卫、UWP `CoreWindow` `AttachThreadInput` 1200ms 激活、WinUI3 Notepad `RichEditD2DPT` `WM_SETTEXT` 196ms 后台写入），部署 `rwi-agent.exe`（`2fc53280...`）。
- **离线门禁（`d977777`）**：`cargo fmt --all -- --check` PASS、`check_architecture.py` `0` 违规、`cargo test --workspace --locked --offline` **`1,606 passed, 0 failed, 11 ignored`（49 suites）**、主机与 `aarch64-pc-windows-msvc` 双目标 `clippy -D warnings` `0` 警告。
- **双端统一 RWI v2 实机全量对比（零 RWI v1 旧数混入）**：
  - **macOS Krita 5.3.5（9 轮 × 3 宿主 × 7 模型家族）**：`magpie-codex / codex/gpt-6-luna` 最快 **2m26s / 9 次调用** 零抢焦完成；`antigravity / gemini-4-neon`（8m13s）与 `claude-sonnet-5-5`（4m00s）严格后台零抢焦产全彩成图；`magpie` Claude Code 解锁 53/53 工具并证实 `casa/gpt-6.2-sol`（5m38s 已落盘 `61,089 B`）、`casa/gpt-6.2-astra`、`group/glm-5.4`、`auto/deepseek-v4-pro` 全部原生看图；双端独立复现 `magpie-codex` 代理对非内置模型（`casa/*`）剥离内联 PNG 的宿主路由差异。
  - **Windows 11 Paint（8 轮 × 3 宿主 × 6 模型）**：全 3 宿主 100% 跑通，`claude-sonnet-5-5` 4.7 分钟完成后台遮挡+17 帧 Live+前景四色落盘，`deepseek-v4.1-flash` 较 RWI v1 提速 `12.0×`、`glm-5.4` 提速 `2.58×`、`gpt-6-luna` 提速 `1.56×`，7/7 轮 `#32770` 保存 100% 一次成功。
  - **双端多应用后台 + 遮挡 + 5 款竞品对比**：Mac `Calculator 579` + `TextEdit` 中英双语零抢焦与 `75.72%` Finder 遮挡 `50ms` 诊断恢复 PASS；Win11 `Calculator 5,754` + `Notepad` `196ms` 后台中英写入与 `93 B` UTF-8 落盘 PASS；5 款竞品（`@oai/sky`、`WorkBuddy CUA`、`ZCode CUA`、`Claude Code Native CUA`、`CUA Driver`）全部实机对照归档，无遗漏。
- **报告与画廊**：[双端统一中文报告](../../outputs/validation/rwi-v2-dual-os-benchmark-2026-12-02/REPORT.zh-CN.md) · [指标 JSON](../../outputs/validation/rwi-v2-dual-os-benchmark-2026-12-02/metrics.json) · [可视化画廊](../../outputs/validation/rwi-v2-dual-os-benchmark-2026-12-02/dashboard.html)。

<!-- RWI_WINDOWS_V2_FULL_BENCHMARK_2026_12_02 -->
## Windows 11 ARM64 RWI v2 统一升级、原生补齐与多宿主全量实机基准（2026-12-03，`feat/rwi-windows-arm64-parity`）

- **统一基线与受控上线**：同步 `origin/feat/rwi-core-ux-perf-parity`（`69e5b64`）并配合宿主机 `rwi-mcp`（`d977777`），在 `win11-vm`（Windows 11 Pro ARM64，Session 1，Medium IL `8192`）上线新版 `rwi-agent.exe`（最终生产包 `agent-2fc5328076e3d6488052a90462f2d76c39232773f28a593e9c6bd4f539a33616`，保留全部历史目录可秒级回滚）。
- **三项实机暴露的 Windows 原生问题当场修复**：
  1. **按住拖拽曲线中间点 COM UIA 瓶颈修复（`crates/rwi-windows/src/input.rs`）**：对齐 macOS `drag.rs`，首点按下执行完整 UIA 作用域校验，按住移动采样点执行 `<1ms` Win32 会话/窗口/几何/前台/命中守卫，彻底消除 17 点 `drag(points)` 圆弧触发 `drag_schedule_late`（`2517ms` → `3437ms` 含 `snapshot_after` 零超时）。
  2. **UWP `Calculator` → Win32 前台升级线程队列修复（`crates/rwi-windows/src/native/foreground_ops.rs`）**：初始化 Rust 工作线程消息队列并同时附着外层窗口与 `GetGUIThreadInfo(0)` 活动 `CoreWindow` 线程（1200ms 轮询），解决 UWP 置顶时 `bring_to_front` 报 `foreground_lock_rejected`。
  3. **Win11 新版 `Notepad`（`RichEditD2DPT`）后台零抢焦点 `set_text` 补齐（`crates/rwi-windows/src/uia/actions/win32_text.rs`、`text_focus.rs`、`uia.rs`）**：对同进程原生 `Edit`/`RichEdit*` `HWND` 支持有界超时 `WM_SETTEXT` + `EM_SETMODIFY` + `EN_UPDATE/EN_CHANGE` + 双重 `WM_GETTEXT` 回读，实现被遮挡 `Notepad` `196ms` 后台中英混合写入且零焦点抢占。
- **全量矩阵实机结果（零脚本生图）**：
  - **W1（Windows Paint `1400×900`「鹈鹕骑单车」，3 大客户端 × 6 大模型共 8 轮）**：`magpie-codex`（`gpt-6.2-sol` `235.7s`、`gpt-6.2-astra` `486.7s`/`34.5KB`、`gpt-6-luna` `491.1s`/`32.0KB` 较 v1 提速 `1.56x`）、`magpie` Claude Code（`gpt-6.2-sol` `304.6s`/`33.5KB` 从 v1 `0/52` 拒载到全通、`glm-5.4` 五色 `43` 笔 `731.1s`/`50.4KB` 较 v1 提速 `2.58x`、`deepseek-v4.1-flash` 五色 `39` 笔 `370.2s`/`53.2KB` 较 v1 提速 `12.0x`）、`antigravity`（`gemini-4-neon` 四色 `384.4s`/`46.9KB` 零失败、`claude-sonnet-5-5` 后台遮挡 `PrintWindow` + `show_native_live` 17 帧零抢焦点 + 显式升级四色绘制保存 `282.2s`/`51.5KB`）。
  - **W2 + W3（`Notepad + Calculator` 严格后台并行零抢焦点 + 遮挡诊断升级保存）**：哨兵 `Paint` 保持前台下，后台被 `Calculator` 遮挡的 `Notepad` 准确输出 `window_occluded: true` 与 `occluding_windows: [Calculator]`，后台 `WM_SETTEXT` 写入 93 字节中英混合文本、后台 `Calculator` `UIAInvoke` 算出 `5,754` 全程 0 抢焦点，随后显式 `bring_to_front` + `#32770` 保存 `w3-unicode-note.txt`（磁盘字节级校验 100% 匹配）。
  - **竞品 CUA 对标与离线门禁**：盘点 `win11-vm` 已装 `OpenAI.Codex`（`@oai/sky` `26.908.4834.0` / `26.1120.6357.0`）及未装项（Claude Desktop / WorkBuddy / ZCode / `cuadriver`），完成多点曲线、后台零抢焦点、`#32770` 语义落盘逐项横评；全工作区 `fmt`、架构棘轮（0 违规）、双目标 `clippy -D warnings`、`cargo test`（**`1,605 passed, 0 failed, 11 ignored`**）全绿。

报告：[2026-12-03 Win11 ARM64 RWI v2 全量实机基准报告](../../outputs/validation/windows-rwi-v2-full-benchmark-2026-12-02/REPORT.zh-CN.md) · [metrics.json](../../outputs/validation/windows-rwi-v2-full-benchmark-2026-12-02/metrics.json)。

<!-- RWI_CORE_UX_PERF_PARITY_2026_12_02 -->
## 跨平台效率、兼容与诊断升级（2026-12-02，`feat/rwi-core-ux-perf-parity`）

- **实战基线驱动**：综合近 24 小时 Windows/macOS 实机与 7 路 CUA Krita 鹈鹕骑单车对比基准暴露的真实短板，在严格守住原生身份绑定、协作租约、持久化禁重放、零静默抢焦点及真实能力报告等不变量前提下落地五项核心增强：
  1. **严格 MCP 宿主兼容（`80c63cc`）**：将 `browser.session` schema 规范化为扁平根 `type: "object"` + `properties`（移除顶层 `oneOf`，保留 `SessionArgs` 运行时严格分支校验），修复 Claude Code 拒收整份 `tools/list` 问题；在 `rwi-core`、`rwi-mcp` 单元测试与真实 stdio 集成测试中为全部 53 个工具加上对象根断言。
  2. **无损 PNG 极速编码（`80c63cc`）**：`rwi-imaging` 与 `rwi-macos/src/capture/image.rs` 切换至 `png::Compression::Fast`（`fdeflate`），在 100% 保持标准无损像素的前提下大幅降低每帧 `observe` / `capture_visual` / `computer.image` 编码耗时。
  3. **macOS z-order 遮挡与系统弹窗诊断（`b3e3172`）**：新增只读 CoreGraphics z-order 检测模块 `crates/rwi-macos/src/native/occlusion.rs`，在 `observe`/`capture_visual` 及 `computer.snapshot` 顶层（仅在遮挡时透出）暴露与 Windows PR #3 对齐的 `window_occluded` / `occluding_windows` / `system_modal_present` 字段；当 `current_foreground` 不可得时，在 `bring_to_front` / `press_hotkey` 的 `foreground_identity_unavailable` 错误中透出上层系统弹窗（如 `UserNotificationCenter` / `SecurityAgent`）。
  4. **平滑曲线拖拽与安全有界批处理（`47ace53`）**：`computer.drag` 新增可选 `points`（2–128 点，弧长均匀时间戳，兼容既有 `from`/`to`）并复用已交付 `ViewGeometry` 避免多余 `resolve_view` RPC；新增 `computer.batch`（1–24 步 `click`/`drag`/`hover`/`scroll`/`wait`，单合作租约、逐步确定性防重放 ID `{request_id}:s{i}`、每步复验窗口身份/几何/模态不变、异常即停并先释放租约再单次 `snapshot_after`）。
  5. **物理键盘覆盖、自定义控件命中与 Skills 同步（`c5632a0`）**：macOS 与 Windows 键表补全 `0-9`、`[`/`]`、`=`、`-`、标点、`delete`/`home`/`end`/`pageup`/`pagedown`、`f1`-`f12`；加固 macOS `point_element` 对 CEF/自定义叶子节点缺失 `AXPosition`/`AXSize` 的严格窗口子树回退；更新 `real-world-interaction` 与 `rwi-macos` Skills。
- **离线验证**：`cargo fmt --all -- --check`、`check_architecture.py`（0 违规）、`cargo test --workspace --locked --offline`（1,587 passed / 0 failed / 11 ignored）、`cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` 全绿。

<!-- RWI_WINDOWS_ARM64_PARITY_2026_12_02 -->
## 当前进展（Windows ARM64 全能力收口与多模型 Paint 实机基准 `feat/rwi-windows-arm64-parity`，2026-12-02）

- **隔离开发与受控上线边界**：全部源码在独立 worktree 分支 `feat/rwi-windows-arm64-parity`（对应 [PR #3](https://github.com/DestroyedTeam/RealWorldInteraction/pull/3)）维护，根工作区（macOS 线）与 Mac `RWI Agent.app`（`mac-host`）保持未动。
- **已上线版本与可逆回滚路径**：
  - `win11-vm` `rwi-agent.exe`（Session 1，Medium IL `8192`，ARM64）：`agent-9ef40140b9c95cb780a69a361b3704485a91aeb0e89f843f20d5e2720d67bb9f/rwi-agent.exe`（SHA-256 `9ef40140b9c95cb780a69a361b3704485a91aeb0e89f843f20d5e2720d67bb9f`），原生产目录 `agent-e3adf9df...` 及前序灰度包完整保留。
  - Mac 宿主 `rwi-mcp`：SHA-256 `ceee1815ee7369503cf186d450cd5fddb905614aa431d0a51b0eef096e67a7a3`，备份保存于 `client-v1/rollback/rwi-mcp-before-windows-arm64-20261201`。
- **Phase 1 + Phase 2A 全量 Windows 能力落地（先前未实现的 5 项已全部实现并实机通过）**：
  1. **安全与桌面遥测**：UIPI 完整性级别与进程架构（`IsWow64Process2`）预检、`current_foreground` / `user_input_recent_seconds` 实时遥测、`window_hierarchy` / `Backend::popups()` 模态与拥有弹窗盘点、`Backend::feedback()` 指针指示层、硬件扫描码（`MapVirtualKeyW`）及原生 ACL 证书续期/v2 升级包。
  2. **后台截屏、WGC 兜底与遮挡诊断**：未遮挡桌面 `BitBlt` → 遮挡/后台 `PrintWindow(PW_RENDERFULLCONTENT)` + `>99.5%` 黑帧守卫 → `Windows.Graphics.Capture`（`capture_wgc.rs`，D3D11 硬件 + WARP 回退）自动兜底，并在 `native_details` 输出 `occluding_windows` 顶层遮挡窗诊断，杜绝外部/系统弹窗覆盖时的视觉盲区。
  3. **富 UIA 语义树、后台模式动作与 `#32770` 保存对话框通知修复**：512 节点 / 深度 32 / 2500ms 语义树、5 种后台模式动作（`UIAInvoke`/`UIAToggle`/`UIAExpandCollapse`/`UIASelect`/`UIAScrollIntoView`）、`computer.focus_element`、`computer.reveal`、`computer.set_text`（新增同进程 Win32 `Edit` 的 `EM_SETMODIFY` + `WM_COMMAND(EN_UPDATE/EN_CHANGE)` 有界超时通知，彻底解决 Windows `#32770` `IFileSaveDialog` 在 `ValuePattern::SetValue` 后不刷新保存文件名的问题）。
  4. **Live 实时预览与缓存图像导出**：实现 `computer.live` / `show_native_live` / `show_live`（支持 `host_image_only` + `computer.live_image` 缓存 PNG 读取，以及原生非激活置顶预览面板 `RWI.LivePanel.v1` + `WDA_EXCLUDEFROMCAPTURE` 防自拍递归 + 最多 3 个附加监控窗口）。
  5. **后台固定附着、窗口局部选择与跨窗配对拖拽**：实现 `computer.attach_window` / `detach_window`（`activated: false` 零抢焦点后台目标）、`computer.select_window_local`（`Main`/`Key` 窗口局部选择 + 无持键栅栏证明）与 `computer.drag_between`（双绑定窗口逐点守卫 `SendInput` 跨窗拖拽）。
  6. **显式前台升级与窗口控制**：`computer.focus_window` / `bring_to_front`、`computer.hotkey` / `press_hotkey`、`computer.hover`、`computer.move_window`。
- **离线回归与实机多模型基准结果**：
  - 离线全量门禁：`cargo fmt --check`、架构棘轮（`violations: []`）、主机与 `aarch64-pc-windows-msvc` 双目标 `clippy -D warnings`、工作区测试 **`1,592 passed, 0 failed, 11 ignored`（49 suites）** 全部零告警通过。
  - 实机功能验收：Phase 1 基础 20/20 PASS + Phase 2A 新增能力 7/7 PASS + `#32770` `Save as` `set_text` 实机落盘验证 PASS。
  - 多模型 Windows Paint「鹈鹕骑单车」实机对比（零脚本生图）：完成 `auto/deepseek-v4-pro`（前台盲画，74.0 分钟）、`group/glm-5.4`（严格后台遮挡验证 + `show_native_live` 34 帧零抢焦点 + 显式升级 62 笔多色绘制，31.4 分钟）、`codex/gpt-6-luna`（原生多模态视觉前台绘制 + `#32770` `set_text` + `UIAInvoke("Save")` 一次成功，12.8 分钟）三轮串行测试，并与 Windows 原生 Codex `@oai/sky` 基线完成逐项对比。

报告：[Windows ARM64 实战复盘、横评与对齐报告](./windows-arm64-parity-audit-2026-12-01.md) · [2026-12-01 Win11 ARM64 实机验收报告](../../outputs/validation/windows-arm64-live-acceptance-2026-12-01/REPORT.md) · [2026-12-02 全能力补齐与多模型 Paint 基准报告](../../outputs/validation/windows-paint-pelican-benchmark-2026-12-02/REPORT.md)。

<!-- RWI_CROSS_HARNESS_AND_MACOS_FOLLOWUPS_2026_12 -->
## 跨项目实战审计与 macOS/MCP/Windows 体验与稳定性收口（2026-12-01）

- **只读实战审计**：核查 NemessixPaste（Mac 端与 Windows 端）及 NexusMemory 近期 T3 Code / Antigravity / Codex 会话与脚本，定位核心不连贯来源：（1）`tools/package_rwi_plugin.py` 仅产 Codex 插件包与 `RWI_MCP_BINARY_SHA256`，非 Codex 宿主未获得便携 `mcpServers` 配置，导致业务侧被迫手写 Python stdio 包装器或回退其他工具；（2）macOS 方向键经 `CGEventPost(HID)` 留下 `SecondaryFn (0x20800000)` 位导致后续 `computer.hotkey` 死锁；（3）RWI 自有合成输入刷新 CoreGraphics 计时器触发 1.2s `user_active` 自误判；（4）双击/多拍序列在第一拍成对释放后于第二拍触发 `input_anchor_changed` 误熔断整个桌面输入域（`input_domain_fenced`）；（5）Windows 端 TLS 证书续期回落到 Unix-only 私有读路径失败（`trust_native_private_acl_reader_required`）。
- **已合入提交（`fix/rwi-macos-followups`）**：
  1. F413 发送时序、键盘回执与语义身份诊断整理并拆分超行文件（`desktop.rs`/`native/input.rs`）；
  2. macOS 运行时修复：`recovery.rs` 因果追踪自有方向键 `SecondaryFn` 残留（绝不注入伪 `Fn` 释放事件，物理 `Fn`/四核心修饰键/鼠标键仍严格阻断）、`activity.rs` 按表与事件类型隔离 RWI 自有合成事件窗口（绝不屏蔽真实人工输入）、`input/dispatch.rs` + `rwi-agent/runtime/dispatch.rs` 证明成对释放的平衡多拍中断免误熔断、`activation.rs` 前台观察窗放宽至 1000ms；
  3. 融合 T3 Code computer-use 设计：新增 `computer.press_hotkey`（单次完成新鲜前台校验 + 短租约 + `computer.hotkey` + 释放）与只读 `computer.wait_for`（支持 `window`/`foreground`/`control` 有界轮询与取消），扩展 `tools/package_rwi_plugin.py --format mcp-json` 及 `integrations/README.md`；
  4. 整合经验证的 Windows 原生 ACL/HANDLE TLS 续期与 `rwi-agent-package` 打包修复。
- **验证边界**：本地全量 Rust/Clippy/架构棘轮/Python/Node 离线回归及远端双平台（macOS + Windows）CI 验证；未修改本机已部署二进制、宿主配置、凭据或 TCC 权限，如需上线新二进制仍需单独执行受控构建与部署。

<!-- F404_FINAL_CONTRACT6_STATE75 -->
## 最终有限验收与交付（2026-10-20）

当前contract6/state75：原51子项全部PASS（18组），没有缩分母。M06依用户直接批准交付显式接入组件，普通未接入AppKit获焦FAIL永久保留，不称通用后台修复。其余旧PASS按实际依赖复用，当前身份/目录、三场景各5性能样本、最终回归/回滚和HEAD CI均重新核对。App Goal原文未改；本地条件已满足，完成工具只有在最终四角色封存与完整审计成功后才调用。

最终Source514/2文档516个Git blob等于远程HEAD e7753b3f920c06a13dc37a88e39bf14bb3d7df85；SDK/fixture/文档3职责commit、6明确路径、一次正常push到公开PR1，同HEAD CI39295152133双OSsuccess。Root1528/11ignored/fixture189/Node68、fmt/Clippy/架构0，源0/1/0/1与fixture0/2/0/2及原hash恢复完整；没有回滚Root、部署/重启生产、改密钥/TCC或提交原图/秘密/二进制/本机设置。

当前加载MCP99825仍Source508/UI9、Agent54364仍签名Source513；Source514为显式应用侧SDK/fixture交付。15个新性能样本场景完整5.308s，快照200/240ms、回执197/221ms、Live17/21ms（中位/最大），不是CPU/纯FFI或ComputerUse优势。初次测试编排错误、旧引用正确拒绝、超时场景全部保留；新有界场景Safe0→5、Live停止清图、6原请求终态释放/禁重放、进程退出0且无PID、绑定退休、12保护项不变。

完整D1–D6及逐项版本/输入/预期/实际/证据层/时间/边界见：`outputs/validation/macos-contract6-final-2026-10-20/REPORT.zh-CN.md`、`CURRENT51.json`。下一只运行complete-audit.py封存并审计，不再派发旧Native输入、commit、push或CI；后面的旧“当前”均为历史。

<!-- F404_CONTRACT6_STATE74 -->
## F404：用户批准显式接入边界，原生 local monitor 实测通过（2026-10-20）

当前 contract6/state74：48 PASS、0 FAIL、3 UNVERIFIED，仍为原51子项。用户明确同意“交付显式接入路径并保留普通路径限制”；只有M06同PID子项的交付边界改变，App内Goal原文及附件未改。普通未接入AppKit的获焦负例继续保留，不称通用后台修复。

F404在自有虚拟屏窗口实测：local monitor后click1/1/1、拖拽新增1/16/1，完整兄弟窗前台边界元组及自有key通知保持；手工派发钩子0。显式stop依次true/false；移除后新单击恢复普通AppKit获焦5499→5498。五个原操作终态释放，自有进程正常退出0、两绑定退休，12项保护文件及Agent/MCP未变，无重放。

最终Root回归1528通过/11忽略/48 suites、fixture189、Node68，fmt/全targets全features Clippy/架构均0；初次Clippy101修复且原错保留。仍需最终四角色回滚、完整D1–D6收口及新HEAD/CI，旧c9abbb5f CI不能代替。接入指南、逐项矩阵和最终报告随交付补齐；历史记录如下，后面的旧“当前”不是新游标。

<!-- F402_F403_STATE73 -->
当前contract5/state73：原51项47 PASS／1 FAIL／3 UNVERIFIED不变。F402 actualAgent54364/96fcff43/24b5509e／inode140844597已加载，工具实际返回精确192/384上下文、无平移搜索及SystemWide正命中说明，原MCP99825/7e05f4d3／四权限和其他11保护文件不变，无新GUI输入。新增测试移入已有click capability测试模块，保留架构626超600的exit1及Node报告解析exit1，最终workspace1527／fixture187／Node68，fmt/Clippy/架构均0；源码独立副本0/1/0/1均0、原hash恢复及严格426重建。15明确源码路径分5责任commit、一次正常push，HEADc9abbb5f全513原始blob对应，CI39289319631 macOS/Windows均success；只增量交付，不冒充M18最终冻结。F403真实Rust编译／自身AppKit API签名回读0，local monitor安装／移除方法存在；原RTK空格路径exit1已留并用env修正，无monitor/窗口/输入，不当M06焦点修复。下一F404仅专用App接收组件第二种public-local-monitor hook源码事务，已有明确实验批准，不注入用户应用，不改51分母，普通M06仍FAIL。Goal active未完成。

<!-- F401_NATIVE_STATE72 -->
当前contract5/state72：原51项47 PASS／1 FAIL／3 UNVERIFIED；本轮新Agent实际加载身份由UV变PASS，原M06 FAIL与M18最终交付3UV保留。Source513受控Agent-only部署实际53910→43394，同DR、原四权限true，MCP99825/7e05f4d3及其余11保护文件未变，不重启Codex。虚拟屏自有普通AppKit稀疏AX窗口（3可操作装饰按钮、原Native children4，无SDK）旧纹理点拒绝canvas_unproven、旧空白点拒绝stale_reference，计数0；新版两条独立新请求分别收down/up/click1/1/1与总2/2/2，300/289ms仅此样本，实际图像96纯色、192纹理上下文逐RGB相同且整图变化；AXClose/退出0/绑定全退休。不是微信成功或通用性能优越证明。原角色脚本预检1、嵌入基线遗漏1及工具分析错误保留，修正后Native源码0/4/0/4、fixture0/2/0/2均0，原hash/新absence恢复及严格426重建已验。发现Describe能力文案仍旧，下一F402仅修正该元数据并测试；不重放GUI。Goal实际active，未完成。

<!-- F401_STATE71 -->
当前contract5/state71：原51项46 PASS、1 FAIL、4 UNVERIFIED不变，新Agent身份仍UV。唯一Root增加SystemWide独立正命中，精确PID/对象/窗口号/点几何/显示器必须全部成立，false/缺失拒绝，旧空子窗口正路不额外查询，不改全局超时；4测试通过。自有稀疏AX窗口显式模式默认关闭，普通鼠标回调不改计数，2配置测试通过。Source513全workspace1526/fixture187/Node68，fmt/Clippy/架构全部0，旧F400 Core13按不变依赖保留。尚未部署或实机，不宣称微信或原M06修复；正沿原证书签名Agent-only，不动MCP/Host/配对。下一验证原构建及四角色封存，再仅虚拟屏自有窗口做新身份/新请求验收，不重放旧点击、无剪贴板/社交/游戏操作。Goal active未完成。

<!-- F400_STATE70 -->
当前contract5/state70：原51项46 PASS、1 FAIL、4 UNVERIFIED；只把新生产Core候选的Agent实际加载身份重开，旧PASS存历史，不清空其他证据。F399四负例与0/4/0/4及严格419已完成。F400唯一Root PixelAnchor.context 固定192/384纹理上下文逐规范化像素严格匹配，纯空白/局部改变/身份几何模态和未opt-in仍拒绝，PNG各阶段解码1次。13新测试、workspace1522/fixture185/Node68及fmt/Clippy/架构0，前两次101测试夹具错误保留；uncertain/replayforbidden仍真实保留。原微信两拒绝层分开，Native application_hitfalse/children3仍未修好；无GUI/剪贴板/旧输入重放/部署，不称微信可用。Goal工具本轮实际active，旧授权阻塞已关闭，审计从0。本轮真实源码/回归进展，下一F401自动执行有界SystemWide精确命中Native源码事务，不关闭保护、不改全局超时；原M06 FAIL及最终交付未完成。

<!-- F399_STATE69 -->
当前contract5/state69：原51项仍47 PASS、1 FAIL、3 UNVERIFIED。F399唯一Root提取route_matches及4项来源/窗口负例，来源仍不认证；最终workspace1509/fixture185/Node68及fmt/Clippy/架构全部0。无GUI/部署/重放，F398实机记录仅按当时版本保留。上一目标轮次属源码/实机证据进展，本轮继续新源码负例和回滚，不沿用旧授权3轮阻塞。已只读核对NemessixPaste实际用户反馈的空白坐标stale_reference，保存原回执，未修复/未部署、不操作当前微信；下一F400执行真正Rust基线并修复有界局部上下文，不用无条件绕过。Goal未完成。

<!-- F398_STATE68 -->
当前contract5/state68：原51项仍47 PASS、1 FAIL、3 UNVERIFIED。用户已直接批准仅专用App接收组件实验；旧授权阻塞关闭、审计从0重新开始，Goal工具仍返回旧blocked且无assistant resume接口，不篡改为active。唯一Root实现 receiver_component::Registration::dispatch 与默认关闭的 RWI_EXPERIMENTAL_RECEIVER_SOURCE_PID；不注入现有App、不关闭系统安全、不变更Agent/MCP。首版134/CGEventRef ABI及Clippy101均保留并修复，最终V3真实typed点击down/up/click1/1/1、拖拽1/16/1与蓝线，同PID兄弟5255完整前台元组采样一致且无自身获焦通知，真实AXClose/退出0/绑定退休。来源PID/birth仅filter、source_authenticated=false；自有组件正例单列，不替换普通M06 FAIL。最终workspace1505/fixture185/Node68及fmt/Clippy/架构均0；同四角色实际回滚/重应用见F398封存帧。下一F399只新源码负例事务，不重放旧GUI，不再等待已授予的许可；完整目标未完成。

<!-- F397_STATE67 -->
当前contract5/state67：47 PASS、1 FAIL、3 UNVERIFIED不变。原FOLLOWUP_3真实授权门禁仍exit78，与INITIAL/FOLLOWUP_2连续3轮同一条件；旧普通同PID点击仍无已验证保焦点修复，新的进程内接收组件实验没有直接批准。不是缺重启许可、OS/TCC/FS错误或活进程等待；不发新输入、不重启、不加载新组件，不用更窄成功掩盖FAIL。本轮及上轮均无产品进展，不把状态/回滚记录算修复。剩3项M18最终交付依赖M06，无独立可完成的剩余功能动作；阻塞审计已达3轮，将请求update_goal(blocked)，实际应用状态以Goal工具返回为准，本文件不冒称已应用。原目标、51项、既有证据/源码/证书配对保护保持，未complete/paused。若用户后来resume，NEXT仅新的RESUME_1授权预检并从第一轮重新审计，绝不沿用已关闭3轮直接再blocked，也不重跑旧输入或CI。

<!-- F396_STATE66 -->
当前contract5/state66：47 PASS、1 FAIL、3 UNVERIFIED不变。原FOLLOWUP_2授权门禁实际exit78/M06_RECEIVER_COMPONENT_AUTHORIZATION_MISSING；无新直接答复、无组件/GUI输入/部署/重启，不把请求受理当批准。本轮无功能进展，不把文档/状态/回滚记录算产品进展，不称verified wait；上轮实际完成F391原生验证属于进展。同一实现缺口及新接收组件实验授权条件已连续核对2轮，未达3轮，Goal保留active；剩3项M18最终交付依赖M06，增量push/CI不能冒充收口。下一仅原门禁FOLLOWUP_3；若同阻塞第三轮仍在且无可执行的对齐动作，按规则blocked，而非无限保持active复述状态。原目标、51子项、失败、源码和证书/配对保护项全部保留，不自动扩张到新接收端方式。

<!-- F391_F394_STATE65 -->
当前contract5/state65：47 PASS、1 FAIL、3 UNVERIFIED（原51子项不变）。原绑定F391实际编译/自身读取/反汇编均0：公开canBecomeKeyWindow读取128字节、函数124字节，末尾相邻4字节排除；receiver/parent派发尾stub未解码，不宣称全平台不可能。两假设回合关闭为无已建立可部署修复，不继续无界读方法；M06原Touch/普通/factory-source负例保留，不用Command/抢后恢复/fixture策略改写充PASS。已单独询问仅自有专用App的显式进程内接收组件实验；请求受理不是批准，不扩张既有相关服务重启授权，不向现有应用/游戏/Chrome注入、不关闭安全保护、不覆盖旧FAIL。F394真实门禁exit78/M06_RECEIVER_COMPONENT_AUTHORIZATION_MISSING，未执行实验、输入、部署或重启；这是缺少新实验直接决策，不是OS/TCC/FS错误。首次记录该阻塞，Goal仍active，未提前blocked/complete。下一只做原门禁FOLLOWUP_2并复核直接用户答复；无答复则同一条件计第二轮，不伪造verified wait，不重跑CI/Native输入。上轮有实质CI/原生证据进展；Source508/Node/12保护项与47项PASS按未变依赖复用，最终M18仍待M06，完整目标未完成。

<!-- F385_F390_STATE64 -->
当前contract5/state64：47 PASS、1 FAIL、3 UNVERIFIED（原51子项、剩4）。已推送Source508/Node对应HEAD594aa956的原CI39252479526：macOS、Windows均success，未rerun；只属增量CI，不冒认最终M18。F388自身AppKit实测event:wouldActivateWindow:为void/首指令ret，不是可操纵的布尔predicate；F389对真实F252栈定位receiver key设置+600/通知+624；F390可见/可key资格读取receiver本地flags并tail-call公开canBecomeKeyWindow。均编译/自身读取/反汇编exit0，无GUI输入、外进程读取、接收端改写、部署或重启；相邻方法不归给目标函数。Touch/F367普通factory-source负例保留，M06仍FAIL，不靠Command/抢后恢复/静态分析充PASS。下一F391仅第二假设最后128字节公开资格读取，随后关闭本轮两假设，不无界递归；只有观察到新外部控制条件才构建新候选。F383真实默认Live已PASS，清除旧Hostinline当前blocker但保留历史。Source5081492/fixture185/Node68及源码0/8/0/8、Node63/68/63/68既有回归/回滚按未变依赖复用，不宣称本轮重跑全量；证书、配对、12保护文件、已加载版本不变。Goal active、未完成。

<!-- F382_F384_STATE63 -->
当前contract5/state63：47 PASS、1 FAIL、3 UNVERIFIED，原51子项不变、剩4。F380原Host67125→95706实际完成不重放；F382真实MCP99825/7aeb75e3/7e05f4d3、52工具、UI9资源30567bytes/a60b628c逐字节匹配Root，Agent53910和四权限不变。F383同一个真实默认组件、省略presentation/display：第二次连续单cell受控切出/返回，DOM清图接收上界343ms、Native停采无pending校准上界911ms，capture267连续稳定至少3064ms；返回1483ms内同源1320×1104解码，cursor8/269，内容320×344CSS；不是Native计数代Host，非安全/硬件attest，无父Host DOM、NativeCodex UI访问、模型app-only调用或伪造可见性。首个分cell试验返回actor归因不确定保留，不作受控返回成绩。Live原180s先到期，cleanupStop只回读原duration_expired/worker_done，不能冒充新Stop/X；自有fixture真实AXClose、closed/exit0/PID缺席、绑定退休及原操作terminal/resourcesreleased。Live当前5样本外层13/13ms、执行器1329/3190us、完整JSON11686/11686bytes、calls5；非CPU/纯FFI/p95/ComputerUse优势。F384按职责3个明确路径commit，未提交凭据/设置/二进制/原图/无关旧dirty；Source508+Node与GitHEAD594aa956逐字节相同，正常push现有PR1，真实CI39252479526运行中，未rerun。下一观察原CI，随后继续M06核心焦点缺陷；最终M18三项仍UV，不用增量交付/旧CI冒充最终完成。Source5081492/fixture185/Node68和独立回滚完整保留。

<!-- F377_F379_STATE62 -->
当前contract5/state62：44 PASS、1 FAIL、6 UNVERIFIED（原51子项）。F377唯一Source508/UI9 MCP release构建和严格签名0；F379只原子替换MCP为7e05f4d3/inode140679107，其他11受保护文件、Agent53910/a6d、四权限、证书/配对/设置不变。Root70776仍是旧bef12757/inode140653998；磁盘安装不等于实际加载或Host验收。Source5081492/fixture185/Node68、source0/8/0/8与Node63/68/63/68完整复用，无新GUI输入或伪造app-only事件。下一F380只启动一次当前Host67125受控刷新或观察原supervisor，之后实际UI9资源/身份和真实默认组件DOM清图/恢复；不再重启Agent。M06同PID焦点FAIL、M15真实生命周期、最终交付仍未完成，Goal active。

<!-- F374_F376_STATE61 -->
当前contract5/state61：44 PASS、1 FAIL、6 UNVERIFIED（原51子项；新UI候选只重开受影响M01身份/目录，不清零其他证据）。F372原Host61344→67125实际完成，无重放；F374真实加载MCP70776/9ffacf79/bef12757/inode140653998，Agent53910与四权限不变。F375全新自有虚拟屏目标74594/4587原本前台，唯一新请求compact明确保留appkit_factory、goal_verifiedfalse/system_acceptednull/replayforbidden，独立down/up/click1/1/1，随后真实AXClose、closed/exit0/PID缺席、binding退休；不是F367保焦点重试。F376补M15缺失测量通道：UIv9只报告自身DOM隐藏/src/解码尺寸/容器尺寸/同源cursor，经原app-only工具与exactpage序号保存，最多8条，不读取Host DOM、不赋予Native权限、观测记录/读取不额外续TTL、heartbeat仍500ms且无新RPC。默认旧client状态逐字节不变。Source508完整1492/11ignored/48suites、fixture185、Node68、新Rust8/Node5；fmt/全target全features Clippy/架构0，独立副本source0/8/0/8、Node63/68/63/68、实际嵌入组件VM同输入null/own-cleared-DOM/null/own-cleared-DOM全0，Source506原hash及absences恢复、strict416重建、Root回滚拒绝。此为离线组件/注册表证据，不冒充实际Host切任务验收。F376尚未构建部署，下一F377只构建MCP；M06焦点FAIL、M15默认inline生命周期、最终PR交付继续未完成。

<!-- F369_F371_STATE60 -->
当前contract5/state60：45 PASS、1 FAIL、5 UNVERIFIED（原51子项不变）。F369仅MCP release67.80s/严格签名0；F371只原子替换MCP为bef12757/inode140653998，其他11受保护文件不变，Agent53910/a6d与四权限true。当前RootMCP41862仍映射6e6b257c/inode140342453，磁盘不等于加载。F368源码1484/fixture185/Node63和0/2/0/2完整保留；M06同PID实际负例不抹掉、不重放。清理当前身份字段的旧别名：旧对象完整存证，当前aliases统一Host61344、MCP41862、Agent53910，避免派发旧动作。下一F372复用原成功受控Host控制器，只启动或观察一个原supervisor；重启后验实际加载和输出，不额外重启Agent、不改证书/配对/权限。M15默认inline生命周期、M06焦点和最终交付仍未完成，Goal active。

<!-- F366_F368_STATE59 -->
当前contract5/state59：45 PASS、1 FAIL、5 UNVERIFIED（原51子项、剩6）。F364原Host90472→61344实际核对，无重启重放；F366实际MCP41862/52091b6f映射6e6b257c/inode140342453、52模型工具click已含event_source，Agent53910/a6与四权限true。F367唯一typed普通factory-source画布点击实际到45808/4463，down/up1/1、event6、flags0、clickcounter1，但全前台窗口4464→4463且epoch变，own-key-notification4，M06仍FAIL；无Command/Touch/恢复或输入重放。前后真实PNG已保存；120s自有计时正常关闭exit0，后续cleanup snapshot来晚按process_identity_unknown派发前拒绝，没有发AXClose；进程缺席、两binding退休、原操作terminal/resourcesreleased。实测简短回执漏requested_event_source，完整原metadata仍含appkit_factory；F368唯一Root2路径修复保留显式source/subtype或null，不发明默认、不改goal_verifiedfalse、不改原metadata。最终1484/11ignored/48suites、fixture185、Node63、focused2，fmt/Clippy/架构0，源码0/2/0/2，实际生产函数组件同输入missing/preserved/missing/preserved全0，原hash恢复及strict414。仅新输出候选MCP身份待刷新；输入schema/52目录、Agent和v8UI代码未变，旧证据按依赖保留。下一F369只构建MCP，不再重启Agent或重发F367；输出补丁未部署，M15默认inline HostDOM和最终PR交付仍未完成。Goal未完成。

<!-- F363_ACTUAL_DEPLOY_STATE58 -->
当前contract5/state58：44 PASS、1 FAIL、6 UNVERIFIED（51子项、剩7）。F363在同一dispatcher先取实际加载RWI新鲜状态，再受控Agent54901→53910/instancea6d117bf；新Agent inode140342451/hash0111932a已实际映射，RWI工具回读四权限仍true、healthy且无fence，无需重新授权。仅替换签名Agent及MCP两文件，原DR/配对/其余10保护配置证书不变；新MCP磁盘6e6b257c/inode140342453，但Root实际90466/9aab3ca6仍映射旧inode140240416，52目录的click schema无event_source，不以磁盘安装冒充加载。新Agent身份一项恢复PASS，MCP身份/目录仍待验；M06同PID保焦点仍FAIL，默认inlineHostDOM仍UNVERIFIED。源码Source506+Node未改，复用1482/fixture185/Node63/focused9、源码0/9/0/9与原hash/absence恢复、strict414。下一F364沿已成功控制器精确刷新当前Host90472，若原supervisor已启动只观察原事件；不再次重启Agent或更换密钥，不发用户窗口输入，不要求人工配合。Host换PID仍不代表MCP新schema或M06效果，后续须实际RWI与自有窗口验收。Goal未完成。

<!-- F360_FACTORY_SOURCE_CANDIDATE_STATE57 -->
当前contract5/state57：43 PASS、1 FAIL、7 UNVERIFIED（51子项；剩8）。F358自身record转发函数436字节读取0后停止追符号；F360唯一Root实现ClickDeliveryOptions.event_source：默认invocation_private字节与原语义不变，显式appkit_factory仅普通公开鼠标、精确独立capability，仍验证原Private模板、目标/lease/去重/flags0/纳秒/配对，不加Touch、修饰键、激活、恢复或fallback，receipt不证明效果。7既有路径+1新测试模块，Source506；新增9项离线正负例。架构最初665行超过600门禁exit1保留，只把新测试拆分到专用模块，未放宽上限；最终全量1482/11ignored/48suites、fixture185、Node63、focused9，fmt/Clippy所有targets/features/架构全部0。固定输入实际Core解析：BASELINE拒绝invalid_input_value；MODIFIED拒绝缺失cap而允许已声明cap的memory-only准备；ROLLBACK恢复拒绝；重应用恢复准备，均exit0且无post。独立副本Source505+新增文件absence原hash恢复，0/9/0/9与完整414严格重建；生产Root从未回滚。F361已构建并沿原证书签名，designated requirement与原安装精确一致、12保护项未变；新候选未部署或实机，仅3项新Agent/MCP身份目录依赖转UNVERIFIED，旧PASS保留；M06同PID仍FAIL，默认inline Host DOM仍UNVERIFIED，旧7f843899对应CI不是新候选CI。v8 UI源码未变，先前167/691/151ms和默认Native954/1022ms证据按依赖复用。下一F363先在同一dispatcher读取实际RWI新鲜状态，受控重启Agent并原子部署两项签名候选，再刷新Host并以真实自有窗口验收一次普通source候选；受控重启授权仍有效，不再要求人工切窗。Goal未完成。

## F354–F357：区分事件序列化与实际源记录，保留未修复项（2026-10-18）

<!-- F354_F357_SOURCE_RECORD_BOUNDARY -->
当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state56，仍为46 PASS、1 FAIL、4 UNVERIFIED（51子项，不改门槛）。本轮没有改生产输入代码或重启服务：F354自身_postDelayed首函数80字节是内部分发，未调用；F355对自身公开NSEvent down/up各做一次源替换，SourceStateID由0到503615949，原件不变，两相序列化均260字节且零差异。随后F356自身映像确认当前macOS公开CGEventPostToPid与SLEventPostToPid同址，首函数88字节经272字节PSN函数转发record；3次最初严格别名/句柄守卫exit101均保留，改用实际SkyLight句柄、精确符号/同址验证后读取/反汇编0。F357公开CGEventSetSource的实际SLEventSetSource首函数104字节，正常路径明确改写record+0x48..0x6f共40字节：因此不能把F355的序列化相同解释为整个事件或派发源不变，也没有证据支持直接去掉Private隔离。全部仅自身内存，无新窗口、目标输入、私有函数调用或外进程读取；M06同PID保焦点仍FAIL，不冒称修复。下一F358只限一个已定位record转发函数1024字节，随后据实决定是否构建显式factory-source候选，不进行无界递归查符号。既有v8实机167/691/151ms、默认Native954/1022ms、Source505+Node、部署12项、7f843899及对应CI成绩沿用；默认inline Host DOM与最终总交付仍未完成。受控重启授权继续有效。

<!-- RWI_F345_F353_V8_HOST_CONTROLS_ACCEPTED -->
## F345–F353：v8真实Host控件严格验收通过，源码批次已推送且对应CI成功（2026-10-18）

- 当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state55：46 PASS、1 FAIL、4 UNVERIFIED，剩余5。F344原重启已核对56648→90472，不重放；F345当前MCP90466/9aab3ca6加载2fd4160f/inode140240416、52工具/v8，Agent54901/证书/配对/四权限保持。F346实际普通show_live显式full：PNG1320×1104、内容320×344CSS；隐藏167ms清图并Native停采/41稳定2130ms，隐藏中唯一Safe AXPress独立计数1，恢复691ms同源Host图Safe0→1。首Live硬到期前未执行X，不冒充关闭；F347新活动live10唯一UIX151ms实际stopped/worker_done/清图禁用，API独立requested确认，无APIstop替代，严格门槛未改。F350已验证v7/v8两组行为5路径分2commit一次正常push，HEAD7f843899原始Source505+Node一致，CI39136239958 macOS/Windows都success；总目标最终交付冻结待M06/Hostinline缺口完成，不冒认完整交付。F352当前v8默认Native切走954ms/3计数稳定2508ms/返回1022ms同源新帧；inline未提供mcpapps DOM，Host清图/恢复仍UNVERIFIED，不绕过拒绝。F349自身公开sendEvent硬传delayed=false，F353自身NSEvent元数据无输入/私有调用，M06仍FAIL；下一F354有界自身_postDelayed512读取，区分内部派发与可序列化标志，不猜ABI或发新输入。唯一Root源及Node不变，复用最终1473/fixture185/Node63/focused6、fmt/Clippy/架构0和源码BMR0/6/0/6、Node58/63/58/63、原hash恢复/strict413；三个自有进程退出0、Live停止且detach，最新仅原desktop、无fence。Goal未完成。
- 原始时序截图、首场到期未执行X、第二场活动X、同源Safe0→1、Git/CI及未完成边界：`outputs/validation/f345-f353-v8-host-controls-and-delivery-2026-10-18/REPORT.zh-CN.md`。只恢复受影响3项PASS并新增控件严格PASS，不整表重跑；旧失败和旧v7结果保留。

<!-- RWI_F338_F343_NATIVE_LIVE_FEEDBACK -->
## F338–F343：Live原生状态反馈实现、回归、回滚并安装（2026-10-18）

- 当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state54：42 PASS、1 FAIL、8 UNVERIFIED（仅3项新MCP/UI依赖刷新，旧PASS保留）。F338自身已知连接查找读取/编译/反汇编0，无private/foreign/GUI，M06仍FAIL；原项目文档的借焦点再恢复/Command语义不冒充全过程同PID保焦点。F340唯一Root5既有路径实现：隐藏接收后同一view绑定的原生只读状态回读，最多8次/500ms、可见心跳无额外RPC；组件区分ACK/实际停采/工作线程结束，DOM小元数据及换视图/恢复/错误清除；v8兼容旧读。queued-resume负例exit1发现旧状态残留，修复回复时失效后最终全套重跑1473/fixture185/Node63/Rust6、fmt/Clippy/架构0。源码BMR0/6/0/6、Node58/63/58/63、固定输入VM行为均exit0且基线=回滚，原505+Node hash恢复/strict413重建；封存补充文件缺失只续尾部记录，未重放验证或输入。F342release/签名0，F343仅安装MCP2fd4160f/inode140240416，其余11/Agent54901/四权限不变；实际当前57898/7a58f6c1仍旧v7/992a752c。下一F344精确Host56648受控刷新或只观察原supervisor，再实际loaded52/新映像/v8自有窗口Host控件与严格时限。不重启Agent、不要求人工切窗；v8未实机通过，旧CI不代表新候选，M06/M15/最终PRCI未完成。
- 详见 `outputs/validation/f338-f340-native-live-feedback-2026-10-18/REPORT.zh-CN.md`。没有新的GUI截图/键鼠；v8实机效果待验，不以旧图、Node或磁盘安装替代。

<!-- RWI_F332_F337_LOADED_LIVE_DEFAULT_NAVIGATION -->
## F332–F337：新 MCP 已实际加载，默认任务导航停采通过 Native 实测（2026-10-18）

- 当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state53：45 PASS、1 FAIL、5 UNVERIFIED，剩余6。F330原受控刷新已观察成功，不重放；F332当前MCP57898/7a58f6c1加载992a752c/inode140204180、52模型工具/v7，Agent54901/证书/配对/四权限不变。F333普通show_live显式fullscreen实际PNG1320×1104、内容320×344CSS，隐藏56ms清图/恢复773ms可见/UIX清图并Native stopped+worker_done，但隐藏首Native样7649ms、X5803ms偏晚，严格2s/5s仍UNVERIFIED。F334默认省略模式实际导航Native切走1332ms停采、46计数稳定2198ms、返回1455ms同源新帧；旧默认Native反例已获新构建正例，inline Host DOM未暴露，清图/恢复像素仍待验，旧FAIL保留。F336自身CGSConnectionByID有界指令读取/编译/反汇编0，观察已知连接/TLS路径，无private/foreign/GUI；M06仍FAIL。Source505d3未变，复用Root全1467/fixture185/Node58、fmt/Clippy/架构0及源码BMR0/3/0/3、Node55/58/55/58与原hash恢复。下一F338只读已知连接表新假设，不重启或重放旧输入；M15严格证据、M06实现、最终PRCI仍未完。
- 原始时序截图、采样偏晚、清理和证据分层见 `outputs/validation/f332-f336-loaded-live-navigation-2026-10-18/REPORT.zh-CN.md`；只恢复受影响3项PASS，导航由旧FAIL经新Native正例转UNVERIFIED，Host像素缺口不冒认通过。

<!-- RWI_F326_F331_DEFAULT_NO_PIP_IMPLEMENTED -->
## F326–F331：默认会话PiP策略已实现、回归、回滚和安装，待Host加载（2026-10-18）

- contract5/state52：42 PASS、2 FAIL、7 UNVERIFIED（只刷新3项新MCP/UI依赖，旧PASS保留）。F326根5路径实现默认会话不声明/请求PiP、真实PiP清图发布隐藏，URIv7兼容旧读，独立原生/输入不变。实际全量1467/fixture185/Node58/focused3、fmt/Clippy/架构全0；原workspace101旧PiP黄金断言修正后完整重跑保留原错误。源码0/3/0/3、Node55/58/55/58退出全0，原Source505 hash恢复/strict413重建；同不可变输入VM行为pip/true→inline/false→pip/true→inline/false全0，非Host证据。F328release/签名0，F329仅原子安装MCP992a752c/inode140204180，其余11/Agent54901/证书/配对不变，实际四权限true。当前5684/39b65db6仍旧cf2e6156，不冒称已加载。下一F330已授权精确Host94907刷新（或观察原supervisor，绝不重放），后实际52工具/新映像/v7/自有窗口Host验收；不重启Agent。旧22c479c CI成功不代表当前新5路径；M06/Host控制生命周期/最终PRCI仍待完成。
- outputs/validation/f326-f331-default-policy-implemented-2026-10-18/REPORT.zh-CN.md 包含11项忽略说明、同输入字面行为及安装/实际加载区分；没有新v7 Host截图，不以旧图/Node代替。

<!-- RWI_F322_F327_NAV_CI_DEFAULT_POLICY -->
## F322–F327：全屏入口导航Native正例与CI成功，默认PiP策略修正候选待应用（2026-10-18）

- contract5/state51：45 PASS、2 FAIL、4 UNVERIFIED。远程22c479c对应CI39114229357 macOS/Windows均success。F322自身函数dlsym guard101保留，F323经已验证自身BL解析内部CGSGetConnectionPortById，编译/自读/otool0、private/foreign/GUI均0；连接对象查找不当作外部权限或M06修复。F324活动组件仍观察超时，无确认点击/重放，源95帧不冒充Host像素。F325静态fullscreen-only真实Host导航：切走598ms Native停采/7样本20稳定/后段1114ms，返回282ms同源新帧；Host清图/PNG仍缺，旧默认PiP失败保留。F326已冻结5路径no-new候选，修默认show_live不声明/请求独立PiP、实际PiP清图发布隐藏；独立原生持久预览不变，v7兼容旧读URI。实际baseline Rust0/Node55及dry-run0，--lib101纠正为--bin0，新增Rust3/Node58仅预期；Root未应用。下一真实Root patch+focused，再全回归/同四回滚/部署/default Host验收。Source505未变，复用1464/185/55/5、fmt/Clippy/架构0、源码0/5/0/5和UI55/48/55；总目标未完。
- 详见 outputs/validation/f322-f327-navigation-ci-policy-2026-10-18/REPORT.zh-CN.md。F324/F325自有进程正常退出0/PID消失/Live stopped+worker_done+detach；没有新增Host截图，不以重绘或旧图替代。

<!-- RWI_F319_F321_SOURCE_DELIVERY_ORDERING -->
## F319–F321：已验证源码分责提交推送，后台排序约束继续定位（2026-10-18）

- contract5/state50：45 PASS、2 FAIL、4 UNVERIFIED。F319已按测试接收器/原生实现/MCP输出/Live行为/测试提取完成5提交，正常push至现有PR1，远程HEAD22c479c独立读回且Source505+Node逐字节匹配；当前CI39114229357仍运行，不冒称最终交付。结构补丁格式失配1和两项续跑守卫错误保留，修正后沿同index继续、不重做既有提交；根源码未改。Live离线25通过，Host清单可读但DOM30秒超时，无新增GUI输入/重启。F320自有SkyLight导出1024字节只读/编译/otool全0，首函数460字节与邻近函数区分；连接参数/消息/布尔返回为静态观察，private调用/foreign读/GUI均0，M06未修复。下一F322自身连接查找函数有界验证，不猜ABI或伪造fixture正例。复用精确1464/185/55/5、fmt/Clippy/架构0及源码0/5/0/5、UI55/48/55。保焦点/Host生命周期/最终文档PRCI未完成。
- 见 outputs/validation/f319-f321-source-delivery-and-ordering-2026-10-18/REPORT.zh-CN.md；未推送本机设置、凭据、二进制、原始截图或未完成文档，未merge/tag/release。

<!-- RWI_F313_F318_ACTUAL_HOST_RENDER -->
## F313–F318：实际新版52工具与Host图像已验，控制生命周期仍待补齐（2026-10-18）

- contract5/state49：45 PASS、2 FAIL、4 UNVERIFIED，剩余6。F312受控Host重启已实际成功，F313当前MCP5684/39b65db6映射安装cf2e6156/inode140158803，52模型工具；Agent54901及证书/配对/四权限保持。F315真实Host源PNG解码1024×856、内容320×344、眼睛/X可见；截图API实际JPEG，正确.jpg原字节另存。F316隐藏50ms内DOM清图，Native30/30/30稳定；首样5138ms晚于2秒，时限不算PASS。恢复/X和F317观察超时、不重发不确定点击；任务导航旧FAIL保留。自有4进程生命周期退出0、PID消失、Live stopped/worker_done/detach。Source505未变，复用F307最终1464/185/55/5、fmt/Clippy/架构0、源码0/5/0/5与UI55/48/55。下一先隔离Host隐藏观察通道，不盲目新场景或重启；M06/Host控制生命周期/PRCI仍待完成。
- 真实时序画面与错误：outputs/validation/f313-f318-actual-host-live-2026-10-18/REPORT.zh-CN.md。没有把工具截图超时算成功，也没有因此终止生产服务。

<!-- RWI_F307_F311_EXPANDED_LIVE_IMPLEMENTED -->
## F307–F311：Live显式全屏入口已实现/回归/回滚/安装，实际Host待刷新（2026-10-18）

- contract5/state48：42 PASS、2 FAIL、7 UNVERIFIED，剩余9（仅两项新MCP依赖暂待刷新，旧PASS保留）。F307已实现6路径/new1：show_live.presentation与静态show_live_expanded/full-only v6资源，默认小组件尺寸/行为保留；schema/owned capability/Host-offered一次请求，无可见性或Native输入授权。新静态入口不依赖结果模板覆盖支持。全量1464/fixture185/Node55/focused5，fmt/Clippy全targets/features/架构0；原URI断言101与lint101修正但保留，未放宽标准；测试拆分有独立review补丁。源码B/M/R/reapply0/5/0/5全0、原Source504 hash/new1缺失恢复、413严格重建；组件55/48/55全0。F309 release和签名校验0，F310仅原子安装MCP cf2e6156/inode140158803，其余11/Agent/证书/配对/权限不变。实际当前MCP48438仍映射旧139856211/51工具；不能以安装当加载或Host画面通过。F312对当前46355/CLI46459已确认链进行已授权受控刷新，open-n修正原F299实测-609，不重启Agent；下一只观察原supervisor终态后实际52工具/映像及自有App验收，不重放终止。M06/实际Host Live/PRCI仍未完成。
- 该轮没有新的GUI截图或键鼠，不把Node/独立stdio当Host；实际可见性、眼睛/X、任务切换仍须下一实机验证。

<!-- RWI_F304_F308_ORDERING_HOST_PRESENTATION -->
## F304–F308：make-key路径与自身SkyLight导入已核清，显式Host展开候选待执行（2026-10-18）

- contract5/state47：44 PASS、2 FAIL、5 UNVERIFIED，剩余7。F304/F306实际Rust构建/自身只读/otool均0；已定位旧普通点击栈2828紧随changeKeyAndMain2824，mouseDown4028在后；自身认证import实际解析SLSBlockWindowOrdering，但不冒认稳定ABI或外部调用权限，private调用/foreign读/GUI/input均0，M06仍FAIL。支持的MCPApps浏览器当前展开tabs=[]，无Native Host绕过、无新Host渲染通过。F307已冻结3路径/no-new候选：show_live.presentation显式fullscreen、挂载前独立full-only资源/一致初始化及结果URI、owned capability的一次已提供模式请求，默认compact/PiP不改；若Host忽略结果URI或不挂载仍需保留失败。Rust4/Node新增7(total55)只是待验预期，尚未应用/编译/部署。下一真实baseline0/strict patch/focused/Node后，再全回归/同412回滚/MCP-only部署/当前Host验收。Source504与精确1459/185/16、fmt/Clippy/架构0及源码B/M/R/reapply0/16/0/16明确复用，未伪称本轮重跑，旧Native失败和实际Host缺口不清零。
- 详见outputs/validation/f304-f308-ordering-and-live-presentation-2026-10-18/REPORT.zh-CN.md。新模式不是可见性或任务绑定授权；不通过修改合作fixture/Command/touch/zero-count/restore伪造M06修复，也不以独立网页代替实际Host。

<!-- RWI_F301_F305_LOADED_BACKGROUND_IME -->
## F301–F305：实际新MCP及后台IME有限实机验收通过（2026-10-18）

- contract5/state46：44 PASS、2 FAIL、5 UNVERIFIED，剩余7。F301真实Host46355/CLI46459/MCP48438已加载签名e7b2e47c/inode139856211、51模型工具及preparation；Agent54901/1f982784/ed3fc76c实际映像匹配，四权限有效。F299自动open -609/exit1保留，当前Host启动来源不推断，不重放重启；外部Codex配置漂移保留、未覆盖。F302后台真实marked[0,1]，控制器误读外层trace已按原始事件纠正；F303独立新场景n→space→n→Escape实际呢/保留呢、2marked/4键/Anchor0键、前台完整tuple5样本相同、9.14s，正常close/exit0/0/PID消失/detach/original terminal released。有限当前AppKit/Doubao experimental路线PASS，不推广所有应用/私有ABI。原失败保留。Source504未变，复用精确最终1459/185/16、fmt/Clippy/架构0及源码B/M/R/reapply0/16/0/16，不伪报重跑。下一F304有界自身AppKit新1024tail控制流读取；M06/Host Live/PRCI缺口未关闭。
- 实际截图按时序见 outputs/validation/f301-f303-loaded-background-ime-2026-10-18/REPORT.zh-CN.md。两项controller读取/断言错误及原输入收据保留，未重发键盘或隐式换路。

<!-- RWI_F298_F300_KEY_RECORD_DEPLOYED -->
## F298–F300：受控部署已完成，等待实际 Host 刷新（2026-10-17）

- contract5/state45：40 PASS、3 FAIL、8 UNVERIFIED，剩余11。F298新版已受控部署：Agent57773→54901，实际映射安装inode139856209；Agent/MCP签名及原designated requirement校验0，仅两二进制受保护hash变化，其余10项/配对配置保持。旧root MCP49587已正常停止；当前实际Host调用返回Transport closed，不能把磁盘安装当新MCP加载。下一F299复用成功supervisor对已核对Codex Host48148进行一次已授权重启，后用实际会话targets/目录/加载映像验收。Source504最终workspace1459/fixture185/focused16、fmt/Clippy/架构0与源码B/M/R/reapply0/16/0/16保持，Node48因UI不变复用。后台IME/同PID保焦点/Host Live/PR缺口未宣告通过，不重放旧输入。
- 原始部署与传输错误：work/f298-key-record-controlled-deploy-2026-10-17/deployment/RESULT.json、ACTUAL_HOST_AFTER_DEPLOY.json。无私钥导出、配置迁移或权限重置，不等待用户重复授权。

<!-- RWI_F293_F296_KEY_RECORD_IMPLEMENTED -->
## F293–F296：显式接收端准备实现及签名候选已通过，待受控部署（2026-10-17）

- contract5/state44：40 PASS、3 FAIL、8 UNVERIFIED，剩余11。F293 Source504已实现12路径/new3：computer.press_key.preparation 可选 target_key_window_record248_experimental，原租约/去重/精确窗口owner守卫；默认旧键字节不变，不做全局前台切换或恢复。最终workspace1459、fixture185、focused16，fmt/Clippy/架构0；源码B/M/R/reapply0/16/0/16全0，原Source501 hash与new3缺失恢复、412严格重建；UI未改Node48复用，初始真实失败保留。F296候选已用原证书签名且DR一致，尚未部署。仅M01三项新构建依赖转UNVERIFIED，旧PASS保留；Native ABI长度unknown、后台IME/M06/Host Live/PR缺口不掩盖。下一F298按已授权受控部署，同一dispatcher先真实targets/mac-host回读，后执行原command；实际Host加载与Native效果另验。
- 原证书/配对/权限/生产服务均未改变；相关RWI/必要Codex受控重启已获用户授权，不再等待人工重复许可。完整报告：outputs/validation/f293-f296-key-record-implementation-2026-10-17/REPORT.zh-CN.md。

<!-- RWI_F292_F294_KEY_RECORD_ROUTE -->
## F292–F294：兼容性探针已执行，显式接收端准备候选已冻结（2026-10-17）

- rustc/probe均0：私有投递/owner符号可见，_SLSEventRecordLength未导出，length unknown；private calls0、window/PSN lookup0、input/GUI0。不能从符号存在宣告兼容、IME或保焦点。
- F293已生成11路径/new2候选与可执行baseline/patch/focused16 runner：core typed envelope默认key字节保持，press_key可选prep（可省略不可null），MAC精确window owner connection/PSN/PID，不做PID fallback；原lease/durable fingerprint/Native focus/geometry/session guards，配对记录status和前台变化检查后才键输入，无恢复/重放。
- 候选显式legacy248_unattested，Native ABI仍unknown，未应用/编译/部署/验收。无全局SetFrontProcess，无previous-app defocus，不运行外部Python参考实现。生产实现保持Rust。
- Source501/F288保持，复用1443/185、fmt/Clippy/架构0和源码0/6/0/6。51仍43/3/5，M06/M07/M15/M18缺口保留。下一实际执行候选，再完整回归/同411回滚/签名部署和当前Host Native验收，不再盲发旧n/i。

<!-- RWI_F288_F290_CURRENT_ACTIVATED_CONTEXT -->
## F288–F290：当前激活上下文差异已实机定位（2026-10-17）

- current_input_context默认opt-in、仅3phase、nil/unknown/mismatch/own分开，先于旧lazy source getter，不调用activate/新inputContext getter，不读其他client属性或输出地址。
- 本轮真实全回归1443/185，fmt/Clippy all targets/features/架构0；源码匹配0/6/0/6全exit0，原Source501 hash恢复/严格409重建；UI未改Node48复用。早启动seal的Clippy-pending exit1保留，等待原回归终态后新wrapper检查通过，不重跑输入。
- F289 foreground current context/client=true且marked阳性，Escape取消后空；后台同来源/同editor但interpret enter/exit/keyDown exit均current=nil，0marked/AX空。Anchor OS完整tuple前后保持，12.382s，三个键各一次，正常清理并detach。诊断PASS不是后台修复或唯一因果。
- 仍43/3/5、8项未过；M06/M07/M15/M18缺口保留。当前Source501以F288 manifest区别旧F271，不以数量充版本；生产MCP/Agent未部署/重启。
- 下一F292只读Rust兼容性probe未构建/未运行，不发记录/不查window或PSN/不调用私有函数；参考代码中的全局SetFrontProcess、previous-app defocus与opaque pointer scan不可隐式照搬。之后须显式target-only守卫与真实验收。

<!-- RWI_F284_F287_IME_COMMIT_CANCEL -->
## F284–F287：前台真实组合/提交/取消已验，后台失败不掩盖（2026-10-17）

- F284局部focus ready但app_active/key=false，source waiting，0键停止并正常清理，42.350s；不当成键盘失败。
- F286明确自有前台setup后OS完整tuple/源/client/key成立；n→space实际提交呢，再n→Escape后仍呢；Native marked/insert、AX与原PNG一致，4键各1次、7.926s。receipt goal_verified=false原文保留，效果由独立证据判断。
- 原请求全部terminal/released/no replay；normal Close/exit0/PID消失/detach，来源原本豆包setter0，不能虚称restore写入。
- 51项仍43/3/5、8项未过。后台F280 FAIL与F282 local-key提供者拒绝保留，不标unsupported、不缩范围。
- Source501未变，复用F2711443/179、fmt/Clippy/架构0、源码0/6/0/6；无部署或重启。下一F288两路径只读currentInputContext/client身份候选未应用，先baseline/patch/focused6、完整回归/同409回滚，再冻结新Native比较。

<!-- RWI_F274_F283_IME_NATIVE -->
## F274–F283：来源校准与前台组合通过，后台 IME 负例明确（2026-10-17）

- 当前 state40、51项43/3/5，8项未过；M07后台组合真实负例，未标unsupported，也不冒称修复。
- F274 setter1/restore1，TIS豆包→ABC→豆包一致、key0；F276预键上下文后真实setMarkedText/range[0,1]，只证明前台组件。
- F280后台n到达但字段空/0marked，Anchor0keys、OS前台tuple前后相同；AppKit active与OS前台分轴。F282 local-key provider拒绝，setter0/key0。
- F278准备脚本exit1/Anchor native exit unknown；F279硬60s过期、0键、两个wrapper0。错误保留，不算新的输入效果失败。连续编排后F2807.245s/F2825.004s，均正常清理/两PID消失/detach，无重放。
- Source501未改，复用F2711443/179、fmt/Clippy/架构0、源码B/M/R/reapply0/6/0/6全0；本轮仅三项当前执行文档同步。
- 下一F284前台真实组合/提交/取消，仅在marked阳性后发提交或取消；后台FAIL保留。相关服务必要时受控重启已获授权，本轮无需重启或更换签名。

<!-- RWI_F271_F273_CONTEXT_CATALOG -->
## F271–F273：实际目录已核清，纠正 mode-enabled 误述（2026-10-17）

- 两路径诊断已实现：nil/partial/complete区分、client未采样null、目录独立时刻与client证明。Root1443/fixture179、fmt/Clippy/架构0，Source5010/6/0/6全0、原hash恢复、409全量严格重建；UI未改Node48复用，忽略11原文留存。
- F272先背景AX focus ready但app未active，明确一次own foreground setup返回uncertain/foreground_identity_unknown，AXRaise/AXFrontmost各1；未重发，原operation terminal/released。后续只读未证明OS前台目标，其他PID未操作；own appactive/key的目录样本只描述该时刻本进程状态。
- 目录complete3=ABC/豆包模式/豆包父项，与includeAllInstalled=false TIS keyboard3一致。原allInstalled Apple子模式IsEnabledtrue不等于父项启用/可用：Apple父项false且当前目录不含。纠正旧“Apple已启用”过宽表述，原数据保留。无Source setter/键盘，source前后不变，正常close/exit0/PID消失/detach。
- 当前51仍43/2/6，CJK/IME未过。下一F274选择真正可用ABC只验组件选择/恢复，不替代CJK任务/不缩范围，不强开全局输入法。
- Native场景298.86s超过60s复核，包含模型编排空档而非单次Native耗时；已停止，不重放。下一hard60s自动生命周期，绑定/读取/close在分析之前完成。

<!-- RWI_F267_F270_SOURCE_CALIBRATION -->
## F267–F270：输入源校准代码已验，原生前提未ready（2026-10-17）

- F267已真正应用4路径/新2模块，自有fixture显式opt-in而非生产backend。Root1443/11忽略、fixture173、fmt/Clippy/架构0；source501 B/M/R/reapply0/6/0/6全0，原499和新文件缺失恢复，409全量严格patch重建。
- F269新构建pin500b72af…自有71397/1395在虚拟屏，AX focus原生ready；sourcegate unavailable，setter0/key0。独立TIS前/中/后均Doubao，字段空；没有以全局已启用当context可用，没有放宽gate/换ID/发旧n-i。正常close/exit0/PID消失/detach，durable原Close terminal/released。
- Native准备/切换/变更后恢复未通过，M07仍UNVERIFIED，不解释为不支持。实际上下文目录nil/count/budget/IDs未保留，current-client false是未采样默认而非已证实不匹配；下一F271修三态/有界目录/独立采样时刻与client证据，保持正例才允许setter。
- 51保持43/2/6。生产MCP/Agent未改不重启；新2-path诊断候选未应用/编译。依次跑baseline/patch/focused6、完整Source501回归与同409回滚，再开新有界Native读场景，不重放F269。

<!-- RWI_F266_F268_IME_READINESS -->
## F266–F268：输入源前提实测完成，准备受控 provider 校准（2026-10-17）

- 公开Rust只读进程编译0；初次RTK把带空格执行路径误拆，dispatch退出1，没有原生API失败结论。增加显式只读参数后实际运行0，错误与修正保留。
- 首次128/335输出有207遗漏，未据此推断不存在；新512有界读取取得完整335/0遗漏。ApplePinyin com.apple.inputmethod.SCIM.ITABC已安装启用；当前Doubao，公开getter/setter类型@16@0:8/v24@0:8@16实际存在。不调用setter/全局enable/select，不建context/window，不发送输入；IME仍UNVERIFIED。
- 新候选F267只为自有fixture加默认关闭--own-input-source：精确active field editor、可用来源正例、单次选择、真实采样无重选，退出时仅恢复仍属于本次选择的已知原来源。未应用/编译/验收，不冒称通用第三方输入法支持，也不重放旧n/i。
- 下一真正运行baseline、strict patch和focused6，再Source501全回归/同四409回滚及原生来源准备/恢复/组合提交取消。Source499及当前生产MCP/Agent未改；51项保持43/2/6，复用1443/167和0/6/0/6，不伪报本轮重跑或功能通过。

<!-- RWI_F260_F265_LOADED_FEEDBACK -->
## F260–F265：真实加载与焦点反馈通过，保焦点缺陷保留（2026-10-17）

- 重启62015→48148已实际核实，未重放；当前RWI MCP49587/ff5a6a31映射新版inode139745081/d68a9fcb，51模型工具、Agent57773及四权限保持。M01恢复PASS，51当前43/2/6，剩余8。
- F263自有53715兄弟1318→主1317，普通public-AppKit单击down/up/click各1，focus_observation准确报告different_at_samples；完整Native样本一致，但焦点确实改变，M06仍FAIL。408ms是一次adapter墙钟，不是Native CPU或5样本性能结论。两个样本不证明连续保焦点/因果，无恢复/重放。
- F262启动副本与新构建hash不匹配，背景实验未执行；用精确AX Close正常清理，再启动当前构建F263。两个自有进程都正常退出0/statusclosed/PID消失、targets detach；过期execution_ref负例保留，独立明确request查询保留terminal/released原收据，不当作新输入或自动fallback。
- F264精确F256补丁仅5路径，本地commit b8b532bb0bef515d05629f3e173123d2ea190fc1，索引复空，Root Source499字节不变；无push/Actions，非最终交付HEAD。复用F2561443/167和Source0/6/0/6，未伪报本轮全回归重跑。
- 下一M07新有界假设：先公开只读核实实际安装/启用输入源与NSTextInputContext方法元数据，再考虑自有client的来源控制；不改全局输入源、不继续盲发n/i或提交取消。M07/Host Live/M06/PR与CI缺口保留。

<!-- RWI_F258_F261_MCP_INSTALL -->
## F258–F261：MCP-only 部署，真实加载待刷新（2026-10-17）

- Source499 release构建退出0，候选hash d68a9fcb…；签名校验退出0。仅原子替换MCP，安装inode139745081，旧PID78848仍映射139575236，不把安装当成加载。
- Agent PID57773、证书、配对、权限与其余11保护项hash不变；不重签/重启Agent，不更改Host配置。已有用户授权允许相关RWI和Codex必要重启，不再请求人工。
- 唯一受影响的M01新版MCP身份暂转UNVERIFIED，当前51为42 PASS/2 FAIL/7 UNVERIFIED，旧PASS保留；其他有效成果不清零。Source499不变，1443/167与0/6/0/6回滚明确复用，非本轮重跑。
- 当前Codex Host62015精确身份已记录，准备一次受控重启；下一核原supervisor终态、新Host实际RWI映像和工具输出，再做自有窗口验收。M06/IME/Host Live/最终PR与CI仍待推进，不宣布目标完成。

<!-- RWI_F254_F257_FOCUS_FEEDBACK -->
## F254–F257：派发条件已核实，焦点反馈已实现（2026-10-17）

- 实际自身AppKit代码读取：public sendEvent把isDelayedEvent设0，private dispatcher继续传入left-down；只读诊断，不是新输入路径/私有调用或保焦点修复。
- 新增focus_observation三态和简明窗口摘要，完整四元组/时间/读错在details_ref；默认点击、跨PID、同窗口无额外RPC；去重、错误、fence和资源未释放不追加读；不把样本相同算作连续保焦点，不自动恢复/重放。
- 最终Root1443、fixture167通过；11项忽略及理由写入FULL_REGRESSION_RESULT，Live UI未改，Node48明确复用。6项新测试B/M/R/reapply0/6/0/6全0，Source499/managed407已严格恢复与重建。无本轮生产部署或实机输入结果。
- 51项仍43 PASS/2 FAIL/6 UNVERIFIED，剩余8；M06同PID、M07 IME、M15 Host、M18 PR/CI缺口保留。下一F258 MCP-only构建；不无故重签/重启Agent，不杀其他任务MCP。必要RWI/current Host部署重启已经用户授权，无需再问。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state33：43 PASS、2 FAIL、6 UNVERIFIED，剩余8。F250默认关闭的自有调用栈诊断已实现，Root1437/fixture167、fmt/Clippy/架构0，Source0/2/0/2退出全0及原hash/405严格重建。F252实机栈确认NSWindow left-down→_changeKeyAndMainLimitedOK→becomeKeyWindow，保焦点仍FAIL；lifecycle-15、PID消失、晚到Close在派发前拒绝，不称正常关闭。F253只读自身AppKit前缀及102 selector targets，非他进程访问/私有调用/输入修复。下一F254普通与延迟派发条件的有界自进程只读验证，不再盲改鼠标字段。

<!-- RWI_F250_F253_KEY_CALLERS -->
## F250–F253：实际夺key调用链与本机只读代码证据（2026-10-17）

- F250 source2仅自有fixture，默认关闭focus-stack-trace、限regular/sampled普通测试、最多2次key/24帧×192字符；无attach、foreign task、输入策略/修饰位变化。新2测试、Root1437/11忽略、fixture167、fmt/Clippy/架构0，UI48复用；生产Agent/MCP无部署/重启。
- B/M/R/reapply0/2/0/2退出全0，原Source497 hash恢复、同405全局85存在/320缺失严格重建。F249跨PID证据底层输入路径未改可复用；不重复已通过场景。
- F252唯一新同PID诊断，24170/window1195→1194，flags0/event15/down+up各1，真实24帧栈显示_handleLeftMouseDownEvent:isDelayedEvent:+2828→_changeKeyAndMainLimitedOK:+628→becomeKeyWindow:+864；0missing/budget/skip/drop，核心FAIL保留。整理时lifecycle已退出-15，PID独立确认消失，晚到Close被process_identity_unknown派发前拒绝，原/关闭拒绝操作均终态释放、targets detach；最终状态文件running/ended空，不能声称正常Close成功或当实时画面。
- F253独立可丢弃Rust终端分析harness，只读自身AppKit代码/自身Mach映射；未执行私有selector/修改tag/输入或权限。先保留编译括号exit1与method table无值exit101；改以实机PC/offset精确dladdr符号/映像/代码范围验证。当前cache叶RX及ADRP+ADD+B实测后解码102个objc_msgSend selector，key调用offset2824与栈吻合。外层READ1不是权限拒绝，旧header不是当前ABI；不凭掩码猜新事件字段。
- 15分钟阶段复核已在22.28分钟明确承认超时；新增必需PASS0/FAIL0，43/2/6未变。停止GUI输入，下一F254只读公共/私有派发BOOL入口条件，再决定有依据的修复；不从诊断或文档宣称完成。
- 中文时序原图、11忽略测试原始行、清理负例：../../outputs/validation/f250-f253-appkit-key-callers-2026-10-17/REPORT.zh-CN.md。


<!-- RWI_F247_F249_NATIVE_NOTIFICATIONS -->
## F247–F249：通知证据实现，跨PID有限场景通过（2026-10-17）

- Root只改自有fixture source2：公开app/window delegate通知，精确actions/sender、128事件有界history、skip/drop/unmatched、armed/end时刻；不改接收策略，不恢复焦点，不替换非空delegate。新3纯测、workspace1437/11忽略、fixture165、fmt/Clippy/架构0，UI48明确复用；生产Agent/MCP无重部署、四权限/保护12 hash未变。
- Source BASELINE/MODIFIED/ROLLBACK/reapply0/3/0/3，退出全0；独立冻结副本恢复原Source497 hash，再严格重应用，原四角色405全局85存在/320缺失恢复重建。纠正两条旧retained计数标签，不改旧字面事件证据。
- F249两新自有PID14267/14287，先Front→Target→Front真实校准4类失焦返回通知；再一条普通public-AppKit后台canvas click，flags0/event12/down+up各1/click+1。Front完整OS tuple边界相同，通知6→6，0skip/drop/unmatched，key/active true。固定自有前台title/geometry与epoch源码复核，M06跨PID子例升PASS；不是全应用/全路由/全OS hook保证，也不把timer轮询说成连续事件。M06同PID仍FAIL。
- 原请求及两次Close AXPress cleanup均terminal/released，状态closed和observer ended，两PID消失/targets detach，包装器exit0，Native精确退出码不猜测。全51当前43/2/6，剩余8；IME/Host Live/最终PR与CI仍须完成。
- 下一F250默认关闭自有NSThread调用者栈候选，最多两key转换/24帧×192字符，无attach/外部进程内存/新投递修饰位；尚未应用/编译。先真正patch+focused/full regression+rollback，再一次自有同PID诊断，stack不是修复。准备时rustfmt锚点错误和F233路径错误均保留后修正。
- 中文时序原图报告：../../outputs/validation/f247-f249-focus-notifications-2026-10-17/REPORT.zh-CN.md。


<!-- RWI_F244_F247_COMPARISON -->
## F244–F247：完成原编号对照，停止无效字段试探（2026-10-17）

- 新自有PID7784兄弟1008→主1007，event number9/flags0/down+up各1、画布click+1。Application与Window down入口false，canvas mouseDown时true，和F243零number相同；M06保焦点继续FAIL，无修饰键/恢复焦点/重放。原操作terminal/released、两个target detach、自有PID消失；包装器-15不冒充Native退出码。
- 当前MCP Apps展开清单[]，不伪造presence、不新建验收聊天、不绕过Native Codex拒绝。F246只将F241精确诊断hunk暂存2路径，本地commit e0c13b2861fc6304f3b615058f97f6292e648119，索引复空，Root Source497字节不变；未夹带Save/Hide/零number等未完成修改，无push/CI，最终M18仍待验。
- 资料复核区分inactive应用与active应用非key窗口；不把Command-click或合作接收器策略当通用普通click修复。F247已准备经静态适用检查的source2补丁，公开自有窗口/应用delegate通知、对象核对、有界历史、显式skip/drop/coverage开始结束。明确未应用/编译/Native验收，下一真正派发patch+focused tests，再全回归/回滚及自有失焦返回校准；不能仅凭通知或采样判全OS连续通过。
- 本窗口阶段复核：新增必需PASS0/FAIL0，已有核心FAIL和7待验保留；下一15分钟有界通知证据工作。相关旧回归1437/162/UI48明确复用，不伪报本轮重跑。
- 中文时序原图与结果：../../outputs/validation/f244-f247-positive-comparison-2026-10-17/REPORT.zh-CN.md。


<!-- RWI_F237_F243_ENTRY_LOCALIZATION -->
## F237–F243：真实加载通过，后台夺key区间已定位（2026-10-17）

- M01三项新构建身份恢复PASS；已成功的F236 Host重启不重复。M06仍FAIL，不把点击效果或诊断PASS改算保焦点PASS。
- 原接收器F237零number仍夺key；F243自有同PID5562兄弟945→主944：Application/Window down入口均key=false，canvas mouseDown回调key=true；4条记录0invalid/drop/borrow-skip，flags0/down/up各1。只定位superclass派发区间，未识别内部具体selector。
- F242 snapshot到输入前前台漂移，app已inactive，因此不作同PID结论；旧请求不重放。F238路径空格错误exit1、F239/F240 attach未就绪均保留，没有观察到权限拒绝；自有调试/fixture完成清理，未操作另一用户应用。
- F241新增被动入口两个nullable字段，无激活/焦点恢复/改接收策略；先前字段补丁误配编译101已保留修正。workspace1437/11忽略、fixture162、fmt/Clippy/架构0，UI48明确复用。0/2/0/2退出全0、Source497原hash恢复、全405严格重建；生产无需因fixture诊断重部署。
- Apple公开的delay/preventWindowOrdering是接收应用自身策略，不能改合作fixture伪装普通第三方支持。下一仅1个原正编号路径对照，15分钟阶段复核；IME/Host组件/最终PR/CI缺口仍在，不宣布目标完成。
- 原图、字面证据及中文报告：../../outputs/validation/f237-f243-focus-entry-2026-10-17/REPORT.zh-CN.md。


<!-- RWI_F236_HOST_REFRESH -->
## F236：部署通过，真实Host刷新待验（2026-10-17）

- 实际部署命令退出0，Agent新PID57773/inode139575234，MCP安装hash ab12c242…；同证书DR及保护10项hash保持，仅Agent/MCP二进制变化。
- 旧Root MCP23942已停，真实工具读取Transport closed；官方控制socket本机不存在。已核实宿主/Applications/ChatGPT.app、bundle com.openai.codex、PID882，准备按已有授权受控重启，不请求人工配合。
- 没有发送新模式Native点击，不把安装文件或启动当作M01/保焦点通过。先核新Host真实加载，再验自有兄弟窗口。Source497未改，复用本轮1437/160及Source0/6/0/6，不重复相同Native输入。

<!-- RWI_F235_ZERO_EVENT_NUMBER -->
## F235：显式零事件编号候选（2026-10-17）

- 新独立delivery/能力门禁：仅将独立AppKit factory副本event number改0，原Private正数模板、source、时间戳、point、压力、flags0、clickCount1不变；仍用原counted Sequence::pair。无激活/Command/窗口tag修改/恢复焦点/fallback，默认与Touch不改，旧peer/Windows缺cap拒绝。
- 6项新内存/协议测试；完整Root workspace1437/11忽略、fixture160、fmt/Clippy/架构0，Node48明确复用未改资源。Source BASELINE/MODIFIED/ROLLBACK/重应用0/6/0/6，退出均0；冻结副本恢复Source495及2文件缺失，再严格重应用Source497；全405原件85/缺失320重建，Root/M回滚均拒绝。
- release候选已沿原本地证书签名且DR相同，生产未部署；M06效果/保焦点仍未验。只暂停3项新构建身份成绩，F230旧身份PASS及M13通过证据保留。
- 下一同次dispatcher通过已加载computer.targets(mac-host)保存新鲜PREDEPLOY_RUNTIME，再运行deploy.py。不导出/换证书密钥，不改配对、权限或无关Host配置；不把ACK、候选文件或单测当Native成功。没有新增commit/push/Actions。
- 中文记录：../../outputs/validation/f235-zero-number-candidate-2026-10-17/REPORT.zh-CN.md。

<!-- RWI_F230_F234_LOADED_HOVER -->
## F230–F234：真实新版本与显式冷悬停通过（2026-10-17）

- M01当前Host三项身份/目录恢复PASS；不是只看磁盘文件。Agent/MCP实际inode与F228签名部署相同，当前PID1725/23942，系统已进入新boot/session；没有复用旧绑定。
- M13显式visible_desktop_system：普通Chrome155按钮后台首次进入/移动各1次、hover=true、绿底黄边原图核对；前后OS全tuple相等、Chrome inactive，禁止重放，原操作terminal/released、进程与附件清理。默认后台旧FAIL保留，physical cursor确实移动。
- F230证据序列化失败发生于hover前，已保留error/exit1；修正并做长JSON预检后，F231使用新场景、不是重放旧输入。
- F232新的会话内Live侧栏观察清单仍空、0capture/suspended；已stop/worker_done/清图/cleanup，不请求人工、不越过Native Codex观察拒绝。M15不升PASS。
- F233只读SLSGetWindowTags可用、当前自有window返回0/未置prevents_activation；不调用setter、不输入，不将tag读取当保焦点。F234已验证hover的11文件本地commit e944c4f，排除无关snapshot说明hunk；不push，不触发CI。
- Source495未变，旧workspace1431、fixture160、fmt/Clippy/架构0与Source0/8/0/8复用，不声称重跑。详细中文报告与两张按时序原图：../../outputs/validation/f230-f234-loaded-hover-2026-10-17/REPORT.zh-CN.md。
- 下一M06新线索：macOS27激活与mouse event number相关，先核当前正数配对/路由内存基线，然后独立显式零number候选；不得加Command、改默认、恢复焦点或重放旧click。IME、Host Live与最终PR/CI仍必须完成。

<!-- RWI_F229_DEPLOYED_ROOT_RECONNECT -->
## F229：受控部署通过，真实 Host 连接待恢复（2026-10-17）

- 实际部署命令退出0；新Agent PID36721/inode139448969，MCP安装SHA8df0bcd5…，签名DR一致。仅Agent/MCP二进制变化，其他10项保护hash不变。
- 旧Root MCP75647已停，三次当前工具读取均Transport closed；不能用磁盘新文件、Agent启动或独立stdio冒充Host加载成功。M01三项继续待验，旧成绩保留。
- 官方config/mcpServer/reload已核对，但本机daemon控制socket不存在；实际宿主为/Applications/ChatGPT.app、bundle com.openai.codex、PID74988。按用户已给授权进行一次精确进程受控重启，不重复请求人工配合。
- 重启后先查实际加载computer.targets，再验唯一授权虚拟屏隔离Chrome的显式可见桌面hover。默认后台旧FAIL、IME和Host Live未验证项保留，不扩大通过范围。
- 源码495未改，不重复cargo或Native输入；保留F228 workspace1431/fixture160和Source0/8/0/8回滚证据。部署证据：../../work/f228-visible-desktop-hover-2026-10-17/deployment/RESULT.json。

<!-- RWI_F226_F228_ASYNC_IME_VISIBLE_DESKTOP -->
## F226–F228：有界异步读回与显式可见桌面悬停候选（2026-10-17）

- F2268项只读门控测试通过。F227原n/i请求各固定2秒、各66次读回仍未知无组合；不发Return/Escape、不改源/模式，停止本构建键盘场景。13.843秒含清理，原操作terminal/released、自有PID143且消失、窗口/附件0，无重放。
- F164/F189零修饰click含Touch确实夺key，保留M06 FAIL；参考Command标志不是普通click，不偷换修饰键或恢复焦点。
- F228新增visible_desktop_system显式物理MouseMoved：精确system-wide AX暴露命中、原前台全tuple、映射/TCC/HID/无按住输入/lease。默认后台与原foreground_system selected-window守卫不改；不激活、不按键鼠按钮、旧peer缺cap拒绝、不fallback。不能宣称不可见后台等价或冷hover已修复。
- Source495/新2模块、8测试；workspace1431/11忽略、fixture160、fmt/Clippy/架构0，Node48复用。0/8/0/8、Source493原hash/新文件缺失恢复和495/403严格重建；Root/M回滚均拒绝。
- Agent/MCP release候选已冻结，Agent原本地证书签名并验证DR相同；生产未部署。M01仅3个受新构建影响子项改待复验，旧通过保留，总51不变。未新增commit/push/CI。
- 下一由同次dispatcher调用当前加载computer.targets(mac-host)写新鲜PREDEPLOY_RUNTIME，再运行deploy.py；仅相关Agent/本任务MCP受控重启，保持配对与证书。新Host加载/冷hover必须后续实测，不用独立stdio代替。
- 中文原图与版本报告：../../outputs/validation/f226-f228-async-ime-visible-hover-2026-10-17/REPORT.zh-CN.md。

<!-- RWI_F223_F225_INPUT_CONTEXT_NATIVE -->
## F223–F225：精确输入上下文与有界前后台诊断（2026-10-17）

- 默认关闭的现有trace新增InputContextSource，仅keyDown super后采样自身client/source；128UTF16上限，nil/超限/无效/错client均unknown。getter可能创建context，不冒称后续行为未受影响。
- 新增6测试，同命令B/M/R/reapply10/16/10/16，原hash恢复、401严格重建；workspace1423/11忽略、fixture160、fmt/Clippy/架构0，Node48复用。单独build并冻结新fixture202ddb，未部署生产Agent或MCP。
- F224一次后台n，8实际回调，AX/原图n，未组合；实际自身source与TIS都为Doubao Pinyin，否定source不同，不证明内部英文模式。6.230秒含清理。
- F225同一client后台n后显式前台i，i进入keydown/interpret/keyup，但紧邻AX/原图仍n。未给异步组合等待窗口，不据此声称IME不支持或输入未投递；H2仍未决。9.314秒含清理，不用前台诊断充作后台PASS。
- 两场原操作terminal/released，无重放；自有PID143并消失，匹配窗口/附件0，无fence。官方MCP Apps本任务专用tabs当前为空，不操作Native Codex UI，不要求用户睡觉时配合。
- 仅两观测源码文件本地commit089c183，未push/触发CI。下一F226先验证只读新鲜度/identity/sequence/固定deadline，pending不当无效果，不盲换输入路由。中文原图报告：../../outputs/validation/f223-f225-input-context-native-2026-10-17/REPORT.zh-CN.md。

<!-- RWI_F219_F222_IME_NATIVE -->
## F219–F222：实际组合态观察与当前输入法验收（2026-10-17）

- 既有opt-in trace新增Context.marked_text，未知范围/采样变化不伪造零；默认关闭，没有观察器输入或文本替换。Source493两fixture文件变化，生产Agent/MCP无需部署。
- B/M/R/reapply为5/10/5/10，退出全0、原hash恢复；workspace1423、example154、fmt/Clippy/架构通过，未受影响Node48复用。
- F220首个环境数组空导致验收脚本错误，focus/key0；F222只读READY门控5测试通过，新Native一次n一次i，AX/PNG为ni，16实际回调无marked态，不发Return/Escape，IME仍未通过。目标AppKit active与OS前台不同，不冒称全程inactive或连续完整tuple。
- 原请求已结束释放、两PID143并消失、匹配窗口/attachments0、无fence；41.728秒含清理，无重放。当前Root Host MCP75647/inode139192828/1273f4，51模型工具，Agent7294/35aee7；非磁盘版本推断加载。
- 必要RWI/adapter/Codex受控重启已授权；不再次索要同许可，不因fixture更新无谓重启。完整报告：../../outputs/validation/f219-f222-native-ime-observer-2026-10-17/REPORT.zh-CN.md。
- 下一20分钟只补目标自身InputContext source观测，不能以系统TIS推断内部中文模式，物理chord没有Unicode override；不盲换构造器、不改用户输入源。

<!-- RWI_F216_SAVE_F218_PREPARED_UNICODE -->
## F216–F218：Save恢复与显式后台键盘准备（2026-10-17）

- Save一次原生开窗原返回uncertain/-25204不升级；原operation安全终结后，先Native再新state确认同一NSSavePanel，Cancel一次response0、sheet离开，父Safe+1且目录空；4.462秒含清理。
- F217复核原F192探针：Window.AXFocused只读，不代表两个AXTextField不可写。同版本源码AX节点focus与native view/renderer焦点链提供新准备假设，未宣称已观测内部实现分支。
- F218预先冻结omnibox→页面空字段两次focus；两个原setter均ready且无键盘热身。独立AX/DOM确认准备后一次固定13units后台键盘，最终Native AX+DOM+PNG13。即时text_effect与早期Swift AX11保持原样；不重发文本，接收异步差异未确诊。
- 前后台完整tuple七次采样保持Anchor；产品focus跨PID只有公共app级custody，不冒称连续完整tuple或硬件人工证明。Chrome默认未准备路径和普通hover仍不据此改判。
- F219不重造已有text-client trace；计划只补public NSTextView实际marked-state/range观测，随后分开验证组合/提交/取消；Unicode成功不是IME成功。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state21：39 PASS、4 FAIL、8 UNVERIFIED，剩余12。F211 Live5与F212固定目标身份负例通过，计时模块本地提交9111848，未push/触发CI。F213 Save仍UNVERIFIED（目录准备与旧state门控错误，Cancel0/父Safe0）；F215已用原失败记录验证8项只读新state等待，待F216一次实机。F214同版本Chromium源码追到renderer IME焦点门控，不冒称运行时根因或键盘已修复。Source493、Agent/MCP未更换。

<!-- RWI_F211_F212_ACCEPTED_F213_RETAINED -->
## F211–F215：Live计时、目标隔离与Save读回修正（2026-10-17）

- Live正式5样本，工具墙钟8/13ms、设备controller1605/4345us（中位/最大）；Stop清图worker_done，capture2/2间隔1008ms。原F210未重做。
- 两个独立窗口A/B混配真实frame/target唯一请求unknown_frame，原操作已结束释放，两fixture计数均0；不把同host负例泛化成跨主机/用户隔离。
- Save原请求uncertain保留、独立实际开窗；旧state取自原生观察之前造成假门控失败，Cancel尚未执行。只读等待helper核验PID/window/run_id和时间，pending不当无效果，8离线测试通过，不授权输入。
- 本地commit9111848仅4个计时源码/测试文件，源字节不变；未push。F214同155.0.8059.84源码发现null-target IME commit会经过主frame焦点门控，F105的非BMP丢失与其相容，但尚未观测实际分支；不换AXValue/DOM路线冒充键盘修复。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state20：37 PASS、4 FAIL、10 UNVERIFIED，剩余14。F209计时实现、1423工作区回归、同四角色0/8/0/8及同证书Agent部署已验证。F210快照/输入各5样本完成，工具墙钟中位235/198ms，设备执行器墙钟中位187.233/170.197ms；非CPU/纯FFI/速度优势。Live因脚本interval150低于250被拒绝，正式0/5；下一F211仅用合同500ms补Live，不重做前两组。

<!-- RWI_F210_TIMING_NATIVE -->
## F210：原请求性能读回（2026-10-16）

- 原10个请求的哈希、原图和紧凑JSON UTF8字节数独立复算；输入Safe计数1→5，终态释放。设备executor计时明确包含Rust守卫和Native调用；不将Host往返、纯FFI或CPU混为一谈。
- Native场景含清理6.397秒；自有PID退出143且已消失，attachment/lease清理。
- Live启动参数150ms错误保留，最低允许250，原合同500；未启动有效采样，cleanup回读不充作样本。只对这项补正参数，既有快照/输入不重放。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state19：35 PASS、4 FAIL、12 UNVERIFIED，剩余16。F208后台Chrome AXMain已true，按条件停止，setter/hover均0次，原F206 FAIL不变。F209新增device_call_wall整数微秒（设备执行器/Live控制器墙钟，非纯Native API/CPU），8新测试、1423工作区回归通过，独立副本0/8/0/8与原hash恢复通过。已用同证书仅重启Agent99807→7294，四权限/配对保持。F210三组各5样本已在原合格Host启动，尚未宣称M16通过。

<!-- RWI_F209_DEVICE_WALL_TIMING -->
## F209：设备调用计时与受控部署（2026-10-16）

- 字段仅在实际executor/controller调用后添加，派发前拒绝不伪造0；原错误、图像、诊断和已持久化样本保留，不改变重放规则。
- 单位改为整数微秒，修正浮点JSON回读末位漂移；测试曾错误假设去重返回结构，保留失败记录并按实际结构修正。新测试拆到两个小模块，未放宽600行架构上限。
- fmt、workspace1423/0/11、Clippy、架构通过；无关Node48/example149依赖未变复用。Agent35aee7签名DR相同，11保护文件不变；MCP1273f4不动。
- 历史核心FAIL和51例分母保持；F210未结束，当前只确认实现、部署及离线/回滚证据，不宣称性能改善或新Native效果。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state18：35 PASS、4 FAIL、12 UNVERIFIED，剩余16。F206固定Chrome普通后台hover9.561s内明确FAIL：returned不等于效果，24条新读回事件0/hoverfalse/CSS未变，原PNG相同；无重放。已清理。F207取得155.0.8059.84公开tag接收源码并复核F29，发现main/key接收条件线索，不宣称运行时根因。Source491与部署未变，保留F204 1415工作区/149example/0-4-0-4回滚。下一项F208有界local-main条件诊断，准备后结果不能冒充原cold路径已修复。

<!-- RWI_F206_F207_NATIVE_RESULTS -->
## F206–F207：普通冷hover负例与版本匹配接收端线索（2026-10-16）

- 一次默认background_window hover，无warmup/click/cooperative/fallback。精确AXButton点位位于被动DOM矩形内；请求returned但24新读回零事件、CSS不变，原PNG SHA相同，前台完整元组前后相同。Chrome真实映像/Framework155.0.8059.84核对，非用户profile。
- Chrome退出码null（不是supervisor child），anchor143；精确PID/profile进程不存在、绑定与租约及HTTP服务清理。不把ACK当成功，不宣称所有Chrome/系统不可能。
- 对应tag Cocoa shouldIgnoreMouseEvent条件检查main/key或appactive；runtime分支未实测，embedder可改默认。Unicode多UTF16走ImeCommitText，keyboard事件中widget identity已固定；Host ImeCommitText此函数没有IsFocused早退。F29八个keydown默认已完整，不应凭8/16摘要盲换constructor；override提升是BMP keyup。
- 下一诊断只读AXMain等轴及settable，明确不是进程内NSWindow getter。只有Main确实false可写且OS前台属于anchor才可显式local-main一次，再有条件hover；Prepared效果不替代原cold负例。生产源码无修改。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state17：35 PASS、3 FAIL、13 UNVERIFIED，剩余16。F204默认关闭visibility_controls与原生app_hidden读回已实现；F205 hidden2.997s、overlapped3.588s窄范围PASS，M12三项齐全。不是隐藏/遮挡pointer成功或通用能力保证。工作区1415/11忽略、example149通过；同四角色源码0/4/0/4和原hash恢复已验证。没有Agent/MCP部署重启。下一项M13普通Chrome冷后台hover，51分母/旧失败/T0保持。

<!-- RWI_F204_F205_NATIVE_RESULTS -->
## F204–F205：自有隐藏控件及有界遮挡复验（2026-10-16）

- Options.visibility_controls默认false，要求regular app+环境采样且拒绝共用modal/system按钮行。按钮只对自身NSApplication hide:，不跨RefCell借用执行可重入框架调用；State.visibility.app_hidden来自isHidden，hide_requests不是效果。新增4项离线测试，原默认UI/状态字段保持。
- F205目标后台一次显式Hide AXPress；独立NSRunningApplication.isHidden与fixture为true，snapshot拒绝但未声称销毁/授予输入；专用原图tick100在91..110内。2.997秒。
- 遮挡独立CG相同bounds/cover在前；语义仅Target Safe+1；pointer动态content漂移stale_reference零派发，不重试，不声称occlusion特定guard或成功pointer投递。3.588秒。原F202前置失败/81.633秒结果保持，批处理是新有界复验的差异。
- 四个自有实例精确身份SIGTERM退出143，PID不存在、lease与attachments清理；没有热身或第三次盲激活。
- Source491变更仅fixture3；全量1415/0/11、example149/0/0、fmt/Clippy/架构0。独立副本源码0/4/0/4、原hash恢复和399严格重建；CLI旧版拒绝新flag，新版check-only通过且不创建目录/GUI。补丁作者首次匹配2处断言失败未写源码，修正唯一State锚点后继续，错误保留。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state16：33 PASS、3 FAIL、15 UNVERIFIED，剩余18。F202最小化窄范围PASS；隐藏两次前置失败、遮挡整场超60s保留UNVERIFIED。F203快照计时UNVERIFIED，原生分阶段/工具墙钟/编排分开，不声称CPU或速度优势。Source491无修改，16项缓存诊断回归通过；M17复用匹配源码的1415工作区/145example及F198回滚0/3/0/3。S4已完成90分钟首次复核但整体未完成；下一步F204有界夹具修正，不做第三次盲激活。

<!-- RWI_F202_F203_NATIVE_RESULTS -->
## F202–F203：有限状态与分层耗时（2026-10-16）

- M12 minimized：AX和原生miniaturized一致；普通snapshot拒绝且保留对象仍在/未证明销毁，独立只读PNG动态tick2053在2048..2059内，无input frame/authority。
- hidden首次lease_required确认零派发；新准备因前台变化在claim前终止，没有重放或第三次激活。overlapped语义Target+1/Cover0、pointer零派发但整场81.633s超过60s，保持UNVERIFIED，不能只拿1.37秒末尾区间冒充整场。
- 清理5个自有PID独立确认不存在；hidden/minimized/preparation2精确身份SIGTERM退出143，overlap两实例AXClose退出0；不写成全部正常退出0。
- 性能：原生metadata/capture阶段来自对应原始缓存，不能把adapter RPC或Live last_capture_ms叫Native CPU。16项保留原始诊断/错误/未知字段测试通过，Native读回结果单列。减少逐条人工转抄大JSON/PNG的编排开销，不改变权限/租约/无重放规则。
- S4 90分钟复核已报告；剩余核心失败未解决，不标Complete/blocked。下一步默认关闭的自有Hide控件建立真实隐藏前置，估25分钟实现/验收，原失败保留。

当前证据：[macos-current-state.json](macos-current-state.json)。contract5/state15：32 PASS、3 FAIL、16 UNVERIFIED，剩余19。F197 Font、F199普通前台Color通过；F200 Save uncertain/-25204保留，超时后Cancel清理不冒称主体PASS；F201 AXValue PASS。F198仅自有Save夹具扩展，1415工作区/145example通过，新增3测试与同四角色0/3/0/3实际回滚通过。未部署重启，生产证书/配对不变。下一项同Host有限M12，51例/T0不变。

<!-- RWI_F197_F201_NATIVE_RESULTS -->
## F197–F201：系统面板与后台整值编辑（2026-10-16）

- 字体/颜色仅已声明打开、精确发现绑定、虚拟屏位置、读取/关闭和父窗恢复；不外推字体应用、所有控件或隐藏后台。F197失焦Color仍保留UNVERIFIED。
- Save实际原生子类NSKVONotifying_NSSavePanel；原AXPress uncertain/-25204未重放，必要清理一次Cancel响应0、父Safe+1、目录空；不能把131.589秒清理当60秒完整验收。AXPress已有独立500ms预算，不等同F195焦点setter预算缺陷。
- F198默认关闭--save-panel、真实native_class读回，原Open默认保持；仅example3文件，无Agent/MCP部署。回归1415/0/11和example145/0/0分开，独立副本匹配0/3/0/3、hash恢复、全局399严格重建已观察。
- F201结果与限制见work/f198-save-panel-fixture-2026-10-16/VERIFIED_F201.json；不将AXValue当键盘/IME修复。M06/M07/M15原核心缺陷保留。

<!-- RWI_CANONICAL_MAC_CURRENT_STATE -->
# 当前入口（以下历史不再是可执行游标）
- 唯一机器状态：[macos-current-state.json](macos-current-state.json)
- 执行摘要：[macos-goal-execution.md](macos-goal-execution.md)
- 批准合同：[macos-acceptance-contract.json](macos-acceptance-contract.json)
- contract 5：本版本18组／51例，当前29通过、3失败、19未证、剩余22；精确状态以JSON为准。
- 以下按时历史保留，不从旧标题或Source21派发。

<!-- RWI_F191_F196_S3_S4 -->
## F191–F196：后台Unicode复核、前台三项与focus写入预算（2026-10-16）

- S3：H1只确认Chrome窗口AXFocused不可写，不等于证明真实NSWindow不key；H2新后台pointer点击未让plain field聚焦，两个实验都未发新文字。旧Chrome13→5失败与完整清理记录保留，无AXValue/剪贴板替代、无H3。F196还观察到自有NSWindow key=true但AXWindow AXFocused=false，必须分清轴。
- S4：F194实际前台点击/5秒拖拽通过，文字准备setter -25204 uncertain；未重放或继续输入。修正dispatch_semantic_focus：确切对象一次setter显式250ms等待，读仍50ms；配置失败零setter，setter失败不重试，已focused无配置/写入。4项新增测试，全量1415通过/11忽略，fmt/Clippy/架构通过。
- 受控只重启Agent62194→99807，同一签名/配对，其他11保护文件不变，MCP/Codex不重启。F196新fixture单次focus ACK/ready和一次keyboard13/13由独立AX、9次Native文字回调、原图确认；旧错误未改。这不是timeout单变量因果、可靠性统计或Chrome修复。
- 所有自有实例/lease/attach已清理；Chrome无法收集原退出码时保持null，精确PID/独立profile进程已不存在，SIGTERM仅清理自有Chrome。Source491/F195回滚及重新应用已实际通过：匹配0/4/0/4、退出均0，旧hash恢复、全局85/314和严格补丁重建；M17恢复PASS。下一步同Host两项Font/Color面板。

<!-- RWI_F189_F190_NATIVE_RESULTS -->
## F189–F190：真实新Host与两类pointer实机结果（2026-10-16）

- MCP63029/1273f4/实际inode与Agent62194/55a913对应；不把主会话旧连接冒充刷新。Touch显式候选只投递一次，subtype3/down-up/零修饰键都原生确认，但同PID兄弟窗口5824的焦点被primary5823夺走，FAIL，未切回或重试。
- 复用同一Host，普通默认跨PID后台点击原生1down/1up、anchor未收到误投输入；前后完整OS元组一致，25ms环境采样与事件回调未见夺焦。采样范围PASS不等于连续window/epoch证明，原M06跨PID完整验收仍UNVERIFIED。两次自有fixture均退出、租约释放、绑定解除。
- Source491保持，1411回归通过/11忽略；同四角色匹配测试0/6/0/6和Touch协议false/true/false/true，恢复Source489原hash。独立副本首次缺两个include_str JSON造成编译101，补入原文件后同命令0；错误保留，未改生产代码。
- S2保留FAIL和UNVERIFIED，停止第三个无新依据的同PIDcarrier；接续S3检查Chrome key-window/input-context假设，旧13→5和AppKit13→13都保留，不用AXValue替代键盘。

<!-- RWI_F188_EXPLICIT_TOUCH_DEPLOYMENT -->
## F188：显式Touch候选与受控部署（2026-10-16）

- 新字段mouse_subtype默认Mouse，显式Touch才写subtype3；能力必须单独实现且可用，拒绝旧端/非法字段，不加Command、不换路线。测试模块先纯移动再做行为变更，保留独立checkpoint。
- 1411通过/0失败/11忽略/48组；fmt、Clippy、架构与release构建通过。相同无设备输入：旧版invalid_arguments，新版resource_unknown；这是解析门禁变化，不是Native效果。
- 人工明确批准必要RWI/adapter/Codex重启。沿用原签名要求和密钥，实际只重启RWI Agent47164→62194；MCP1273f4部署，四权限仍有效。bootout/bootstrap均异步，首次立即检查分别仍见旧PID/xpcproxy，保留错误后改为等待后只读核对，无重复重启。其余9个保护文件hash不变。
- F189新BUILD唯一Host只验同PID兄弟窗口Touch点击；原F164失焦负例与51例分母保留。Source491及同四角色的回滚/重应用以ledger为准，未验收即不判通过。

<!-- RWI_F187_SUBTYPE_MEMORY -->
## F187：S2 Touch候选的原生内存前置验证（2026-10-16）

- 本机SDK明确NSEventSubtypeTouch=NX_SUBTYPE_MOUSE_TOUCH=3；不是禁止激活标志。新增3项cfg(test)实验，对独立NSEvent factory→CGEvent副本分别写0/3并由NSEvent解码；down/up保持type1/2、flags0、eventNumber73、clickCount1以及不同非零nanosecond时间戳，原件未变。只在内存准备地址，不调用post、不建窗口、不访问真实目标。
- 生产函数前缀逐字相同，仅测试fixture可见性与测试模块增加；没有部署或重启Agent/Host。M06同PID失焦仍FAIL。下一步将Touch做显式默认关闭的候选参数并要求独立能力，不能静默加Command、替换普通点击或用内存PASS冒充目标效果。
- 实际回归1405通过/0失败/11忽略/48组，fmt、Clippy-Dwarnings、架构均0；HTML未变复用Node48。首次编译101来自EventField常量拼写，按依赖实际MOUSE_EVENT_SUB_TYPE修正，原错误保留。沿用同四角色；回滚方式为独立验证副本恢复Source488原hash；实际结果以同四角色ledger为准，绝不回滚生产树。

<!-- RWI_F186_PREARMED_LIVE_PIXELS -->
## F185–F186：独立Live连续画面闭合；分层性能保留缺口（2026-10-16）

- 复用唯一合格Host3886，不新增聊天/部署/生产服务重启。先让独立观察器存活且READY，再发新fixture、新ID、反向路径的一次5秒拖拽；并非重放F183。原生1/79/1，手势内10个canvas像素hash，主会话重算并查看3张原PNG，均完整落在保守手势时间窗内。
- 同一个观察器在Hide握手后继续采样；Resume后460ms内取得同源新渲染PNG。合并同BUILD F183小浮层、原生Hide/X和清理，M14三子例现在PASS。会话内M15仍受实际Host可观察性/导航继续采集问题影响，未外推通过。
- 固定5+5+5样本：snapshot外层墙钟中位210ms/最大457ms，input receipt173/207ms，Live read8/11ms；JSON返回字节中位175426/1808/6780。5次Safe AXPress各+1且完整前台元组不变；PNG和控制元数据保留。adapter墙钟和RPC阶段不叫Native CPU；snapshot Native计时缓存迟读已过期，input/Live没有独立Native计时，所以M16仍UNVERIFIED，不做p95或优于CUA的承诺。
- 无产品源码变化，沿用Source488/1402测试/Node48/同四角色。主会话Pillow验证最初因系统Python缺PIL退出1，改用已配置bundled Python后实际退出0，原错误保留。下一项回到M06同PID焦点缺陷：先验证显式subtype3内存/解码假设，不默加Command、不改守卫、不把内存通过当Native效果。

<!-- RWI_F183_INDEPENDENT_NATIVE_LIVE_OBSERVED -->
## F182–F183：新Host和原生小浮层实机结果（2026-10-16）

- 仅中性MCP、RWI注册revision和匹配Skill部署为bd7e35；Agent、证书、配对、Host未重启，原其余10保护项未变。唯一新验收聊天实际MCP3886/inode139122632已与安装对应，模型目录51；未要求旧主会话刷新。
- 实机198×200pt浮层、隐藏/X控件完整。真实Hide在433ms内清图，capture177保持13.6秒；真实X在342ms内停止/worker_done/清图，没有用API stop冒充。自有fixture exit0并detach，生产Agent/MCP存活。
- 仍有两项观察缺口：5秒拖拽1/79/1已完成，但像素观察晚649ms开始；Resume原生新图109ms，独立像素晚于2秒。不会把计数当像素，也不要求用户重测。后续应先准备独立观察器，再按既有授权执行不同的新场景，不是重放原输入；无需新增人工许可。
- 当前51例24通过/3失败/24未证，剩27；M14原Host gate失败归档，当前帧率用例未证。Source488的1402测试、Clippy、架构、Node48和同四角色回滚已验证，不代表完整Goal结束。

<!-- RWI_F181_INDEPENDENT_NATIVE_LIVE -->
## F181：独立原生 Live 与会话内预览分离（2026-10-16）

- 新增显式 `computer.show_native_live`：要求选定目标和预览显示器；不写入、伪造Host可见性，不随聊天切换自动隐藏。保留有界期限、会话、授权与原生停止生命周期。已有预览不自动重配或重放。
- `computer.show_live`仍为会话内模式；资源和HTML统一声明inline/fullscreen/pip，实际只请求Host声称支持的模式。不是Host画中画能力证明。
- 新增7项测试；当前工作区1402通过、11忽略、48组，fmt、Clippy-Dwarnings、架构ratchet均0；Node48另计。Clippy两项错误与gateway602行超过600门禁均保留，采用词法锁作用域、布尔简化和Live目录职责归并修复，未放宽门禁。
- 已保留旧Host身份、原生Live失败与实际像素缺口；源窗口/权限/Agent不变。当前仅候选构建，部署与实机帧、隐藏/恢复/X仍待验。继续同四角色，原始源码只在独立验证副本回滚。

<!-- RWI_F177_FOCUS_RECEIPT_ERROR_PRESENTATION -->
## 当前进展：切窗不确定结果不再包装成成功；已部署中性 MCP 修正（2026-10-16）

- **实机负例没有抹除**：F176 自有 Peer 的一次置前请求实际发出 AXFrontmost=1／AXRaise=1，原生返回 uncertain／foreground_identity_unknown，却由旧 MCP 报 isError=false。Peer 曾短暂前台，后独立读回已非前台；因此没有发送预定 pointer。系统面板仅用语义 Cancel 清理，两窗口已关闭／PID 消失，5 原请求终态释放禁重放。不是“置前无作用”或 pointer 通过。
- **最小修正**：当前 computer.focus_window 与已有 hotkey 同样显式呈现 receipt.dispatch_error；将 isError 置 true，并在缺失时补 code／message。原始 receipt、原生已进入、不确定性、请求计数和 operation_ref 保留；不改原生输入／焦点守卫，不自动重试，也不把 computer.operation 的历史错误变成本次查询失败。computer.bring_to_front 与 JS 路径继承同一处理。
- **真实协议及回归**：固定 TLS 数据 peer＋实际 Rust MCP stdio 的旧／新对照，direct、JS、bring_to_front 的错误标志 false→true，错误码 foreground_identity_unknown 可直接读；历史查询及无错控制仍 false。每轮 Prepare／Execute 各7，无新增 Native OS 输入。新增5项测试通过，workspace1395通过／11忽略／48组；fmt、workspace、全目标全特性 Clippy-Dwarnings、架构 ratchet 均0，Node48另计。测试 peer 误把 claim/release 当缓存的101、架构命令路径错误2及各自修正均保留，不改生产合同迎合错误测试。
- **部署范围**：仅安装 MCP 原子替换为 3be8bc02c432fe75513ee972088f6553b7ab4b802c4323c658bb25e3d654b1e7；候选与安装签名验证0，旧 c07476 完整备份，新进程 PID／instance／加载 inode 已核对。其余11保护项未变，Agent／Host／其他 MCP 未重启；当前会话旧连接未证刷新，不冒称加载新输出。F176期间另一个 config.toml hash 变化仅观察记录，未解析、改写或恢复该配置。
- **Live 与完整余项保留**：再次核对官方画中画说明及既有实测；组件320×344、眼睛／X和36px命中区、原图1320×1104不降质的证据仍有效，但不等同当前 Host 的实际容器或任务隐藏通过。官方页面未给出可直接照抄的精确尺寸／按钮绘制规范。本轮不要求人工切窗、展开或重启；继续新的系统面板后台 pointer、焦点冲突、普通冷悬停、层叠／跨进程面板、Chrome155后台Unicode和全工具／分范围性能。
- **可逆性与交付**：继续原四角色390项，F177仅两份Rust源码＋本状态文档；回滚／重应用只在标记验证副本，原始命令／stdout／stderr／exit与功能结果以 same-four390 事件为准。已公开仓库和现有PR1沿用，完整验收前不把旧CI冒充新代码验收，不逐步commit/push或发版；全目标仍 active。

证据：[F177协议与回归](../../outputs/validation/f177-focus-receipt-error-presentation-2026-10-16/REPORT.md)、[F176原生未发送pointer及清理](../../outputs/validation/f176-system-panel-background-pointer-2026-10-16/REPORT.md)，work/f178-focus-receipt-neutral-mcp-deploy-2026-10-16 的实际部署／新进程事件。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F174_NATIVE_DETAILS_AND_F172_HIT_EVIDENCE -->
## 当前进展：系统面板命中数据已保留；明确原生／包装层引用并部署快捷诊断入口（2026-10-16）

- **F172已自主完成并清理**：虚拟4自有PID19531／父4486／NSOpenPanel4512。Files/AXPress仅一次，初回-25204 uncertain，后只读确认打开一次，没有重试。一次fresh语义Cancel令Native completion_response=0/visible=false，父fresh解阻且Safe仍0；Close一次、两target解绑，命令0／Native PID消失，3原请求终态释放禁重放。空目录仍空，无用户文件／游戏操作，无全局键鼠或激活actor，无人工配合；初始前台未知、最后67746/window540，不声称恢复。
- **原始命中范围明确**：三次独立computer.observe均报告Cancel节点PID19531、node_window4513，同点hit PID19531／window4512／role AXSheet，非AXButton。原生报告scope为last_metadata_read，不冒称逐请求原子carrier trace或全桌面无遮挡，也不给内部4513擅自推定XPC宿主／可信窗口别名；未改Native可见性和输入守卫。
- **不是诊断数据丢失**：snapshot.details_ref保存包装层，observation_ref本来保留原始observe；此前查包装层拿不到adapter_status是引用层级误用。F174新增computer.snapshot.native_details={result_ref: observation_ref, pointer: /adapter_status}，可直接传computer.result；工具说明同时区分两层ref。沿用已有缓存，不复制原生状态、不增Native调用、截图、输入或延长引用寿命；只是历史缓存，不是当前状态或权限。
- **大小与未知值不被掩盖**：本次真实adapter_status为21,788字节；大对象仍返回既有有界children索引，再按返回子键读取，不强迫输出大段JSON。空／未知Native值保持原样，缺少缓存或状态不捏造ref；原字段／哈希／frame／坐标／守卫均保留。首个新增测试误要求UTF8分页而失败101，复核reader后改为验证原有紧凑索引合同，而非改生产API迎合测试；失败与patch匹配错误均保留。
- **真实MCP进程协议验证**：旧69944c7无native_details，新c07476d返回可直接调用引用；使用实际Rust stdio与临时固定TLS数据peer，大状态与子键读取通过，observe仍2次、无额外observe。默认文本实测新增95字节（增加一个有用引用），未虚构token／耗时降幅。此为组件／协议范围，非OS GUI或最新Host界面验收。
- **已部署且不扰动授权**：仅Host中性MCP原子替换为c07476de4691a6cf2afd0a632bb726255715aabfd130f249eb9e12ca96956dfc；候选／安装签名严格验证0，69944c7已备份。保护12项仅MCP变，其余11项、Agent47164/8c、四权限、签名／CA／密钥／配对／Host配置未变，无Agent／Codex／其他MCP重启。最终仅测试增强，release字节与已部署相同；当前会话旧MCP尚未刷新，不冒称模型已加载新字段，仍可用已有observation_ref读原生信息。
- **最终回归**：Source487数量不变，新增过滤器BASELINE0→MODIFIED5，workspace1390通过／11忽略／48组，fmt／workspace／all-targets-all-features Clippy-Dwarnings／架构ratchet全0，Node48另计。旧Native例142、双向拖拽、全局CmdTab及所有焦点／Unicode正负例保持各自范围；并非全工具／全应用通过。
- **完整计划继续**：下一项预设独立系统面板view坐标pointer取消与前台影响，不拿语义成功当pointer成功；继续普通冷悬停、前后台冲突、隐藏／层叠、颜色／字体／跨进程面板、Chrome155后台UTF16原13→5、完整工具和分范围耗时。Live组件320px／眼睛与X及Node48保留，真实新Host像素／容器／模式和严格任务隐藏仍未验明，不以偏好inline、旧卡或协议成功替代。
- **同四角色／交付**：沿用390项及全局82存在／308缺席，回滚只在标记副本，保留137/142/137/142与runtime字段无/有/无/有等原结果；本次0/5/0与功能级ref回滚以same-four390结果为准。仍用现有公开仓库／PR1，HEAD d7501e1的旧CI成功不覆盖本轮新代码；本轮不逐步commit/push、不触发新Action、tag或release，全目标active。

证据：[F172原图与原始命中](../../outputs/validation/f172-file-panel-hit-provider-native-2026-10-16/REPORT.md)，work/f174-snapshot-native-details-ref-2026-10-16与work/f175-native-details-neutral-mcp-deploy-2026-10-16的逐命令stdout/stderr/exit、Source487清单、实际MCP协议和保护项。新PNG仅本地、不入Git。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F170_VISIBILITY_SCOPE_BOUNDARY -->
## 当前补充：先核对命中／遮挡事实，不由窗口截图或语义动作推定可见性错误（2026-10-16）

- **收窄F169的“缺陷／矛盾”措辞**：Cancel标visible=false/occluded=true、窗口PNG显示该按钮、AXPress取消成功三项都是真实记录，但窗口截图不证明桌面无遮挡，语义动作成功也不证明鼠标命中。当前尚未证明Native可见性标签错误，不把“画面里看得到”直接当输入／遮挡真值；不降低守卫、不改Native源码／Agent。
- **下一步**：新分配独立虚拟屏专用case，开系统面板后立即保存原始hit-provider/owner/window/geometry，再独立核对遮挡、取消／清理；不预设是异步provider或真实覆盖。旧details_ref已过期且原生操作不重放，旧PNG／响应／计数／失败均保留。
- **已完成保持**：F165真实全局CmdTab与Native拒绝、F169一次打开／取消／父窗解阻及清理、F168的adapter_runtime.pid/instance/version、F171安装69944c7及独立实际进程核验。Source487回归1385/11忽略、Node48、同四角色390的新增过滤器B/M/R/reapply 0/1/0/1及exit全0、原hash恢复、全局82/308严格重建均已实际通过。当前Host旧MCP仍未刷新；Live紧凑组件的320px不冒称本会话实际容器验收。
- **无需人工参与**：不要求用户切窗／展开／重启；继续完整Native／多窗口／面板／后台／Unicode／Live及性能计划，而非以单项或文档纠偏收尾。Agent／权限／签名／配对／Host设置不变；本轮不新commit/push。

证据：[可见性范围纠正](../../outputs/validation/f170-file-panel-visibility-diagnostics-2026-10-16/REPORT.md)，原F169证据完整保留。下方F168说明及其“待修”措辞按当时记录阅读，以本补充的证据范围为准。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F168_RUNTIME_PROVENANCE_AND_F169_SYSTEM_PANEL -->
## 当前进展：区分已部署／实际运行的 MCP；系统文件面板自主取消通过，可见性标记待修（2026-10-16）

- **本轮无需人工配合**：只操作虚拟4上的专用Rust窗口；未操作游戏／文档，未请求切窗、展开、重启、密码或权限。源仍为本仓库，Agent8c2d9f8f／PID47164及四权限、签名／CA／密钥／配对／Host设置不变。仅Host中性MCP原子替换为69944c7，旧安装9eb完整备份；不杀其他会话，也没有重启Agent或Codex。
- **F165全局切窗实机已验**：真正加载的typed computer.hotkey(cmd+tab)只发一次4个平衡事件，独立前台Peer98498/4366→Target98506/4368；即时ACK未冒称切换成功。旧frame被unknown_frame拒绝；旧前台被Native foreground_changed拒绝，均未进入输入，随后独立新语义正例计数1。两窗关闭/PID消失，8原请求终态／释放／禁重放，前后台完整元组恢复原样。仍保留旧MCP把后者错误藏在receipt且isError=false的负例。
- **F166/F167版本误判纠正**：唯一0-Native-call诊断worker2226的父78256绑定到本会话实际MCP；父加载inode138372082，部署文件inode138895599，不因路径相同就算相同映像，父旧SHA仍未知。worker已reset并独立确认消失。隔离新9eb进程4623实际加载部署inode，对已关闭自有Peer身份的预定负例返回isError=true/foreground_changed/native_dispatch_entered=false，0输入、lease释放、原请求终态禁重放、进程0；这不等于刷新当前Host连接。
- **F168/F171最小输出补齐并已部署**：computer.targets新增adapter_runtime.pid/instance/version，表示实际服务适配器进程／连接，不是设备Agent，不是当前路径文件的hash、代码版本证明或权限授予。默认无设备可启动；克隆保持instance，新连接不同，computer.result保留完整字段。release69944c7的候选及安装新进程都独立用ps/lsof核对PID/父链/加载inode；49工具、v5资源和v1–v4别名保持，0 Native RPC／presence／截图／输入。当前加载Host读回尚无新字段，故未宣称它已刷新；不绕过Native Codex UI拒绝，也不在睡眠期间要求用户重启。
- **F169真实系统文件面板**：新自有PID7858／父4409，NSOpenPanel4423是同PID、own-parent sheet，Native CG owner与虚拟屏4均独立确认。一次Files/AXPress先返回-25204 uncertain，后续只读确认实际打开1次，没有重试／换路线。父blocked=true/ready=false；精确独立绑定面板后只点一次Cancel，Native completion_response=0/visible=false，发现仅父窗。fresh父解阻，独立Safe正例1；关闭/解绑/PID消失，4原请求终态释放禁重放，空测试目录仍空，没有打开或保存用户文件。系统文件框架曾令本测试应用成为前台，最终与初始前台不同，不冒充后台保焦点或自动恢复。
- **F169新缺陷不抹除**：原PNG里Cancel清晰可见，但snapshot把它标成visible=false/occluded=true；同控件fresh AXPress实际取消成功。下一项先取得原生hit-provider诊断，再修正“hit不匹配即遮挡”的信息表达，不能凭截图放松输入身份／焦点守卫。事后原details_ref已过期，未重放输入来重建。普通冷悬停、颜色／字体／跨进程面板、隐藏／层叠、Chrome155后台UTF16原13→5、完整工具／分范围耗时仍继续。
- **Live小窗沿用、不过度声称**：已有320px紧凑容器、眼睛隐藏／恢复和X关闭、36×36命中区、名称／提示／键盘焦点及原PNG质量；隔离浏览器320×344与Node48通过。公开资料没有给出可据以声称1:1的Codex浮层像素规范；新版实际Host像素／容器／模式仍未知，F146另一个新任务v5的导航后仍采集负例不因本任务旧MCP发现而改写。没有把声明inline或独立组件截图当真实Host验收。
- **当前回归**：Source487数量不变，仅MCP源／测试3文件改动；新增过滤器BASELINE0→MODIFIED1，实际编译stdio进程PID字段核对通过。最终fmt/workspace/all-targets-all-features-Clippy-Dwarnings/架构ratchet均0，workspace1385通过/11忽略/48组；Node48单独0，既有Native例142为独立保留范围。架构首版636>600错误及错误--lib命令101均保留；测试移入已有result_tests后600行门禁恢复，不抬高上限。
- **同四角色与交付边界**：仍390项（全局82存在／308缺席），夹具B/M/R/reapply 137/142/137/142、新开关1/0/1/0等已观测历史保留；本轮代码和说明的独立副本回滚、严格patch复建与重新应用详见同目录ROLE_RESULT，不回滚Root／MODIFIED_FILE。已有4条合理提交、公开仓库／PR1和HEAD d7501e1的macOS+Windows非桌面CI成功保留；本轮不逐步commit/push，不拿旧CI替代新源码的本机验证。UIOS旧Windows合同仍未就绪，全目标active。

证据：[全局切窗](../../outputs/validation/f165-current-loaded-global-commandtab-2026-10-16/REPORT.md)、[运行映像溯源](../../outputs/validation/f166-loaded-mcp-provenance-audit-2026-10-16/REPORT.md)、[独立新版拒绝](../../outputs/validation/f167-fresh-mcp-stale-foreground-negative-2026-10-16/REPORT.md)、[系统文件面板原图与结果](../../outputs/validation/f169-current-system-file-panel-2026-10-16/REPORT.md)。work/f168-adapter-runtime-identity-2026-10-16与work/f171-adapter-runtime-mcp-deploy-2026-10-16保留每命令stdout/stderr/exit、Source487、同四角色及实际进程协议证据。新PNG仅本地验收不入Git。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F164_CURRENT_MODAL_AND_FOCUS_CONTRAST -->
## 当前进展：普通模态窗通过；AX语义正例与三组pointer保焦点反证已完成（2026-10-16）

- **当前组合**：Agent8c2d9f8f／PID47164、安装MCP9ebfc1；Source487代码未改。4条合理拆分提交及一次正常push、[公开仓库](https://github.com/DestroyedTeam/RealWorldInteraction)／[PR1](https://github.com/DestroyedTeam/RealWorldInteraction/pull/1)、HEAD d7501e1的macOS+Windows非桌面CI成功保留；本轮验收说明本地续写，不每步commit/push，无tag／release／自动合并。
- **F163普通模态窗当前实机通过**：虚拟屏4自有PID85844，父窗4284／sheet4296；一次Open、精确独立绑定、sheet safe1、Close1。弹窗期间旧父控件checked_precondition_changed，native_dispatch_entered=false／native_input_dispatched=false，父safe保持0；fresh父blocked=true／mutation_ready=false。关sheet后发现仅父窗、解绑sheet，fresh父恢复ready，另一个新Safe请求令父count1；全程只用typed AXPress，无全局键鼠／前台激活或Live start。
- **F163错误／边界不抹除**：初次attach的catalog_expired实际保留，新的只读discovery紧接attach成功，未重放输入；初次AXWindows -25204与exact AXFocusedWindow别名恢复仍可见。AX覆盖partial。这仅证明普通同PID自有文档sheet，不是全部OS／跨进程／secure desktop。开始完整前台未知、末尾11924/window421，不声称恢复；父窗关闭、包装命令0、Native PID不存在／发现空／解绑，6原请求含负例均终态／释放／禁重放。
- **F164四项预设比较均实际执行**：新自有PID89257，主窗4328／普通兄弟窗4329，虚拟屏4；每lane单独显式准备兄弟前台、独立完整元组、fresh主snapshot、一次新请求，再Native state／新snapshot／targets读回。先落盘再判断，修正F160编排丢原返回的问题；F160原4lane=0、request_unknown及未知原因仍保留，不回写通过。
- **语义正例**：主窗按钮AXPress使Safe+1、无mouse callback，前后OS完整元组均兄弟4329，主Key=false／兄弟true。只是这个provider的语义动作和采样前后结果，非通用canvas替代或连续原子保焦点证明。
- **pointer反证**：请求public NSEvent+PID、NSEvent+SkyLight、Quartz+SkyLight三个显式lane，每项精确主窗收到一对down/up、flags全0、无orphan；每项OS window4329→4328、主Key false→true、兄弟true→false。没有自动加Command、activate／defocus／restore或换路线重放。requested_delivery／capability不是Native carrier trace，最终post-API没有逐请求独立记录，故称“请求路线与实际接收／焦点结果”，不作跨API或所有应用性能结论；单换NSEvent尚无保焦点正例。
- **自主结束**：F164两窗各Close一次，包装命令0、Native PID不存在／发现空／解绑；10原请求终态／释放／禁重放，原前台完整元组67746/window540恢复。两轮均不触碰游戏／用户文档，不要求人工配合；Agent、安装MCP、四权限、签名／CA／配对／Host设置及保护12项不变，Native raw waitpid仍未单独取得。
- **完整余项继续**：下一项是loaded computer.hotkey的真实全局CmdTab及过期前台／旧frame防护，随后当前系统面板／隐藏／层叠、普通冷悬停、Chrome155后台13→5、完整工具及分范围性能。Live紧凑组件320×344、原PNG与Node48可逆性保留，但v5实际Host像素／模式／容器尺寸未知、自动随任务隐藏负例未通过；不以CI、旧组合或fixture正例替代，全目标active。
- **同四角色／回滚**：Source487、390项（82原存在／308原缺席）；保留workspace1384／11忽略、example142、Node48各自范围及fmt/workspace/all-features-all-targets clippy-Dwarnings/架构0、F161 offscreen12只内存构造。夹具B/M/R/reapply 137/142/137/142、新开关1/0/1/0；本次仅当前说明与原始证据，独立副本原hash恢复并严格patch重建。UIOS旧Windows合同仍未就绪，末尾实跑release-check/report，不冒称正式UI release通过。

证据：[F163原图与普通模态路由](../../outputs/validation/f163-current-owned-modal-routing-2026-10-16/REPORT.md)、[F164四项比较与边界](../../outputs/validation/f164-current-same-pid-delivery-comparison-2026-10-16/REPORT.md)；两work目录的NATIVE_RESULT、MCP_EVIDENCE、逐阶段Native state、IMAGE_MANIFEST和逐命令stdout/stderr/exit。所有新PNG均原始响应，仅本地验收不入Git。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F162_BIDIRECTIONAL_CURRENT_AND_SAME_PID_FOCUS_NEGATIVE -->
## 当前进展：新版双向执行中切窗通过；同PID后台保焦点反证保留（2026-10-16）

- **已交付**：4条合理拆分提交一次正常push，公开[仓库](https://github.com/DestroyedTeam/RealWorldInteraction)／[PR1](https://github.com/DestroyedTeam/RealWorldInteraction/pull/1)仍沿用；新HEAD `d7501e1` 的[macOS+Windows非桌面CI](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38854781484)completed/success。本轮后续验收说明留在本地，不每个步骤再commit／push；无tag、release或自动合并。
- **当前组合双向实机**：Agent8c2d9f8f／安装MCP9ebfc1；F157后台→前台、F158前台→后台，各全新虚拟屏4自有pair，各一次5秒typed RWI addressed drag、独立Rust合成CmdTab。均down1/move78/up1/completed1，无orphan，真实view映射与received windowPoint起终点一致；F158在down后1643ms／序号25变后台，up仍收到，Peer未收到drag。
- **事件边界**：不是物理用户或loaded computer.hotkey工具验收。F158 outer5251ms、received发送时戳跨度4990.178ms／最大gap123.674ms；80条mouse接收无丢弃，但dispatch_probe丢34，不能推断全生产采样或CPU/速度优越。两pair分别关闭／PID不存在／发现空／解绑，原完整前台元组恢复；每项原durable请求终态／释放／禁重放。
- **F159同PID多窗混合结果**：独立固定绑定4232/4233（PID80071）；foreground_system给非前台主窗，虽PID相同仍foreground_scope_mismatch，rejected_before_dispatch、native_dispatch_entered=false、夹具计数未变，防护通过。另一个预设后台500ms drag确实1/8/1/1、无orphan，但OS前台window4233→4232，主key false→true、兄弟true→false；**保焦点未通过**，不以PID未变冒充前台不变，未自动恢复或重放。
- **F160未伪造结果**：新pair82058/4265/4266已启动；首个前台准备便捷工具isError，编排先抛错丢原始返回，错误单列；原request查询request_unknown，不据此推断无影响。独立当前前台随后为null，确切原因未证；4预设比较lane实际0项，未绕过守卫。只关闭自有两窗并核对进程0／PID不存在／解绑；最终前台null，**不声称已恢复**。用户无需配合，无新授权／唤醒／全局输入。
- **安全继续与既有研究**：复核旧50仓库／150正文中的相关原文及SHA、Apple官方mousedown/key-window契约；现有公开NSEvent＋PID与显式SkyLight click均不承诺target-state不变，不能盲加Command改变普通输入语义。F161实际12项offscreen构造／路由测试0；仅内存构造，不是4路线Native保焦点比较。编排pending-event stdout KeyError的退出1和改用get的退出0均保留，未重跑测试或Native输入。
- **Live与完整余项**：紧凑组件浏览器320×344／PNG1320×1104、Node48及v5可逆性保留；实际v5 Host像素／模式／容器大小未知，任务导航后仍采集的负例未修好。还要新的保焦点路线比较、当前modal/system/hidden/stack、普通冷悬停、Chrome155后台13→5、完整工具／分范围性能；不以CI／旧组合／NSView13/13替代，全目标active。
- **同四角色与范围**：Source487代码未变；保留workspace1384／11忽略、example142、Node48各自范围及fmt/workspace/all-targets-all-features clippy-Dwarnings/架构全0。夹具B/M/R/reapply为137/142/137/142，新开关1/0/1/0，独立副本原hash恢复；390项（82存在／308缺席）rollback及严格patch重建。Agent47164、安装MCP、四权限、签名／CA／配对／Host设置不变；没有Live start。UIOS旧Windows合同release-check/report各1，direction/package/handoff/implementation绑定、parity/fidelity/human未就绪，不作UIOS release通过。

证据：[F158原图](../../outputs/validation/f158-current-foreground-to-background-commandtab-2026-10-16/REPORT.md)、[F159焦点反证](../../outputs/validation/f159-current-same-pid-sibling-foreground-guard-2026-10-16/REPORT.md)、[F160未执行边界](../../outputs/validation/f160-current-same-pid-delivery-comparison-2026-10-16/REPORT.md)；各work同名NATIVE_RESULT、MCP_EVIDENCE、逐命令stdout/stderr/status与F161 RESULT。原图仅本地验收，不随Git发布。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F157_CURRENT_COMBINATION_BG_DRAG_ACCEPTED -->
## 当前进展：新版后台→前台拖拽实机通过；四条提交已推送且新HEAD的CI成功（2026-10-16）

- **本批交付**：API私有Host绑定 `5c6d2c2`、紧凑Live `fea014c`、原生文字诊断 `a98060a`、证据文档 `d7501e1`，一次正常push到[既有公开PR1](https://github.com/DestroyedTeam/RealWorldInteraction/pull/1)，远程HEAD独立核对一致；[新HEAD的Root workspace checks](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38854781484)实际completed/success。不是tag／release／自动合并，也不是全Native目标完成。
- **当前组合的新实机**：Agent8c2d9f8f／安装MCP9ebfc1，虚拟屏4全新Peer71998/window4162与Target72008/window4166；typed RWI一次请求5秒后台拖拽。独立Rust actor在第一实际down后1501ms只发一次合成Command+Tab，记录序号25／1641ms时目标转前台，后续仍收到move/up；down1/move78/up1/completed1，无orphan，完整蓝线及Native windowPoint与真实view映射的起终点一致。
- **边界与耗时**：这是独立合成actor，不是物理用户或loaded computer.hotkey工具的验收。80条已接收mouse记录无丢弃、pointer flags全0；dispatch_probe另丢34条，生产端计数／全采样保真仍未证。外层await5232ms，NSEvent发送时间戳跨度4984.887ms、最大间隔127.924ms，不是CPU或与旧77move样本的性能优劣证明。
- **自主清理**：两窗口各一次AXPress关闭，两个包装命令0、Native PID均不存在、发现空、解绑；5原请求终态／释放／禁重放，原OS前台完整元组恢复PID67746/window540。未操作原用户应用／文档，未重启Agent或改安装、四权限、签名／CA／配对／Host设置；没有Live start。Native raw waitpid未单独观察，包装PID不等于Native PID。
- **旧证据不消失**：F156从实际旧RWI响应确认F71/F75/F54/F55使用dc4e9c72及旧MCP／二进制；旧双向拖拽、modal guard和系统面板正／负例保留，但不自动等同当前8c/9eb组合通过。F153自有NSTextView文字13/13、72回调保留，不是Chrome修复。
- **范围与可逆性**：Root Source487；workspace1384通过／11忽略、显式receiver example142、Node48分别统计，fmt／workspace／all-targets/all-features clippy-Dwarnings／架构均0。同四角色390项（82原存在／308原缺席），夹具137→142→137→142与新开关1→0→1→0、独立副本原hash恢复／严格重建保持；本次只追加验收及当前说明，不重复发布每个步骤。
- **下一步仍是完整计划**：当前组合的前台→后台反向与前台冲突／同PID多窗、模态／系统／隐藏／层叠；普通冷悬停、Chrome155后台13→5、完整工具／分范围性能继续。Live v5实际Host像素／模式未知、任务导航后仍采集仍未通过，不能拿紧凑浏览器或CI代替。用户无需配合，全目标active。

证据：[F157按时间原图与结果](../../outputs/validation/f157-current-background-to-foreground-commandtab-2026-10-16/REPORT.md)、`work/f157-current-background-to-foreground-commandtab-2026-10-16/NATIVE_RESULT.json`、`ENDPOINT_GEOMETRY_CHECK.json`；[F153文字链](../../outputs/validation/f153-native-text-client-trace-acceptance-2026-10-16/REPORT.md)；Git/CI原事件在`work/f155-verified-feature-batch-pr-2026-10-16/`。原图仅本地验收，不随Git发布。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F154_NATIVE_TEXT_CLIENT_CHAIN_CURRENT -->
## 当前进展：后台原生文字回调链已实测；Chrome 与 Live 余项未冒称通过（2026-10-16）

- **新增实现**：Rust 专用夹具的 `--text-client-trace` 默认关闭，只为自己同一窗口／非安全字段提供 public NSTextView field editor；记录 keyDown、interpretKeyEvents、insertText、keyUp、marked／command 的进入退出，保留 superclass 一次调用。256条／64 UTF16 有界、溢出／未知保留，无 swizzle、跨进程注入、输入上下文激活或文字补写；NSRange 特性仅 dev-dependency。
- **离线及回滚**：显式接收器 example 137→142→137→142；同 check-only 输入新开关拒绝1→接受0→拒绝1→接受0，不创建GUI。Source485原hash及新路径缺席在独立副本恢复，再重建Source487；同四角色390项（82原存在／308原缺席）回滚、严格patch重建及Root/M防误回滚均通过。workspace 1,384通过／11忽略与 example142是不同范围，不能把5新增例加进workspace计数；Node48，fmt／workspace／全特性全目标Clippy-Dwarnings／架构均0。
- **真实后台结果**：虚拟屏4自有PID58980/window3906，一次本地AX焦点＋一次新键盘载荷 `后🙂𝄞 é👩‍💻`。新AX快照、自有字段值均13/13 UTF16、9次变更；72条原生回调构成9组完整按下→解释→插入→松开，缓冲丢弃／越界忽略／observer panic均0。9次keyup字符实际为a，未改写或据此盲换默认构造器；不是Chrome根因证明。
- **前后台边界**：所有录下的回调window_key/main=false、firstResponder匹配，开始／结束OS前台完整元组仍PID767/window3873；环境变化记录未见目标成为OS前台。但AppKit isActive由false变true，故不声称全部应用内部激活状态不变；采样也不是原子、连续无遗漏的证明。field_editor_requests包含框架及诊断查询，不是325次焦点／输入尝试。
- **安全结束**：仅一次自有Close/AXPress；命令退出0、状态closed无error、PID不存在、精确发现空、解绑；3原请求均终态／释放／禁重放。RTK命令PID58979与Native PID58980分别记录，未独立取得Native waitpid。核验器首轮PID混淆及环境对象形状错误均保留，修正后新核验命令0，未重放输入。Agent47164／8c2d9f8f、安装MCP、四权限、证书／CA／配对／Host设置不变。
- **完整目标未缩减**：Chrome155后台原13→5仍未修；当前新原生夹具正例不等于任意输入客户端可用。Live紧凑组件浏览器320×344、PNG1320×1104及v5可逆性保留，但F146实际Host像素／模式未知、任务导航后仍采集，未通过。本轮没有Live start；双向Command+Tab拖拽旧窄范围通过，冲突／模态／系统／隐藏／层叠、普通冷悬停与完整工具／耗时矩阵继续。
- **交付批次**：本批沿用公开仓库和PR1，按Host-only安全入口／紧凑Live／原生诊断／证据文档合理分开提交；实际Git提交与正常push以本轮命令记录为准，不用旧HEAD的CI替代新HEAD检查，不额外发布tag／release或自动合并。全目标仍active，无需人工配合。

证据：[F153按时间实测与本地原图](../../outputs/validation/f153-native-text-client-trace-acceptance-2026-10-16/REPORT.md)；`work/f153-native-text-client-trace-acceptance-2026-10-16/NATIVE_RESULT.json`、`FINAL_TEXT_CLIENT_TRACE.json`；`work/f152-native-text-client-trace-2026-10-16/same-four-roles390/ROLE_RESULT.json`。原四绝对角色路径与旧正／负例继续沿用。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F149_COMPACT_LIVE_V5_AND_FULL_GOAL_CURRENT -->
## 当前进展：Live 紧凑版已部署；新版 Host 显示与任务隐藏未通过（2026-10-16）

- **用户反馈落实**：沿用既有风格缩至 320px 容器，合并控制条；隐藏／恢复改为眼睛图标、关闭为 X，保留按钮名称、提示、键盘焦点和 36×36 命中区。不新增大块磨砂背景，原 PNG 细节不降级。
- **真实浏览器结果**：同一自有 1320×1104 PNG、同一隔离页面，旧框约 816×453，新框 320×344；图片显示约 286.95×240。隐藏后清图、恢复后解码、关闭后清图并禁用按钮均实际验证。这不是 Codex 容器尺寸或 Computer Use 外观等价证明。
- **部署及可逆性**：F145 仅替换 Host 中性 MCP，安装 hash `9ebfc1d52c72c0dfed80ef05a9a0ecea946d9053d90b19e09d5c4ab56a51e36b`；候选／安装协议检查全部退出 0。资源 v4→v5→v4→v5、Node 39→48→39→48；Source485 副本恢复原 hash、全387角色回滚／严格补丁重建及 Root/M 防误回滚检查通过。Rust 1,384 通过、11 忽略，fmt／workspace／全特性 Clippy／架构均 0。
- **本轮 Host 实机不报通过**：F146 新任务真实加载 v5，省略显示器只启动一次。当前 MCP Apps 列表两次为空，未观察到新版实际像素、容器尺寸、眼睛／X 或实际显示模式；不能由偏好 inline 推断实际 inline。公开导航离开后帧数 24→59→63，`presentation_suspended=false`，严格活跃任务身份也未证实；保留此负例。
- **安全清理**：Live 原生停止／worker_done、无原生预览窗，专用源窗口一次 AXPress 后真实退出 0、PID 消失、解绑；停采 API 清理不冒充用户点击 X 验收。Agent47164／8c2d9f8f、四权限、原前台11924/window421及证书／CA／配对／Host设置未变，不需要人工切窗、重启或重新授权。
- **完整计划未缩减**：F147 复开双向5秒拖拽及 Unicode 原始证据：受控合成 Command+Tab 两方向窄范围通过，非物理人工或全采样保真。Chrome155.0.8059.84 后台键盘同载荷仍 13→5 UTF16，独立 AXValue13/13不是键盘修复；继续接收链诊断，不静默改用剪贴板／AXValue／前台激活。冷悬停、冲突、模态／系统／隐藏／层叠与全工具／分范围性能矩阵仍未全部完成。
- **Git**：公开仓库及 PR1 仍 OPEN，上一批 HEAD `5441d3d518666b842e73a45ca0762b1c54f62efa` 的 CI 成功不覆盖本轮未提交改动；按功能验收里程碑合理拆分后正常推送，不逐次触发 Action。全目标仍 active。

证据：[紧凑布局实测](../../outputs/validation/f144-compact-live-ui-2026-10-16/BROWSER_BEFORE_AFTER.json)、[新版 Host 实测](../../outputs/validation/f146-fresh-host-compact-live-v5-2026-10-16/REPORT.md)、[完整目标审计](../../outputs/validation/f147-full-mac-goal-audit-2026-10-16/REPORT.md)。原四角色与所有旧正／负例继续沿用。

--- 以下历史按当时状态保留；旧“当前”标题不代表本轮结果 ---

<!-- RWI_F135_ACTUAL_HOST_DEFAULT_LIVE_ACCEPTED -->

<!-- RWI_F141_HOST_ONLY_LIVE_AUTO_ACCEPTED -->
## 当前进展：会话内 Live 已自动验收；任务切换隐藏与容器大小仍待修

- **实现与部署**：`computer.show_live` 可省略 `options.display`，由适配器创建不可伪造的 Host-only 绑定；显式显示器仍保留原生预览路径。真实 MCP schema 基线／修改／回滚／重建为必填／可省略／必填／可省略，网关测试 244／253／244／253。完整 Rust 回归 1,384 通过、11 忽略，Live 前端 39 通过；fmt、workspace tests、全特性 clippy 与架构检查均退出 0。
- **无需人工的实机结果**：F140 新会话只启动一次 Live（`live:8`），虚拟屏专用窗口 PID13974／3723 的缓存 PNG 真实解码为 1320×1104，显示矩形约 286.95×240。隐藏、同 session 恢复、关闭均有 DOM 与独立 Native 状态对照；全程未创建 Native 预览窗口。源窗口另经一次已确认 AXPress 退出 0，原前台完整身份保持不变；未操作游戏、现有文档或权限。
- **不能报通过的项目**：公开导航离开约 3 秒时 `presentation_suspended=false`，离开时 DOM 观察超时；严格 Host 活跃任务 ID 与自动切换隐藏仍未验。精确 Host 图片序号、Native PNG 缓存字节清零也未直接读回。报告保留失败参数与原始错误，不以输入回执代替结果。
- **仍需缩小的部分**：真实会话内图片虽已限宽高，Host 容器仍有大面积留白；不能据此声称整个 Live 窗口已缩小或样式已对齐 Computer Use。下一步继续紧凑控制条、隐藏／关闭图标与 Host 可用显示模式的实现和验收。[MCP Apps 的显示模式由 Host 最终决定](https://apps.extensions.modelcontextprotocol.io/api/classes/app.App.html)；[AppKit 提供独立非激活面板与窗口样式选项](https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/utilitywindow)，不能把 API 声明当成本机支持或视觉等价的证明。
- **接续可读性**：修正 macOS Skill 的旧“控制卡没有图像”和“所有 show_live 都要求显示器”指引，明确两种呈现、真实 schema、私有字段禁止伪造及未验隐私边界。此修正不替代全量前后台／Unicode／悬停／模态与系统窗矩阵。
- **Git**：上一批三条逻辑提交已在现有公开 PR1 推送；HEAD `5441d3d518666b842e73a45ca0762b1c54f62efa` 的 [CI 已完成成功](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38844485352)。本轮新功能先保留本地，待下一批功能验收后合理拆分提交；不额外逐轮触发 Action。完整项目目标仍 active，不需要用户手工配合。

证据：`outputs/validation/f140-host-only-live-auto-acceptance-2026-10-16/REPORT.md`；`work/f140-host-only-live-auto-acceptance-2026-10-16/PARENT_VERIFICATION_RESULT.json`；原四角色与原有基线／回滚证据继续沿用。

## 当前进度：默认会话内 Live 真正出图及隐藏/恢复/关闭已实机通过（2026-10-16）

- **F132 已部署、F133 非只看安装**：PNG-data中性MCP安装hash `871c559d75f9f7cb97d550907c22f540ee5262f4cb10b01ebe7c9c5c411bfcea`，候选/安装协议全0。新项目会话真实DOM图片natural1320×1104、data:image/png;base64、可见，实际显示框286.953125×240pt；原始JPEG逐份核验。默认模式原生小浮层及会话内图同时正常，不再是空图片节点或只控制卡。Agent47164/8c2d9f8f…和四项权限、证书/CA/私钥/Host设置未改。
- **F133/F134 原证据交叉核对**：同一`live:7`、虚拟屏4自有PID94543/window3642，卡片隐藏后DOM src移除/0×0/hidden，原生presentation_suspended且清图；恢复后新图1320×1104、同源身份且原生出图；关闭后stopped/worker_done、两端清图。不是把从未显示图的空状态当清除成功。F134实际验证器退出0，进一步读取RWI原始状态、DOM文件、4份未改JPEG和原operation的terminal/resources_released/replay_allowed=false。
- **自主清理**：自有夹具Close/AXPress只发一次，业务点击/文本/滚动/拖拽计数全0；真实退出0、PID不存在、目标解绑，原前台11924/window421完整身份未变。所有本轮观察已停止，不依赖人工展开、切窗、重启或授权。
- **修复和可逆性边界**：F129 decode_png/rpc_0原负例保留，F130同原PNG的真实限制性CSP对照保留，未伪称读取了Codex实际CSP头。F131只改PNG本地来源为标准允许的data，不放宽CSP、无网络域/权限或输入/截屏回退；DOMException0不再冒称RPC错误。同一冻结组件策略BASELINE无图→MODIFIED有图→副本ROLLBACK无图→重新应用有图，组件36/39/36/39；Source484即时旧hash全部恢复、永久386项回滚/严格补丁重建通过。最新完整Rust1375通过/11忽略，fmt/workspace/全目标全特性Clippy-Dwarnings/架构均0。
- **不跳过剩余范围**：host_image_only原生能力虽已广告，但当前模型typed schema没有公开选择项，本轮未试、不是Native拒绝；不能暴露或伪造内部host_view_id来绕过。下一轮补安全的Host组件展示选择并验无原生浮层，再做真实公开任务导航路径的自动隐藏/恢复；Host PiP/控件样式仍待证据。后台非BMP/IME、普通冷悬停、前台冲突、模态/系统/隐藏/层叠矩阵、完整MCP输出/耗时不被本项替代，全Mac目标仍未完成。
- **Git里程碑**：默认Live功能已达到源码/可逆/部署/实机正例闭环，准备将独立夹具、Live功能、文档证据合理拆成一批commit，经既有公开PR1正常推送一次；不逐对话提交，不推原始截图/二进制/本机配置/密钥，不把推送作为全目标结束。

[F133真实会话内图与四步原截图](../../outputs/validation/f133-fresh-host-png-data-live-acceptance-2026-10-16/REPORT.md)；原始数据：`work/f133-fresh-host-png-data-live-acceptance-2026-10-16/RESULT.json`、`MCP_EVIDENCE.json`；F134核验：`work/f134-png-data-native-evidence-verification-2026-10-16/NATIVE_LEDGER_CROSSCHECK.json`。

--- 以下历史按当时状态保留 ---

<!-- RWI_F131_DATA_PNG_CSP_CURRENT -->
## 当前进度：真实图片解码负例已定位，移除 Blob 依赖的修正已进入回归（2026-10-16）

- **F128/F129 已真实部署与验收**：仅替换中性MCP，候选/安装后真实进程协议全通过；Agent47164、四项权限及证书/CA/私钥/Host设置未改。新项目验收会话实际读到`data-error-stage=decode_png`、`data-error-code=rpc_0`，初始及恢复均未出图；这证明不是只缺一个图片DOM节点，也不把数字0冒称真实RPC失败。自有PID85304/window对应夹具已一次AXPress关闭、退出0、解绑、Live停止清图，原前台未变。
- **F130 同图真实浏览器对照**：使用F125已关闭的专用窗口原PNG，SHA256 `4d5ab96d30ea9ec48d9e312ca1c5ec1dddf605620072529e62581495badbdd2b`，按MCP Apps稳定规范默认`img-src self data:`，Blob实际触发img-src阻止、EncodingError/code0；同PNG以data来源正常解码1320×1104。测试为一次性Rust HTTP服务和后台本地页面，没有新截屏、键鼠或MCP输入；服务退出0、测试标签关闭。**这是隔离浏览器因果对照，并非已读取Codex真实CSP头；F129根因不据此伪称直接证实。**
- **F131 最小修正**：`readImage/clearImages`以固定`data:image/png;base64,`承载已经验证且有界的同一PNG，移除Blob/object-URL依赖，不增加CSP网络域/权限、不重编码/裁剪/截屏，也不是失败后运行时切换输入通路。保留只读app-only能力、真实可见性、独立序号/游标、单RPC/解码、2048px/4MiB边界和隐藏/关闭/过期/换cap清图；释放当前和待解码来源引用。DOMException数字code只在真正RPC阶段才标RPC，解码code0正确报decode_failed。
- **F131 实际组件回归**：原36项语义门控/清图/迟到响应/诊断测试保留，运输相关断言改为无Blob注册、精确PNG数据及来源释放，另加3项限制性CSP和错误分类测试，39项已通过。同一冻结组件策略输入：BASELINE不出图、decode_png/rpc_0→MODIFIED出图/data且无错误；这是带F130真实浏览器策略证据的离线组件检查，不代替新版本真正Host复验。继续完整Rust回归、同四角色真实回滚/重建、MCP-only部署和独立实机复验。
- **完整目标不缩减**：实际Host内联像素及隐藏/恢复/关闭仍需新版本正例；任务切换/Host PiP/控件样式、后台非BMP/IME、普通冷悬停、前台冲突及模态/系统/隐藏/层叠矩阵、MCP输出/实际耗时继续。已有F119/F120原生错误恢复、Cmd+Tab/拖拽历史结果保留；不重放旧输入，不要求休息中的用户参与，不因一次修复或commit停工。

[F129真实错误与清理报告](../../outputs/validation/f129-fresh-host-image-diagnostic-acceptance-2026-10-16/REPORT.md)；[F130同图策略对照和原截图](../../outputs/validation/f130-restrictive-csp-image-repro-2026-10-16/REPORT.md)。仓库仍使用既有公开PR1；本批新夹具/Live修正/证据待功能里程碑合理拆分提交，不逐对话push。

--- 以下历史按当时状态保留 ---

<!-- RWI_F127_INLINE_IMAGE_DIAGNOSTIC_CURRENT -->
## 当前进度：新会话加载成功，但会话内图片失败；安全错误阶段修正中（2026-10-16）

- **F125 实机已完成，不算图片通过**：独立项目会话实际加载v4及“会话内预览”，DOM确有1个图片节点，但初始及恢复后均0×0、hidden、无src。原生源图1320×1104、浮层198×200pt正常；隐藏清图、关闭停止worker均有回读，但不能把“原本就没图”当已显示图移除的证明。恢复只确认原生浮层恢复，会话内新图失败。Host PiP和严格任务切换绑定未验。
- **F125 自主清理闭环**：自有PID74653/window3482只接受一次语义Close/AXPress；实际退出0、PID消失、绑定分离，Live全停止清图。原前台11924/window421完整身份不变；Agent47164/实例及四项权限、Source484/受保护12哈希均一致。没有游戏或用户文档输入，没有人工参与；独立验收会话已结束，不会继续改源码或四角色。
- **不猜错误原因**：真实组件只给“画面暂不可用 · 已清除旧画面”，底层异常没有暴露；目前不能断言是CSP、Blob、桥接或原生缓存故障。F127先补`readImage`的有界`data-error-stage/data-error-code`：区分cache_rpc、缺少元数据、PNG校验、Blob创建和解码；只保留安全短协议码，绝不回显后台消息、目标能力、图片或异常原文。隐藏/成功出图会清除旧诊断；没有输入/截屏回退。
- **F127 当前验证边界**：保留原33项组件测试，新增3项诊断、消息不泄露和成功清旧诊断测试，36项已通过；按同四角色继续做完整回归、原字节回滚、补丁重建，再仅部署中性MCP并重新实机定位。现有F122渲染器false/true/false/true及20/33/20/33、F119夹具1/0/1/0和8项example、F120真实AX错误恢复都保留，不重放已完成输入。未把新诊断写好当出图问题已修复。
- **全计划继续**：会话内真实图片、Host生命周期/PiP/样式；后台非BMP/IME、第三方冷悬停、前台冲突与模态/系统/隐藏/层叠矩阵、MCP输出和实机耗时。用户休息，不再要求人工切窗/重启；本轮没有新Agent部署、TCC或证书/配对/私钥变更。仍在同一公开仓库和PR1，待功能里程碑合理分批提交。

实机结果：`work/f125-fresh-host-live-renderer-acceptance-2026-10-16/RESULT.json`；[时间序列报告与真实截图](../../outputs/validation/f125-fresh-host-live-renderer-acceptance-2026-10-16/README.md)。上述失败保留为下一次修正的验收输入，而不是另一个人工配合门槛。

--- 以下历史按当时状态保留 ---

<!-- RWI_F126_INLINE_CACHE_DEPLOYMENT_CURRENT -->
## 当前进度：会话内缓存画面实现、MCP 安装与新会话验收（2026-10-16）

- **F122 实现**：`live_ui.html` 的 `readImage/clearImages` 接上既有 Rust app-only 缓存 PNG 通路，图片只在组件 `_meta`，不进入模型输出；确认可见后读取，图像序号/游标与可见性独立，单请求/解码、4MiB/2048px 上限，500ms轮询。保留现有皮肤，图片在360×240范围内等比显示；原生浮层仍198×200pt。隐藏/关闭/过期/换能力立即清图、撤销URL；读图不刷新presence、不截新图、不创建输入引用、不发送键鼠，也无网络/输入回退。这是可逆本地功能试用，不是正式UIOS设计或Computer Use视觉等价发布。
- **F122 可逆与回归**：同一命令 BASELINE渲染器false→MODIFIED true→副本ROLLBACK false→重新应用true，退出均0；实际组件套件20/33/20/33。保留原20项，新增13项覆盖单飞、旧回复/解码、隐藏/终止、游标、坏PNG、超时及端点缺失。初次33项中1项暴露blocked状态阻止错误清理，修正并保留失败来源。Rust UI缓存10项通过，完整workspace1375通过/11忽略，fmt、全目标全特性Clippy-Dwarnings、架构检查均0。Source484即时旧哈希在独立副本完整恢复，全局386角色补丁严格重建，Root/M拒绝回滚；旧证据前缀不改。
- **F123 已实际部署**：候选/安装后各运行真实MCP进程的快照、精确选择与v4资源协议，全部退出0；资源HTML字节与Root完全一致。只原子替换用户级MCP可执行文件并保留旧文件；Agent PID47164、四项权限、CA/证书/私钥、Host/插件设置均不动。安装成功不代表已有会话加载刷新。
- **F124 真实负例而非假成功**：本任务旧MCP仍返回v3资源，实际组件标题“会话内控制”、图片节点0，所以会话内新画面尚不能算已验收。自有虚拟屏窗口的原生预览为198×200pt、源图1320×1104px；实际卡片关闭后停止、worker_done且清图，专用窗口已退出0、PID消失并解绑，原前台11924/window421完整身份不变。
- **F125 不再依赖人工**：按用户既有“当前会话加载不了可开新会话接力”的授权，已创建项目内“RWI · 新版 Live 会话内画面验收”（01a1428d-09d7-7542-849e-a6d45aae54ff），使用同一产品根、已安装MCP和新自有虚拟屏夹具验证真实加载、像素及隐藏/恢复/关闭。只授权证据和自有窗口验收，不写产品源码或四角色；不要求睡眠中的用户参与，不绕过Codex app访问拒绝。结果尚待该新会话实测，不把公开导航RPC当任务绑定证明。
- **完整计划仍在**：严格Host任务切换绑定/实际PiP/控件视觉细节；后台非BMP/IME13→5负例；普通第三方冷悬停；模态、系统、隐藏、层叠与前台冲突矩阵；MCP输出和真实单步耗时。原F120公开原生provider一次补读恢复证明保留，不推广为所有应用修复。仍未完成全目标；不因单次修复或一次commit停工。

报告：[F120 原生恢复](../../outputs/validation/f120-focused-window-delay-native-acceptance-2026-10-16/README.md)、[F124 当前会话加载与真实截图](../../outputs/validation/f124-live-renderer-current-host-acceptance-2026-10-16/README.md)。已公开仓库与既有PR1保留；当前新增夹具/功能/证据待实机里程碑后合理拆分批量提交，不逐操作推送。

--- 以下历史按当时状态保留 ---

<!-- RWI_F121_NATIVE_RECOVERY_LIVE_CURRENT -->
## 当前进度：真实 AX 错误恢复与 Live 控件实测（2026-10-16）

- **F119 接收端夹具**：新增默认关闭的 `--ax-focused-window-once-delay-ms 55..100`，只在独立测试进程中延迟公开 `NSApplication.accessibilityFocusedWindow`，先经真实后台读取武装、首次前台读取只消耗一次；返回父类的真实窗口，不伪造 AXError、不发输入、不改生产后端。独立8项example测试通过；同一CLI BASELINE缺开关退出1→MODIFIED有效配置退出0→独立副本ROLLBACK退出1→重应用退出0；全部484项原源码哈希恢复，永久四角色仍386项。workspace1375通过/11忽略，fmt/Clippy全目标全特性-D warnings/架构检查均退出0。
- **F120 真正进入生产补读分支**：当前加载Agent仍为F115的PID47164/实例 `8c2d9f8f-a499-4aae-8b7c-850d276500ce`，未部署新Agent/MCP、未改Host/权限/证书/配对/密钥。在虚拟屏两个新专用AppKit窗口中，延迟窗口只接受一次首次显式切窗，AXRaise1/AXFrontmost1；实际记录 `AXFocusedWindow -25204`，原错误保留，同一保留对象仅补读一次，额外阶段23.102959ms（申请间隔20ms、软预算100ms），独立完整前台身份一致。夹具实测单次getter最大61087µs。**这是公开原生延迟用例的恢复证明，不是所有Chrome错误或所有应用的修复证明；原F95/F99/F105负例仍保留。** 协议不提升 `goal_verified/input_authority_granted`，无任何键盘/点击替代或重发。
- **Live 实际UI**：Computer Use读取本任务新MCP Apps卡并实际点击隐藏→恢复→关闭；RWI原生回读依次清图暂停（会话仍运行）→同会话出图→worker_done且清图。原生浮层在虚拟屏4实测198×200pt，源图1320×1104px；两个图标有“隐藏预览/关闭预览”可访问名及不关闭源窗口的帮助文字，无经典三个窗口按钮。原始截图JPEG字节保留。首个过期观察的禁用按钮错误、包ID歧义（用准确安装路径解决）、MCP Apps不支持clip截图、PIL缺失（改用标准库SOF读尺寸）均保留，不重演输入。
- **不能混淆的缺口**：当前会话内组件 `img/canvas/video=0`，仍是控制卡而非画面播放器；严格Host任务切换绑定未验过。下一阶段优先在现有只读缓存图像通路上补齐会话内画面及Host支持时的PiP；未广告能力不伪装支持，不把MCP连接、卡片可见或虚拟屏图像当用户看见/任务绑定证明。
- **清理**：两窗口各语义关闭一次，独立发现消失并分离绑定；两进程退出0且PID不存在。四项持久输入操作均终止/资源释放/不可重放，三轮Live全停止；原前台完整身份恢复。
- **完整计划保持**：会话内画面/Host任务生命周期与控件外观；后台非BMP/IME13→5；普通第三方冷悬停；模态/系统/隐藏/层叠窗口矩阵；MCP输出与耗时。用户休息期间不要求人工配合；仍未完成整体验收，不把单例成功当全目标完成。

报告及按时序原图：[F120 原生恢复与 Live 控件](../../outputs/validation/f120-focused-window-delay-native-acceptance-2026-10-16/README.md)。已推送PR仍为#1，Git最新485ec44；F119夹具及本条证据待下一轮功能批量提交，不逐对话推送。

<!-- RWI_F117_FOREGROUND_READ_CURRENT -->
## 当前进度：前台读取的隔离、单次补读策略与实机快路径（2026-10-16）

- **对象与部署**：仍以仓库根目录为唯一产品源码。F112 仅把 `activation::foreground_state` 原函数逐字隔离到 `activation/readback.rs`，同一函数哈希及五项原生身份单测保持；已独立提交，未把架构移动混在行为提交内。
- **F113 行为**：只在显式前台请求发出后的观察阶段，对同一保留 AX 对象的 `AXFocusedWindow`/`AXPosition`/`AXSize` 读取发生精确 -25204 时，整次激活最多补读一个属性一次，先申请20ms间隔、额外软预算100ms。保留原始错误、原操作期限、会话/进程/窗口/几何双读和用户活动检查；前置读取不变，不重发任何 AXRaise、AXFrontmost、鼠标或键盘。失败仍失败，晚到成功不提升结论。新增 `native_request_counts`；仅进入该分支才附 `readback_settlement`，`goal_verified` 和 `input_authority_granted` 仍为 false。
- **离线与回滚**：12项新边界测试；全量1375通过/11忽略，fmt、Clippy全目标全特性-D warnings、架构检查均退出0。冻结策略使用真实 F105 原始错误加明确标注的假设后续值：BASELINE错误/1读 → MODIFIED补读后有值/2读 → ROLLBACK错误/1读 → 重应用有值/2读，均退出0；这不是原生错误恢复证据。原483项源码哈希及新增文件缺失状态在独立副本恢复，同一四角色已扩展至386项，工作源码与修改件保持修正状态。
- **实际部署 F115**：复用同一本地签名证书；Agent SHA256 `e9b46df8d1cb6bb62cae21da22cbff7bd7d95fc9b77a3d8dd27ad0ad8f1c706d`，PID47164、实例 `8c2d9f8f-a499-4aae-8b7c-850d276500ce`。四项权限仍有效；只替换 Agent，Host、MCP、CA、配对和私钥不变。
- **实机 F116 的准确范围**：虚拟屏上专用 AppKit 和独立 Chrome 155.0.8059.84，首次切到原生窗口、首次切到 Chrome 均由当前加载的 RWI 发出；两次各 AXRaise1/AXFrontmost1，独立完整前台身份一致，四项持久请求终止且资源释放，无重放。两窗口关闭、绑定分离、两进程确认消失，原前台恢复。**这两次未出现 -25204，未进入补读分支，因此只能证明快路径兼容，不能声称真实错误恢复已通过，也不覆盖 F95/F99/F105 原始失败。**
- **下一步仍覆盖全计划**：独立原生延迟/失败用例；Live 真正会话内图像与严格任务绑定/隐藏恢复/关闭及小型控件外观；后台非BMP/IME仍有13→5负例；普通第三方冷悬停、模态/系统/隐藏/层叠窗口矩阵；MCP耗时与输出裁剪。此前Cmd+Tab/长拖拽、焦点范围及整值AXValue13/13证据保留，不用单个修复代替完整计划。用户休息期间不要求人工配合，未知项明确保留。

验收报告：[F116 实机与按时序原图](../../outputs/validation/f116-foreground-read-native-acceptance-2026-10-16/README.md)。

<!-- RWI_F110_SCOPE_AND_PACED_VALUE_CURRENT -->
## 当前：焦点作用域与有界AXValue回读节奏已部署并自主实机验收 · 2026-10-16

- **F102作用域已实现并真正加载**：`FocusReadbackSummary.goal_scope=native_ax_focus_only`、`application_input_effect=not_observed`覆盖ready/partial/unknown，原状态与goal布尔不改，不授予键入权限。冻结Core同输入四相为字段缺失→明确字段→copy回滚缺失→reapply明确，退出0000；过滤0/1/0/1、full1358/11ignored。F104稳定签名部署后，F105四个真实focus回执、set_text内部partial无写焦点观察及初始partial/unknown样本均出现新字段；没有把磁盘部署冒充loaded验收。
- **F105文本路径新对照**：同一Chrome155.0.8059.84、同文字 `后🙂𝄞 é👩‍💻`、两个原始空字段。C一次显式后台整值AXValue最终13/13；D先独立确认前台/后台页面均Fkeyboard，再一次新键盘意图，仍13/5（`后 é‍`）。C保持完整、A/B空，D前后完整OS前台元组保持自有Native peer。两路前置条件不同，不称严格单变量因果证明；语义整值替换不是键入/追加/IME的自动fallback，键盘丢非BMP仍未修。
- **反馈时序问题确实修正**：F105 C的setter0，旧额外两读约24/33ms均为空便结束partial，随后独立AX/原图已完整13/13。F106仅对已知不匹配的原始AXValue对，将额外阶段改成最多3次、20ms请求间隔、150ms软预算，仍须相邻两次完整CFString/hash匹配。保留原始读数、writer仅一次及所有身份/上下文/取消/期限/类型检查，无激活/键鼠/剪贴板/输入重放；移除错误硬编码sleep0，报告configured_poll_interval_ms。已成功的初始对不计时、不等待。
- **F106可逆性与全量**：实际Core用真实F105初始对+明确合成的后续序列，partial→observed_after_readonly_settlement→copy回滚partial→reapply observed，退出0000，goal与keyboard_authorized始终false。过滤0/5/0/5；全482即时旧hash恢复、384角色/全局81存在303不存在的真实回滚与严格补丁重建通过。fmt/workspace/all-targets-all-features Clippy-Dwarnings/架构四门0000，1363pass/11ignored/48suites。operator sealer生成断言1和已关闭session误poll错误各按原scope保留，不改名为Native失败。
- **F108/F109不止源码通过**：沿用现有稳定本地证书，Agent19833/c8f4be27…→30733/8ab39ff1…，安装hash08a27d437f0708f316ea2b40d251250c57eeaf99255647d3f348d27ae3ddb518；共享lease/durable检查后更新，四项权限仍有效，12受保护文件只Agent executable改变，MCP/Host/CA/配对/私钥/权限配置不改、不要求人工授权或重启Codex。loaded RWI新发现自有Native32600/window3143、Chrome32626/window3147：Native `N109-中` 原两读直接完整、无settlement；Chrome C原两读空/partial保留，唯一setter后58.87/98.13ms读到两个相同完整26UTF8字节/hash，额外阶段86.28ms、state=observed_after_readonly_settlement，独立AX/被动页面状态/原图13/13。配置20ms不是实际样本间距或CPU耗时；本例工具364ms，不称普遍性能优势。
- **自主清理与未完成边界**：F105 11请求、F109 5请求均durable终态/释放/无pending或释放不确定/禁重放；只关闭自有窗口并detach，Native进程0；Chrome窗口缺席后核对PID/UID/完整命令/Native及ps出生秒，仅SIGTERM一次，supervisor0而browser exit未知。最后仅root、原前台11924/window421恢复，Source482与部署后受保护12文件未变；没有游戏/已有文档操作或人工配合。
- **后续完整计划不缩减**：显式Chrome激活仍有AXFocusedWindow/AXPosition -25204后实际已到前台的uncertain负例；下一项隔离保持原样的foreground读取函数，随后给已发生的显式切窗增加精确保留对象的有界只读收敛/阶段诊断，绝不重发激活。Live已有198×200pt/隐藏清图/恢复/关闭及原图2048细节历史保留，严格Host任务绑定/图片PiP/VO及材质仍待验，不要求休息中的用户参与。当前旧Host适配器未冒充最新版；cold hover、模态/系统/隐藏/层叠、资源/耗时/MCP可读性继续。此前已推送017b0682的CI38830686751实测success，仅证明旧head，不冒充本轮未提交源码CI。full_goal_complete=false。
- 图文与原始结果：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f105-native-focus-scope-and-axvalue-2026-10-16/README.md；/Volumes/ChatGPT/Real World Interaction/outputs/validation/f109-paced-axvalue-native-acceptance-2026-10-16/README.md；/Volumes/ChatGPT/Real World Interaction/work/f109-paced-axvalue-native-acceptance-2026-10-16/NATIVE_RESULT.json。

--- 以下旧历史按当时状态完整保留 ---


<!-- RWI_F100_FOCUS_SETTLEMENT_CURRENT -->
## 当前：焦点延迟回读修正已部署并自主实机验收；AX与应用焦点边界已确认 · 2026-10-16

- **F95同输入对照完成**：同一文字 `后🙂𝄞 é👩‍💻`，原生AppKit后台、Chrome155.0.8059.40前台、已准备后台分别UTF16 expected13/observed13、13/13、13/5。Chrome后台原负例完整保留，不把其他payload的成功当Unicode/IME修复。
- **F96源码不是重发**：`semantic_focus::settle_focus_readback`在一次成功AXFocused之后，仅对已知配对/确切同窗口与进程/原前台custody合格的回读增加一次只读配对；等待25ms、100ms软预算。保留原始false→true、错误、取消、过期及完整/仅公共应用身份边界；已ready不等待，不重新setter/激活/键鼠、不刷新身份。冻结Core同输入BASELINE unknown→MODIFIED ready→copy ROLLBACK unknown→reapply ready，四次退出0；过滤0/13/0/13。Source482 fmt/workspace/all-targets-all-features Clippy-Dwarnings/架构四门全0，1357pass/11ignored/48suites。
- **F98部署已实际完成**：沿用现有本地证书24B346…与designated requirement；Agent97795/dc4e…→8618/c7bb7feb…，安装hash e66a6932cb2e648177730baab68e0054ec65ae2610e1e401523408e451cf3e58。共享lease排他与当前实例全部durable终态检查后更新，四项权限仍有效；12受保护文件仅Agent executable改变。MCP/Host/配对/CA/私钥/权限配置均不改、不要求重启Codex或人工授权。当前loaded RWI已独立看到新Agent，不把磁盘安装当Host适配器已刷新。
- **F99真实Native收敛通过，范围明确**：新的虚拟屏自有Native9329/window3008与隔离Chrome10199/window3016。原生字段直接ready，无额外配对；Chrome四个不同字段各一次setter，原两轴false→true/unknown，随后一对只读样本ready，额外配对耗时约40–56ms，不冒充整体CPU/性能优势。前台B/C的独立网页焦点分别Fforeground/Fnextfield，B仅一次 `B99-中`，AX/原图/工具text_effect均5/5。
- **新边界不粉饰**：后台A的Native AX三轴ready但网页仍D0/F空；后台D也ready但网页仍D0/Fnextfield，未切到D，所以完全没有对A/D盲目输入。三轴只证明Native AX焦点，不证明DOM/控件实际输入就绪。显式Chrome激活仍有AXPosition -25204/uncertain，独立观测已实际到前台，原请求未重放。这两项保留为输出契约与激活稳定性后续工作。
- **版本/旧Host问题保留**：自有Chrome.app已由155.0.8059.40变为155.0.8059.84；启动前哈希拒绝1后，独立验证当前版本、vendor签名和新hash，用修订输入记录启动，没有修改用户浏览器/更新策略。更新来源不作断言，跨版本不是因果对照。当前旧Host MCP的catalog_expired原拒绝及模型store(undefined)错误也保留；仅新发现同PID/window/epoch再attach，无Native输入重放。
- **闭环不打扰**：F99全部11个请求durable终态/释放/无pending不确定/禁重放，两个自有窗口关闭、绑定detach，Native进程0；Chrome窗口独立缺席后核对PID/UID/完整命令/Native及ps出生秒，对自有主PID仅SIGTERM一次，supervisor0而browser exit未知。最终仅root，原前台11924/window421完整元组恢复。Source482与部署后的12受保护文件未变；没有游戏/已有文档操作或人工配合。
- **完整计划继续**：Live已有实机198×200pt、小图不降低2048源截图细节，隐藏清图/恢复/关闭及F87关闭焦点历史保留；严格Host任务绑定、Host图片/PiP/原生VO与未批准材质方案仍不冒充通过，不再要求睡眠中的用户切窗。下一项明确工具输出的Native AX目标范围，再修前台激活瞬态回读；后台Unicode、cold hover、冲突/模态/系统/隐藏/层叠、资源/单步耗时/输出余项不被替代。沿用既有公开PR1，合理批次提交，不逐操作push。full_goal_complete=false。
- 实际报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f96-bounded-focus-readback-settlement-2026-10-16/README.md；/Volumes/ChatGPT/Real World Interaction/outputs/validation/f99-native-focus-settlement-acceptance-2026-10-16/README.md。原始结果：/Volumes/ChatGPT/Real World Interaction/work/f99-native-focus-settlement-acceptance-2026-10-16/NATIVE_RESULT.json。

--- 以下旧历史按当时状态完整保留 ---


<!-- RWI_F92_NATIVE_APPKIT_UNICODE_CURRENT -->
## 当前：原生 AppKit Unicode 消费已自主实机验到；Chrome 负例与内部激活语义仍分开 · 2026-10-16

- **F91不是HTML冒充原生字段**：新的自有 receiver PID83226/window2885，bundle com.destroyedteam.rwi.receiver.f91，virtual display UUID13E4E9B0…，真实非安全AXTextField/NSTextView编辑器。当前会话loaded RWI新鲜exact discovery/attach/snapshot，单次AXFocused后独立确认，再各发一次ASCII/BMP控制 `N91-中-Z` 与新Unicode意图 `🙂𝄞👩‍💻é`。为不通过AXValue复位，控制读回成功后选择同字段新追加矩阵；原计划与修订都保留，无旧输入重放或失败fallback。
- **消费有三路证据**：字段从空→`N91-中-Z`→`N91-中-Z🙂𝄞👩‍💻é`；expected/observed UTF16为7/7、18/18，独立receiver text.value完全相同，changes7→14且无截断；三张原始1320×1104 PNG完整保存。工具text_effect均value_matches_expected，原回执goal_verified=false完整保留，不能把发送返回当目标完成。
- **后台边界不虚报**：OS frontmost采样保持11924、最终同window421；自有window_key始终false。但目标AppKit isActive实际由false变true，所以“完全失活应用内部状态不变”未通过。此次仅接受非OS前台的原生字段消费，不证明IME组合、所有应用、生产端时序保真或性能更优。此前Chrome155/F69 expected13/observed5及完整KD后缺文本的负例不删除；两次payload/场景不同，不能由本例宣称Chromium根因已证或已修。
- **闭环清理**：focus、两次typing、语义close四个原请求均durable terminal/resources_released/无pending不确定/禁重放；仅自有源窗口关闭、进程退出0、精确PID缺席、绑定detach且最终仅root；游戏/已有文档未操作。Source481与受保护12文件未变，Native Agent、权限、配对/签名/Host均未重启或修改，不把当前旧Host工具当v4已重载。
- **已验代码与Git仍有效**：F87关闭焦点BODY→H1→copy rollback BODY→reapply H1，Node15/20/15/20，1344pass/11ignored/48suites四门全0；F88新版neutral MCP已实际安装为7f134ddb…，候选和安装后的snapshot、exact-selection与v4/旧别名资源协议均0。代码4d17fb78及状态43f8f1dc已合理拆成两commit、一次普通push，公开PR1；本次只有额外验收记录，留待后续合理批次，不为每步再次提交/触发Action。严格Host任务隐藏绑定、真实Host v4渲染/图片PiP、原生VO及正式UIOS release均未冒充完成。
- **下一项不需人工**：先用冻结F69/F91证据运行只读差分评估，明确相同/不同payload、UTF16及AppKit/OS状态边界，再确定新的受控Chrome对照；不重跑旧Native输入。cold hover、前台冲突/模态/系统/隐藏/层叠、资源/单步耗时/输出余项继续。full_goal_complete=false。
- 实际图文：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f91-native-appkit-unicode-discriminator-2026-10-16/README.md；原始结果：/Volumes/ChatGPT/Real World Interaction/work/f91-native-appkit-unicode-discriminator-2026-10-16/NATIVE_RESULT.json。小Live/隐藏恢复关闭与本轮焦点修复、既有双向Cmd+Tab和目录过期验收历史全部保留。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F89_LIVE_FOCUS_CURRENT -->
## 当前：Live 控制已自主实机复验；关闭焦点修复已部署，完整余项继续 · 2026-10-16

- **F85安装版Native复验完成**：使用当时生产a72…的独立真实Rust MCP进程与新虚拟屏测试窗口60703/window2790，等待10500ms后过期绑定→同身份新目录准备成功；原图/独立targets/解绑、fixture自然退出0、拖拽事件0、原前台不变。不是当前Host已重载的证明，也没有重放F79。
- **F86真实Host及Native控制**：本任务MCP Apps组件无需人工自行挂载；原生预览实际198×200pt/396×400像素，隐藏→暂停并清图、恢复→同观察继续有图、关闭→stopped/requested/worker_done并清图。源窗口保持到独立语义关闭才退出；绑定释放/请求终态/禁重放/测试进程0，游戏及已有文档未操作。另一次时限到期也已清图。发现真实关闭按钮禁用后DOM焦点落到BODY，未以成功回执掩盖。
- **F87最小焦点修复**：`live_ui.html::disableControls()`在禁用实际持焦按钮之前同步转到既有状态标题`tabindex=-1`；只处理可见且拥有焦点的本组件，失焦/隐藏/用户已离开时不抢回，focus异常不阻止单次关闭。canonical资源v4，v1-v3别名仍返回完全相同HTML；更新真实Rust stdio版本检查。未新增UI/文案/状态，不替用户选择尚未批准的材质方案。
- **同输入回归与可逆性**：冻结探针BODY/v3→H1#state/v4→copy ROLLBACK BODY/v3→reapply H1#state/v4，四次退出0；Node测试15/20/15/20均0。独立IAB对精确旧/新HTML按Enter复现BODY→H1，关闭超时仍保留卡外焦点、唯一关闭/不重试；隔离假响应不连接Agent，不冒充Codex Host或VoiceOver。Source481四门fmt/workspace/all-targets-all-features Clippy-Dwarnings/架构均0，1344pass/11ignored/48suites。383角色、全局81存在302不存在、全部481即时原始hash恢复、严格补丁重建、Root/M保护及历史完整性均通过；原始各失败命令及修正保留。
- **F88已部署不是待安装**：release候选和安装后codesign严格校验0；F56摘要/完整按钮坐标PNG、F77直接/JS精确目录准备、全新Rust资源oracle的v4实际编译HTML与v1-v3一致性，在两套真实MCP子进程全部通过。生产MCP a72…→7f134ddb5ed22b43383bb572f475d5b98c04e190794ec190714210dc7fd62be9，旧文件备份保留；12个受保护文件仅MCP可执行文件改变，Agent/Host/签名密钥/权限/CA/配对/profile均不变。当前聊天仍未证明加载v4，不把文件安装或独立子进程冒充Host新组件渲染。
- **任务绑定与正式UI验证仍诚实待验**：F86目的任务导航API返回接受，但离开期间原生预览仍显示；未取得独立的实际前端活动任务证明，因此严格任务隐藏绑定未通过也未确诊。Cua拒绝直接操作Codex后未改用RWI/截屏/私有接口绕过。旧UIOS合同当前是Windows且过时，release-check/report均1，未选择方向、无独立保真/正式release资格；本轮仅Mechanical焦点修复和可逆本地开发安装。原生键盘/VoiceOver、真实Host图片/PiP、材质方案仍独立列为未完成。
- **全计划继续，不需要人工**：两方向拖拽中途Cmd+Tab的F71/F75实机结果保留，但发送时间戳间隔/丢记录不冒充性能通过；Unicode/IME完整KD后缺文字的真实负例、cold-hover、前台冲突/模态/隐藏/层叠、资源与单步耗时/MCP输出仍继续。优先下一项独立自有AppKit窗口Unicode对照，绝不重放原负例或切换用户游戏/文档。旧db641460 head 的CI38821774047现已macOS/Windows均success，只证明旧head，不当成本轮未推送修改的CI。full_goal_complete=false。
- 报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f86-loaded-host-live-controls-2026-10-16/README.md；/Volumes/ChatGPT/Real World Interaction/outputs/validation/f87-live-terminal-focus-2026-10-16/README.md。部署原始证据：/Volumes/ChatGPT/Real World Interaction/work/f88-live-focus-neutral-mcp-deploy-2026-10-16/RESULT.json。继续沿用公开仓库与PR1，合理批量提交，不每次操作触发Action。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F84_DEPLOYED_SELECTION_CURRENT -->
## 当前：目录过期修复已部署为生产MCP文件；真实Native候选闭环与一次批量推送完成 · 2026-10-16

- **F81实际部署，不止构建**：Source481 release build0，候选和安装后codesign --verify --strict均0；F56原snapshot摘要/完整按钮坐标PNG协议与F77新exact-selection直接/JS协议，在候选及安装后的真实MCP子进程各自全部通过。用户级适配器SHA4ec…→a72a52847b8d3342603a08bfd9f35344e61d4a43dd191df63069121efffc5dca，旧文件备份保留。12个受保护文件仅MCP executable改变；Agent仍97795/dc4e…，不重启Agent/Codex、不改签名密钥/权限/CA/配对/profile/Host配置。当前聊天旧工具进程未证明刷新，不把磁盘部署冒充Host已加载。
- **实机与回滚行为明确**：F79B真实Native专用虚拟屏窗口等待10500ms超过目录TTL后，仅一个客户端attach调用，内部原生过期拒绝→同PID/window/observed epoch新目录→绑定成功，独立targets/原图/解绑及进程自然0清理通过，键鼠工具调用0，前台11924/window421未变。该37ms只是本次Rust客户端完整attach往返，含原拒绝/重发现/绑定，不外推CPU、模型准确率或一般性能优势。Source481完整门1344pass/11ignored/48suites不变；同冻结输入BASELINE过期拒绝→MODIFIED直接/JS自动准备成功→copy ROLLBACK恢复拒绝→严格reapply成功，child全0、过滤0/14/0/14、退出全0。相同四角色383/全局81存在302不存在继续保留原始字节和全部历史。
- **一次批量推送已实际完成**：已验测试器622ec13、状态77b7ae2、新MCP修复139824db、当前记录db641460四个逻辑提交，仅一次普通push；远程分支精确head db641460b502a6253fcb562148a03c037c14802e已独立回读。第一次紧接push的GraphQL PR读到旧c00355f而使收尾断言1，原响应保留；后续只读REST校验，不重放commit/push，不把旧CI当新head通过。公开仓库与既有PR1继续使用，无tag/release/force-push/merge或可见性变更。当前部署后状态文档留作后续合理批次，不为此再单独触发Action。
- **继续自主验收完整计划**：下一项使用安装版新MCP进程和新的专用虚拟屏窗口复验Native过期绑定，既有F79输入/选择不重放；其后继续小Live按钮/材质/原生键盘与Host图片/PiP/任务绑定、Unicode/IME、cold hover、前后台冲突/模态/隐藏/层叠、资源/耗时/输出。用户休息，不发起人工切窗/选方案/重启请求，不偷偷操作游戏/已有文档，不伪造Host呈现。full_goal_complete=false。
- 实机图文：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f79-native-expired-window-attachment-2026-10-16/README.md；部署：/Volumes/ChatGPT/Real World Interaction/work/f81-selection-refresh-neutral-mcp-deploy-2026-10-16/RESULT.json；公开PR：https://github.com/DestroyedTeam/RealWorldInteraction/pull/1。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F80_SELECTION_RELIABILITY_CURRENT -->
## 当前：过期目录自动准备已实现并真实macOS验收；双向切窗及完整余项继续 · 2026-10-16

- **F77修复的精确分支**：平台中性的`Gateway.invoke`在`computer.attach_window`共用`attach_with_fresh_catalog`，直接工具/JS一致。仅原始`catalog_expired`且Native未dispatch、operation终态/释放/无pending/无cleanup不确定/未取消/输入域未fence、有效原context证明时，才进行最多8页的exact-PID只读发现；必须同catalog、完整有界行数、原window/PID/native_epoch与同device/Agent/context，方可再发一次原样attach。不同epoch/窗口/上下文、部分/畸形/重复行、循环cursor、容量/其他错误或不确定结果拒绝。正常成功无额外RPC；不涉及输入、激活、bind_window、context刷新、TTL放宽或盲重试。
- **输出不把细节删丢**：自动准备回复只增加简短`selection_preparation`和`details_ref`；原始拒绝、每页目录与最终结果仍在同一MCP保留缓存，`computer.result`实读通过，缓存不可用时保留内联详情。旧target、按钮/坐标、未知字段与操作引用不改写，成功回执不充当应用目标完成。
- **F79真实Native闭环**：新独立MCP子进程、原paired mac-host、专用虚拟屏窗口53597/cgwindow2753。先获exact selection，再等待10500ms超过Native10秒TTL，客户端只发一次attach：原生过期拒绝完整保留→内部重新发现→同observed epoch绑定成功。独立targets见child，snapshot返回实际测试窗口PNG，再detach/targets仅root。MCP EOF退出0，receiver按45秒期限自然退出0、精确PID缺席；Native拖拽down/move/up均0，前台身份前后相同。仅接受本范围，不把observed fingerprint冒充不可复用的Native窗口出生证明。
- **完整离线和同冻结输入回滚**：Source481；fmt/workspace/全targets全features Clippy(-D warnings)/architecture四门0，1344 passed/0 failed/11 ignored/48 suites。专项BASELINE0项→MODIFIED14项→独立copy ROLLBACK0项→严格reapply14项，退出均0；同一冻结Rust TLS评估器＋真实MCP子进程，直接和JS均为拒绝→自动准备成功→回滚拒绝→重施成功，四phase child全0。相同四角色managed383，全局原始基线81存在/302不存在，完整patch重建和Root/M保护拒绝均验到；不重放Native输入。
- **失败照实保留**：初次--lib命令因包无lib目标101，改--bin后0；新测试的借用错误101，修正后0。协议测试首次把rwi.call返回的{data,media}误当平面对象而101；只修检查路径后冻结v2，用同一driver完成四phase，未改产品迁就oracle。F79首个新窗口虽reported running/NSWindow编号已出，但首次CG目录仍0行，评估器101且未发attach/输入；旧fixture自然0退出。新v2只在准备阶段最多20次/100ms读取同PID/window/display/run-id，待Native真正发布后开始新的过期场景，不把准备状态当可见证据。
- **原范围仍在**：F71/F75两方向拖拽中途Command+Tab的独立原生前台变化和77/78move结果保留；241/129ms发送时间戳间隔及probe丢记录仍非性能/保真通过。Live已实际缩为198×200pt、指针隐藏/关闭和清图验收保留；小窗按钮/材质、原生键盘/VO、真正Host图片/PiP/严格会话绑定仍自主完善，不要求休息中的用户配合或先代签选择。Unicode/IME完整KD之后缺文字、cold hover、前台冲突/模态/隐藏/层叠与分范围性能/资源/输出余项继续。
- **部署/提交边界**：F77当前为源码、完整回归、真实MCP子进程和真实Native接受；生产安装MCP仍F57 SHA4ec…，Agent F41/PID97795及签名/四权限/CA/配对/Host配置12文件未变，未声称当前Codex会话已加载新实现。F78把已验的测试器与状态分为本地622ec13、77b7ae2两提交，尚未push；按有意义的批次继续，不为每个动作触发Action。公开仓库/PR1及此前CI历史不改写。full_goal_complete=false。
- 实机原图与步骤：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f79-native-expired-window-attachment-2026-10-16/README.md；双向切窗：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f75-native-foreground-to-background-commandtab-2026-10-16/README.md。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F76_INVERSE_CMDTAB_CURRENT -->
## 当前：拖拽中途双向切窗已自主实机验到；调用目录过期与输入链路余项继续修复 · 2026-10-16

- **F74已实现，不再是提案**：只修改Rust专用receiver测试器3路径，新增显式`--command-tab-start-foreground`／`Config.start_foreground`。旧后台起步默认不变；新模式仍严格校验正整数本进程PID、实际前台PID、peer出生/UID/bundle/window、现有权限和HID资源。5项纯policy/parser测试通过。原先fmt模块定位错误exit1保留，改显式模块路径后格式化与构建0；未替换生产Agent或MCP。
- **完整离线及回滚**：当前Source479，fmt/workspace/全targets全features Clippy(-D warnings)/architecture四门均0；1328 passed、0 failed、11 ignored、47 suites（fixture的5项单独记录，不混加）。同一CLI输入BASELINE不识别新flag(exit1)→MODIFIED接受但不创建GUI/不发输入(exit0)→独立copy ROLLBACK恢复拒绝(exit1)→严格reapply接受(exit0)；过滤测试数量0/5/0/5、退出均0。相同四角色扩至381，原始全局基线81存在/300不存在；原始字节、旧记录、rollback完整历史保留。
- **F75新的前台→后台实机**：专用target36876/window2687与peer36868/window2685都在指定虚拟屏。一次loaded RWI默认window-addressed 5秒拖拽，target起初在前台；第一次down后1500ms独立Rust测试器只发一次配对全局Command+Tab（4 posts）。原生25ms采样在down后1647ms、sequence25观察peer成为前台，target随后仍收move与up。独立原图见蓝线和失活窗口；down1/move78/up1/completed1，orphan0/0、鼠标修饰键全0。与F71后台→前台的77move场景合起来覆盖双向转换；不是物理人工，也不冒充新foreground_system拖拽或loaded hotkey工具验收。
- **连贯性不假通过**：F75接收端NSEvent发送时间戳最大间隔129.796ms、跨度4984.014ms、adapter5249ms；dispatch probe丢34条。F71对应241.485ms/77move原结果完整保留。两次不等价，不能称性能改进；不是回调到达耗时、CPU或生产端post计数，合并/丢弃原因未证，完整采样保真仍未通过。
- **调用失败纳入后续修复**：F75两次旧context discovery返回context_unknown；明确同一paired mac-host的targets刷新后恢复。另一次attach在输入前catalog_expired、native_dispatch_entered=false；新鲜exact-PID discovery与同window/native_epoch attach成功，没有重放输入或换目标。两类原错误及包装器store(undefined)错误保留；下一优先项是有界、保持身份的窗口选择准备，不能靠放宽PID/epoch或盲重试解决。
- **清理与错误可追溯**：5个durable请求均终态/释放/禁重放；自有窗口语义关闭、两个绑定detach、两个子进程均exit0，最终只剩root，原前台11924/window421恢复。F75首个收尾脚本错误沿用了后台起步的peer期望，exit1；按实际前台起步修正校验后新命令0，未重放任何Native输入。目录名observed-same380及继承字段中的旧计数标签不代表380，实际managed381/Source479，以补充说明和manifest为准。
- **完整范围仍继续**：既有Live实际198×200pt、指针隐藏/关闭及清图验收保留；F66样稿焦点24项仍非原生键盘/VO或正式新风格。真正Host图片/PiP/严格会话绑定、Unicode/IME（F69完整KD之后缺文字）、cold hover、前台冲突/模态/隐藏/层叠、分范围性能和工具输出余项仍未全部完成。用户休息，不要求人工配合、不伪造Host可见事件、不操作游戏/现有文档。Agent/安装MCP/签名/四权限/CA/配对/Host配置均未改；当前Native context为7561644a…，不等于Host工具schema已刷新。公开PR1和既有CI事实保留，按有意义的批次提交，不每动作触发Action。full_goal_complete=false。
- 实际按时间截图和逐步结果：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f75-native-foreground-to-background-commandtab-2026-10-16/README.md；前向对照：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f71-native-command-tab-during-drag-2026-10-16/README.md。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F72_CMDTAB_UNICODE_CURRENT -->
## 当前：已自动验到真实全局Command+Tab发生在拖拽中途；Unicode边界已缩小但未修复 · 2026-10-16

- **F69新证据，不重跑旧输入**：专用Chrome155.0.8059.40新profile/Receiver69，新的单次后台输入仍expected13/observed5 UTF16。短Native AX日志直接见🙂/𝄞完整KD代理对，原始像素另见👩/💻完整KD；其后紧接KU，BMP有KP/BI/IN。故障界限缩到网页keydown之后的文字处理链，不再把此case归为代理对在传输前拆坏；尚未定位具体AppKit/IME/Chromium分支，更不宣称OS不可能或已修复。Native AX未完整覆盖滚动后可见行，像素转录与AX原值分开。所有原请求、partial/截断/错误保留，无补写/剪贴板/偷偷激活。
- **F71完成新的执行中切窗场景**：两只自有普通receiver窗口在指定虚拟屏；loaded RWI一次5秒window-addressed后台拖拽，目标第一次down后1501ms由独立Rust测试器核对exact peer出生/UID/bundle/window、现有权限与HID资源，只发一次配对全局Command+Tab（4 posts）。原生环境25ms采样在down后1695ms、sequence25观察target成为前台，后续仍收move和up；独立图像见蓝线、活动窗口。原生down1/move77/up1/completed1、orphan0/0，鼠标modifier_flags全0。不是物理人工，也不冒充loaded RWI hotkey工具本身的验收。post后瞬时样本仍peer，目标真正前台靠后续独立采样证明。
- **连贯性缺口照实留存**：接收77次move，不改写为79；Native NSEvent时间戳sequence25→26间隔241.485ms，记录跨度4979.813ms、adapter5310ms；不是回调到达耗时/CPU或生产端post计数。dispatch probe预算丢了32条记录，原因未证；源码丢弃成功DragStats，后续须补观测，不凭语言/单次样本宣称性能优越或采样保真通过。
- **无需人工接力**：F69启动器NameError只读后exit1，修正后新命令0；F71首轮把prepared文件当ready而exit1，原状态与未知peer退出码/精确PID缺席保留，修正为等待running+Native身份后新v2通过。只有新独立case的输入，未重放失败/已完成输入。F69六请求、F71五请求均终态/释放/禁重放；自有窗口、绑定、子进程清理，最终root唯一、前台11924/window421恢复，原有应用/文档不动。
- **下一项可执行候选已准备，尚未应用**：F74仅测试器增加显式--command-tab-start-foreground/Config.start_foreground，保留旧后台默认及peer/权限/HID/出生身份检查，以自动验收初始前台→其他应用；3路径patch dry-run0，Root Rust尚未改。下一轮先真实apply/离线parser-policy/同输入CLI，再完整fmt/workspace/clippy/architecture、同四角色回滚与Native验收；不把提案/纯parser检查当系统切窗通过。
- **原全范围保持**：当前Rust478与既有1328pass/11ignored全门相同；安装MCP/Agent/Host/证书/权限/配对未变，无重启要求。既有Native198×200pt隐藏/关闭、F66样稿焦点24项与F56同冻结输入不支持→摘要→回滚不支持→重施摘要保留；MCP child全0，过滤0/14/0/14。本次文档另做1/0/1/0与同四角色copy回滚/严格重建。真正Host图片/PiP/严格任务绑定、Unicode/IME、cold hover、原生键盘/VO、前台冲突/隐藏/层叠与分范围性能余项继续；公开PR1/已有commit及CI结果不重写，不每动作提交。full_goal_complete=false。
- 最新证据：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f69-background-unicode-short-row-trace-2026-10-16/README.md；/Volumes/ChatGPT/Real World Interaction/outputs/validation/f71-native-command-tab-during-drag-2026-10-16/README.md。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F70_FOCUS_UNICODE_CURRENT -->
## 当前：样稿焦点恢复通过；后台Unicode缺字复现，根因仍待接收链路取证 · 2026-10-16

- **Live请求继续推进，但不混淆部署**：既有Native浮层已实测198×200pt、默认pointer隐藏/关闭及清图。F66只在未选择HTML样稿修复稳定命名status焦点：两方向×两表达，24次真实浏览器动作后恢复/新建/新帧均P role=status，不掉BODY；隐藏/等待/结束清src。副本严格reverse精确回v2全部hash，再apply精确回v3；原v2保留。临时tab5与自有静态服务已清理，服务0。不是AppKit键盘/VO或真实Host/PiP/active-chat通过，没有替休息中的用户选方向或宣称已部署新风格。
- **后台文本真实负例不回避**：F68自有Chrome新profile/PID16170/window2495、Receiver68/PID16473/window2525均在指定虚拟屏。AXFocused setter0但元素回读false，记partial；另一个明确的专用字段pointer选择后，将自有peer显式置前。一次新输入“后🙂𝄞 é👩‍💻”，实际“后 é‍”，expected13/observed5 UTF16，四个非BMP缺失。输入期间前台仍peer；不重放、不偷激活、不剪贴板/AXValue补写，不宣称已修复或OS不可能。
- **取证缺口与错误保留**：被动长日志Native AXValue截断64，retained result无法恢复已省略文本；丰富key discriminator未完成。一次scroll已改变view，第二次因fullframe变化在input前stale_reference，未重试。下一独立case将接收日志拆为短AX行。跨exec临时数组追加未持久化问题已明确披露：31份命名结果与8个durable原对象恢复保存，缺失直接返回不伪造。八请求终态/释放/noreplay；自有窗口关闭，Chrome精确进程清理、peer缺席，监督/receiver均0（Chrome进程exitcode未知），最终root唯一、前台11924/window421恢复。
- **源码与四角色**：Rust478仍同89bc78…和既有fmt/workspace/clippy/architecture全0、1328pass/11ignored；未新部署Agent、MCP或重启Host，不变动证书/权限/配对。F56同冻结输入BASELINE不支持→MODIFIED摘要→ROLLBACK不支持→reapply摘要，child全0；原过滤0/14/0/14保留。本文档标记另做1/0/1/0及same4 copy回滚/严格重建，不重放Native输入。
- **后续范围保持**：真正Host图片/PiP/严格会话绑定，AppKit hover/键盘/VO，Unicode/IME、cold hover、Command+Tab/前后台冲突/模态/隐藏/层叠与分范围性能仍继续。已有公开PR1、ad6c16f/c00355f与对应双平台非桌面CI成功不重跑、不每动作提交。full_goal_complete=false，无需人工配合。
- 最新证据：/Volumes/ChatGPT/Real World Interaction/work/f66-prototype-focus-repair-2026-10-16/README.md；/Volumes/ChatGPT/Real World Interaction/outputs/validation/f68-background-unicode-event-trace-2026-10-16/README.md。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F67_POINTER_DRAFT_CURRENT -->
## 当前：原生Live模拟指针隐藏/关闭通过；两结构样稿已渲染，焦点恢复仍待修 · 2026-10-16

- **真实Native输入，不借AXPress冒充pointer**：F64新Receiver64实际PID2002/窗口2443在虚拟屏，新loaded context 5ccf…；精确Native浮层2456/PID97795在内建屏198×200pt。view映射239,48一次默认click隐藏，独立hidden/user_hidden=true并清图；一次明确API resume后，新snapshot映射335,48一次新的pointer-close，独立stopped/requested/worker_done=true并清图。三个原操作（含一次hover）均终态/释放，scope element=null、computer.act，不是computer.act_checked/AXPress。源窗口关闭预览后仍在，源无button/drag输入，计时自然0退出；两绑定detach，临时tab3关闭，初末11924/window421前台身份相同。未操作游戏/已有文档/Native Codex。
- **悬停不假通过**：一次mouse_move回执returned/hover_effect=unverified，采样前后PNG完全同SHA；只说明本次未观察到视觉变化，不证明tooltip/tracking成功，也不推断事件被丢弃或后台hover不可能。143/181/150ms仅单次adapter wall，不是吞吐/CPU/硬件鼠标比较。当前模型snapshot schema仍无新投影字段；新context不等于MCP工具表已刷新。
- **真正推进视觉样稿，不改生产UI**：F63在原pins/13正文/6视觉的独立研究pass后，F65产A图像优先（去整条常驻磨砂顶栏）与B常驻窄底条两种可编辑SVG/HTML结构。实际IAB v1发现Host img706×590.46875被245高viewport裁切；保留原始失败，v2修正grid min-size和源比例后img/viewport同为418×349.59375，原PNG未改。两方向已真实渲染；40格是双表达/双方向/10状态的模拟DOM检查，不是Host/Native生命周期验收。HTML键盘焦点能显露A按钮、清图/恢复等待/结束与新demo身份已遍历；恢复后焦点描述回到文档文本的缺陷仍open，下一轮精确采样activeElement并修复。未选方向、未独立设计审核、未授权生产实施。
- **失败/资源完整保留**：首次样稿patch serializer未保留无末尾换行SVG的边界，reverse patch实际1；新命令/补丁加入规范no-newline标记后，副本精确回v1全部hash再重建v2，均0。旧失败、半完成验证copy、v1/v2文件、4张原始浏览器截图均保留。tab4关闭，两只自有loopback静态样稿server均0退出；它们不是RWI后端/输入桥。UIOS旧Windows合同release-check/report仍1/1，不改合同骗绿，不把样稿当正式release/fidelity。
- **源码/部署/提交事实**：Rust478 hash与原1328 passed/0 failed/11 ignored完整门仍相同；F59的ad6c16f/c00355f已正常push到公开PR1，精确head双平台非桌面CI通过。本轮仅追加验收/探索与当前文档，后续统一合理commit，不为每个动作再触发Action。MCP安装4ec…、Agent F41/PID97795、签名/四权限/CA/配对/Host配置未动。F56同冻结输入B/M/R/reapply不支持/摘要/不支持/摘要、child全0，过滤0/14/0/14保留；本文档标记另做1/0/1/0及同四角色copy回滚/严格重建，不重放Native输入。
- **范围与新鲜度不缩减**：本次跟踪文档更新发生在F63→F65研究使用/渲染之后；F63原始pass与F65构建时verify0是当时事实，原hash链不改。后续新material设计必须重新校验工作状态/研究新鲜度，不能把旧pass无条件当当前授权；已知样稿焦点修复只针对冻结v2行为，不是新生产风格授权。真正Host image/PiP、严格active-chat、AppKit hover/键盘/VO、Unicode/IME、第三方cold hover、执行中前后台/Command+Tab/冲突/模态/隐藏/层叠与分范围资源性能余项仍在。用户休息，不要求配合、不代签选择。full_goal_complete=false。
- 原生验收：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f64-native-live-pointer-acceptance-2026-10-16/README.md；两方向与实际QA：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f65-live-controls-design-exploration-2026-10-16/README.md。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F62_NATIVE_CONTROLS_CI_CURRENT -->
## 当前：原生小窗隐藏／关闭语义按钮自主验到；新MCP提交的双平台CI成功 · 2026-10-16

- **不再等待人工配合**：F61新专用Receiver61留在虚拟屏；只观察/操作它自己的Native Live浮层。真实snapshot获396×400原生PNG与两个AXButton，Native回读198×200pt。一次“隐藏预览”AXPress后独立status=hidden/user_hidden=true、panel/image清除、worker未结束；一次明确API resume后原尺寸恢复/继续出帧。新snapshot后一次“关闭预览”AXPress，独立status=stopped/requested/worker_done=true、panel/image清除，浏览器真实结束/按钮disabled，源窗口仍在。不是API stop冒充X动作，也不是回执即目标成功；是语义AXPress而非物理pointer/hover。
- **实际原图和清理**：源PNG仍1320×1104，Native浮层原图已保存；未截用户整个主屏。两原始按钮操作终态/资源释放，两绑定detach；源无button/drag输入、计时自然exit0，精确PID 0窗口/ps1且stdout/stderr空，原11924/window421前台身份不变。最初误用rtk wrapper PID88126的0窗口原样保留，按fixture stdout的实际PID88127做新发现才绑定，不猜身份、不激活、不重放。
- **合理分批已推送**：ad6c16f为显式snapshot摘要/参数诊断，c00355f为此前自主验收记录，一次普通push到公开仓库既有PR1；精确index全部478 Source与已执行1328 passed/0 failed/11 ignored的fmt/workspace/Clippy/architecture一致。新head c00355f的PR CI 38806909293 macOS/Windows两个非桌面job成功并回读评论，不借用旧fe7 CI。本F62新状态文档仍是本地后续工作，不因每个验收项再触发一次提交/Action。https://github.com/DestroyedTeam/RealWorldInteraction/pull/1
- **运行态/回滚不改口**：安装MCP仍F57 SHA4ec55ceb68df41eaf4664fddb51ce197bfcef825b18eb2940e0a3002ac0c5e25；当前聊天旧schema未强制刷新。Agent F41/PID97795、签名/四权限/CA/配对/Host配置未动。Rust478未改，F56同冻结输入B/M/R/reapply 不支持/摘要/不支持/摘要、child均0，测试0/14/0/14保留；本次只对文档标记做1/0/1/0及独立copy回滚/严格重建，不重放Native输入。
- **外观与整体验收继续**：F60已绑定原始context/protected hashes开始当前公开参考调研，独立review、六条catalog/样式方向尚以各自真实结果为准，不把研究启动当通过。真实Host图像/PiP、严格active-chat绑定、Native pointer/hover/键盘/VO、用户方向选择与观看、Unicode/IME、第三方cold hover及剩余前台冲突/隐藏/层叠矩阵仍未全部验收。用户休息，不发起配合请求，不伪造选择/Host事件。full_goal_complete=false。
- 原生截图/逐步报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f61-native-live-controls-acceptance-2026-10-16/README.md；CI/评论回读：/Volumes/ChatGPT/Real World Interaction/work/f59-validated-snapshot-mcp-git-batch-2026-10-16/PR_RESULT.json。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F58_COMPACT_NATIVE_LIVE_CURRENT -->
## 当前：198×200pt真实Native小窗已自主回读，浏览器隐藏/恢复与API停止通过；Host PiP仍待完成 · 2026-10-16

- **本项确实显示了Native画面**：新专用Receiver58仅在虚拟屏，普通loaded computer.live start返回真实浏览器URL。open_in_codex仍queued，实际CUA在独立IAB创建控制页后，其真实JS发布可见性；未伪造presence/调用UI-only工具。Native回读窗口2396在MacBook内建屏、bounds=[1578,921,198,200]、image_present/visible/on_screen均true、已呈现61帧；不是只拿200pt常量或viewer地址当显示证明。
- **动作与边界逐项核对**：真实页面按钮隐藏后，Native presentation_suspended=true、panel/image清除；页面恢复后又呈现91帧、相同198×200pt。到期前明确RWI API stop回reason=requested、worker_done=true、panel/image清除；浏览器结束提示且按钮disabled。没有点击Native X或验hover样式，也没有证明隐藏期间零采集、用户看到、真正Host图像播放器/PiP、实际切任务或严格active-chat身份。浏览器兼容路线仍依赖其页面可见性，不替代用户要求的会话内实现。
- **清理/错误完整保留**：测试源没有键鼠输入，临时浏览器tab关闭，源程序自然exit0、精确PID0窗口/ps1且stdout/stderr空、detach，原11924/window421仍前台。getTab最初找不到；创建tab赋值报错但真实tab已经创建，随后只重新选已有tab、不重复创建。五个当时的控制响应均终态/释放，晚查start引用返回execution_ref_expired，不能据此猜未执行/终止；以前述原响应及worker状态为证。
- **截图不混用**：实际浏览器终态JPEG22032 bytes已原样保存并回读；它不是Native浮层外观图。源窗口单次PNG仍1320×1104原样，采集2048细节策略未降低。Native小窗Machine尺寸/显示与截图清晰度分开，官方未发布的精确按钮/尺寸不冒称1:1。
- **新版MCP安装事实不变**：F57已安装SHA4ec55ceb68df41eaf4664fddb51ce197bfcef825b18eb2940e0a3002ac0c5e25，候选/安装后codesign与固定驱动均0；只MCP文件改变。当前loaded schema仍无snapshot.text_projection，不强塞参数或全局重启。Agent F41/PID97795、稳定签名、四权限/CA/配对/Host配置不动。Rust478字节未改，原1328/0/11/47完整门与F56模式B/M/R/reapply false/true/false/true及0/14/0/14保留；本节文档仅另做状态恢复/重建。
- **完整目标仍在**：Host image/PiP、严格任务切换、Native按钮/视觉样式、Unicode/IME、cold hover、前台冲突和隐藏/层叠矩阵继续；F53/F54/F55结果与负例、公开仓库/PR/CI事实不改。用户休息，无人工配合、Native输入重放或伪造UI事件。full_goal_complete=false。
- 报告与实际浏览器图：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f58-native-compact-live-browser-acceptance-2026-10-16/README.md。

--- 以下旧历史完整保留，仅为当时状态 ---

<!-- RWI_F57_SNAPSHOT_MCP_DEPLOY_CURRENT -->
## 当前：Snapshot精简MCP已安装，候选及安装后新进程验证通过；当前Host仍旧schema · 2026-10-16

- **实际部署**：Source478 release构建退出0，候选与安装后codesign --verify --strict均0；同一冻结Rust驱动、真实MCP进程＋临时私有合成TLS设备在候选/安装后均验到snapshot参数与实际精简文本、完整按钮/坐标/PNG及具体参数错误。用户级MCP二进制SHA由236e0e43…变为4ec55ceb68df41eaf4664fddb51ce197bfcef825b18eb2940e0a3002ac0c5e25，旧文件已保留。不是重放F55 Native输入，也不是当前Host已刷新证明。
- **仅中性MCP改变**：保护表12项中只有MCP executable改变；Agent仍F41 PID97795/instance dc4e9c72-3a99-4e6d-9163-6e3f134a1ee7。当前加载RWI实测service healthy、macos、辅助功能/监听/发送/截屏四权限仍true；不重启Agent/Codex、不换签名叶、CA/私钥/配对/profile或Host配置。
- **会话缓存边界**：本任务当前实际工具定义仍未列出snapshot.text_projection，原desktop context2846e997…仍在。没有向旧schema塞新字段、没有强制全局MCP重载或宣称热刷新；已安装的新进程能力与当前Host加载状态分开记录。用户休息，不请求人工配合。
- **验收闭环保留**：F56实际BASELINE不支持→MODIFIED精简→独立复制ROLLBACK不支持→REAPPLIED精简，四个同一冻结驱动exit0；过滤测试0/14/0/14，全部exit0，当前Rust478输入hash不变，原fmt/workspace/全targets全features Clippy(-D warnings)/architecture 0000与1328 passed/0 failed/11 ignored/47 suites仍有效。本节只改文档，不把既有Rust门伪装成本轮重跑；新文档标记与同四角色另做恢复/严格重建。重复文本4113→929（合成真实MCP）及4994→1276（F55已存packet/原PNG）只代表JSON文本，图像及结构化按钮/坐标/未知字段保持，不外推token/CPU/Native速度或GUI成功率。
- **整体任务未收窄**：真正Host Live/PiP与200pt实际呈现、隐藏恢复关闭/切任务/严格chat绑定；Unicode/IME、cold hover、前台冲突与隐藏/层叠矩阵继续。F53执行中前后台连续拖拽、F54模态保护、F55系统面板与后台Colors/uncertain回执负例、F51公开仓库PR/CI事实全部保留。full_goal_complete=false。
- 部署原件：/Volumes/ChatGPT/Real World Interaction/work/f57-snapshot-summary-neutral-mcp-deploy-2026-10-16/RESULT.json；代码/回滚原件：/Volumes/ChatGPT/Real World Interaction/work/f56-snapshot-structured-summary-2026-10-16/same-four-roles380/ROLE_RESULT.json。

--- 以下旧历史完整保留，仅为当时状态 ---

<!-- RWI_F56_SNAPSHOT_SUMMARY_CURRENT -->
## 当前：Snapshot结构化感知的精简输出源码已实现；实机面板结果与负例保留 · 2026-10-16

- **新增精确字段**：computer.snapshot.text_projection=structured_summary_v1，仅供读取structuredContent的客户端显式选择。缺省保持原完整文本。只把content.text中的elements/mapping/coverage/consistency重复大段改成明确的structuredContent指针；完整结构化控制、坐标、原Native IDs、未知字段和PNG字节不改。不缩短或重新绑定Native句柄，不新增缓存、事件或调用。错误/不确定/围栏/visual-only/语义无图/缺失形状保留完整文本，小消息不扩张。
- **修正误导的参数提示**：Snapshot先区分Serde字段/类型错误与真正的max_edge/limit范围错误。未知字段不再被一概说成分辨率/数量越界。新mode错误在Native路由前拒绝；不是放松Native前置条件或自动重试。
- **实际MCP证据**：同一个冻结Rust协议驱动、真实MCP进程和独立临时固定证书TLS合成设备，默认文本与结构化内容保持一致，12按钮及坐标/原PNG相同。基线mode未公布且拒绝，修改后公布并实际输出summary；未知参数具体提示false→true。合成同数据的成功默认文本4113→按需929 bytes；已录制F55原样PNG/metadata数据在Rust序列化链上4994→1276 bytes。数字仅为重复JSON文本字节，不是token、Native捕获/动作耗时、CPU或模型准确率。13单元边界＋1协议断言通过，另有固定驱动观察项；全量门/独立恢复以实际记录为准。
- **原失败未抹去**：最初基线脚本期待原始Serde文案而实际得到旧通用范围提示，outer exit1；离线过滤0与原MCP回执保留，不凭已消失PID猜子进程退出码。改用真正隔离TLS驱动观察，未重跑原基线脚本。首次13单元通过但协议101揭示convenience提前返回绕开投影；只补正确入口接线，未放宽断言/门禁。诊断101与后续暂存断言1也保留。
- **F55实机面板范围**：专用Receiver55后台Colors对象存在但不在on-screen目录的负例保留。明确前置自有应用后，分别发现Colors/Fonts，精确绑定、移到虚拟屏、关闭。Files AXPress原回执为uncertain/-25204，后来独立观察确认只打开一次原面板，只按Cancel，completion_response=0；从未再次打开/选择文件或换输入路线。9个原操作全部终态/释放，4绑定detach，应用自然exit0，精确PID0窗口/ps1空输出；没有把这些标准AppKit个例升级为所有系统/第三方面板通过。
- **部署与整体边界**：本节为源码/协议验证状态，F56尚未安装或重启Host；当前加载工具schema不能冒认新增字段已刷新。Agent仍F41，F50用户级MCP及CA/配对/权限/Host配置不改。Live真正Host图像播放器/200pt效果/隐藏恢复关闭/切任务与严格chat绑定、Unicode/IME、第三方cold-hover、冲突/隐藏/层叠完整矩阵继续；F51公开仓库/PR/CI已完成事实保留。用户休息，不请求人工配合，不伪造presence，不重放输入。full_goal_complete=false。
- 证据：/Volumes/ChatGPT/Real World Interaction/work/f56-snapshot-structured-summary-2026-10-16/；/Volumes/ChatGPT/Real World Interaction/outputs/validation/f55-native-owned-system-panels-2026-10-16/README.md。

--- 以下旧历史完整保留，仅为当时状态 ---

<!-- RWI_F53_BG_FG_DRAG_CURRENT -->
## 当前：无人配合的执行中后台→前台拖拽已实测；Live仍分开验收 · 2026-10-16

- **F52负例保留**：自有Receiver收到一次5秒后台拖拽，独立记录1次按下/78次移动/1次松开，完整绘制且原操作释放。现代activate请求一次但前台始终11924，所以未达到执行中切窗；原请求不重放，不能把刺激无效推断为RWI不支持转换。
- **F53新刺激实测通过**：新窗口PID53944/cgwindow:2243与新请求身份，既有测试夹具显式legacy自激活。按下后约2076ms，25ms独立采样与接收端环境记录均见后台→前台53944；此时down1/moves32/up0/completed0，拖拽尚在执行。最终1/79/1、completed1、无孤立移动/松开/取消，实际蓝线完整。RWI约5235ms，其中act5216ms包含请求的5秒动作，不称作纯计算耗时。此项仅证明自有AppKit接收端连续性，不是真人Command+Tab/第三方通用兼容/原生系统DND。
- **回收与不打扰**：两个独立测试应用均自然exit0；各自exact-PID发现0窗口、ps退出1且stdout/stderr空、绑定解除；前台独立回读恢复原11924/window421。未操作游戏、真实浏览器或已有文档，未改权限/Agent/CA/配对/Host配置；没有把legacy激活加入生产默认路径或自动回退。用户休息，继续自主验收，不请求人工配合。
- **Live大小/官方对照**：F41已部署的双轴200pt上限、44pt命中区与原hide/close动作保持不变，截图原分辨率不随面板缩小。今日重新打开官方Computer Use文档，只能确认macOS后台与可移动PiP，仍无权威精确尺寸/完整按钮外观清单；200pt是RWI自己的机械参数，不冒称1:1官方尺寸。真实Host播放器/200pt浮层效果、隐藏恢复关闭/任务切换/严格chat绑定仍待实测；无组件presence伪造，不把空的expanded-tab列表当inline组件不存在。
- **其余计划保持**：后台Unicode/IME、cold hover/tooltip、前台全局快捷键、冲突/模态/系统面板/隐藏/层叠、分层耗时/输出与可靠性继续，不用本项收窄总目标。F49记录数据MCP错误flag的BASELINE/MODIFIED/ROLLBACK/REAPPLIED仍false/true/false/true；不是重放Native输入。F50磁盘新版与新进程通过不等于当前Host缓存schema已刷新。
- **已完成发布事实**：三个逻辑提交已正常push到engineering/governance-native-mcp，HEAD fe7ea52616171277b69c7c1610759a3e79c56fef；仓库已PUBLIC，PR1 OPEN，当前HEAD的macOS/Windows CI run38795424003 success。不重复push、不force/tag/release/merge。证据在work/f51-validated-mcp-logical-git-batch-2026-10-16。
- 本节仅更新状态文档，不改Rust运行行为；原有Source475/1313测试证据保留。本次另执行当前源码fmt/workspace/全targets全features Clippy(-D warnings)/architecture，结果以本轮实际门禁为准，不能等同GUI验收。full_goal_complete=false。
- 按时间的原样PNG与完整边界：[F52报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f52-native-background-to-self-foreground-2026-10-16/README.md)、[F53报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f53-native-explicit-own-foreground-2026-10-16/README.md)。[官方Computer Use](https://learn.chatgpt.com/docs/computer-use)、[PiP使用说明](https://learn.chatgpt.com/use-cases/use-your-computer-with-codex)。

--- 以下完整历史保留，旧“当前”仅为当时记录 ---

<!-- RWI_F50_ERROR_MCP_DEPLOY_CURRENT -->
<!-- RWI_F49_HOTKEY_ERROR_CURRENT -->
## 当前：无人配合Command+Tab与拒绝已验；错误呈现MCP已部署，新进程验到 · 2026-10-16

- F48只操作虚拟屏上两个自有Receiver：AX前置A→B，一次RWI全局cmd+tab后独立targets与两个接收端环境记录均回到A。4个系统键/修饰键事件、配对松开已记录；回执即时after仍是B，所以只用独立后读认定切换，不把发送返回当目标完成。切换后3个目标的旧定位失效，旧帧操作被unknown_frame在Native输入前拒绝；新帧独立语义正例Safe count 0→1。另一独立case携带旧B前台tuple时被foreground_changed在发送前拒绝，A保持前台。6个原操作终态/释放、两绑定detach、两个专用应用自然exit0；exact-PID库存各0窗口、ps exit1/stdout空，原11924/window421前台自然恢复。没有真人切窗证明，也没有对原应用发输入；3张实际1320×1104 PNG保留，不重新编码。
- 真实发现并保留：上项foreground_changed原生拒绝正确，但当前Host返回MCP isError=false，错误藏在receipt.dispatch_error。F49仅在当前computer.hotkey调用的公共invoke路径提升错误标志，并把缺失的根code/message从原错误复制；不覆盖已有诊断、不改原receipt/operation_ref/uncertainty，不新增调用/重试/输入权限。成功hotkey及成功computer.operation历史查询仍为非错误；同一路径覆盖直接MCP与JS trace，避免只修一个外层显示。
- 使用同一冻结Rust协议评估器与F48记录数据、实际MCP子进程＋synthetic pinned TLS：基线direct/JS错误标志false→候选true，根code=foreground_changed；原receipt保留、成功/历史查询false，3次Prepare/Execute无重试。这里消费旧回执数据，不重放真实键盘输入，也不把fixture协议结果冒称当前Host已刷新。
- 源码5个单元边界＋2个真实MCP进程协议测试通过；Source475完整fmt/workspace/全targets全features Clippy(-D warnings)/architecture为0000，1313 passed/0 failed/11 ignored。复制回滚、再应用与同四角色以本阶段实际记录为准。Agent仍F41；F50已原子部署中性MCP，安装后新进程验证通过，当前Host旧进程未重启，不需要人工授权或换证书。
- **部署/恢复闭环**：同一记录回执数据下direct MCP与JS错误标志false→true→false→true，4个冻结Rust评估器exit0；成功调用与历史查询始终false，完整原receipt不改。F50 release候选及安装后协议复验均通过，安装后真实Mac只读连接也exit0；仅用户级MCP executable受保护hash改变，Agent、CA/配对/Host配置和权限没改，旧文件保留。当前聊天旧进程未刷新，不冒称它已变新。原件：/Volumes/ChatGPT/Real World Interaction/work/f50-hotkey-error-mcp-deploy-2026-10-16/RESULT.json。
- F47有界只读耗时：每模式3次预热、20次交错采样，default中位8.005ms（6.157～9.923），summary 7.592ms（6.149～9.927）；单进程MCP/stdIO/JSON＋真实Mac Describe/TLS范围，不是Native输入/Live帧率/CPU/P99或速度优越性证明。JSON中位34046→21279 bytes，保留完整结构化信息；Native观察和动作耗时仍分别统计。
- 剩余目标未缩减：真实Host image/PiP与200pt浮层效果、隐藏恢复关闭/任务切换/严格chat绑定；后台Unicode/IME与第三方cold hover/modern tooltip负例；执行中前后台转换、冲突/模态/隐藏/层叠完整矩阵及PR流程。用户休息，不请求人工配合；不把模拟Command+Tab升级为真人输入连续性。full_goal_complete=false。
- 原始证据：/Volumes/ChatGPT/Real World Interaction/work/f48-native-owned-command-tab-2026-10-16/NATIVE_RESULT.json；/Volumes/ChatGPT/Real World Interaction/outputs/validation/f48-native-command-tab-2026-10-16/chronological；/Volumes/ChatGPT/Real World Interaction/work/f49-hotkey-receipt-error-2026-10-16/probe-baseline/RESULT.json；/Volumes/ChatGPT/Real World Interaction/work/f49-hotkey-receipt-error-2026-10-16/probe-modified/RESULT.json。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F46_NEUTRAL_SUMMARY_DEPLOY_CURRENT -->
## 当前：新版摘要MCP已原子部署并由新进程验到；本聊天旧进程未刷新 · 2026-10-16

- **不再请求人工配合**：用户休息；后续用专用授权夹具、离线门和可自动回读的实机检查推进。没有自行解锁、重新授权、操作游戏/已有文档，synthetic切窗也不会被写成真人事件。
- **实际部署**：中性MCP文件已原子替换到用户/Host级固定路径；release候选与安装后新进程均验证structured_summary_v1成功，子进程exit0，代码签名verify为0。仅该MCP受保护文件hash改变；旧文件保留。Agent仍F41 PID97795/instance dc4e9c72-3a99-4e6d-9163-6e3f134a1ee7；稳定代码签名、CA/配对、profile、Host配置与四项权限均未改。没有停止/重启Codex，也不把磁盘新文件冒称本聊天已重载。
- **输出与兼容性**：computer.targets.text_projection新增structured_summary_v1。安装后只读Mac样本文本＋结构化JSON 34042→21276 bytes（约37.5%），完整结构化身份/权限/按钮/坐标/未知字段保留；缺省与exact_duplicates_v1兼容行为不变。仅JSON字节，不是token节省或模型准确率/Native输入吞吐结论。
- **验收链完整**：同输入实际MCP BASELINE拒绝新枚举→MODIFIED返回摘要→复制回滚后再次拒绝→重新应用再次摘要；四个子进程均exit0，REQUESTS摘要完全相同。定向测试0→12→0→12，全为0；Source473完整fmt/workspace/Clippy/architecture为0000，1306 passed/0 failed/11 ignored。首轮transport测试101、architecture603>600/1均原样保留；修正按职责移动投影序列化，没有抬高架构门。375路径同四角色、全局81原有/294原始缺失、严格patch重建和Root/M回滚拒绝均实测。
- **Live小窗边界**：Native双轴上限220→200pt已随F41部署，保留44pt命中区、隐藏/关闭既有动作，截图细节分辨率不随小窗下降。机械尺寸测试的220→200→220→200历史实测保留；真实Host画面/PiP、200pt实际浮层渲染和切换/关闭仍不伪称通过。今日再次核对[官方Computer Use说明](https://learn.chatgpt.com/use-cases/use-your-computer-with-codex)：只明确macOS后台、可移动PiP与可选宠物关联，未给出固定窗口尺寸/完整按钮清单，因此200pt是本产品参数，不冒充官方精确值；不新增宠物入口。旧Windows UIOS草稿与独立研究未通过结果保留，read-only release-check/report仍为1，不宣称正式UI发布。
- **余项没有缩减**：实际Host image player/严格chat绑定、Live隐藏恢复关闭；Chrome后台完整Unicode/IME原缺字；第三方cold hover/modern tracking；前后台/Command+Tab/冲突、模态/隐藏/层叠窗口以及分范围耗时/资源。下一步对新安装MCP的已选Mac只读调用做有界交错采样，明确metadata wall-time与Native输入/Live耗时的区别，再继续真实窗口验收；不让一个精简修复替代整体验收。full_goal_complete=false。
- 原始证据：/Volumes/ChatGPT/Real World Interaction/work/f45-targets-structured-summary-2026-10-16/same-four-roles375/ROLE_RESULT.json；/Volumes/ChatGPT/Real World Interaction/work/f46-neutral-summary-mcp-deploy-2026-10-16/RESULT.json。上次远程CI仅覆盖9994643旧提交；本次Source473尚未提交/推送，不冒称远程已验到新代码。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F45_TARGETS_STRUCTURED_SUMMARY_CURRENT -->
## 当前：新显式摘要模式真实MCP样本减少约37% JSON重复；默认兼容输出与完整结构化信息保留 · 2026-10-16

- **问题已按真实链路定位**：F43新进程连接当前F41 Agent成功，52总工具；旧exact_duplicates_v1请求被接受但文本仍17019 bytes、与structuredContent完全重复。现设备state.service是healthy字符串，旧精确别名器只处理runtime_status／service_process_status相同对象，因此按原设计回到完整输出；不伪称旧选项压缩成功，不把它当Native执行失败。
- **新增text_projection: structured_summary_v1**：仅显式选择、且消费完整structuredContent的调用方使用。缺省仍为完整JSON文本，exact_duplicates_v1语义保留；无效/未知模式在Native RPC前拒绝。只精简content.text中的capabilities／executor_features等大块说明，逐项标明structuredContent内原路径；完整结构化数据不删，完整target/identity/runtime权限、controls/buttons/坐标及未知字段保留，其他工具不受此模式影响。不缩短Native句柄、不新增输入权限、不改Agent/配对/Host配置；短小/异常/图片回复或不省体积时保留旧完整文本，不能用摘要替代完整结果。
- **实际同一组请求**：旧二进制对structured_summary_v1返回invalid_arguments；新候选返回accepted_summary，两个MCP子进程均exit0、相同REQUESTS.json摘要。当前Mac只读样本default文本17023 bytes；摘要4257，structured JSON17025完整保留；文本+structured从34046→21282 bytes，约37.5%。这是JSON字节、一次readonly MCP/TLS样本，非token数、非模型理解力/吞吐/SLA或Native点击/采集速度提升。当前会话仍旧MCP，新模式尚未作为Host内已部署验收。
- **覆盖与失败不遮掩**：新增10个纯函数/模式测试＋2个真实MCP子进程/pinned TLS synthetic描述测试，覆盖默认兼容、无效类型/未知设备零peer调用、当前service形状、结构化数据与控件坐标保留、离线/未知字段、图片/错误/标记碰撞、巨大整数一致和不扩张文本。首轮10 unit＋1 transport通过、1 transport失败/101，确切原因是不同RPC的transport计数与缓存ref/指纹本就变化；只在跨RPC比较中验证并排除5个单调计数和3个每次生成缓存字段，仍比较其余全部数据。单次formatter的structuredContent精确相等另有严格测试，不放宽产品校验，不伪造全树跨RPC相等。
- **标准与部署边界**：[MCP工具规范](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)为兼容旧客户端建议结构化结果同时附序列化JSON文本，因此保留默认行为，新增明确opt-in，而不是悄悄改所有客户端的数据格式。Agent仍F41 PID97795，200pt上限/四权限的既有实测保留；本阶段无GUI/输入/截屏或Host重启。Source473完整门与同四角色复制回滚、再应用以及同输入真实MCP回滚probe以实际事件为准，不把候选写好当部署。
- **完整门首轮失败已保留**：fmt、workspace与Clippy为0，architecture为1：gateway.rs 603行超过600。将本次文本投影序列化/体积门移入既有presentation模块，保留gateway入口、默认语义与全部测试；不抬高上限，重新执行完整门并记录修正前后事件。
- **完整剩余范围仍在**：真正Host画面/PiP与实际渲染、隐藏恢复关闭/任务切换/严格chat绑定；Chrome后台Unicode原缺字、cold hover/modern tooltip、前后台/Command+Tab/冲突/模态/隐藏与资源/耗时优化继续。用户休息，不请求人工配合，不用synthetic事件伪称真人事件。full_goal_complete=false。
- 证据：/Volumes/ChatGPT/Real World Interaction/work/f45-targets-structured-summary-2026-10-16/native-baseline/RESULT.json；/Volumes/ChatGPT/Real World Interaction/work/f45-targets-structured-summary-2026-10-16/native-modified/RESULT.json；/Volumes/ChatGPT/Real World Interaction/work/f45-targets-structured-summary-2026-10-16/F45_FINAL_MODIFIED.command_execution.json。

--- 以下旧历史按当时状态完整保留 ---

<!-- RWI_F42_ACTUAL_SMALL_NATIVE_DEPLOYMENT_CURRENT -->
## 当前：200pt原生预览与后台图像基础已实际部署，四权限保留；Host播放器仍未完成 · 2026-10-16

- **真实部署，而非候选已写好**：F40按Source471／同373角色完整源码与1294项通过结果构建Agent和中立MCP，7个build/sign/strict-verify实际exit0；F41在新鲜独占协作lease、全context durable终态／资源检查及旧PID/birth/instance/hash复核后原子替换Agent。新PID **97795**、instance **dc4e9c72-3a99-4e6d-9163-6e3f134a1ee7**、签名二进制SHA256 **96683d03db1b6e383266538fd9a2ad1ec5f1fe95bf6757956f1a4e7ff0cbc9fc**。实际加载的RWI再次targets确认新实例、AX／listen_event／post_event／screen_capture四权限true，input_domain_fenced=false。原leaf24B346A95EC8F450F7D8433A2E1876568DBCB2F8继续复用；CA／配对／Host配置没改，只保护表中Agent executable变化，无授权重置或人工配合。不声称HID或所有Live空闲硬件证明。
- **本次“稍微小一点”已进入安装二进制**：MAX_PREVIEW_WIDTH_PT与MAX_PREVIEW_HEIGHT_PT 220→200pt；高清PNG／max_edge、44×44pt点击区、4pt间隔、既有eye.slash／play.fill／xmark动作和无激活逻辑不变。不是复制未经测量的Computer Use私有像素规格。Native原生窗口实际观看仍未在本轮证明；不能把参数部署、单元测试或旧F35原图当成新浮层/PiP已经显示。
- **同输入真实恢复与再应用**：旧几何5 tests→新6→独立copy回滚5→严格补丁再应用6，四次均exit0，精确assert分别约束220／200／220／200pt；原Source471所有hash恢复后再与新Source471匹配，Root与已安装文件未被此copy回滚触及。另新增尺寸／44pt控制2 tests保持0→2→0→2；完整fmt/workspace/Clippy-all-targets-all-features(-D warnings)/architecture为0000、1294 passed／0 failed／11 ignored／45 suites，12项旧架构债务没抬限。首次一处旧宽屏高度golden漏改导致真实101，按实际probe的132.6328125修正，原容差1e-6不变，保留错误事件。
- **MCP与Host分开报告**：当前安装MCP仍62b20999…且本任务未热刷新；F38候选实际新进程使用原production profile，仅initialize／tools/list／mac-host targets，退出0；52个总工具=50个模型可见＋2个app-only。这是新进程协议／只读Native连接验证，非当前Host已加载新版、非GUI操作或模型理解力实测。单次init2.14ms、list4.49ms、targets44.82ms仅当时cold MCP＋TLS只读样本，不是Native采集/输入/吞吐/SLA比较。targets文本与structured各16864 bytes的重复已实测，后续优化不得丢身份、权限、错误、按钮或坐标；JSON bytes不是token数。
- **研究与用户休息约束**：F37独立实时打开7份官方资料，只确认macOS Computer Use有可移走PiP，未证明精确尺寸／完整按钮清单；Standard调研与独立review未通过（insufficient／TASK_STALE／PROPOSAL_INSUFFICIENT；无签名pass），不拿它授权整套视觉改造。现Windows UIOS draft也不是本Mac/Host设计，release-check/report非零如实保留。本次只有机械大小修正；没有伪造真人切窗、组件presence或验收，也不再让用户睡前反复人工配合。
- **后续完整范围不丢**：真正Host画面组件/PiP、实际渲染与隐藏恢复关闭/任务切换/严格chat绑定；Chrome后台Unicode23/19原缺字；cold hover／modern tooltip；前后台／Command+Tab／冲突／模态／隐藏；MCP输出、耗时及资源回收、合理PR批次继续。host_image_only后台基础已随Agent部署，但当前控制卡没有播放器，MCP未接线前不启用空白Host模式，不宣称上述项目已完成。full_goal_complete=false。
- 证据：/Volumes/ChatGPT/Real World Interaction/work/f41-small-live-agent-deploy-2026-10-16/RESULT.json；/Volumes/ChatGPT/Real World Interaction/work/f41-small-live-agent-deploy-2026-10-16/POST_DEPLOY_LOADED_TARGETS.raw.json；/Volumes/ChatGPT/Real World Interaction/work/f41-small-live-agent-deploy-2026-10-16/LEGACY_SIZE_ROUNDTRIP_RESULT.json；/Volumes/ChatGPT/Real World Interaction/work/f39-smaller-native-preview-2026-10-16/same-four-roles373/FULL_REGRESSION_RESULT.json。

--- 以下旧记录保留当时状态，不能把旧“尚未部署”覆盖本节实测 ---

<!-- RWI_F39_SMALLER_NATIVE_OVERVIEW_CURRENT -->
## 当前：原生 Live 既有双轴上限220→200pt，高清源图与44pt控件不变 · 2026-10-16

- **按“稍微小一点”做机械调整**：仅把 MAX_PREVIEW_WIDTH_PT／MAX_PREVIEW_HEIGHT_PT 从220降到200，保持已有按源比例适配、透明留白、48pt标题区、44×44pt点击区及4pt间隔；hide／resume／close行为、SF Symbols、无激活/无输入与源窗口身份完全不改。不是全新风格，也不是猜测或照搬Computer Use的官方像素尺寸。
- **质量与体积解耦**：只改观看面板大小，不改 max_edge／PNG编码或采集分辨率。Source471已有源1320×1104的实际窗口原图证据保留；新的纯几何测试分别打印4种capture edge×4种源比例的真实 panel_size 结果并验证比例及控件不重叠，不能把它们当作已看见原生浮层或Host PiP。
- **研究不伪装验收**：独立F37实时打开7个官方来源，确认Computer Use macOS有可移走的PiP；未找到权威精确尺寸/完整按钮清单。Standard Style Catalog证据不足已明确insufficient，不能授权材质/图标/Host播放器的全面视觉改造；本次只执行现有大小上限这一机械请求。用户休息，无人工配合请求。
- **部署边界**：F38 Source471的Agent与中立MCP已用原稳定证书构建并严格验证，7命令exit0，未安装。当前加载Agent仍F35／MCP仍旧版，F39尚未部署；正式Host图像播放器、真实可见性/隐藏恢复关闭/任务切换/严格chat绑定仍待完成。完整前后台、Unicode缺字、cold hover、模态/冲突等计划保留，不因本次调整关闭。
- 源码与独立回滚证据见 /Volumes/ChatGPT/Real World Interaction/work/f39-smaller-native-preview-2026-10-16/；full_goal_complete=false。

--- 以下完整旧历史按当时状态保留 ---

<!-- RWI_F36_DISPLAY_FREE_HOST_BACKEND_CURRENT -->
## 当前：缓存图像 Agent 已部署；无物理预览屏的 Host 后端源码通过，真实播放器尚未完成 · 2026-10-16

- **部署已实际发生**：F35 使用既有稳定签名证书部署 Source470 Agent，PID77210／instance ec563f07-9ef8-4bcc-affc-d85b6d08e354，二进制 faca2188d3b65905d1cd33238cb13626b61b0b6b10879bca31ba25bfdb4f41ff。已由当前加载的 RWI targets 实测 cached_live_image_v1 及 AX／监听／发送／截屏四权限有效；仅保护表中 Agent executable 变化。CA、配对、证书和 Host 配置未替换；MCP 仍是旧安装 62b20999…，0a1d557…候选未安装、未声称当前任务热刷新。
- **F36 真正修改的是内部 LiveOptions.host_image_only**：仅供未来适配器图像播放器，要求有效 Host view binding、拒绝携带 Native viewer display；Host 路线不枚举预览显示器、不创建额外 Native 面板，仍保留同一个 export_latest PNG Arc。hide／pause／stop／presence 超时撤销图像。原 Native 模式继续要求显式 display，模型公开 schema 不暴露内部模式；模型绕过传 true／false／null 都在 RPC 前拒绝。源窗口身份、权限、精确捕获及无重放约束不变。
- **源码验证与原失败保留**：Core3／Native8／MCP1 新测试，原 BASELINE 均0。完整 fmt／workspace／all-targets-all-features Clippy(-D warnings)／architecture 均0，1292 passed／0 failed／11 ignored／45 suites；12项既有架构债务未抬限。首次巨大 json! 宏编译101真实保留，改为单独赋值新增 capability，不提高 recursion limit。相同四角色的独立复制恢复与再应用继续保留原81 PRESENT全球基线，新增路径记为ABSENT，不能把源码测试当作 Host 渲染或应用兼容阳性。
- **自主原生回归已实际运行**：F35 自有 Receiver PID84541 位于 BetterDisplay UUID13E4E9B0-47F2-4043-9CDC-878D5441BD41，仅 discover／attach／show_live／capture_visual，无键鼠输入。原始精确窗口 PNG 为1320×1104、120832 bytes、SHA256 a514666eb6af6089569ec2e8bf8ca7ee743d87b1d77d66eeb931a68ace5f1c03，未缩图重编码。它是单次窗口捕获，不是 Live 播放证明；MCP Apps 面板列表实际为空，Live 0帧且挂起，未伪造组件 presence。原 Live 已 duration_expired／worker_done，原 start operation 回读 terminal／resources_released；已 detach。Receiver 原4分钟生命周期正常结束exit0，不操作用户游戏、文档或已有浏览器。
- **热刷新与句柄边界**：旧 root 只读 discover 实际 resource_unknown；重新 targets 同一调用内立即 discover 成功，未重放输入，也未据此猜测精确过期原因。官方 app-server 有 config/mcpServer/reload，但本机 CLI control socket 实际 ENOENT／exit1，且 schema 无 RWI 单服务参数；未开启并行 daemon、全局重启其它 MCP 或改 Host 配置来冒充 RWI 热刷新。
- **还没有完成的部分**：当前 HTML 仍是控制卡，F36 不接通 blank card 的 host_image_only，也未部署 F36 或声称 PiP／Host 实际画面／严格 chat 绑定／隐藏恢复关闭／任务切换通过。既有 Native 220pt 是历史独立实现，不是 Host 图像播放器。下一步继续真实播放器及更紧凑的隐藏／关闭，再推进 Chrome 后台 Unicode23/19 原缺字、cold hover／modern tooltip、前后台／Command+Tab／冲突／模态／隐藏与分层耗时及输出优化；full_goal_complete=false。用户休息，不再要求人工配合，自动化也不伪造真人事件。
- 证据：/Volumes/ChatGPT/Real World Interaction/work/f35-cached-live-agent-deploy-2026-10-16/RESULT.json；/Volumes/ChatGPT/Real World Interaction/work/f35-cached-live-agent-deploy-2026-10-16/native-live/；/Volumes/ChatGPT/Real World Interaction/work/f36-host-image-mode-2026-10-16/REPAIRED_FULL_REGRESSION_RESULT.json。

--- 以下旧历史按当时状态完整保留，不倒改历史结论 ---

<!-- RWI_F33_CACHED_LIVE_IMAGE_CURRENT -->
## 当前：真实MCP子进程＋固定证书TLS的图像协议5项通过；真正Host画面仍未完成 · 2026-10-16

- **实际链路测试**：新增crates/rwi-mcp/tests/live_image_transport.rs，真实启动rwi-mcp子进程、JSON-RPC协商MCP Apps、临时私有目录内独立TLS synthetic peer。5项覆盖app-only工具与伪页拒绝、非Apps Host零RPC拒绝、精确PNG仅_meta且unchanged不重复图片/关闭撤销、held图像RPC期间hide/resume仍可返回并丢弃旧像素、Agent instance变化在固定连接transport先拒绝。仅synthetic 1×1 PNG，绝非用户截图或原生兼容阳性。
- **首次失败保留**：初轮4通过1失败/101，错误预期以为变化instance会抵达Gateway response_revoked；实际Native Link连接绑定在client.rs342–344先以device_reply_binding拒绝，Gateway诚实回live_image_transport_unavailable。只改这一测试的确切错误预期并保留无_meta/仅1次cached RPC断言，不改产品或放宽重放/身份校验；修正后5通过。
- **真实同输入回滚**：新测试过滤器BASELINE0→MODIFIED5→ROLLBACK0→REAPPLIED5，各退出0。Source470完整fmt/workspace/all-targets-all-features Clippy(-D warnings)/architecture见实际门禁；global原始基线仍81个存在/291个缺席。代码角色延用同一四路径，非新建替代角色。
- **耗时／输出只按测量范围**：本机synthetic70字节PNG样本模型content+structuredContent合计252 JSON bytes，_meta保存原PNG；测试时钟单次elapsed_ms0只是取整的loopback样本，不能外推原生捕获/实际UI/吞吐，更不是优于Computer Use的证据。没有降分辨率、没有截图重编码，也未新增模型工具图片负担。
- **交付边界**：本阶段未部署Agent/MCP，无Native窗口/输入/屏幕捕获或真实Host图像渲染；现HTML仍控制卡。下一项仍是真正图像组件与host-only无额外原生层、Host渲染/隐藏恢复/关闭/任务切换及严格chat绑定，不能用这5项替代。Native既有220pt与按钮证据仍保留；用户休息，不请求人工配合。
- **其余整体验收不丢**：Chrome后台Unicode23/19原缺字、cold hover/modern tooltip、foreground/background/Command+Tab冲突、模态/隐藏、MCP可读性/分层性能、合理commits/公开PR仍在完整计划中，full_goal_complete=false。
- 实际门禁：/Volumes/ChatGPT/Real World Interaction/work/f33-live-image-transport-2026-10-16/REPAIRED_FULL_REGRESSION_RESULT.json。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F32_CACHED_LIVE_IMAGE_CURRENT -->
## 当前：MCP组件专用PNG通道源码完成；实际Host播放器与host-only呈现仍待接线 · 2026-10-16

- **中立MCP新增app-only computer.live_panel_image**：仅在Host协商MCP Apps HTML时列出；严格ephemeral view_key/page与独立安全整数image sequence，不接受target/device/capture/input/visible/close等字段。复用已存在context直接发送Agent cached-only computer.live_image，不开新context，不走Prepare/Execute或模型JS fallback。
- **像素不进入模型文本**：单张image/png≤4MiB，核对base64尺寸／PNG头与尺寸≤2048／byte count／SHA／cursor后，白名单只写tool-result _meta["rwi/live_image"]，content/structuredContent无PNG，无resolver坐标、target、凭据或未知backend字段，也不进入presentation结果缓存。相同cursor只回unchanged。原PNG无重压／降采样，头检查不是完整PNG CRC校验。
- **可见性与并发**：每Gateway全局2个reader，每页1个inflight、≥250ms间隔，独立图片单调序列不占presence sequence。读取不延长原duration或1500ms presence。页替换、隐藏/过期后再恢复、移除/关闭、context/instance变化会使旧ticket无效；transport等待及PNG转换后再次核对并丢弃迟到响应。RAII释放配额，错误不返回backend原消息/图片；不清input writer/fence或借机capture。
- **实际源码验收**：新增13项pure MCP page/rate/epoch/envelope测试BASELINE0→MODIFIED13；同四角色独立副本另跑ROLLBACK0→REAPPLIED13。最终Source469完整fmt/workspace/all-targets-all-features Clippy(-D warnings)/architecture门禁见实际结果，旧架构债务不消失、不提高上限。首次fmt1为Rust if结构体literal缺括号；修正后首编译101为synthetic safe-integer负例数组推断i32，改成明确u64后继续。原错误stdout/stderr/退出保留，不伪称首次就过。
- **仍非完成的Live**：HTML仍是旧控制卡，未添加图像DOM、未请求PiP、未启用host-image无Native overlay模式，也未部署Agent/MCP；真实Host渲染、隐藏恢复/关闭/任务切换与严格active-chat绑定仍未验成。Source门禁不是Host UI阳性。已有Native220pt小层、44pt命中/28pt图标、隐藏/X与原图2048质量证据继续保留；用户无需醒来配合。
- **其他未完计划完整保留**：Chrome后台Unicode23/19缺字、cold hover/modern tooltip、前后台/Command+Tab冲突、modal/hidden、性能与MCP输出、合理commits/public PR继续。已装Agent34776/85b7cc3b/68f27345与MCP62b、证书/CA/四权限未改；full_goal_complete=false。
- 实际门禁：/Volumes/ChatGPT/Real World Interaction/work/f32-live-image-mcp-2026-10-16/REPAIRED2_FULL_REGRESSION_RESULT.json。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F31_CACHED_LIVE_IMAGE_CURRENT -->
## 当前：Agent只读Live图像sideband源码完成；MCP组件图像接线继续 · 2026-10-16

- **新增生产路径**：authenticated Call::Cached computer.live_image，严格target+LiveImageQuery；方法不进入普通模型catalog，不走Prepare/Execute，不在512条execution结果池积存PNG。只返回当前已缓存PNG的image-only白名单，精确保留PNG字节，不回坐标、resolver frame、input引用或配对凭据。
- **并发／回收**：独立2-reader semaphore不等待input/executor/live-control锁；每context最多16个target限流槽、每target≥250ms。close/reap须图像reader空闲；回包前复核closed。读取不清writer/fence，不capture、不续presence、不续原duration；相同cursor无PNG。Native backend同view/session/generation/1500ms presence/2s cache边界继续适用。
- **源码验收边界**：11个synthetic Agent测试新增过滤器BASELINE0→MODIFIED11；包含持有input+executor时独立读取、ownership/observe拒绝、strict输入、像素hash/4MiB/尺寸/cursor、并发/限流/关闭、旧context、catalog和input fence。完整实际fmt/workspace/Clippy(all-targets/all-features,-D warnings)/architecture门禁与同四角色副本rollback/reapply证据分别记录；不把fixture阳性当真实应用验收。Describe cached_live_image_v1仅声明RPC支持，Native controller仍需可用。
- **未伪造部署或UI**：本轮未部署／重启Agent/MCP，已装34776/85b7cc3b/68f27345与MCP62b保持。MCP app-only ephemeral page鉴权、metadata-only像素信封、Host真图像组件/PiP/清图/迟到丢弃与实际Host渲染/任务切换仍未完成；不能称控制卡已是播放器，不能以widgetSessionId冒充active chat id。无需休息用户人工配合。
- **完整目标不缩减**：Chrome后台Unicode原23/19不符、cold hover/modern tooltip、前后台/Command+Tab冲突、modal/hidden、性能/MCP输出和合理commits/PR继续；F29已排除默认CG序列化截断，不能把诊断结果称修复。full_goal_complete=false。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F30_CACHED_LIVE_IMAGE_CURRENT -->
## 当前：只读Live PNG缓存后端源码已实现；Agent／MCP／真正Host图像仍待接线 · 2026-10-16

- **实际生产源码基础**：Core新增typed LiveImageQuery／Cursor／Reply与LiveController::latest_image默认unsupported；macOS Native Live用同一Arc共享pending与export PNG，presenter取走pending后仍可读缓存，不拷贝PNG／不改2048源采样质量。只保留一份≤4MiB、接受后≤2000ms的导出缓存；较大／不匹配PNG头的新帧不保留旧导出，不降质兜底。头检查不是完整CRC验证。
- **已有身份／撤销边界继续**：Desktop controller先核对native user/security session/boot身份，再读取同Host view／generation／sequence。读取不抓屏、不选择窗口、不发键鼠、不续1500ms Host presence租期、不延长Live duration；相同cursor只回元数据。隐藏／暂停／停止／presence到期／source重绑均撤销后续读取；已送给客户端的旧字节不能被魔法抹除，后续UI还必须清图并丢弃迟到响应。
- **真实源码验收**：Native新过滤器BASELINE0→MODIFIED8，Core0→3；回滚／严格重应用由同一四角色独立副本另实跑。最终Source464 fmt／workspace／all-targets/all-features Clippy(-D warnings)／architecture实际0000，1251 passed／0 failed／11 ignored／44 suites，12项架构债务保留；未提高上限，live.rs保持600行内。
- **原错误与修正**：首次Native编译101/E0308，原recovery测试从pending取出的值已变Arc，但模拟capture_succeeded仍要求owned VisualCapture。仅此测试用Arc::unwrap_or_clone恢复原producer调用，未放宽产品类型或更改捕获器；原错误、失败测试原字节和Source464 manifest完整保留。
- **仍未完成，不替代目标**：本轮只落地缓存后端，尚无Agent sideband／MCP app-only image envelope／实际Host图像组件，也未部署或重启Agent/MCP，不能称用户已看见实时画面。下一项复用已存在Call::Cached隔离图像读取与5秒输入，保证不在execution结果池积存PNG；再接独立页能力与限流、真正图像组件／PiP以及Host渲染／隐藏恢复／关闭／任务切换实测。Native小层220pt、隐藏／X与原图质量证据保持。
- **完整计划继续**：F29已排除默认CG序列化截断假设，F28 Chrome后台23/19原缺字仍未修复；IME接收端、cold hover／modern tooltip、前后台／Command+Tab冲突、modal／隐藏遮挡、分层性能与MCP可读性继续。已装Agent34776／85b7cc3b／68f27345、MCP62b与证书／CA／配对／四权限仍原版本，暂无新Native GUI验收；无需休息用户配合，full_goal_complete=false。
- 原实际门禁：/Volumes/ChatGPT/Real World Interaction/work/f30-live-image-backend-2026-10-16/REPAIRED_FULL_REGRESSION_RESULT.json；实际8＋3源码测试不等于11个真实应用兼容阳性。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F29_SERIALIZATION_CURRENT -->
## 当前：默认CG序列化完整、keydown字符完整；不可把Chrome后台缺字归因于本段序列化 · 2026-10-16

- **实际新增Rust诊断**：在test-only nsevent_probe::key_memory::probe_key_constructor中，默认生产CG在任何AppKit字符getter前做CGEventCreateData/CreateFromData独立重建；另对公开factory的CG独立copy只覆写完整UTF16，再做独立序列化。原factory CG字段前后精确相等，nullable／phase／raw UTF16保留。专属Mutex只覆盖测试key诊断的TIS/TSM调用，不串行化全部Rust测试或产品输入。默认key_events函数体未改，0post／0窗口／0激活／0截图。
- **原始8 scalar×Down/Up共16事件的新结果**：默认CG原／序列化后均16/16完整；默认AppKit与序列化AppKit均8/16，其中**全部8个keydown正确，全部8个keyup回到物理键a**。不是默认keydown的nonBMP被截断。公开factory只桥接原CG Unicode为空，独立copy显式覆写后CG与序列化CG均16/16，AppKit与序列化AppKit12/16：补回4个BMP keyup，但4个nonBMP keyup仍a。不能把12/16内存一致性当应用兼容率或后台IME修复，也不应为这个数盲换默认投递器。
- **真实源码门与四角色**：Source462 fmt／workspace／all-targets/all-features Clippy(-D warnings)／architecture实际0000，1240 passed／0 failed／11 ignored／44 suites，12项既有架构债务保留。新F29测试BASELINE0→MODIFIED2（旧源无新测试，不是旧功能pass），原同命令独立copy回滚0／再应用2、exit0000；新序列化轴16case存在数0／16／0／16，全部462源原hash恢复后严格patch重应用。364管理路径与global pristine81 PRESENT／283 ABSENT不重基；Root／M拒绝guard保留。
- **真实运行结果不覆盖**：最新已装Agent34776／85b7cc3b／68f27345与MCP62b、稳定证书／CA／配对／四权限不变；没有部署或重启。F28前台18/18通过、后台23/19缺字的8个原durable与6张原图照旧保留，无输入重放。新内存结果仅排除这段默认CG序列化丢UTF16的假设；未观察Chromium内部调用栈，也不证明跨进程每个字段或IME上下文已通过。
- **完整后续**：Chrome后台完整IME继续按接收端上下文查证，而不是反复换构造器；Live真正Host内图像／非浏览器标签页观察是并行未完重点，不能把原生220pt层或空控制卡叫Host图像PiP。普通cold hover／modern tooltip、前后台／Command+Tab冲突、modal／隐藏遮挡与分层性能／MCP可读性完整计划不缩减。已有Live220小层／隐藏／恢复／X／capture2048及既有有限实机证据保留，不要求休息中的用户配合。full_goal_complete=false。
- 本轮原始结果：/Volumes/ChatGPT/Real World Interaction/work/f29-key-serialization-boundary-2026-10-15/MODIFIED_MATRIX_OBSERVED.json；实际全门：/Volumes/ChatGPT/Real World Interaction/work/f29-key-serialization-boundary-2026-10-15/FULL_REGRESSION_RESULT.json。公开PR1与F28旧head5719987双平台green是原版本事实，不冒称覆盖本轮尚未提交源码。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F28_NATIVE_CURRENT -->
## 当前：成对按键源修正已部署；前台Unicode通过，Chrome后台nonBMP仍未修复 · 2026-10-15

- **新增实机，不用源码测试代替效果**：Agent PID34776／85b7cc3b（signed SHA68f27345…）已沿原24B346证书部署；全局共享input lease排他与current-instance跨context durable终态检查两次均通过。只替换Agent，四项TCC仍true，MCP62b／CA／配对／Host配置不变，无Codex重启或人工配合。排他不等于物理HID／全部Live idle，记录保留此范围。
- **前台新Native case**：新自有Chrome35489／CG1887、Peer35860／CG1899，均在fresh UUID虚拟屏。显式Peer→Chrome前台，普通pointer一次后typed完整RWI 中λ🙂𝄞 é👩‍💻一次；AX全文18单位、原details和原durable均18/18 match；D1 F1 P1 K14 U14 B14 I14 C0 L18，完整OSFG tuple不变。fixture的AXPress标题只是继承标签，不是本次聚焦方法。
- **后台新Native case仍失败**：独立新意图显式Peer前台，Chrome保留旧全文／D0 F1；后🙂𝄞只发一次，实际仅追加后。原effect和durable均23/19 value_differs_observed，D0 F1 P1 K17 U17 B15 I15 C0 L19，完整OSFG tuple仍Peer。Shared source修正不能称后台IME修复；没有补发、AXValue／剪贴板／CDP／脚本／切前台兜底。保留F24–26原结果不改写。
- **清理与真实图像**：8个新请求全部terminal／released／noReplay；两个窗口各Close一次，complete exact-PID目录0后detach。Peer原生命周期exit0、非到期关闭，字段仍空／safe计数0；Chrome核对UID／birth／exe／私有profile后TERM1确认清空，浏览器退出码unknown。6张1920×1440／1320×1104原PNG未重编码，前台和后台全文图已实际查看；工具的显示缩放不改源文件。
- **源修正原四相保持**：native::keyboard::key_events同pair共享Private source、跨pair独立；实际source相同判据BASELINE／MODIFIED／ROLLBACK／REAPPLIED为0／8／0／8，新测试0／2／0／2、exit0000，独立462源hash恢复再严格patch重应用。全量四门0000／1238 passed／11 ignored／44 suites及12架构债务保持；本次仅文档当前状态追加，Rust462映像未改。永久四角色364与global pristine81／283不重基。
- **耗时与MCP边界**：本样本前台Host295／adapter290ms，后台510／506ms，不推断CPU或CU性能。当前旧Host compact仍省略text_effect，准确原details和durable已保留；不是重新加载MCP或输出兼容完成。此前测试TIS/TSM并发SIGABRT101与operator参数／fixture目录preflight错误原件均保留，不能一概叫GUI投递错误。
- **完整后续计划**：先对生产默认CG序列化及factory独立copy＋显式UTF16做真实内存矩阵，再按证据推进后台IME；cold hover／modern tooltip、模态／隐藏遮挡、Command+Tab冲突、严格Host图像Live和分层耗时仍继续。Live220pt双轴／纵向160、44pt hit与28pt绘制、隐藏／恢复／X及capture2048已有证据保留；本轮未假造presence、未称新Host图像Live／严格chat绑定已完成。官方参照不提供CU浮层精确像素规范；无人协作，full_goal_complete=false。
- [本轮按时序原图与完整实机报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f28-key-pair-native-2026-10-15/REPORT.md)；[实际Native事实审计](/Volumes/ChatGPT/Real World Interaction/work/f28-key-pair-source-2026-10-15/native-acceptance/NATIVE_RESULT.json)。合理批次提交遵循PR流程，不为每次对话机械提交。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F28_PAIR_SOURCE_CURRENT -->
## 当前：按键成对私有源修正，全量源码门通过；部署与真实后台效果仍分开验收 · 2026-10-15

- **生产变更**：唯一输入符号native::keyboard::key_events为一对down/up分配同一个Private source并retain给两个事件，不共用其他pair或全局HID/session表；两事件仍在dispatch前分配，flags／UTF16／原guard与no-replay不变。实际既有F27矩阵8对source_state_id原0/8相同→改后8/8，16事件Unicode原单位均保留。不是资源泄漏、耗时改善或应用接收效果的证明。
- **真实失败及修正**：首次全量workspace exit101／SIGABRT，原系统崩溃说明TIS/TSM并发调用；栈在新增F28测试的AppKit characters诊断。F28 flags／phase／完整Unicode改为直接有界Quartz字段检查，不再重复进入AppKit输入源；原F27诊断和生产调度未绕过限制。保留原失败源、stdout／stderr／crash及修正命令，不把测试问题写成GUI输入失败。
- **验收边界**：修正后fmt／workspace／all-targets/all-features Clippy(-D warnings)／architecture实际0000，1238 passed／0 failed／11 ignored／44 suites；仍12项架构债务。新测试BASELINE不存在0→MODIFIED2；独立Source462副本恢复原hash、同输入ROLLBACK0与既有矩阵sameSource0/8，再严格patch重应用2与8/8；永久四角色维持364，global pristine81 PRESENT／283 ABSENT。原Root与安装程序不会被rollback脚本还原。
- **下一实机动作**：四角色闭合后，沿用本地24B346签名及现有CA／配对，在全局quiescence条件下只替换Agent，fresh loaded RWI新分配Chrome／receiver做前后台完整Unicode与普通按键验收。不重放F24–26的13个请求，不要求睡眠中的用户切窗、展开、重启或授权；部署前仍Agent61077／07ef84f4和MCP62b，真实新版本Native结果待追加原始报告。
- **完整目标未缩减**：F25前台18/18与F26后台23/19 mismatch均保留，Chrome inactive nonBMP／完整IME仍未修复；默认CG自己的序列化和factory独立copy显式UTF16仍待校准，普通third-party cold hover／modern tooltip／foreign modal／隐藏遮挡／分层性能继续。Live220pt双轴小层、eye.slash／play.fill／xmark、44pt命中和28pt绘制、capture2048不受此改动影响；历史原生Hide／Resume／Close证据保留，不冒称本轮Host图像渲染／严格chat ID绑定通过。full_goal_complete=false。
- **官方Live参照复核**：OpenAI公开Plugin UI建议采用最小足够界面、PiP少控件、session结束关闭，并提供inline/fullscreen/pip及requestClose；这是Host能力接口，不是Codex Computer Use浮层尺寸或全部按钮规范。没有把空控制卡称图像PiP，也不虚构逐像素复刻。[UI指南](https://developers.openai.com/plugins/concepts/ui-guidelines)；[UI接口](https://developers.openai.com/plugins/reference)。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F27_KEY_MEMORY_CURRENT -->
## 当前：Rust NSEvent／Quartz字符诊断已实现并实测，不能直接用NSEvent桥接替换默认输入 · 2026-10-15

- **具体实现**：新增test-only nsevent_probe::key_memory::probe_key_constructor，实际调用原生产key_events生成down/up，与公开NSEvent key factory和独立CGEventCreateData/CreateFromData重建对照；精确读取最多64个UTF16单位，nullable原样保留，只对合法key种类读取专用getter。8 scalar×2相共16内存case，0窗口／0post／0激活／0截图；没有新MCP工具、默认生产投递路线或已安装程序变更。
- **真实新发现，而非兼容通过率**：本次默认CG的Unicode单位16/16精确保留；默认AppKit characters仅8/16相同（keydown/up轴另存）；公开factory直持完整字符，但其CG Unicode字段16例均空，序列化重建后AppKit字符只有8/16保留，全部nonBMP样例丢失并回到物理键字符。直接NSEvent内存对象不等于可跨进程传输的完整字符，不能据此声称后台修复，也不应盲替换当前默认构造器。生产CG自己的序列化、factory独立copy显式Unicode覆盖仍需下一步对照。
- **本轮修正与合理拆分**：首次编译101因固定objc2-foundation未启用NSRange，改用有界公开characterAtIndex逐UTF16读取，不加依赖、不放松类型检查。随后架构门实际exit1指出parent724行超600，已把新key职责放入独立key_memory.rs；原parent旧函数体未改、行数回落，未提高债务上限。原101与架构1、两版原源及全部事件保留，均不是GUI投递失败。
- **完整源码门**：最终Source462（3个Rust路径，child原先ABSENT）fmt／workspace／all-targets/all-features Clippy(-D warnings)／architecture实际0000，1236 passed／0 failed／11 ignored／44 suites，仍12项既有架构债务、architecture_complete=false。匹配命令原BASELINE0 tests（新测试不存在）→MODIFIED2 tests，exit均0；同四角色范围追加child，全球pristine仍原81 PRESENT＋新283 ABSENT，不重基；独立copy的scope/default恢复、严格补丁重建和再应用由本事务实际执行。内存probe的pass不等于16项应用兼容pass。
- **真实GUI结果不改写**：F25 Chrome155普通前台指针＋typed全Unicode18/18成功；F26同窗口转后台后新后🙂𝄞仅写后、原effect与durable为23/19 mismatch，13请求均终态释放／无重放，旧原图保持。后台nonBMP未修复、完整IME／普通cold hover／foreign层叠／隐藏遮挡／严格Host图像Live与分层性能继续，不被测试替代。Live220pt及隐藏／X旧实机证据保留，本轮不冒称新可见渲染。Agent61077／07ef84f4、MCP62b、四项权限与CA／签名／配对不变，无部署／重启／人工配合。full_goal_complete=false。
- [真实GUI时序原图](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f24-f26-chrome-unicode-2026-10-15/REPORT.md)；[版本匹配上游定位](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f24-f26-chrome-unicode-2026-10-15/C3_SOURCE_NOTES.md)。下一项用独立CGcopy和显式UTF16覆盖核对序列化边界，再决定明确opt-in的Native试验；不重放旧输入。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F26_UNICODE_DIFFERENTIAL_CURRENT -->
## 当前：Chrome前台完整Unicode已通过，转后台的nonBMP缺字已精确验出；未修复 · 2026-10-15

- **F24真实partial，不冒称没有焦点**：新Chrome3028／Peer3300，显式Peer→Chrome前台后AXFocused setter一次，ACK/status0，但即时elementFocused与focusedUI CF匹配均false、appWindow匹配true，state=partial／goal=false；后续被动页面D1 F1，分歧原因未证实。按预先门控未发键盘，原回执保留，不把DOM F1回填成Native ready。
- **F25正常前台流程实机通过**：新私有Chrome4334／CG1805、Peer4500／CG1818，均在fresh分配虚拟屏。显式Peer→Chrome前台，fresh精确字段原生指针click一次，页面P1/F1后typed完整RWI 中λ🙂𝄞 é👩‍💻一次；原details_ref与原durable均text_effect match、18/18 UTF16，AX全文精确相等，K/U/B/I各14，系统前台四元组始终Chrome。不是用前台兜底修补旧失败请求；fixture标题的AXPress仅继承标签，本例pointer无AXPress聚焦或focus_element。
- **F26独立新意图精确失败**：在已完成F25的同一窗口上，显式把前台交给自有Peer，fresh页面D0 F1、旧完整值18单位仍在。新payload后🙂𝄞只发一次；键down/up各新增3，但beforeinput/input仅新增1，实际只追加后。原text_effect／原durable均value_differs_observed、23/19 UTF16；前后完整系统前台tuple仍Peer。未补发、不静默AXValue／剪贴板／CDP／脚本／切前台修复，不覆盖F25先前的完整成功原件。
- **清理、回执与图像**：13个原durable均terminal／resources_released／noReplay，两组精确窗口各Close一次，新complete exact-PID目录均0、detach；Peer原生命周期均exit0且非到期关闭。Chrome经UID／birth／exe／私有profile核验后各TERM一次并确认精确进程清空，浏览器退出码仍unknown（open只是launcher）。7张原PNG1920×1440／1320×1104未缩小／重编码。旧Root连接compact仍省略扩展字段，本次用原details与durable核验，不宣称它已reload；F22新Host typed通过的独立事实保持。Agent61077／07ef84f4、四项权限及安装文件不变，无重启／部署／人工配合。
- **研究与下一项实现**：已实际获取与本机155.0.8059.40同版本Chromium上游源码，和Apple公开CG Unicode／NSEvent key factory原Markdown，均系统curl保留TLS验证HTTP200、源hash固定。源码的BMP与多UTF16文本提交分路支持后续定位，但不是本次内部调用栈证明。Source27已生成两文件Rust test-only构造／序列化逐UTF16对照patch，strict dry-run0；尚未应用Root／执行新测试／修改默认输入路线。先查真实生产CG→AppKit字符与公开NSEvent→CG重建字符是否有差异，再推进显式opt-in Native，不把构造当接收效果。
- **完整目标继续**：Chrome后台nonBMP仍未修复、完整IME、普通第三方cold hover／modern tooltip、隐藏遮挡／foreign模态、严格Host图像Live与分层耗时仍在。Live220pt双轴小层／独立隐藏和X／高质源图既有证据保留，本轮无新的可见渲染声明。F25 Host338ms／adapter328ms，F26 Host288ms／adapter283ms仅本样本wall；准确Host值以原JSON为准，不作CPU／CU性能比较。Rust Source461仍ae57c54c，1234 passed／11 ignored及原全门事件复用，本轮文档匹配／副本回滚另实跑。full_goal_complete=false。
- [按时序原图与原始对照](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f24-f26-chrome-unicode-2026-10-15/REPORT.md)；[版本匹配源码及推断边界](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f24-f26-chrome-unicode-2026-10-15/C3_SOURCE_NOTES.md)。无需休息中的用户手工切窗、展开、重启或授权。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F23_LOCAL_KEY_CURRENT -->
## 当前：Chrome 本地 Key 轴已完成实机判别；未发键盘，继续完整后台／Live计划 · 2026-10-15

- **真实新结果，不重试旧输入**：新私有Chrome PID98366／CG1729和Peer98638／CG1737均fresh位于已分配虚拟屏。open -g启动后仍观测Chrome前台，此事实保留；随后仅对专用Peer显式切前台一次。对后台Chrome只发一次computer.select_window_local(kind=key)，原回执、details_ref与原durable均为rejected_before_dispatch／window_local_kind_unsupported，native_dispatch_entered=false、未执行setter。不是AXMain／AXPress聚焦，不将fixture继承的AXPress标题当执行记录。
- **门控及独立读回**：前后完整OS foreground 四元组不变，始终Peer；Chrome精确输入框仍空、被动页面计数D0 F0 P0 K0 U0 B0 I0 C0 L0。按预先绑定的门控未发键盘，也未发focus_element／Main／激活／点击／全局键／剪贴板／CDP兜底。此负例只能否定本provider本地Key可写假设，不是完整Unicode／IME验收，更不是所有后台事件不可能的结论。
- **清理闭合**：两个自有窗口各AXPress Close一次；新完整exact-PID目录均0、detach完成，Peer原生命周期exit0且无到期关闭。仍存活的Chrome经UID／birth／精确exe／私有profile验证后TERM一次，父进程和精确profile子进程消失；open是launcher而非浏览器父进程，浏览器退出码 unknown。四个原durable均terminal／resources_released／noReplay。Agent61077／07ef84f4、MCP62b20999和四项权限不变，无部署／重启／人工配合。
- **证据及错误保留**：5张原PNG逐字节保存，Chrome1920×1440与Peer1320×1104，不缩小／重编码；444份原文件hash复核。初次只读audit对compact省略correlation_id:null的全对象比较exit1保留，修正为验证唯一已知省略后相同原件audit exit0，不重跑任何Native动作。
- **Live大小／按钮与公开资料**：既有220pt双轴上限、portrait160pt、44pt真实hit／28pt绘制和eye.slash／play.fill／xmark仍保留，高质2048源图与小浮层分别验收；本轮未声称新可见渲染。已再次实际打开OpenAI官方[插件参考](https://developers.openai.com/plugins/reference)与[UI指南](https://developers.openai.com/plugins/concepts/ui-guidelines)：公开Host PiP适合持续活动、少控件、会话结束应关闭，但没有证实Codex Computer Use浮层精确尺寸和全按钮规范，不臆称1:1。现控制卡不是图像播放器；严格聊天Live仍需真正Host管理图像与有界app-only帧通道，不能仅把空卡命名PiP或伪造presence。
- **完整剩余计划不缩窄**：默认Chrome后台nonBMP／IME、普通第三方cold Native hover／modern tooltip、隐藏遮挡与foreign模态泛化、严格Host Live及分层耗时仍在。新Host typed text_effect已通过的F22事实不回填本轮未投递case。Rust Source461／受管363不变，1234 passed／11 ignored及fmt／Clippy／architecture门仍引用同ae57c54c源的原事件；本轮仅文档匹配与独立copy回滚另实跑。full_goal_complete=false。
- [本轮按时序原图与事实](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f23-chrome-window-local-key-2026-10-15/REPORT.md)；[新Host文字回执已通过](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f22-typed-projection-2026-10-15/FRESH_HOST.md)。不要求睡眠中的用户切窗、展开卡片、重启或重新授权。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F22_TYPED_COMPACT_CURRENT -->
## 当前：安装配置已同步，新连接 typed 回执实机通过；完整 Live／Chrome 计划继续 · 2026-10-15

- **本轮真实负例保留**：旧连接新Case1 Target72919／Peer72940，computer.type_text一次，完整Unicode由AX和receiver验回，但compact丢text_effect；details_ref和原durable均保留unknown/readback_budget_expired（本次只读软预算到期）。不把后续新正例回填旧结果，不重放输入。Host1062ms／adapter1052ms仅单例wall；不是CPU／CU优劣。
- **已部署的具体修正**：唯一Root Source461／受管363未变；发现已安装二进制62b20999…，插件manifest配置指纹仍9fe5ae6d…，macOS Skill仍d4f57de5…。使用既有打包器生成候选并逐文件比较，实际只同步.mcp.json的RWI_MCP_BINARY_SHA256与macOS Skill（现11386945…）。二进制、Agent61077／07ef84f4、四项TCC、CA／配对／profile与Host配置未变，无Codex／Agent重启、无人工配合；指纹是配置身份，不是授权或自动reload保证。保留完整安装备份，同一ROLLBACK.sh增加--f22-installed-plugin-only，只恢复显式标记的独立copy，拒绝Root／角色／实际安装／源bundle。
- **新连接的实机闭环**：按用户此前“旧会话无法用新版MCP时同项目接力”授权创建新连接任务01a13fc5-a61f-7411-a2e2-482cfb4a5fc6，不以stdio探针替代GUI。新Target81008／CG1687、Peer81009／CG1688均位于fresh虚拟屏；局部focus与typed text各一次。compact／details_ref原件／原durable三方text_effect完全一致，value_matches_expected、18/18 UTF16，goal_verified=false／system_accepted=null；新鲜AX与独立receiver完整值相同、14 changes，Peer空且完整OS前台tuple不变。Target key=false、内部app_active=true，不泛化Chrome／IME／隐藏窗口。适配器978ms，claim5／act971／release1ms，Host983ms，不作不同case间性能推断。
- **清理与独立审计**：新连接两个源窗口各Close一次、原生命周期exit0、complete exact-PID catalog均0、ps absent、detach完成；主任务另外只读查询5个原请求，均terminal／resources_released／noReplay。94份已封存证据逐hash复核，7张1320×1104原PNG未编辑／降质，关键原图已重开观察。原准备错误及parent audit对ps聚合文件类型误判的TypeError均保留，修正只消费原文件，不重放GUI。
- **回滚／回归与Git**：配置一致性／Skill探针同命令BASELINE／MODIFIED／ROLLBACK／REAPPLY退出1／0／1／0（旧pin和旧Skill→两者一致→copy还原旧值→再应用一致），全bundle原hash在copy恢复。Root四角色沿用；1234 passed／11 ignored和fmt／Clippy／architecture门来自同ae57c54c… Rust源码的已完成事件，本轮未用重复Cargo跑分冒充进展；既有12项架构债务保留。HEAD9ded893／PR1的精确双平台非桌面CI已绿，只证明其覆盖范围，本轮仅状态文档事务另记匹配和回滚，不声称新Native功能全部完成。
- **完整目标仍保留**：默认Chrome后台nonBMP／IME、普通第三方cold Native hover／现代tooltip、隐藏遮挡泛化、严格Host聊天Live未完成。Live维持既有220pt小层／独立隐藏与X／高质源图，本轮未冒称新实际渲染。已复核官方Host PiP能力：后续应探索Host管理的真实图像PiP和app-only有界帧读取，而不是把控制卡改名为PiP或把presence TTL等同聊天生命周期；实际Host模式／切换仍须验收。下一有限Native检查将独立检验普通Chrome窗口local key轴，不复试旧AXPress阴性输入、不静默前台／Main／剪贴板／CDP fallback。full_goal_complete=false。
- [Case1真实负例](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f22-typed-projection-2026-10-15/REPORT.md)；[新连接原图与结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f22-typed-projection-2026-10-15/FRESH_HOST.md)；[Host Live公开契约与未实现方向](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f22-typed-projection-2026-10-15/HOST_LIVE_CONTRACT.md)。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F21_NATIVE_COMPARE_ACCEPTED_CURRENT -->
## 当前：F21文字回读已部署并通过新实机比较；无人值守推进，不要求人工配合 · 2026-10-15

- **已完成的具体链路**：唯一Root中新增可选Receipt.text_effect，从Native invocation-local只读样本，经NativeMacDesktop／Observed／Guarded backend、durable Journal到MCP compact投影；原Text/KeyChord事件编码、接收准备、身份与输入保留／no-replay约束不改。ExpectedEdit用明确UTF16选区计算期望，不猜追加、不拆代理对或归一化；输出只有state、原因与长度，不输出全文、不升级goal_verified／system_accepted。
- **实机发现并修复两处遗漏**：第一例原字段缺失，修复NativeMacDesktop仅对本selected对象做内存drain；第二例回执透传但unknown/not_plain_field，发现新witness未沿用既有snapshot的可空AXSubrole语义。现在仅原API／原属性明确-25205／-25212归为无特殊subrole，超时／无效对象／错误类型／AXUnknown／密码框仍保留unknown且不读／不发布值。旧负例全部保留，没有重放输入或把未知改成成功。
- **实际部署与新有限验收**：同24B稳定证书重新构建、签名、部署实际exit0；当前Agent61077／07ef84f4、signed917e6f47…；MCP62b20999、CA／配对／Host设置与四项权限不变，不需用户重启或授权。全新虚拟屏Target61456／CG1626和Peer61469／CG1630，只局部聚焦一次、原生Text一次；Host与原durable都回text_effect.state=value_matches_expected，expected／observed均18 UTF16。新鲜AX和独立receiver均精确完整中文／nonBMP／组合字符，14次changes，Peer仍空；前后完整OS foreground四元组逐字段相等且均Peer。Target key=false、内部app_active=true，保留原有receiver preparation边界，不称完全无内部激活、隐藏／遮挡泛化、Chrome或IME通过。978ms仅单次Host wall，不是CPU或CU优劣对比。
- **回归及回滚实证**：实际fmt／workspace tests／all-targets/all-features Clippy(-D warnings)／architecture ratchet均exit0，1234 passed／0 failed／11 ignored／44 suites；既有12项架构债务仍在。修正同输入BASELINE／MODIFIED／ROLLBACK／REAPPLY=0／3／0／3 tests、退出均0，0表示旧测试不存在，不是旧功能成功；文档probe退出1／0／1／0。独立copy完整461份即时原始hash恢复并严格重建，全363受管路径pristine恢复／DIFF重建均实际0，Root和MODIFIED_FILE回滚拒绝保留，未回滚运行中的Agent或重放GUI。此节为后续仅文档事务，Rust门结果与新文档门由各原事件分开记录。
- **Live与睡眠期间策略**：保持既有220×219pt小浮层、原生隐藏／恢复与X关闭，44pt真实hit frame／28pt绘制，高质2048源采集独立于预览大小。此次尝试自主展开新卡，但Host自身窗口被Computer Use工具在操作前拒绝；真实0帧，已stop且drained，无绕过或伪造presence，不叫醒用户。公开Apple Panels资料主张小而不抢内容／通常不提供传统最小化；Codex用户PiP／X问题报告不是精确尺寸与完整按钮设计规范，不称1:1。既有外观实机结果保留as-time，本轮未称新真实渲染；严格Host聊天生命周期仍未完成。
- **清理与剩余计划**：两个新自有窗口各Close一次，原生命周期均exit0；新完整exact-PID catalog均0、ps exit1空stdout/stderr、detach完成，5个原durable均terminal／released／noReplay；3张1320×1104 PNG原字节保存。仍继续Chrome后台nonBMP／完整IME、普通第三方cold Native hover／现代tooltip、遮挡隐藏泛化、严格Host Live、实际模型工具投影／耗时可用性；Root Skill新增说明尚未同步安装缓存，不能称Host已经读到新Skill。full_goal_complete=false。
- [按时序原图与21项事实审核](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f21-subrole-native-final-2026-10-15/REPORT.md)；`/Volumes/ChatGPT/Real World Interaction/work/f21-subrole-native-final-2026-10-15/RESULT.json`；同四角色修正实证：`/Volumes/ChatGPT/Real World Interaction/work/f21-subrole-readback-fix-2026-10-15/ROLE_RESULT.json`。本批按功能闭合后做合理逻辑提交，不以旧HEAD的CI覆盖未提交源码。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F21_SUBROLE_READBACK_CURRENT -->
## 当前：修正版回执已真实透传；新发现的普通字段缺省分类正在修复 · 2026-10-15

- **已部署及实机新 case**：稳定24B签名修正版 Agent 56084／cbfb16cb／519abed2… 实际部署exit0；MCP62b20999、CA、配对、Host设置与四项权限不变。新虚拟屏 Target56515／Peer56525，局部聚焦与原生Text各一次，完整中文／nonBMP／组合字符均由新鲜AX和独立receiver读回；完整OS前台四元组始终Peer，Target key=false、内部app_active=true。原旧case没有重放。
- **不隐藏新缺陷**：本次Host回执与原durable结果均有text_effect，Desktop透传修正已实机通过；但其state=unknown／reason=not_plain_field，不能当值比较通过。源码核对发现，新witness丢掉了既有element_description对AXSubrole“明确无值／不支持”的处理。正在仅将原API／原属性的-25205或-25212归为无特殊subrole，超时、无效对象、错误类型、AXUnknown及secure仍不读／不发布文本；未把本次实际未暴露的原生错误码臆称已观测。此修正尚未部署，需新独立case验值比较。
- **无人值守与Live**：无需用户切窗、展开卡片、重启或授权。新Live实际MCP Apps侧面板清单为空，0帧，已stop且drained，不伪造presence／不宣称真实新渲染。既有220×219pt小浮层、原生隐藏／恢复与X关闭、44pt真实hit frame／28pt绘制、2048源质量结果按原时间保留；公开Apple Panels指导强调小而不抢内容，Codex用户issue只有PiP／X与缺陷描述，没有足以证实精确几何的公开规范，不称1:1。严格Host聊天生命周期仍未完成。
- **清理与范围**：两个新测试窗口各AXPress Close一次，原进程均exit0；新完整exact-PID catalog均0、ps exit1空输出、detach完成，5个原durable均terminal／released／noReplay。1320×1104原PNG未编辑／降质。Chrome后台nonBMP／IME、隐藏遮挡泛化、普通第三方cold Native hover／现代tooltip仍未完成；上一Source461的1231 passed不预报本次新修改回归。full_goal_complete=false。
- [本次按时序原图与结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f21-fixed-native-readback-2026-10-15/REPORT.md)；`/Volumes/ChatGPT/Real World Interaction/work/f21-fixed-native-acceptance-2026-10-15/RESULT.json`。本批仍按功能闭合后合理提交，不以旧HEAD CI覆盖未提交修改。

--- 以下完整旧历史按as-time原字节保留，不覆盖本节 ---

<!-- RWI_F21_DESKTOP_DELEGATE_CURRENT -->
## 当前：F21 AppKit可见后台文字有限正例已验；实机发现的回读漏接已修复，待重部署 · 2026-10-15

- **实际部署与权限**：此前Source461 Agent／MCP已真实构建、24B稳定签名并部署。Agent由27265／064f8fef变为43795／dfb3c2b5，安装hash89419472…；MCP为62b20999…，四项权限实测仍true。只改受保护Agent和MCP两文件，其余10项含CA／配对／profile／Host设置不变；无Codex重启／人工授权。旧operator probe的64KiB默认行限已在独立副本改为有界1MiB，原部署runner字节不改；新旧安装读取烟测实际0，但不充当Native GUI验收，也不称当前Root旧gateway已刷新。
- **真实loaded Host新case**：虚拟屏UUID重发现后，自有Receiver45529／CG1558和独立Peer45541／CG1561分别绑定。只对Target发一次AXFocused局部选择、一次原生Text，文字为 `RWI 中λ🙂𝄞 é👩‍💻`。fresh AX完整值与fixture独立值均完全相同，14次text changes／18 UTF16 units；Peer值仍空。前后OS完整foreground四元组均Peer，Target.window_key=false，未输入游戏或用户文档。Target在虚拟屏可见、未被遮挡／最小化；其内部app_active变true（原有receiver preparation），不把此有限正例称为完全隐藏窗口、无内部激活、Chrome或IME composition通过。
- **发现的问题不掩盖**：原Text raw回执与原durable结果都缺text_effect，不是推测旧gateway投影。实际NativeMacDesktop封装调用selected NativeMac.act，却继承Backend.take_text_effect的默认None，漏掉了本次样本。输入虽完整，**新回读功能实机未通过**，原请求未重放。Host1016ms只是该次调用wall样本，不能与不同Chrome case当CPU／性能比较。
- **已落地修正**：当前唯一Root仍同461份源码、同363受管路径；`NativeMacDesktop::take_text_effect`仅对本target保留的selected NativeMac做一次内存drain，不做身份刷新、AX调用、搜索目标或输入。补3项selected／unselected／独立attachment隔离回归；新增fixture构造器仅cfg(test)，无GUI。matching baseline0（旧测试缺失）／modified3均exit0；同四角色的完整还原与重建结果由ROLE_RESULT原件给出，不预报Native重验通过。
- **最新回归**：本次修正后实际fmt、workspace test、all-targets/all-features Clippy(-D warnings)、architecture ratchet均exit0，1231 passed／0 failed／11 ignored／44 suites；旧1228结果保留as-time。架构仍有既有债务，不称全部完成。当前运行的89419472版仍是漏接修正前版本；下一项按同稳定证书构建／部署修正版Agent，再用新独立case验field透传，不重放旧输入、不要求人工配合。MCP62b20999已具备投影逻辑，Root Skill仍未同步安装缓存。
- **清理与图片**：两个自有窗口各Close一次，两个原生命周期实际exit0；新完整exact-PID catalog均0、ps stdout空／exit1、target已detach，5个原请求terminal／resources_released／noReplay。3张原PNG保持1320×1104，未编辑／降质；23项原件审核证明这些正负事实，不是全功能成功。GUI操作全部来自本会话loaded RWI，不以CLI startup／Rust内存CF测试代替。
- **范围保留**：后台Chrome四non-BMP丢失、完整IME预编辑、遮挡／隐藏窗口泛化、普通第三方cold Native hover／现代tooltip、严格Host聊天Live绑定仍未完成。Live既有220×219pt、隐藏／X关闭与高质源图结果继续保留。本批未提交／推送，不借旧HEAD78b0c2a的CI冒充覆盖当前修改；待功能闭合后拆合理commit与PR交付。`full_goal_complete=false`。
- **原件**：[本轮原图与步骤](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f21-native-appkit-text-effect-2026-10-15/REPORT.md)；`/Volumes/ChatGPT/Real World Interaction/work/f21-native-text-effect-2026-10-15/native-appkit-case/RESULT.json`；本次Source修正／回滚：`/Volumes/ChatGPT/Real World Interaction/work/f21-native-text-effect-2026-10-15/desktop-delegate-fix/ROLE_RESULT.json`。

--- 以下完整旧历史均为as-time；原字节保留，不覆盖本节 ---

<!-- RWI_F21_NATIVE_TEXT_EFFECT_CURRENT -->
## 当前：F21 原生文字效果回读已接通并离线验证；部署／实机仍待验 · 2026-10-15

- **实现，不只是计划**：唯一 Root Source461新增 `rwi_core::text_effect::ExpectedEdit`／可选 `Receipt.text_effect`。Intent::Text在既有严格原生预检后，仅对明确plain字段读取完整AXValue及UTF16选区，按真实选区构造预期值，不猜append、不切surrogate、不做Unicode正规化。普通Native按键投递、前台/HID/lease/noReplay守卫不改；无AXValue写、剪贴板、CDP或全局激活fallback。
- **有界且不升级信任**：实际结果区分value_matches_expected／value_differs_observed／unknown，只输出状态、原因与UTF16数量，不重复原文字。比对是非原子样本，不证明事件因果或业务目标；system_accepted仍独立、goal_verified保持false。原生读值前后复核class、同进程birth／session／window与保留CF对象；未知/secure不读值。准备50ms、回读75ms为soft预算，每次新query前后检查，最多一次25ms只读settle；既有同步AX调用不能因此强行抢占，不声称硬时限或实机提速。可选观察不能吞掉cancel/deadline后继续receiver preparation。
- **真实接线与旧版兼容**：每次输入清旧样本，Backend默认None；macOS/Observed/guarded wrapper drain一次；Core仅Text把本次样本写进原durable journal，duplicate直接返回旧结果、无新输入。无效/partial输入与readback unknown分别保留，未知回读不改写成“输入未发送”。MCP精简输出保留text_effect与显式null，旧无字段回执可反序列化；Windows仍默认无该原生采样能力，不借macOS单元测试泛化。
- **本轮回归已运行**：预算前V1为1227 passed／11 ignored，预算后V2实际fmt、workspace test、all-targets/all-features Clippy(-D warnings)与architecture ratchet均exit0；1228 passed／0 failed／11 ignored／44 suites。架构仍有既有债务，不称全部完成。新增26项覆盖UTF16边界、实际选区替换、F20四non-BMP缺失分类、secure/unknown禁读、class变化丢弃证据、NativeRange类型/负值、软预算过期不进下一读、一次drain、旧journal与MCP投影。都是离线/自有内存CF对象，不是实机Native验收。
- **事务与错误**：初始Source457 baseline的同Core过滤器为0项（旧测试不存在，不是旧功能通过）；初始候选11项、完成接线后17项通过。完整scope27回滚／严格补丁重建由下述同四角色实际命令另记，未在本节提前预报。一次operator编辑断言误中placement与act两个点，exit1与已写状态保留；仅限定act_inner后修正，非Native错误且无GUI输入重放。
- **当前未部署**：Agent仍c1315be…／MCP4f8d203f…，签名、CA、配对、TCC与保护12文件未改；本轮Root Skill补text_effect解释，但安装缓存仍旧版，未冒称已加载。下一项构建并签名候选，再按既有部署流程实机核对前后台原生文字、字段输出、开销及清理；不要求人工切窗、密码或重启。
- **完整目标不缩减**：F18/F20后台non-BMP缺字、IME预编辑、普通第三方cold Native hover／现代Native tooltip与严格Host聊天Live生命周期仍未完成。新readback是暴露效果差异，不是输入兼容修复。既有Live220×219pt小浮层、独立隐藏／X关闭和源图质量结果保留；本轮无新GUI截图，不用旧图冒充本轮实机。`full_goal_complete=false`。
- **原件**：`/Volumes/ChatGPT/Real World Interaction/work/f21-native-text-effect-2026-10-15/FULL_REGRESSION_V2_RESULT.json`；同四角色后续闭合：`/Volumes/ChatGPT/Real World Interaction/work/f21-native-text-effect-2026-10-15/ROLE_RESULT.json`。既有HEAD78b0c2a与其CI只对应旧提交，本批未提交／未推送，不冒充新head CI。

--- 以下完整旧历史均为as-time；原字节保留，不覆盖本节 ---

<!-- RWI_F20_UNICODE_BOUNDARY_CURRENT -->
## 当前：F20 后台 AXPress 与 Unicode 新假设实测完成，缺字负例保留 · 2026-10-15

- **无人值守与运行边界**：不要求人工切窗、目视、重启或授权；只使用虚拟屏上的独立私有 Chrome／自有 Receiver。唯一 Root Source457、MCP 4f8d203f…、Agent c1315be5…／064f8fef、稳定签名、CA、配对、四项权限及受保护12文件均未变。本轮不把研究脚本当后端或把旧1202项回归称为新运行。
- **只读能力探针**：Rust FFI 查询同一已知普通字段及原生 UTF16 选区，前台／后台均 value21 units、selection0/0且四项属性报告settable；0属性写、0 action、0键鼠，只是operator diagnostic，不是MCP输入验收。第二个独立默认Chrome实际列45项参数属性，但AXTextOperation未advertise；opaque marker只读presence/type，未导出／伪造。固定同版Chromium源进一步确认此feature默认disabled；可写标记不等于可用插入效果，因此不盲目新增AXSelectedText工具或修改用户浏览器flags。
- **真实 loaded RWI 新case**：Peer17387／CG1516在前台，独立Chrome17399／CG1508在虚拟屏后台；原页面仅被动计数，无脚本focus／selection／value写。advertised AXPress只调用一次，实际D0 F1 P1 K0 U0 B0 I0 C0 L0，建立局部字段焦点而未激活页面。随后同一14-scalar文字 `RWI 中λ🙂𝄞 é👩‍💻` 只type_text一次，receipt仍goal_verified=false；独立Native值却是 `RWI 中λ é‍`，D0 F1 P1 K14 U14 B10 I10 C0 L10，四个non-BMP仍未入值。前后完整OS前台tuple同一Peer；不是连续用户来源证明。adapter339ms、Host349ms仅一次wall样本，不是CPU或CU比较。
- **定位与保留**：17份同commit主源文件均重新核对hash；原ImeCommitText void调用后的reply可与内部focus早退同时存在，主frame/child分支不同。它与本次D0/F1结果一致，但未记录实际target_dom_node_id／Blink分支，不声称根因已证明。完整Unicode keyboard／IME composition仍未通过；AX整值替换、内容路线和键盘不是同一效果。
- **实际清理与原件**：全部专用Chrome窗口各关闭一次，剩余自身进程精确TERM一次；三例Chrome父进程ps absent／私有profile进程0，Chrome exit status仍unknown，不借open或kill的0代替。两个Peer原生命周期exit0，新完整exact-PID catalog均0、target解绑，四项原durable请求terminal／resources_released／禁止重放。73项固定原件验核exit0，证明这些正／负事实闭合，不是后台功能通过；7张1920×1440原PNG未编辑降质，关键两图已重开目视。原TLS信任2、RTK路径1、上游503与tool观察handle过期均保留并区别于产品失败。
- **本轮实际修正与完整计划**：macOS Skill补充明确的后台Unicode独立回读及非静默fallback边界；静态文档/结构探针只验证文件状态，不冒充模型行为或Native修复。Live原220×219pt小浮层、隐藏／X关闭与高质源图结果继续保留；严格Host聊天绑定、普通第三方cold Native hover／现代tooltip、完整C3仍在计划中。下一实现优先补原生文字效果的有界只读回执，使模型不把returned当完整入值，不复试已有阴性输入。`full_goal_complete=false`。
- **原件**：[/73项审计](/Volumes/ChatGPT/Real World Interaction/work/f20-consolidated-audit-2026-10-15/RESULT.json)；[按时序原图与边界报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f20-native-axpress-unicode-2026-10-15/REPORT.md)。既有HEAD78b0c2a／CI38721128119只对应F19提交；本F20文档改动不冒充新CI覆盖，无每轮强制提交。

--- 以下完整旧历史均为as-time；原字节保留，不覆盖本节 ---

<!-- RWI_F19_TYPED_ACTIVATION_CURRENT -->
## 当前：F19 两字段前台切窗已部署、真实新 Host 验收闭合；后台未完事项保留 · 2026-10-15

- **实现与输出**：新增 Rust `computer.bring_to_front(target, request_id)`（可选 `include_timings`）。同一个调用内部 fresh observe → exact window resolve → claim → existing native focus_window 一次 → release；未放宽原生身份／前台／HID 守卫，不新增键鼠、unhide／restore、fallback 或 retry。`system_accepted:null` 与 `goal_verified:false`、完整前台身份、原请求及按需详情保留。实测发现的错误标题“Drag in screenshot”已改为“Bring selected window to foreground”，并加入 schema／title 回归断言。
- **回归／回滚**：唯一 Root Source457；实际 fmt、workspace test、Clippy、architecture ratchet 全 exit0，1202 passed／0 failed／11 ignored／44 suites。架构检查仍有既有债务，不称架构全部完成。原 Source455／最终457／独立恢复副本的功能匹配测试为0／10／0，均exit0，恢复455份原哈希与两项原缺失后重新应用又10项通过；零项是旧版本无新测试，不是旧功能通过证明。标题修正另有10／10／10匹配及恢复哈希证据；原编译101、catalog断言失败与Clippy101均保留。
- **已部署而非只做探针**：MCP SHA `4f8d203f033db4920d03c721c47c53701be66d4de64ffefefd396dcb7ef1854c`；仅替换Host级MCP。Agent仍27265／064f8fef／c1315be…，签名、CA、配对、TCC及Host配置未变。首次只读烟测因Python默认64KiB reader拒绝66174字节catalog而exit1，MCP子进程实际exit0；改为有界1MiB读者后实际0，未把脚本问题当原生权限失败。最终schema严格必填target／request_id，工具数只作观察，不作验收。
- **真实 loaded Host，两次指定目标切换**：原聊天未加载新工具，按既有授权新开同项目任务 `01a13f11-9c1a-7dc3-a156-2d7215ff08b7`。虚拟屏UUID重新发现；自有Peer86134／CG1379、Target86150／CG1380分别只调用一次typed新工具，独立 fresh Native foreground 四元组及fixture active／key／frontmost均相符。适配器pre-cache墙钟样本616／549ms，Host调用墙钟622／556ms；每次内部五个RPC各一次，无键鼠事件。相较旧流程减少模型编排步骤，不由两个样本声称CPU或Computer Use性能优势。
- **效果边界与清理**：原durable请求在detach后仍可查询，terminal／resources_released为true，pending／uncertain为false，禁止重放。两个原生命周期自然exit0、timer close各一次；新完整exact-PID catalog均0，独立ps无两PID，两target已detach。稍后前台回到原窗口，原因unknown；短时独立正例不等于持续占有前台。pid0发现被dispatch前拒绝、日志helper的ReferenceError与误用跨域epoch比较均保留；未归咎Native，也未重放输入。主任务独立消费原件的28项检查实际exit0，两张1320×1104原PNG已重新打开目视核对。
- **Skill与Live**：macOS Skill补充新工具的显式前台路由，禁止后台输入失败时静默激活；修正“Live max_edge决定面板尺寸”的旧说明，区分源图细节与紧凑面板。既有220×219pt浮层、隐藏／X关闭、原图质量结果保留。本轮未重做Live，更未把MCP Apps可见组件／1500ms presence lease称为严格Host聊天生命周期绑定；Computer Use精确窗口／按钮几何仍未获公开证据，不称1:1。
- **未完与交付**：后台non-BMP缺字／IME composition、普通第三方冷Native hover／现代可见tooltip、严格Host聊天Live绑定继续在完整计划中，未被本次前台便捷工具替代。无需人工切窗、目视、密码、重启或重新授权。逻辑提交／推送沿用[现有PR1](https://github.com/DestroyedTeam/RealWorldInteraction/pull/1)，本批交付与CI只认后续新HEAD原件，不借旧21c15d7c的绿。`full_goal_complete=false`。
- **原件**：`/Volumes/ChatGPT/Real World Interaction/work/f19-parent-native-audit-2026-10-15/RESULT.json`；时序原图与Host报告目录：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/f19-bring-to-front-host-2026-10-15/`。同一永久四角色继续记录源码、文档、Skill与实际部署，旧历史原字节保留。

--- 以下完整旧历史均为as-time；原字节保留，不覆盖本节 ---

<!-- RWI_F18_CONTROLLED_UNICODE_CURRENT -->
## 当前：F18 受控前后台 Native Unicode 与两种后台点击已验；问题边界明确保留 · 2026-10-15

- **运行与对象不变**：Root Source455未改，Agent仍27265／064f8fef／c1315be…，MCP dea4204…、稳定签名、CA、配对与Host设置未动；四项权限true、无input fence，结束后仅桌面target。无需人工配合、密码或重启。Root HEAD仍21c15d7c；本轮是实机验收和文档，不冒称已有源码修复或新部署。
- **四个受控case，同一原HTML与文字**：独立私有Chrome155／独立原生窗口均在虚拟屏；自己的Receiver Peer位于同屏右侧、不遮挡输入框。测试文字为 `RWI 中λ🙂𝄞 é👩‍💻`，14 Unicode scalars／18 UTF16 units／32 UTF8 bytes。没有脚本focus／tested-input value／selection写、AXValue、剪贴板、CDP输入或输入重放；测试HTML只被动记录接收结果。
- **前台完整Unicode实机正例**：单次type_text，307ms为该次适配器墙钟样本；独立Native AX值与1920×1440原图均完整相同，页面D1 F1、K14 U14 B14 I14 C0 L18。前后完整OS前台tuple均为同一56193／CG1221。原focus setter即时partial仍保留，后续fresh snapshot后才独立请求输入；不是把partial改写为Ready。C0意味着未验IME预编辑composition，不泛化所有框架。
- **后台仍丢失四个non-BMP**：自己的Peer56183／CG1227前台tuple前后完全相同、active/key均true；Chrome56856／CG1238只做AX局部focus后，单次相同type_text返回321ms，但实际值为 `RWI 中λ é‍`，D0 F1、K14 U14 B10 I10 C0 L10。四个非BMP字符都没入值，结合字符及ZWJ仍保留。前后台各自实际trace均有ImeCommitText **message4／reply4**，且各trace仅本例一个Browser PID。是提交链／焦点差异的更强边界证据，仍不把未记录的Blink focus布尔值臆断成已证明根因；完整后台键盘目标未通过。
- **普通点击与显式NSEvent点击负例**：新窗口57764／CG1252默认pointer click一次、59169／CG1269的background_public_appkit_experimental一次，都未建立字段焦点，独立状态均D0 F0 K0 U0 B0 I0 C0 L0，OS前台仍Peer。普通case的测试编排误用substring F1，匹配到了前缀F18，错误尝试输入；Native守卫以keyboard_target_not_focused在dispatch前拒绝，native_dispatch_entered=false，无输入。错误原件保留；新独立public case改用完整单词正则，正确跳过键盘，无fallback或重试。不能把测试编排错误归为MCP传输失败，也不能把click回执当焦点成功。
- **清理和验证**：四次原生AXPress close各一次；即时discover仍1、稍后新的完整discover全部0，未补点关闭。全部5个窗口target已detach。Peer自然计时退出0；精确自有Chrome父进程TERM后，117个trace／Peer PID全部ps absent；Chrome进程exit status仍unknown，不把open／kill的0代替它。固定验核26项全部成立、进程exit0，是已观测正／负结果的闭合，不是全功能通过。10张原始PNG保持1920×1440、未编辑或降质；两张关键原图已实际目视核对。全Native效果均来自真实loaded Host RWI工具，不是stdio smoke。
- **后续实现而非遗忘问题**：本轮切窗每次需要snapshot／foreground查询／resolve／claim／focus／release／再读等8个Host调用，临时编排负担已被实际记录。下一项F19将在唯一Root用Rust补computer.bring_to_front的两字段内置封装，复用现有原生focus_window和严格前台／HID／lease／noReplay守卫；这只是减少调用与出错面，不当后台Unicode修复。后台接收准备假设必须另立显式、可回滚实验，不能偷偷激活全局窗口、拆surrogate或用AXValue替代键盘。
- **全范围保留**：Live 220×219、小窗隐藏／X关闭及源质量的既有实证保持；严格Host聊天生命周期、普通第三方cold Native hover／现代tooltip、完整后台Unicode／composition仍未完成。原F16 pre_press／Receipt::uncertain及1192 passed门禁、同输入BASELINE/MODIFIED/ROLLBACK=0/2/0 tests且exit均0沿用原件，不重跑Cargo充作新结论。full_goal_complete=false。

[本轮原件与固定验核](/Volumes/ChatGPT/Real World Interaction/work/f18-controlled-unicode-native-2026-10-15/RESULT.json)

--- 以下完整旧历史为as-time原字节，旧Current/pending不覆盖本节 ---

<!-- RWI_F17_NATIVE_UNICODE_TRACE_CURRENT -->
## 当前：F17 自主接收诊断与真实 Native trace 已完成；Unicode 入值仍未通过 · 2026-10-15

- **当前部署不变**：Root Source455未改，HEAD仍21c15d7c；Agent c1315be…／MCP dea4204…、稳定证书、配对及Host配置未变。四项权限仍true，无input fence，仅桌面target保留；无需人工配合或重启。本轮没有把测试脚本当生产后端，也没有操作游戏、飞书或用户文档。
- **新 AppKit 实验 exit0**：同私有CG来源、key0与完整UTF16，在未激活、未显示、未makeKey的自有NSTextView上，λ和🙂各一次经正常interpretKeyEvents→insertText，最终值分别[955]和[55357,56898]；currentInputContext=null但own inputContext非null。0 OS post／0外部窗口输入；只证明自有内存解释链，不替代真实Chrome或composition。keyup桥接值仍是key0的a，原件保留，不将它臆断为根因。
- **新实机负例保留**：专用Chrome155／PID49986／CG1162实际位于虚拟屏；真实loaded Host发focus setter一次（原回读partial保留），新snapshot后computer.type_text(🙂)仅一次、返回324ms但goal_verified=false；独立Native两次仍value空。前后采样OS前台49986→11924，页面documentFocused true→false；不是受控FG/BG A/B或连续前台保持证明，不能由请求标签“fg”冒充实测前台。没有AXValue、clipboard、CDP输入或补发。
- **真正新增定位**：180秒原始Chrome trace共76046事件／14199163 bytes。用同155固定commit的Mojo生成器和template核对SHA256方法hash，在Renderer50010实测ImeCommitText **message=1／reply=1**（不是两次输入），DispatchEvent是down/up各一次。只读trace不含Unicode明文、targetDomID、Blink焦点布尔值；“系统没有传到Chrome／只在sender丢了emoji”已不足以解释本例，但根因未证明，**C3仍未完成**。同版[Mojo生成器](https://chromium.googlesource.com/chromium/src/+/cfaadc5a132d78e1828635aa8405a499f3e14864/mojo/public/tools/bindings/generators/mojom_cpp_generator.py)与[WidgetBase](https://chromium.googlesource.com/chromium/src/+/cfaadc5a132d78e1828635aa8405a499f3e14864/third_party/blink/renderer/platform/widget/widget_base.cc)只是运行证据的解释依据，不把源码分支当已观测focus值。
- **清理与边界**：实际Native AXPress关闭一次，独立discover完整0窗口、detach完成；对精确自有进程请求TERM后，原trace中55个进程均ps absent，Chrome进程exit status仍unknown（不把open／kill的0当Chrome exit0）。终态三份原durable结果均finished／resources_released／noReplay，Agent健康。3张1920×1440原始PNG未缩质、未编辑；查看器缩放另列。
- **继承而不重跑**：上一轮pre_press／Receipt::uncertain修复与1192 passed全门结果保持；同输入BASELINE/MODIFIED/ROLLBACK/REAPPLY=0/2/0/2 tests、exit均0及原hash恢复沿用原证据，非本轮C3成功。本轮只做新诊断与文档事务；原编译101、RTK路径1、ObjC类型101、HTTPS信任错误及上游404均保留，更正没有禁用TLS／类型检查。
- **Live与下一步**：220×219小浮层、隐藏与X关闭、源截图质量的既有验证保留；严格Host聊天生命周期、普通第三方cold Native hover／现代tooltip、完整Unicode keyboard／composition仍非已完成。下一有限动作是对这一次原trace做请求／回复与原durable结果的固定输入审计，再构造有独立own Peer及紧凑接收计数的受控新case；不重放本次或Source13/14旧输入。full_goal_complete=false。

[本轮原件索引](/Volumes/ChatGPT/Real World Interaction/work/f17-unicode-keyboard-unattended-2026-10-15/RESULT.json)

--- 以下完整旧历史为as-time原字节，旧Current/pending不覆盖本节 ---

<!-- RWI_F16_POINTER_RECHECK_CURRENT -->
## 当前：隔离页面悬停／点击已实机验收，移动后布局变化已修正（2026-10-15）

- **源码与回归**：唯一Root 455份源码、同355受管路径。最新fmt／workspace tests／Clippy／架构检查实际全exit0：1192 passed／11 ignored／44 suites。初始browser input同输入BASELINE／MODIFIED／ROLLBACK／REAPPLY为0/11/0/11项；本次pre_press修正为0/2/0/2项，进程均exit0，完整原始hash已在各自copy回滚并严格重建；历史错误与原测试101保留。
- **工具与边界**：`browser.act`只有device_id、session_ref、request_id、observation_ref、element_ref、action六字段，支持hover／单次左击；必须显式独立input授权及本Agent自建隔离Chrome。snapshot返回短element_ref，保留坐标、disabled等关键事实；原观察30s、按资源串行、durable原请求查询、禁止重放。无JS入口、用户profile／调试端口附着、Native frame借用、自动前台或全局键鼠fallback。
- **A1真实负例**：hover效果及trusted recipient通过；click虽3个ACK、driver wall31ms，却仍counter0／recipient0。移出hover使in-flow提示收起，同一按钮上移51.5 CSS像素，原实现仍在旧点[137,319]按下。原PNG、ACK、失败和空的首次Native发现均保留；没有重放或改fixture躲过问题。
- **实际修正**：`pre_press`在一次mouseMoved后、唯一mousePressed前重新检查同一backend node、文档／viewport、当前布局、AX enabled及hit target，再按该点发一次down/up。没有第二次move或重试。`Receipt::uncertain`区分已ACK且无按下的已知move partial，与丢ACK或有down无up的真实资源不确定，避免无理由扩大fence。
- **独立新A2**：同一原始fixture binary／HTML、新nonce／新私有会话，fresh Host真正typed调用各一次；初始move[137,319]、实际down/up[137,268]、pre_press_revalidated=true。独立HTTP hover=1、click=1且trusted=true；新页面counter1，Root另走精确Native窗口截图也读到“Click counter 1／Click received 1”。原PNG保留1920×1266，另一路窗口PNG1920×1440；后者含工具栏，二者不是同一捕获边界，不改图／缩图／重编码。
- **耗时与清理**：A2 driver wall hover50ms／click48ms，仅Agent该段wall，不是CPU／MCP／Host／模型或全流程延迟，更不冒充CU性能比较。自有Chrome精确close224ms、code0、无强杀；完整CG0、ps无PID，Rust HTTP fixture原进程exit0。临时策略恢复原ABSENT；Agent c1315be5…、MCP dea4204a…，稳定24B签名、CA／配对、四项TCC保留，无人工参与。
- **Live与剩余目标**：已验证220×219pt小浮层、隐藏与X关闭分开、源截图质量不随HUD缩小而降低。已检索官方Computer Use资料，但未建立其精确窗口／按钮几何，不称1:1。严格Host聊天生命周期仍非当前presence lease等价；普通Mac应用cold Native hover／现代Native tooltip及完整Unicode keyboard／composition仍未完成。页面tooltip与Unicode读取不替代这些目标。`full_goal_complete=false`。
- **交付**：F15三条逻辑提交已推公开[现有PR1](https://github.com/DestroyedTeam/RealWorldInteraction/pull/1)，a7f28f9的CI38697636045已绿；本F16批次尚待架构／行为／本次实机修正／文档拆分提交及新head CI，不以F15绿覆盖本批。原始按时序图片与实证见 `/Volumes/ChatGPT/Real World Interaction/outputs/validation/f16-owned-browser-input-2026-10-15/REPORT.md`。调用／保存证据中的工具错误亦保留，不与页面输入效果混算。

--- 以下完整旧历史均为as-time；原字节保留，不覆盖本节 ---

<!-- RWI_F15_CONTENT_SNAPSHOT_CSS_CURRENT -->
## 当前：独立内容快照已实机验收；物理／CSS坐标误标已修正（2026-10-15）

- **源码与回归**：唯一Root 449份源码／同349受管路径。当前fmt、workspace test、Clippy及架构检查均实际exit0：1179 passed／11 ignored／44 suites。CSS修正同输入BASELINE／MODIFIED／ROLLBACK／REAPPLY=0/3/0/3项、进程均exit0；初始内容快照0/8/0/8仍保留。原604行架构超限、拆分后的Write导入编译错误、两个Clippy101及其修复均留原件，不放宽阈值或断言。
- **新增工具**：`browser.snapshot`只读取本Agent创建的独立Chrome／私有profile，需新的显式`snapshot`授权；旧`observe`权限不自动升级。输入仅device_id、原session_ref与有界max_nodes；不附着用户现有浏览器、调试端口或profile，不接收JS、Native frame／lease，不发送鼠标键盘或激活窗口。
- **实际使用发现并修复**：新会话A1真实typed调用读到了原始PNG与AX，但把DOMSnapshot原始物理矩形误标为CSS，整体记unknown，原响应与图片不改写。复核[Chromium DOMSnapshot](https://chromium.googlesource.com/chromium/src/+/main/third_party/blink/renderer/core/inspector/inspector_dom_snapshot_agent.cc)及[Page布局实现](https://chromium.googlesource.com/chromium/src/+/main/third_party/blink/renderer/core/inspector/inspector_page_agent.cc)后，改用同次legacy／CSS visualViewport未取整尺寸比值换算，保留原始物理矩形；包括设备与浏览器zoom，不从PNG大小、固定2倍或OS显示器DPI猜测。缺失／不一致指标或前后视口变化会丢弃观察，仍不声明原子快照。
- **不同新实例A2实机结果**：fresh Host真正加载typed工具并只读调用一次，实测比例2，14/14条矩形换算误差0；RootWebArea CSS为[0,0,960,633]、原始物理为[0,0,1920,1266]。只读值精确“RWI 中文 🙂𝄞”，按钮disabled=true；文档与视口前后相等、debugger_detached=true。`atomic=false`、`coverage.complete=false`、`input_authority=false`；Unicode读取不是键盘／composition，也不授权Native坐标点击。
- **图片质量与边界**：原始PNG 1920×1266、SHA `d43c96a114d2a949f780308bdce99d26ebca8b36de093db405060369e158c68d`，与A1页面PNG逐字节相同：修正元数据而非缩图／重编码。另保留1920×1440原生窗口PNG，含Chrome工具栏；页面快照不包含单独翻译气泡或OS弹窗，不能把它当Native弹窗覆盖通过。主窗和翻译气泡在A1独立Native发现中均随移至授权虚拟屏。
- **清理与部署**：A2自有子进程实测548ms、exit0、无强杀；独立ps无原PID、完整CG清单0，专用Rust HTTP fixture实际exit0，私有测试profile保留。临时策略已恢复原ABSENT并重载同一签名Agent；当前Agent `3c13d8f4…`、MCP `57cd5853…`，稳定24B签名／CA／配对与四项TCC保持，无人工授权、无游戏／用户文档输入。
- **Host兼容与无人值守**：原会话旧MCP对新方法在派发前报unknown capability，0输入；遵照用户既有“无法加载新工具时新开同项目会话接力”授权，两次独立新任务实际加载typed工具完成验收，不以stdio探针充当GUI，也未要求用户重启或配合。生产安装仍是Host级路径，不依赖业务页面、项目checkout或oracle启动；页面／期望文字仅属于本次fixture与调用层。
- **Live与完整目标**：已有220×219pt小浮层、隐藏／关闭、最小化采集与Stop有限实证继续保留；当前仍是MCP Apps可见组件／presence lease，不称严格Host聊天生命周期等价。普通第三方／Chrome冷Native hover、现代可见tooltip、完整Unicode键盘／composition及browser-content hover／click仍未完成；既有前后台、切窗、冲突、模态等有限结果不重放、不泛化。`full_goal_complete=false`。
- **交付时间点**：本节写入时，本批尚待逻辑拆分提交／推送[现有PR1](https://github.com/DestroyedTeam/RealWorldInteraction/pull/1)与新HEAD CI；旧7efdac0的绿不覆盖本批。纯协议职责移动已在独立冻结copy中fmt通过、17项旧匹配测试通过，行为与架构将分开提交。按时序未编辑图片与原始记录：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/f15-owned-browser-snapshot-2026-10-15/REPORT.md`。

--- 以下完整旧历史均为as-time；原字节保留，不覆盖本节 ---

<!-- RWI_F14_LIFECYCLE_AND_TARGETS_CURRENT -->
## 当前：自有浏览器生命周期与按需说明已部署并有限实机验收（2026-10-15）

- **回归**：唯一Root的443份源码／同343受管路径；fmt、workspace test、Clippy及架构检查实际均exit0，1166 passed／11 ignored／44 suites。原Clippy101与修复前结果保留；本节复用原件，不重跑已完成操作。
- **新增能力**：`browser.session` 只开放隔离浏览器的create／原请求query／精确close。默认关闭，单独本机授权；不接管已有浏览器、profile或调试端口。保留durable请求身份、uncertain不重放、旧引用失效、进程birth／UID核验与一次自有子进程信号限制。不是网页snapshot／hover／click，更不替代原生工具栏和系统弹窗操作。
- **真实Host b1负例**：自有窗口1200×1087高于1080点虚拟屏，移动在执行前拒绝；原窗口位置未改。close实际使用一次自有signal9，不称正常退出，也不因后续b2成功改写原负例。
- **修正与真实Host b2**：新自有窗口请求960×720，Native独立读到同尺寸；一次移动后独立坐标[1824,24,960,720]，在已分配虚拟屏内。精确close实测173ms、exit0、无强杀；原请求query、旧Agent引用拒绝、关闭后新请求旧引用拒绝均验回。独立ps无原PID、完整CG清单为0；私有测试profile保留。2000ms是首次close的最大等待预算，不是固定休眠；不由此宣称相对b1或Computer Use提速。
- **默认权限回滚**：临时about:blank授权已经删除并重载同一签名Agent。相同query实际BASELINE／MODIFIED／ROLLBACK为 unavailable → request_unknown → unavailable；原始ABSENT恢复。四项TCC仍有效，稳定签名／配对未换，不需人工授权；不改用户已有Chrome或主目录权限。
- **输出精简**：`computer.targets` 仅延后精确路径且原文完全相同的21项说明，通过原有`computer.result`按需读取。真实已装Rust MCP原始39055B、compact16263B；544个原始事实叶子逐项一致，21项说明逐条验回原文。控件、坐标、动作、unknown、授权及失败原因不删。字节不是token数、CPU或实机提速证明。
- **部署**：Agent signed SHA `9bd0d605…`，MCP `df4f6343…`；真实Host已加载新工具并完成上述GUI操作，不只是stdio发现。Agent重载后的新原生身份使旧frame失效，未重放旧输入。非凭工具数量声明全部功能完成。
- **Live与无人值守**：既有真实预览已缩为220×219pt，独立隐藏／X关闭，源截图不因面板缩小重压缩。已检索Computer Use公开资料，但未证实其精确窗口尺寸／完整按钮几何，不称1:1。Live仍使用可见MCP Apps组件与1500ms presence lease，不等同严格聊天生命周期。无需用户切窗或目视配合，不操作游戏／已有文档；遇系统必须由本人确认的步骤不代填密码或越权授权。
- **仍待推进**：普通第三方／Chrome冷Native hover、泛现代可见tooltip、完整Unicode键盘／composition，以及显式browser-content snapshot／hover／click。合作owner事件、AX整值替换、DOM效果与native输入不能互相升级；旧负例与unknown保留。`full_goal_complete=false`。
- **交付时间点**：本节写入时，本批源码尚待合理逻辑提交／推送现有PR1及新HEAD CI；旧CI绿不覆盖此批。后续实际提交与CI以[现有PR](https://github.com/DestroyedTeam/RealWorldInteraction/pull/1)为准。逐步原图／本机证据：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/f14-owned-browser-host-2026-10-15/REPORT.md`。同四角色保留源码B/M/R=0/3/0与本次文档1/0/1的原始命令、输出、哈希和回滚证据。

--- 以下完整旧历史均为as-time；原字节保留，不覆盖本节 ---

<!-- RWI_FINITE19_FINAL_CURRENT_SINGLE_CLOSE -->
## 当前：有限架构批次已本地验证／部署，Native按实际有限结果分层（2026-10-15）

- **当前源码／回归**：同436源码／330受管路径；manifest `74fa0e46877459a53b4d28288280dddc54e1f985ad18fc639129eb8873f08152`。19项职责拆分加既有测试socket初始化顺序修正；Root原B与最终M及独立copy ROL／reapply实际结果见同330角色，不把局部／原失败改写成功。最新fmt/test/clippy=000，1141 passed／11 ignored／44 suites，M的TEST事件被full3复用而非重跑。
- **原失败保留**：最初M101是编译成功后既有F05测试的peer-close／timeout EINVAL22竞态，不是生产FD故障。相同固定调度独立B/M/R/Re为101/0/101/0，生产cfg(test)前缀未变。实际本地architecture checker19→0且未调ceiling／allow；这不是远端GitHub CI已绿。
- **实际部署**：七build/sign命令全部0；Agent-only部署新PID47675／instance `42539ec4-4142-4af9-8859-d134c2264e8a`／signed `09930ce0f7309e41a3a2fbc2530d108e05ed9ea6801b0785f7cf4967855f68e4`。部署未改稳定24B证书／DR、CA／配对／TCC／MCP与Host配置；P12仅Agent项变化。上述PID与部署后context_valid=false属于当时证据，之后系统Native启动／会话已变化，当前重绑事实另列，不补输入授权。
- 原自有50306／cg52479：safe AXPress counter0→1；750ms drag实际1down／12move／1up，completed1，采样inactive／key=false／front=false，仅此有限Native接收通过。
- typed hover被旧Root MCP convenience parser在dispatch前拒绝；低层pixel enter因动态tick使anchor／blank旧帧失效，Native=false／provider dispatch0。原负例不重放，不推通用hover成功。
- 原生命周期handle85426后来UnknownProcess；独立ps50306 exit1／stdout空、ownerDir缺失／lifecycle文件缺失，而最后ownState仍running／tick424。退出状态与provider closed均unknown，不能补timer exit0。
- **新启动会话恢复**：实际Native session从boot1791360464变为boot1792037315，Agent1407／8f802e9b重新运行；已装09930ce0与12项公开文件hash保持，四TCC有效。虚拟屏同UUID13E4但ID5→4／源像素比例2→1，旧frame／lease／输入不重放。重启发起者不推断。
- **新静态Native**：同新源码构建fixture36406b9a，8333／cg388上typed合作owner Enter8／Exit9各一次；独立callback与registered tag/window/NULL userData匹配，provider dispatch2／duplicate0／rejected0；inactive／key=false／front=false。仅legacy合作校准，不推普通Chrome／现代tooltip，tooltip请求0。
- **局部焦点／整值文本**：一次focus_element后三轴ready；一次set_text整值“RWI 静态验收 🙂𝄞”25 UTF8 bytes，双CFString、独立fresh AX与receiver委托均相等，非键盘／composition；完整OS前台窗口身份unknown不改写。
- **新靶场生命周期**：原120s进程handle85928真实exit0，state closed／timer close1／provider_closed=true；owner目录不在、exactPID catalog完整0、ps1且stdout空，detach=true。它不追溯证明旧50306退出码；新启动前实例guard拒绝已保留。
- **Live外观**：既有真实原图为220×219pt紧凑非激活叠层，眼睛划线隐藏与X关闭分开；本次又查官方Computer Use公开文档，未建立其准确尺寸／完整按钮几何，不称1:1复刻；源截图不因面板缩小而重压缩。
- 原始按时序截图与完整Native分层报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/finite19-unattended-native-2026-10-15/REPORT.md。全部验收无人配合；不操作游戏／已有文档或请求系统授权。
- **完整目标仍未完成**：C1普通第三方／Chrome冷Native hover、C2泛现代可见tooltip、C3完整Unicode键盘与显式browser-content路线仍required；合作owner、AX整值替换、Native ACK与DOM效果不能互相升级。Live当前仍依赖可见MCPApps组件与1500ms presence lease，不是严格聊天生命周期／CU等价；既有Source22最小化Live与同会话Stop180ms有限正例保留，旧Source22提前detach的worker终态仍unknown。
- **提交／CI**：保留既有逻辑commits与PR1的as-time记录；本事务不执行Git，不声明远端HEAD或GitHub CI当前成功。本批次六条源码逻辑提交已由独立Git原件验证，HEAD09e72756；此文档后续提交与推送／exact-head CI结果另附真实事件，不预报成功。`full_goal_complete=false`。
- 本轮原始JSON／未编辑截图、部署与有限Native分层报告：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/finite19-architecture-and-deployed-native-2026-10-15/REPORT.md`。只消费既有证据；不运行Cargo、部署、GUI或Git。

--- 以下全部旧历史为as-time，原字节完整保留；旧Current／pending不覆盖本节 ---

<!-- RWI_SOURCE22_STOP_FINAL_CURRENT_SINGLE_CLOSE -->
## 当前：Source22 最小化Live与同会话Stop已有限实机验证（2026-10-15）

- **当前源码／回归**：同403源码、297受管路径；Rust manifest `dcd8178d207900515a41191c38ee89c0860a77c4c7039041d247e7a4caa9e4d2`。Source23仅同名r94测试模块原字节移动，匹配12/12、checker实际20→19（仍exit1）；Stop匹配0/5/0/5均exit0，同固定150ms调度输入返回worker_done false/true/false/true。最新fmt/test/clippy=000，1141 passed／11 ignored／44 suites；不重跑或升级为Native证明。
- **Source22有限Live正例**：自有窗口一次最小化后独立mini=true、appactive=false／key=false，source与HUD持续推进且running／image有效；一对非原子样本差1tick如实保留。Source22旧live:1提前detach后的worker最终状态仍unknown，新Stop结果不是旧worker的追溯证明。
- **新Stop真实闭合**：新Agent8015／instance `cbdb45ac-8080-4954-8ace-9c587ee0b12b`、signed `6abdbe45fb2d1a7637442678baa1700f82e673f32259d7fb367f037a3d44c420`。新自有Receiver10166／cg52369上的同会话live:1，Stop实际返回stopped、worker_done=true、stop_completion=drained（soft500ms／实测wait180ms）；detach之前独立同会话status仍worker=true且图清／不可见，然后两binding detach=true。Stop后Source仍running／tick219，未被Stop关闭；exactAgent on-screen inventory为0只证明隐藏边界，不证明全局销毁。新120s fixture实际exit0，exactPID catalog完成0窗口、ps exit1／stdout空。首次fixture准备FileExists／exit1保留，只改准备目录与新identity后成功，无输入重放。
- **部署／权限边界**：Agent-only五build/sign命令和既有atomic部署实际成功；稳定24B证书／DR、CA／配对／四项TCC、Host与MCP21保持。P12仅Agent项变化，另外11项逐字相同；实际loaded context_valid=false／未知保留，不补桌面解锁、全局前台或输入授权。
- **尚未完成**：C1普通第三方／Chrome cold Native hover仍H1/H2阴性；C2泛现代／Native可见tooltip未完成；C3完整Unicode键盘与显式browser-content路线未完成，AX整值替换不是键盘／composition。上述完整目标不删、不用合作owner或ACK代替。C5公开proxy／foreign renderer、C6自有Wine、C7可靠性与输出精简既有有限结果保留，不重放。
- **交付／CI**：Source21已5逻辑提交并推现有公开PR1，remote as-time `8cb84f55…`；随后CI run38669309139架构检查失败，阈值不放宽。Source22行为 `0b420292…`、Source23纯架构 `4fd87f19…`、Stop行为 `8db8ffbf…` 三条新本地逻辑提交已完成，当前local HEAD `8db8ffbf…`；本轮未推送，不假称remote HEAD当前值。架构仍19项超限需继续职责拆分与实际CI复验；不把本地Rust全3当CI全绿。`full_goal_complete=false`。
- 原始截图、部署／同会话Stop／生命周期证据：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/source22-stop-soft-drain-unattended-native-2026-10-15/REPORT.md`；本次只消费既有实证并收口状态／同四角色，不运行Cargo、部署、GUI或Git。

--- 以下全部旧历史为as-time，原字节完整保留；其中旧Current／pending不覆盖本节 ---

<!-- RWI_SOURCE21_FINAL_CURRENT_SINGLE_CLOSE -->
## 当前：Source21 已验证的输出精简与有限验收／交付状态（2026-10-15）

- **当前源码**：同401源码／295受管路径；Source21仅显式 `include_timings=true` 且 coverage完全相等的成功snapshot去重，普通默认原已去重。完整coverage保留一份，timings／必要控件／坐标／动作／unknown与full retained cache不删。
- **实际回归**：matching 0/5/0/5 全0；固定记录输入经真实Rust投影 B/M/ROLLBACK/REAPPLY序列化5798/4918/5798/4918B。既有integration期望修正同输入101/0/101/0；原全3[0,101,0]保留，最终fmt/test/clippy=000，1131 passed／11 ignored／44 suites。字节不是tokens／CPU／实机提速。
- **部署事实**：Root实际release MCP build/copy两命令0/0；MCP-only atomic安装0、三paired只读smoke000，MCP11493ef…→e64efa8b…。Agent19 PID84449／instance31185fc2…／signedf05c2fc…不变，P12仅MCP项变化，另外11项保持；证书／CA／配对／四项TCC与Host设置未改，无Host／Agent重启。三stdio smoke不充当GUI验收，旧Root连接未声称刷新。
- **本轮真实工具／Native观测**：新内部actor一次真实loaded snapshot保timings、/coverage引用与完整retained cache，同帧result只读且native_dispatched=false；实际文本5049B／structured重序列化4991B，仅证明新连接有新行为，不证明全部旧连接或整binaryimage刷新。当前任务Live从initial queued真render220×219，原source1320×1104且source/HUD 221=221→222=222。Minimize仅一次AX-25204 uncertain，独立mini=true、durable终态／释放，未重放；最小化后独立source tick344仍前进，Live paused live_layer_order_unknown并清图，不能称minimized freshness pass。已stop worker_done、两binding detach；原600s fixture真实自然exit0，独立exactPID inventory完成0窗口、ps exit1且stdout空证明原PID不在。
- **完整目标边界**：泛现代第三方后台hover／可见tooltip、完整Unicode键盘与显式browser-content路线仍未完成；合作owner校准、AX整值替换、Native指针、浏览器DOM效果分别报告，绝不互相升级。旧拒绝／uncertain／partial、输入once／noReplay与生命周期实际退出原样保留。

| 有限项 | 当前事实与范围 |
|---|---|
| C1 · negative_retained_required_feature_pending | Chrome cold Native后台hover H1/H2仍DOM0／无高亮，sender memory不升级recipient效果；不重放旧输入；泛第三方hover仍须真实实现与新独立接收验收 |
| C2 · visible_native_tooltip_pending | 现代／Native可见tooltip未完成；own合作owner Enter/Exit校准不冒充泛化支持；request callback与可见tooltip独立证明，不猜foreign tag／pointer或自动激活 |
| C3 · full_unicode_keyboard_and_browser_content_pending | ASCII/BMP键盘入值但non-BMP229未入；显式AXValue整值Unicode替换已有限验证，不是keypress／composition／append；显式browser-content路线未整合；原负例／partial保留，不能以set_text替代完整键盘或网页点击目标 |
| C4 · render_verified_minimize_paused_honest_boundary_fix_pending | 真render220×219及source/HUD221、222配对通过；一次minimize effect独立为真，source tick344仍更新，Live却paused／清图／live_layer_order_unknown；不是minimized动态Live freshness通过；Source22最小修复仅work候选待，旧queued为as-time非当前结论 |
| C5 · bounded_public_proxy_and_foreign_renderer_verified | 公开AX控制代理与真正foreign renderer有限新case已过；原Files AX-25204 uncertain后独立panel打开事实保留；不推自动owner委派／全popup族权限，不重放uncertain输入 |
| C6 · bounded_owned_Wine_counter_verified | 一个自有Wine客户端counter0→1并自然exit0已过，global前台tuple未知；不是raw／relative／capturedcursor全客户端支持，不操作用户游戏 |
| C7 · reliability_and_new_loaded_output_bounded_verified | CFString NUL保真／invalidUTF16 error修复已部署；3短样本不冒提速；Source21新actor真实去重且cache原件保留，旧Root连接duplicate保留；仅显式timings exactequal coverage省序列化字节；不是tokens／CPU／全旧连接刷新 |
| C8 · four_local_code_commits_done_final_docs_and_remote_push_pending | 四条本地源码逻辑commits真实完成，HEAD0729a910；一次当前文档收口与既有公开PR推送仍待下一真实命令；未声称已push／remoteHEAD同步，不forcepush／release，不混入F14或Source22 work候选 |

- **真正第一未完**：已验Source21源码的最后文档commit与现有公开PR推送；一次显式文本文档commit、推送现有PR1并独立核对远程head与PUBLIC状态。`full_goal_complete=false`；已完成R46/R51／R65/R67／R79/R80／R84／R87/R89等不重放，不增全framework笛卡尔积门槛，也不缩窄用户完整目标。
- 证据与单次文档／同四角色闭合：`/Volumes/ChatGPT/Real World Interaction/work/source21-final-status-single-close-2026-10-15/RESULT.json`。本次只消费既有源码、回归、部署与Native原件，不再运行Cargo／部署／GUI。

--- 以下全部旧历史为as-time，原字节完整保留；其中旧Current／pending不覆盖本节 ---

<!-- RWI_SOURCE15_DOC17_SOURCE16_DEPLOYED_PENDING_NATIVE_CURRENT -->
## 当前进度（2026-10-15，Doc17；历史记录完整保留）

- **当前源码与部署**：Source16 同401源码／295受管路径，匹配测试 BASELINE/MODIFIED/ROLLBACK/REAPPLY=0/4/0/4，全部 exit0；fmt/test/clippy 实际全0，1114 passed、11 ignored、44 suites。Agent-only 已以同一本地签名证书部署：PID62173，instance2627c3cf-b737-43b4-8523-4147bdc1c493，signed SHA5476f3db…；MCP11493ef…、配对、CA、Host与四项TCC保留，仅Agent保护项合法变化，另外11项不变。Source16无需再部署MCP或重启Host，但其 Native settlement 收益尚未验证。
- **Source16合同边界**：原两次 mandatory AXValue readback、sole setter／no-replay与身份 guards 不变；仅已知不匹配时追加至多2次只读回读，额外100ms是 soft wall预算，不是强抢占或硬上限。不给焦点票／DOM目标升级，也不重写原 partial。
- **已观察而非泛化通过**：Source13/14 后台专用Chrome焦点后来独立AX三轴确认；键盘ASCII/BMP+Z入值，但两个non-BMP仅229而未入值，完整Unicode键盘目标仍未通过。Source15新的显式 AXValue route 单次写入33 UTF8 bytes／26 UTF16 units全Unicode，后来Native与DOM均完整；立即原双读 partial 仍保留，Native独立回读约26.7s，不称亚秒验证。单次clear原第二读与DOM空值成立，第三snapshot字段省略为unknown。原生命周期wrapper0不是Chrome进程exit0。
- **现代hover／tooltip仍未完成**：H1默认hover以及H2显式background_appkit_experimental、无delta的单次实验均DOM0／无高亮。H2实际251ms（claim7、act_checked238、release2），Native finished且无pending，Chrome inactive／own Peer active-key为采样事实；不是hover或native-tooltip成功。T1、generic hover与全功能目标继续pending。
- **Live已有验收**：专用预览220×219pt、44pt命中区与隐藏／恢复／关闭及caption AX实际记录保留；未降截图源质量，不重放此项。
- **真正首个未完成**：下一步：执行已冻结、尚未启动的 Source16 新独立 Native settlement 生命周期控制器；随后由授权的新鲜 Host 加载真实五字段 computer.set_text schema，在专用虚拟屏 own Peer/Chrome 上验收，非凭工具数或回执判定目标。
  冻结控制器：`/Volumes/ChatGPT/Real World Interaction/work/source16-settlement-native-next-controller-2026-10-15/COMMAND_METADATA.json`（SHA4af704ec…）；仅uppercase GO arm，目前GO=false／未launch，无第二flag。验收须通过真实loaded工具，不以stdio smoke、工具数或ACK当Native效果。packet绑定的Source16 after-deploy角色037为不可变as-time provenance，Doc17不会形成mutable角色循环。
- 后续继续完整前后台／Command+Tab／冲突／模态／状态恢复／foreign PID／性能矩阵与合理提交、标准PR／公开仓库交付；**full_goal_complete=false**。用户休息期间不请求人工，不在本事务重跑Cargo、GUI、部署或Git。

--- 以下为此前完整历史（as-time，不覆盖）---

<!-- RWI_SOURCE13_DEPLOYED_SOURCE12_F14_PARTIAL_DOC16_V1 -->
## 当前：Source13本地应用身份保全已稳定部署；Source12前／后台实证分层保留，下一项为新coldBG Native验收 · 2026-10-15

- 唯一Root Source397为`bc22fb3d50bd65d2acf2fb237f68f59ebbac2cd2f3b946794805dcc162b2e6ef`，managed290不扩；本Doc2不在Rust/Cargo manifest。Source13只调整本地semantic focus的应用身份保全：不同应用使用实际保留的public app/PID/birth，同应用保留完整精确窗口校验；全局窗口未知仍null，**不是typing或全局键盘授权**。同输入0→6→0→6退出0000、397全hash恢复、严格combined patch与同四roles已实际闭合。全3真实000／1091pass／11ignored／44suites；原E0382 MOD101与准备format缺tests路径exit1及其修正均保留，不重跑旧输入。
- Source13 release build／sign五命令全部0，同证书24B／exactDR稳定部署Agent70892／7f617c66-9f23-44e6-8f5c-91da156d898b／`17c853822ca9856be431e603e59c4ff00adc8d6a22f954a3f8e29ccf402b9da1`，不是wrapper旧SOURCE12 label充当身份。MCPa3ab／CA／配对未改；新P12bc208只Agent项a12→17c合法改变，另11项当前hash一致。Loaded context首次false后二次只读true，四项TCC仍true；无Host或人工重启、无私钥读取。
- Source12原FG42115仅focus一次，setter0／212ms；即时AXFocused=false、UI CFfalse→true，原receipt **unknown**保留。随后独立目标field_index2／Window A text两采样三轴true，DOM heartbeat activeElement=text；startup前台、typing0，因此**不是后台F14通过**。其最终finite partial与原controller1／Oracle0／Chrome退出未知保留，AXClose与window discovery0／detach不等于进程exit0。
- Source12真正coldBG46270只发一次typed focus，AXFocusedWindow -25204、Native0、typing0，DOM未变；该负结果不重放、不抹除，pre-focus完整tuple未观测不能假称保全。原600秒oracle实际exit0、open wrapper实际0；精确own AXClose一次后settled discovery0并detach，最后process仍在。**open0和window关闭都不是Chrome进程退出证明**。
- 当前Source13已部署但新的本地focus／Unicode DOM效果未验收；generic modern hover／tooltip、剩余状态／foreign PID、分层性能及合理commits／标准PR／公开URL仍未完成。旧1.5秒阴性与非clean A/B限制继续保留，不宣称提速或全目标完成。
- 真正第一未完已绑定[COMMAND_METADATA](/Volumes/ChatGPT/Real World Interaction/work/source13-f14-cold-background-next-controller-2026-10-15/COMMAND_METADATA.json) `f72a9652c5668271d2a3a8f22212a18a766cd779a96c2c1db020d16834ce53b7`，runner `f313abe4504c7d6d779519b052748453166096eef10b510ecfcf8b72f420a8ec`：`rtk proxy python3 /Volumes/ChatGPT/Real World Interaction/work/source13-f14-cold-background-next-controller-2026-10-15/next-runner.py`（本仓cwd）。新唯一82b519dc profile／600秒Rust只读oracle＋open -g -n仅启动生命周期；ACCEPTANCE是新LAUNCH_READY中oracleREADY／open wrapper0，**不是Native PID、virtual placement、inactive、AX或DOM／F14通过**。actual oracle二进制12b726已冻结；-g只请求不激活，Chrome可自行激活，后台必须独立观测；fresh loaded RWI以真实own PID/birth/argv/window/virtualUUID13E4绑定，不触用户窗口、不用physical fallback。即时unknown只观察，不重放setter；typing须原guard与独立三轴ready，不把public-only witness作键盘通行证。

[Source13同四roles](/Volumes/ChatGPT/Real World Interaction/work/source13-local-public-app-custody-role290/RESULT.json) · [全3](/Volumes/ChatGPT/Real World Interaction/work/source13-local-public-app-custody-candidate-2026-10-15/full3/RESULT.json) · [Source13部署](/Volumes/ChatGPT/Real World Interaction/work/source13-agent-build-sign-candidate-2026-10-15/agent-deploy-v1/DEPLOYED.json) · [Source12 FG](/Volumes/ChatGPT/Real World Interaction/work/source12-f14-fresh-host-native-2026-10-15/RESULT.json) · [Source12 coldBG负结果](/Volumes/ChatGPT/Real World Interaction/work/source12-coldbg-f14-fresh-host-native-2026-10-15/RESULT.json) · [原oracle终态](/Volumes/ChatGPT/Real World Interaction/work/source12-f14-cold-background-next-controller-2026-10-15/case-source12-coldbg-f14-20261015-5809627a/ORACLE_EXIT.command_execution.json) · [当前P12](/Volumes/ChatGPT/Real World Interaction/work/source12-deployed-doc16-status-transaction-2026-10-15/PROTECTED12_AFTER_SOURCE13_DEPLOY.json)

---
以下全部旧全文完整原字节保留；旧Source11／12未部署、旧F14入口未执行或旧pending只属于其as-time，不覆盖原失败、阴性、未知或有限阳性。

<!-- RWI_SOURCE11_DEPLOYED_WALL_PHASES_DOC15_V1 -->
## 当前：Source11已稳定部署，分层wall实读闭合；当前未复现旧1.5秒，回归有限Chrome／F14计划 · 2026-10-15

- 唯一Root Source397为`9909c2161c251329af1b61fcb060b2dd3f93d0d98261fac13a9532b1d5956b19`，本Doc2不在该Rust/Cargo manifest，managed290不扩张。`Engine::observe_with_region`／`adapter_status.observation_wall_timings` matching0→2→0→2退出0000、完整397恢复与严格patch重建已实证；Root full3真实000／1080pass／11ignored／44suites。不同预备filter observation_wall_timings_仍只是0tests准备记录，不冒充matching observation_wall_instrument_。
- 同稳定证书24B／exactDR的release build／sign五命令全部0；Agent实际新60460／eb3ab004-d7ba-4f2d-89f3-0746f53db399／`8b18cfd602007d960efb1b5ca4b8f8be06a51519b5ab37780f6ab954ab199f9c`，服务复起。MCPa3ab／TCC四项／CA／配对不变，无Host或人工重启。当前P12独立hash仅Agent项9e076→8b18合法改变，另11一致；旧保护map按as-time保留，不当新基线，无私钥读取。
- Loaded Native三次当前wall197／142／140ms，scene151.177／105.357291／100.150583ms、popup1.625875／2.758292／6.592ms、caps2.5215／1.306959／1.146916ms。原图1320×1104／7controls保留；clock为monotonic wall，CPU未测／计时层非完整（不含Agent queue／serialization、RPC、MCP、Host）。目前最大被测层scene_ms；**当前未复现旧1.5秒，但不能宣称已解决原根因**。
- full3重link fixture成df68ac68（native source未改），而历史fixture是e030；这不是clean同binary A/B，**不能宣称仅加instrumentation导致提速**。诊断借原observation ref读取、details无Native派发，Root旧MCP catalog未声称刷新。
- AXClose单次returned、独立Nativeclosed／sequence1／timer0，waitable child实际exit0／stdout literal保留／stderr空、detachtrue；无输入重放或human。预备operator错找M内modified-hashes的exit1、Native firstcontext=false后二次readonly=true、旧fixturehash启动前error1（未启child）均保留，不升级为新Nativeinput失败或因果修复；旧101／127等历史不抹去。
- 机器接续已绑定真实[COMMAND_METADATA](/Volumes/ChatGPT/Real World Interaction/work/f14-inactive-content-next-controller-2026-10-15/COMMAND_METADATA.json) `9688dd17…`／runner `f29950c3…`：ACTIVE_OBJECT=新的独立Chrome plain-editable semantic-focus生命周期；LAST保留旧R91 DOM0／🙂input0与Source11已闭合；NEXT执行`rtk proxy python3 /Volumes/ChatGPT/Real World Interaction/work/f14-inactive-content-next-controller-2026-10-15/next-runner.py`（本仓cwd），输入固定旧成功lifecycle templates、Rust oracle及新fixtureHTML／Source3979909。ACCEPTANCE仅新case-f14-editable-focus-20261015-3dfe2749/LAUNCH_READY.json中真实新oracleREADY／新profile Chrome process-start，不是Native window、placement、inactive、DOM或F14成功。生命周期入口当前未执行；启动可能激活Chrome如实披露，numeric display5只是hint，输入前由loaded RWI fresh验证virtual UUID，禁止physical fallback；不再Source11重build或旧R91 input重放。

- 真正第一未完恢复有限Chrome inactive／F14：fresh exact window／focus／emoji／content有限恢复或明确不支持；随后generic hover／tooltip、状态／foreign PID和logical commits／PR。具体新allocated runner由Root绑定，旧Chrome阴性和modern hover未实现不改成完成；overall goal=false，用户睡眠不需要人工。

[Source11全3](/Volumes/ChatGPT/Real World Interaction/work/source11-observe-wall-phase-candidate-2026-10-15/full3/RESULT.json) · [Source11部署](/Volumes/ChatGPT/Real World Interaction/work/source11-agent-build-sign-candidate-2026-10-15/agent-deploy-v1/DEPLOYED.json) · [Native分层与清理](/Volumes/ChatGPT/Real World Interaction/work/source11-loaded-native-wall-phase-2026-10-15/RESULT.json) · [当前保护12](/Volumes/ChatGPT/Real World Interaction/work/source11-deployed-doc15-status-transaction-2026-10-15/PROTECTED12_AFTER_SOURCE11_DEPLOY.json)

---
以下全部旧全文保留原字节；旧未部署、下一步Source11及原低／高耗时描述属于其as-time，不抹旧错误、阴性或扩大新有限结果。

<!-- RWI_SOURCE10_DEPLOYED_NO_SPEEDUP_DOC14_V1 -->
## 当前：Source10 已稳定部署；同条件 Native A/B未观察到提速，下一项补齐分层wall计时 · 2026-10-15

- Source397仍为`f77beb83744aae56e68bbba95acd47edf7f5b455fe1228cb66d439e4e3662db6`，本Doc不改Rust、Source397不包含这两Docs，managed290不扩张。Source10四个实际AX对象局部50ms检查缺口已部署，不能据此宣称主要1.5秒根因已修或总probe保证50ms；epoch／CFEqual／fresh guards、原inputfocus路线和授权边界保持。
- 稳定release Agent实际old25986／377c／4c45→new35166／80a99b28-bc1d-4636-8317-9d600d223e4f／`9e07628dca62e54339725e0b0c7480394f9f0b70b11830947a6e8ad29297e815`。证书24B／exact DR相同，CA／配对／TCC四项保持，MCPa3ab及其旧loaded进程未换；不重启Host、不需human，Root旧hover catalog仍pre-options，不伪称刷新。新protected12只Agent项hash改变，另11项实际hash一致；旧bc3b仅as-time保留，无私钥读取或运行时配置修改。
- build／ditto已实0；初copy argv错位127及原stderr保留，resume只步骤2–4实000，没有重build或ditto。Source10原Clippy101／纯测试repair以及最终full3 000／1078pass／11ignored／44suites继续按as-time保留；Doc14不重跑Cargo或GUI。
- 同旧MCP进程／冻结fixturee030／同virtual UUID13E4／origin[1824,24]／source1320×1104／maxedge2048，snapshot wall before1694／1660／1661ms→after1696／1661／1665ms，**没有实测提速**。after Nativecapture88／65／71ms；timed observe1614／image38／adapter1653ms。对象局部timeout SDK缺口确实修正，但该缺口为主要1.5秒耗时的因果根因未证明；CPU与Host queue未测，release MCP候选未部署，不猜测其收益。
- 初title discovery0启动race完整保留，仅用exactPID38700随后discover1，不是重发input；本轮AXClose returned、Nativeclosed／safe0／sequence1、detachtrue，自有窗口清理完成，无input重放。旧88436生命周期阴性、合作owner有限阳性、generic hover／tooltip／Chrome／F14未完成边界不升级。
- 真正第一未完=Source11：scene assembly、post-capture popup inventory／capabilities及RPC尚未计时层补最小wall-only观测，先按实测层定位≤2热点再做候选修改／稳定部署／匹配A/B；不再指向Source10重build。剩余有限Chrome／F14／generic／状态与合理commits／PR继续保留，overall goal=false，用户睡眠无需人工。

[稳定部署](/Volumes/ChatGPT/Real World Interaction/work/source10-agent-build-sign-candidate-2026-10-15/agent-deploy-v1/DEPLOYED.json) · [build／sign实际结果](/Volumes/ChatGPT/Real World Interaction/work/source10-agent-build-sign-candidate-2026-10-15/RESULT.json) · [同条件Native A/B](/Volumes/ChatGPT/Real World Interaction/work/source10-loaded-native-latency-2026-10-15/RESULT.json) · [新protected12](/Volumes/ChatGPT/Real World Interaction/work/source10-deployed-doc14-status-transaction-2026-10-15/PROTECTED12_AFTER_SOURCE10_DEPLOY.json)

---
以下旧全文完整原字节保留；旧“Source10尚未部署／下一步build”等仅属于其当时时序，原错误、阴性和有限阳性不被覆盖。

<!-- RWI_SOURCE10_CHECKED_AX_TIMEOUT_DOC13_V1 -->
## 当前：Source10 四对象局部 AX 超时离线通过；fresh Host typed／错注册／geometry有限实机闭合 · 2026-10-15

- 唯一Root Source397 当前 `f77beb83744aae56e68bbba95acd47edf7f5b455fe1228cb66d439e4e3662db6`，managed290不扩张。`foreground_state`／`checked_foreground_object_timeout`对本次实际app、focused、after_app、after_window四个对象各设并检查局部50ms；失败原生status保真、无重试。没有systemwide timeout、授权缓存、epoch／CFEqual／fresh前台guard或原inputfocus路线修改；不是整个probe保证50ms。
- Source10同输入实际基线0→修改4→永久scope回滚0→重新应用4，退出0000，397原hash全恢复过；最终fmt／workspace／clippy=000，1078pass／11ignored／44suites。初Clippy101（纯测试manual_inspect）及原完整错误保留，仅同file测试map→inspect，不弱化断言。**Source10尚未部署，Native timeout效果／时延收益未验**；本Doc只消费已有Cargo结果，不重跑。
- 独立fresh Hostchat01a13bd4…真正typed hover options进入Native：错注册rejected1、dispatch／callbacks0；正确Entered8／Exited9各一次，目标采样时App inactive／Window非Key。仅P0错注册与最新typed合作owner子项闭合，Root自己的旧hover pre-options不假称刷新；generic第三方／modern hover／可见tooltip仍false。fresh fixture600秒后仍running／Close AX -25204拒绝的旧失败保留，不能算生命周期通过。
- 自有geometry靶场91488同虚拟屏由desktop[3036,504]移至[1824,24]；旧ref返回unknown_reference／Nativefalse，safe／App／Window计数0，durable失败终态只查不重放。随后AXClose实读Nativeclosed并detach。三次snapshot1694／1660／1661ms，Nativecapture90／61／68ms；默认文本4055B与诊断5390B，7controls坐标／actions原样。仅定位capture后capabilities→foreground AX对象局部timeout缺口，**未测因果根因或提速**。
- 同旧Source89代码release MCP候选实际build0／smoke0／44 fullschemas相等，6,191,424B；仅candidate未部署，不能按体积或release断言提速。生产仍是Source89稳定Agent25986／377c、4c4538及MCPa3ab42，同证书／CA／配对／TCC保持。
- 孤立freshfixture88436经两次Native birth核对后仅自有SIGTERM清理，kill0 ESRCH／loaded discover0；不是RWI AXClose或timer goal成功，sample138／helper101原错误保留。另waitable NoEvents70s真实child exit0／Nativeclosed／timer1；afterEvents18853 Enter8／Exit9各一次／publicDispatch2，180秒后waitable child实际exit0、Nativeclosed／timer1／providerClosedtrue／loadeddiscover0并detach；没有AXClose混入或input重放。仅该P2 recovery子项闭合，旧88436挂起根因仍unknown；初Doc13准备时pending记录按as-time保留。无Agent／用户应用操作。
- 真正第一未完：Source10 release Agent build/sign/deploy（稳定证书与现有配对，无人工或Host重启）→fresh loaded Native snapshot性能／foreground回归；随后有限Chrome／F14／generic／状态、logical commits／PR。旧已完成错注册／typed接力不再排为next，overall goal仍false。

[Source10实际结果](/Volumes/ChatGPT/Real World Interaction/work/source10-foreground-object-timeouts-2026-10-15/RESULT.json) · [fresh Host结果](/Volumes/ChatGPT/Real World Interaction/work/source89-fresh-host-typed-acceptance-2026-10-15/RESULT.json) · [geometry结果](/Volumes/ChatGPT/Real World Interaction/work/source89-geometry-latency-native-2026-10-15/RESULT.json) · [时延只读定位](/Volumes/ChatGPT/Real World Interaction/work/source89-mcp-latency-next-readonly-2026-10-15/RESULT.json) · [release候选](/Volumes/ChatGPT/Real World Interaction/work/source89-mcp-release-candidate-2026-10-15/RESULT.json) · [生命周期清理](/Volumes/ChatGPT/Real World Interaction/work/source89-fresh-fixture-lifecycle-anomaly-2026-10-15/RESULT.json)

---
以下旧全文完整字节保留，旧“当前／下一步／未部署／loaded未刷新”等为各自as-time；不抹去旧错误、阴性或扩大本节有限子项。

<!-- RWI_SOURCE89_UNATTENDED_NATIVE_DOC12_V1 -->
## 当前：Source8＋9 已稳定部署，自有合作 tracking 与小Live无人值守有限 Native 通过 · 2026-10-15

- 当前单一Root仍为Source397 `4a8611153be485ffc220bbb414fec0ed632d156982dae928b52424b68af477c6`。稳定证书24B／同DR部署Agent `4c4538d4d74b`、PID25986/377cbdc7-3578-4bd9-a248-600130d467da；MCP `a3ab42438dff` 安装三paired smoke000／44工具，只有hover两新增opt-in enum，其余43 schema及原四branch不变。CA、配对、TCC四项保持；没有Host／其他进程重启，旧loaded MCP image仍未证明刷新。
- 自有显式合作legacy NSView owner在整App inactive／Window非Key时，Enter8与Exit9各一次；独立App／Window／View callbacks各2，私有tag吻合／NULL userData，原图绿态可见。仅接受cooperative校准；raw foreign-tag lane永久关闭，**generic第三方／modern hover与可见tooltip未通过（tooltip_requests=0）**。前台两次PID40485采样不是持续人类/桌面原子保证。
- 小Live Native为220×219pt、预览原图440×438px，源1320×1104保留；heading AX name“RWI Live · 小浮层自动验收”、value“RWI”，provided caption AX value/description一致，上游48char限制未改，不宣称还原更长原标题。
- Native Hide一次→hidden／清图；API resume一次→running／新图；Native Close一次→stopped／清图，立即worker_done=false如实保留，随后独立回读true／frame停165。Close未关闭源且当时源输入0；最后自有source cleanup单次close。Source8按600秒正常关闭，Exit后截图因到期process_identity_unknown缺失；Exit9／insidefalse状态保留，不补拍或重放输入。
- 本轮无需人工，不操作游戏或已有文档。实际IAB文档可见性不是私有Host task-ID认证。旧Source8/9 source-only、全部失败、阴性和旧Live矩阵保留各自as-time，不重复Cargo/Native；源测0/2/0/2、full3 000／1074通过／11忽略的旧完成证据不重跑。
- 下一未完：新的allocated自有靶场先验cooperative wrong-registration零dispatch负例与fresh-loaded最新版typed hover opt-in；随后继续generic第三方/modern inactive hover及可见tooltip、Chrome inactive文字/F14、有限状态/分层性能、合理拆commit/PR/push/公开仓库URL；不重放已完成输入，不要求人工或Host重启。 全F01–F16、Chrome／F14及发布目标仍未完成。

[实际报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source89-unattended-native-2026-10-15/REPORT.md) · [机读结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source89-unattended-native-2026-10-15/RESULT.json) · [封存](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source89-unattended-native-2026-10-15/SEAL.json)

---
以下旧全文原字节保留，所有旧“当前／未部署／Native=false”均属于其原时序，不覆盖本节的新有限实证。

<!-- RWI_SOURCE4_FRESH_CONTEXT_FIXTURE_FULL3_MCP_ONLY_COMPAT_DOC6_V1 -->
## 当前：Source4 fresh Describe与fixture补齐已验证，MCP-only已部署；firsttargets兼容通过，未冒称新GUI效果 · 2026-10-14

- 当前完整Source393是672d7a69（3sites），不再硬断Root8a。产品只改Gateway::inspect_device及纯控制lane tests：Open/recovery或旧Describe输掉token后，对锁内当前token作一次fresh Describe；available、valid=true、same instance、targets array全部实读，不强赋true、不把旧状态拼OpenContext目录。正常有效同token仍1RPC，fullref operation/cancel绕锁、noReplay与输入策略不变。
- 产品2site/独立393copy四相 matching0/4/0/4、compile0000、coverage1010已闭合（9a71；其scope2/as-time355保持）。初次workspace真实101保留：12个gateway_transport fixture返回valid却缺targets而被拒，不能改称Native投递失败。仅第三test fixture无条件返既有catalog，未删旧assert或松产品guard；真实15tests四相101/0/101/0，对应3pass12fail→15pass→3pass12fail→15pass。
- 补齐后的当前672完整full3实际fmt/workspace/clippy=000；1050pass/11ignored/44suites。旧Source3/full1046、原workspace101与两份独立proof都保留各自时序；本Doc消费既有命令，不再Cargo/Native。
- Root同285 Source-only scope3已闭合后，MCP-only实际67c7→5726f5e6，安装dispatcher退出0；baseline/candidate/installed三paired只读smoke均0/44tools/fullschemasEqual，首次context_valid均true且targets1。旧smoke正常true未抹去，**不能据此造实际stale坏→好或新GUI因果证明**。
- Agent仍21c74d/PID23490/ed1，当前P12为本MCP-only安装后新实读；另外11项、key/CA/cert/TCC四权限与profile保持，无Agent／Host／其他MCP restart、无capture/GUI。Root43旧loaded image/catalog未声称刷新，新loaded GUI acceptance=false；startup transport通过不是F05 hover/Chrome inputgoal。
- F05v2原target整应用inactive/getter有限阳性、Doc5 AXPress收尾0/0、旧Tab cue/refs/dedup、Live160×220与旧阴性全部保留。下一是Doc6同四角色闭合后续推冷hover/tooltip、Chrome后台🙂input0、F14及其余有限计划／合理Git与PR，fullgoal=false，不要求睡眠用户参与。

[Source4产品四相](/Volumes/ChatGPT/Real World Interaction/work/gateway-fresh-context-describe-candidate-2026-10-14/transaction/SOURCE4_ROLLBACK_PROOF/RESULT.json) · [fixture独立四相](/Volumes/ChatGPT/Real World Interaction/work/gateway-fresh-context-describe-candidate-2026-10-14/SUPPLEMENTAL_TRANSPORT_FIXTURE/RESULT.json) · [当前完整full3](/Volumes/ChatGPT/Real World Interaction/work/gateway-fresh-context-describe-candidate-2026-10-14/FULL3_AFTER_SUPPLEMENT/RESULT.json) · [MCP-only实际部署](/Volumes/ChatGPT/Real World Interaction/work/gateway-fresh-context-describe-candidate-2026-10-14/deployment-mcp-only-v1/install-mcp-only-v1/RESULT.json)

---
以下完整旧全文原字节保留；prepared/旧8a/旧1046/旧loaded说明均为各自as-time记录，不覆盖原错或旧阳性阴性。

<!-- RWI_F05_V2_WHOLE_APP_INACTIVE_CROSSREAD_FINITE_ORACLE_DOC5_V1 -->
## 当前：F05原target整应用inactive交叉只读有限通过；ColdHover未证明，Source4仍准备态 · 2026-10-14

- 新唯一双PID靶场固定 target59434/cgwindow50765、peer62802/cgwindow50769，未交换角色；授权virtual UUID13E4E9B0-47F2-4043-9CDC-878D5441BD41实际id5。Running ownState括号前后target app_active/window_key/app_frontmost均false、peer三项true，frontmost_pid均62802；四份loaded RWI fore样本均同peer PID/birth/window。100ms采样不是持续物理来源或原子桌面保证。
- 原target getter实读 tracking2、owner_is_hover/options643、visibleRect[-24,-160,660,552]、allows_inactive_tooltips=false；sequence/dispatch/hover增量均0。仅WholeAppInactive/getter policy有限oracle positive，不证明cold hover/tooltip；physical pointer位置/来源unknown，未以feedbackpoint替代。
- 原setup因desktop lease错配被lease_required拒绝，native_dispatch_entered=false，durable reserved/error及原ID终态保留；新的corrected-setup-2 exactpeer lease仅一次public AXRaise/AXFrontmost，2attempt/1nativefocus、finally release，非uncertain输入重放。未发hover/move/drag/type/hotkey，不重跑旧三route阴性。
- 两专用窗口各fresh广告AXPress提前关闭，原process退出0/0、分离stderr实读各空，ownState closed/sequence1，PS空exit1、freshdiscover complete/matching0、detach；lifetime_close_requests0，**非timer expiry**。101原证据逐哈希重开，Root独立8checks全true；原firstpartial包与阴性不改。
- 本轮child真实45tools且hotkey新失效说明fresh=true；Root43映射未刷。前一Tab case child45文案false及stdio44是各自as-time记录，完整保留，不把新观察覆盖旧失败，也不声称Root刷新／新hotkey输入验收。
- Source393=8a33、Agent23490/ed1/21c74d、MCP67c7、当前P12=5291154d与四权限保持；没有新部署、Cargo或Source写入。Source4 fresh-context Describe仅2site prepared patch，尚未apply/test/deploy；Doc5两Docs与同四永久角色先闭合后，Root绑定其下一实际BEGIN。ColdHover、Chrome后台🙂input0、F14和完整计划仍false，不需要睡眠用户参与。

[Root独立8项核验](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f05-whole-app-inactive-oracle-crossread-2026-10-14/ROOT_RESULT.json) · [按时间原图报告](/Volumes/ChatGPT/Real World Interaction/work/f05-whole-app-inactive-crossread-v2-2026-10-14/F05CrossV2-20261014-92e8e54a-42f1-45cb-a0cd-8f5d4ee13015/REPORT.md)

---
以下完整旧全文原字节保留；F05 firstpartial、上一Tab文案false与历史未完成是当时状态，不覆写原错／阴性。

<!-- RWI_HOTKEY_SOURCE3_DEPLOYED_FINITE_NATIVE_CACHE_CATALOG_PENDING_V1 -->
## 当前：新版已部署、失效提示／引用／幂等有限实机通过；Host说明缓存单独待刷新 · 2026-10-14

- Source393保持8a33b6b0；实际Agent23490／ed1e3cb2、签名21c74d与MCP67c7已部署，稳定证书／CA／TCC保持。旧Agent58／MCP98与旧P124d27仅为as-time历史，当前P12是after-install5291154d。三paired只读stdio smoke均0／44tools，完整inputSchema相等、四项权限true；不冒充GUI验收或Host缓存刷新。
- 全新分配虚拟屏自有窗口只发一次Tab：原文本及structuredContent均真实包含grounding_invalidated、target_count=2、next=snapshot_then_resolve，posted_events2／paired_release=true。旧frame只读resolve拒绝unknown_frame，fresh frame定位成功；没有发送旧ref输入或重放原Tab。
- 明确同ID幂等验收实际wrapper completed／dispatched_again=false／automatic_replay=false，无新的top-level cue；nested保留原历史cue。没有顶层deduplicated:true，不能补造该字段。幂等后fresh frame仍可resolve、原durable终态与释放；输入ACK goal=false不升级。Receiver callbacks／sequence仍0，仅独立firstResponder Button→NSTextView与原图焦点环变化，不宣称keydown/up回调或人类来源。
- 原120000ms timer自行关闭、退出0、lease释放／detach／PS空exit1／freshdiscover匹配0；Native工具exec为merged输出，未分离stderr，不写“stderr为空”。新child loaded45但hotkey说明仍旧，catalog freshness=false；新安装stdio tools/list实际已有新句子。Root43、child45与安装catalog三个层次分别保留，不全量重启Host或其他MCP。
- Source3编译BASELINE0→MODIFIED4→ROLLBACK0→REAPPLY4／退出0000、字节coverage1010及full3／workspace1046通过／11忽略全部消费既有证据，不再Cargo；Core4已包含workspace，不重复加。Source2同App不同窗口AXPress有限阳性、Live160×220／原1600×1920／Hide／Play／Close及全部旧阴性保持。
- 下一未完回F05 whole-app-inactive passive oracle，不随机重跑旧三route；Host catalog刷新单独pending，不要求睡眠用户重启。Chrome后台🙂input0、F14与其余有限计划、合理Git／PR／push仍保留，wholeApp后台／全产品目标false。

[部署与原图实机报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/hotkey-grounding-source3-native-deployed-2026-10-14/REPORT.md) · [Root独立回读](/Volumes/ChatGPT/Real World Interaction/outputs/validation/hotkey-grounding-source3-native-deployed-2026-10-14/ROOT_RESULT.json)

---
以下完整旧全文原字节保留；Source-only未部署与旧运行时是先前时序，不抹去原错／阴性或重复已完成输入。

<!-- RWI_HOTKEY_GROUNDING_FEEDBACK_SOURCE3_NOT_DEPLOYED_V1 -->
## 当前：hotkey失效反馈与工具说明已实现；新运行时尚未部署验收 · 2026-10-14

- 同一Root只改Engine::hotkey／其纯测试／computer.hotkey catalog说明，Source393当前8a33b6b0。非dedup投递处理返回grounding_invalidated={scope:same_native_desktop,target_count:受影响aliases数,context:current_executor,next:snapshot_then_resolve}；returned／rejected／uncertain原receipt保真，早期校验或lease错误不冒充已处理投递。
- 共享lease、fresh expected_foreground、身份校验、bounded平衡键序列及noReplay不变，无auto-focus／background fallback。其他desktop cache保留；dedup不重发、不重复清掉后来fresh观察，不返回一个新的失效cue。工具说明明确同executor全局键盘后fresh snapshot/resolve再做element input；不是放宽安全或把ACK当goal。
- 同hotkey_grounding_metadata_输入真实BASELINE0→MODIFIED4→ROLLBACK0→REAPPLY4，编译0000／固定Source3字节coverage1010；独立393 copy还原全部原55c6527b再完整DIFF回应用8a33，Root／永久M ROL拒绝1/1无部分写入。Root已完成Full4全0，其中fmt／workspace／clippy000；workspace1046通过／11忽略／44suites，专项Core lib4已包含，不再加4。不重放旧Cargo／Native。
- 运行仍为Agent58b950／MCP98c0cc旧部署，证书／CA／TCC／protected12保持；不能宣称新cue或新说明已在Codex加载。Root43旧缓存、fresh子任务45不混同。Source2同App不同窗口活动边界与AXPress有限实机阳性、Live160×220／原图1600×1920／Hide／Play／Close全部保留，无需用户重做。
- 下一有限未完：构建／稳定签名／安全部署新版Agent与MCP，再在自有分配窗口验真实loaded cue及freshgrounding操作流；随后继续F05真hover、Chrome后台🙂input0、F14显式内容路线及其余有限计划、合理Git／PR／push。Native新反馈未验、fullgoal=false，不要求睡眠用户参与。

[Source3完整回滚与日志](/Volumes/ChatGPT/Real World Interaction/outputs/validation/hotkey-grounding-source3-proof-2026-10-14/REPORT.md)

---
以下完整旧全文原字节保留；已接受Native／Live及原错误／阴性不被新Source-only结果覆写。

<!-- RWI_SAMEPID_APPKIT_ACTIVITY_SEMANTIC_FINITE_ACCEPTANCE_V1 -->
## 当前：同PID AppKit活动边界与后台语义动作有限通过；下一项补齐hotkey反馈 · 2026-10-14

- 单一Root Source2新增默认关闭的Options.interactive_sibling_window，提供普通、可Key的自有sibling；close_own_cover四行使用真实isKeyWindow回读修正stale状态。当前Source393为55c6527b，同命令匹配BASELINE0→MODIFIED3→ROLLBACK0→REAPPLY3，编译退出0000／字节coverage1010；真实full5全0、其中fmt／workspace／clippy000，workspace1042通过／11忽略，interactive example3和旧F05 example8分别保留不合算。
- 新ordinary A50692／B50693实际同PID71674，位于UUID13E4E9B0-47F2-4043-9CDC-878D5441BD41当前id5虚拟屏，横向空隙24pt、无重叠。启动B实际Key=true/appActive=true，不冒充launch无activation。一次明确public AX setup focus将前台从外部PID40485切回B；此前变更原因Unknown，不归timer或隐藏fallback。
- 两early子case共4个UnknownFrame均pre-dispatch，原请求与错误保留。源码hotkey.rs123–131在全局键盘后清空整个same-native-desktop的snapshot/ref，不能解释为AX不能用或仅TTL；全局键盘后及每个新input前需要fresh snapshot/resolve。
- 仅第三正确序列实际synthetic得到user_active，combined0.601740875s／HID0.601861333s、human=false、input=false且不queue。随后fresh A中明确广告的Safe count按钮AXPress使独立计数0→1、State.safe_button_actions1／nsbutton_target_action1；AKey=false、BKey=true、前后B四元组完全相同。只接受同APP active内另一窗口后台语义动作，非wholeApp inactive、连续人类前台保证或Chrome全兼容。
- 3个B Tab／10个durable均终态、释放、noReplay，ACK goal字段未被升级。清理snapshot已expired process Unknown，未发Close；实际600000ms lifetime关闭1、exit0、PS空exit1／discover0／detach2。最终B hidden／Keyfalse为真实getter；primary Keytrue是before-main-close旧sample，不能宣称全部窗口Keyfalse。
- Agent58／MCP98、证书／CA／TCC／protected12未部署改变，Root43旧缓存与fresh子任务45保持区分；Live160×220／原图1600×1920／Hide／Play／Close已完成无需用户重做。下一有限未完是MCP hotkey返回与工具说明暴露grounding失效、指导fresh观察，提升成功率而非放宽安全；F05真hover、Chrome后台🙂input0、F14显式内容路线、其它有限计划和合理Git／PR／push仍保留，fullgoal=false，无需睡眠用户配合。

[本轮有限实机报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/samepid-appkit-activity-semantic-native-2026-10-14/REPORT.md) · [Source2回滚证明](/Volumes/ChatGPT/Real World Interaction/outputs/validation/samepid-appkit-interactive-sibling-source2-proof-2026-10-14/REPORT.md)

---
以下完整旧全文原字节保留；旧Chrome遮挡阴性、Unknown及已经通过的范围均不被本轮有限阳性覆盖。

<!-- RWI_SAMEPID_NATIVE_BOUNDARY_OBSERVED_NOT_ISOLATION_V1 -->
## 当前：同PID窗口边界已实测；遮挡拒绝与窗口激活副作用不冒充后台隔离 · 2026-10-14

- 新自有Chrome A/B实际同PID20052、同出生身份；A50519／B50527分别固定绑定，实际重叠于虚拟屏。synthetic仅在dispatch前返回visibility_unknown；更正lease后的B Tab发生在它之后，因此尚未验到user_active活动sibling策略。
- A原页counter只广告AXShowMenu／AXScrollToVisible，未发AXPress，也无fallback。另行明确授权的Native New Tab AXPress使A tab1→2，但采样前台B→A；工具栏效果阳性不等于原页counter或无抢焦点隔离通过。A/B counter与documentMouseCounts仍0；生命周期关闭后的B原生tab数Unknown。
- 初key lease_required／release unknown_lease、到期后process_identity_unknown与Root错误响应filter的TypeError均保留；四个原始durable requests均终态／释放／noReplay。真实supervisor0、Chrome0、Oracle−15、profile清理、两attach均detach；不重放f377或旧请求。
- Source393 manifest3d4与已完成full3 000／1042通过／11忽略保持，example8另列；无Rust／Agent／MCP／证书／CA／TCC变更或新Cargo。Root43旧缓存与fresh子任务45区分；Live160×220、原图1600×1920、Hide／Play／Close已自主完成，无需用户重做。
- 下一有限未完项：选择明确有AXPress、目标动作不主动raise的同PID专用AppKit A/B，验活动边界与语义隔离；Chrome工具栏激活副作用另作诊断。F05真后台tracking／tooltip、Chrome后台🙂input0、F14显式内容路线、其余有限计划及合理Git／PR／push保留，整体验收false；无需睡眠用户参与，不新增私有trace门槛。

[本轮实际报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/samepid-chrome-native-route-boundary-2026-10-14/REPORT.md) · [21项证据审计](/Volumes/ChatGPT/Real World Interaction/outputs/validation/samepid-chrome-native-route-boundary-2026-10-14/RESULT.json)

---
以下完整旧全文原字节保留；旧first-unfinished与已完成结果各归当时时序，不被本轮阴性覆写。

<!-- RWI_F05_PASSIVE_GETTERS_REAL_SOURCE_AND_NATIVE_FOREGROUND_SCOPE_V1 -->
## 当前：悬停状态读回已实现；真实后台效果仍待修复 · 2026-10-14

- 单一Root两fixture文件新增四个nullable getter：inactive tooltip政策、hover visibleRect、window归属、有界tracking描述。总count保真、最多8条；未知class/weak owner不解引用，不改变setter、投递、focus或tracking注册。Source393当前3d4a941d，其他391源文件未变。
- 同命令/输入专项BASELINE→MODIFIED→ROLLBACK→REAPPLY：0→8→0→8项匹配测试，编译退出均0、coverage为1→0→1→0；独立rollback-copy恢复原hash，再完整patch重构。真实fmt/test/clippy0/0/0，workspace1042通过/11忽略，example8另列，不相加成1050。
- 自有虚拟屏getter实机：两tracking area，显式0x283在index1，owner与window正确；inactive tooltip政策false。实际appActive/key/frontmost均true，因此仅接受前台自有窗口getter读回，不称后台hover通过。RWI输入/捕获/截图0；初caller预建state目录的FileExists17/exit1完整保留，新独立路径纠正后exit0/窗口关闭/精确PID消失。前后前台tuple相同不等于连续保持。
- 独立Chrome155实际Version/Categories两方法成功，但categories=[]、trace未执行；不推不支持/IME根因。新加载子任务45工具的descriptor为15716 UTF8字节/原34186字节，6项明确omission、原metadata可读；Root43旧缓存不冒充刷新，也不把字节当token/CPU/模型信任。
- Agent58b/MCP98c/证书/CA/TCC未变；只有测试fixture源改变，无需重启或部署Agent。已验Live160×220/隐藏恢复关闭、前后台切换与DnD等保留，不重放。
- 下一未验项：专用Chrome A/B同PID活动sibling对synthetic pointer的拒绝与明确AXPress隔离。旧borderless cover不能Key，不当活动sibling。Chrome后台🙂input0、真实冷tracking/tooltip、F14显式浏览器内容路线及最终合理commit/PR/push仍未完成；不要求睡眠用户配合，不新增私有4变量trace门槛。

[本轮实证](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f05-passive-getters-source-native-2026-10-14/REPORT.md) · [Chrome能力](/Volumes/ChatGPT/Real World Interaction/outputs/validation/chrome-tracing-capability-native-gui-2026-10-14/REPORT.md)

---
以下旧全文原字节保留，旧first-unfinished/Source8e为历史时序，不覆盖上述当前结果。

<!-- RWI_OWNED_UNSHOWN_MEMORY_CALLBACK_SCOPE_CLOSED_V1 -->
## 当前：自有未展示 AppKit 内存解释两样完整；Chrome后台仍未修复 · 2026-10-14

- 固定λ／🙂各Down/Up一次，CG count1／2及UTF16构造均正确；每样8callback rows，legacy→modern嵌套是同一份插入，finalstring分别1／2 units。Root实际semantic coverage0／goals[true,true]，不是仅凭进程exit0。keyDown NS字符等于输入，keyUp两样chars／ignoring仍[97]、equality=false，如实保留，不说CG malformed。
- NSApp active／NSWindow key／visible／firstResponder均false；own context存在/client匹配，但currentContext仍Unknown_nil；0显式post／activate／show／raise／makeKey／contextActivate。15s、64行预算保持，最终AppKit对象释放Unknown；current-context稳定token、legacyMarked覆盖与其他CG失败早退prefix限制保留。
- 原7compile errors→NSRange／Allocated四行后12ABI泛型错误均完整保留，官方fn(_,…)cast后compile0；rtk绝对空格path wrapper1不是Native失败，改relative binary命令后Runtime0。原keyUp早退丢Down prefix/🙂属trace coverage，非Chrome根因。Root真portableROL separatecopy恢复1232/Cargo264→build0/runtime0但semantic1、回应用DIFF0→build0/runtime0/semantic0；同输入semantic1010，Runtime0000不替代目标。
- 有限deliverable包收录全部实际日志及冻结源证据，不复制binary、不截图（从未show）；保留MCP98c/Agent58、Source3938e full3 1042、Native Plain5dd、Chrome🙂 FG阳性/BG input0的5eac、Live160×220与capture1600×1920各独立scope/history。内存publicNSTextView正例不冒充Chrome后台修复、IME根因或完整无前台焦点能力。
- 现有window-local：Main为AXMain、Key走AXFocused；零已选write或一次AX setter、独立AX/CF与OS读回。available是route/prerequisites，不保证每kind setter/输入目标；不是NSWindow.isKeyWindow、rendererFocus、Main当Keyfallback，也不raise/activate/keyboard primer。
- **第一未完：actual installed Chrome callback/widget-focus discriminator＋F05 passivegetter。** 五份版本固定源码未含精确commit/widget/focus gate所需四变量trace；可见window/pageFocus/forwardKeyboard/geometry事件仅间接相关，不说全Chromium不存在，其他source/installed flags可用性Unknown。未执行新Trace／F05，不造Trace已可用，不要求睡眠用户或Host重启。

[完整内存报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/owned-appkit-interpret-memory-2026-10-14/REPORT.md) · [结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/owned-appkit-interpret-memory-2026-10-14/RESULT.json) · [封存](/Volumes/ChatGPT/Real World Interaction/outputs/validation/owned-appkit-interpret-memory-2026-10-14/COMPLETION_SEAL.json) · [Root实际回滚/回应用](/Volumes/ChatGPT/Real World Interaction/work/owned-appkit-interpret-memory-runtime-2026-10-14/ROOT_RUNTIME_ROLLBACK_REAPPLY_RESULT.json) · [独立15项/版本固定Scope审计](/Volumes/ChatGPT/Real World Interaction/work/owned-appkit-runtime3-independent-readonly-audit-2026-10-14/RESULT.json)

---
以下完整旧全文原字节保留；旧memory未执行／旧Source／旧部署描述各归当时时序，不抹去原阴性。

<!-- RWI_FINAL_MCP98C_NATIVE_PLAIN_DISPLAY_PROJECTION_CLOSED_V1 -->
## 当前：MCP98c 已安全部署；fresh子agent只读 Plain 投影实机闭合 · 2026-10-14

- MCP-only真实原子替换30706→98c0cc；旧安装／候选／新安装三个同paired client、capabilities={} fresh stdio smoke均exit0，各44唯一工具，完整 raw inputSchema 字典相等。初caller强断言45导致安装前807ffb/1，MCP child自然0／stderr空；原错误保留，v2移除固定计数后闭合，不伪造UI presence或权限。
- Agent94008／d32a146c／签名58b950仍是build Source4ece；其他11保护文件、CA／稳定cert／keys／配对／TCC未变，无Host或其他adapter重启。当前Root Source393 manifest8e413…、保留full3 000／1042passed／11ignored／44suites与MCP安装分别有实际记录；393是文件数不是revision。父Host43旧进程不称已刷新。
- 唯一fresh子agent实际45个loaded RWI工具，新专用Chrome Source只读观察：public snapshot与同frame controls直接显示同一AXTextField及display_candidate={kind:classified_plain_text,input_authority:false}；21 checks／42封存hash。strict adapter、selected binding与原生Plain sidecar完整匹配；同一原observation十chunks保存37073bytes原元数据，没有为导出重新capture。
- Native本例actions为AXShowMenu／AXScrollToVisible，**不证明空actions分支已实机覆盖**；该特定分支仍由Source6 production fixed-input 1010证明。coverage Partial／capture与controls非原子／snapshot mutation_ready未使用的界限保留。0输入／focus／Main／Live／claim／CDP／临时getter；Chrome实际0、Oracle−15、supervisor0，detach与profile删除闭合。
- 旧Live160×220透明body／header48及Hide→APIresume→pause→NativePausedPlay→Close完成、原图1600×1920保持；旧portrait到期未按钮另列。独立🙂 v2 FG insertText/value🙂阳性、BG keydown1但input0／值空阴性及原Partial/Unknown保留；其Native Source747与Agent build4ece是当时绑定，不能被新8e／新投影结果覆盖。IME根因／全部Unicode／全F01–F16仍false。
- **第一未完：BG supplementary receiving callback诊断＋F05 passivegetter。** pinned spec0d635…只是prepared/not executed：自有未展示AppKit内存fixture λ／🙂，0post／0activation，nil context=Unknown，不证明Chrome或IME根因。无需睡眠中的用户配合，不重复已完成部署／Native／full3。

[实际MCP部署](/Volumes/ChatGPT/Real World Interaction/work/mcp-plain-display-candidate-deploy-v2/install-mcp-plain-display-v2/RESULT.json) · [完整schemas独立审计](/Volumes/ChatGPT/Real World Interaction/work/mcp-plain-display-candidate-deploy-v2/diagnostic-review-raw-schema-audit.json) · [新Native报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/mcp-plain-display-installed-native-2026-10-14/REPORT.md) · [Native结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/mcp-plain-display-installed-native-2026-10-14/RESULT.json) · [下一只准备spec](/Volumes/ChatGPT/Real World Interaction/work/caller-v2-pinned155-ime-candidate-review-2026-10-14/NEXT_OBSERVATION_SPEC.json)

---
以下完整旧全文原字节保留；旧pending／旧Host／旧Source均为其当时时序，不覆写历史。

<!-- RWI_EMOJI_FG_BG_V2_ACTUAL_PAIR_CLOSED_UNKNOWN_DIAGNOSTICS_V1 -->
## 当前：新🙂 FG/BG接收对照已实测闭合；Unknown两样本诊断原生触发 · 2026-10-14

- 两个全新独立private profile/run，生产Rust Agent94008／58b950（build Source4ece）与Chrome155.0.8059.40保持；Native as-time Root Source393 manifest747c97…／roleframe d702…是已封存时点，不冒充当前正在修改的Source。fixture observer f7bc17…不是Agent重建／部署。
- stage1从fresh snapshot同observation_ref的原scene分页取唯一plain field ID；stage2末次planned focus→独立3AX／新Oracle literalempty→fresh frame与完整OS tuple→单次🙂。每例type1，共2type、8durable终态／释放／noReplay、4detach、13原生PNG、192封存hash证据；全部6自有父PID及2profiles已清理，未操控用户窗口／未重放旧type0。
- FG真实trusted keydown🙂（229／charCode0／isComposingfalse）→beforeinput insertText🙂→input value🙂／selection2，各1；Source完整前台四tupletype前后相等。即时ACK后截图仍视觉空，只有后来独立DOM证明插入，不能把该图写成emoji已呈现。
- BG在Actor完整前台四tupletype前后及DOM后相等条件下，实际keydown🙂1／229／0／false，但beforeinput／input0、值空／selection0；DOM后一次fresh图也为空。keypress与compositionstart／update／end两例均0、B0。这是本次前后台接收差异，不证明IME根因、构造损坏或所有Unicode已修复。
- FG原focus Partial保持；BG原Unknown真实新增诊断：first [false,false,true]→second [true,true,true]，前两轴合并null；non_atomic_samples/input_authorityfalse。later独立getter三轴true只是新观察，不改写原Unknown、不给输入授权。AXFrontmost、windowAXFocused、pageDocumentFocus、字段focus与OS前台分列，receipt不是插入goal。
- 原oldType0 caller未完成／old mixed5个supplementary缺失／ASCII17阳性及Live160×220透明画面与Hide／APIresume／PausedPlay／Close完成各自历史全部保留；旧Live首portrait到期未按钮的阴性也不被新正例抹掉。
- **第一未完：plain-control display projection最小MCP修复＋BG supplementary接收诊断。** C的Source／tests工作正在进行，此文档不称其全三门已过或已部署；整F01–F16仍false，不加人类／重复Native门槛。

[当前真实Native报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/post393-emoji-fg-bg-v2-native-2026-10-14/REPORT.md) · [结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/post393-emoji-fg-bg-v2-native-2026-10-14/RESULT.json) · [封存](/Volumes/ChatGPT/Real World Interaction/outputs/validation/post393-emoji-fg-bg-v2-native-2026-10-14/COMPLETION_SEAL.json)

---
以下完整旧全文原字节保留；旧“type0／caller first-unfinished”是前一时序，不能与本次各type1混算。

<!-- RWI_OBSERVER_SOURCE_ACCEPTED_FG_BG_TYPE_ZERO_CALLER_NEXT_V1 -->
## 当前：接收链观察已实现；两新接收对照尚未输入，先修caller流程 · 2026-10-14

- 只改browser fixture三文件：PAGE新增nullable keyCode／charCode／isComposing及keypress／beforeinput／compositionstart／update／end被动监听，Rust EVENT_TYPES17→22。HTTP／nonce／origin／deadline／控制拒绝机制原字节不变。当前Root Source393 manifest747c97fe，1037 workspace passed／11 ignored／44 suites，fmt/test/clippy0/0/0；另3个focused example测试实际通过，不合算成workspace1040。固定同PAGE输入BASELINE1→MODIFIED0→ROLLBACK1→REAPPLY0，永久285回滚72文件+213ABSENT／完整DIFF再构均0。
- 新隔离Rust fixture f7bc17be已实际编译，Agent仍94008／58b950、原部署Source4ece，不把新test-layer manifest算Agent重建；MCP307／CA／TCC与其它设置不变。
- 两个全新FG/BG🙂场景均已关闭：FG window focus一度返回Source，但后续独立OS读取已漂移至外部应用，严格guard未发送type；BG caller在首投影缺字段时过早停止，随后只读AX与freshsnapshot实已有field1，仍未发focus/type。两例type均0，不是🙂失败、更不证明IME根因。6个setup请求终态／释放／noReplay，13原生截图与144hash证据已封存，own PID／profile／attachments清理。
- **第一未完是caller流程修正：** 有限只读字段搜索／必要freshAX覆盖后形成确切frame；把末次focus、fresh OS／语义guard与单次type放进短的related执行，减少模型往返空隙，仍each intent唯一且不重试失败输入。不能用SDK旧activate代替Mac focus_window、不能用writability假三语义轴、不能带native lease误走四字段便利接口。旧Partial／Unknown原回执不被后读升级；新观察可独立记录，不能复活旧run。
- 新160×220透明Live、原生Hide／恢复／PausedPlay／Close阳性与之前ASCII17阳性／mixed5个supplementary未插入阴性分别保留，非本轮type0结果。小Live补充已完成，不反复做新GUI门槛，不让睡眠用户配合。后续F05／其它有限项、合理commit／PR继续，整体未完成。

[当前Native报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/post393-emoji-fg-bg-native-2026-10-14/REPORT.md) · [可运行fixture与测试](/Volumes/ChatGPT/Real World Interaction/outputs/validation/browser-receiving-observer-source-and-tests-2026-10-14/README.md) · [小Live完成报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/live-compact-ui-review-2026-10-14/REPORT.md)

---
以下所有旧全文原字节保留；本轮只更新当前alias，不重放已完成Native、Source事务或Cargo。

<!-- RWI_LIVE220_NATIVE_EVIDENCE_SCOPE_CLEAR_V1 -->
## 当前计数作用域澄清：本次小 Live 为3请求、1截图 · 2026-10-14

- 当前独立160×220按钮case：HUD Hide／PausedPlay／Close各1次，3请求终态／释放／noReplay，原生截图1张，源窗口输入0；隐藏恢复是正式API，不另计为Native键鼠输入。正常后续新帧已观察，Play即时图仍false。
- 先前ASCII17／mixed及旧220×293 Live封包的11请求／22截图移入明确的prior计数对象，不混算成本次3／1；首个新160×220透明画面case为3截图／0按钮、到期阴性仍单独保留。原报告、raw与全部历史不变。
- Source4ece、Agent94008、1037离线回归及几何BASELINE220×292.8→MODIFIED160×220→ROLLBACK220×292.8均继承已观测证据；此次只澄清文档，不重跑Native、Source编译或旧输入。下一未完仍为被动接收事件观察与独立FG/BG supplementary辨识。

---
以下上一轮原文与所有更早历史原字节保留。

<!-- RWI_LIVE_DUAL_AXIS220_TRANSPARENT_NATIVE_BUTTONS_CLOSED_V1 -->
## 当前：小 Live 已部署、透明画面与原生按钮已自主验收 · 2026-10-14

- 同一 Root 的 `MAX_PREVIEW_HEIGHT_PT=220` 将竖屏预览从约220×293pt改为160×220pt；`Panel::new` 使用透明根视图，仅48pt标题栏保留磨砂。纯Rust同10个固定输入 BASELINE220×292.8→MODIFIED160×220→ROLLBACK220×292.8→REAPPLY160×220，各阶段编译/运行0/0；源采集max_edge未降低。
- 当前Agent94008/d32a146c、签名58b950a7…已真实部署；稳定24B346证书/DR、CA、四权限与MCP30706f68…保持。完整fmt/test/clippy0/0/0、1037 passed/11 ignored/44 suites，不要求睡眠用户参与、重启Codex或重新授权。
- 两个独立新case分开保留：首case实测Native160×220、原RGBA320×440、body外侧10752像素全alpha0，源1600×1920保持；它在120s硬期限过期前未发按钮，按钮数0，不冒充阳性。第二case300s新session先按钮，81.604s预算内NativeHide1→清图/隐藏，正式APIresume1→正常图可见，APIpause1→清图，NativePausedPlay1→running（即时图false，随后新帧137真实可见），NativeClose1→stopped/worker_done/无采集/清图/HUD消失。源窗口不关；3请求终态/释放/noReplay，own PID/profile清理完。
- 44pt hit与28pt绘制/48ptheader保留，SF eye.slash / play.fill / xmark与明确AX名称对应。隐藏整个HUD后只能从本任务正式Live入口/API恢复，不能把Paused的play说成隐藏窗按钮。参照Apple HIG与官方Computer Use/PiP公开资料；公开资料无私有精确尺寸/按钮资产，未声称1:1复制。小浮层是概览，读细字使用原尺寸snapshot。
- 之前ASCII17一次发送/17可信input完整阳性，以及mixed12keydown/7input、5个supplementary未插入的阴性均原封保留。新Live验收不改写后台Unicode、冷View tracking等未完结果。下一步先补被动receiving事件观察，再新独立FG/BG辨识；不拆surrogate、不激活primer、不隐藏fallback、不补发失败输入。整体仍未完成，不把本次Live修复当全部计划结束。

[新小窗原生按钮报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/live-dual-axis220-independent-buttons-2026-10-14/REPORT.md) · [透明画面与到期记录](/Volumes/ChatGPT/Real World Interaction/outputs/validation/live-dual-axis220-native-portrait-2026-10-14/REPORT.md) · [一手UI资料](/Volumes/ChatGPT/Real World Interaction/outputs/validation/live-compact-ui-review-2026-10-14/REPORT.md)

---
以下旧全文原字节保留；旧Agent48382、旧220×293及旧第一未完均为历史时序，当前以上文为准。

<!-- RWI_SCALAR_NATIVE_ASCII_POSITIVE_SUPPLEMENTARY_NEGATIVE_LIVE_BUTTONS_CLOSED_V1 -->
## 当前：后台 ASCII 文本已修复；Live 原生按钮通过，supplementary 字符仍待修复 · 2026-10-14

- 同一 Root 的 NativeMac::dispatch_input 文本分支使用 keyboard::utf16_scalar_chunks，每个平衡按下/松开携带一个 Unicode scalar（1或2 UTF-16单元，不切 surrogate；不是 grapheme原子）。真实完整 fmt/test/clippy 为0/0/0，1035 passed、11 ignored、44 suites；初clippy101是testmodule位置，修正与原退出保留。
- 新Agent48382/b9730d1a已实际部署，签名b236693e…；原24B346证书/DR、CA、四权限保持，MCP30706f68…未替换，无Codex重启/新授权/密钥导出。
- 两个全新自有profile各仅type一次：ASCII17产生17可信input、完整原值；mixed12keydown但仅7input，中/文/e/组合音标/3个ZWJ插入，5个supplementary emoji未插入。B窗均空/零输入。原focus均Partial，不用后来三轴true改写；ASCII Actor setup因跨调用lease过期未dispatch且未重试，mixed Actor setup成功。条件不同，不称严格因果/allUnicode通过。
- 正式Live URL被Root purpose打开返回queued，再purpose导航本任务；后续真实renderer/原生AX/截图才证明可见，不以ACK伪造presence/Host任务ID。原生Hide1→正式APIresume→APIpause→原生PausedPlay1→原生Close1；最终stopped/worker_done/清图/HUD消失。PausedPlay仅即时running+capture_pending，未声称图像即时恢复。本次竖源220×293pt，宽上限220但高度随比例，不把旧219当固定高度；继续补高度上限，采集1600×1920不缩。
- 11请求终态/noReplay、22原生PNG与93rawcall封存，own PID/profile无残留。Root有限闭包4be382/0复核393源079bbb、同四角色285、安装P12、截图与清理，无旧Native/Cargo/回滚重放。
- 四角色Scope追加原本未管理的keyboard原文件（HEAD=立即原字节aa05），旧284基线逐值保持。同固定纯Rust输入BASELINE→MODIFIED→ROLLBACK：17块1→17→1、40块2→40→2，reapply为17/40，编译/测试各0；默认回滚72文件/213缺席、完整DIFF重构285已实际验证。SVG无EOF证据生成器失败及首未完纠正保留。这是构造/文件回滚，不替代Native。
- **第一未完：** supplementary接收/IME的安装版本一手诊断与有限修复；并行补portrait Live高度、F05被动tracking/tooltip政策读回。冷View tracking未过；inactive tooltip默认关闭须单列；已测SLEvent/AppKit/delta不盲重测。不新增睡眠用户配合门槛。之后其余有限范围、分层耗时、合理commit/PR继续，整体未完成。

[实机报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/post393-unicode-scalar-native-live220-2026-10-14/REPORT.md) · [Live一手资料](/Volumes/ChatGPT/Real World Interaction/outputs/validation/live-compact-ui-review-2026-10-14/REPORT.md) · [F05有限复核](/Volumes/ChatGPT/Real World Interaction/work/f05-cold-tracking-finite-primary-review-2026-10-14/REPORT.md)

---
以下旧全文原字节保留；旧“第一未完scalar1/17”“Agent77651”等属于过去时序，当前以上文为准。

## 当前：新版 Agent 已部署；健康双窗与已知 Partial 读回验证，后台文本仍阴性 · 2026-10-14

<!-- RWI_POST393_DEPLOYED_NATIVE_PARTIAL_WIRE_TEXT_NEGATIVE_CLOSED_V1 -->
- 真实5项 build/sign 与 Agent-only deploy 均0；新Agent PID77651/instance6d37c5c3，签名hash aa5036e8…，原24B346证书/DR、CA、四权限仍保持。MCP30706f68…未替换，Codex/其他MCP未重启，无密钥导出或授权请求。Root实际targets复核新身份；fresh child真实45工具，Root缓存43表不冒称刷新。
- 新自有隔离Chrome A/B在virtual UUID13E4…：HTTP各一次200后，再typed截图title/Plain控件及独立DOM各page_loaded1/heartbeat证明健康；本次B无错误文档。**不由此倒推旧B错误页因果。** Explicit MainA一次setter ACK0，独立Main/AppMainWindowCF true；Window AXFocused仍false，不把Main当Key。
- 元素focus唯一setter ACK0、同请求即时 **Partial**（元素false/UIElementCFfalse/窗口CFtrue）；新Agent正确省略Unknown-only diagnostics。**Unknown分支本次未触发，不称其Native通过。** 后来独立AX三轴true、页面activeElement=text但documentFocused=false，不能改写原Partial或把305ms getter执行时间当等待修复。
- 唯一fresh guarded40-unit sentinel：实际仅2个keydown（“-”“一”），beforeinput/input0、A值空；B健康/值空/无输入。因此后台文字插入仍失败，不拆字补发、不二次点击/激活/focus、不推断chunk宽度或Chrome因果。OS前台Actor→原PID15516变化已在type前snapshot观察；type前后相同tuple不当连续保持/人工来源证明。
- 原4请求终态/资源释放/noReplay、detach3；Chrome0/Oracle−15/Actor−15、两supervisors0，own PID/profile残留空。9张按时序真实own-window PNG及raw ledger封存；Root finite verifier实际5f45e6/0复核原包、393source/current284角色/安装hash/精确ownPS absent，没有任何旧输入或完成门禁重播。verifier首86dd45/1是cleanup映射形状判断误，修正为逐PIDfalse；Actor首hashguard literal被Host budget过滤，数字退出未知，事后frozen provenance明确标记，不补造原结果。
- Source完整三门1031pass/11ignored/0fail保持，不因Doc/Native回写重跑Cargo。Live220×219pt及已验API/tasknavigation范围保持；原生Hide/Close按钮仍待一次有限自主验收，未知Host任务ID不伪造、不要求睡眠用户参与。
- **第一未完：** 新独立single scalar1与17UTF16候选事务（两个新privateprofiles/unique请求）→各最多一次fresh semantically-focused guard下typing，分列Native/window/page/OS前台；无旧40-unit重放或暗primer。随后有限active-sibling refusal/标准冷hover/Live按钮/分层耗时与fullscope剩余、逻辑Git/PR继续；复用已验R46/51/R21/R65/67/R86/87/R89/R91，不新增无限交叉门槛。

[本轮实机报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/post393-focus-diagnostics-native-2026-10-14/REPORT.md) · [实机结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/post393-focus-diagnostics-native-2026-10-14/RESULT.json) · [Root有限验证](/Volumes/ChatGPT/Real World Interaction/work/focus-diagnostics-agent-only-prepare/ACTUAL_FINITE_COMPLETED_NATIVE_VERIFICATION.json) · [完整有限范围与提交分组](/Volumes/ChatGPT/Real World Interaction/work/full-goal-integration-post393/REPORT.md)

---

以下旧全文原字节保留；旧“Agent pending/新诊断尚未部署”属于前一时序。当前部署、已验范围与首未完以上文为准。

## 当前：焦点 Unknown 诊断与测试页面空连接修复；完整回归通过 · 2026-10-14

<!-- RWI_POST393_DIAGNOSTICS_V1_FULL3_ACCEPTED_AGENT_ONLY_PENDING -->
- 同一 Root 八 Rust 文件增量完成：只在既有焦点 Unknown 中保留原两组三轴和类型化失败原因；Ready/Partial JSON 不变。没有增加 AX 查询、等待、点击、setter、激活或输入授权。真实 pipeline 的终态、释放和禁止重放仍保持。
- 自有 HTTP 测试页面：同五输入 BASELINE 为 200/400/400/200/400，MODIFIED 为 200/空响应 EOF/空响应 EOF/200/400，隔离 ROLLBACK 复原为 200/400/400/200/400；三服务器自然退出0且清理。只有 header_bytes=0 首次读取失败走 NoRequest，部分请求/完整 malformed 及预算不放宽。**这不是旧 B 错误页的因果证明。**
- Root 实际全三门 fmt/test/clippy 为0/0/0，workspace 1031 passed、0 failed、11 ignored（44 suites）。第一次全 fmt 发现两 HTTP 文件 Rust2024格式差异，实际修正后通过；旧 exit1保留。对旧已验证 MODIFIED bytes 实际 stdin rustfmt2024，输出与当前 Root 两文件逐字节相同；当前 fixture16 tests额外通过。
- 实际源清单仍393项（文件数，不冒称新版本编号）；标签 post393-diagnostics-v1。**生产安装仍旧 Source393 Agent，新增诊断尚未部署/Native验收**；旧 Main有限阳性、后台 click/type阴性包不覆盖、不重放。全部 F01–F16有限已验范围继续保留。
- Live自主实测为220×219pt；SF隐藏/恢复/关闭控件与44pt点击区域保留，不缩图像采集清晰度。按钮样式参考 [Apple Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons)；本轮未把旧截图或API隐藏/恢复称新原生按钮点击验收，不声称私有 Computer Use UI 1:1尺寸。
- **第一未完：** 同284永久角色组合与当前默认安全回滚验证 → 同本地24B346证书 Agent-only build/sign/deploy → fresh typed Host 的新诊断与健康自有浏览器接收实验。MCP生产前缀兼容，不额外替换MCP、不重启Codex、不改CA/TCC、不导出密钥、不要求睡眠用户参与。之后继续有限 hover/modal/DnD/状态/输出与分层效率验收、合理提交/PR。

[焦点源实现报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source393-focus-readback-diagnostics-implementation-2026-10-14/REPORT.md) · [HTTP修复报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/fixture-http-no-request-fix-2026-10-14/REPORT.md) · [真实完整三门](/Volumes/ChatGPT/Real World Interaction/work/post393-diagnostics-full-gates-after-format/RESULT.json)

---

以下旧全文原字节保留；其旧“第一未完显式click”已执行并封存，旧 Source393 安装身份是其实际时序；当前待办以上文为准。

## 当前：Source393 已部署；窗口 Main 实机通过，后台文本仍未消费 · 2026-10-14

<!-- RWI_SOURCE393_DEPLOYED_MAIN_SLICE_TEXT_NEGATIVE_CLOSED_V1 -->

- 已实际完成同284四角色、安全回滚guard、七个build/sign命令与仅RWI Agent+MCP部署：Agent PID9385/instance `06d08c18-bb71-4213-b076-e922dd6de9e5`，签名SHA `58366ccf…`、MCP `30706f68…`。稳定本地24B346证书/原CA/client/TCC及其余9个MCP配置保持，不重启Codex，不导出私钥、不要求人工授权。fresh子代理实际加载45个RWI工具；Root旧工具表不借磁盘安装假称已刷新。
- 专用新Chrome双窗、虚拟屏与独立owned actor：MainB已选中零setter/no-write；KeyA属性不可写，在dispatch前明确拒绝，不以Main兜底；MainA唯一AXMain setter ACK0后，独立窗口Main/应用MainWindowCF均A真，OS全局前台actor保持。**只接受Main局部目标，不等于Key、firstResponder或typing授权。**
- 唯一元素focus setter ACK0：原工具即时element/UIElementCF为status0/value=null、AppFocusedWindowCF=true，state=unknown/goal=false；后来独立两轮每轮双样本字段AXFocused/UIElementCF/WindowCF均true。原first/second轴值未暴露、没有每轴walltime，不把100ms样本间隔推断成等待修复或把即时Unknown改写为Ready。窗口AXFocused仍false/Main=true，与documentFocused分列。
- 只发一次新17-unit Unicode sentinel：DOM activeElement=text，但value空/input0/documentFocused=false；仅新增可信keydown key=b/code=KeyA，B无新输入。返回/ACK不是业务成功；不重试、不逐字符补发、不点击预热或隐式第二setter。CG→NSEvent纯内存down保留全字符串，仅排除该内存构造截断；Chromium/Apple一手接收链研究列出key/page/context与raw/Char/commit分离假设，已匹配安装155.0.8059.40的官方tag cfaadc5a：该版HasFocus只读firstResponder，不套用main的非key AND门槛；传播文本激活仍有分支，不宣称真实receiver因果或已修复。
- fresh真实targets text为15681 UTF-8 bytes，完整原metadata33948bytes；与固定source formatter样本22294→15492分开，不当token/CPU/Native耗时或模型信任度。原详情完整保留。
- 原请求durable终态/资源释放/禁止重放；A/B/actor已detach，Chrome0、Oracle/actor -15，两supervisors0，精确own PID/profile残留空。finite只读已完成包验证exit0并重开源393/同284四角色/安装双hash/post12；没有新GUI、Native、Cargo或旧Source4/default回滚重跑。旧Source387 Partial与Live220早期Pending、后续220自主任务导航/隐藏恢复/stop阳性按时序保留；原生按钮点击与独立Host任务ID API仍未认证。
- **第一未完：** 原子创建新独立显式点击工作流candidate，随后在新的自有窗口/新request明确测试plain字段click→fresh独立window/page/field焦点→新sentinel；不是给focus_element隐式primer或fallback，不复用旧run。可能仍阴性，原393文本失败不覆盖。完整F01–F16、冷hover/tracking、状态/foreign层叠/payload-DnD/取消恢复/内容路由及最终reviewable Git/PR继续，不要求睡眠用户配合。

[本轮Native报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source393-window-local-native-2026-10-14/REPORT.md) · [实际Native结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source393-window-local-native-2026-10-14/RESULT.json) · [有限只读闭合验证](/Volumes/ChatGPT/Real World Interaction/work/focus-agent-deploy-393/native-final-verification/execution/FINITE_COMPLETED_NATIVE_VERIFICATION.json) · [一手接收链研究](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source393-background-text-chain-review-2026-10-14/REPORT.md)

---

以下旧全文原字节保留；旧“生产387／新393待build/部署/Native验”是原时序，不覆盖本次393已部署与Main有限阳性/Text真实阴性。

## 当前：独立窗口 Main/Key 源码接线与 Live220 自主可见验收 · 2026-10-14

<!-- RWI_SOURCE393_WINDOW_LOCAL_TARGETS_AND_LIVE220_STATUS_V1 -->

- 独立 `computer.select_window_local(target, frame, kind, request_id)`：`kind=main|key` 分别只允许对应窗口属性 0/1 次 setter；真实 Core lease/durable/no-replay、Mac exact CF/CG/provider/context、Agent scope/fence 与 MCP 严格四字段接通。Main 不等于 key，也不授权键盘输入；element 焦点三轴与全局前台独立，不给 `focus_element` 追加点击、激活、raise、第二 setter 或自动 typing。
- Source392 同一 46-case Core 输入四相结果由实际 RESULT 填入：compile/pure **0/0/0/0**、predicate **1/0/1/0**。Native pure guard 与 Agent synthetic pipeline、实际私有空配对 stdio 各按真实层次统计：Mac **0/10/0/10**、Agent Rust test **0/1/0/1**（实际stdout各 **0/12/0/12** synthetic cases）、MCP catalog **absent/present/absent/present**；Source392三门 **0/0/0**，当时workspace **1014 passed/0 failed/11 ignored**。合法 main/key 在空配对 profile 中被 computer.claim/resource_unknown 安全拒绝；这不是 Native setter 验收。旧 caller 过度期待 unknown_device、旧 marker 存在保护错误与所有成功 phase 均保留；只恢复首未完 operation，不重放 Baseline/Modified/Rollback 或已成功 reapply patch。
- MCP targets 输出压缩 Source393 独立四相及最终完整源码门禁：同一原32793-byte Source387历史样本，实际projected **22294→15492→22294→15492 UTF-8 bytes**、compile/test四相0000／predicate1010、private stdio children0000；critical-check计数 **292/255/292/255**（重复消除，不当丢事实），原始字节/critical身份坐标权限未知值保持。最终 Source393 三门 **0/0/0**，workspace **1020 passed/0 failed/11 ignored**。只列实际字节／结构，不把字节当 token、将静态/空 profile 输出当 Native 耗时或模型信任提升。
- **新 Live220 正向 Native 已观察**：当前生产387，独立自有 Rust fixture；实际叠层 CG bounds `[1556,902,220,219]`、原 PNG 440×438；组件在兼容 URL 打开前已采集31帧。API隐藏清图/恢复/停止，purpose task navigation 离开隐藏、暂停、清图，返回同220恢复；不是伪 presence、不是用其他通道控制 Codex。原 queued/0帧已停止记录保留为较早状态。此次没有原生按钮点击验收，也不声称独立 Host selected-task-ID API 已认证；后续 Live3 卡片失效范围差额不覆盖此正向记录、不计按钮 pass。
- **生产仍387；Native `focus_element` 仍 Partial**：一次元素 AXFocused ACK0，但即时三轴 false；稍后元素 true/App UIElement 与 Window CF 仍 false。没有 typing、重试或隐式第二 setter。窗口 key 的 AXFocused/应用 AXFocusedWindow 实测不可写，Main可写不等于 key 支持。Source392/393 尚未部署/Native验，不从编译、纯模拟或 stdio工具列表推定 fresh Host schema。
- 下一未完：同一四角色扩展278→284并验证原基线/6新ABSENT后，以同本地证书实际构建/签名393 Agent+MCP → 只RWI安全部署 → fresh Host typed主/键窗口/元素轴及OS前台独立Native验；不重跑已完成源码门、旧Native输入或已停Live。稳定本地签名证书24B346、CA/client/TCC与9个其他 MCP 配置保持；不要求睡眠用户人工配合。完整 F01–F16、Chrome冷输入、tracking/tooltip与其他剩余状态/foreign层叠/payload-DnD/取消恢复/内容路由以及最终 reviewable Git/PR 仍继续，不把这一个新路由代替全计划。

[Source392实际结果](/Volumes/ChatGPT/Real World Interaction/work/window-local-core-candidate/resume-reapplied-marker/execution/RESULT.json) · [Source393实际结果](/Volumes/ChatGPT/Real World Interaction/work/targets-compact-source393-candidate/execution/RESULT.json) · [Live220自主Native结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source387-live220-autonomous-2026-10-14/RESULT.json) · [Source387焦点Partial](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source387-native-focus-live220-2026-10-14/RESULT.json)

---

以下旧全文原字节保留；历史“Source387待部署／Live220 Pending／窗口路由候选待建”只描述其当时时序，不覆盖上面的实际层次与明确未完事项。

## 当前：Source387 已部署；单次后台元素聚焦 Partial，Live220 显示 Pending · 2026-10-14

- 本轮7个实际 build/sign 命令均0，Agent 与 **仅 RWI MCP** 已真实部署：Agent PID10070/instance `23560a90-bffb-4b26-85ab-0b6267b41079`，签名 SHA `b81a4e79…`，MCP `0183ad67…`。沿用24B346本地证书及原CA/客户端身份，四权限仍true、不请求授权；其他9个MCP与Host配置不改。本轮没重启Codex、不导出私钥。
- fresh子代理实际Host广告44工具并调用严格四字段 `computer.focus_element`；Root缓存工具表仍旧，二者不混称。专用Chrome A/B（49436/49442）在虚拟屏，Chrome启动曾在前台，不能称“从未激活冷后台”。另一个自建Actor前台校准后，只对A字段发**唯一一次** `AXFocused=true`。
- setter ACK/status0，不等于Ready。即时三轴 **false/false/false → Partial**，OS前台Actor不变；adapter wall192ms不是CPU或整体性能优势。稍后独立Rust双样本仅元素=true，应用FocusedUIElementCF/FocusedWindowCF仍false；A.DOM activeElement=text、documentFocus=false、文本空，鼠标/键盘/input均0。两个时间层分列，未type_text、未点击预热、未第二setter、未重放，不能把局部效果说成所有API失败或完整成功。
- 只读两样本：app.AXFocusedWindow不可写；A/B window.AXFocused=false且不可写；AXMain可写，A=false/B=true。**没有AXMain setter；可写不等于key/firstResponder或后台键盘Ready。**
- Live220资源及兼容viewer已真实返回；Root目的工具open_in_codex **queued**，实际frame0/presenterfalse，原生220尺寸与新版隐藏/恢复仍Pending。合法interval250后安全stop：worker_done、清图，无可见panel；未改用其他通道控制Codex。旧Live240/已通过隐藏关闭证据保留、不重放。
- 两目标detach，5个精确自建PID已无；Actor143/Oracle-15为原清理SIGTERM，ps1/空stdout表示所查PID全无，不是失败。未追踪子进程不额外断言；自然回到Codex，没发恢复输入。Source387/同278四角色/postdeploy12保护项保持。下文“未部署/待build”均为原历史时态，原Source4/三门/全局278回滚不重跑。

**第一未完：** 独立 app-local/window-local firstResponder 后台路线候选，消费本轮实际 Partial、只读窗口轴和primary API短评，原子启动新 TARGET_BOUND；不在 focus_element 暗加第二setter/activate/raise/type，不复用旧A请求/target。完整F01–F16及Live显示Pending继续保留，不要求休息中的用户配合。

[本轮原生报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source387-native-focus-live220-2026-10-14/REPORT.md) · [实际结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/source387-native-focus-live220-2026-10-14/RESULT.json) · [部署事件](/Volumes/ChatGPT/Real World Interaction/work/focus-agent-deploy-387/ACTUAL_ROOT_DEPLOY387_OUTER_AND_LOADED_RWI.json) · [窄路线研究](/Volumes/ChatGPT/Real World Interaction/work/source387-next-route-review/REPORT.md)

---

## 当前：Source382已部署；真实焦点判据与限定只读可写性metadata已实机通过（2026-10-14）

<!-- RWI_SOURCE382_DEPLOYED_READONLY_NATIVE_ACCEPTED_LIMITED -->

- 稳定签名Agent-only部署真实完成：SHA256 1aea9cd59d9afa99598ff58f2f8e7e1be5139dae6b6de0baf997a27d5d32e7af、PID76675、实例d43e41bd-ba83-43ef-80a6-ddf71382a033；四项权限仍有效，post12仅Agent可执行文件变化。MCP58c9不变，但当前Host旧hover.options缺省／formatter待验，不由新Agent部署推定MCP刷新。
- 新自有Chrome A cg49321／B cg49327／PID79351，虚拟屏独立新profile，无焦点／点击／键盘／setter输入铺垫。独立AX前后各2样本均B/status0；loaded RWI Aself focused_window实际false（samples6），Bself true（samples1），原错误自匹配已在本case消失。Oracle注明actual application AXFocusedWindow＋exact selected CF/context，不是OS global foreground；不冒称全时连续焦点。
- A/B原观察cache的raw result pointer真实返回editable_focus_availability：attempted2／elements2、raw native_status0／settabletrue、probe_limit4／budget_omitted0，input_authority与absence_proven均false，missing／未探测仍unknown。仅验普通Plain两节点；真实>=5预算省略、敏感／错误Native分支尚未覆盖，不能把源码pure测试当成这些Native结果，也不授权setter。
- DOM焦点Afalse／Btrue、counter0／文字空／业务鼠标计数0，与AX窗口焦点分列。A/B快照353ms／229ms只是本次API样本，不是CPU或受控性能优势。原PNG1600×1920未编辑，查看器缩放不改文件；图像仅上下文，不当焦点证明。
- 两目标detach=true但leases_released=false保留；STOP终态87314c/0，Chrome源0／Oracle-15、无pending；精确4 child PID ps1且stdout/stderr空。d78253 wrapper null NameError与07242d fresh schema错误都在owned创建前，原失败保留，修正后才新启动，无旧run／输入重放。
- 既有Source4compile／pure0000、共同source/role判据1010、382三门禁922/0/11与稳定签名/部署只消费，本次只扩充同272四角色与更新两doc，不重跑Source、Cargo、build或Native。原None／ABSENT及16feature／全矩阵历史保持；Source380 before-fix、首击阴性和warm B旧case不覆盖。
- 下一未完成：另立显式语义element focus候选，先独立审查可写性／一次setter前后目标字段、窗口及全局前台变化与guard；不能伪装pointer、隐式第二击／primer／foreground。firstMouse、冷Chrome、F05 View/tracking、Host输出与完整F01–F16其他未完项继续。Live240×236／原质量／Hide-Resume-Close保留，缺图fallback与主题差额仍有，IAB实机不当MCPApps认证。无需睡眠用户配合。

实际报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/after-source382-readonly-native-2026-10-14/REPORT.md。

---

以下旧全文原字节保留；旧“Source381/382待部署、after-fix待验”只描述当时状态，不覆盖上面的已观察结果与限定范围。

## 当前：Source382真实焦点窗口判据源码已验；修复前错误回执已复现，after-fix Native待验（2026-10-14）

<!-- RWI_SOURCE382_ACTUAL_FOCUSED_WINDOW_SOURCE_ONLY -->

- 已只读复现旧Agent焦点误报：自有A cg49256／B cg49262各自verify focused_window都自匹配true；后两调用前后独立AX各两样本均status0、owner49408、实际AXFocusedWindow=B。因此A的“native-attested”回执与独立读回冲突。首两调用未独立夹持；不冒称全时连续焦点或global foreground，DOM两页false亦不替代AX窗口焦点。没有焦点、键鼠或setter输入铺垫。
- Source381→382仅3个macOS源码路径：native.rs、native/backend.rs、原ABSENT的native/focused_window.rs。NativeMac::inspect的FocusedWindow改读实际应用AXFocusedWindow、两次一致读取与精确选中CF身份／pinned context核对；错误／未知与logical surface不得以selected binding冒充事实。Core Binding.focus_window仍是选中语义，不改协议、sender、键盘guard、setter或激活，不推定全局前台。
- 实际Source4 compile／pure均0/0/0/0，同固定公共focused-window判据1/0/1/0；11个真实mocked identity/error/context用例。继承的两个constant flag不当default或illegal-input证据；runner旧字段名four_path不改变精确3path（2个即刻PRESENT＋1个ABSENT）。新fmt／workspace test／Clippy均0，922通过／0失败／11忽略；没有新跑full9，也不是after-fix Native验收。
- 同四角色扩展271→272，仅新focused_window.rs原ABSENT；旧original268、pointer_surfaceABSENT269与271所有原哈希／缺失保持。源码／旧Native原请求／旧Source门禁只消费；新角色独立回滚与patch结果以本事务实际RESULT为准，不靠段落预告认定。
- 当前生产仍是Source380 Agent cdfc／PID65152／d65c4；Source381只读可写性sidecar与Source382新判据都尚未部署／Native验。磁盘MCP58c9不是Host hover.options/catalog／formatter刷新证明。Source380首个非主默认click及public AppKit页面目标仍false；保留独立warm B、A安全阴性、Live240×236pt／原质量与Hide／Resume／Close已验结果。F05、冷Chrome和完整F01–F16未完项继续。
- 下一未完成：稳定签名构建／Agent-only部署包含381＋382的候选，先新自有窗口只读验真实焦点窗口与可写性metadata／unknown；之后另立语义element focus候选，不隐式第二击／primer／foreground、不重放旧输入，无需睡眠用户配合。

修复前真实报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/readonly-focused-window-before-382-2026-10-14/REPORT.md；Source382实际结果：/Volumes/ChatGPT/Real World Interaction/work/focused-window-oracle-candidate/execution/RESULT.json。

---

以下旧全文原字节保留；旧Source381／Source380成果仅属其当时层次，不覆盖上面的当前源码／生产边界。

## 当前：Source381 只读焦点可写性观测源码已验；新 Agent／Native 属性仍待验（2026-10-14）

<!-- RWI_SOURCE381_READONLY_FOCUS_AVAILABILITY_SOURCE_ONLY -->

- 唯一仓库Root仅5个native路径：为返回的TextClass::Plain节点增加AXFocused可写性sidecar，单次全树新查询和序列化已尝试行均最多4；错误保留native_status，budget省略／未探测不是false。没有setter、action、激活、Core／MCP协议或sender修改，不增加输入授权；目标再校验不追加探测。
- Source380→381实际四相compile／pure均0/0/0/0，同一公共metadata输出判据1/0/1/0，旧共同factory正常编译，不靠缺符号制造红。新fmt／workspace test／Clippy三门禁均0，919通过／0失败／11忽略；本轮没有宣称新跑full9。以上是精确源码＋mocked AX与离线层，不是Native OS属性、后台焦点setter或页面click成功。
- 同四角色准备扩展269→271：新增ffi.rs以本次即刻原PRESENT字节为基线，focus_availability.rs以ABSENT为基线；旧original268、pointer_surface原ABSENT269、Source380和全部已完成输入结果保持，不重跑旧Source/Cargo/Native。新角色和回滚结论以本事务实际RESULT为准，不由本段预告推定。
- 当前已部署仍是Source380 Agent cdfc1eb2／PID65152／实例d65c4e77-9a28-44a6-9145-cbfaf60b4636；磁盘MCP58c900，Host hover.options/catalog与formatter仍待验。Source381新Agent尚未部署，真实AXFocused可写性／unknown／budget读回尚未验；观测字段不能当可执行焦点能力。
- Source380 Native首个非主默认click及public AppKit页面目标仍false；保留A焦点阴性与独立warm B文本／快捷键阳性、10原请求终态释放/noReplay和自有清理。Live240×236pt／原像素质量／隐藏恢复关闭既有结果保留。F05、冷Chrome与完整F01–F16未完成项继续，16features／矩阵不因新metadata改标通过。
- 下一未完成：以稳定签名构建／Agent-only部署Source381，先只读验真实可写性metadata与unknown；随后再独立审查显式语义element focus单因素候选。不得伪装pointer、隐式第二击／primer／foreground或重放原请求；无需睡眠用户配合。

实际Source结果：/Volumes/ChatGPT/Real World Interaction/work/focus-availability-candidate/execution-v2/RESULT.json。

---

以下旧全文原字节保留；Source380已部署的Native部分验收继续有效，新Source381观测源码不覆盖它。

## 当前：Source380 新 Agent 部分验收；Chrome 非主首击页面效果仍未通过（2026-10-14）

<!-- RWI_SOURCE380_NATIVE_PARTIAL_STATUS_20261014_V1 -->

- **已部署，不再待构建**：Source380 Agent-only 构建、稳定签名、原子部署实际完成；已观察 Agent SHA256 cdfc1eb29bc569ab55dcb00e1fff8246ede03404514e1e00962845bfc4d0bd74、PID65152、实例 d65c4e77-9a28-44a6-9145-cbfaf60b4636。四项权限保持有效；磁盘 MCP 为58c900，但当前 Host hover.options/catalog 与新 formatter 仍待独立验收，不能由安装盘或 targets 投影调用推定刷新。
- **普通非主窗口首击仅修正分流**：自有同PID Chrome A/B 位于虚拟屏。一次默认 B 文本框点击 returned159ms，不再 unsupported_action；但 DOM down/up=0/0、activeElement为空、文字为空。documentFocused=true不等于页面点击成功。独立显式 public AppKit A counter 用例 returned197ms，counter0→0，业务目标也未通过；不是默认路径失败后的 fallback。
- **安全阴性与 warm 正控分开**：点击前保留的 A proposal 输入被 keyboard_target_not_focused 拒绝，native_dispatch_entered=false，A_SENTINEL／B空值不变。另一个 B 已获焦点的 warm-key-window 用例 down/up=1/1、B_SENTINEL→cmd+a→k，k四修饰键均false；未观察keyup，不冒称首击或冷后台已经修复。
- 10个新原请求均终态、资源释放、禁止重放；新专属 Chrome0／Oracle-15／supervisor0，精确PID缺失。旧深路径 allocation、existsguard与预检路径错误原记录保留；旧 Chrome source exit仍unknown，不因后来PID缺失改写0。本轮 Native 全部来自当前加载RWI，CDP只建立自有fixture几何，无人工配合、无用户应用输入。
- Live 240×236pt、原捕获分辨率及此前 Hide／Resume／Close 成果保留，本次未重跑。Source380既有离线门禁、原同输入角色1/0/1/0只消费；此次只更新两份状态doc，不重跑Cargo、Native或部署，不把旧测试哈希当新源码测试。
- **下一未完成**：依照精确安装Chrome155.0.8059.40源码与Apple契约，先新专属窗口单因素审查显式语义element focus（AXFocused可写与设置前后窗口／字段／前台独立读回），不伪装pointer点击、不隐式第二击／primer／foreground／改修饰键；首击机制目前仅与实测一致，未仪表化因果认证。冷inactive Chrome、F05 View/tracking/tooltip、Host输出与完整F01–F16其他未完项继续，不请求睡眠用户配合。

实际报告：[Source380双窗口实机验收](/Volumes/ChatGPT/Real World Interaction/outputs/validation/nonmain-pointer-source380-native-2026-10-14/REPORT.md)；[公开源码复核](/Volumes/ChatGPT/Real World Interaction/outputs/validation/nonmain-pointer-source380-native-2026-10-14/PRIMARY_FIRST_MOUSE_RESEARCH.md)。

---

以下旧全文原字节保留，旧“待部署／待实机”只表示当时状态，不覆盖上面的当前结果。

## 2026-10-14：普通非主窗口点击分类 / Source380责任拆分（实机仍待验）

- 同PID双窗口真实验收已保存12个原请求终态/释放/禁止重放、5张原图：fresh A在B焦点时拒绝键盘且不派发；新的前台正控成功。普通B点击仍被AXMainWindow=false错误导向语义动作，这是实际产品bug，不把正控当后台修复。
- 行为Source379四相compile/pure均0，同输入mocked-AX判定1/0/1/0；01–06为0，07 architecture真正失败（input.rs619>600），因此没有379全9通过。保留失败，只将纯classifier责任移到原本ABSENT的pointer_surface.rs；不提阈值、不压缩代码、不重复已完验收。最终Source380的fmt/test/clippy/07/08/09消费新的实际结果；Source/独立四相副本不是Native OS验收。
- 精确改动：native_press_required不以非main窗口判AXPress；普通AXWindow/AXStandardWindow且raw AXModal=false走既有pointer；确认sheet/dialog/modal仍保留语义guards，未知分类拒绝，明确native_action仍先处理。Core/MCP/sender/lease/identity/noReplay不改。
- 现安装MCP58c9已实际完成，但当前Host新schema与formatter仍待验；旧Agent81579/ffe的delta getter投递已验，View/hover/tooltip仍0，不能称F05修复。原全F01–F16计划、15个非F02矩阵项与历史保留。
- 下一未完成：由已验Source380构建并稳定签名Agent、Agent-only部署、全新分配的双窗口B pointer实机正负验收，然后继续其余F01–F16。不请求睡眠用户协助、不回放任何旧输入。

## 2026-10-14 · typed computer.hover options：仅MCP源码已验，部署/Host/新Native待验

- 唯一Root Source379；3个既有adapter路径：schema HoverArgs.options及严格非null/路由/delta镜像；inputs::hover序列化一次，公共Core parse在resolve/claim前完成；convenience描述明确foreground_system需expected_foreground。遗漏options仍value缺省，原10s claim→action→release在一个高层call内，不横跨模型轮次。
- 同旧新common MCP API固定输入，4独立compile/pure=0000、业务BASELINE/MODIFIED/ROLLBACK/REAPPLY=1010；3即刻pristine恢复后重应用，Root9全0，literal命令/输出/计数以实际Source RESULT为准。不是缺符号造编译红，也不是Native验收。
- 新永久--typed-hover-options-only仅独立标记Sourcecopy恢复3个即刻adapter原字节；累计268原baseline/ABSENT不变。两doc保留旧全文/历史与15非F05当前行。
- Core/native/Agent/旧MCPc854/CA/证书/TCC不变；Agent81579/ffe已有generic delta17/-9原生接收与public tracking内存probe保留，但HoverView/enter/exit/tooltip仍0。typed新schema实际Host加载、新MCP build/install及新Native typed行为还未验，不把mock/内存/ack当goal。
- MCP release候选58c900已实际build0，三独立readonly paired进程均0，expanded42 schema除hover新增options/description之外严格一致；不等于已安装/Host加载或Native。下一首未完：MCP-only原子install与独立Host schema/typed-call验收；不重跑已完成Source4/Root9/旧Native/build/deploy。完整F01–F16与其他前后台/层级/可靠性范围继续；无需睡眠用户配合。

## 2026-10-14 · 显式delta真实接收；Hover仍未修复

<!-- F05_NATIVE_EXPLICIT_DELTA_83449_48915_DELIVERED_NOT_HOVER_FIX -->
- 同Source379/84ca、已验3源码分支不变；signedffe Agent-only部署实际0，新PID81579/instancea127e34a，四权限true，MCPc854/CA/钥匙/证书/TCC未换。
- 仅自有regular Receiver83449/cg48915/virtual4(13E)：None对照与显式[17,-9]两原输入真实到App/Window/defaultButton，type5/getters分别[0,0]/[17,-9]，hitHover、inactive/nonkey/defaultfirstResponder保持；frameworkpointer[897.46875,509.9140625]未变。View enter/move/exit/tooltip仍全0，F05失败，不宣称delta0因果或Chrome修好。
- 保留3原request durable/终态/释放/noReplay。最初10s lease_required在dispatch前拒绝，60s lease配新ID成功；invalid catalog_id、AXWindows-25204视觉only后fresh权限恢复、自然关闭后snapshot process_identity_unknown全部留痕，无输入或capture重放。
- 180s自闭1、finalsequence2、PIDabsence ps1(空stdout/stderr)，open-W/outer0，非child receiverexit=null，detach leases_released=false。四张原PNG1320×1104确实同hash，但04是before显式delta，after图因关闭未采到，不能伪称after对照。
- 本次只推进两doc/同268角色与V附录；消费Source4/Root9/build5/rolecopy compile+pures0000/parse1010，不重复Cargo或Native。原268baseline/ABSENT和永久ROL不变。首未完为下一受审tracking修正；完整F01–F16、Hostformatter与其他剩余范围继续。
- 原生结果/逐步图及问题：/Volumes/ChatGPT/Real World Interaction/outputs/validation/explicit-delta-native-contrast-2026-10-14/REPORT.md

## 2026-10-14 · F05 显式 caller delta：Source379 已验，生产/Native 待验

- 唯一产品源码仍为仓库根；仅修改3个既有路径，Source379/累计268角色不增。`MovePointerOptions::BackgroundAppKitExperimental.delta` 只接受显式两个i32、各轴-128..128且至少一非0，严格拒绝null/浮点/重复/未知字段；缺省仍0，不读取/推算物理光标或历史运动。
- `move_pointer::event_for` 仅Some(delta)进入`appkit_move::apply_explicit_delta`；另需`pointer_move.background_appkit_experimental.explicit_delta.{implemented,available}`。独立CG拷贝仅写deltaX/Y，公共NSEvent读回及其余字段验证；不改原transport、焦点、firstResponder/tracking、lease、yield/cancel/no-replay。
- Source实际编译/纯test均0/0/0/0；同一公共parse业务判据BASELINE/MODIFIED/ROLLBACK/REAPPLY=1/0/1/0，3 pristine哈希恢复后重应用；Root9全0，workspace908 passed/0 failed/11 ignored。Source SHA256=84ca405cae139044d8289d4c92f5883c25d23e840473f972d93df06264ebeeaa；是源码/离线层，不是已部署或Native效果。
- 公共delta内存探针初编译101/E0432保留（诊断在Cargo JSON stdout）；Foundation feature修正后resolve/compile/readback均0。CG[17,-9]→NSEvent[17.0,-9.0]四变体读回，未发送输入/开窗/部署。报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/public-delta-memory-probe-2026-10-14/REPORT.md。
- 保留旧Native delta0接收、F11语义动作、Live240×236pt及既有切窗/DnD/模态结果，不重播原终态操作。View/enter/exit/tooltip仍0；F05与冷Chrome未修好；typed hover没有新增delta输入。
- 签名Agent候选已完成：5实际命令均0，signed executable SHA256=ffeffb7256a13e0e52013601049f1921859e99fc4f14ca68168b3bb556d77fd8，证书与DR不变；build支持composite380不改变Source379。首未完为Agent-only部署，再以新身份/自有虚拟屏窗口验显式delta接收/tracking。当前Host formatter仍待独立验证；完整F01–F16及其他前后台/层级/性能范围保留，不要求睡眠用户配合。分拆commit/PR推送在所需验收后执行。

## 当前：F05原生delta观测已验收，后台tracking仍待实现（2026-10-13）

<!-- F05_PASSIVE_NATIVE_DELTA_GETTERS_59181_48622_NOT_HOVER_FIX -->

- 新普通Regular测试应用PID59181／CGWindow48622位于虚拟屏；只发一次裸typed `computer.hover`（default），保留原默认NSButton firstResponder、非active／非key，无校准、激活、全局warp或fallback。
- 原生App／Window／默认NSButton各收到一次type5；公共`deltaX/deltaY`三条均为0.0／0.0，事件命中hover_zone，框架全局指针仍在主屏／源hover外；不是坐标差推算或null归零。
- HoverView enter／move／exit／tooltip仍全0，1320×1104两张原样PNG哈希相同：**F05真后台pointer tracking未完成，delta=0的因果根源未证实**。F11语义UI不替代它。
- 一次新own-window AXPress后source closed、sequence1、寿命关闭0、PID不存在；open-W启动器0，非直接子进程的receiver退出码未知。两个durable原请求终态且资源释放／禁止重放；detach=true但leases_released=false。
- Source379被动delta字段四相与永久scope已完成compile／pure0000及同输入schema1010，9工程门禁已通过；本状态闭环只消费既有证据，不重跑Source／scope／Root9／安装或Native。生产Agent／MCP、原268基线和永久ROLLBACK保持不变。
- 完整F01–F16继续：下一独立未投递Rust公共构造probe核查CGEvent整数delta与NSEvent公共delta保真；随后才决定strict opt-in sender单因子候选和NEW冷后台实机。Live240／隐藏恢复关闭与F11有限语义UI成果保留；Chrome inactive和真正tracking各自未完成。

报告：[原生delta观测验收](/Volumes/ChatGPT/Real World Interaction/outputs/validation/passive-native-delta-single-hover-2026-10-13/REPORT.md)；结果：[RESULT](/Volumes/ChatGPT/Real World Interaction/outputs/validation/passive-native-delta-single-hover-2026-10-13/RESULT.json)。

---
以下保留此前完整时间顺序历史。

# 当前实现与验收状态（F05 被动 native delta 观测源码阶段）
<!-- RWI_F05_PASSIVE_NATIVE_DELTA_SOURCE_V1 -->

- Source379→379 仅变更 receiver_fixture 的model/appkit两路径：在App/Window/default NSButton接收链被动记录公共 NSEvent deltaX/Y。只对实际MouseMoved type5调用lazy getter；缺selector或每个非有限分量独立记录null unknown，不归零。事件仍按原super一次转发，不改变firstResponder、trackingAreas、焦点、光标、输入sequence或renderer行为；不把CGEvent integer delta与AppKit double getter／坐标差混为一谈。
- 本次源码四相 actual compile0/0/0/0，固定pure schema test均0，再以同输入实际JSON判据1/0/1/0；baseline是真正旧共同factory编译与执行，不靠缺符号制造编译错误。3个新纯模型测试覆盖native type mask不调getter、missing/nonfinite unknown以及事件不因unknown丢弃/旧hover与sequence不变。原九门禁实际成功只消费，不重复。
- 新永久 --passive-native-delta-only scope自包含本次即时两原源码，角色独立副本真实四相compile/pure0与schema1010；默认全部268项baseline/ABSENT保持原值，full patch重构、独立默认rollback/hash和reapply均有新实际证据。
- 此处完成的是源码与离线schema，尚未验收本新getter的真实Native ABI/接收字段，不是F05悬停或tooltip修复。当前sender/public AppKit构造仍严格delta0，未来即便观测0也不证明它导致hover0。后续只新分配普通专用窗口验真实getter，再另步strict opt-in单变量senderdelta；不重复旧3moves、不校准/伪造tracking/userdata、不影响用户主光标。
- F11两次typed AX UI的真实default→alternate→default、有限生命周期闭合继续保留，不能当F05自动tracking或Chrome后台点击通过。完整F01–F16未完成项和当前Host新formatter实际验收继续保留，今晚无需人工配合。

## 以下为保留的历史状态（原字节完整保留）

## 2026-10-13 当前：F11 独立语义 UI 原生有限验收

<!-- F11_SEMANTIC_UI_NATIVE_FINITE_90160_48485 -->
- 自有 Regular Receiver（PID 90160 / CGWindow 48485 / 虚拟屏 4）两次 typed `computer.click`：AXShowAlternateUI → AXShowDefaultUI；fresh AXValue default → alternate → default，源生标签隐藏状态互换/恢复，现代 selector/有效回调 0 → 1 → 2。记录样本和两回调 inactive/nonkey；不作物理人连续证明。
- 原生采集原图 1320×1224：默认/恢复 PNG 逐字节 hash 相同，替代 UI 图不同；全部未编辑。AXGroup 的 raw visible=false/occluded=true 保留；外部 AXAlternateUIVisible 未读到仍 unknown。
- 两成功动作与一次正常 180 秒寿命 closed 后的 cleanup 前置拒绝（process_identity_unknown/native_dispatch_entered=false）原请求均 terminal/released，禁止重播。detach=true，但 leases_released=false；source closed/PID absent，open-W/外层 0，非直接子进程 exit=null，不借 launcher0 冒充源进程 exit0。
- 仅 F11 语义 UI 子集验收；F05 tracking/tooltip 仍 0，Chrome 后台接收及其余 F01–F16 缺口继续推进。无新 Agent/MCP/Host 部署、无用户窗口输入。
- 原生报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/f11-semantic-alternate-ui-native-2026-10-13/REPORT.md；原始证据：/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/cold-default-hover-entry-exit-after-f16/research/after-real-default-button-receiving-positive-f05/semantic-alternate-ui-independent-candidate/native-final379-owned-semantic-ui-preparation/ACTUAL_ROOT_LOADED_RWI_F11_NATIVE_EVENT_LEDGER.json。以下历史全文保留。

# 当前实现与验收状态（F11 独立语义 UI fixture 源码阶段）
<!-- RWI_F11_SEMANTIC_FIXTURE_SOURCE_V1 -->

- 本轮仅修改 receiver_fixture 的四处源码：显式 --semantic-alternate-ui 新独立控件广告并实现 AXShowAlternateUI / AXShowDefaultUI、标准 isAccessibilityAlternateUIVisible selector、原生入口计数与独立 isHidden 样本。默认未启用时原控件、firstResponder 与 tracking 行为保持；不校准、不启动 foreground actor、无 pointer/AXRaise fallback。
- 历史 typed-bool 版本的四相离线 example 编译 0/0/0/0，同一 semantic --check-only 配置输入 1/0/1/0，历史manifest原样保留。首次 modified 编译 E0282/101、后续Clippy collapsible_if/101及两个外层exit1均保留；Root分别只补显式bool返回类型和let-chain折叠，窄恢复各从第一未完处继续，不重跑此前成功阶段。最终379有新的独立当前源码compile/CLI0补证；原九门禁的前5与后4源码版本明确分离，不伪称旧四相是最终let-chain字节的四相验证。随后本永久scope的四个新角色副本真正提供最终379精确四相compile0000/CLI1010。
- 同四永久角色扩大267→268：旧267项全球基线不重定，新增semantic helper为ABSENT基线；新永久scope在独立verificationcopy实际恢复3原文件并删除新模块，匹配CLI恢复为1，重新应用后为0；默认268项恢复哈希与全patch重构亦有实际结果。源码原四相与Root9只消费，本轮新增角色副本编译与CLI单独标识。
- 这是 F11 语义 UI 实验靶场的源码与CLI阶段，不是原生AX消费或UI可见性验收，不是 F05 tracking 修复。后续须用新编译的独立普通AppKit窗口、真实selected advertised_element_action policy与元素两actions广告，通过loaded MCP执行后由source样本、AXValue和真实图片独立确认。当前工具无AXAlternateUIVisible原始property读取入口时保持unknown，不把它伪装成false。
- 已完成的生产MCP安装、新进程只读smoke、紧凑Live/标题/Hide-Resume-Close及清理记录继续保留；当前Host新formatter实际验收与Chrome、多窗口、后台输入、原生hover等F01–F16剩余计划仍需推进，未宣布全计划完成。今晚无需人工配合。

## 以下为保留的历史状态（原字节完整保留）

# 当前实现与验收状态（2026-10-13，生产 MCP 已安装；当前 Host formatter 待验）
<!-- RWI_MCP_ONLY_INSTALL_ACCEPTANCE_V1 -->

- **源码与回滚已完成**：Source378 的 MCP 默认已知截图墙钟阶段详情改为显式 opt-in。四相编译 0/0/0/0、固定同输入测试 101/0/101/0、九项工程门禁全 0；workspace 903 passed / 0 failed / 11 ignored。单元接缝默认回执 UTF-8 字节 1046→787，显式 true 为 1124 不变；完整缓存、错误、不确定、unknown 保留。仅代表该输入的字节变化，不是 token 数、CPU 或提速证明。永久源码 scope 与默认267项 rollback/patch/reapply 已有实际证据，本次不重跑。
- **生产 MCP 已真实安装**：仅原子替换 rwi-mcp（SHA256 c854444446d8aeae1578c879048a59c64ff81194a93fe1b21978069fe6b869ff），旧二进制副本 rollback 后已验证恢复并重新应用。4 个独立只读 stdio smoke 均退出0：构建阶段旧 c778 基线1、新 c854 候选2，安装后新 c854 进程1；这些 smoke 不发送输入、不截屏。Agent 仍为原189326…、PID7608、instance4f209…；as-time保护12项仅MCP更新，其余11项未变，未更换配对 CA、私钥、代码签名证书或TCC。
- **边界**：当前 Codex Host 是否已加载新 formatter、默认/显式截图响应及缓存的当前 Host 实际表现，尚未验收。已安装文件与独立新进程的通过不能替代当前 Host 结果；不要求今晚人工配合，不把旧 Host 的工具响应当新版验收。
- **原生 Live 已验收且清理完成**：标题 RWI Live · 计时与紧凑预览、240×236pt预览、1320×1104原图，以及 Hide→清图、Resume→可见图、Close→停采集清图、源测试窗口独立清理已有真实 Native/未编辑PNG证据。7项截图墙钟阶段可回读；110.411708ms/95.897125ms为对应两次API墙钟，不是CPU、性能提升或系统主题切换证明。本次只消费已有记录，不再次打开窗口或发送输入。
- **后续完整计划仍保留**：先做新实际 MCP/当前 Host 默认与显式输出、缓存与错误保真验收；继续 Chrome、多窗口、inactive 输入、F05原生tracking链及F01–F16未完成项。默认NSButton接收3/3但hover enter/move/exit/tooltip为0的既有阴性不被本轮覆盖，不宣称全计划完成。

## 以下为保留的历史状态（按原字节完整保留）

## 2026-10-13 · 当前：Native紧凑Live已验；MCP默认capture分项改按需显示，源码已通过

- 新MCP候选仅改 `gateway/convenience/schema.rs` 与 `snapshots.rs`，Source378数量不变。默认只隐藏已保留且已知形状的capture墙钟分项；显式请求仍给全量。错误、fenced／不确定、未知或未保留数据仍完整，不删坐标／关键状态／原始cache。当前为真实MCP schema与Presentation单元接缝验收，尚未安装新MCP或做实际stdio／Host工具复验。
- 固定同输入四相 compile0/0/0/0、MCP检查101/0/101/0；默认UTF8输出1046→787→1046→787字节，显式请求1124字节始终相同，observe／snapshot原cache值与hash保持。九工程门禁实际全0，workspace903通过／0失败／11忽略。这些是固定fixture字节数，不是模型token数、CPU、真实Native时延或提速证明。
- 前一实机成果已完成而非待验：新Agent18932685／PID7608的Native标题为 `RWI Live · 计时与紧凑预览`，短标题 `RWI Live`，独立CG与Live同240×236pt，源图1320×1104px；7项原生capture墙钟非null（snapshot110.411708ms／visual95.897125ms）。隐藏／恢复／关闭与自有源关闭、PID清理已验，3原请求terminal／released／禁止重放。系统主题／effectiveAppearance和私有Host任务ID未认证，不泛化全F01–F16。
- 本角色事务原267全局基线及ABSENT不重设；新的源码scope独立恢复即时两文件后编译／检查101，再reapply编译／检查0；默认267回滚／完整patch重构／再应用另记真实结果。原source四相、Root9和全部Native／部署只消费，不重跑。当前Agent／MCP生产安装及证书／配对／权限不变。
- 下一步构建／部署MCP并实查默认与显式完整输出、cache回读；继续完整F01–F16、Chrome inactive、后台hover／tracking、keyboard／切窗、多窗口／遮挡离屏与生命周期，以及真实耗时／成功率优化。无需人工配合，也不把源码小改当全面完成。

本轮MCP源码结果：/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/f16-default-capture-phases-optin-source-proposal/candidate-transaction-f16-capture-phase-optin/RESULT.json。

---

## 历史记录（以下旧全文原字节保留，仅反映当时状态）

<!-- RWI_COMBINED_NATIVE_ACCEPTANCE_V1 -->
## 2026-10-13 · 当前：紧凑Live标题／控制与原生采集墙钟已验，完整后台计划继续

- 新Agent18932685／PID7608 的专用新case已无人配合验收：原生CG窗口标题为 `RWI Live · 计时与紧凑预览`，实际PNG短标题为 `RWI Live`；CG与Live独立回读同[3456,796,240,236]，浮层480×472px对应240×236pt。原源图1320×1104px，未为了缩小预览而降捕获分辨率；图像原文件均未编辑。
- snapshot 的7项 `native_capture_wall` 均非null，总量110.411708ms；单独visual总量95.897125ms。请求到callback包括其间设置开销；这是本轮API捕获墙钟样本，不是CPU、纯OS等待、Host队列或性能提升证明。
- 本轮自有预览实际AXPress隐藏→user_hidden并清图；API恢复→running、可见有图；新snapshot后AXPress关闭→requested停止、worker_done、清图且无pending。关闭预览后源PID15382仍running、sequence0／safe0；随后只精确关闭本次自有源，独立终态closed、sequence1／safe0、PID消失。open-W launcher实际0，但非直接子进程receiver exit保持null，不推定0。
- 三个原请求各自terminal／resources_released／禁止重放；两目标detached、专属IAB9已关闭。detach的leases_released实际false，不泛化成全域lease清空；没有对用户应用发业务输入。
- `appearance=nil` 已部署且本图实际渲染；未独立读取effectiveAppearance，不认证系统主题或私有Host任务ID。此前标题同8输入编译0000／检查1010、workspace902/0/11和四角色回滚结果仅消费，不重复Rust/Cargo、部署或Native请求；Source378／原267全局基线不变。
- 下一步继续默认MCP输出与成功率／耗时的独立源码候选，以及完整F01–F16其余Chrome inactive、后台hover／tracking、keyboard／切窗、遮挡离屏、多窗口／生命周期；本次不封版，也不将局部Live通过替代全计划。无需人工配合。

本轮真实报告：/Volumes/ChatGPT/Real World Interaction/outputs/validation/compact-live-title-native-2026-10-13/REPORT.md；结果：/Volumes/ChatGPT/Real World Interaction/outputs/validation/compact-live-title-native-2026-10-13/RESULT.json；原始ledger：/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-title-system-appearance-proposal/combined-native-live-title-capture-wall-600s-preparation/ACTUAL_ROOT_COMBINED_NATIVE_LEDGER.json。

---

## 历史记录（以下原文保留，仅反映当时状态）

## 2026-10-13 · 当前：F16 两源码阶段与 Live 标题／外观源码已完成，待真实部署和原生验收

- F16 已按独立阶段完成：架构移动 Source376→377，离屏四相 compile0/0/0/0、runtime0/0/0/0；随后 `Capture.timings`／`CaptureTimings` 与 observation `capture_phases` 诊断 Source377→378，四相 compile0/0/0/0、同输入 runtime101/0/101/0。2×2 离屏图像的 PNG／content digest 全部相同；同267角色原全局基线及新增 image／timing 的 ABSENT、默认与 scoped 回滚、重构／reapply 均已有真实验证。它们不是用户屏幕采集、CPU时间、Host queue 或性能提升的实证；墙钟分项含请求设置／callback 环节，不冒称纯 OS 等待。
- LiveTitle 本轮仅修改 `presenter.rs`／`presenter/panel.rs`，Source378 数量不变：统一 `PREVIEW_HEADING` 与 `preview_window_title`，去掉开头重复 RWI 标签；自有 panel 的显式 Aqua 改为 `appearance=nil` 源码继承策略，不改全局 NSApp／系统主题。固定8输入四相 compile0/0/0/0、标题输出1/0/1/0（匹配0→8），focused Cargo 与九工程门禁实际全0；本轮 workspace 902 passed／0 failed／11 ignored。标题实际绘制、effectiveAppearance 与系统主题效果尚待新部署后的独立原生回读，不由源码代理推定。
- 已完成的240pt浮层有限实机成果继续保留：240×236pt 显示、源采集1320×1104px；隐藏／恢复／关闭各自结果已验。自有源 PID92287／CG47973 已自然关闭、生命周期清理结束；关闭预览和源关闭是两个独立事件。下方旧段“源清理尚待”只表示当时状态，不再是当前待办。
- 当前生产仍为稳定证书 Agent25c7bb4d／MCP c778，证书、配对和保护12不改；上述 F16 与 LiveTitle 新源码尚未部署。下一步：使用原证书构建／签名候选、Agent-only 部署，再分开验收原生 capture 墙钟诊断、Live 标题／外观和资源清理；不需要人工切窗／授权配合，也不重放已完成请求。
- 完整 F01–F16 继续，Chrome inactive 接收、后台 hover／tracking、keyboard／前台切窗、遮挡与离屏、多窗口／生命周期，以及性能与简明输出仍逐项推进；普通 first-mouse fixture 点击阳性或 App/Window/defaultResponder 收到 move 不替代这些目标，原 hover/tracking0 的事实保留。以下所有旧文原字节保留为历史，不将旧“下一候选”覆盖当前状态。

实际 F16 结果：/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/f16-capture-wall-phase-reviewable-proposal/rebase-live240-source376-preparation/candidate-stage2-f16/RESULT.json；LiveTitle 结果：/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-title-system-appearance-proposal/candidate-transaction-live-title-appearance/RESULT.json；源清理证据：/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-overlay-display-240pt-proposal/native-live240-controls-600s-preparation/owned-tracked-native-12bed63ae851/ACTUAL_ROOT_NATIVE240_NATURAL_CLEANUP.json。

---

## 历史记录（以下为当时状态，原文保留；当前以本页首段及最新真实 ledger 为准）

## 2026-10-13 · 当前：240pt Live 已部署并完成无人配合的有限原生验收

- 实际 Agent-only 部署结束0：PID59582／instance eaebb4e1／签名25c7bb4d；原证书、配对、四项权限与 MCP c778 保持。Source376／原265基线及ABSENT继续保持；不需重启Codex或人工授权。
- 自有虚拟屏窗口的Live浮层实测240×236pt，原始浮层PNG480×472px；源画面采集仍1320×1104px。只缩小显示，不降低采集质量。44pt命中／28pt图标／4pt间隔是已保留的源码设计；本次未由原生AX返回按钮Rect证明44pt，也不声称Codex私有UI逐像素一致。
- 新case live240-controls-12bed63ae851／源PID92287／CG47973：原生AXPress隐藏后user_hidden=true、image=false、visible=false；API恢复后running且画面可见，同240×236pt；原生AXPress关闭后requested停止、worker_done=true、清图且无pending。两原请求durable均terminal／released，不重播。关闭预览后源独立回读仍running、safe=0、sequence=0、ps0；源自然寿命清理尚待，不把预览关闭当源已关闭。
- 首轮PID77914的catalog_expired没有输入，duration_expired仅证到期停止而非按钮验收；错误和独立纠正均保留。新case已经detach并关闭本轮自建IAB，未操作游戏、飞书或用户文档，也未要求睡眠用户配合。
- 本次记录事务只更新此状态文件和既有265角色镜像，不重复源码几何、Rust/Cargo门禁、签名、部署或原生请求。完整F01–F16仍未完成：Chrome非活跃接收／后台hover与剩余keyboard、遮挡离屏、生命周期场景继续；F16独立架构移动→capture墙钟分项诊断仍是下一源码候选，不能把UI小窗或UTF8字节当作token／CPU／性能优越性结论。

真实原生有限结果：/Volumes/ChatGPT/Real World Interaction/outputs/validation/live240-native-autonomous-2026-10-13/RESULT.json。

---

## 2026-10-13 · 当前：公开 AppKit 冷后台校准与更小 Live（240pt 显示上限）

- 公开 `background_public_appkit_experimental` 已实际部署：Agent `80dc1e69…faedc7`／PID96131，原证书与配对不变，MCP `c778a450…abc50` 与四项权限保持。新自有冷窗口只发一条平衡 pair，SafeCount 0→1，Application/Window 各2回调；`acceptsFirstMouse=true` 被查询1次，全程 inactive/nonkey/nonfrontmost。随后独立 AXclose、detach，PID16096消失／生命周期0。它仅证明这个接受首次鼠标的 Cocoa fixture 能收，不证明 Chrome 后台或 hover/拖拽已修复。先前2671守卫拒绝为零输入，错误和纠正记录保留，不重播原请求。
- 按用户“Live再小一点”的要求，只将显示宽度上限 `MAX_PREVIEW_WIDTH_PT` 调至240pt；不降低截图质量、不改采集 max_edge。44pt原生点击区域／28pt视觉绘制／4pt间隔及隐藏、恢复、关闭源清图语义保持。源长宽比仍保留；Source376数量不变，不把系统外观一起混入本次尺寸单因素。
- 本候选实际源数据 Rust 四相要求 compile0×4／同输入几何1/0/1/0，并完成原九工程门禁；这些仅是源数据代理与工程检查，不是 AppKit绘制／AX／tracking 或新的240pt窗口实测。实际命令与终态以候选事务 RESULT、VERIFICATION 与固定四角色重开记录为准；不预称之后的角色证明、签名部署或原生240pt验收完成。
- 原全局265基线／ABSENT不重设；本次状态段为chronological补充，保留以下旧段作为历史。独立Agent-only部署与新自有Live验收待后续；F16架构move→capture墙钟分项诊断两阶段继续排队，不能称CPU、Host queue或优化收益。完整 F01–F16／Chrome后台消费／hover／拖拽／多窗口目标继续，不用这次校准或小窗替代全计划，也不需睡眠用户配合。

实际冷窗口：[独立结果](/Volumes/ChatGPT/Real World Interaction/outputs/validation/public-appkit-click-cold-owned-2026-10-13/RESULT.json)；Live240源码：[事务结果](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-overlay-display-240pt-proposal/candidate-transaction-live240/RESULT.json)。

---

## 2026-10-13 · 当前 F05：新构造实际投递已验，默认接收链仍待定位

- 显式 `background_appkit_experimental` 已完成 source375 四相编译0/0/0/0、同输入语义1/0/1/0，九工程门禁与稳定签名 Agent 部署。生产 Agent `6fd84a6d…c3f2f`／MCP `c778a450…abc50` 保持；不把源码、构造或 receipt 当后台悬停完成。
- 直接启动 PID54533 的首样本 active/key/frontmost=true，后转后台；该轮实际 factory 请求0，attach 为 catalog_expired。57对 App/Window MouseMoved 来源未归属，不能计为新构造成功或失败；该结束 allocation 不重开。
- 新普通 APPL 经 LaunchServices `open -g -n -W` 启动 PID75243／CG47488，所有实际样本 regular0/inactive/nonkey。三个 NEW public-post 构造 move 均实际进入／返回／终止／释放，独立 App/Window 各3；中点 window[50,372] 命中 hover_zone，但 View move/enter/exit/tooltip 全0，截图无高亮。仅说明该 fixture／条件下 constructor-only 不足，不断言真后台悬停普遍不可能；不复制旧请求、不加 foreground/warp/primer。
- 自有 AXclose1已清理，source closed／PID消失；`open -W` exit0 不等于非子进程 receiver exit0（后者 unknown）。未知外部 Codex config hash 漂移单独保留，当前 as-time 保护快照11旧项稳定，不覆盖用户配置。
- 本候选只增加 default NSButton 的被动 `mouseMoved:` sink oracle：自身 selector/borrow-skips/no-UI/other-button 与 App/Window 分家，借用释放后原 superclass 恰一次，不校准 firstResponder、不改 tracking/hover/input sequence。新增 override 可能有 observer effect，必须用新独立 fixture binary／NEW 请求验证；纯模型与 schema 编译不是原生 callback。
- 本候选源码四相／九门禁结果写入事务实际 ledger；此段不预称它们通过。整计划 F01–F16、真实后台 Chrome 消费、hover/拖拽／多窗口／Live／性能与简明输出继续，不用诊断替代产品实现、不需休息用户配合。

实际上一状态：[same4 原生终态](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/cold-default-hover-entry-exit-after-f16/FINAL_F05_LS_NATIVE_WITH_OUTER_COMMAND_ROLE_REOPEN.json)；被动 observer 的新 native 回调仍未验收。

---

> 最新 R102：fixture-only显式first-mouse=false已实现；真实编译/匹配CLI1→0、6纯策略测试、ROOT9门禁全通过。真实NO策略窗口/scoped回滚待验，Chrome后台与完整目标尚未完成。

> 最新 R101：独立冷DEFAULT校准窗口0→1、Application/Window各2回调、inactive/keyfalse/前台不变。与R100一样成功，无证据认为新factory优于default，Chrome后台兼容仍待修复。

> 最新 R100：校准客户端冷后台新factory点击0→1；Application/Window均收完整pair；app_active/window_key保持false，前台tuple不变。Chrome后台未证明修复。无人工配合，源代码372未变。


> 最新 R99 实机：冷前台新factory 0→1（完整DOM三事件）；暖后台1→1（新增DOM0）；Receiver键盘焦点保留。本轮不是Chrome后台修复完成；10mutation全部终止/释放且不可重放；三个独立测试进程已清理。完整F01–F16目标继续。

## 2026-10-13 · 当前 R98：原证书Agent实部署，权限保留，Native新路径待验

- Agent-only实际部署0，新PID65656/8339beba、签名8841045；loadedMCP fresh read同instance/同域/unfenced、权限四true/requests_permissionfalse。排他内两次48原durable检查全terminal/released/no pending/uncertainty，不声称全HID空闲；不替证书/配对/私钥、不重置TCC、不重启Host或其他adapter。MCP binary仍fe135旧版，typed新enum尚未安装。
- 372源码/251管理路径及same4role真实pure/cumulative1/0/1/0、compile0×4、原248baseline与新增ABSENT恢复已验。R98ROOT9门禁0、874/0/11保持；本次仅补部署文档，不重编译/重放input/重部署。
- 新NSEvent模式尚未Native输入，不声称Chrome后台通过。后续R99自有窗口cold-FG正对照→warm-BG/custody；Chrome155.0.8059.40版本新绑定，不借R96.39单因子。Live小窗/隐藏关闭保持，休息用户无需配合；完整F01–F16不封版。
- [部署补记与实施报告](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r98-appkit-click-constructor.md)。

---

## 2026-10-13 · 当前 R98：独立AppKit构造已实现，真实ROOT九门禁通过

- 新显式 `background_skylight_appkit_experimental`／独立pointer_click能力；public NSEvent factory→真正CGEventCreateCopy，同Private source/point/clock，复用旧private投递与pairguard。无激活/Command/primer/fallback；旧默认/旧private不改，不把构造拒绝当客户端吞事件。
- 固定publicAPI同JSON：BASELINE compile0/semantic1→MODIFIED compile0/semantic0；七旧file＋一新helper实ROOT修改，372 frozen。九门禁本轮全0，workspace874/0/11、browser12、receiver89另记；非借copy预检／R97门禁。
- R97同4role纯输出/累计1/0/1/0已实完成，原246→248守恒，scope shell错误1/纠正0保留。R98继续同4role原248＋helper/2report ABSENT；实际rollback/reapply仅以独立RESULT／VERIFICATION／finalreopen为准。
- Agent/MCP未部署、无新GUI/截图，不声称Chrome后台通过或Host typed schema刷新；旧Host generic兼容还需实际验。v4告警101/Win完整MCPSDK101保留，v5Rust-only0不等于Windows设备成功。
- 休息用户无需配合，Live已小型化/隐藏关闭验收沿用；R96暖态BG负例、原请求清理保持。下一步稳定证书部署→自有窗口新factory正/BG/键盘归属；完整F01–F16与性能/可读性继续。
- [实际报告](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r98-appkit-click-constructor.md)。

---

## 2026-10-13 · 当前 R97：统一前台字段，ROOT九门禁通过，部署待验

- `NativeMac::focus_exact_window/foreground_observed` 仅补 `activation.foreground=now`，与after同一次采样；already_foreground/native0、before/after、false目标标志、guard/no-replay保持。
- 同输入编译源码输出BASELINE1→MODIFIED0；本轮ROOT九门禁全0，workspace867/0/11，browser12、receiver89另记。371源码仅activation45850→98eed变化；Agent/MCP未部署、无GUI输入，不声称新字段已加载或后台修复。
- 旧checkpoint check-only冻结不符实际1保留，改R97 modified freeze核验0，未重播候选/Cargo/GUI。累计246原baseline不改，2报告ABSENT；回滚/reapply终态以独立RESULT／VERIFICATION／finalreopen为准，不预称通过。
- R96暖态后台counter2→2仍负例；NSEvent独立候选专测过但Clippy101，先修不部署。Live已小型化验收，休息用户无需配合，完整F01–F16仍推进。
- [实际报告](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r97-focus-observation-field.md)。

---

## 2026-10-13 · 当前 R96：私有暖态前台可消费，暖态后台仍无效果

- 同独立Chrome/CG47016与点[1929.5,321]：default前台counter0→1／document down-up-click各1；随后private前台1→2／各再1，DOM与AX独立确认。receipt仍goal_verified=false，returned不是goal。
- default令activeElement空→counter，private是暖态第二次点击，不是cold-private-first或完全唯一因子结论；无额外hover／primer／refocus。转后台再private：counter2→2、三项新增0、documentFocusedfalse，后台缺口未修复。
- Receiver键盘r96WXYZ→r96WXY→r96WX，无补focus；50ms采样仅两setup变化不作物理连续证明。81 raw调用／12原request终态、释放、无pending/uncertainty/no-replay；精确close/detach后Chrome/Receiver0、oracle-15、ownedPID消失，用户896/907/71613仍活跃。
- 保留already_foreground/native0被旧operator误判的错误，未重发focus；原desktop五字段guard仅补work controller。371源、R95sourcecontract1/0/1/0/check-only0×4及九实际门禁复用不重复Cargo；生产Agent/MCP、12protected hashes、四权限不变，无人工配合／Host重启。
- [实际报告](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r96-private-foreground-and-warm-background.md) 按01→05列真实截图。同4角色扩展终态以独立RESULT／固定VERIFICATION／finalreopen为准，不预称完成；244原基线保持，完整F01–F16继续，下一步不能把本轮暖态前台成功泛化成后台修复。

---

## 2026-10-13 · 当前 R95：Chrome document 接收诊断与清理完成，后台缺口保留

- 被动 fixture 增加 document down/up/move 捕获及分家计数；源码 contract1→0、check-only0→0、候选九门禁实际全0。不是生产后台输入修复；Agent/MCP、默认路由、证书／权限不改。
- Chrome 后台 private pair→move→新 pair 后 document 三项与 counter 均0；明确前台正对照 down1/up1/move1/click1、counter0→1。Receiver键盘 `r95ABCD→r95ABC→r95AB`，private前后无补focus；不能把returned／isTrusted当广泛后台成功或物理人工证明。
- 初focus错误 `lease_required` 和后续后台 default counter0保留，改exactChrome lease＋新ID才通过前台；102原调用完整保存、16原request终态／释放／no-replay。精确关闭／detach，Receiver/Chrome exit0、oracle SIGTERM=-15、ownedPID消失；用户896/907/71613仍活跃，文件保存限制／FileNotFound1只补存旧raw bytes，无输入重放。
- [实际报告](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r95-chrome-document-reception.md) 包含01→01b→02→03真实截图。同四角色 source-copy proof终态仅由独立 RESULT／VERIFICATION／final reopen陈述，不预称通过；242原始基线继续保持。完整 F01–F16未封版，Chrome后台仍待实现，Live／R94已验成果沿用，无需休息中的用户配合。

---

## 2026-10-13 · 当前 R94：默认输出精简实测与 MCP-only 部署完成

- `compact_snapshot_diagnostics` / `consistency.ax_coverage_after_ref=/coverage` 只替换精确重复；动作、全ID、坐标、关键状态、unknown/限制、完整缓存和原图不删。可选未完成operation保留inline；原timing规则保持。
- 七unit同输入副本实测101→0→rollback101→reapply0，4/3fail→7/0fail；二进制同固定EXPECT1亦101/0/101/0、旧5204 SHA恢复。副本缺bootstrap编译101已按未修改依赖闭包纠正，原literal错误保留，未重播完成项/GUI。
- 真实MCP＋合成mTLS场景6×2：默认content/structured各净500B、wire净1040B；一张固定PNG原文、完整cache/JSON/hash与无新增deviceRPC已验。非native画质、CPU、耗时或token收益。旧443B／5.322%模型另记不混用。
- 新371source九门禁全0、workspace867/0/11。MCPonly实际原子部署fe13586…，fresh42唯一tools／all schemas不变、四权限仍true、Agent88136/d9ecca19及11protectedhash保留；不重启Agent/Host/其他adapter、不替证书/配对。当前Host旧inode不冒称刷新，不要求用户重启。
- Live沿用max280×300pt／两28pt隐藏恢复与关闭控件、源细节不降；无需休息中的用户人工配合。R92AppKit单击/前台键盘保留已验，Chrome后台counter0缺口仍在，继续真实document接收与完整F01–F16。R93两localcommits尚未在本段写入时推送，R92远端CI成功不冒用于新head。

报告：`/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r94-snapshot-metadata-compaction.md`。同四角色与原基线继续追加，实际最终copy/hash回读以checkpoint和VERIFICATION为准。

---

## 2026-10-13 · 当前 R94：MCP 默认 snapshot 去重已实现，七项保护回归通过

- `compact_snapshot_diagnostics` 仅将成功且已留完整原件的 `consistency.ax_coverage_after` 精确重复体替换为 `/coverage` 引用；坐标、actions、全 ID、coverage false/null/限制、未知字段与图片保留。完整 `computer.result` 原件和 hash 保留，不再 RPC 或重放输入。
- 形状／缓存引用缺失、不同 coverage、已有 ref、错误、显式 timings 不去重；可选 operation 非终态／未释放／pending／不确定保留 inline coverage。原默认 timing 规则不变，不冒称不确定 snapshot 全原件展示。
- 最初同六专测101→0，Clippy `nonminimal_bool` 实际101已保留并等价修正；新增保护后实际 Clippy／fmt／七专测均0。完整工作区、同四角色回滚与新 MCP 进程／部署的当前结果继续写入追加 ledger，不拿专测代替完整验收。
- 六个旧 Chrome 场景的净443B／median约5.322%是重新序列化反事实模型，不是实测 token／CPU／native capture加速。短 ID 尚未实现，严格多窗/frame契约继续；当前Host旧MCP inode不冒称刷新。
- R93独立事件内存校准、R92AppKit后台消费／前台键盘保留和publicPR1 exact-head CI成功全部沿用；Chrome后台counter仍0，继续真实document事件捕获。Live已缩至280×300pt上限、两28pt按钮，不降源图，不需休息中的用户配合。完整F01–F16未封版。

报告：`/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r94-snapshot-metadata-compaction.md`；四角色原路径及原基线保持，证据延伸而非替换。

---

## 2026-10-13 · 当前 R93：无输入坐标校准完成，生产投递不改

- 新增显式 `CGEventCreateCopy` 内存诊断：两原件＋六副本同时存活且八指针互异；每变体前后及最终原 Quartz／受保护字段保持。原版无example exit101，修改后exit0，五专测／fmt／Clippy通过；9工作区门禁全0。
- 三种setter参数的公开NSEvent读回在合成window91234567下均[3186,365]、timestamp0；未post、GUI、截图、移动光标、激活或请求权限。**此构造证据不解释Chrome，不证明screen/local生产规则**；R92实收[150,252]/[126,54]保持正确，生产Agent/MCP不改、不部署诊断example。
- 先前浅retain-clone提案在执行前审计阻止；已改为真正CreateCopy与初始坐标／原件字段强guard，原错误材料保留。无需用户配合。
- R92已经3commit推送publicPR1、精确head6a4360da的Mac／Windows CI success；859/0/11回归、AppKit后台单击与前台键盘接收保留已验，Chrome后台counter仍0，原19请求终态／释放／no-replay、专用窗口清理均沿用，不重复完成项。
- 下一实际客户端实验补document mouse down/up/move观察，再验单变量move＋pair；并独立推进MCP默认输出去重（6实际样本净443B／约5.32%的反事实模型，尚未实现）和严格短ID契约。完整F01–F16仍未封版。

报告：`/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r93-window-location-memory.md`。同四角色累计原基线保留；实际复制／回滚结果以当前checkpoint及 `VERIFICATION.txt` 为准。

---

## 2026-10-13 · 当前 R92：实验后台点击已实现部署，原生接收与前台键盘保留已验

- 新增显式 `ClickDeliveryOptions` / `background_skylight_experimental` 单左键 down/up；原默认投递不变。严格 JSON、独立点击能力检查、同 PID/窗口/点/几何、共享 lease、durable no-replay、配对释放均保留；不自动激活、不 primer、不改 field58、不做 fallback。
- 最终签名 Agent **88136 / d9ecca19** 已部署，hash `41407f43…`；普通 fixed attachment 漏发布点击能力已在实际部署后发现并修复。四项权限、原证书、配对/config/profile均未替换，不需要用户授权或重启。MCP typed field 也已原子部署（SHA `5204c6…`），fresh stdio 的 optional strict delivery/default schema 与42工具已验，Agent未重启；本任务仍用已加载的 generic `computer.act` 做实机，不冒称 Host 已刷新 schema。
- **专用 AppKit 真后台点击通过**：Receiver98840 inactive/keyfalse、Chrome50648前台；Application2 / Window2 / canvas down1 up1 / click_without_drag1。Quartz[3186,804]→AppKit window[150,252]→view[126,54]正确，不把窗口局部坐标笼统归为 bug。
- **前台键盘接收权保留通过**：Receiver2明确前台，ASCII `RWI_R92_AB`；系统 backspace→`RWI_R92_A`；对后台 ChromeB 一次新 private 请求之后，不补 focus、不再点字段，系统 backspace→`RWI_R92_`，delegate changes1→2→3、key及前台98840仍在。Receiver1旧轮因自身寿命到期未完成后键，不算 private 投递抢焦点。
- **Chrome 后台消费仍未通过**：默认A、实验A/B counter均0→0，DOM未见click；returned不是goal。它的限制不能泛化为AppKit失败，也不能直接套用上游含focus/primer/field58/fallback的多变量配方。
- 9门禁实际exit0，workspace **859 passed / 0 failed / 11 ignored / 43 suites**；receiver89、browser oracle9另记。最初架构667>600、初部署 guard缺构建hash、attachment能力缺失及操作命令错误全部保留；拆分请求解析模块，没有抬高架构阈值。
- 19原始请求全部terminal/released/no-replay；Receiver与A/B已由loaded MCP精确Close，独立发现0窗并detach。Receiver2/Chrome退出0，oracle受限SIGTERM=-15（wrapper241），port58421无listener。用户Chrome907、Arc896及另任务应用71613不操作、不终止。
- Live延续 **280×300pt上限、原280×269pt、两枚28pt隐藏/恢复与关闭控件**；R92安装保留同源码，采集细节不降，不要求休息中的用户切窗、展开或重启。R89 BG→FG原生DnD、R91前台A/B/C普通/隐私多窗结果保留，不反复重测完成项。

报告：`/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r92-background-click.md`；四角色沿用原绝对路径；实际复制重构／回滚结果以同一 `VERIFICATION.txt` 与当前checkpoint回读为准。下一项是无输入的screen/local window-location内存校准，再按独立证据继续Chrome接收、冷hover及完整F01–F16，不作全功能封版。

---

## 2026-10-13 · 当前 R91：前台真实浏览器修复完成，后台消费缺口继续

- RWI实际Chrome155独立profile普通A/B／隐私C同PID多窗：counter各0→1，文本R91-A-你好／R91-B／R91-C，A Left caret8→7，C scroll0→240；C精确关闭A/B保留，旧C引用window_missing零dispatch；同PID被遮挡A仍拒绝。旧stale_reference及首strict候选ax_hit_not_stable均留档，不冒称所有重试成功。
- 最小native修复只等价原AXButton与无action的同window/provider/geometry StaticText后代，真实有限祖先链；原对象、点、visibility/focus/modal/user-yield/no-replay都保留。snapshot单遍；精确重验证有限采样/perproxy有限timeout（120ms软预算，非硬抢占）。
- 签名最终Agent11922／9f1a58be已实部署，installed a9be7414…，当前loaded MCP复核同instance、unfenced；四权限和证书／配对/profile不变，MCP未替换、不需重启。9门禁0、workspace828/0/11/43，example oracle9／receiver89另记。
- **真正后台仍失败**：Codex前台时click counter1→1、type -BG值仍原文；DOM至少收到trusted G，flagsfalse/docFocusedfalse，却无编辑。returned不是goal；前台tuple未变不是完整key-window接收权证明。原35请求terminal/released/no pending/no uncertainty/replay_allowedfalse，绝不重放。
- 5次真实snapshot caller median267ms／adapter245ms／native capture115ms；text9699–9701B、PNG235181B分计。非受控前后benchmark／CPU／token数／语言优势。
- Live延续R73已验max280×300pt（当时280×269），两枚28pt按钮实现隐藏/恢复toggle＋关闭；源图分辨率不降。R91没有重新声称人眼见证，不要求休息中的用户人工配合。R89原生BG→FG DnD已完成，旧R88失败保留但从current priority移除。
- 自有Chrome退出0／oracle143、3target detach，用户907/896出生未变。R92实际candidate与3offline baseline已启动并返回0；新private click route尚未实现/部署/实机接受。继续coldhover、真实BG键盘消费、hidden/minimized/provider/lost-release/performance全矩阵，不作整计划封版。

报告：`/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r91-browser-compatibility.md`。同四角色已扩展至226路径，实际copy patch/rollback全部原hash/缺席恢复；FINAL_REOPEN_R91保留回读结果；不回滚生产或重放GUI。

## 2026-10-11 · R45：执行中系统切窗的自主测试程序（尚未验完）

上一轮head f175181的实际CI38119325985已回读：Mac与Windows均success，不把这个结果冒用于下述新源码。

- 添加默认关闭的两自有fixture固定Command+Tab actor：只由实际后台canvas down武装一次common-mode timer；绑定peer PID、同UID内核出生时间、bundle与精确CG窗口bounds/title/观测layer；使用现有post/listen授权，未知HID/持键/前台变化时不继续down，异常时只尝试自身配对up。无权限请求、激活fallback、输入重放或新后端bridge。`--check-only`只验证配置、不创建目录/GUI/输入。
- 首编译E0624/101保留，finite仅对同fixture模块开放后通过。初8项actor测试0、后新增kernel-birth用例9项0；原53项receiver保留。首次实机发现直接启动.app的NSRunningApplication.launchDate为nil，改用与RWI绑定同类proc_pidinfo原生birth/UID严格检查，而非PID-only。
- 第二次实机发现旧layer0筛选错过显式peer窗口，改为精确CGID/PID选择并固定实际观测layer；不猜layer数值。曾经“setLevel”搜索无匹配exit1使&&后的首patch未执行，已更换命令纠正，不能把该次记录算已修改。
- 最终90/91原生启动，actor已有post/listen/screen三项权限、绑定初始化error=null。但loaded RWI准备focus90时user_active/HIDrecent拒绝于dispatch之前；未发Command+Tab、未跑拖拽，不能计为系统切窗成功，不用别的通道绕过，不要求用户配合。
- 86–91每个实际process终止0：87具名Close一次、其他受限/超时者由显式寿命timer关闭；无快捷键或down输入，actor post_calls0。90/91已detach，其他应用未发送输入。
- 同输入配置检查BASELINE1（旧版不认识check-only）→MODIFIED0（JSON明确no GUI/input/native binding）→独立copy executable ROLLBACK1并恢复原binary hash→REAPPLIED0。四源码hash与新增module缺席状态回滚恢复，仅独立copy，生产不回滚。此结果不是快捷键/Host验收。

最终11项工程命令全部0：fmt apply/check、workspace736/0/11/42、all-target/all-featureClippy、receiver build/62tests、UI7、MCP/Agent release、architecture0/原12debt、10正负例。9项actor含在62 receiver中，不加进默认workspace736。Agent/MCP安装、配对与证书不变；该fixture候选尚未因本轮对话而提交，不把配置probe/绿色源码测试当实机完成。正式Live强任务绑定、真实人类来源、完整窗口族和F01–F16缺口保持原范围。

## 2026-10-11 · R44：无人配合验收与 Live 预加载声明

- 延续原生320点浮层和隐藏/恢复/关闭证据；不改变capture2048，不宣称逐像素复制官方Computer Use。官方插件reference允许资源在加载前声明 `openai/ui.availableDisplayModes`；本轮为控制组件声明fullscreen-only（不是把原生视频浮层放大），initialize同样声明，资源cache key升级v2，v1保持可读。closed-network CSP、实际DOM可见性门禁、单次不重放关闭、presence TTL均保留。参考：https://developers.openai.com/plugins/reference 。
- 首工作区回归实际101：集成test仍期望v1 catalog；修正为v2并新增v1内容/安全metadata相同断言，未删除权限负例。之后八门禁均0：fmt、workspace736/0/11/42、全target/featureClippy、receiver build/53tests、UI7、MCP/Agent release。错误的`--lib`调用101亦保留，并改为真实bin test。
- 实际MCP进程同输入initialize+read v1：BASELINE探针1（未声明模式，server0）→MODIFIED0（资源及组件均fullscreen，server0）→独立copy可执行ROLLBACK1（恢复原binary SHA，server0）→REAPPLIED0；四源码hash亦回滚恢复，生产没有回滚。
- 新MCP二进制5cf842…已原子部署；配对/profile/cert/key等7文件hash不变，Agent25946未重启，也未杀其他会话的六个adapter。安装路径启动的真实新进程协议验收0。现有Host资源列表仍v1，**不冒称本任务已刷新、正式组件挂载或强任务绑定成功**；不请休息中的用户重启/展开。
- 专用84/85仅在virtual4：RWI显式focus85→84，系统前台元组独立回读；Computer Use在84发一次super+Tab后只把应用内焦点Colors→Fonts，原生前台仍84。该调用不等于系统Command+Tab，不能充当执行中切窗/真实人类来源的验收。
- RWI对后台85一次5秒拖拽返回，独立receiver收到1down/77move/1up、completed1、orphan0；当时系统前台为另一个应用，未因这次拖拽切到85。实际截图前后空白→蓝线，不把receipt当应用效果或把77强称79。没有操作游戏/已有文档输入。
- 85具名Close window一次AXPress，process0/closed/lifetime expiry0。84此后系统Window sharing控件替代交通灯；RWI与CUA都观察不到Close，缺失不等于RWI漏名。清理用途的显式focus84遇到recent/unknown HID `user_active`，dispatch前拒绝；不禁用yield、不重放、不用其他通道绕过。84随后由600s硬寿命关闭，实际process0/lifetime_close_requests1；这不计为RWI关闭控件成功。两个自有PID均已独立discover0窗并detach，其他应用不动。没有让用户配合，也没有伪造物理人类证据。

完整后台/前台矩阵、formal Host强任务绑定、foreign-PID窗口族、hidden/minimized/offscreen及系统跨应用DnD仍按原计划partial/unsupported保留。用户现在无需配合；源码/UI协议通过不等同整计划封版。

## 2026-10-11 · 当前：macOS／Windows 真实 CI 全部通过

已确认源码head `e0afa0f2dbfb4f0b5685d8bc68be77dcc6cc08ab` 的 [真实CI](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38117287848)：macOS与Windows两项job均success，Format、默认tests、all-feature compile/lint、architecture、architecture负例全部完成0。此前7次实际失败、监听unexpected EOF及每次最小修正都保留，未移除测试/改SHA/放宽规则。当前本机Rust736/0/11/42、独立selector4、architecture10；各层范围分开，不把CI等同native GUI。下面旧“pending”段落为历史步骤，已由这次实际结果替代。

本记录只补充文档，不修改已验源码/fixture/profile/安装组件。320点宽原生Live、隐藏/恢复/关闭与具名系统窗口按钮的已观察结果保留；formal Host渲染／强任务绑定、真实人工来源、其他native窗口状态和future矩阵仍有未验收项，不作整计划封版。用户不需要现在切窗/展开/授权/重启。

## 2026-10-11 · R43：Windows 工程检查显式 UTF‑8

第七次真实远程 run [38116812011](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38116812011)：Mac全部成功；Windows默认tests及all-feature compile/lint均成功，随后architecture检查按系统CP1252默认编码读取UTF‑8 Rust源码，在0x9d处UnicodeDecodeError。该阶段不是Rust编译/GUI失败。

只对workspace/package Cargo.toml、Rust源码、rules JSON四处read_text显式 `encoding="utf-8"`。本机以CP1252默认decoder shim跑真实完整architecture CLI，baseline同codec/0x9d错误，modified0；独立copy可执行rollback原2hash→1→reapply0。原rules/阈值/12debt不变；不忽略、不替换非法字节。新增中文/emoji源码与manifest跨ANSI默认正例、非法UTF‑8仍拒绝负例，architecture10tests0（原8保留），真实audit0/12debt。

Rust源码、固定fixture原字节及本机运行Agent/MCP未改，R42已完成fmt/workspace736/all-target-all-featureClippy三门禁按相同源码保留，不冒称这次重跑。没有把UTF‑8 shim当Windows原生job；新head仍需真实CI。仍不把工程检查通过当Live Host强任务绑定/完整native矩阵通过，用户无需配合。

## 2026-10-11 · R42：旧 Windows 诊断 CLI 接上严格进程出生校验

第六次真实远程 run [38116056021](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38116056021)：Mac成功，Windows默认unit tests已通过（R41证据换行问题消失）；all-feature compile实际暴露旧rwi-native-agent引用不存在的 `rwi_windows::process_inventory::identity`。

没有新造一个宽泛PID查询/后端bridge或退回当前进程；使用已经实现的 `agent_binding::inspect_process(pid, expected_created)`，要求 `--inspect-process PID CREATION_FILETIME`，正数/整数/原生宽度严格解析，PID-only与错误模式不fallback。现有API保留handle并检查birth、alive、image、token/privilege前后相同；只读，无launch/input/权限变更。源码搜索没有旧命令消费者，usage已一并补齐。

真实Windows rustc对当前源码call expression、真实rwi-windows metadata执行同输入BASELINE1→MODIFIED0→独立copy可执行ROLLBACK1/hash恢复→REAPPLIED0。首probe少了host proc-macro依赖目录的E0463保留；校正-L后真正复现remote E0433，而非把任意失败当baseline。此probe不等于完整Windows native-link build/API执行或GUI验收。新增selector4tests0；fresh fmt/workspace test/all-feature all-targetClippy三强制门禁0、workspace736/0/11/42；不把额外4tests冒加到默认workspace总数。其他未改源码的R40证据保留，新head必须真实CI。Mac Agent/MCP、CA/profile/授权不动，无人工配合或旧输入重放。

## 2026-10-11 · R41：固定证据原始字节跨平台 checkout

第五次真实远程 run [38115460661](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38115460661) 的 Mac job 成功；Windows进入unit tests（此前编译错误已消失），rwi-windows91passed/7failed。7项均在固定r5证据PREFLIGHT原字节SHA处失败，实际eaf690…而expected76c36b…。

本机用隔离Git index/worktree、真实 `core.autocrlf=true checkout-index` 精确复现同一eaf690…，而仓库blob/source的SHA仍为76c36b…。新增 `.gitattributes` 只为 `r5-preflight.json` 与 `r5-launch-grant.json` 设 `-text`，保证checkout原始字节。两份JSON、原SHA断言、7项安全负例都未改；不做运行时/测试内换行归一化、不接受另一SHA、不跳过测试。

同命令Git检查BASELINE1→MODIFIED0→独立copy可执行ROLLBACK1（恢复.gitattributes原本不存在）→REAPPLIED0；两fixture原hash始终一致。新的fmt/workspace test/all-target all-featureClippy三强制门禁0、workspace736/0/11/42；R40另外五项源码未变的已完成门禁保留，不虚构重跑。此前Windows package Clippy0仍仅compile/lint范围，不冒称Windows GUI或整任务完成。原生Agent/MCP、CA/profile/权限均不动；新head仍需真实remote CI，用户无需配合。

## 2026-10-11 · R40：实际 Windows 编译分支补齐

第四次真实远程 run [38114544302](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38114544302) 的 Mac job 成功，Windows实际报4处 `crate::input_trajectory` 找不到。watch 曾因 GitHub API unexpected EOF 返回1；之后 run readback确认failure、failed-log取回0，区分网络监听错误与真实Windows编译错误。

本机Windows target同命令复现101；四处引用改为已有 `rwi_core::input_trajectory`。再次编译实际暴露UIA Reader漏填共享Element的role/enabled/actions（E0063），原错误保留。现只复用CachedControlType/CachedIsEnabled读回；role保留literal UIAControlType:id，actions为空表示没有已知pattern，不能从control type猜授权或能力。没有新增UIA调用、改变native gesture执行/lease/no-replay，也没有增加平台依赖。

实际Windows package all-target检查同输入BASELINE101→MODIFIED0→独立copy可执行ROLLBACK101→REAPPLIED0，三原文件hash恢复。本机Windows package all-target/all-feature Clippy严格0；本机完整八门禁0、workspace736/0/11/42、receiver53/UI7、architecture0/既有12debt、负例8tests0。以上不等于Windows GUI、整workspace Windows原生执行或Live Host渲染已通过；仍要新head真实CI。Mac安装Agent/MCP、CA/profile/权限不动，无人工配合或旧GUI重放。

## 2026-10-11 · R39：默认 MCP 构建排除旧 native pipe 诊断工具

第三次真实远程 run [38113659051](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38113659051)：Mac成功，Windows默认测试实际在 `rwi-pipe-client.rs:16` 因未启用的 `rwi_windows` 报 E0433。该CLI属于旧 local-worker诊断，现明确 `required-features=["legacy-local"]`；Windows/MSVC build script只在同一feature开启时给它发linker指令，默认MCP仍保留asInvoker/uiAccess=false。没有把Windows/macOS后端依赖加回默认网关，也没有修改native pipe执行体、丢弃测试或权限校验。

实际Cargo metadata＋编译真实build.rs（Windows/MSVC环境输入）同命令：BASELINE1、MODIFIED0、独立copy可执行ROLLBACK1、REAPPLIED0；两个原hash与新测试路径原本不存在的状态恢复。此项是构建配置/指令验收，不假称Windows链接或GUI。新增Rust回归已通过；修改后八门禁全部0、workspace736/0/11/42、receiver53、UI7、architecture0/既有12debt、负例8tests0。

新源码与安装版的实际独立MCP进程initialize／41工具完整schema、description、resources逐项相等；profile及安装二进制未变。源ad0ce…与安装4a29…不同hash不等于工具语义不同，更不等于本会话Host已刷新。实际协议说明限定“schema支持时才传include_timings”；当前Host缓存的旧泛化说明不是增加参数的依据。仅构建目标修正不部署/重启Agent或Codex，不请用户配合。先前成功的提交保留；本次新head还需真实Mac/Windows CI，不将本机通过代替远程通过。Live正式Host挂载/强任务绑定和其余native矩阵仍如实保留未完成项。

## 2026-10-11 · R38 第二轮 CI 修正：平台例程与 Unix 私有目录

远程 run [38112670187](https://github.com/DestroyedTeam/RealWorldInteraction/actions/runs/38112670187) 的 macOS job 成功，但 Windows 默认 workspace 测试实际又报4个 `coords.rs` 编译错误，未以第一轮 lib.rs 修正冒称全 CI 已通过。现对 coords 的 Apple API main 补 macOS gate，非 macOS 明确返回 unsupported；receiver Store::create 仅 Unix 可变 DirBuilder，保留0700与新建目录语义，不用 lint allow 掩盖 Windows unused_mut。

同一 Windows all-target/all-feature Clippy：BASELINE101、MODIFIED0、独立副本可执行 ROLLBACK101、REAPPLIED0，两文件 baseline hash 精确恢复。修改后本机八门禁全部0、workspace735/0/11/42、receiver53/UI7、architecture0（既有12debt未清除）、负例8tests0。追加的全 workspace Windows cross-Clippy 在本机因 ring C 构建缺少 Windows `assert.h` 实际101；此结果保留，不排除依赖或据此宣称 Windows 原生通过，等待新 head 的真实远程 Windows job。

Mac Agent 不受这两处例程平台编译修正影响，未重启/部署、不请求人工。320点宽 Live 及其已观察隐藏/恢复/关闭证据保留；正式 Host 挂载/强任务绑定仍未验收。重新打开的 [official Computer Use documentation](https://learn.chatgpt.com/docs/computer-use) 未给出浮层精确尺寸/按钮视觉规范，不宣称逐像素复刻。

### R38 本机修正门禁完成，等待新 head 的 Windows CI

三项macOS cfg修正后的完整八门禁均0，workspace735/0/11/42、receiver53/UI7；architecture0/既有12debt、负例8tests0。Windows target cross-check同输入101→0→rollback101→reapply0，原文件hash恢复，仅作用于独立验证归档。没有以本机cross-check代替Windows job执行，也没有部署/重启不受此修改影响的Mac Agent。

## 2026-10-11 · R38：正式 Live 未挂载与 Windows CI 实际错误修正

- 延续而非重做：R36/R37实机与10条已推送commit、PUBLIC仓库/标准PR1均保留。
- 原82启动确实创建了fixture prepared，但之后两个精确PID已不存在（ps exit1、discovery0窗），不虚构原生exit/cause。新83经tracked exec运行；首命令相对state-dir的实际exit1保留，改绝对路径后真实窗口在virtual4后台出现。
- loaded `computer.show_live` 真协商MCP Apps resource_uri、无browser URL；本轮全文结果也已回读。MCP Apps sidepanel列表仍为空、native frames0/hidden，最终duration_expired。仅接受协议/失去presence后的清图，不接受Host渲染或强任务绑定；不绕过Codex原生访问限制、不伪造UI-only事件、不要求人工，也不以兼容浏览器替代这项。
- 83首次只读snapshot AXWindows/-25204（inventory retry也失败）保留；独立新read成功后只发一次具名Close window，originalterminal/resources_released、detach、pointerhidden、process exit0/nonexpiry。没有重放输入。
- 真实GitHub run38111301651（head72bcf2c…）macOS成功、Windows默认workspace测试失败，26个编译错误来自rwi-macos的background、overlay、NativeMacDesktop reexport没有macOS cfg，而FFI与依赖已有平台gate；并非继续把失败归因私有账单。
- 最小产品修正仅在上述三项补 `#[cfg(target_os = "macos")]`。不移除测试、不增加Windows的Apple依赖、不改变Mac输入/权限/lease行为。已用现有Windows target与cached dependencies本机重现baseline101；独立Git验证归档同命令baseline101→modified0→可执行独立copy rollback101→reapply0，原lib.rs hash恢复。本机cross-check不是Windows执行/桌面验收，最终远程Windows job仍需新head实跑。
- 官方UI参考只作为协议事实： https://developers.openai.com/plugins/deploy/troubleshooting 、 https://developers.openai.com/plugins/reference 。文档中的session correlation不是当前任务可见性的证明，不把同MCP连接当active session。

## 2026-10-11 · 标准 PR 已推送，仓库已公开

- 9条合理拆分的commit已正常推送，源码HEAD `8103793c5f4563ecc6b62a95bb5ac92dbc73912a` 与GitHub PR1回读一致；PR为OPEN/MERGEABLE，未merge、未force-push、未tag/release。
- 公开仓库：https://github.com/DestroyedTeam/RealWorldInteraction ；标准PR：https://github.com/DestroyedTeam/RealWorldInteraction/pull/1 。旧截图/历史沿用用户授权；本批只提交269个明确源码/文档路径，不提交raw PNG、运行时数据、本机设置或凭据。
- 当前/README敏感扫描0；包含9条新commit的完整可达历史扫描0。8个独立源码树check均0；当前完整回归735/0/11/42、receiver53/UI7、fmt/Clippy/release门禁0。两处既有文档EOF空行导致的diff-check2及归档遗漏SDK的编译101均保留，修正后通过，不重放先前成功提交或GUI输入。
- R36/R37稳定签名部署与两组实机结果已验证：320×303点浮层、隐藏/恢复/关闭；Close/Minimize/Zoom明确名称及具名关闭；完整signed.app独立copy rollback恢复原hash。用户不需要今晚配合。
- **未封版的剩余项**：实际MCP Apps Host渲染/强任务ID绑定、物理人类来源切窗、foreign-PID窗口族、hidden/minimized/offscreen及系统DnD等继续按partial/unsupported标记；既有12项architecture debt未消失。公开与PR交付不等于所有能力均已验收。

### PR 与开源准备进展（本轮实际回读）

GitHub 已回读 `DestroyedTeam/RealWorldInteraction` 为 PUBLIC；旧截图与历史公开范围沿用用户确认。8个不可变源码Git树（功能基础、MCP两次拆分、Core拆分、macOS拆分、精确窗口/Live窗口族、320点浮层、窗口控件命名）分别离线check编译0。首次验证归档遗漏JavaScript SDK的真实101已保留；修正归档输入后全部通过，未改产品源码或重建Git树。标准PR1仍使用既有分支；提交/推送结果以之后GitHub回读为准。

## 2026-10-11 · R36/R37：自主缩小 Live、补齐窗口控件名

- 用户休息期间不再要求切窗、展开、密码、授权或重启。只操作虚拟屏自有 Receiver80/81 与 RWI 预览。
- `panel_size` 宽度上限360→320点；同输入 Rust 探针360×335.709→320×302.255→可执行独立copy回滚360×335.709→重新应用320×302.255，状态1/0/1/0，原hash精确恢复。capture max_edge2048不变；真实浮层WindowServer读回320×303点、源1320×1104像素。
- 原生隐藏按钮一次AXPress后独立回读hidden/清图；API恢复重新可见；关闭按钮一次AXPress后stopped/requested、worker_done、清图、CG窗口消失。两项self-AX原receipt仍uncertain/-25200，保留且不重放。源窗口未被Live关闭；另行显式关闭Fixture80，exit0/expiry0。兼容页真实挂载，不冒称MCP Apps强任务绑定。
- 发现普通窗口三个交通灯控件name为空。`window_control_name` 仅对空标题/说明且精确AXButton+标准AXSubrole补Close/Minimize/Zoom/Full-screen名称；不覆盖提供者名称，不猜未知role/subrole，不新增AX调用或改变输入权限。Fixture81实际三名称均返回，通过具名Close window单次AXPress，独立closed、exit0/expiry0。
- 两轮八门禁各0；当前workspace735/0/11/42、receiver53/UI7。architecture门禁0，但12项既有debt仍在，未改阈值。R37完整签名.app独立copy baseline/modified/rollback/reapplied同DR均0、全baseline文件map恢复；生产未回滚。
- 两次Agent-only部署复用稳定证书/DR；当前PID25946/instance2c6f4d9d…，TCC四项true/requests_permission=false。CA/profile/config/MCP4a29不变，不需要人工重新授权或Codex重启。
- Apple Panels指导保留轻量浮层与明确动作、不把隐藏混同最小化。公开Computer Use文档没有给出精确像素尺寸/完整按钮视觉规范，不声称逐像素复制。参考：https://developer.apple.com/design/human-interface-guidelines/panels 。
- R35当前五目录/README/完整历史实际敏感扫描均0，无allowlist；标准PR拆分正在以不可变Git树离线验证。源码根未回退、没有新开发副本、没有Raw PNG/runtime/local设置加入提交。完整Host任务绑定、foreign-PID Live族、隐藏/最小化及系统DnD等既有缺口继续明确保留，不作全计划封版。

本轮原始工具PNG（未编辑、不入Git）：
1. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-compact-live/native-320-point-preview.png`
2. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-compact-live/02-named-window-controls.png`

证据：`work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/compact-live-r36/NATIVE_ACCEPTANCE_RESULT_R36.json`、`window-control-labels-r37/NATIVE_ACCEPTANCE_RESULT_R37.json`（本机验证产物，不承诺公共仓库可访问）。

# 完整实施计划：当前状态

## 2026-10-11 · R34：无正别名的慢AX窗口列表只读恢复与共享面板

- 新真实baseline77在后台两次snapshot均AXWindows/-25204，三个别名路径无精确候选；没有发送颜色点击或任何input，独立1320×1104 SCK图无输入授权。fixture正常expiry退出0、sequence2，不能冒称显式close0；错误handler误取elements/错断言sequence0已保留并更正。
- `resolve_window_element_traced` 仅对精确AXWindows只读messaging失败且aliases0，新建独立applicationRef做一次250ms窗口list读取，候选读50ms/遍历budget500ms，必须native type/PID/CGID/role/rect、CFEqual去重、单候选。原错误保留、不放宽geometry、不选第一条、不激活、不重放input。其他拒绝/写操作/正或歧义aliases不走该支路。SDK原文确认timeout只作用该AX对象，不影响相等其他对象；官方web原文需JS/markdown404保留。
- 完整8门禁0、workspace733/0/11/42、receiver53/UI7，architecture0但12debt未消失。稳定签名部署，CA/profile/config/MCP4a29未变、TCC4true/requestsfalse。
- 新78父snapshot用原AXMainWindow路径，**不冒称初始77条件已原样复现**；真实Colors、Fonts两个窗口snapshot确实走新增bounded_exact_AXWindows_read_after_alias_miss，返回各自精确CGID与控件。两者各open_count1，独立虚拟屏；ColorSliders AXPress后原PNG真变为灰阶滑块。Fonts→Typography弹出不同CG窗口落到内建屏；只操作自有窗口，place_window无activation移回virtual4，[1824,24,340,409]与新CGcatalog一致。它们不是AXSheet/没有父文档attached关系，不能据samePID自动合并Live或借图授权另窗。
- 78正常expiry0/1；晚close3次发现process_identity_unknown，未发input，不能计通过。随后新79相同当前candidate明确open两panel、分别AXclose，catalog只剩parent，parent再显式关闭0/expiry0。78/79合计10originals全terminal/released、targets退休、pointer隐藏；不重放旧请求。
- 正式loaded `computer.show_live` 实际协商MCP Apps resource_uri，不依赖Browser页；当前组件未展开（apps.tabs空）、frame0/悬浮层不可见，bounded session最终duration_expired。这里只接受协议和fail-hidden，不接受真实Host渲染/任务切换；不要求人工、不伪造UI-onlypresence、不绕过Codex原生访问限制。
- 同输入source1/0/1/reapply0（代码契约，不是GUI）、完整独立signed.app同DR0/0/0/reapply0；原hash精确恢复，生产不回滚。延展同四角色141/初始97不变，整体goal仍未完、未commit/push/public。

原始PNG按顺序保存（无编辑、不入Git）：
- `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-shared-system-panels/01-baseline77-visual-no-input-authority.png`
- `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-shared-system-panels/02-colors-wheel.png`
- `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-shared-system-panels/03-fonts-panel.png`
- `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-shared-system-panels/04-colors-sliders-actual-change.png`
- `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-shared-system-panels/05-typography-grounded-before-move.png`

证据：`/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/shared-panel-family-r34/NATIVE_ACCEPTANCE_RESULT_R34.json`。


## 2026-10-11 · R32/R33：所属 Sheet 双层 Live 与慢 AX 降压实机闭环

- 不再要求人工切窗/展开/重启。本轮输入只来自已加载 RWI，只操作虚拟屏上的独立 Receiver73/74/75/76和 RWI 自己的预览；未操作游戏、飞书、Chrome已有页面或用户文档。
- `NativeMac::live_visual_capture` 只在 Live 合成经过原生type/PID/CGID/role/geometry及AXParent校验的同提供者所属Sheet；普通capture_visual仍为独立窗口、不给合成画面输入frame。真实PIP图像已同时包含文档和Sheet，Sheet关闭后回到文档；不是仅凭layers元数据。未知/外部PID和其他同PID窗口不自动纳入，partial图不证明不存在。
- R32原生71显式关闭，但输出盘满，真实exit1/ENOSPC保留；只清理本项目再生incremental并在Cargo锁下等清理完成。原清理/编译竞态exit1/101、首轮Clippy101均保留。72模板误追加重复参数，真实exit1；73移除重复参数的新运行exit0。所有旧mutation保留，不重放。
- R32慢AX下Live运行时新动作读取失败；停Live后独立新动作成功。R33用一个worker-local retained exact root，逐帧前后重新校验全部原生事实和所属图，失败inventory恢复有1秒节流，不缓存输入权限/不去除身份或模态检查。完整八门禁0，workspace732pass/0fail/11ignored/42suites；receiver53、UI7。
- R33真实74前台Live运行期间safe0→1，父safe0且模态路径predispatch拒绝；76原生safe1独立回读AppFrontmost=false、parent/sheetWindowKey=false，frontPID69309(own75)，双层Live同时更新。这里不宣称每次回调中有WindowKey记录或连续物理人类切窗。75focus读回already_foreground/native_requests0，并非实际完成机器切换；最初加错include_timings的schema错误已保留。
- 74共663帧、初始root relay1次，复验本作用域下不再逐帧调用应用窗口inventory；176ms、377ms是实测两个capture样本，不外推通用性能/因果或跨应用正确率。双层普通源仍1320×1104，浮层原生360×336/位于内建屏；原420×386→360×336缩小证据沿用R18。
- 原生隐藏/恢复/关闭均实读：隐藏清图；resume重新可见；Close停止requested、worker_done、无pending、清图且WindowServer不存在；不关闭源。Hide/Close的selfAX原receipt仍uncertain/-25200，各仅一次，独立goal成立不改写ACK。74/75/76随后分别显式关闭exit0/expiry0，13originals全terminal/released，8targets退休、两次pointer隐藏。
- R33已部署signedad99426c…/PID61073/bb385d4f…，沿用相同证书DR；CA/profile/config/MCP4a29未换，四项权限true/requests_permission=false。无需人工重新授权或Codex重启。
- 规范调研：Apple浮层参考 https://developer.apple.com/design/human-interface-guidelines/panels （轻量、简短标题、不把隐藏当最小化）；本轮web正文需JS，独立浏览器两次超时，公开doc JSON的证书验证失败亦保留，未禁用TLS校验。OpenAI官方 https://learn.chatgpt.com/docs/computer-use 已实际打开，未给出Live具体像素尺寸/按钮样式，所以不虚构逐像素对齐。只保留本机真正见到的两个AX按钮：隐藏预览/关闭预览。
- 当前F12仍partial：不同PID系统窗口族、多个源层级、MCP Apps真实渲染及强Host任务ID绑定尚未整体接受；public own-task navigation只返回navigated/queued，不当实际渲染证明，也不绕过Codex原生访问限制。F13真实DnD、F14独立浏览器生命周期及完整A01–A07/F01–F16继续保留，未commit/push/public。

时间顺序真实原PNG（未编辑/不入Git）：
1. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-owned-sheet-family/01-parent-baseline.png`：独立父窗口。
2. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-owned-sheet-family/02-owned-sheet-safe0.png`、`/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-owned-sheet-family/03-exact-parent-excludes-sheet.png`：所属Sheet及单窗截图边界。
3. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-owned-sheet-family/04-owned-sheet-safe1.png`：原生Sheet计数1。
4. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-owned-sheet-family/05-native-live-parent-and-sheet.png`：R33真实PIP双层。
5. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-owned-sheet-family/06-native-live-sheet-removed.png`：关闭Sheet后PIP只有文档。
6. `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-owned-sheet-family/07-true-background-live-and-sheet.png`：真正后台Sheet计数1、两个原生预览按钮。

所有脚本、原stdout/stderr、exit、hash及同输入rollback进入原四角色（延展至141条，初始97 baseline值不变），不新建产品开发副本。原证据索引：/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-owner-pressure-r33/NATIVE_ACCEPTANCE_RESULT_R33.json


## 2026-10-11 · 当前 R27/R28/R29：核心与原生职责拆分、稳定签名部署及后台/模态实机复验

- 当前：同一RWI根 / Core197、macOS159 focused通过；当前Rust全workspace722/0/11/42、fmt、all-target/all-featureClippy、receiver51、UI7、MCP/Agent release八项0 / 继续AXWindows偶发失败、前台干扰/Live窗口族及完整A01–A07/F01–F16，不作整计划封版。
- R27按原Body拆Engine lifecycle/observation/mutation、普通与红点视觉锚点/测试；R28按原Body拆desktop/native Backend、Live worker/panel、AX窗口/模态/纯几何/测试。10个责任超限消除，未调整600或既有ceiling；只修模块移动后的private访问/附着doc/test import，实际101/1错误及改正命令全部保留。两轮大小/责任同输入1→0→可执行独立copy rollback原5hash/新10或7路径消失→1→reapply0，不当GUI效果证明。
- 真实cargo tree默认MCP没有macOS/Windows/Agent/pointer平台包；pointer生产仅serde、imaging仅dev。旧baseline漏了已经存在的纯呈现pointer包，先保留3项失败再登记精确Mac/Windows→pointer及成员，增加外部/optional/target/build/alias/本包build-script拒绝门禁；8个工程正/负例0。真实ratchet19→18→13→8→3→0，但仍architecture_complete=false/既有12项debt。其他边与每项文件阈值不变，不是放宽生产输入边界；见ADR0004。
- Agent-only部署沿用已成功R18控制器、同本地证书/DR与CA/profile，cooperative lease排他、全部当前durable资源终态核对、精确旧PID退出、原子交换与回滚保护。实际新PID74849/instance6290541c…、signed02daaea5…；loaded typed RWI已看到新实例，TCC四项仍true/requests_permission=false。安装MCP4a29未换/Host未重启；新compiledMCPad0ce与4a29真实进程41工具initialize/完整schema/说明/resources一致，不冒称新Host formatter。
- Own Receiver66/67只在虚拟4：66后台AXSafe0→1、App inactive/keyfalse；随后原5sdrag在AXWindows/-25204读取阶段拒绝，原生down/move/up全0、原IDquery终态保留/no replay。独立同窗SCK1320×1104成功，无frame/inputauthority，不能以图像授权输入。错误不归咎本次pure move，R19已有同类证据。
- 67新的独立1s蓝线任务实收down1/move16/up1，18个回调AppActive=false/key=false/systemFrontmost=false，完整蓝线与callback位置/配对事件号确认，无orphan/无重放；不等于66的错误已修、所有framework皆支持后台。
- 67真实document sheet：open1、父旧Safe proposal因blocked/context变化0dispatch拒绝；独立CG37253 child初始0→AXSafe1→close1、visible/attached false，父Safe仍0。两own primary使用fresh observed AX close显式关闭/exit0/非timer expiry，3detach、pointerhidden，11原request全部terminal/released/no pending/replayfalse。
- Foreground新实测未通过：一项oldref stale前置拒绝；一次全新snapshot/ref/tuple仍因近期HID输入user_active拒绝。只证明退让/0dispatch，不证明人类来源、不能删除yield或借ComputerUse绕过。R14/R19/R21原成功状态与系统shortcut证据保留；本轮没有Live start或physical human/执行中CmdTab正例。
- 按实际时间顺序保留6张原PNG：baseline、66Safe1、66AX失效后的只读SCK、67后台蓝线、sheet0、sheet1；未把appkit底左frame113与CG顶左frame504当窗口移动，输入采用snapshot显式0.5仿射映射。源截图均own fixture，无用户应用或主屏截图。
- 原97 baseline逐项保留，新增17生成模块及工程规则/ADR扩展同四角色137条目。累计default rollback/patch/reapply/hash/parse/reopen继续核验；R30只准备精确AXFocusedWindow/MainWindow读取候选（严格type/PID/CGID/role/rect），未产品写入/未native验证、不作已修复陈述。用户无需配合。Repo仍无新commit/push/public，PR/发布目标不缩水。


## 2026-10-11 · 当前 R25/R26：MCP 职责拆分与真实协议等价通过，架构剩余13项

- 当前：同一产品根 / R25/R26 纯模块提取已写入，实际41工具的 initialize、完整说明、schema、资源清单与已安装4a29版本逐项一致 / 继续核心与原生架构债务、全部A01–A07/F01–F16；未新部署、提交、推送或开源。
- R25 convenience 2191行 → 188行入口及12个责任文件，全部≤600；原45 focused与2个真正MCP process正/poison测试通过。7门禁0、workspace722/0/11/42、receiver51/UI7。R26把投影测试、整数字符串边界、执行摘要、图像映射和worker测试分开，5个超限文件均≤600；架构检查仍exit1，但实际19→18→13项，未改规则或调高阈值。
- R26全workspace722通过后，Clippy真实因一个重复test-only导入exit101；原记录保留，仅删除重复导入，最终当前MCP110pass/1ignored、all-target/all-feature Clippy、fmt、fixture51、UI7及release均0。保留已完成前两门禁；不宣称在该import删除后又全跑了一次workspace，也不放宽-D warnings。
- 两轮同输入责任/大小契约均BASELINE1→MODIFIED0→可执行独立副本ROLLBACK精确原hash/新增路径消失→1→reapply0；这是大小契约，不是GUI验收。R25真实进程candidate9fcf与安装4a29完全等价；R26最终candidateb44ee同样等价。原输入、租约、窗口/设备身份、诊断、坐标、按钮、分页与no-replay策略保留。
- 原97 baseline逐entry保持、README第98原件和R25新增12不重置；R26首次管理trace原件加5个新增文件，同四角色为116管理路径。累计patch/default rollback/reapply全部hash/absences和原生360尺寸契约继续核验；此前失败的边界/导入/格式命令都保留，不包装成产品原生故障。
- 用户无需再配合。本轮只读loaded RWI仍设备available、仅desktop目标，不发送输入或截图。Live先前R18小浮层360×336/原图1320×1104与隐藏/恢复/关闭证据保留，不把这些纯代码移动说成新的GUI实测。真正Host任务绑定、composite window family和执行中独立系统键盘等未覆盖项仍公开记录。
- 已准备R27核心Engine/像素锚点/测试职责提取runner，只有parse与当前源码hash检查，尚未执行，不计完成。pointer依赖/旧workspace基线须依据ADR0002和真实依赖图评审，不直接修改allowlist骗绿。


## 2026-10-11 · 当前 R23/R24：开源预检有结果，架构门禁真实失败，切窗actor负例保留

- 当前：同一 RWI 根 / Gitleaks全部231提交及当前源码目录0，72初筛逐项排除；SPDX许可证0/2warnings、JS client50pass；README已对齐实际41/42工具、Rust/QuickJS与Native Live / 继续19条架构问题、完整原生验收和PR/多commit，未开源或推送。
- 初筛1741历史blob，128 binary与3 overbudget不做四regex秘密不存在证明。实际Gitleaks默认规则、无baseline/allowlist/忽略注释的全history0；crates/integrations/architecture/tools/docs及README均0。两条只有header的非法PEM测试字符串无密钥正文；70条为Microsoft Learn ask-learn属性名子串，均逐条检查。未读取生产密钥、未调整原GPL-3.0-only；license inventory通过不作法律保证。
- 额外执行真正architecture checker：exit1，19项，不包装成通过。包含convenience2191>600等文件责任边界、旧baseline membership以及pointer依赖规则问题；应评审和重构，不调高阈值骗绿。已准备最大convenience纯模块提取runner，未执行，不计作实现完成。
- R24原本准备“RWI拖拽期间独立系统Cmd+Tab”actor。Computer Use仅选虚拟4自有Receiver64：super+Tab返回但native前台仍64，焦点Colors→Fonts；新Mac literal CMD+TAB报keyNotFound CMD。这些不是全局切窗成功，也不是RWI拖拽故障；未发RWI drag、不试第三种猜测键名、不重放任何RWI请求、不碰Codex native denial/用户应用。
- Computer Use自己的Window sharing菜单实际提供Close Window；只关闭own64，native状态closed/exit0/non-expiry。own65通过RWI fresh observed AX close也closed0；3原RWI请求terminal/released/no pending/replayfalse、2detach/反馈指针hidden。对照PNG按实际调用顺序保存，不把下降采样预览说成native full-original。实际during-input系统keyboard/物理人类覆盖仍未证明；R14/R19原生状态转换与独立全局shortcut结果保留。
- README旧的20/21工具、JS未部署、plugin未安装陈述已更正，明确开发候选、未知范围与全部未完成项；同输入1→0→可执行rollback原READMEhash→1→reapply0。原97 baseline每个entry不变，第一次管理README为新增第98路径，同四角色扩展而不重置原件。


## 2026-10-11 · 已验证阶段 R20/R21：只读截图降级已部署；存活窗口身份、租约边界自主验收

- 当前：同一 RWI 产品根 / workspace **722/0/11/42**、receiver51/UI7、七项门禁0；MCP **4a29eebf…** 已安装 / 继续全 A01–A07/F01–F16、分层延迟与窗口族，非整计划封版。
- 用户休息后不再提人工配合/重启问题。Live 的 R18 原生实测仍有效：同源 **420×386 → 360×336**，面积减少25.39%，捕获1320×1104未缩；隐藏 eye.slash、关闭 xmark、暂停恢复 play，28点命中区域与中文无障碍标签保留。公开资料参照不等于 Codex 私有界面1:1或公开精确尺寸。
- R20 只改 MCP 的 snapshot 错误分支与测试：明确 AXWindows/-25204/read、原读取终态/资源释放/无 pending/无清理不确定/无输入派发时，才单独尝试一次当前绑定窗口的 capture_visual。原 AX 错误和 isError=true 保留；控件数未知，不说不存在；frame/view/mapping 为空，没有点击权限、自动聚焦、重绑或重放。视觉错误/悬挂/错误绑定附带的媒体不会泄漏。
- 实际 MCP 进程 + 认证合成 peer 的两项测试0，正例1张fixture PNG、poison0张；这是协议/输出策略，不是原生 GUI 图像验收。匹配源行为 **101 → 0 → 可执行ROLLBACK原2hash → 101 → reapply0**。最初mock分支漏匹配导致101已修复，原失败保留。七门禁0；新旧/回滚副本/重应用进程启动均0、41工具、只读targets健康。
- R22只读实际新MCP进程验收41工具：原工具说明/输入schema冲突0；initialize已明确“仅schema暴露时加include_timings”。向targets错误加该字段实际拒绝invalid_arguments，进程0/no input/capture。这是已修正新版本的确认，不再针对旧Host注入文案重复改源码；不把旧会话说明当新安装事实。
- Agent仍67302/ad37/5fe8…，同DR/证书/CA/配对/权限；安装未重启当前父MCP，因此本会话仍旧formatter，不能冒称Host已使用R20截图降级，也不再要求用户重启。
- R21 只用loaded typed RWI操作虚拟4的Receiver58/59：两个窗口仍存活时，先58→59实读切窗，再用旧58前台tuple请求cmd+tab，原生派发前拒绝foreground_changed，59保持前台；补上R19“旧窗口已过期”造成的隔离缺口。旧focus引用拒绝no-dispatch保留；新鲜独立观察后另立请求正常切窗，不重放旧请求。
- 两种精确租约边界均实际拒绝：desktop租约不能拖拽child，child租约不能发desktop全局键。第一对中的drag已拒绝，cmd+tab仍真实58→59，**不算拖拽期间切窗**。新目标租约上的5秒drag实际1/79/1、81FG回调、原生时间4986.726ms/完整蓝线/无orphan；其间发起的错域chord无native dispatch，controller等待4583ms。等待层未测明，不能归咎某个私有Host组件，也不删除租约或durable reservation绕过。
- 12个原请求都查询到terminal/released/no pending/replayfalse；两自有源明确AX关闭且进程0（非到期），2解绑，反馈指针隐藏，11张实际交付PNG按序保存。R21未启动Live，不把“存活窗口”误说成Live预览/真实人类输入。未新commit/push/public；完整窗口族、framework/stress、审查与发布仍继续。


## 2026-10-11 · R14 无人工配合的执行中后台→前台与真实系统快捷键已验到

- 当前：同一RWI根 / Native48首次down后约1010.843ms真实转前台、完整1/79/1继续；loaded Cmd+Tab48→47，随后48后台1/16/1 / 继续系统浮动/模态窗口与完整A01–A07/F01–F16，非整计划封版。
- 只给own接收fixture增加`Options.self_foreground_on_first_down_after_ms`、State.arm_foreground_on_first_canvas_down与one-shot native common-mode timer；默认off，正常own窗口/正确原生down/有限坐标/Regular policy/100..5000ms严格校验。Cause字段不伪造input或foreground。右侧own actor setup防覆盖，同分配virtual4、不移动用户窗口，无backend或隐藏输入桥。
- 普通public activate场景46：actor请求1但81回调均后台，原生拖拽1/79/1正常；未计作切窗成功。独立明确legacy-own方法的新48：前16回调后台、1条系统前台但AppKit非key中间态、后64 active/key/foreground；完整蓝线/无orphan/释放/无pending/no replay。不是失败后自动fallback，不是人类来源声明。
- 通过loaded computer.hotkey单独发一次cmd+tab，fresh foreground70515→69718、四个paired HID事件、lease已释放；之后new48b背景1000ms一条完整1/16/1，18回调全后台、actor仍仅请求1。真实快捷键发生于第一拖拽结束后，不声称执行中物理键盘覆盖。
- 46/47/48均实际source close/进程0/解绑；无Live start、无伪造presence、无游戏/文档/主屏截图或权限/Agent/MCP部署。原始PNG与所有unique receipts留存；no-ack仍不等于goal。
- 两轮full6gates0，最新workspace702/0/11/42、receiver49/UI7；最终三source同输入101→0→portable rollback原hash→101→reapply0，sole root保留新版。actorCLI旧真实1/unknownflag与右侧operator签名错误保留。大型ledger超argv创建失败改apply_patch写入并reopen，不伪装process exit。
- 同四角色97管理路径，累计diff/rollback/hash/reapply/reopen继续；未新commit/push/public。完整工具与系统窗口族/观察、并发清理/审查/标准PR仍未结束，不再发人工配合问题。


## 2026-10-11 · R13 实际MCP并发与Host侧排队定位

- 当前：同一RWI根 / 真正零设备MCP进程16个并发只读响应0；loaded Native45前台drag1/79/1及清理0 / 继续自主首次down后切窗验收与完整A01–A07/F01–F16，不等人工、不封版。
- 修正operator探针`command[2]`与`process_cwd`：RTK把带空格绝对exe误拆为Library/Application，真实exit1/Permission denied不是TCC。改在原installed bin目录执行`./rwi-mcp`，同输入1→0→便携ROLLBACK原hash恢复1→reapply0；MCP二进制/权限/CA/服务均未变，不能称产品权限修复。
- 无profile零设备真实stdio，8对targets+unknown-target live/status，16个id独立关联且有乱序响应；进程0、no input/capture。首样本p50 0.123ms/p95 0.272ms只属于这个无设备协议探针，不是macOS GUI/公平性能或通用成功率。
- 专用Receiver45虚拟4，native初始化及81回调均frontmost/active true，完整5秒drag1/79/1/原生蓝线；不是BG→FG验收。并行只读JS状态403ms发起/5407ms返回=5004ms，但adapter2.386ms、nested native1.470ms、worker2ms；约5001.6ms不在该测量的Repl/native handler内部。与上游Host/tool调度等待一致，具体私有组件未定位，不贸然重构已快的Rust核心。
- 未启动Live/伪造presence，所以本样本不证明像素实时性；R11用户43的实时观察仍保留。原动作terminal/released/no pending/no replay；关闭首次缺`at.kind`在派发前拒绝0，fresh snapshot后唯一新AXPress有效关闭，进程0、detach，无fallback，目标及源均保持分配虚拟屏。原PNG保留。
- 本轮未改产品Rust/Agent/MCP，不部署/重启/提新授权，不新commit/push/public；沿用R12 workspace702/receiver45/UI7的已注明日期回归，不冒称重跑。四角色扩展一份operator源为97个管理路径，累计重构/回滚/hash/重开留证。后续第一次down触发自身切前台的明确fixture能力当前未实现，已准备真实baseline runner，不能称验收通过。


## 2026-10-11 · R11/R12 执行中Live修复与自主紧凑浮层验收

- 当前：同一RWI产品根 / 新Agent实际运行、紧凑预览420×386及隐藏→恢复→关闭已自动实测 / 继续实际MCP进程排队诊断及完整A01–A07/F01–F16。用户休息后不再要求人工配合；自动测试不冒充真人操作来源。
- Native42用户报告蓝线只在拖拽结束后出现。原生输入已1/79/1消费，但输入lane阻塞Live presence/control。R11增加独立有界`Context.live_gate`和精确目标`LiveController`，只服务既有预览控制；不放开输入lease/authority/replay、TTL仍1500ms。Native43用户确认“5 秒内逐渐伸长”，问题实际修复；同轮并行模型status仍排队4957ms，未宣称所有延迟解决。
- R12 `panel_size`宽高上限420点、chrome48点；`button_symbol`改原生28点圆形minus/X，保留中文AX名称/tooltip，pause保留继续图标。capture max_edge2048未降低。参照公开PiP报告及Apple符号API，没有Codex精确尺寸公开证据，420是RWI选择，不说1:1复刻。
- Native44自主使用真正兼容浏览器可见页，源仍虚拟4、浮层内建1；原生矩形[1356,735,420,386]、原图840×772、两项AX控件确验。隐藏清图、恢复新帧、Close为requested→worker_done→无pending，源窗口仍运行；随后单独关闭自有源、进程0/解绑，临时页已关闭。两次AXPress返回−25200不确定保留，用独立状态接受效果，不重放/不鼠标降级。
- 两次Agent-only稳定证书部署，最终PID94874/21e75450…、signedc2c116f1…；四权限true、原CA/配置/配对/MCP5ca未变，无需本轮重启或授权。Native43B仍全部后台，无实际执行中切到目标前台证据，保留未验收；不再让用户重复确认。
- 同输入Live lane与尺寸各101→0→ROLLBACK原hash/absence→101→reapply0。最终workspace702/0/11/42，独立receiver45/UI7，fmt/all-feature Clippy/release0；同四角色扩展96源，累计patch/rollback/hash/reopen核验另留证。安装是可逆本地开发版，不是UIOS正式发布；既有Windows草案release-check/report均1，原始债务保留。
- 未新commit/push/public；原历史截图公开授权保留，全计划与PR流程未被这一项替代。[按序原图、命令及未完成项](../validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md)。



## 2026-10-11 · R9 后台视图mouseMoved及Live隐藏恢复已实测／MCP说明修复部署

- 当前：同一产品根 / native36校准视图在inactive/keyfalse/frontmostfalse真实moved1，用户可见APIhide→resume49→51／内建位置true / 继续完整A01–A07/F01–F16及active Close、任务切换、tracking/tooltip；不是整体验收完成。
- 默认NSButton对照35（inactive）和37（active）均App/window送达、view0。35异常134不伪装closed；public NSEvent8/9非法subtype独立复现134，lazy guarded getter/null修复后0、真实rollback134、reapply0。36/37新binary正常timerclosed/exit0；晚期115/enter1/exit1未归因，不冒称RWI hover成功。
- 用户确认Live可见后真实API隐藏清图、恢复新帧／正确内建屏；Close回复之前duration_expired已发生，保留确认但不接受active Close因果。所有绑定退役／原请求terminal/released/no replay／feedbackfalse。
- 修复真实include_timings说明与schema矛盾，初始化339→302bytes；真实MCP同输入1/0/1/0、原hash恢复；MCP-only安装5ca2d986，fresh HTML6807/42model工具验证。Agent14d4ace3/4544、签名／证书／CA／配置／权限未改；当前Host仍c9，下一次重载才会使用新UI/说明。
- 最终697/0/11/42、fmt/allfeatureClippy/releaseMCP0；receiver41+UI7独立。未新commit/push/public；同四角色91源延续。[按序原图、错误及完整边界](/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md)。

## 2026-10-10 · R8 画面可见性、重显预算与控制卡修复

- 当前：同一RWI根 / 重启42工具+1资源，用户确认内建屏画面及正确矩形；696/0/11/42、UI7 / MCP23ce已部署、Host实读旧UI，待加载复验独立展开及连续hide/resume/Close，完整计划不封版。
- Native32在233帧placement_unconfirmed，未证实错屏；hide→reshow一次预算、pending不续期、错误分类/缺失证据补齐。Agent14d4ace3/4544稳定证书部署、四权限true。Native33状态验到但取样suspended，视觉恢复仍未通过。
- 卡片声明inline/fullscreen、说明画面位置/Close终态，停止后不再心跳误导。Root/缓存Skill同步；1/0/1/0及原hash恢复。30–33 closed/exit0/detached，不重放；一次hover App/window收到而view/tracking/tooltip0，F05校准继续。
- 源虚拟屏、用户预览独立内建屏；卡片可见/帧数不是视觉成功。全A01–A07/F01–F16保留，未新commit/push/public；原截图/历史公开授权保留。

## 2026-10-10 · R7 显式AX契约／错误分类修复部署，模态及双Live生命周期实机验收

- 当前：同一RWI产品根 / 最终693pass、Native29语义计数及拒绝理由真实验到、稳定证书Agent-only两次部署 / 继续hover及完整A01–A07/F01–F16；Host Live渲染待用户“稍后重启”，不封版。
- act_checked保留显式native action，backend不支持不降级pointer；macOS声明advertised_element_action，仅精确已公布动作可执行。native_action_request严格marked reference与value一致，移除pointer按value提升。原对象／窗口／provider／epoch／权限／租约／yield／no-replay保留；普通pointer仍需可见。
- resolve_action将不公布／禁用从visibility_unknown拆为unsupported_action／element_disabled。8组合pure test和Native29两项错误各自验证无native dispatch；此前“Native27实际鼠标降级”推断已撤回，MAC当时仍调用AX，mouse0、无menu-visible proof。
- 两项同输入source101→0→portable rollback原5hash恢复后101→reapply0；原root保持新版。首个宏recursion编译101真实修正、Native29自引用launcher1与runner错误预期保留，不伪装产品bug。最终fmt/workspace693/0/11/42、all-featureClippy/releaseAgent+MCP0；example38和UI VM5独立。
- 最终Agent36549/4741ed85、signedf7a28ff6…，MCP9f96321b…保持；原cert/DR/publicCA/config/profile/四权限未变，无私钥导出／TCC／Codex重启／旧输入重放。当前loaded40、resources[]；新Agent可由旧typed工具验收，不把未重载UI入口当已显示。
- Native29 own virtual4：父Safe0→1、打开sheet；旧父proposal因blocked_changed安全拒绝且no dispatch。独立child0→1、close1／visiblefalse／attachedfalse；父恢复、counter仍1，mouse0、7原IDterminal/released/nopending/replayfalse。原族fresh重新附着只继续未执行child，不复放父拒绝。全部detach／feedbackfalse／timerclosed／实际exit0。
- 父子Live独立session/presence，停止子后父running，随后均stop/worker done。frames0只通过生命周期，不通过像素／显示器放置／Host任务渲染或隐藏恢复关闭。Native26/28过期产生的late process-identity错误均按真实closed/exit0区分；Native27父已过期不算运行中隔离。
- 91角色重构、默认rollback/hash/absence/reapply/reopen及新源码审计留证；旧截图/历史公开授权继续，PRIVATE/PR1 OPEN仍核验，不在整计划前commit/push/public。[按序原图及边界](/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md)。

## 2026-10-10 · R6 标准会话内Live已实现并部署 / Left原生消费验收通过

- 当前：同一RWI产品根 / 690pass、原生abcXd、MCP-only原子部署成功 / 重载Host后验证MCP Apps真实渲染与任务切换；其它A01–A07/F01–F16继续，不封版。
- 新可选UI resource/list/read与`computer.show_live` 的 `_meta.ui.resourceUri`，通用`computer.live`控制/状态不重建组件，严格HTML extension协商；no-UI41，UI43=模型42+app-only1。`computer.live_panel`只认适配器内短期view/page/sequence，不能选target、capture或input；闭网络HTML、标准消息桥、单在途/隐藏优先/teardown、close不重放。缺UI可见信号仍隐藏，浏览器仅兼容路径；不是Host任务ID attestation。
- Actual MCP同输入BASELINE1→MODIFIED0→portable rollback原6hash/absences恢复后1→reapply0；首个E0308/101及RTK路径启动1真实错误保留，改BTreeMap/相对可执行参数后才接受语义结果。UI3 Rust+1真实process测试，5 JS VM独立；FINAL9 fmt/lockedoffline workspace690/0/11/42、allfeatureClippy/releaseMCP0，example38独立。
- 安装MCP 9f96321b…（首版8e0792c7…保留），旧进程未kill；Agent9721/69c18019与signed8d90970f…、原证书/CA/profile/config/权限保持。当前loaded40、实际Host资源[]；不拿fresh process43冒充Codex UI已显示。仓库Skill已更新和quick_validate0，安装cache未改。
- Native25仅自有virtual窗口：abcd→一次Left→X，PNG/AX/接收State实际abcXd/changes2，补齐此前caret未验收；4原IDterminal/released/no pending/no replay，detach、closed/exit0、反馈visiblefalse，原用户前台只读回归48574。文字回调active/key/frontmosttrue，明确不是纯后台键盘；无游戏/飞书/Chrome/已有文档输入。
- 原Native24 sheet parent隔离与14/19/21证据保留。已获旧截图及历史公开授权，但PRIVATE/PR1 OPEN仍实际确认；不在全验收前commit/push/public。按序原图、错误及当前边界见[整体验收报告](../validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md)。

## 2026-10-10 · Host重启确认 + fresh foreground facts修复部署 + 真正A→B验收

- 当前：同一RWI macOS产品根 / loaded40校验已生效、显式native A→B独立读回通过 / 继续F07 no-raise隔离和F05tracking，不缩减F01–F16完整计划。
- 切窗首次只是already_foreground，第二请求因cached targets旧tuple被正确拒绝；源头是Describe复用owner catalog的易变字段。只对相同identity刷新current_foreground/user_input_recent_seconds，未知null、不等待executor、不改owner/input授权、不放宽foreground/HID/lease/no-replay。
- Agent-only稳定签名原子部署：PID84167/a72260d6-98b1-4f92-82a2-208a006b446a，四权限true，证书/CA/配对/config/profile/MCP b12fa991…保持；当前loaded无需再重启。真实two-app A88597/CG29516→B89640/CG29532，fresh targets与fresh observation相同，明确非应用业务goal/后台no-raise证明。
- 669pass/11ignored/41suites；fmt/lockedoffline/alltargets-allfeaturesClippy/diff/release0。源码同输入BASELINE101→MODIFIED0→独立portable ROLLBACK原hash恢复后101→REAPPLIED0；两种Cargo feature/cache evaluator错误原流保留、独立target修正，产品根稳定。
- F05对照仍未通过：native前台B与后台A的mouseMoved均到App/Window/hit hover_zone，view/tracking/tooltip0；未把receipt等同goal，不归咎于只能后台失败。targets说明误示include_timings但schema不接受，另列待修。
- 本轮四个own场景全部关闭/exit0/detach；最后只余desktop/no fence。无游戏/飞书/Chrome/已有文档/主屏键鼠。8张按序原始PNG与所有错误边界：[验收报告](/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-fresh-foreground-facts-and-native-focus.md)。

## 2026-10-10 · 重启40工具已验 + 实机foreground参数漏接修复部署

- 当前：RWI macOS / 用户重启生效、Host40tools，own Receiver focus实际unknown capability / 修正共享catalog::validate并部署，当前Host旧MCP仍需重载，native切窗未通过。
- 定义/handler已有但validator缺focus分支，Gateway RPC前拒绝，不是TCC/用户重启/模型/屏幕问题。新增公布工具-validator完整性、完整/缺字段校验及真实MCP child+mTLS单次转发3项回归，旧版先红101→修正绿0。
- 最终Agent PID92522/instance57ac7afb…、MCP b12fa991…；同稳定证书DR/四权限true/CA配对profile不变，native lease排他后原子部署；无游戏/飞书/Chrome/已有文档/主屏输入，无其他MCP终止或Codex重启。
- workspace666pass/11ignored/41suites，fmt/lockedoffline/all-featureClippy/diff/release0；example27旧独立证据不并入666。源码同输入101→0→真实rollback101→重施0，原hash恢复；原生复制件40工具不变、validator unknown→missing target→unknown→missing target，签名/字节恢复，不是生产回滚。
- Own PID74864/CG28373 focus拒绝前后未变、计数0，原ID/release/query保留不重放；timer真实closed+coverfalse/output_errornull/exit0/detach。按序原图与边界：[本轮报告](/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-post-restart-foreground-validator.md)。
- 当前loaded只读空参数probe仍unknown/0mutation，已通知方便时再重启加载本轮新修正，不是假称上次重启失败。F01–F16全计划不缩水，未把tools/list或offline通过当native前台/hover/no-raise通过。

## 2026-10-10 · 新版已部署 + 真实遮挡对照 + 后台声明纠正

- 当前：RWI macOS / Agent两轮稳定签名部署、MCP安装、遮挡原生对照完成 / 同四角色回滚证据整理；前台切窗待用户稍后重启Codex后验收。
- 最终Agent PID91566/instance6e601838…，四项权限true，原证书/CA/配对/profile不变。安装MCP独立只读process实际40tools，当前Host仍39；不能从旧JS绕过或提前把computer.focus_window标为native通过。
- Own virtual display4：普通pointer Safe count0→1但AppKit active/key false→true、Cover在上方true→false，系统前台不变不能作为真后台全条件证明。独立新场景显式AXPress0→1、前后Cover仍在上方、AppKitactive/key/systemfrontmost均false，通过的是标准NSButton语义goal，不是通用covered pointer。
- 新Receiver --cover-controls严格opt-in、public orderedWindows真实采样及关闭后visible检查。已部署background_input声明明确不attest AppKit状态/窗口顺序；没有声称修好了pointer no-raise，准备通知/down/client策略的单因素定位继续。
- 三fixture真实closed/cover_visible=false/output_error=null/exit0且detach。无游戏/飞书/Chrome/已有文档/主屏输入。6张按序原始PNG与逐项问题见[本轮验收报告](/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-deployment-and-covered-background.md)。
- 全workspace663pass/11ignored/41suites，fmt/lockedoffline/allfeaturesClippy/diff/release0；最终example27pass单独计数。源码同输入BASELINE101→MODIFIED0→ROLLBACK101→重新应用0；部署复制件只读catalog39→40→39→40及原字节/DR签名已验证，不是生产Agent回滚。
- F01–F16全计划保持all_features_accepted=false。优先F07 key/order隔离和实际Host重载后前台验收、F05hover，再覆盖offscreen/多窗Live/raw/hidden/DnD/browser/取消恢复/资源性能；不将本輪发现替代完整计划。

## 2026-10-09 · 恢复后台 F01–F16 + 标准 receiver 接收验收 + 显式前台候选

- 当前：RWI macOS / 长直线+折线完整drag、越界0派发、Unicode/backspace/native scroll已实机读回 / 前台候选回归通过，待协调共享Agent更新与MCP重载验收。
- 原完整规划不是单个fix：当前16项matrix在 `docs/product/macos-background-acceptance-status.json`，全量 `all_features_accepted=false`。
- Own Receiver01: down2/move46/up2/completed2、无orphan；全部原始回调 OS frontmost非receiver。hover只到App/Window，view/tracking/tooltip0未通过。
- Own Receiver02: 文本RWI-bg-验收-🙂Z→backspace→RWI-bg-验收-🙂；NSScrollView真实clip0→150；AXPress0→1。AXScrollUpByPage -25205却移动至344，uncertain/no replay，目标未通过。
- 不操作游戏/飞书/Chrome；两fixture closed、exit0且detach。没有physical-user输入连续性、covered/offscreen/hidden/minimized的全状态证明。
- 新 computer.focus_window 是显式前台路由，不是后台fallback：AXRaise/AXFrontmost一次、fresh tuple/window ref/lease、durable no replay和alias失效；独立模块及9项新增离线契约。
- 当前全回归 662passed/11ignored/41suites，fmt/all-feature clippy/diff/release0；fixture模型26pass另计。
- 候选MCP实际process tools/list40、exit0；本任务loaded仍39、Agent实例de7cc66c/PID73141未变；前台候选未部署/未native验收。
- 同输入catalog BASELINE101→MODIFIED0→ROLLBACK101→REAPPLIED0；same四角色继续扩展，不换成果路径。
- 报告 `docs/validation/2026-10-09-background-plan-return-and-foreground.md`，含10张按序真实PNG；剩余按 F05、F07/F08/F09、F12、F06/F10/F13/F14、F15/F16继续。

更新：2026-10-09。以已批准 ADR 0002 和 requirements-and-acceptance.md 为准。
用户临时发现的问题只改变优先级；提交、推送、一个成功截图均不是总完成标准。

## 2026-10-09 当前：新city拒绝只读溯源 / 构造理由精确记录已修复 / Agent候选待协调部署

- 读取navigation-post-update-city-minimap-lower-interior-20261009-1原durable，顶层pixel/content_changed且其他binding差分false、local/marker对象缺失、0dispatch/terminal/released。按部署前代码定位无保留anchor全帧严格比较；原PNG与creation cause未记录，不宣称小地图外动画误拒绝或地图错误。仅检查历史记录，无游戏发现/截图/输入/activation/restart。
- PixelAnchor::from_png_diagnosed/features_diagnosed从原一次构造返回精确failure；Engine private StoredReference同寿命256保留backend/artifact/真实failure，公开Resolved/MCPschema不改。act_inner短拒绝及diagnostic引用固定保存理由，旧未知not_recorded；Native batch层不冒称已加理由。原96/64/luma32与32/384/16/feature算法/native guards/lease/no-replay不变。
- 精确reason断言BASELINE101(not_recorded)→MODIFIED4pass0→主rollback101→reapply4pass0，三原hash恢复；Pixel namespace14→19pass。冻结workspace653pass/11ignored/41suites、fmt/allfeaturesClippy/diff0；releaseAgent build0、unsigned6b188d7d…，未签名/安装/运行。
- 本补丁需Agent同稳定签名部署并刷新所有source binding；仅此修改不需换MCP/重启Codex。导航唯一worker仍有控制权，本轮不热换。新鲜同点/合法稳定texture面可按现有规则解析，不保证通过，不重放旧request、不套red-marker降级。实机场景双PNG/新reason/正负例与goal独立验收仍待部署协调。
- [本轮详细记录](../validation/2026-10-09-city-refusal-anchor-creation-reason.md)与旧四角色补充证据继续保留。完整Hover/Live/activation/多窗/应用矩阵/资源性能/模型输出计划未缩减。

## 2026-10-09 历史：悬停已定位到App/Window之后 / 缺锚点诊断补齐 / 本轮不热换游戏服务

- loaded新Agent真实own PID6576/CG15045：hover type5/subtype0在App/Window两层point[250,372]命中hover_zone，view/tracking/tooltip仍0；不能再笼统说没送到进程，也不称hover已修复。AXPress0→1、drag1down8drag1up/completed1无orphan、RWI close/state.closed/exit0/detach验证透明super正常。只有自有虚拟屏输入，无游戏输入、第二worker或服务restart。
- GREEN原始durable拒绝terminal/0dispatch/contents changed、无局部metrics；新grounding_diagnostic补anchor availability/policy与not_recorded reason，Engine拒绝文案指明无局部anchor且全帧改变；不猜真实创建原因、不放宽阈值或赋authority。本轮源码尚未部署，current73141/de7cc66c/e1f0…保持。
- 最终workspace644pass/11ignored/41suites、fmt/lockedoffline tests/allfeatures Clippy/diff0，receiver example独立24tests/build/clippy0。两项同输入BASELINE101→MODIFIED0→主ROLLBACK101→REAPPLIED0、beforehash恢复；具体字段和literal证据见[本轮报告](../validation/2026-10-09-receiver-dispatch-and-anchor-availability.md)。旧四角色继续扩展，原baseline不覆盖。
- 用户旧页面出现的实际Live363capture/362present结果保留；新probe Live的open首次Host MessagePort error/第二次queued，采集0，stop清理通过，不能称新运行中switch/HideResume通过。
- 已继续实现test-only actual event(P) vs publicNSEvent→CG探针，same namespace5→6→主rollback5→reapply6全0；两路subtype0/delta0，但CGlocation/source_state不同，真实geometry/input效果未证明、Private政策未替换，首次E0369错误保留。下一动作：自有fixture真实frame/Privatesource验证后single-variable派发（兼容subtype/post通道逐项），offline→隔离实机→独立view效果；不伪造回调/activation/warp/globalfallback。完整keyboard/scroll/多窗OS panels/应用状态矩阵/性能并发回收/Live/输出易读计划均保留，不只修本bug后停止。

## 2026-10-09 历史：新版MCP整体实机已验多项 / Agent已部署 / hover与Live切换仍待补齐

- 本会话真实加载39tools；双自有virtual窗口独立attach/place/AX计数各1、typed drag实收1down8drag1up、跨frame拒绝0native、short输出/explicit timings/details通过；真实PNG与按项结果见[功能验收](../validation/2026-10-09-mcp-functional-acceptance.md)，不是只最近的像素问题。
- Live实际363capture/362present、preview在virtualdisplay4；源closed清图/paused及expiry隐藏worker结束通过。运行中任务切换Hide/Resume中间状态尚未采样，不能称全通过。
- standalone hover两次派发但view moved/tracking/tooltip0，保持effect unverified；下一步self App/Window dispatch probe，不warp/按钮/自动fallback，不从view0推平台不可能。
- 原已验642/11ignore候选真实同证书DR/配对/配置部署，native lease锁下56durable记录安全终态；新PID73141/instance de7cc66c…/四权限true。MCP ab74d313…未更换、当前39tools不需要再次重启Codex；旧execution过期/显式durable回执不重放及新fixture真实counter1+RWI close/exit0已验。
- 游戏未输入/无第二worker；动态原点不宣称修复。之前“candidate未部署”的同日条目是历史。后续keyboard/scroll、同app多窗/OS panels、场景矩阵/性能/资源等完整计划继续。

## 2026-10-09 当前：动态护栏诊断/同帧评估已修复 / 签名候选就绪 / 占用期间不部署

- 已溯源真实46格拒绝，不归因用户干预，不放宽32/384/16，不使用红点模式。新两帧只读真实PNG揭示原点33格且hit984超限；同小地图另外两点稳定，不将离线match或换点当原点修复/游戏goal。
- 诊断分区与failed_checks已实现；Core/Native同fresh-scene评估结果复用、scope/identity/readiness/lease/no-replay保留，失败消息明确实际pixel原因。BASELINE2次比较→MODIFIED1次→主rollback2次→重施1次，匹配policy不变，原hash恢复。
- 最终642pass/11ignored/41suites、fmt/all-features Clippy/git diff/release Agent均0；新文件pair ignored test另明确跑1pass。签名候选4c4d0890… strict同DR验证0，未运行/安装候选。
- 最新新relay PID15346/parent59777已只读ps确认；本轮游戏输入0、无signal/stop-file/第二worker、生产Agent/MCP未动。部署与实际小地图目标仍待新的独占交接；hover Host表加载/后续完整计划保留。
- [顺序实际记录](../validation/2026-10-09-dynamic-pixel-anchor-readiness.md)含原图与完整证据入口。现有生产Agent仍PID66480/79b38f98…，不能把源码修改/离线gate当生产修复验收。

## 2026-10-08 当前：上轮Host验收通过 / F05已实现部署 / 新工具Host验收待重载

- 本会话loaded MCP成功timing explicit true322ms/default短回复+details174ms、独立计数0→2及正常关闭已验收；过期关闭proposal0native拒绝保留，fresh帧/新request纠正，未放松TTL。
- 已继续实现typed computer.hover +共享MovePointer +Mac单MouseMoved（Private/0 flags/无button/无activation请求/无warp/无globalfallback、history unknown）、Windows unsupported。tooltip请求不当作显示；fixture公开callback与lifetime完善分开验。
- 最终冻结后631pass/10ignored/41suites、fmt/全features Clippy/git diff check0；此前同product code双release0；Agent同签名/配对真实部署，loaded metadata PID66480/四权限true；MCP39tools/ab74d313…已安装并新stdio验收0，但当前工具表仍旧38，新hover Host-native验收待重载。上轮“需重启”的success timing已真正验完，不再重复该门禁。
- fixture新增独立有界自身生命周期：16→19→主rollback16→reapply19 exit0；新display4 PID89957实际timer请求→真实window_closed/exit0、fresh匹配0，input计数0。总3597ms含startup，不声称硬实时/后台hover；本次examples修改不重复部署。
- 同窗CUA/RWI click试点都达counter目标；CUA精确.app解析成功、foreground有变化，非公平速度对照。sharing chrome隐藏close后只终止own disposable PID并核对windowgone，不伪称model.closed。
- [本轮实际记录](../validation/2026-10-08-mcp-reload-hover-continuation.md)含顺序截图/原始结果与限制；此前各阶段作为历史保留。原16feature/full implementation矩阵不因一项成功缩成仅多窗口或仅hover。

## 2026-10-08 当前：Agent已部署 / 自有接收窗口已验收 / 全计划仍在实现

以下同日较早条目保留为历史阶段；当前结论以本节与实际命令事件为准。

- F04 MouseGesture shared Private source+明确button/eventNumber/pressure/delta已实现并部署；单次非OS-frontmost fixture drag实收1down/11drag/1up、eventNumber2、delta累计150/60、pressure归0、completed1/无orphan。只证明该配置，不称hover/全面遮挡/所有应用已经完成。两个fixture均RWI关闭，独立state.closed/进程exit0。
- Executor true分支/feature广告与实际journal tail修复已包含Agent；当前loaded MCP确认instance efd220c1…/PID52174/四项权限true，同稳定代码签名/配对/CA/config/profile。首次部署startup-smoke race exit1真实原子回滚，修正read-only就绪检查后第二次exit0，无输入重放。
- 原生截图、布局/2×映射、独立oracle、每步问题、原始耗时与阶段边界见 [本轮实际验收](../validation/2026-10-08-agent-gesture-native-acceptance.md)。click877ms/drag943ms/close188ms是单样本，不等同benchmark。
- 已补compact success timings：include_timings=true保留，默认/false输出不增加；组合101→0→主脚本rollback101→reapply0。最终fmt/workspace618pass+10ignored/41suites/all-feature Clippy均0；MCP release已安装SHA `dbbfc8cdfb497a664e8a4e336b01b1812f6e302275dd9c383b536c65bc12e23c`，新进程strict signature/38tools/mac-host只读smoke0。Agent无需再重启；仅此MCP输出修复需Codex重载后验收。
- 第一未完成主功能：typed Move/Hover与tracking/tooltip真实接收；后续仍覆盖occluded/offscreen/other-Space/minimized/hidden、AppKit/Electron/Wine/SDL/GLFW同状态A/B、cold/warm/P50/P95、resource并发/回收、Live/多窗口/模型输出易读。不是仅剩多窗口或“全实现已验收”。

## 2026-10-08 Codex重启后真实MCP验收（无GUI输入）

- 本会话loaded computer.targets确认macos/permissions reported true/desktop未绑定/32char result_ref；不是只跑独立stdio。default和explicitfalse typed View负例均unknown_view，不再unknown red_marker_cluster；stage仅resolve_view，无claim/act。true当前旧Agent明确拒绝，未静默降级。details_ref原始错误/goal false/native flags均可完整读取。
- 发现并修正production Executor resolve_view忽略red_marker_cluster的源码缺口：true走RedMarkerCluster，default/false仍Pixel；unsupported明确拒绝，无Pixel fallback。实际Executor+PNG回归101→0（三项）；fmt/workspace604pass/10ignored/41suites/all-features Clippy通过。Agent候选未部署/重启，MCP binary不变，不要求再次重启Codex。
- [重启后验收记录](../validation/2026-10-08-mcp-post-restart-acceptance.md)与原四角色扩展证据保留；真实GUI、动态guard、业务goal仍待明确分配测试窗口，不放宽防护，不操作游戏。完整后续计划继续。

## 2026-10-08 新实现轮次（协议兼容/并发修复/原生构造探针）

- 主仓库已实现：`view_resolution_args`默认/false省略red_marker_cluster，true明确拒绝不降级；`compact_action_reply`省略缺失key而保留显式null/false/引用/cleanup/point；完整metadata可读取，MCP结构化/text兼容不变。
- 并发可靠性：operation/cancel绕过OpenContext锁，普通等待可被Host EOF/cancel终止；context_unknown只按同token失效，不清新epoch。inspect_device迟到Describe不再失效新context/覆盖新targets，两个barrier负例证明单OpenContext。控制/race共5个离线TLS组件回归通过，无Prepare/Execute。
- 缓存路径集中make_room与单次size/hash编码，用take少一次原树clone；容量/TTL/分页/未知形状保持。资源及生产性能百分比尚未量测。
- test-only NSEvent探针4项通过；type/window fixture/flags等保留，但pressure有损、delta需明确写入、坐标含隐式上下文。不能称已实现后台hover/drag或游戏兼容；无需部署Agent/TCC变更。
- 本轮统一门禁：fmt、workspace601passed/10ignored（41suites）、all-targets/all-features锁定离线Clippy -D warnings、JS50passed均exit0。详细[实现与验证记录](../validation/2026-10-08-background-foundations-and-mcp-reliability.md)。代码行为变化与缓存结构调整分列，无把旧研究/旧测试当新验收。
- 默认feature MCP release已部署（SHA256 `e5c1a8741e04b21f4e38b010c63649e96c7c20d25a22384e26cbf5929ef0d369`）；candidate与安装路径新进程都完成MCP2025-11-25/38tools/mac-host metadata验收，exit0、stderr空、0images/0input。profile未变，Agent/证书/权限未改、不需重启Agent。现有Codex会话不自动换binary，需重启Codex后在线复验。
- 后续继续：专门取消/epoch负例、能力协商、自有receiver、完整gesture/typed hover、window-local观察、真实应用同状态A/B与分层性能。部署和fresh MCP process核验以事务实际事件为准；已运行Host不因磁盘替换自动加载新代码，完整既有计划保留。

## 2026-10-08 扩展后台生态调查（50仓库，研究完成/原生候选未部署）

- 用户要求扩大范围后，实际审查50个canonical公开GitHub仓库（17直接、33周边/对照），150篇去重技术正文：101篇社区Issue/PR/Stack Overflow、9篇原作者文章、40篇官方指南/会话/设计等。另49个API参考页、README/源码/metadata/许可保留用于证据但不凑技术篇数；空body、404、JS壳、弱checklist和重复镜像排除。并非150篇长论文或50个完美开源后台driver。
- [扩展研究](../research/2026-10-08-macos-background-survey.md)、[仓库JSON](../research/2026-10-08-macos-background-repositories.json)、[来源JSON](../research/2026-10-08-macos-background-literature.json)、[16项功能难度/API矩阵](../research/2026-10-08-macos-background-feature-matrix.json)已生成；CSV可按热度/难度/维护状态筛选。星级是补齐RWI对应组件的工程估计，GitHubstars只作独立热度，不以updated_at/closed/老HEAD推代码活跃/merged/弃置。
- bgclick/CGSInternal是方法/历史header，不是现成SDK；BetterDisplay未公开app native实现，CLI只notification client；input-leap实际归档、旧Sikuli明确不支持、历史mirror单列。PyAutoGUI作者2026称未弃置，nut公共snapshot与私有成品区分；Screenpipe/OmniParser当前许可材料需独立处理。未直接vendor或运行安装脚本。
- 新发现要求更强验收：Cua Driver有Rust SPI路径，但background drag拒绝、window move仅overlay；no-raise可能保持frontmost PID但改变key接收方，必须验用户输入连续性/恢复。开源Cua不是Codex内置Computer Use。Apple明确covered/offscreen单窗口capture可用、minimized流暂停且单window不含popup；hover/drag还受client/global/raw/accepted-down/nested tracking影响，不以库缺口判平台不可能。
- 当前结论改为Rust/macOS多route与状态能力矩阵；优先公开构造/字段/source roundtrip、完整drag/typed hover、window-local capture/authority与goal readback，SPI作为显式高难候选比较。先协议/optional字段兼容与离线probe，再明确分配GUI fixture，最后真实应用A/B/性能。收到另一任务两次red_marker_cluster未知字段反馈，仅记录待溯源，未本轮复现/代操作游戏；不是鼠标平台接受结论。
- 本轮无新native源码改动、GUI输入/截图、权限请求、service部署或commit。四角色沿用10/06事务并扩展survey补充，baseline/modified/rollback文档状态与hash已核验；旧Rust回归保留日期，不冒充新测试。先前MCP输出/成功率/多窗口/Live/证书等完整计划继续保留，不由此调研替代。

## 2026-10-08 macOS真后台事件二次调研（文档修正，未部署原生候选）

- 只读回溯用户指定的 Strange Beasts General Store「任务接力/前后台相关」、活动候选、原始研究及137项既有校准JSON；另审计Apple与bgclick/Wine/Hammerspoon/SDL/GLFW/RobotJS源码、Issues/PRs和固定提交。没有操作游戏、截图、发送输入、修改另项目或重启服务。详见[完整调研](../research/2026-10-08-macos-background-nsevent.md)、[来源索引](../research/2026-10-08-macos-background-sources.json)、[证据投影](../research/2026-10-08-macos-background-evidence.json)。
- 后台NSEvent路线仍是工厂→CGEvent→postToPid；原项目实际后台click/键盘已有视觉读回。37个hover中13个输入前blocked、24个posted但tooltip未确认；孤立dragged-hover只有一个无down/up的dragged事件，PID tap收到了但业务未确认，不能据此否定完整后台drag。历史reason解析不兼容还可能产生业务unknown门禁。
- RWI本来已有PID/window定向输入；当前真限制还包括on-screen窗口目录/SCK枚举、完整显示器映射。公共Intent缺Move/Hover，drag已实现但每事件新建Private source，NSEvent鼠标构造/连续source/relative delta为待验证变量。旧bounded-pointer文档“Mac drag unsupported”已标superseded，不删除历史证据，不解除真实guard。
- 客户端机制必须加入对照：Wine普通move会重新全桌面选窗，GLFW hovered getter会读全局光标，SDL macOS≥26部分版本会用全局位置覆盖事件坐标。具体源码分支不等于用户GameHub实际版本；没有把ack当goal，没有宣称真后台或性能已改善。
- 优先下一步：rwi-macos Rust离线NSEvent构造/roundtrip probe→自有AppKit窗口接收fixture→typed Move/Hover与完整drag/source对照→独立window-local/offscreen能力→经分配窗口的AppKit/Electron/Wine同状态可逆A/B。覆盖inactive-visible、fully-occluded、offscreen、other-Space、minimized、hidden；不静默activate/warp/global fallback。Windows/Linux独立适配。既有MCP刷新/输出/效率计划保留，不由本轮研究取代。
- 新增用户明确要求的项目memory note，只取代过时概括，不改生成memory或旧notes。本轮复用10/06四角色事务并扩展研究补充；文档同输入baseline/modified/rollback、重构及哈希核验是本轮结果，10/06 Rust回归是历史结果而非重跑。无新原生实现/部署/提交。

## 2026-10-06 RWI 成功率、耗时与 MCP 输出复核

- 历史证据沿用 [10/02 同会话调用审计](../validation/2026-10-02-macos-computer-use-comparison.md)：Feishu/Chrome 的 JS 返回中位数为 RWI 1075ms、CUA 494ms，文本块字节中位数 3834/1357.5；任务与调用组成不同，只能说明历史接口负担，不能当作公平速度/成功率对照。游戏会话调用数也不等于目标正确率。当前只筛选 RWI 相关会话与既有审计，不读取无关 Codex 历史。
- 10/06 游戏会话交接新增一个动态画布拒绝样本：`stale_reference`、`content_changed=true`、`input=0`，附带 `act=2430ms`。这是交接摘要，不是本任务读取到的原始 receipt；不得归因到具体像素门槛或称为独立复验。对应仅显式 opt-in 的红点簇锚点保留原生窗口/进程/hit-check，默认 Pixel 仍严格；离线负例覆盖 marker 移动、消失、遮挡，未作线上/实机成功率声明。
- 10/03 MCP 输出候选仍有效：typed convenience 是默认工作流；普通成功回执不重复内联 `stage_timings`/`elapsed_ms`，用 `include_timings=true` 或 `details_ref` 取细节；拒绝、错误和不确定派发保留诊断。只压缩完全重复的控件描述及 adapter-local UUID 分隔符，不缩短原生窗口/frame/element ID，不裁掉 X/Close 名称、坐标、映射、焦点/可见/遮挡、coverage、mutation/fence 或 receipt。
- 本次回归发现并修复候选中未补齐的新锚点字段初始化、一个双重 PNG 编码的离线夹具，以及像素测试夹具缺少纹理；另发现 `computer.controls` 紧凑投影漏掉 `point` 坐标，已保留坐标并补 Close/X 测试。未放宽阈值或改变派发语义。验证：`cargo fmt --all -- --check` 通过；workspace `585 passed / 10 ignored（41 suites）`；all-targets/all-features locked offline Clippy `-D warnings` 通过；JS client `50 passed`；`git diff --check` 通过。详情和命令记录见[10/06 MCP 效率复核](../validation/2026-10-06-mcp-tool-efficiency-revalidation.md)。
- 用户随后明确授权部署与验收后，已将 Release MCP adapter 安装到现有 Host 插件路径 `/Users/vincentadamnemessis/Library/Application Support/RealWorldInteraction/client-v1/bin/rwi-mcp`（SHA256 `4bd4eedef223a2fd1137668a2b856f30bac150fc3c7fee849ba861bd44e486ef`）；旧二进制 SHA256 `b478b93561a97bc31c100478ace4302ae8652c48ede911c6d93aede9e7cd2f76` 已备份。旧/新均保留原有 adhoc linker signature，strict codesign 检查通过；未动 Agent/LaunchAgent、TCC、Host 配置或其他插件。
- 同 profile、独立 stdio MCP 进程的只读 `computer.targets(device_id=mac-host)` 对照：旧二进制结果 32,110 UTF-8 bytes / result_ref 36字符；已安装二进制 32,106 bytes / result_ref 32字符，两次都列出38 tools、目标 available、Agent PID 976，均 `input_sent=false`、`screen_captured=false`。原始 metadata 字节跨调用变化4 bytes，因此仅记录这一个 transport 样本，不外推 token/耗时/成功率百分比。
- 安装后当前 Codex 已加载工具再次只读查询仍返回36字符 result_ref，说明其已运行 MCP 子进程尚未加载新二进制。当前没有可安全调用的 Codex 整体重启 API；为避免强杀宿主或任意一个可能属于其他会话的 MCP 子进程，未替用户重启。下一步需用户重启 Codex后回到本任务，复验活动 Host 的32字符引用；Controls 坐标的实机完整性仍需一个明确分配的安全窗口，未截图/输入。无提交；工作树还含其他未整理的用户工作，不适合合并成大提交。

## 2026-10-06 CreatureCurios 动态地图锚点复查（只读，未修复/未部署）

- 收到「青芽原野」7 目标地图测试的交接：两个红点点击均报告派发前 `stale_reference`、`content_changed=true`、窗口/焦点/layout/epoch 不变。来源会话的 `read_thread` 本轮未返回 turn、仓库也无该请求的原始 receipt/截图；因此只记为交接证据，不说本任务独立核验过该失败原因。
- 本任务按精确 PID46833 重发现并绑定 `CreatureCurios` `cgwindow:22944`，范围`[0,0,1800,1169]`/内建屏；首个 bind 的10秒 catalog已过期（input0/no fence），重发现后绑定成功。只读snapshot 2572ms，原图3600×2338、预览2048×1330、0 AX controls、非visual-only且input reference可用；截图是HUD/小地图而非全地图目标界面，未发输入。
- 代码已有48×48 hit-region与外围动态格预算，但中心像素差仍严格拒绝。交接缺少中心/局部锚点变化量与失败帧，不能判断是动画门槛、目标移动/遮挡还是错误红点；本轮不降全局阈值、不做“用户授权即绕过”分支、不重放。候选适配需先用同一目标两帧原尺寸crop证明marker局部唯一稳定，并覆盖移位/遮挡/相似红点拒绝；详见[动态地图锚点复查](../validation/2026-10-06-creaturecurios-map-anchor.md)。

## 2026-10-03 MCP效率与输出减负（源码候选，未部署）

- 按历史会话审计与最近 RWI/Paint MCP 调用元数据，本轮继续记录 typed tool latency、顶层状态、dispatch 和实际 readback 的区分；不能把工具 envelope `failed` 直接计作输入失败或目标失败。历史同状态审计仍显示 JS 临时编排与冗长结果是实际接口成本，但非公平 CUA/RWI A/B。
- 新增 MCP server 路由提示：device_id 已知时定向调用 `computer.targets`，避免状态发现等待无关离线endpoint；不改变并发探测/超时实现，也不推断设备身份。
- 成功的 typed convenience 回复默认不内联重复的 `stage_timings`/`elapsed_ms`，可传 `include_timings=true` 查询；错误、不确定和拒绝诊断始终内联，完整计时仍留在 `details_ref`。只去掉完全相同的控件名称/描述重复项；仅 adapter-local 引用改为32位十六进制。原生ID、X/Close控件名称、AX动作、坐标mapping、窗口/frame绑定、覆盖状态和输入围栏均保留。
- 离线通过：rwi-mcp 96 passed/1 ignored，workspace 580 passed/10 ignored，fmt、all-targets/all-features Clippy、JavaScript client tests 通过。代码尚未部署/Host刷新，尚无真实 MCP 输出字节 A/B，也不宣称成功率/线上 token 已改善。细节见[效率与输出验证](../validation/2026-10-03-mcp-output-and-efficiency.md)。

## 2026-10-03 Codex重启后RWI Host验收（部分完成）

- 在初次只读枚举之后，已继续绑定用户长期授权的 Paint S 窗口并完成只读截图/字号探针；该后续实测更新了下方“尚需明确分配窗口”的阶段性状态。字号 16 的改进目前只在应用内存，因 Paint S 未聚焦，RWI 的保存键在派发前拒绝；磁盘 `.paint` 仍是 219 对象基线。细节见[重启后 RWI 与 V14 字号探针](../validation/2026-10-03-post-restart-rwi-and-v14-font-probe.md)。
- 新会话工具目录已加载 **38 个 RWI MCP tools**，无 Jev MCP tool；RWI 插件启用。活动 `~/.codex/config.toml` 不含 `[mcp_servers.jev]`，专属 helper 不存在。前次记录中的“当前Host仍为旧工具表”已由本次重启验收更新。
- `computer.targets` 选中 `mac-host`（`platform=macos`）：Agent PID **976**、服务 `healthy/available`，Accessibility、Listen Event、Post Event、Screen Capture 四项权限均为 true，`requests_permission=false`，`input_sent=false`。Windows VM `win11-vm` 返回 `device_connect_timeout`，本轮不将其重试为 GUI 路径。
- 当前 capability 已实报：独立窗口 attach/detach、discover、snapshot、typed scroll、Live 已实现；lifecycle、launch、activate 未在此 macOS Agent 实现。签名 strict verification 通过，Agent/MCP 安装 SHA256 与本节前的部署记录相同；LaunchAgent 仍为 `running`。
- 只读 `computer.discover` 枚举到22个当前窗口，首屏返回8项及两块显示器UUID；`activated=false`、`native_dispatch_entered=false`、`input_sent=false`、资源已释放。未截图、未绑定窗口或输入；该目录读取验证了新 Host 的只读通路。后续分页游标超过10秒缓存期限后返回 `catalog_expired`，应重新 discover，不能将此解释为窗口缺失。完整 UI/多窗/Live验收仍需在明确分配窗口后按原计划继续。

- 2026-10-03 完成用户请求的Jev清理与RWI部署。活动Codex `config.toml`中的`[mcp_servers.jev]`已删除，Jev header-helper及Keychain `codex-mcp-jev`/`JEV_API_KEY`凭据已删除；`uninstall_plugin(Jev)`返回`not_installed`，当前磁盘上也没有独立Jev skill目录/已安装插件记录，活动替代配置中无Jev MCP注册。当前运行中的Codex工具表仍为启动时缓存，需重启Codex后才可验证Jev Skill/MCP不再出现以及新RWI工具目录生效。用户要求沿用的`RWI Local Development` (leaf `24B346A95EC8F450F7D8433A2E1876568DBCB2F8`)已设为**用户login钥匙串、Code Signing policy only**；`security find-identity -v -p codesigning`现为1个有效identity，未动System/Admin域、TLS信任或私钥。Agent候选以该identity签名，strict验证有效，原designated requirement保持为相同identifier+leaf；安装Agent executable SHA256 `660730276b012336b2c66291a345fcab61c273c6fcdc71e6f8f01c83dcddff96`，LaunchAgent重启后PID976 running。MCP原路径已换为候选SHA256 `b478b93561a97bc31c100478ace4302ae8652c48ede911c6d93aede9e7cd2f76`。回滚备份在`~/Library/Application Support/RealWorldInteraction/rollback/20261002-rwi-deploy-01/`。Codex GUI尚未重启：Computer Use明确拒绝控制Codex应用，且无专用restart API；旧MCP进程仍需随Codex重启刷新。无TCC重置；签名requirement未变，但新Host下的权限/工具目录实机复验待Codex重启。Release候选此前workspace门禁576 passed/10 ignored、fmt/Clippy/release build通过；本轮无产品源码变更。 详见[部署与Jev清理记录](../validation/2026-10-03-jev-removal-and-rwi-deployment.md)。

- 本回合继续多主线推进，不以多窗口单项收尾：同一 BetterDisplay Chrome fixture 上只读重查发现 A/B 重叠，RWI snapshot 为398ms，A的窗口/内容控件多标为`visible=false, occluded=true`；目标页面仍为Count5、原中文字段未改，本回合未发输入。这与此前深层AXPress无效果现象相容，但重叠/遮挡是否为根因仍属待验证推断。构建了单独的`computer.reveal`候选，只在exact target宣告`AXScrollToVisible`时才claim/派发，并要求精确frame/element；Agent/MCP Release候选已编译，未部署、未执行。当前Host仍公开旧34工具，没有reveal/scroll。进一步根据游戏现场记录，pixel-anchor从96×96粗粒度全patch累加调整为48×48近命中区硬阈值+外围动态格容许，保留全局变化格数、中心格和外围低变化漂移拒绝；示例21格/raw681已离线复现可通过，2px主体移动和宽域细微漂移仍拒绝。尚未部署或在CreatureCurios验收。全仓门禁：576 passed/10 ignored，fmt、Clippy、`git diff --check`及Agent/MCP Release构建通过。详见[AX入口增量](../validation/2026-10-02-full-plan-live-acceptance.md#9-模型可执行的-ax-scroll-to-visible-入口与当前host差异)与[动态窗口锚点增量](../validation/2026-10-02-full-plan-live-acceptance.md#10-动态窗口pixel-anchor拒绝与局部动画预算)。
- 来自游戏会话的拒绝记录显示：PID70878/`cgwindow:5398` `CreatureCurios`的小地图点击在派发前因点击点周边96×96 patch 的原始`total_delta=681>384`而拒绝；`changed_cells=21`、布局/焦点不变、中心区域稳定。不是整屏差异；严格拒绝也不是整体没用，但动画中的相邻网格确实可使地图入口不可操作。本候选把采样拆成48×48 hit-region硬预算与外围context预算：中心稳定外，外围最多容忍32个高变化格，再对剩余稳定格维持聚合差值预算；全局变化格数上限、中心阈值、native window/process/session/hit-test和no-replay不放宽。离线复现raw681/21格可通过；2px主体移动仍在跨层负例中被拒，广泛微差漂移仍因stable-context预算被拒。变更尚未部署，因此真实游戏入口效果未验收；地图已被用户手动打开，本回合不再发送输入。详见[动态窗口pixel-anchor增量](../validation/2026-10-02-full-plan-live-acceptance.md#10-动态窗口pixel-anchor拒绝与局部动画预算)。

## 2026-10-02 全计划首轮实机进展：可靠执行、动态观察、耗时与契约（已部署，整体未完成）

- 用户纠正原计划不只是多窗；本轮同步推进真实失败链、目标级AX、dynamic/coverage、字段/滚动、性能、工具输出、人机隔离及Live，不以一个候选/成功截图收尾。详见[完整首轮验收及未完成表](../validation/2026-10-02-full-plan-live-acceptance.md)。
- 实机定位 Chrome显式AXPress误拒：仅pointer hit hints变化却污染语义revision。修复保留原对象/窗口/provider/祖先/权限/模态/几何/其他状态检查；普通pointer仍拒绝。实际中文字段读回、deep branch浅层按钮、75ms无关动态区截图/按钮、同app B覆盖A时语义按钮及Incognito Count0→1均验证；最后A Count5/字段保留、timer停止、私窗已关闭。CUA只作setup/只读对照，旧frame跨bind负例零派发，业务飞书/Chrome窗口和游戏不操作。
- 性能删除只读capture前被丢弃的控件全树，保留轻量window/context/modal前置guard及capture后完整有界树，所有input照常严格重验证。Count3相同fixture采样中位568→440ms（各3次、非随机，约22.5%观察降幅）；最终版本Count4烟测中位464ms。前置metadata143–183→4–20ms；不拿拒绝耗时当成功、不与CUA无图语义read冒充公平A/B，不宣称整体优势。coverage明确depth/node/queue/time/read缺口；deep button初始覆盖仍缺，semantic比较未收集为null而非false。
- 新typed scroll/title/window/consistency/coverage契约已打包，actual MCP stdio catalog37；此任务仍加载旧34工具及Skill，attach/detach/scroll新入口未在Host实机验收。底层已加载RWI滚动独立读回0→600，不混作新typed工具通过。源码typed-first、partial-dispatch解释、细证据保持；输出层次/focus/settable/diff等仍需继续。
- 活动gate仅explicit native action按已知focused窗口排除精确sibling；synthetic共享app receiver仍保守同PIDyield，未知仍yield，阈值未放宽。纠正combined-session年龄并非真实人类证明，拒绝诊断区分combined/HID表但source仍unknown；GameIO来源及真人冲突实机未完成。Live panel本轮queued、实测0frames/hidden，stop清理完成；没有伪造任务可见性，不当作overlay/切任务验收。
- 最新 AX 深层覆盖增量在上述版本后重部署：控件walk最大深度40，512节点/1024队列/3秒限制不变。实际 fixture 对深层按钮发现从RWI缺失变为可经`computer.controls`按名字找到（depth33）；快照370ms、90/92节点描述/遍历，仍报child/descriptor读取缺口。该按钮显式AXPress返回后独立读取仍是Count5，业务效果未通过，未重发。最新Agent PID83412 / instance `8a502d62-7b73-4292-91ed-db704c50dd38` / SHA256 `d21536f2580101f7dc79301caa5b4a40e507166e9f1ee477b9f6f87f029609c2`；原本地leaf签名与四权限均通过/保留。较早PID58619及SHA `5a2857960fcb52460343f007811ab32fa607d081a0427311ef1a1045eef94f88`只是上一版本，不是当前运行态。未提交推送/Actions，Paint219源不动。
- 剩余全计划：新Host恢复/工作集/系统panel、深层初始定向观察、native属性设置与明确焦点/activation、全应用性能A/B、输出便利性、事件来源精确隔离、Live实际切任务/Hide/Close/双源/物理屏，之后再恢复Paint。尚未达到全计划完成。

## 2026-10-02 用户授权部署与全计划实机验收（进行中，不缩减为多窗口）

用户本轮明确授权部署，并可用游戏、飞书、Arc/Chrome普通/隐私/多窗验证；不会据此触发发布、消息发送、购买或修改账号权限。完整计划依然来自真实会话审计第10节，单项成功不是结束条件。

| 原计划维度 | 当前事实 | 本轮下一验收/修复 |
|---|---|---|
| P0 contract/错误恢复/模型使用成本 | Agent/MCP binary/Plugin源已部署；此任务MCP仍旧连接，未加载新工具/Skill | 重载后验证typed短路径、title/window/partial-dispatch解释、细证据与恢复，不以改路由宣传代替成功 |
| P0 retained AX对象/准确执行 | Chrome本地fixture已经找到Increment按钮；AXPress零input拒绝，旧诊断绑定项全false | 补控件级diagnostic并定位原生实机缺口，修复后复验；不绕过拒绝 |
| P0多窗/面板/隐私窗 | 独立target候选离线通过，Agent已支持；旧Adapter不支持新tool | 普通/隐私/弹窗逐一验引用，不只是枚举窗口；不将同PID当owner |
| P1动态observe/coverage | 静态Chrome已实际原生截屏；另会话报告Qt空闲窗semantic_content_changed、74/74节点、轻量capture成功 | 定点读取该控件metadata差异、图像/语义证据分级、覆盖截断；不臆断为用户操作 |
| P1后台字段/滚动/显式焦点 | 本地fixture已放到既有BetterDisplay UUID虚拟屏，不动原Chrome业务页 | 分别验证AXPress、输入/滚动及前后台效果；不偷抢焦点或默默换路径 |
| P1性能/单步耗时 | 已取得discover16ms、placement阶段timings、snapshot1310/603ms、拒绝click47ms真实样本 | 保留native/adapter/端到端、读取/输入/goal readback各自成本与分位数，样本少不作优势结论 |
| P1输出/progress/工具便利性 | 旧Adapter尚输出完整控制诊断；源码typed-first候选已安装 | 新连接验证首屏/分页/错误输出负担、常用单步不需临时JS；成功receipt不是goal |
| P1人机冲突/Live生命周期 | 原global HID＋前台PID判断仍未替换；独立Host viewer回收离线通过 | 同app不同窗/其他app操作隔离、任务隐藏恢复、关闭、虚拟/物理屏位置真实验收 |
| P2同状态CUA对照 | CUA初次getState timeout，getApp/新window/local URL可用；仅用于setup/对照 | 同fixture同状态同goal比较tool调用与实际readback，记录失败和不可比部分 |

部署事实：新Agent PID97232/instance `5ec6b858-adb6-4509-ae4b-63beafbd962d`，四TCC权限保持true、围栏false，同leaf严格签名；原APP/MCP/Plugin备份保留，TLS/profile/钥匙串未改。MCP/Plugin源已更新但当前任务仍旧tool表，已询问用户重启或另建验收会话；不将安装二进制说成Host新工具已可用。

实机第一问题不是多窗：fixture A的Increment AXPress被stale_reference拒绝，scope/focus/layout/native_epoch/content均未变且Count仍0。已开始补控件维度的匿名差异诊断，不更改准入防线。原始当次preview/阶段timings/拒绝operation ref见`outputs/validation/2026-10-02-full-plan-live/`；只保存本地fixture，没有复制飞书凭据或游戏内容。游戏会话已报告正在验证Qt，不并行操作游戏；本任务没有向其他会话发消息。未提交推送、Paint219源未改。

## 2026-10-02 第三轮候选：独立窗口target与会话内工作集（未部署）

- Rust Backend/Engine、Agent、MCP加入`computer.attach_window`/`detach_window`：从root最新精确发现selection建立新固定窗口target，不覆盖原绑定/Live，独立AX对象registry及frame/ref/Live；attach不走placement/capture/input分支。最多root＋15 attachments，不嵌套派生；Window fingerprint并非OS birth证明，owned_popup/return关系仍未推断。
- 同一桌面Identity、授权、input domain、capture资源与physical leases保持共享。A租约/帧/element ID不可混到B，Observed effect标记仍传递；detach需释放本target租约，销毁volatile binding/frame/ref/view而非关闭应用，durable回执仍可查询。Context/principal/instance crossing与cancel拒绝，丢回包通过Describe/targets找所属句柄，不重试输入。
- JS可选`desktop.attach(selection)`返回独立wrapper、`window.detach()`销毁；新增工具提供明确title，确认detach时立即回收仅该target的Host presence页，其他viewer保留；typed工具可直接使用，不需要临时脚本。两Skill/多窗参考已按新候选与旧Agent兼容边界更新，生产Plugin cache未改。Windows能力表明确attachment未实现，transport无native FFI依赖。
- 离线新跨层负例、实际MCP子进程＋mTLS synthetic endpoint通过；JS50通过，两Skill结构验证通过。最终workspace563通过/10忽略（41 suites），fmt/Clippy/diff/release/同leaf严格signature通过，细节见本轮manifest；尚无原生GUI/Live/耗时验收，不把候选当生产已修复。共享服务部署/独立Chrome测试分配问题仍等用户答复；游戏/飞书/219对象Paint源未触碰，无提交推送。见[第三轮验证记录](../validation/2026-10-02-independent-window-targets.md)。

## 2026-10-02 第二轮候选：保留真实AX对象、目标级重验证与游戏像素诊断（未部署）

- 针对Chrome已找到按钮却被无关深分支阻塞，Mac backend新增有界、类型检查的retained AX对象registry。public id加入对象serial，CFEqual区分同属性不同对象；换window对象/geometry/淘汰不会恢复旧id。语义revalidate只读取目标及原window/session/process/layout/modal/目标状态，native动作不用全树唯一性搜索；标准AXWindow关系或有限AXParent链证明所属，未知/循环/超预算/取消/替换拒绝，无猜测匹配、无扩大delegate、无修改lease/no replay/围栏。初次完整观察16层/512节点预算与capture settling仍保留。
- 原生title使用已读数据进入binding，document_state未知，不作业务oracle；typed snapshot/JS summary显示观察到的window/PID/title。并非多窗独立handle，single-target当前选窗限制与多窗计划仍在。
- 游戏会话补充锻造关闭X附近的局部像素拒绝：一次core前拒绝、一次prepare-only/input0最终guard失败；本任务未独立读取原帧回执、未点击游戏、未重放。新候选加入同一pixel比较器的维度/中心/周围变化聚合诊断，保持原阈值；中心静态但周边变化超预算的fixture仍拒绝，不把游戏样本说成已修好。
- 最终workspace **553 passed / 10 ignored（41 suites）**、JS **47 passed**、对象专项8、像素专项6；fmt/Clippy/diff/release通过，Agent候选同leaf严格签名，生产binary未更换。新增跨层fixture覆盖两个同属性控件、无关动态兄弟、目标/根替换、detachment、disabled、撤回action，以及durable重复请求/重建Engine后不读对象不派发。无原生GUI验收、无性能优越性宣称。
- 已询问共享Agent部署时机及BetterDisplay独立Chrome测试窗口；不重启正在被游戏会话使用的服务。MCP/Skill新输出需相关进程/插件重载，Agent与adapter可分批。候选细节、来源依据和剩余P0/P1见[第二轮验证记录](../validation/2026-10-02-retained-ax-target-revalidation.md)；未提交推送，Paint219源不变。

## 2026-10-02 当前优先级：macOS真实会话审计、多窗口与模型工具契约（Paint暂停优先级）

- 按用户新要求只读回溯「接入飞书Webhook通知模块」与「观察并自动化冰牙鲨副本」，定点读取其原始MCP调用/返回，建立脱敏时序表。飞书/控制台样本RWI75调用/12顶层failed、CUA87/17；这些跨应用、复合调用与浏览器连接数据不能当准确率/公平性能比较。独立历史原图证明一条RWI act returned后observe失败的cell已实际打开创建表单，不能说此前点击未执行。
- 发现并定位：Mac owned_popup转换未实现与skill指引冲突、同target多wrapper仍只有单个当前窗口、partial AX观察与要求全树完整的native动作解析落差、整体动态AX变化使capture失效、分页/参数错误清空JSstate、全局HID年龄+前台PID不是真正窗口级活动定位。Chrome深树拒绝后CUA原生节点编号/AX diff持续完成应用创建路径，有可溯源实际证据；不猜GPT-6训练或内部路由权重。
- 源码首批：Rust JS `execution_summary`分开cell失败/此前returned dispatch/拒绝/未知/cleanup，保留原receipt/ref、禁止cell重放；JS targets兼容schema形状及只读window.target；shared skill改typed工具日常首选、明确Mac显式initial选窗/多wrapper语义；native capture诊断增加真实变化维度/节点数量/settle次数，零新native读取、零阈值放宽。候选未部署，当前加载插件并未更新；不请求重启、不触碰飞书/Chrome/游戏、不提交推送。
- 首批候选离线门禁：workspace **542 passed / 10 ignored（41 suites）**、JS **46 passed**、fmt、all-targets/all-features locked offline Clippy `-D warnings`、diff检查与两个skill验证通过；无原生GUI验收。
- 深层AX target精准重验证与多窗工作集仍待实现，不把contract修复说成Mac适配已完成。后续按P0/P1顺序推进、离线负例先行，再分配明确目标实机验收。完整根因、原日志定位、调用成本和验收计划见[真实会话审计](../validation/2026-10-02-macos-computer-use-comparison.md)。Paint219对象源保持未改。

## 2026-10-02 最新增量：继续V14前两行原生可编辑标题（219对象）

- 修复部署后继续完整复刻计划。Paint仅开着最近文档、旧PID已失效；Computer Use只读确认，Host `open -g`后台恢复已有源，RWI精确发现新PID724/CG4228并独立确认文档及提示面板至BetterDisplay虚拟屏，GameHub/游戏未操作或移动。绘图/取色/字号/新Text/位置/保存来自加载RWI，不把Host启动说成Mac lifecycle已实现。
- 实际保存[219对象源](../../outputs/paint-v14-source/paint-v14-20261002-rows1-2-titles-editable.paint)，503829 bytes、SHA256 `2fc9d4cd8b2c0deccd758a0efce9f113425843e8f6fdfdd9b1245af29f685e94`，与工作源同字节；新增2局部Rectangle＋2个17pt/`#010101`原生Text。第一行标题基线下移4px，固定ROI误差降37.87%/59.93%，仍宽9px/4px，非1:1，后续优先typeface/字号、两行preview/date、头像灰底、旧轮廓及右侧布局。AppKit重存14个旧Text的系统字体alias/AutoResize缓存bounds发生正规化，配准列表排除两个标题ROI变化像素0，其他201对象语义同；所有12 Image独立保留，Undo跨重启持久性未知。
- RWI实机发现Rectangle绘完自动换Select and Move，必须逐次重选；picker的CG title可为空、取字形边缘误得`#929292`，未设色，实心笔画实读`#010101`才应用，面板显式移至虚拟屏空位。加载/动画期间AX-CG差1–2pt、过期frame或纯色区动态选框均保持派发前拒绝、不围栏/不重放；未放宽像素或身份防线。当前Paint `[1824,24,1220,527]`、Rectangle、无编辑覆盖层/模态；新坐标模式见[接续](paint-v14-resume.md)和[时序原生截图/审计](../validation/2026-10-02-v14-first-two-titles.md)。本GUI阶段未再改Rust/部署，无提交/推送。

## 2026-10-02 最新增量：最终检查拒绝后的准备事件/输入围栏分离（已部署，失败路径待实机复验）

- 游戏会话反馈已部署的empty-AXWindow路径真实打开“奇兽”、休息后读回“骑乘”、关闭/重开管理页，之前的角色误拒绝解除；其后新关闭请求在最终native检查报`stale_reference/uncertain`，却文案“no input sent”且input fence true。本任务独立durable query确认原回执及已释放资源，没有重放/输入或代替游戏会话解围。代码路径先发AppKit准备事件再最后检查，旧单一effect counter/文案未区分准备与请求鼠标输入；旧回执缺少具体失败维度，不能补算是哪一项变化。
- Rust候选保留准备event的effect counter与uncertain/no-replay；仅在计数肯定证明准备event1/请求输入0、无持有资源且清理完成的完整typed native evidence下免于新增围栏。未知/饱和/非零请求输入/cleanup/panic/落盘失败仍围栏，已有围栏不自动解除。最终batch的stale诊断补齐身份/focus/layout/epoch/content/grounding/modal/readiness，无额外capture、不改任何像素或AX准入阈值。Synthetic服务跨层测试覆盖不重放、重启保留分类、新独立请求可执行及非零输入负例。
- 离线全仓 **537 passed/10 ignored**、macOS **98 passed/6 ignored**、fixture专项2 passed、fmt/Clippy/release/diff check通过。同leaf严格签名SHA256 **`2045fc748f334afd3cf3ad6bb2e04491d85301e39d2ec9b0765fef58108d7ab4`** 在游戏会话转为不发RWI输入的只读时机、按用户修正后部署的明确要求完成备份/替换，实际安装SHA一致。北京时间10月2日00:03，新Agent **PID92469/instance `08ac04cf-a444-403d-9839-8933259b245d`** healthy、四权限保留、围栏false，当前MCP无需Codex重启；新target重新发现/绑定游戏PID61792/CG1671，仍在主屏，实际1512×981截图/3600×2338原图、0controls、visual_only=false、mutation_ready=true，2476ms。原失败durable receipt原样保留，不重放；**新最终失败/准备事件only免误围栏仍待游戏会话在新授权步骤复验，本任务无游戏输入/移窗**。详见[最后检查、部署与证据边界](../validation/2026-10-01-game-final-guard-preparation-fence.md)。Paint215对象源、复刻/其余计划均保留，无Git提交/推送。

## 2026-10-01 最新增量：零子控件自绘窗口动画点击（已部署，游戏效果待验）

- 游戏会话反馈三个fresh view点击“奇兽/骑乘”都在派发前被`local_pixel_surface_changed`拒绝。只读PID61792/CG1671诊断确认AX根存在、children明确为空、application hit等于同一窗口；旧macOS后续仅允许`AXScrollArea`的角色限制漏掉此类renderer。新增仅接受正向application hit＋CF同对象＋相同PID/CG号＋明确空child数组的`AXWindow` canvas路径，保留局部像素/身份/几何/modal/焦点/租约/不重放，visual-only继续只读。capabilities和错误证明同步。
- 默认离线全仓533 passed/10 ignored、macOS96 passed/6 ignored、fmt/Clippy/release/diff check通过；跨层fixture证明背景动画可准入稳定按钮、移动按钮/未知children仍零派发、旧request不重放。用户明确同意“现在部署，随后刷新游戏绑定”，另一游戏会话输入worker/在途RWI调用已空闲，暂停后完成备份及同leaf签名替换；实际安装SHA256 `b59d96a375adc0d64a0b193da80b94438ae286b49955b38e0e7c0cd733a5ed0a`。新Agent **PID64545/instance `d738b7f6-8623-4359-937f-ca17da6da636`** healthy，四项TCC均保留，输入域未围栏，已加载MCP无需Codex重启。新target下PID61792/CG1671重新精确发现/绑定，游戏仍在主屏；实际1512×981 preview/3600×2338原图、0controls、visual_only=false、mutation_ready=true，只读耗时2454ms。**本任务未发送游戏输入，真实按钮点击效果仍待游戏会话用新绑定验收**，旧frame/view全部停用。详见[证据、准入边界及部署状态](../validation/2026-10-01-animated-empty-ax-window-canvas.md)。Paint215对象源未改；原复刻和其余计划继续保留，不以本修复为总完成。无提交/推送。

## 2026-10-01 最新增量：V14第3–4行＋弹窗避开自身文档

- 已保存[215对象可编辑源](../../outputs/paint-v14-source/paint-v14-20260930-rows3-4-editable.paint)，与工作源同字节，503094 bytes、SHA256 `b0fd831fc630ba33b2f363b992c1c429b810f3f978f52116f54474673b8d1995`。新增6个原生Text＋6个局部Rectangle，分类12 Image/55 Rectangle/99 Line/23 Ellipse/9 RoundRectangle/17 Text；临时取色线已撤销，误缩放已原像素恢复。两行标题ROI降98.83%/94.22%，预览降50.68%/47.02%，日期降76.65%/86.07%。字体抗锯齿、头像背景块、其他行/图形和右侧布局仍待修，整页未1:1。[时序截图、指标和负例](../validation/2026-10-01-v14-rows3-4-and-panel-placement.md)。
- 发现旧放置工具将modal面板移至文档同一原点，造成同应用遮挡；`blocked=true`本身正确。Rust改为可视dialog优先选同PID窗口旁空位，不抬窗/激活、不改变semantic-only或普通窗策略，仍独立验hit/modal和位置。全仓离线529 passed/10 ignored、macOS 92 passed/6 ignored、fmt/Clippy/release/diff check通过，同leaf签名部署Agent PID86740、四权限保留。真机取色面板`[2994,24,341,367]`变为可操作，设色/关闭成功；MCP自动恢复，不需Codex重启。一次AX超时查原请求并在native writer idle/零键鼠证明后显式解除围栏；字号Caret导致的纯色区严格校验保持，按实际稳定帧继续。游戏未被移动/输入；无Git提交/推送。

## 2026-09-30 最新增量：V14第7行、两处时间与后台输入修正

- RWI真实Paint GUI在虚拟屏完成第7行标题/预览及第6–7行时间的独立Rectangle局部遮盖＋原生DrawText；四处ROI RGB MSE相对195对象阶段分别降63.6%、59.3%、81.0%、65.3%。[203对象可编辑阶段源](../../outputs/paint-v14-source/paint-v14-20260930-row7-and-times-editable.paint)与工作源同字节，499250 bytes、SHA256 `eac46c1e78e86083bb5e7bb62b4e497f83b54029abed540f8e0cac257287245b`，12 Image/49 Rectangle/99 Line/23 Ellipse/9 RoundRectangle/11 Text。Bold试验使标题误差变大，已恢复Regular且未保存试验；全页仍非1:1。[顺序截图/指标/限制](../validation/2026-09-30-v14-time-and-row7.md)。
- 删除可能点到Paint工具栏的无请求后台合成primer click，沿用本地签名证书部署Agent PID98605 / instance `b47ba216-8365-4598-a4b0-0a5efe47b01d`，四权限保留。部署前全仓离线528 passed/10 ignored、macOS crate 91 passed/6 ignored、fmt/Clippy/release/diff check通过；真实遮盖一次成功，但不推断旧问题唯一原因或所有后台拖拽必然成功。游戏留主屏、未向其输入。无Git提交/推送。

## 2026-09-30 最新增量：Paint V14 第5–6行文字＋弹窗focus-owner候选路径

- 第5行预览、第6行标题/预览已用3个独立原生Text＋3个局部Rectangle替换烙底字；字号框实测支持14.5/16.5。固定ROI误差降59.9%/68.7%/62.0%。[195对象源](../../outputs/paint-v14-source/paint-v14-20260930-row6-text-editable.paint)与工作源同字节，495923 bytes、SHA256 `1c83bef6cc429724a9c23dff501c1a6de795c486ce7f15af0273447f9d9b1f49`，12 Image/45 Rectangle/99 Line/23 Ellipse/9 RoundRectangle/7 Text。保留191/189等旧阶段与失败试验。其他行/时间/头像仍待修，全页非1:1，游戏未移动或输入。
- Computer Use对照发现取色dialog存在于AX但未列入当时on-screen CG发现；补足精确聚焦控件自身AXWindow的dialog候选发现，保留独立ID/PID/进程/焦点/CF对象/几何证明与语义-only输入边界。已原证书签名部署Agent PID81531，四权限不变；macOS90 passed/6 ignored、workspace **527 passed/10 ignored**、fmt/Clippy/release通过。用户切回游戏后，RWI在虚拟屏取色面板设置同色并关闭，游戏仍前台、源SHA未变；特定仅AX可见的新分支尚未再次实机触发，不能宣称全修复。[顺序截图与验收边界](../validation/2026-09-30-v14-rows5-6-and-dialog-focus-owner.md)。无提交/推送，不需重启Codex。

## 2026-09-30 最新增量：RWI AXComboBox 文字输入修复部署＋Paint V14 原生标题

- RWI macOS `TextClass` 增加已知非安全 `AXComboBox` 文字分类，后续仍强制精确焦点native对象、AXValue可写及非安全subrole。fmt、macOS crate 88 passed/6 ignored、全workspace **525 passed/10 ignored**、全特性Clippy `-D warnings` 与diff check通过；沿用本地签名叶证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8` 仅替换/重启RWI Agent.app。真实Agent PID19786、四项TCC true、MCP健康；真实Paint字号AXComboBox输入16/17并AX回读。直接文字色板仍visual_only，已以RWI Eyedropper→Picked Color→`Set as Text Color` 建立非截屏的取色替代路径。[全程与局限](../validation/2026-09-30-v14-row5-editable-title-and-combo.md)。
- Paint第5行烙底标题以独立局部 Rectangle 遮旧字、独立原生 DrawText 复刻，字号17/取色`#050505`，固定ROI RGB MSE **5358.86→2833.41（降47.1%）**；[189对象可编辑源](../../outputs/paint-v14-source/paint-v14-20260930-row5-title-editable.paint) 492495 bytes、SHA‑256 `12d28a4b39e3ff2c06d82f4940d3c4685e9009cc62310496df1ec638f8f295e7`，12 Image/42 Rectangle/99 Line/23 Ellipse/9 RoundRectangle/4 Text。两次文字字号/位置试验已Undo且截图保留。右沿/下沿仍偏1–2px，其他列表字、头像、底图仍未1:1；未Git提交/推送。

## 2026-09-29 最新增量：Paint V14 选中行边缘与Text路径现场验收

- RWI在BetterDisplay虚拟屏真实Paint文档用2个独立 `#F2F2F2` Rectangle修正第5行左侧上下平坦边缘，原生原像素只改变1190px且未触头像/右侧文字；顶部70×2 RGB MSE **631.68→0.46**，底部70×15 **609.42→0.37**。[顺序截图/比对/工具负向结果](../validation/2026-09-29-v14-selected-row-edge-and-text-probe.md)。保存工作源与[187对象可编辑源](../../outputs/paint-v14-source/paint-v14-20260929-selected-row-edge.paint)同为491377 bytes、SHA‑256 `1066a6a78d7c69716ff199e67776a0f47cf2e6439391b316af1b7ee04088cc57`；12 Image/41 Rectangle/99 Line/23 Ellipse/9 RoundRectangle/3 Text。
- 原生Text工具短暂试验汉字输入、Escape、Undo成功且源文件保持不变；但字号AXComboBox被精确焦点门拒绝、文字色板本次只读visual_only、Edit菜单跨显示器无法观察。一次本地像素引用不确定操作已查原请求、未重放，在零按键/零鼠标键及writer idle的原生证明下显式解除输入域围栏。这些是继续可编辑文字重建前需修复/复验的RWI缺口，不能据此宣称整个插件不可用或画稿文字已经完成。本轮无Rust产品代码改动、部署、提交/推送；不冒称cargo门禁重跑。

## 2026-09-28 最新增量：Paint V14 选中行旧酒红环局部修复

- 当前任务RWI在BetterDisplay虚拟屏以9个可编辑局部Rectangle处理第5行头像外的烙底酒红双环，未对主屏游戏输入。固定 x60–145/y405–485 RGB均方误差 **4881.3→2682.4（降45.0%）**；限定阈值下头像框外酒红像素569→0，头像顶边17px残线也逐次验证清除，右侧文字区域像素0改动。颜色对话框默认落主屏时精确绑定并立即移到虚拟屏；AXPress不确定请求查原操作、未重放。头像内部的合法紫色与旧底图残留难以直接区分，未声称全消除。
- RWI `cmd+s` 后工作源与[185对象可编辑阶段源](../../outputs/paint-v14-source/paint-v14-20260928-selected-row-ring-masked-final.paint)同为490905 bytes、SHA‑256 `85f1f52473a4e307822784c3e6fa336af3287a8d026fbdfac308e8304648a52c`，12 Image/39 Rectangle/99 Line/23 Ellipse/9 RoundRectangle/3 Text。[按时间截图/4倍对照/验证边界](../validation/2026-09-28-v14-selected-row-ring-mask.md)。左端灰底圆角及列表文字仍明显偏差，整页未1:1；下一步结构性局部遮盖＋可编辑文字重建。本轮无Rust产品代码改动、部署、提交或推送，不冒称cargo门禁重新跑过。

## 2026-09-28 最新增量：Paint V14 搜索加号校准

- 当前任务真实 RWI 在 BetterDisplay 虚拟屏上用2个局部遮盖 Rectangle＋1个小 RoundRectangle＋2条独立细灰 Line 修正搜索栏“＋”；两次试笔Undo后都重新观察，颜色弹窗落内建屏时精确绑定并立即移回虚拟屏，没有碰主屏游戏。固定局部RGB均方误差 **1300.559→15.833（降98.78%）**，更宽邻域1069.479→108.551（降89.85%）；仍有跨区域旧酒红线及文字/选中行大偏差。
- RWI `cmd+s` 后工作源与[176对象阶段可编辑源](../../outputs/paint-v14-source/paint-v14-20260928-plus-button-calibrated.paint)同为489278 bytes、SHA‑256 `485c6eed0a0a40cc3381a1d7516071f9d4defd59600ddddd4e7b430abc17a143`，分类12 Image/30 Rectangle/99 Line/23 Ellipse/9 RoundRectangle/3 Text；[顺序截图、原像素对照及负向结果](../validation/2026-09-28-v14-plus-button-calibration.md)。本轮没有 Rust 产品代码改动、部署、提交或推送；不冒称重跑cargo门禁。下一步继续选中行旧底图与列表文字的局部重建，不能用整幅贴图冒充可编辑复刻。

## 2026-09-28 最新增量：Paint V14 斜顶图标灰阶与笔画校准

- RWI在BetterDisplay虚拟屏真实 Paint GUI 中继续绘制，主屏 GameHub 游戏未被移动或输入。先发现细 Line 被下方侧栏背景 Rectangle 抢选，改用每笔拖拽后 AX状态与原像素读回，不把选择控制柄/`dispatch=returned` 当作品。宽2两条屋顶试笔过重、上传箭头 Smooth 叠线使误差变大、加粗左壁也变差，均经RWI Undo并全幅像素确认移除。最终保留5条宽1平滑灰阶叠线＋3条宽2内横线/底边/右壁，均为独立可编辑Line；RWI实际 `cmd+s` 后正式源与[171对象阶段快照](../../outputs/paint-v14-source/paint-v14-20260928-sidebar-bag-stroke-calibrated.paint)同为487871 bytes、SHA‑256 `ad33cd5357ffec92ad18bbc8358eb57391e22814739a7c9cffd21146d0b45339`，12 Image/28 Rectangle/97 Line/23 Ellipse/8 RoundRectangle/3 Text。
- 对同尺寸参考，图标固定26×31区域RGB均方误差 **5706.7→4094.7**（仅局部降约28.2%），深色mask面积84→120（参考122），bbox对齐但IoU仅 **0.373→0.458**，参考圆弧/灰阶仍未1:1；整页文字、酒红占位轮廓等高影响差异仍在。详见[时序、真实截图和负向试验](../validation/2026-09-28-v14-bag-stroke-calibration.md)。本轮未改 Rust 代码/Agent部署，未提交/推送。

## 2026-09-28 最新增量：GameHub 游戏 Live 跨屏与耗时修复已部署

- 用户短暂切回任务后，Live 对主屏全屏 Wine 游戏实际开始采集，但旧面板虽请求BetterDisplay虚拟屏，窗口服务器读回却是**主屏 `[0,0,1040,720]`**；旧状态错误报 `settled=true`。已立即 `hide→stop`，未触碰游戏。修复 Presenter 的全屏 Space 行为、order 后目标 frame、展示前和运行中精确窗口/显示器校验，错误屏幕一律清空停止；`presenter_readback` 新增 `on_requested_display` 且参与 settled。部署后真实游戏源留主屏，面板稳定在虚拟屏 **`[2880,644,528,388]`**，`on_requested_display=true`，游戏始终前台。
- 随后发现 Live 请求1秒采样间隔，旧 `Condvar` 会被任务可见性心跳提前唤醒，30秒采集59帧。已改为单调时间 deadline，不让心跳触发额外截图；真机30秒约30帧，Stop后 `on_screen=false/worker_done=true`。最后补齐已验证面板 Hide/Resume 的新放置确认期限（此细项尚待再次实机回归）。全仓离线 **525 passed/10 ignored**、fmt/Clippy `-D warnings`/diff check、Skill校验和release构建通过。以既有本地证书同leaf签名、严格校验并替换 RWI Agent，当前PID68567 / instance `327f3549-1cb4-43fb-a2e8-9cd6fed58ddb`、四权限仍 true。Plugin Skill 由官方 cachebuster/reinstall 更新至 `0.2.0+codex.20260928140038`，当前任务无需为Agent运行时更新重启；新Skill文本需新任务加载。完整时序与边界见[跨屏/节奏修复](../validation/2026-09-28-gamehub-live-cross-display-fix.md)。**尚未向游戏发送键鼠；AX-less分支仍未实机验收。**无 Git 提交/推送。

## 2026-09-28 最新增量：GameHub 游戏保留主屏、RWI 只读实机观察

- 用户确认 GameHub 和其启动的游戏**留在内建主屏供本人使用**，RWI 可以观察/Live及不明显干扰的简单操作。本轮未对游戏发送键鼠、移动或激活。RWI 精确绑定 Wine 游戏 PID51946 / `CreatureCurios` CGWindow11351；ScreenCaptureKit 精确窗口 3024×1964 原像素→2048×1330预览成功，原生650×360局部清晰，游戏保持前台。`snapshot` 有AX窗口绑定、零子控件、`visual_only=false/input_reference_available=true`；这是非标准应用的另一种形态，不是 AX-less visual-only 分支的验收。详见[时序与截图](../validation/2026-09-28-gamehub-readonly-live.md)。
- 该阶段首次 Live 指向 BetterDisplay 虚拟屏时，`open_in_codex` 返回 `queued`，整个90秒会话安全悬停、0帧采集/展示并自动过期；这是**首次尝试的历史结果**。用户随后短暂切回，实际 Live 出现并暴露跨屏放置与采样节奏缺陷，已在上方新阶段修复部署。Plugin macOS Skill 的“Wine有AX根但零控件”边界也已随新版安装。

## 2026-09-28 最新增量：主屏 GameHub 边界、后台输入真实性与 V14 小图标

- GameHub PID 46002、Wine Steam PID 50278 当时无 on-screen 窗；实际游戏子进程 PID 51946 的 `CreatureCurios` CGWindow 11351 位于内建主屏。本阶段仅做精确 PID/窗口/前台元数据查询，**当时没有捕捉或操作 GameHub/游戏**；用户随后明确游戏应留主屏，新一阶段已完成只读截图。此前“无真实 Wine GUI”结论仅适用于更早时点。
- Paint S 仍在已分配 BetterDisplay 虚拟屏，Wine 游戏保持前台。一次 RWI 后台拖拽 `dispatch=returned` 但原生图完全不变；另一次后台工具合成点击却使 Ellipse AX 选中值真实变化，说明不能把回执当目标或把某次无效推广成全部失败。新图标采用每笔原像素/工具状态读回，错误 y318 底线经 Undo 清除，最终新增8条独立 Line 并经 RWI `cmd+s` 保存：**163 可编辑对象、486795 bytes、SHA‑256 `254161a76dd7fc8759186f9cbe78bd18bc23f78b9747b460e7d745ef492356a4`**。与参考深色像素 IoU 仅0.373，笔画明显偏细，仍非1:1。详见[按时序验收与实际截图](../validation/2026-09-28-gamehub-background-and-v14-outline.md)。
- 为避免对模型过度承诺，macOS capability 改为机器可读“后台 CGEvent 仅尝试、无原生确认、需独立读回”，Plugin macOS Skill 同步真实边界。该阶段全仓离线 **524 passed/10 ignored**、fmt/Clippy `-D warnings`/diff check 与 Skill 校验通过；**当时尚未部署**，后续 GameHub Live 修复时已同证书部署并经 Host 读回 `background_input`。无提交/推送。

## 2026-09-26 重启后最新增量：生产 image 引用防线与 V14 上箭头图标

- 用户重启后，本任务新 Plugin Skill/工具描述已加载；当前任务真实 RWI Host 的正常 Paint AX路径可 `snapshot`，但初次 `computer.image` 没有 `input_reference_available`，揭示先前只在本地 Server 隔离 visual-only view，而生产 Agent `Executor::image` 仍无条件登记。已补生产 Agent 仅有Binding+像素映射才签发 view_id、Gateway 对旧Agent误发ID做二次裁决；离线生产路径/兼容负例通过。最终全仓 **524 passed/10 ignored**、fmt/Clippy/diff与release构建通过。新签名Agent PID52564 / instance `8d23148e-c118-4ab3-a0ce-27951f8ca6b1`、四项TCC不变，MCP与Plugin `0.2.0+codex.20260925172749` 已更新。重启后当前Host正常路径 `input_reference_available=true`，2048×942 `capture_visual` 仍通过；真实 Wine/GameHub GUI 未出现，visual-only 的 Host实机分支仍待验收。详见[生产引用补漏](../validation/2026-09-26-production-view-guard.md)。
- Paint V14 的大方框网格确认是 Paint 编辑覆盖层；RWI原生 `Edit→End Editing` 清除后发现误画圆角圆形，已Undo。第二次过粗试笔也被5次有界Undo并原像素确认消失。最后绘成1px黑色圆角方框+5条独立黑色箭头线，RWI真实 `cmd+s`，正式源与[155对象阶段快照](../../outputs/paint-v14-source/paint-v14-20260926-sidebar-upload-icon.paint)均485659 bytes、SHA‑256 `a38ceac4c7e0306d378354f71ad34fd55044382a92c88c02aa1b1ee89f11af7b`。参考/实际图标暗区bbox相同、暗像素127/125，但IoU0.370且边缘形状不同，不是1:1。真实截图/过程见[上箭头方框阶段](../validation/2026-09-26-v14-upload-icon.md)。此前149对象快照保留。未提交/推送。

## 2026-09-26 最新增量：非标准 Mac 窗口只读回退与 V14 九宫格

- 子任务在同一仓库实现了**仅在 AX 明确无窗/无匹配时**的 CGWindow+ScreenCaptureKit 精确窗口 visual-only 快照；AX 超时、权限/身份/epoch 不确定、搜索截断或歧义不降级。返回原像素图和 `computer.image` tile，但无 AX 绑定、无可解析 `view_id` 或输入授权；`resolve`/`act_checked`/`resolve_view` 负向测试通过。**2026-09-26 已部署新 Agent/MCP/Plugin**。部署回归发现并修复 2048px `capture_visual` 把 Retina 逻辑点误当原生像素的校验问题；当前 Host Paint 实测 2048×942 成功、原生来源2868×1320，既有 AX snapshot 仍正常。最终全仓离线 **522 passed/10 ignored**、fmt/Clippy `-D warnings`/diff check 和 release 构建通过，四项 TCC 与原代码签名不变。**尚无实际 Wine/GameHub GUI 做新回退的实机验收**；虚拟屏 Steam Support 实为 Arc PID。详见[实现边界](../validation/2026-09-25-nonstandard-macos-visual-only.md)与[部署/Retina回归](../validation/2026-09-26-visual-only-deployment-retina.md)。
- 继续已分配虚拟屏的 Paint S V14：九枚独立可编辑黑色 Ellipse 组成侧栏3×3九宫格，RWI原像素截图验证各行位置。正式源及[阶段快照](../../outputs/paint-v14-source/paint-v14-20260925-sidebar-grid-nine-dots.paint)一致：**149对象、484566 bytes、SHA256 `8fc26d801ca6940a723e6693406d136ceeb5959a9f2c3cea53b9e8e76f3d3943`**。与参考比，中列点右沿多1px，纯黑面积偏大；文字重叠、酒红轮廓与其余图标仍待修，不是1:1。详见[按时序验收](../validation/2026-09-26-paint-v14-sidebar-grid.md)。无 Git 提交/推送。
- 后续尝试侧栏圆角方框/上箭头时，RWI 完成黑色描边设置与一次拖拽，但实际画面仍出现大于参考的方框和网格/控制柄样线；背景 `Escape`、空白单击回执未证明视觉状态改变。此**应用内试笔未保存**，149对象正式源哈希复核不变；用户会话键鼠活跃时先暂停输入，之后再安全确认/清理。见[未保存试笔证据](../validation/2026-09-26-upload-icon-trial-pending.md)。

## 2026-09-25 当前最新 V14 增量：侧栏渲染像素校准落盘

### Picked Color 跨屏闭环与消息图标两白点阶段（最新）

Paint S 的 **Picked Color** 面板由虚拟屏上的取色动作触发，却首次原生发现于内建屏；RWI精确绑定读回蓝 `#1A83FE` / 白 `#FFFFFF`，分别用 `computer.place_window` 按BetterDisplay UUID移至虚拟屏，AX设置描边/填充并关闭。没有臆断系统默认定位原因或全局自动移窗。原参考仅**两颗**白点，已纠正先前“三白点”记载。RWI GUI新增一条蓝色尾线和两枚2×2白色Ellipse，过大的首个试笔已删除并在原像素中确认消失；正式源/新阶段快照 **140对象、482325 bytes、SHA256 `8be9b19056418ff466790036291afdb2129c98e8bf35088902f6566c119295c9`**。参考蓝区 bbox `(29,66)..(50,87)`，当前 `(29,68)..(49,87)`，白点纯白面积偏大；仍非1:1。详见[逐步验收](../validation/2026-09-25-picked-color-and-message-icon.md)。本轮无Rust代码改动/部署、未提交推送。

### 色板弹窗严格绑定修复与消息图标底形（最新）

Paint 色板的独立 CG 窗口先前虽能发现/绑定，AX 观察却 `window_missing`。现将 AX 查找扩到有界后代，并只对确切绑定且 hit-test 祖先链匹配的 `AXPopover` 解开未知 AXModal；真实 Plugin 已读到其526×692原生画面、`blocked=false/mutation_ready=true`，再经色板 `Input Color Manually` 实际打开颜色对话框。AXPress 的 `-25204` 仍按 uncertain 查询原请求、不重放；输入/确认和跨屏移窗仍由 RWI 完成。Agent 同证书签名部署到 PID48339，四权限有效；最终全仓 **517 passed/10 ignored**、fmt/Clippy/diff 全过。当时保存的**历史阶段**源/快照是**137对象/12 Image/12 Ellipse、478263 bytes、SHA256 `de9a6f9e352cb4fd0e3f89fc9448f9f0781bc17f83edc9b310fb3b8a301693ca`**。新增独立蓝椭圆已与原参考主体色 `#1A83FE` 对齐，但当时 bbox、气泡尾部和两颗白点未完成；先前的 `#1697FF` 取色结论已更正。见[色板与蓝色底形实测](../validation/2026-09-25-popup-binding-and-blue-base.md)。未提交/推送。

### Codex 重启后的 Host 验收补记

新任务的工具表已实际加载 `computer.live hide`；同一 mac-host Agent PID40775、四项 macOS 权限和虚拟屏 Paint 主窗绑定均正常。直接 `hide → resume → stop` 回执、原生窗口读回和 worker 清理通过；`computer.snapshot(max_edge=2048)` 实际交付 2048×942 预览（原图2868×1320），正式 `.paint` SHA 未变。**限制**：本次 `open_in_codex` 两次均返回 `queued`，Host viewer 没有实际可见，Live 采集始终安全悬停；不把状态机通过说成可见浮层/任务切换已复验。需真实面板可见时补测。详见[重启后逐步验收](../validation/2026-09-25-live-post-restart-check.md)。

- 从同尺寸参考/RWI 原生局部确认侧栏背景原为 `#E0E0E1`，目标 `#F5F5F5`。RWI 实际 Paint GUI 新增无边框、可编辑64×627 Rectangle；Computer Use 只因 RWI 暂不能绑定色板 popover，辅助选择 `Input Color Manually` 并使用 Paint 原生 Object 菜单把新底色放至栅格底图之上、现存图标层之下。真实 Input Color 对话框每次弹到内建屏时由 RWI `place_window` 移回虚拟屏并确认，再做色值检查/确认。旧酒红侧栏占位圈被遮盖，头像/列表图层未合并。
- 特别核对出**输入 `#F5F5F5` 不等于原生截图渲染 `#F5F5F5`**：前者实际出 `#F7F7F7`，根据既有色块实验把新背景及联系人/星/#三个局部底块输入校准为 `#F2F2F2`。RWI最终原生420×680截图里五个平坦侧栏采样点与参考均为 `#F5F5F5`，不扩大为全图1:1。正式源与新快照 `outputs/paint-v14-source/paint-v14-20260925-sidebar-render-calibrated.paint` 同为**136对象/12 Image/28 Rectangle、477879 bytes、SHA256 `c8b0e73295e8e928c98174e245efe11f59be311c864fd05ec76f6cf2a978f55c`**；第8行/初版底色/错误色值快照均保留。下一优先是蓝色消息气泡 `#1697FF`、缺失图标、选中行旧酒红椭圆和文字重叠，仍非1:1。详见[逐步渲染色验收](../validation/2026-09-25-v14-sidebar-render-color.md)。
- 过程中对一次 RWI 聚焦颜色输入框的 `stale_reference` 查询到 `native_input_dispatched=false`、未围栏；未重放该请求，改用 Computer Use 对已识别输入框设值、RWI新鲜观察后确认。色板 popover 的 CG窗口虽在目录，却在RWI精确绑定后 `snapshot=window_missing`，是待修的原生瞬态身份缺口，不以 CUA 成功掩盖。无新增产品 Rust 代码/重新部署、无 Git 提交/推送；画稿源已保存。

## 2026-09-25 当前最新增量：Live 黑边、隐藏/关闭与 V14 精确核对

- 复现旧 Live 2048×942源在1040×577pt浮层里因固定2:1预览槽/近黑背景形成的大面积磨砂黑边。改为按源宽高比定尺寸（同屏实机新浮层1040×526pt，减少51pt）、系统浅色 `NSVisualEffectView` 材质、去窗口阴影；当前 RWI 原生浮层截图显示黑边消失。新增原生**隐藏**（清帧、移出屏幕、会话可 `resume`）与**关闭**（Stop），保留旧 `pause` API。真实 UI 点击隐藏虽在 Computer Use 报超时，RWI 独立状态/原生窗口发现证实已隐藏，没有重放；`resume` 后同 bounds恢复；关闭后 `worker_done=true`、无在途 native call。
- 新 Agent 已同证书签名部署，Mac 四权限保持 true，MCP 二进制和 Codex Plugin `0.2.0+codex.20260925131605` 已更新。当前任务旧工具 schema 不能直接调用新增 `hide` 枚举，**原生按钮与旧 `resume` 已在当前任务实测**；下次 Host 重新加载才可验收新 MCP 参数。全仓 **517 passed / 10 ignored**，fmt/clippy/diff/release通过；未提交/推送。虚拟屏上实测，用户内建物理屏未占用，故不能冒称物理屏视觉验收。对照与边界见[逐步验收](../validation/2026-09-25-live-panel-polish-and-v14-audit.md)。
- V14 `.paint` 未改，仍135对象/12 Image、SHA256 `3f4c26dc9517edc512c832df417965ef2124825a2246bd0269dbc76d092d6423`。RWI原生侧栏局部与参考等尺寸视觉配准：参考侧栏平坦背景 `#F5F5F5`，当前 `#E0E0E1`；参考首枚消息图标蓝 `#1697FF`，当前为空白灰底；选中行背景也有小差异、酒红占位椭圆/横线与文字重叠仍在。后续优先以可编辑遮盖/形状逐项修复，逐次保存对比，不把整图贴入底层。

## 2026-09-25 当前最新 V14 增量：第 8 行仅参考可见头像上部

- 原参考第8行头像在 x162/y1103 的82×82范围内，仅顶部56px实际可见，黑色截断从 y56 开始。确定性裁切可见82×56、按比例缩放并取48×32成品，**没有**导入黑色带或臆造被截断的下半部。RWI Plugin GUI 真实 Add Image/Open/拖动至画布底缘、Escape、`cmd+s`，新增第12个独立 Image；AXOpen `-25205/uncertain` 后未重放，以面板关闭、图层、落盘归档和原像素截图核验。
- 目前正式源与 `outputs/paint-v14-source/paint-v14-20260925-avatar-row8-visible.paint` 同为**135对象/12 Image、477415 bytes、SHA256 `3f4c26dc9517edc512c832df417965ef2124825a2246bd0269dbc76d092d6423`**，新层 archive bottom-left `[478,0,48,32]`、top-left `[478,647,48,32]`，刚好贴画布下缘。第7行及对齐阶段源均保留。仍有酒红细边/选中行外椭圆、文字、形状、布局差异，不是1:1。无产品代码改动、部署、提交或推送；详见[第8行实机验收](../validation/2026-09-25-v14-avatar-row8-visible.md)。

## 2026-09-25 最新 V14 增量：底图占位环诊断、头像对齐与第 7 行

- 只读解包正式 `.paint` 的底层 PNG 证实酒红色头像占位环**已栅格化在底图**，并非可单独删掉的 Ellipse。先前第3/4/6行外露的大块弧线主要来自新增 Image 相对底图错位；本轮在实际 Paint GUI 用 RWI 逐像素微调第3行下2/右2、第4行下8/右2、第6行上7，第5行保持。对齐阶段仍133对象/10 Image，保存独立 `outputs/paint-v14-source/paint-v14-20260925-avatar-aligned.paint`（466241 bytes，SHA256 `d127d91ab7991a0dd96e31ddf0060176ab5b4bf4197e0f53b9701f6111602114`）。真实原像素截图确认大块弧线减少，约1px细边及选中行外椭圆仍留。
- 第7行蓝色游戏手柄头像从参考精确裁82×82、缩48×48，RWI Plugin GUI 的 Add Image/Open 导入为新独立层、拖至目标、再下移1px对齐，Escape 与 `cmd+s` 实际落盘。AXOpen 返回 `-25205/uncertain`，但面板独立发现已关闭，新增图层/保存归档和截图确认效果；原请求未重放。当前正式源与 `outputs/paint-v14-source/paint-v14-20260925-avatar-row7.paint` 同为**134对象/11 Image、472829 bytes、SHA256 `7332d4c2033f73ac4fad4a53116bbc0ae6b785b91ce63a690eba2510856e4730`**；新增层 bottom-left `[478,59,48,48]`。旧阶段快照均保留。
- 第8行头像在原参考中仅可见上部，下部被原始截图截断；不导入包含黑色遮挡的82×82素材。V14 仍未达1:1，文字、选中行外椭圆、细轮廓与其余图形需继续复核。Undo操作历史跨重启持久性未知。本轮只做已部署 RWI 的真实 GUI 验收和阶段文档，**无产品Rust代码变更、无部署、无提交/推送**。逐步证据：[占位环诊断/对齐/第7行](../validation/2026-09-25-v14-avatar-alignment-and-row7.md)。

## 2026-09-25 最新 V14 增量：第 4–6 行头像独立图层落盘

- 原始参考图第4–6行头像各精确裁82×82、缩至48×48；当前任务 RWI MCP 在 BetterDisplay 虚拟屏的 Paint S GUI 中分别经 Add Image/Open、画布拖放、Escape 与 cmd+s 导入并保存为**三个独立 Image**。每步不确定 AX 回执均先独立发现与快照，从未重放。正式 `.paint` 从130对象/7 Image递增到**133对象/10 Image**；当前工作源与新快照 `outputs/paint-v14-source/paint-v14-20260925-avatar-row6.paint` 均466241 bytes、SHA256 `b804a35ad576296a170e07fb29eb72bc24345f6a51f20f5a74f73b8f9449c652`。旧快照保留。
- 第4/5/6行新增图层只读归档 bounds（Paint 内部自下而上坐标）分别 `[476,292,48,48]`、`[478,208,48,48]`、`[478,127,48,48]`；真实 RWI 原像素局部截图按时间保存在 `outputs/validation/2026-09-25-v14-row{4,5,6}/`。**仍非1:1**：旧底图酒红色占位圆弧在头像周围露出，位置需再微调；第7/8行头像、其他图形/文字也未完成。详情：[第4–6行逐步验收](../validation/2026-09-25-paint-v14-avatar-rows4-6.md)。
- 本轮还复现参考窗有动态选框时背景点击可能在实际鼠标派发前报 `stale_reference` 却围栏输入域；已查询原请求并通过原生键鼠/writer-idle检查解围，不重放。RWI AXOpen 常返回非零但实际导入，继续按独立画面/文件验证。这两类诊断列为后续性能与回执优化。未改产品 Rust 代码、未部署、未提交/推送；Undo 历史跨重启持久性仍未证明。

## 2026-09-25 最新增量：模态弹窗与放置回执可信度

- 隔离 Paint 副本实测普通 `Resize` 弹窗落在内建屏，但 RWI 以原生 `AXPosition` 将其移至 BetterDisplay 虚拟屏并独立发现确认。Paint S 仍报告主文档为 `AXFocusedWindow`，旧版把实际可见的 `AXModal` 弹窗误标为 blocked/occluded；现仅在弹窗自身 AXWindow/PID/CG ID 精确命中时放行。部署后快照变为可操作，RWI `AXPress Cancel` 后独立确认弹窗关闭。`Resize` 首次触发返回 AXError/uncertain，但实际弹出，未重放该输入。
- 窗口级无像素引用现在可进入**放置**，仍不能进入键鼠坐标输入；语义弹窗须重验自身聚焦与几何。实机 Save Sheet 的 AXPosition 虽报可写/调用返回，位置实际上没动；此前仅按“仍在目标屏”报 `placement_confirmed=true` 属误报。已修为必须到达**请求起点**且连续两次稳定。新版 Host 返回 `placement_confirmed=false`（15 次/975ms），独立发现逻辑/可视 Sheet 均未移动。测试副本由 RWI `Don’t Save` 关闭，正式分层画稿未改。先前的跨屏提示框本轮未再次出现，不能声称已解决其放置。
- 最终 516 passed / 10 ignored、fmt/clippy/diff/release 全绿；签名 Agent 已部署，TCC 四项仍 true，MCP/profile/config 未变。macOS Skill 同步新约束，Codex Plugin `0.2.0+codex.20260925071534` 已安装，当前任务的已加载工具无需重启即可继续，后续重载可读新 Skill。无提交/推送。下一步优先继续面板跨屏策略与 V14 正式复刻，并单独测 Live 长输入争用；详见 [本轮逐步验收](../validation/2026-09-25-popup-placement-and-truthful-readback.md)。

## 当前增量：Live 实机任务切换与 Retina 清晰截图

- Codex 重启后，新可续签配对的生产 MCP ↔ Agent 连接健康；在 BetterDisplay 虚拟屏的 Paint S 上真实验证任务切走即隐藏并清屏、返回即恢复原生 Live，而不只依赖可见性探针。
- 用户指出小字发糊后，修正 ScreenCaptureKit 逻辑点/Retina 像素混用；Live 和新 MCP 快照默认上限改为 2048px。实机 Live 源 2048×942、面板 1040×577pt，原始 RWI 全窗截图已保存为本地验收证据；原始像素裁切仍可取细节。本任务旧 gateway 须显式传 `max_edge=2048`。
- 全仓 507 passed / 10 ignored、fmt/clippy/diff 和 Agent release 构建通过；新版 Agent/MCP/Plugin 已部署，稳定代码签名、TCC、TLS profile 均未失效。未提交/推送。可编辑 `.paint` 磁盘源校验未变；V14 **未完成**。
- Paint 普通 Resize 弹窗已通过发现/快照/取消验收，但逻辑 `semantic_only` AXDialog 尚缺真实闭环；Live 长操作争用、离线 Windows 导致全设备 targets 5s、macOS capability 文案及 V14 仍待推进。详见 [2026-09-25 验收](../validation/2026-09-25-live-clarity.md)。

## 后续增量：定向 targets 避免离线端点拖慢 Mac 工作流

- `computer.targets({device_id:"mac-host"})` 已实现并部署，准确只检查已知配对端点；全设备调用保持旧行为。独立生产 profile 新 MCP 进程实测定向 **16/47ms**（release/安装版单次）、全设备 **5003/5002ms**（离线 Windows 超时），不把这组数字称为 Mac GUI 操作耗时。当前任务旧 MCP schema 需 Host 重载才接受新参数。
- Mac capability 元数据纠正 pointer feedback、focused semantic AXDialog 和模态策略；真实 Agent 重启后四项 TCC 仍 true，Paint 的 2048×942 Live 已恢复。JS SDK 预览默认2048；Plugin `0.2.0+codex.20260925031512` 已安装。
- 全仓 **508 passed / 10 ignored**、JS SDK 44 passed、fmt/clippy/diff/release 通过；可编辑 Paint 磁盘源 SHA 不变，未提交/推送。下一优先：实机 `semantic_only` 对话框点击闭环、Live 长操作争用与 V14 继续复刻。详见 [定向发现/元数据验收](../validation/2026-09-25-selected-targets-and-capabilities.md)。

## 重启后最新增量：动画画布输入与逻辑 Sheet 实机闭环

- 当前 Host 已加载 `computer.targets({device_id:"mac-host"})` 新 schema，实测约 25ms、四项 TCC true。隔离的 Paint S 临时副本在 BetterDisplay 上完成实际像素操作；仅 135 个选框动画像素变化曾让旧整窗哈希门槛拒绝，耐久回执确认旧请求没有输入。新版 Mac 局部视觉锚只在严格原生 `AXScrollArea` 画布校验下容忍该类微小动画；拖拽后真实图层从 **48×48 变为 51×58**。正式源未改。
- 真实提示框以不同的逻辑 AXDialog/可视 CG ID 呈现：绑定逻辑 ID、无像素快照、原生 AXPress `OK`、发现关闭均通过。进一步修复 `AXRole=AXSheet` 但无子角色、hit-test 错落主文档的 Paint 保存面板；严格使用其自身 CG ID/PID/几何及聚焦身份，只允许 AX 原生动作，`Don’t Save` 已安全关闭**测试副本**。
- 最终全仓 **514 passed / 10 ignored**，fmt/clippy/diff/release 通过；本地签名/四项 TCC/配对配置不变。Paint 提示框仍可能落在内建屏；长输入时的 Live 争用和 V14 精细复刻仍待推进。详见 [动画画布与语义 Sheet 验收](../validation/2026-09-25-animated-canvas-and-semantic-sheets.md)。

## 当前优先补充：任务可见性 / AX 逻辑弹窗 / 可续签配对

- 用户已实际切换任务并返回，纯可见性探针确认任务内浏览器面板能发布 hidden/visible；新版 Live 使用该信号而不是把 MCP 连接当作前台任务。关闭/遮盖该面板也会隐藏，不声称原生 Host task-ID 绑定。
- Native 短期可见性租约、清屏/隐藏/恢复、旧页面/乱序隔离，以及 Paint 逻辑 AX dialog 的独立 semantic-only 路径已实现并回归，真实 overlay 切换和该类弹窗操作仍待部署后验证。
- 用户明确批准可续签 TLS 配对。已部署本机私有 CA 保留、同端点 key 的 SPKI 配对、到期前续签、新握手热读 leaf；明确的 `journal_identity` 映射保留旧去重身份，不替换 2036 年到期的 macOS 代码签名证书，不改 Windows 配对。
- 截至 **2026-09-24** 全仓 505 passed / 10 ignored、Agent fixture 44 passed，fmt/clippy/diff/release 通过；当时新 MCP 生产传输 healthy、四项 TCC true、账本与 Paint 源校验不变。Plugin `0.2.0+codex.20260924154944` 已安装；当时当前任务旧 MCP 仍旧 CA、GUI 验收待重启。**2026-09-25 已完成该重启与上述 Live 实机验收**，以本页当前增量及新验收记录为准。
- 未提交/推送或触发远端 Actions。详见 [分层验收记录](../validation/2026-09-24-task-visible-live-and-renewal.md)。接续顺序：新 Host Live/弹窗验收 → 延迟/输出及 capability 文案修正 → Paint V14 可编辑源文件持续推进。

## 正在执行的顺序

| 顺序 | 交付项 | 当前状态 / 下一步 |
|---|---|---|
| 1 | 焦点变化、窗口切换、重新接续 | 已补单次显式激活、异步完成/用户退让/最终事件收集、独立前台事实、旧观察失效；再补最小化恢复与前台分步，真实Host约105ms恢复Explorer。窗口展开仍未获得精确控件焦点时，显式点击地址栏后才发键。整Paint进程关闭、服务仍健康、GUI启动新Paint并重开原图均已验证。真实人工介入与异常窗口重用仍单列验收 |
| 2 | 语义动作性能 | 精确 runtime ID/祖先重验已落地、公开负向回归及 Paint/Explorer/文本实测通过；旧版仅一个有效基线，不声称完整 A/B。公共 observe 仍有 UIA 遍历延迟，继续第 3 项 |
| 3 | 可视化与操作通道分离 | capture_visual 已由重启后的真实 Host 加载并实测，不产生input frame；新版面积平均1024px预览保留本次细线，原生512px切片SHA升级前后相同。ROI source_region重验已实机画出第三个闭合菱形。公共语义 observe 仍需缩减全树遍历开销 |
| 4 | 连贯多步操作 | withInput 已补同target多wrapper独占、单调调度预算、重复ID/dedup停止、在途读/输入与异常留证；真实三步工具按钮批次约6.54s，另已用一个Host原生MCP JS单元完成两笔640ms轨迹，整批约5.33s，原生512px切片确认两个闭合菱形。缩略细线已修且实测；菜单focus/pointer身份表示继续修正，不称效率完全达标 |
| 5 | 完整真实验证与简洁交付 | 重启后真实Host已加载45ae版；agent重启后的首次查询自动单次重连成功，原操作记录未变。1200ms截止后的原生停止/一次租约清理成功，显式恢复仍保留不确定历史。最小化修订独立393默认/480全feature门禁通过并实测，无需再重启Host。原Paint PID2024已退出，新PID7372由GUI重开原图；文件与512px切片SHA均不变。另按新发现的窗口尺寸重绑，3次观察约712/591/616ms，只读截图约140ms，不算跨版本A/B。截图36步，历史失败全部保留 |
| 6 | Mac 受控端 | 已在真实 Codex Plugin 与 Paint S/BetterDisplay 虚拟屏上验证 CG 窗口发现/绑定、后台观察与绘图输入、显式移窗稳定回读、反馈光标和无输入帧的 `capture_visual`；active display UUID 已进入发现目录。Agent 四项 TCC true。Mac 显式激活、可靠跨进程面板关联、会话级 Live 叠层和 Paint V14 全量复刻仍未完成；见 2026-09-24 验证记录 |
| 7 | 跨端和架构收尾 | agent_binding从1592行纯拆分至根222行/子模块≤310行，76函数体和12类型保持；继续剩余模块债务、生产feature、多端故障隔离与资源上界。已有离线通过不能替代未测真实平台 |

## Mac 绘图应用实测（2026-09-14，进行中）

- 目标：内建屏上用 Freeform / Paint S 临摹窗口示意图并对比 MCP 体验；证据与对比表
  见 work/macos-mcp-draw-comparison-20260914/（work/ 为中间产物，不提交）。
- Freeform：后台观察/元素点击/拖拽派发可用；但"Draw with Pen"位于 Insert Shape 瞬态
  面板（AX visibility=unknown/occluded），element/pixel/checked 三路径分别以
  `visibility_unknown`/`stale_reference` 拒绝，无法进入画笔模式；选择模式下拖拽只框选。
  仿图未完成，画板仅留此前插入的少量对象（freeform-board-20260914.png）。
- Paint S（沙盒）：窗口/画布可用；形状工具可创建对象（图层与尺寸可读），但默认
  Border:None 且颜色/样式面板为独立瞬态 UI 不可达；新建文档模态尺寸面板不可完成
  （`capability_unavailable` owner-chain 未实现、sheet AX `window_missing`），只能以
  打开已有图片绕过。仿图未完成（paint-s-window-region.png）。
- 对照 Paintbrush（非沙盒）同一路径已完成 29 笔仿图与形状版仿图 → 差别主要来自
  应用 UI 结构（AX 暴露度、瞬态面板、沙盒、模态窗口）。
- 已修复并部署（本机 agent abd74948，离线门禁 fmt/clippy/test 全绿，提交 84bacf9/
  2fb57b5/1aa6d74）：
  ① 身份改用 boot 秒级（修复 kern.boottime 微秒漂移引发的全量 session_mismatch）；
  ② 窗口解析支持 AX 子级 sheet/对话框（修复模态面板 window_missing，使其可观察可操作）；
  ③ 窗口发现/绑定携带所属显示器（id/built_in/bounds）。
- 授权显示器**放置**（提交随本轮，实测通过）：策略开启时，绑定落在其他屏的窗口会先经原生
  AXPosition 放到授权屏（无合成输入、无激活），原生复查通过才绑定并在响应里报告
  `placed`；放不动则拒绝。实测：TextEdit 打开时在扩展屏（built_in:false）→ 绑定后被放到
  内建屏（bounds 306,1190 / display id:1）并绑定成功；已在内建屏的 Paint S 窗口
  `placed=null` 不多余移动。说明：应用启动本身仍由 Host/macOS 决定落点（macOS
  launch_application 未实现），首个绑定即完成归位。
- 授权显示器门槛（已实现+实测，提交随本轮）：macOS 平台策略新增可选
  `platform.authorized_display={built_in,id?}`；绑定前校验窗口所属显示器，不匹配或无
  唯一归属即拒绝 `unauthorized_display`（不绑定、不输入）。实测：扩展屏（built_in:false）
  的 TextEdit 被拒；内建屏 Paint S 正常绑定。已部署（agent a7d6ee11，本机 agent.json 已开
  启该策略）。窗口**移动/放置**原语仍需新的 MCP 工具面（工具清单为固定 19 项且带历史录
  制校验），另列。
- 显示器归属实测：Paint S 当前唯一文档窗口 display={id:1,built_in:true}（内建屏）。
  落点机制：macOS 主显示器=外接 IG27Q，未定位的新窗口由系统/应用放在主显示器
  （首启 Start 面板曾出现在扩展屏），随后应用会恢复其保存位置（Prefs 中
  StartOpenPanel 保存的是内建屏坐标）。macOS 尚无启动/放置原语
  （launch_application 未实现），Host `open -a` 只能接受系统落点。
- macOS 后台启动·实现方案（本轮调研+读码结论，下一步实施；不改 MCP 工具面）：工具已存在
  （computer.launch_application/lifecycle_preflight/lifecycle_receipt，19 项不变）；rwi-core
  的 lifecycle 为通用编排（Engine::launch_application → backend.lifecycle_grant/deadline/
  driver + 共享 lifecycle::launch/preflight/receipt，含持久化预留与不重放），macOS 侧只需：
  ① LifecycleDriver：`LSOpenApplication` + `kLSLaunchDontSwitch|kLSLaunchAndHide`（可选
  `kLSLaunchNewInstance`）后台启动 + 原生 inventory（CGWindowList/进程）前后对比；
  ② 启动后 50ms 轮询发现新窗口 → 复用已实测的 AXPosition 放置（授权屏）+ 原生复查；
  ③ 不生效降级链标记：后台 → 独立屏/屏外 → 前台（disruptive 明示，体感输入化）。
  出处：Apple LSOpenApplication/LSLaunchFlags 文档、NSWorkspace.OpenConfiguration
  (activates=false/hides=true, silent.swift gist)、open -g/-j 对 Electron 类不生效的实测贴。
  **实测修正**：弃用 Carbon 路线 `LSOpenApplication` 在本机 SIGSEGV（已回退并留档）；已改用
  objc2（依赖树已有）调 AppKit `NSWorkspace.openApplicationAtURL:configuration:`——
  实测①（hides=true）：Calculator 后台启动、`lsappinfo front` 未变、状态 `(hidden)` ✓；
  实测②（hides=false + 快归位流水线）：后台启动 → 50ms watcher 捕获首个新窗口 →
  AXPosition 归位到内建屏 → 原生复查 bounds=(306,1190,230,408)、前台仍未变、全程 2.32s ✓。
  **已知约束**：hidden 启动的窗口不在 on-screen 发现范围（watcher 找不到），故流水线以
  "可见但不抢焦点"启动、隐藏作为后续独立步骤。
- 待实现（用户要求，高优先级）：受控的窗口移动/放置原语（将目标窗口强制放到授权
  显示器），并把"仅授权显示器"作为默认可操作门槛；③ 的识别已就绪，可作为策略输入。
- 弹窗/对话框实测（2026-09-14 续，提交 98a37fd）：Paint S 的 "Open" 面板（模态 sheet，
  内建屏）修复前绑定后观察 `window_missing`；经 AX 实机诊断确认它既不在 AXWindows 也
  不在窗口子级、只暴露为应用 AXFocusedWindow，修复后绑定+观察成功（Cancel/Open/Where/
  sidebar 等控件全部可达）。同时发现面板 AXModal 不可用会因"未知模态即拒绝"被误伤，
  已改为：未知模态仅当该窗口正是应用聚焦窗口（即交互面本身）才放行，否则保持 fail-closed。
  Cancel 点击的端到端复核未完成（面板在复核前已被关闭，重开采样窗口内未再出现）——下一轮
  首要项。
- 续测（提交 4015873，agent 3ca5e720）：面板输入前置条件已全部放行——观察
  `mutation_ready=true / blocked=false`，且 Cancel 点击两次均 `dispatch: returned`
  （native_dispatch_entered=true，修复前是 window_missing/visibility_unknown/not ready）。
  但点击后的**面板未被关闭**（延迟复查仍在，且期间 CGWindowID 13550→13725 变化一次）：
  即"能派发、未生效"。已知事实：面板是应用 AXFocusedWindow、元素点/窗口局部坐标正确、
  CGEventPostToPid 无 OS 回执。下一轮方向：确认应用是否处于 active/key 状态（必要时补
  key-window 前置）、并评估用原生 AXPress 作为后台对话框按钮的回退动作。
- 续测 2（同日）：`double_click` 派发成功但面板仍未关闭；用 Host `open -a` 真实激活
  Paint S 后再点一次 Cancel，依然"派发成功、无效果"——排除"应用非 active"假设。
  同一交付路径在**普通窗口**上是有效的（此前 Paint S 主窗口的工具切换/形状绘制均生效），
  差异集中在 **sheet/panel 窗口的事件路由**：候选修复方向 =（a）把事件按父窗口号投递并用
  父窗口局部坐标（sheet 可能在父窗口事件路径内转发），（b）为对话框控件提供原生 AXPress
  动作回退（VoiceOver 同源，不依赖合成事件路由）。
- 判定实验（提交 22bbc67）：在实机诊断中对同一面板的 "Cancel" 按钮执行原生
  `AXUIElementPerformAction(AXPress)` → 返回 0（kAXErrorSuccess），**面板随即关闭、只剩
  文档窗口**。结论：sheet/panel 控件的**原生 AX 动作路径可用**，合成点击路径对该类窗口
  无效。实现（提交 2e05a56，不改动 MCP 工具 schema）：macOS 后端在 `click` 时先判定"该
  窗口是否不在应用 AXWindows 中"（即合成事件到不了的 sheet/panel），是则对同一接地元素
  执行原生 `AXPress`，保留元素身份/可见性/启用/模态/租约/不重放校验，且不发送合成事件与
  primer。**端到端验证通过**：经 MCP 常规 `computer.act`(click) 关闭 Paint S "Open" 面板，
  复查只剩文档窗口。模态对话框链条（发现→绑定→观察→校验→派发→生效）全线打通。
- 本轮未完成：sheet 修复的端到端模态验证、独立验证子会话、Mac 视觉反馈（AI 光标层）、
  正式验收文档与总提交。

## PUA Loop 验收（2026-09-15，Oracle 通过）

- 验收命令（冻结于 .claude/pua-loop-state.md）：`bash work/pua-loop/verify-mac-apps.sh`
  → **ORACLE_OK / exit 0**；证据：`work/pua-loop/evidence-*.json` 与 history.jsonl（8 轮）。
- 覆盖（其他应用不纳入）：Paint S → 后台启动/落授权屏/绑定/观察(77 元素)/点击 Add Image →
  面板出现并可观察(Cancel/Open/Where…) → Cancel 关闭（原生动作）；Freeform → 板窗口绑定/
  观察(Insert Shape 等) → 点击 Insert Shape → 弹层打开(Draw with Pen) → 画布点击关闭。
- 过程中修复的产品缺陷（提交 b30827e）：
  ① 恢复死锁：combined-session 陈旧键(118)不再阻断恢复（硬件源/按钮/修饰键仍 fail-closed）；
  ② 非主窗口点击一律走原生 AXPress（合成点击对 sheet/panel "能派发不生效"）；
  ③ 输入域 fence 跨会话/重启持久的问题随之解开（配合 recover_input）。
- 明确未纳入：Freeform 画笔（Draw with Pen）点击与自由绘制仍受瞬态弹层可见性限制；
  Paint S 画笔/样式可见性；均记录为后续项，不冒充已完成。

## 弹窗一等交付实测（2026-09-15，#3）

- 场景：用户在 Paint S 里打开了系统文件选择面板（Finder 选文件弹窗）。
- 实测：该弹窗是**独立进程窗口**（CG 层可发现，owner pid ≠ 宿主应用）；绑定它时触发
  `unauthorized_display: Native placement did not move the window onto the authorized
  display; not bound.` —— 面板落在非授权屏且 **AXPosition 对系统面板不生效（不可搬移）**，
  已实测的授权屏策略因此 fail-closed 拒绝绑定（不绑定、不输入）。
- 结论与待决：① 授权屏策略按预期保护了"只在 MacBook 屏操作"的要求；② 暴露真实限制：
  系统面板可能不可搬移 → 需要设计"系统面板例外/显式豁免"策略（配置项或一次性授权），
  或由用户在正确屏幕上重开；③ 已在授权屏上的面板路径（bind+observe+AXPress）此前已实测可用。
- 伴随：`role`/`actions`/`enabled`/`subrole` 四项交付已上线（67/67、37/57、34/40、AXStandardWindow
  实测），动作白名单与派发路径均有活体回执。

## 事故与修复项：授权屏放置会作用于被选中的任意窗口（2026-09-15）

- 经过：调用方用一个宽松的标题匹配（"open"）误选中用户自己的 OpenCode 窗口；`bind_window`
  在授权屏策略下**先执行了 AX 归位移动**，随后因窗口(2048 宽)无法完全落入内建屏而判定
  `unauthorized_display` 并拒绝绑定。窗口被移动且不可逆还原（未记录原始坐标），已向用户披露。
- 缺陷 1（安全）：放置属于**有副作用的动作**，却由"绑定尝试"隐式触发；应对齐"无激活/无输入"
  的只读语义——**放置必须显式选择**（例如 selection 中显式放置请求或独立原语），不能因策略
  在绑定路径里自动执行。
- 缺陷 2（健壮性）：窗口大于目标屏时应**在移动前**判定不可放置（预检尺寸），而不是移动后
  再以"未归位"拒绝——避免"动了一半"的中间态。
- 缺陷 3（可用性）：缺少显式的"把窗口移到指定屏 X"原语；用户/agent 无法主动纠正窗口位置。
- 修复顺序：缺陷 2（预检，小）→ 缺陷 1（显式化放置，中）→ 缺陷 3（显式移动原语，中）。

## #3a 显式窗口移动原语 · 可行性判定（2026-09-15）

- 关键结论：**新增 MCP 工具不会破坏历史录制校验**——`startup_diagnostic.rs` 与
  `orchestration/mcp.rs` 的 `tools.len()!=19`/`schema_sha()` 校验读的是**历史 fixture 自身**
  （自洽校验），rwi-mcp 网关侧未发现对实时工具目录的数量/哈希断言。
- **施工清单（按序照单执行，每步一编译）**：
  1) `crates/rwi-core/src/lib.rs`：新增引擎方法 `move_window(target, lease, reference, display)` ——
     参数借 `Resolved`（元素/像素接地引用）+ 目标显示器（`built_in` 或 `id`）；语义=原生移动，
     含尺寸预检、失败 fail-closed、持久台账（复用 act 的 journal 路径与 request_id 去重）。
  2) `crates/rwi-macos/src/native/metadata.rs`：已具 `place_window_on`（含 `placement_impossible`
     预检）→ 仅需暴露一个"按显示器 id/内置判定"的包装与 `Display` 查找。
  3) `crates/rwi-windows/src/...`：同名后端方法返回显式不支持（fail-closed，不静默）。
  4) `crates/rwi-agent/src/runtime`：在工具目录（`catalog::executable/validate`）注册
     `computer.move_window`（write 工具，需 input 授权与租约），并加入 `capabilities.rs`
     的工具清单；执行分支调用引擎方法。
  5) `crates/rwi-mcp/src/server/mod.rs`：注册 `#[tool] computer.move_window`（args：
     target/lease/request_id + reference + display 选择），走既有 Prepare/Execute。
  6) 验收：`work/pua-loop/live-acceptance.sh` 增用例——把测试窗口在授权屏↔非授权屏往返一次，
     证据 JSON 落盘；Windows 侧仅断言"显式不支持"。
- **改动面（已勘定，比预想小）**：设备线协议是 **tool 泛型**（`Call::Prepare{tool,arguments}` /
  `Call::Execute{operation_ref}` 按工具名路由，无 per-operation 枚举），所以不需要动
  device.rs 的 Call/Reply；实现集中在：① rwi-mcp `#[tool]` 注册（args 结构 + 描述）；
  ② agent 侧按工具名注册执行器（runtime/execution + operation Registry）；③ 引擎方法
  （rwi-core）+ macOS 后端（复用 `place_window_on`，含尺寸预检与 fail-closed）；
  ④ Windows 明确不支持；⑤ 验收脚本用例（跨屏往返 + 证据 JSON）。
- 实现路径（跨 crate，一步一验）：① rwi-mcp 注册 `computer.move_window`
  （target/lease/request_id + 目标窗口引用 + 目标显示器 id 或 built_in + 可选 y/x 锚点）；
  ② 网关路由 → 设备线 Call 变体 → agent 分发；③ 引擎方法 + macOS 后端实现
  （复用已实测的 AX `AXPosition` 放置：`place_window_on` + 尺寸预检，失败 fail-closed、
  台账留证、不重放）；④ Windows 后端 fail-closed 明示不支持；⑤ 验收脚本加用例
  （把测试窗口在授权屏与非授权屏之间往返一次，证据 JSON 落盘）。
- 过渡方案（已可用，operator 级显式）：`authorized_display.place_on_bind=true` 仅在对
  "绑定即归位"有明确意图时开启；默认关闭（事故修复 3cc47e7）。

## 已有基础，不重复从零做

- 独立 headless Rust Windows agent、设备 mTLS、全局 MCP；当前通用 Skill 为源码/项目镜像，旧 Plugin 包仅属历史验收，不冒充全局 Plugin/Skill 安装。
- 原生 screenshot/UIA/鼠标/键盘、菱形常驻 Pointer、单笔多点拖拽。
- 同资源租约、持久化不重放、连接复用、compact 元数据与原图按引用取回。
- 原生 Paint 图标绘制；后续 PNG 副本保存/重开哈希一致；Explorer 原生操作。
- Git 主线根 workspace、功能分支、可回滚小提交；正式 UIOS 验收未宣称完成。

## 完成口径

- 每项必须有实现、回归及适用的真实入口证据，才移为完成。
- Linux/移动端/IoT 遵循 ADR 的平台分级，不提前创建空实现或承诺不可用 OS API；
  尚无已分配实机的能力不填“已验证”。它们不阻止已分配 Windows/Mac 的持续实测。
- 不请求虚构的五分钟/一小时总槽位；当前 VM 授权无理论时限。实际单次操作、
  租约和取消仍有界；用户正在输入/切焦点时退让，不持有输入租约做离线开发。
- 最终主文档以“步骤—截图—结果—问题”顺序展示；技术日志、hash 和长表放附录。
  截图不提交 Git，不将旧截图标为本轮新验证。

**整体仍在实施中。** 本文件是持续状态表，不是缩小范围后的完成声明。

## #3a 完成记录：显式窗口移动原语（2026-09-15）

- 交付：`computer.move_window`（lease + request_id + 持久台账；幂等放置；不按键、不夺焦、
  不重放）→ `Engine::move_window`（先写 uncertain 预留、指纹冲突 `idempotency_conflict`）
  → `Backend::move_window`（默认 fail-closed，Windows/fixture 显式不支持）
  → macOS `NativeMacDesktop`/`NativeMac` 经 `place_window_on` 预检 + 原生回读。
- 新增窗口级定位器：`computer.resolve {kind:"window"}` → `placement_only` 引用（无需可见/未遮挡），
  输入路径拒绝之（`invalid_reference_class`）——防止窗口中心被误派发点击。
- 行为变更（已披露）：`place_on_bind=false` 时 `bind_window` 不再拒绝非授权屏窗口，也不再隐式移动；
  选择本身无原生副作用。此变更修掉活体发现的**单向陷阱**：窗口被显式移到外接屏后，原先
  无法再绑定/观察/移回（遮挡还会让元素引用永久不可解析）。
- 活体验收：`docs/validation/move-window-acceptance.py` → 16/16 PASS（跨屏往返 + discover 回读 +
  `dispatched_again=false` 重放证明 + 失败码负例），证据 `docs/validation/evidence-move-window-20260915.json`。
- 提交：`3baeb67`（初版接线）、`4ca5fb9`（台账 + 窗口定位器 + 绑定语义）、`bedaa28`（验收归档）。
- 运维注记：macOS 覆盖安装二进制需 `rm`+`cp`（原地 `cp` 会导致"同 sha 但静默不可执行"）。

## #3b 完成记录：弹窗一等交付（2026-09-15）

- 交付：`computer.observe` 新增 `popups` 清单（window/title/role/subrole/kind/bounds/display），
  来源与绑定同一张 AX 面（AXWindows + 子 sheet/dialog + focused/main 接力），
  覆盖非前台弹窗；用途不猜（kind=unknown、subrole=null 原样上报），AX 缺标题/几何时用
  window server 的事实值补齐。
- 结构：rwi-core `Popup` + `popup_kind`（纯函数 + 单测）、`Observation.popups`、
  `Backend::popups` 默认空（Windows/fixture 显式不实现）；rwi-macos 盘点 + display 富化；
  `Observed` 包装层转发。
- 系统面板策略：#3a 的 bind 变更已解开"跨屏面板被拒"的死结（选择无副作用）；面板不可搬移时
  move 回执如实报告实际 bounds/display（不以请求为准）。此点为文档级结论，未新增 fail-closed 检查，
  避免过度严格重现陷阱。
- 活体验收：`docs/validation/popup-acceptance.py` → 13/13 PASS（清单基线 → Add Image 开出面板 →
  下一次 observe 即交付 `cgwindow:N` kind=unknown + 事实标题 "Open" → owned_popup 绑定 → Cancel 关闭），
  证据 `docs/validation/evidence-popup-1789462163.json`。
- 提交：`3b83a8b`（代码）、`50fa1c2`（验收）。

## #4 完成记录：AI 光标视觉反馈层（2026-09-15）

- 交付：`computer.pointer_feedback {target, visible, point?}` + 每次成功 act 自动在动作点显示标记。
  实现为无边框、点击穿透、永不夺焦的 AppKit 窗口（accessory 策略，level 1000，标题 `RWI AI Cursor`），
  纯观感：不派发输入、不动真实光标、不改变前台。空闲约 45s 自动隐藏；回执同步
  （created/visible/point/last_error 为应用后状态）。
- 结构：rwi-macos `overlay`（命令通道 + 主线程泵 + 有界等待 ack；AppKit 只在进程主线程操作）
  → agent 主线程改为运行 bounded CFRunLoop 泵、服务器移至独立线程（观察者随服务器退出）
  → `Backend::feedback` 默认 fail-closed（Windows/fixture 不实现）→ 目录/执行/能力/MCP 全线注册。
- 活体验收：`docs/validation/pointer-feedback-acceptance.py` → 7/7 PASS（同步回执、discover 精确回读
  [387,1287,26,26] 内建屏、`screencapture -l` 像素证据 6395B、隐藏回读、残留模态清理、
  自动跟随动作点 [1575,1511]），证据 `docs/validation/evidence-pointer-feedback-1789463676.json`。
- 附带知识（已入 Skill）：模态弹窗开启时应用工具栏按钮 `enabled=false`，act 以
  `input_boundary_changed (enabled_disabled)` 正确 fail-closed —— 先关模态再操作。
- 提交：`ea6a819`（代码）、`75ad4d5`（验收）。

## #4 追加：跨平台同源材质（2026-09-15 晚）

- 用户要求"结合 win 版光标，不得平台割裂"→ 把 Win 版 `pointer_feedback` 的
  `material.rs`/`motion.rs` 抽为共享 crate **`rwi-pointer`**（93 个原测试随迁全绿，
  Win 侧原位重导出、呈现端零改动）；mac 端 overlay 改用同一材质渲染为 CALayer
  contents，DPI 由窗体的 `backingScaleFactor` 决定（Retina=192，1:1 锐利）。
- 活体验收仍 7/7 PASS（窗口 [320,1220,160,160]、像素证据 55KB、act 自动跟随）；
  演示图存档 `docs/validation/demo-a1-cursor.png`（sprite）与 `demo-a1-context.png`（环境照）。
- 提交：`acca9fd`（架构移动：抽 crate）、随后一条（mac 呈现 + 验收）。

## #5 完成记录：接管/占用 UX（2026-09-15 晚）

- 用户介入让位：macOS 输入派发前检查"真实点击/按键"的间隔（CGEventSource 组合会话态，
  左/右/其它鼠标按下 + KeyDown；纯移动不设门），1.2s 内有人操作即 `user_active` fail-closed，
  不排队、不重放；实机验证（用户正打字时 Add Image 被拒并留痕）。
- 操作日志可达：每次 act 追加一行到按 principal 的 `operations.jsonl`，`computer.targets` →
  `devices[].state.recent_operations` 交付有界尾部（尝试事实，非效果断言）。
- 能力对齐：capabilities 增加 `pointer_feedback`（含 material/dpi/visible/point）与
  `user_input_recent_seconds`（与 Win 版 `pointer_feedback.status()` 对齐）。
- 设计取舍（如实记录）：不新增"RWI 正在接管"横幅窗——本产品是背景优先，存在感由 A1 透镜
  （持久/自动跟随）+ 能力项 + 操作日志承担；gated 期间连"关面板"也会等用户停手（实测）。
- 验收：`docs/validation/takeover-acceptance.py` → 7/7 PASS（证据 evidence-takeover-1789464892.json）。
- 提交：行为提交 + 验收提交（见 git log）。

## 坐标系主线（2026-09-15 收尾状态，最高优先级）

**已确认（可依赖）**
- 采用**微信截图坐标系**（目标显示器左上原点、y 朝下、pt）；用户实测屏幕左上角=(0,0)。
- 画布局部(0,0) ↔ 全局 pt (729.31,1610.95)（用户读 Paint S 状态栏 + RWI 光标探针一次配对，
  与 PIL 独立推导 (729,1609) 吻合）；换算 `global = (729.31,1610.95) + canvas_px×0.5`。
- 窗口图像 scale=2.000；`pixel_to_desktop` 由当次"窗口 rect + 图像尺寸"推导（无硬编码）。
- 控件点击坐标正确：用场景元素 `point`（全局 pt）直接点，实测命中各自按钮
  （926→画出直线、963→图章形状组 等；用户的"按图标验证"方法有效）。
- A1 透镜每次 act 自动显示在动作点 → 用户可实时目视判定"点在哪"（人工坐标 oracle）。

**待办（实现优先）**
1. act/drag 回执插桩 `press_point_pt` / `anchor_element` → 定位 ≈(−100,−47)pt 按下点偏移。
2. `computer.ink_delta`（规范见 docs/architecture/macos-coordinate-model.md §13）→ 标定/落笔自检自动化。
3. §6 捕获区域贯通（消除非等比带失真）；拓扑（显示器集合）入 native_epoch 并热插拔即失效。
4. JS 车道放行 #3a/#4/#5 新工具。
5. 工具身份全表（矩形/圆角/椭圆/直线/橡皮…）——每单元 ≤3 个工具（工具级超时 ≈15s）。
6. 清理试验残迹 → 按 98 图元清单落笔 → ink self-check → 用户微信坐标复核（≤1pt）。

## 复刻子代理复核 + 用户新要求（2026-09-16）

**子代理有效产出**（采纳）
- 复刻成品与对比：`docs/validation/replica-final-20260916-164008.png`（1220×728 干净裁剪）、
  `replica-comparison-20260916-164008.png`（并排）、`replica-overlay-20260916-164008.png`（50% 叠加）。
- 映射复核：画布原点图像 px (894,838)（与我实测 (894,842) 差 4px）、scale=2.000、两点探针 0 误差 ✓
  → 说明坐标模型与画布映射**已可用** ✓。
- 98 图元全部派发、**78 个验证在原位** ✓；20 个被"随后移动"。
- 根因（有价值）：**Paint S 在失焦/回焦时把当前工具重置为 Arrow** → 后续 drag 变成框选，
  再下一次 drag 就"搬动选区" ✗（与我们此前踩到的选中/蚂蚁线问题同源）。
- 另一发现：**`Picked Color` 面板（同 pid 的第二个 AX 窗口）会静默阻塞主窗口输入** ✓
  （即先前"应用突然不接受输入"的谜团）。
**子代理越界/误判**（不采纳）
- 其"后台输入未被投递、只有 act_checked 可用"的结论与我们已验证事实矛盾 ✗
  （吸管采样与深红落笔都在后台成功改变像素 ✓）；其失败实为"工具被重置/框选"所致 ✓。
- 它不应点评/设计 RWI 实现 ✗ —— 子代理职责 = **按工具面与工具描述操作**，报告现象而非改架构。
  → 后续子代理任务模板加入硬规则：禁止分析或提议实现改动，只操作 + 报告观察。

**用户新要求（待实现）**
- **颜色选择器（第一个按钮）弹窗总是落在主屏**，应"及时移回 App 主窗口所在显示器"。
  设计：面板类窗口（owned_popup）的归属策略——当面板所在显示器 ≠ 其 owner 主窗口显示器时，
  由 RWI 在**显式**流程内将其移回（等价 `computer.move_window`，但由实现检测而非依赖 agent 察觉）；
  与"隐式放置默认关闭"的既有原则一致：仅对**由 RWI 操作引发的面板**生效，并在回执中留痕。

## 复刻 v2（量测版）结果：低保真 + 根因全部指向 RWI 实现缺陷（2026-09-16）

- 产出（**诊断证据，不是验收交付**）：`docs/validation/replica-v2-{final,comparison,overlay}-20260916-194418.png`；
  118 图元全部派发（ack=returned），但**仅 18/118** 落在计划位置 3px 内 ✗（mean coverage 0.339）。
- 五个主导根因（均为**产品级缺陷**，非操作失误）：
  1. **选中态无法可靠清除** ✗：`act_checked` 点画布元素、Arrow/空点、Escape 全部失败
     （Escape 报 `keyboard_target_not_focused` —— 键盘路径要求"精确聚焦元素"，对窗口级动作不适用）。
  2. **工具态不可见** ✗：Paint S 失焦会把工具重置为 Arrow → 下一次 drag 变成"移动选区"，
     已画好的形状整组被搬走（实测位移 ≈(+163,+200) canvas px）；RWI 侧没有任何"当前工具"事实可查。
  3. **选项行漂移** ✗：启用/禁用项会让行内容重排（~150–250 image px），按旧场景点会打到邻居控件。
  4. **同 pid 的 `Picked Color` 面板静默吞掉主窗口输入** ✗（窗口不重绘、pixel act 全 stale）。
  5. `native_press_rejected`（对已激活的 radio / 已勾选的 checkbox 再 AXPress）→ 输入域被 fence ✗。
- **修复方向（实现层，高杠杆且改动小）**：
  - **场景元素增补 `selected` / `value`（AXSelected / AXValue）**：让"当前工具是哪个"与
    "现在是否有选区"成为可读事实 → 模型可在每次落笔前校验工具、在落笔前后确认选区状态 ✓✓。
  - **窗口级键盘路径**：允许把 Escape/方向键等投递给"绑定窗口"而非要求精确聚焦元素 ✓。
  - **面板跟随归属**（已在列）：RWI 引发的面板落到别的显示器 → 显式移回 owner 所在显示器 ✓。
  - 事件读侧：布局变化后元素的 AX 位置可能滞后 → 以"回读裁剪"为准（操作规范已记录 ✓）。

## 事故：MCP 连不上（2026-09-17/18）——配对证书过期

**现象**：`computer.targets` 返回 `device_connection_failed: certificate expired
(verification time 1789694878, not valid after 1789618537)`；随后（重签后）变为 `BadSignature`。
win11-vm 侧为 `device_connect_timeout`（VM 未启动，属预期）。

**根因**：9/15 配对的证书有效期仅约 43h（3 天窗口），到期后适配器→agent 的 TLS 校验失败。
**处置（已完成）**：
1. `rwi-link-provision --profile-dir <AP>/agent-mac-v1/pairing-20260917` 重新签发（新 CA/三身份 ✓，
   有效期至 1789954110 ≈ 3 天）。
2. `agent.json`：`identity.*` → `pairing-20260917/agent/*`；`principals[0]`(input) = 新 **model** 证书 pin
   `e3397cc2…`、`principals[1]`(observe) = 新 **controller** 证书 pin `caf7998f…`（旧配置已备份 `.bak-<ts>`）。
3. `client-v1/profile.json`：`devices[mac_host].identity.*` → `pairing-20260917/model/*`；
   `agent_pin` = 新 agent 证书 pin `efd82456…`。
4. 重启 rwi-agent ✓（实例 189417ab，监听正常）。
**剩余一步（需用户操作）**：**重启 omp/opencode** —— 正在运行的适配器进程仍持有旧 profile（内存），
必须重启后才会用新证书，否则一直 `BadSignature`。

**运维改进项**：配对有效期偏短（~3 天）→ 需“到期提醒/续签脚本/更长有效期”其一，
避免每次静默失效；另可加“证书将过期”能力项提示。

## MCP 配置事故：项目级"缺 type 覆盖"让 proxyman 一直 connecting（2026-09-18）

- 症状：omp/opencode 里 `proxyman`、`codegraph` 长时间 "still connecting"，只有 rcu 正常。
- 根因（proxyman）：此前为省上下文在**项目级** `opencode.json` 写了
  `{"mcp":{"proxyman":{"enabled":false}}}`（**没有 `type`**）。更新后的 omp 会把这类条目
  当成一个不完整/无法启动的服务器 → 一直 connecting ✗。
- 处置：删除项目级 `opencode.json`；改为在**全局**配置的 proxyman 条目上设 `"enabled": false`
  （保留完整 `type`/`command`，schema 合法）→ 期望显示为"已禁用"而非"连接中" ✓。
- 附带：给 codegraph 补 `"timeout": 30000`（rcu 本来就有 `timeout: 15000`，这也是三者差异之一 ✓）；
  `codegraph serve --mcp` 能正常启动（stdio 静默等待握手 ✓）。
- 备份：`~/.config/opencode/opencode.json.bak-<ts>`；如需恢复 proxyman，把它改回 `true` 并重启 omp。

## 设计原则：按钮字典是"缓存"，不是"使用前置条件"（2026-09-18）

- 用户提问：是否每个应用都要先做按钮/功能字典才能使用？
- **答复：不需要 ✗。** AX 本身就是通用字典：`computer.observe` 应给出
  role / name / actions / enabled / selected / value / point，让 agent 零前置知识即可操作任意应用 ✓。
  字典仅作**带来源与版本的缓存**（"实测学习所得"），绝不作为门槛 ✓。
- 本次之所以需要实证：Paint S 的**工具按钮匿名**（无 AXTitle ✗）——属该应用的无障碍缺口，
  不是通用情形 ✓。**产品修复（本日已实现）**：对**无名字**的元素补读 AXDescription/AXHelp
  （图标按钮通常在此提供功能名 ✓），且只对匿名元素读取以避免吃掉有界遍历预算 ✓；
  Element 新增 `description` 字段 ✓。
- 用户判断修正：我提出的"工具栏样式会切换"**很可能不成立** ✗；
  更可能是**文档/窗口状态陈旧**（检查器 Width 从 2144 变 1820 ✓）→ 便宜验证：关闭重开该文档后再 observe ✓。

## 观察到的应用级现象：同一应用的 AX 暴露面随"窗口/工具栏呈现形态"变化（2026-09-18）

- 事实：Paint S 在**工具行独占一行**的形态下，19 个工具按钮以 `AXRadioButton` 暴露 ✓；
  在**工具栏并入标题栏**的形态下（当前 ✓），`AXToolbar` 与具名组 `Tools` 仍在 ✓，但**子按钮全部不暴露** ✗。
- 排除项（均已实测）：遍历**时间预算** 750/1500→1500/3000ms ✗ 无效；遍历**深度上限** 8→16 ✗ 无效；
  **关闭重开文档** ✗ 无效（工具栏属窗口级 UI，不随文档复位 ✓）。
- 结论：这是**应用自身的呈现差异**（非我们的遍历限制、非 omp/MCP 配置 ✓）。深度上限位于
  `crates/rwi-macos/src/native.rs` 的 observe 遍历（产品实现 ✓），与 omp 配置无关 ✓。
- 产品含义：`computer.observe` 的**覆盖度必须自述**（本次遍历是否截断/元素是否可能缺失 ✓），
  并建议在"树明显不全"时以**截屏回读**为准（SKILL 已含该操作规范 ✓）。

## Paint S 微信窗口复刻（2026-09-19，本轮阶段交付）

**背景**：本机重启（boot/security session 变更）后，原先用于复刻的临时文档 `/private/tmp/white-canvas-2x.png`
被清空且**不可恢复**（无 Time Machine、无 APFS 快照、无 autosave 副本，检索清单见 §21）；仓库内的
计划（118 形状 + 28 形状）与全部素材仍在，故改用**位图恢复 + 许可证素材填充**路线。

**已交付（均在 `docs/validation/`）**
| 产物 | 说明 |
|---|---|
| `recovered-canvas-aligned-20260919.png` | 由重启前最后的整窗截图重建的画布（2000×679）；用**画作外框几何**定标，重裁后外框 bbox = 400..1568 / 0..678（与计划框差 ≤1px）✓ |
| `user-reference-latest-canvas-20260919.png` | 用户提供的"丢失前最新"参考图（归档） |
| `replica-v6-vs-user-reference-{comparison,overlay}-20260919.png` | 与参考图比对：2px 容差下双向吻合 91.3% / 84.4% ✓ |
| `replica-v6-icons-filled-{comparison,overlay}-20260919.png` | 图标填充后 |
| `replica-v7-colour-demo-comparison-20260919.png` | 颜色演示（GUI 设色被证据否定后的替代路线） |
| `canvas-coloured-20260919.png` / `replica-v8-coloured-{comparison,overlay}` | 颜色填充成品：6 区域**精确色匹配率 1.0000**（一处 0.9525 系被选中行覆盖）；**墨迹零改动** ✓ |
| `canvas-text-filled-20260919.png` / `replica-v9-text-{comparison,overlay}` | 文本填充成品：擦占位线 + 回贴源文字带（左栏标题/8 行文字列/右栏标题），与源 mean\|Δ\| = 2.6/5.0/5.3 ✓ |

**素材与许可**：腾讯 TDesign icons（`github.com/Tencent/tdesign-icons`，MIT）与 MDI（`cdn.jsdelivr.net/npm/@mdi/svg`，
Apache-2.0）；头像/卡片内容/文字带均取自**本地截图切图**（非公开素材未外部下载）。

**关键环境与规则（接手必读）**
- 本机 MCP agent 部署在 `~/Library/Application Support/RealComputerUse/agent-mac-v1/`；
  重启方式：`hub start rwi-agent-mac-host --config agent.json`（ready 端口 45129）。今日 `rwi-agent` 曾 **exit=1 两次**（无 stderr）。
- 显示环境会变：外接屏断开 → 内建屏变主屏且分辨率/窗口尺寸改变 → **每次操作前重新发现窗口并重量映射**，
  原点是"文档矩形/画作外框几何"，不是画布元素点（视图滚动时后者失效，见 §21）。
- 颜色 GUI 路线已被证据否定：色板（NSColorPanel）bind 成功但 observe `window_missing`（不在进程 AX 窗口表）✗；
  仅 **Pen/画笔类工具**激活时颜色井 enabled ✓。GUI 精确设色若要可行，需另找入口（Paint S 设置里有 "Autosave documents" 选项，未验证）。
- 绘制/导入细节、失败码、工具索引随窗口宽度变化等，见 `docs/architecture/macos-coordinate-model.md` §15–§28。

**最终画布（`canvas-final-20260919.png` / 对比见 `replica-v10-final-{comparison,overlay}-20260919.png`）**
- 第 1–6 行头像：第 1 行为截图切图，第 2–6 行由源图同一圆心（步距 115.6 源 px）切圆后按同一比例（0.6063）并入 ✓；
  第 7–8 行**源图本身无头像**（该处为列表底色 242,242,242），故画布同样留空 ✓（已核对源图逐行 patch）。
- 应用水印：两处文字水印区域已按"中性浅灰且非墨迹"规则置白 ✓（区域内 >250 亮度占比 0.896 / 0.731，残差为穿过该区的画作描边）；
- 底栏占位圆环：按 10 个槽位圆心的环带（r∈[13,19]）置白，移除 43 px 环带墨迹 ✓（槽位内图标保留）。

**尚未完成（后续接手项）**
1. 文本目前是"源图文字带回贴"（位图），非可编辑文本；如需可编辑需另设计（Text 工具 + 可写非敏感 AX 元素，本机未验证）；
2. 若需 GUI 内继续绘制（而非离线合成），需先解决"色板面板不可 AX 寻址"问题（见架构文档 §26；Paint S 设置含 "Autosave documents" 选项，未验证能否解锁画布背景色井）；
3. 底栏之外，`pill_chevron` 处存在"贴图 + 既有描边"重复（轻微），未处理。

### 复刻"取巧"自查与纠正（2026-09-19 晚，用户指出后）

用户指出最终图"像是把源截图的左右内容贴上去"，经自查确认**文本那一步确实取巧**：早期实现是把源截图的
**文字带像素**贴进画布（`replica-v9-text-*`），这不是复刻 ✗。已纠正为**渲染真实字形**（Hiragino Sans GB，
按源图行距/位置排版），并在文档里保留旧的取巧产物以便对照。

**逐项审计（当前 v11 = `canvas-final-v2-rendered-text-20260919.png`）**
| 内容 | 做法 | 是否合规 |
|---|---|---|
| 骨架/线条 | 重启前**我们自己画**的画布位图（`docs/validation/recovered-canvas-aligned-20260919.png`） | ✓ 自己的绘图 |
| 图标 | 下载腾讯 TDesign（MIT）/MDI（Apache-2.0）；phone/videocam 由截图切图 | ✓ 许可素材/按用户指示切图 |
| 头像（行 1–6） | 源截图**切圆**（非公开图片，用户明确要求只能切图） | ✓ 按指示 |
| 卡片内容（图片+文字混合） | 源截图裁切贴入（非公开图片） | ⚠️ 混合内容含文字，如需 100% 合规可把文字部分改为渲染 |
| 颜色 | 按源图采样色做区域平涂（6 区域精确匹配 1.0000，墨迹零改动） | ✓ 复刻配色 |
| 文本 | **渲染真实字形**（v11）；旧版为贴图像素 ✗ 已废弃 | ✓ 已纠正 |

**产物**：`docs/validation/replica-v11-rendered-text-{comparison,overlay}-20260919.png`、
`canvas-final-v2-rendered-text-20260919.png`；画布文件已写回并 Revert 刷新（应用内为 v11）。
**未完**：卡片内文字是否改为渲染、短横线占位与文字轻微重叠、`pill_chevron` 重复。

### 去取巧 v2：卡片改为"照片切图 + 渲染字形"（2026-09-19）

用户要求把卡片内容也改为纯复刻。已执行：
- **发现并修正一处几何错误**：早前把卡片内容贴图放在了 `canvas y 315..620`（中心 465），而计划几何里卡片在
  `(828.7,107.3)-(998.4,413.5)`（中心 260）——**贴低了约 205 px**，这也是"看着像贴图"的直接原因 ✗；
- 卡片整卡重铺：**照片只取源图照片区** `(746,216)-(1020,404)` 缩放为 166×114 贴入 (830,109) ✓（非公开图片，按指示切图）；
- 正文区（canvas 232..300）改为**渲染字形**（可辨认的两句 + 显式披露"其余文字不可辨认、不伪造"）✓；
- 暗带 `(830,306)-(998,413)` 平涂 33,33,32，并以字形渲染 `图文` 徽章与 `#被遗弃的玩具熊 展开` ✓；
- 文字带残线（保留行分隔线，阈值 ≥150px）与 `pill_chevron` 重复贴图已清理，chevron 改为矢量绘制 ✓。

**产物**：`docs/validation/canvas-final-v6-no-shortcuts-20260919.png`、
`replica-v12-clean-{comparison,overlay}-20260919.png`（左源图 / 右最终画布）。

### 用户澄清的贴图策略（2026-09-19，需长期遵守）

> "能复刻的部分尽量以**绘制图形**为主（用各种工具复刻出来）；完全不能复刻的部分可以**贴图**，
> 但要**保留那个图层**。"

据此调整：
1. **可复刻内容**（形状/线条/颜色/图标/文本）→ 必须绘制或**渲染字形**，不得贴源截图像素 ✗；
2. **不可复刻内容**（照片、原始插画、无法辨认的正文）→ **允许贴图** ✓，但必须作为**独立图像图层**存在
   （不要烤进底图）；
3. 已按此准备：卡片"照片+正文"从源图裁为独立图层素材 `assets/card-content-layer-166x191.png`（166×191），
   底图 `canvas-base-layered-20260919.png` 中该区域**已留白**（不烤入），目标落点中心 = canvas (913.5, 204.6)；
   导入方式沿用已验证的 Add Image 单文件流程 + `act_checked` 拖拽（`offset = pt_per_canvas_px × (target − 导入落点)`，
   导入落点 = 画布 AXScrollArea 元素点）。

**本轮受阻（如实）**：执行导入时 RWI 适配器链路退化（`computer.targets` 先返回空数组，随后 `devices: []`）——
本机 `rwi-agent` 进程仍在监听 45129，但适配器已无法描述设备；**这不是"导入成功"**。
下一步：链路恢复后重试导入（预期：文档中新出现名为 `Image` 的图层，且卡片照片/正文出现在 (830,109)-(996,300)）。

## Real World Interaction 更名（2026-09-19）

- 产品显示名：Real World Interaction；MCP 注册键：`real_world_interaction`；Skill/Plugin：`real-world-interaction`。
- GitHub 私有仓库已更名为 `DestroyedTeam/RealWorldInteraction`，origin 已更新。
- 本机源码根改为 `/Users/vincentadamnemessis/AI Projects/Real World Interaction`；运行目录改为 `~/Library/Application Support/RealWorldInteraction/`。旧目录为兼容符号链接，指向同一份源码/配对/防重放状态。
- Codex/OMP/OpenCode 注册改用新键与 `client-v1/bin/rwi-mcp`。新进程 initialize 自报 `real-world-interaction`，发现 26 个工具；只读 `computer.targets` 确认 mac-host available。
- 当前项目三个 Codex 任务标题已加 Real World Interaction 前缀；桌面项目显示名/根关联仍待处理（GUI 工具拒绝访问 Codex；CLI 项目库查无桌面项目 ID）。
- 第一批名称变更：fmt、workspace locked offline test（433 passed，10 ignored）、全特性 clippy 均通过。原始会话、迁移档案及历史验收结论保持原样；本轮未重新验收 Paint S v13。
- 下一批：Rust 包/二进制/JS 帮助器简称统一为 RWI；持久协议身份、证书 DNS 与历史状态路径保留兼容。

### 更名收尾状态（同日，覆盖上节未完成项）

- 10 个 Cargo 包/源码目录及二进制已统一为 `rwi-*`；JS 客户端文件及导出类统一为 `rwi-client.mjs` / `RwiClient`，worker 新全局 `rwi` 与兼容 `rcu` 指向同一对象。
- 共享与 Windows 回退字形已从 RCU 改为 RWI，macOS/Windows 窗口显示标题同步更新；尚未重启本机旧 agent，所以当前运行进程不据此宣称已切换视觉。
- **Codex 桌面项目名仍未完成**：本机应用用缓存覆盖了磁盘元数据修改；读取项目清单仍为旧名。任务标题已更名，关联项目 ID 保留。退出应用后可运行 `outputs/rename-20260919/finish-codex-project-rename.py`，再重新打开核验；脚本在应用仍运行时拒绝修改。
- **Windows 部署仍未完成**：只读设备发现返回 `device_connection_failed / device_connect_timeout`；未唤醒 VM，未更改其运行态。
- 旧文件夹兼容链接、既有 TLS DNS/ALPN、schema 字符串、环境变量和持久锁/日志路径有意保留。它们确保旧进程与新进程仍使用同一配对和输入域，不是第二份产品源码。
- 本轮主要推进统一命名与兼容迁移；Paint S v14 头像独立图层任务未执行，v13 历史业务证据未重新验收。

## 正式 Plugin 聚合（2026-09-19）

- 用户确认更名结果 OK；下一步交付为正式 Codex Plugin，然后继续 Paint S v14。
- 已创建并安装 `real-world-interaction@personal`：一个 Rust MCP 网关 + 通用路由/macOS/Windows 三个 Skill。规范源在 `integrations/codex/plugin/real-world-interaction/`。
- 主机打包仅渲染外部已安装二进制/profile 路径，不复制密钥/状态；生产入口不使用旧 task-bound exporter。
- Codex 独立 MCP 注册已关闭，Plugin 启用；OMP/OpenCode 仍独立注册 MCP，并加载同一套规范 Skill。旧项目内自动发现 Skill 已迁到 Plugin 引用资料，避免 Codex 重复发现。
- 新增跨设备输入句柄/显式 device_id 冲突与同平台多设备 artifact 碰撞回归；435 Rust 测试通过，10 ignored；全特性 clippy 通过；打包4项测试及3个Skill/Plugin校验通过。
- 当前任务未暴露安装后的 Plugin MCP 工具；正在核验宿主发现。v14 需要该原生工具入口后才能执行，未以旁路 GUI 或离线合成冒充 Plugin 操作。

### Plugin 宿主发现闭环

- 单独设置旧服务器 `enabled=false` 仍遮住同名 Plugin 服务器；已移除该 Codex 独立服务器表（私有原配置保存在 work/，未提交）。其他 Host 注册保留。
- 不持久化、不开模型回合的 Codex app-server 测试上下文报告 `pluginId=real-world-interaction@personal`、26 工具、`toolsError=null`，证明来自 Plugin 而非独立注册。证据：`docs/validation/2026-09-19-plugin-acceptance.json`。
- 当前任务刷新后已看到3个Plugin Skill，但本轮 callable tools 仍无其 MCP；需新的任务工具上下文才能继续 GUI。Skill 要求通过 Host 的插件原生入口进行验收，因此未改走 shell MCP 或其他 GUI 通道。
- v14 接续清单在 `docs/product/paint-v14-resume.md`；待 fresh discovery 验证当前文档，再处理第1–6行独立头像层。

### 接续任务 MCP 启动失败根因（2026-09-19）

- 新任务 `01a0b8fc-631c-7cc0-bbeb-c8681babfabf` 的所有外部 MCP 同时报 `No such file or directory`；默认 shell 不指定 workdir 也启动失败。
- 实查旧任务 cwd `/Users/vincentadamnemessis/AI Projects/Real Computer Use` 不存在；已恢复它到 `Real World Interaction` 的兼容符号链接。新任务并不能修复继承的不存在 cwd。
- 本机旧 `rcu-agent` PID24303 正常监听127.0.0.1:45129，由OMP broker托管。新 `rwi-mcp` 通过当前profile实际握手并得到 `mac-host available`、`input_domain_fenced=false`；旧名称不是当前通信失败原因，未无依据重启Agent。
- 重应用Plugin安装成功，但当前任务仍持有启动失败的工具清单；需要桌面Host刷新MCP连接或重新启动后复核，不再重复创建任务。
- 本輪是进程/传输诊断，尚未执行Paint v14 GUI。

### 本机 Agent 运行态更名完成，原生权限待用户确认

2026-09-19：旧rcu-agent已正常停止；新RWI Agent.app内rwi-agent由用户launchd运行，配置/日志命名同步。127.0.0.1:45129监听与原配对TLS握手通过，配置/身份/状态连续。独立进程尚无辅助功能、屏幕录制、输入监控权限；需要用户在系统设置授权RWI Agent.app，授权后再验证GUI能力，不能以mac-host available替代。详见 docs/validation/2026-09-19-rwi-agent-cutover.md。

### RWI Agent 权限与本任务原生工具恢复（2026-09-19）

用户已开辅助功能，并明确请求通过电脑界面开启另外两项权限。本轮在系统设置实际添加RWI Agent.app，确认输入监控与屏幕录制开关开启；随后SIGINT正常停止并用launchctl重新启动同一服务。新进程报告 accessibility/listen_event/post_event/screen_capture/screenshot_api 全部true。当前任务的26个Plugin MCP工具已出现，并通过其 computer.js → rwi.targets / computer.discover 实际调用验证。下一步按当前发现的Paint S窗口继续v14，不再要求另开会话。

### Paint v14 实景复核与捕获候选修正（2026-09-19）

- 经当前Plugin实际observe确认，Paint S `canvas-text-filled-20260919.png` 有两个Image层，但底图仍含一份卡片内容，与独立卡片重复；第1–6行头像未独立分层。不得继承v13历史报告作为现状。
- 背景控件受visibility_unknown阻挡，宿主Finder打开Paint S激活后，RWI重新观察确认Add Image可见。原生AXPress返回native_press_rejected，但发现已出现Open面板；未重放，随后通过computer.recover_input验证空闲并解除fence。
- Open面板需要fresh initial selection（当前macOS未实现owned_popup关系）；成功observe后发现截图混入主窗口且像素映射不可信，控件仍标记不可见。
- 实现macOS26 SCScreenshotConfiguration候选：显式display-logical sourceRect，includeChildWindows=false，SDR输出；旧系统保留旧接口。依据Apple sourceRect文档及本机SDK SCScreenshotManager.h。
- 436 Rust测试通过、10 ignored；fmt和全特性clippy通过。新候选已部署并保留旧Bundle备份，但**实时捕获修正尚未验收**。
- ad-hoc签名的DR包含cdhash，更新二进制后TCC旧权限不匹配；通过系统设置重新关联时，系统弹Touch ID/密码确认，等待用户亲自完成。未改TCC数据库或降低权限检查。
- 当前RWI候选服务在线，但辅助功能/屏幕录制/输入监控尚需重授；Paint仍停留于Open面板，未导入新头像、未修改画布。后续先恢复权限并验证候选截图，再解决面板命中；随后修复底图重复内容、完成独立头像层与v14验收。

### 2026-09-19 Paint v14 权限恢复接续

- 当前 Agent 控制/输入权限经 Plugin 原生查询已恢复（accessibility/listen_event/post_event=true）。
- 旧临时签名授权已按 RWI bundle ID 定向重置；屏幕录制还需通过设置上方列表加号重新加入当前应用包，CUA 的两个同名 Add 控件引用歧义，待用户打开该文件面板。
- Paint v14 头像独立层及截图修正现场验收尚未完成，未新增画布修改。详见 `docs/validation/2026-09-19-paint-v14-capture-candidate.md`。

### 2026-09-19 Paint S 后台行为对照

- 用户补齐授权并重启后，四项原生权限全部 true。
- CUA 成功取消 Open、切换 Line；RWI 能后台截图但控件全被观察层的 system-wide hit-test 标记遮挡。已提交应用范围命中测试候选，437测试通过，尚未部署/现场验收。
- 截图顶部裁切/底部空白仍需修复；设备聚合查询约5秒受离线Windows影响。完整时序、证据边界及接续项见 `docs/validation/2026-09-19-paint-background-comparison.md`。

### 2026-09-19 dac087b 已部署，等待系统认证

- release rwi-agent 编译成功，替换当前应用包可执行文件并验证签名，通过用户 LaunchAgent 启动。旧包备份 `work/deploy-dac087b/previous-bundle`；配置、配对、防重放状态未变。
- 原生查询 PID13929 / instance16a5fa6c-1f5d-4735-8e2f-fdd4cd9eb8c6：四项权限 false。当前 ad-hoc 签名 DR 绑定 cdhash，本机 `security find-identity -v -p codesigning` 返回0个有效签名身份。
- 按 bundle ID 定向重置三项旧权限；CUA 重连成功，打开控制权限 Add 后出现 Touch ID / 密码认证，等待用户确认。没有改动其他应用授权。
- 早上 OMP broker 托管旧 rcu-agent 与当前独立 launchd 启动路径不同；历史运行时 TCC attribution chain 尚无证据，不断言为模型差异或确定继承。
- 依据 Apple TN3127：ad-hoc DR绑定特定代码版本，稳定签名身份才是跨更新维持代码身份的正确方向。普通应用不能以自身调用静默批准TCC；可辅助系统设置流程，用户完成系统认证。

### 2026-09-19 统一图标与本地证书签名已安装

Plugin与RWI Agent使用同一生成式空间轨道/指针logo。Plugin重装成功，Agent通过新建RWI Local Development证书签名并部署；版本修改后仍通过旧DR验证。首次证书身份TCC授权及授权后跨更新实测待完成。详见 `docs/product/rwi-brand-and-local-signing.md`。

### 2026-09-19 固定签名授权保留实测通过（包更新范围）

- 四项权限全部恢复；同证书签名包build2→3替换重启后仍全部true，没有重复授权。范围为包元数据/签名更新，非新Rust二进制。
- 后台观察命中修正已现场验证工具栏visible=true。AXPress仍出现非零返回但观察到界面变化，未重放，已查询终态并安全恢复输入域；继续诊断错误分类/实际输入验证。Paint v14仍未完成。

### 2026-09-19 v14 实际导入驱动的输出与回执修正

- 精简JS摘要补齐macOS role、description后备名称、disabled、selected、value、AX actions，保留帧绑定与未知状态；不再输出空名工具并迫使模型反复取原始元数据。当前真实面板输出已观察到新字段。
- Rust AX非零返回保留错误码与effect unknown，不再一概称应用拒绝；无自动重发/CGEvent补发。
- JS对于dispatch=returned且无dispatch_error但system_accepted=null的macOS回执，保留未验证结果，不再伪造operation_failed；后续动作仍必须重新观察。
- fmt、438 Rust tests passed / 10 ignored、全目标全特性clippy通过；43 JS tests通过。
- 新Rust Agent已重编译、固定证书重签并部署；PID21909四项权限仍true，无再次授权。这次覆盖真实二进制更新，不只是应用包版本号变化。
- `v14-import-open-signed-20260919-02`普通click投递1492ms；独立discover证实Open cgwindow:5429出现，未重放。随后绑定13.6ms、观察543.6ms。
- 新Open面板当前仍hidden/occluded，主窗口工具栏已修复；说明应用范围命中不足以覆盖sandboxed panel代理。下一步诊断面板代理身份与窗口局部命中，不直接放宽检查。截图偏移/头像独立层仍待完成，未宣告v14通过。

### 2026-09-19 v14 全窗口截图边界修正

已部署保留native full-frame默认sourceRect的修正。真实Plugin截图确认Open面板顶部/底部完整；旧版重复裁剪导致的白带消失。重新打开面板的异步出现已独立只读复核，不重发输入。文件面板AX命中仍需诊断，头像导入尚未完成。详见2026-09-19-paint-v14-capture-candidate.md。

### 2026-09-19 文件面板命中根因证据

新增最多8条只读AX命中差异诊断，精简摘要默认不展开。真实Plugin观察显示面板壳5573和控件AX窗口5575不同，应用hit只返回AXSheet；窗口对象hit探测也不可用，未用未知结果授权输入。详见2026-09-19-paint-panel-ax-diagnostics.md。下一步应实现独立的精确AX语义动作验证，而非把几何命中兜底等同于真实hit。v14头像仍未导入。

### 2026-09-19 文件面板精确 AX 动作已落地

- 原生语义动作与指针引用分离；普通点击门禁保持。439测试通过，新增后端能力/禁用/状态变化/动作改变/去重负向覆盖。
- 已固定证书签名部署；Plugin AXPress真实取消旧Open并重新打开新Open，两步均独立观察确认，无重放。
- 面板按钮路径已打通。当前继续文件位置导航，尚未导入头像；不将Cancel/Add Image成功等同v14通过。

### 2026-09-19 v14 文件导航推进与XPC归属

- RWI已把文件面板导航到Home，Where值和截图均确认；AXOpen非零返回未被重放。
- AI Projects图标属于Apple openAndSavePanelService PID46633，而外层Paint PID2578，当前同PID限制在原生投递前正确停止。已拆分诊断错误并部署；未删除进程边界。
- 下一步实现绑定面板的受限XPC委托归属证明。画布未新增图像，v14仍未完成。

### 2026-09-19 授权交互流程的跨进程支持

用户澄清：文件面板、取色板、字体面板、权限弹窗和第三方集成可能由其他进程承载；不得把最初应用PID当作完整任务边界。关联托管UI与独立授权窗口分别处理，敏感系统确认仍需用户参与。

- 首个已实现托管provider：来自精确绑定AX子树的Apple openAndSavePanelService对象，验证同UID、真实进程出生，以及Security框架对运行中代码的anchor apple + identifier校验。没有shell签名验证桥、没有全局搜索后放行整个helper。
- 元素身份加入真实owner进程出生，动作前再次校验provider。普通指针路径不扩大，其他provider未验证时保留显式发现/绑定或用户确认流程。
- 固定证书签名部署成功；440测试passed/10ignored，fmt/clippy通过。通过真实Plugin先进入AI Projects再进入Real World Interaction，Where值分别独立确认。AXOpen仍返回-25205但目录已改变，保留uncertain并查原操作/恢复输入域，从未重放。
- 当前停在项目根的Open面板。work目录可在截图中看到，但其控件位于当前128节点观察预算外，需要改善大目录的原生树预算/分页或位置导航；不能借坐标绕过。头像尚未导入，v14未验收。

### 2026-09-19 v14 首个头像独立层实际导入

已通过 RWI Plugin 导入 48×48 头像，截图确认第三个 Image 图层。文件面板滚动使用 CUA 对照辅助（578 ms 单次），不能算纯 RWI 闭环；RWI AXOpen 返回不确定后通过窗口消失与主画布独立观察确认导入，未重放。定位拖动仍被 stale_reference 在投递前拒绝，正在补充具体 grounding 诊断并修复错误封装丢字段。详见 docs/validation/2026-09-19-paint-v14-avatar-import.md。v14 尚未完成。

后续：grounding 诊断与 Agent 透传已部署，441 tests passed / 10 ignored、fmt/clippy通过，四项权限仍true。新 RWI 拖动返回但未观察到位移；CUA 单次对照也未确认位移，继续定位映射/对象交互问题，不宣称已修复。

### 2026-09-19 更新协作节奏与头像定位验证

用户明确：不按每轮对话提交/推送；先功能验证，再按完整节点提交。避免频繁 push 触发私有仓库 Actions；本轮不提交、不推送，不擅改远程 workflow。

CUA 对照检查 Object 菜单，确认此前处于 End Editing 状态；Transform 为原地变换模式，并非独立位置对话框。通过 CUA End Editing 退出该状态后，RWI 重新截图并执行唯一请求 v14-row1-object-mode-placement-20260919-01，900 ms 路径，实际截图确认 48×48 头像由第六行旁移至第一行，第三个 Image 图层保持。不能把 CUA 状态准备算作纯 RWI 闭环；但本次定位拖动确由 RWI 完成且已独立观察。下一步保存并验证后续独立层。

已保存原生 Paint Document：work/replica-verify-20260915/run6/paint-v14-row1-layer-20260919.paint（327011 bytes）。CUA 设置 Save As 名称和格式，RWI AXPress Save 唯一请求 v14-row1-save-paint-document-20260919-01 返回 -25204/uncertain；后续面板消失、主窗口标题改变、文件出现三项独立证据确认保存，没有重发。新截图仍显示三图层与第一行已定位头像。完整重开图层验证仍待执行。

### 2026-09-19 矩形样式读值缺口

继续对照原图处理重复卡片，不再反复微调首行头像。RWI 已切换 Rectangle，CUA 独立确认 Border=1、Fill=0、Rectangle=1；RWI 摘要此前均无value。根因是 native element_description 将 AXValue 仅作为 CFString 读取，CFNumber/CFBoolean 被丢弃。新增受原有 TextClass 门禁约束的标量转换，保留0/1/混合态2及小数，禁止未知/安全文本读值。尚未绘制覆盖层，避免把默认无填充/有边框矩形当修复成果。本轮不提交、不推送。

标量读值修正已固定证书签名部署，442 tests passed / 10 ignored，fmt/clippy通过。真实 Plugin 新观察确认 Border value=1、Fill value=0、Rectangle value=1、Round Rectangle value=0，与CUA对照一致；四项系统权限仍true。未更改远程、未提交。

### 2026-09-19 v14 重复卡片实际清理

通过 RWI 关闭 Border、打开 Fill，并用900ms原生拖动创建265×317聊天区遮盖矩形，独立观察确认新 Rectangle 图层。CUA 辅助两次 Send Backward，使其位于卡片和头像之下、底图之上；再通过原生调色板 Input Color Manually 设置RGB242（尚未完成源图像素级色差测量）。RWI 再创建170×144输入区遮盖矩形。当前共5图层（3 Image + 2 Rectangle），聊天区重复图片和输入区主要黑色尾块已遮盖；工具栏处仍有残留。没有删除原始底图。

另存为 work/replica-verify-20260915/run6/paint-v14-card-cleanup-20260919.paint（330900 bytes），原row1文件保留。CUA设置名称/格式，RWI执行唯一Save请求v14-card-cleanup-save-01；AX返回不确定后未重发，文件出现、Save消失、主窗口新标题与截图确认保存。此为混合通道真实任务进展，不宣称纯RWI闭环。剩余：工具栏残留、卡片完整内容和比例、图标文字样式、完整重开图层检查与最终对照。未提交/未推送。

### 2026-09-19 v14 完整卡片替换

核实已有素材 card-content-from-screenshot-place170x306.png 包含原图手机卡片的底部内容。RWI打开Add Image、精确AXOpen导入；CUA辅助文件面板滚动与End Editing。RWI依据当前预览映射计算桌面偏移（不再使用固定比例），请求v14-full-card-position-01将完整170×306卡片放到聊天区，实际截图确认底部黑色内容/导航栏可见、位于分隔线上方。现有6层，旧166×191截短卡片通过RWI图层眼睛开关隐藏（请求v14-hide-old-card-stable-mode-02）；未删除，截图眼睛变灰且完整卡片保留。第一次在编辑态下的隐藏请求在投递前被stale_reference拦截；先退出编辑再用新帧执行，无不确定输入重放。

CUA辅助保存现有paint-v14-card-cleanup-20260919.paint，文件由330900增至393480 bytes，SHA256=195232143c3b18f31e73cf0b0ec0ddd7eb8264e76af7fb251fb345864d3c0924。仍待：工具栏细条残留与图标复刻、全局字体/边框样式、重新打开验证及整体验收。本轮未提交或推送。

### 2026-09-19 v14 工具栏清理与原生形状重绘

RWI在独立新帧验证Rectangle=1后绘制185×40的工具栏遮盖矩形，旧黑色残留条消失。首次900ms拖动回执returned但截图未出现新层，未将其算为成功；后续重新核实工具状态、重新观察后另一有界绘制才确认新增矩形。

CUA辅助手动设置描边RGB20/20/20；RWI校验色井与无填充状态，绘制文件夹/图片/信封：3个矩形外框+7条线段（信封折线2、图片山峰2、文件夹标签3）。全部是原生可编辑对象，不是整图贴入；每步独立截图确认，当前约17个对象。剪刀、麦克风及其余红色占位图标尚未替换，不宣称工具栏完成。图标几何尚需最终对照微调。

CUA End Editing与保存后，原生截图显示3个黑色图标且原黑条消失；文件395754 bytes，SHA256 a68a4944b700f9ea6d8787265d43a7781bac425bf5fb60b11209624f752fc571。文件位置仍为work/replica-verify-20260915/run6/paint-v14-card-cleanup-20260919.paint。本轮没有代码提交/推送。

### 2026-09-19 v14 剪刀和麦克风可编辑对象

RWI先用43×34浅灰矩形清除剪刀处残余红色占位，再用2个椭圆+2条交叉线重绘剪刀；麦克风为8×17圆角矩形和5条支架线段。全部通过真实Plugin输入并逐步截图检查，未贴入新位图。现有约28个对象（含保留的隐藏旧卡片），工具栏表情和右侧红色占位仍未完成，当前几何是近似复刻而非像素级验收。

CUA只辅助End Editing和Save。保存文件397886 bytes，SHA256=e9f367519cddd95310d63a85553fc8babd381383d9d51d08da12035548bb58a2；RWI保存后截图确认剪刀、麦克风和原三个图标仍可见。尚待：其余图标/字体/边框，重开验证与最终对照。本轮无代码提交/推送。

### 2026-09-19 v14 表情、屏幕共享与时钟

RWI完成三处占位遮盖后，以原生椭圆/矩形/线段重绘表情（圆+双眼+三段嘴部）、时钟（圆+两指针）及屏幕共享（显示器+不透明手机+支架）。使用当前preview仿射映射计算路径，未直接复制控制端像素。保存后独立截图确认八个工具栏图标已呈黑色，仍有语音转文字与机器人两处红色占位，顶部/侧栏/整体字体线色亦未验收。几何仍为近似，不称1:1通过。

绘制后两次出现ax_attribute_unavailable只读失败；先查询原请求并新观察，已派发操作不重放。首次smiley-mask返回但未观察新增形状，后续独立确认状态再创建扩大范围遮盖。JS辅助函数已在调用外捕获读回异常，避免错误导致整个交互状态丢失，未改产品代码。CUA仅用于End Editing与Save。保存文件400543 bytes，SHA256=c8865647ec7aef0b7f105f6a7b0969edb510cff11e08fc0c152867e5582997a5。本轮未提交/推送。

### 2026-09-19 v14 工具栏剩余图标与重开验证

RWI完成语音转文字和机器人：2个遮盖矩形、圆角矩形主体、天线/双眼、麦克风支架及“文”字形线段。聊天输入工具栏10个主图标的红色占位均已替换；仅属近似几何重绘，尚缺精细弧度/小箭头等细节，不等同整体复刻达标。顶部及侧栏仍保留明显旧样式。

CUA辅助End Editing、Save、Close，再由File > Open Recent实际重开同一.paint文件。新窗口cgwindow:6491，bounds=[0,125,1220,527]，缩放重置100%，所有旧视图映射已作废。RWI重新discover/bind/observe，能看到Rectangle/Image等保留层以及重绘工具栏；独立请求v14-reopen-select-full-card-01单独选中完整卡片，截图左侧明确Width:170 Height:306。这确认重开后仍为独立可编辑卡片而不是扁平PNG。

保存文件403048 bytes，SHA256=5a9932a1270c7f50da2d1a22e59b5aa677cb38e43c3695a722033f59e68cfef7。当前选择完整卡片，后续绘制前先退出编辑、重新观察坐标和工具。剩余主项：顶部标题/搜索/按钮、侧栏图标和头像、原有红色边框线与字体样式、最终源图对照与导出；工具栏也仍需像素级微调。本轮未提交/推送。

### 2026-09-20 多显示器弹窗反馈与标题恢复

用户现场反馈：色彩弹窗曾出现在扩展屏，而不是MacBook内建屏；失去焦点后自动消失。此为用户观察，未取得当时弹窗窗口ID/owner/截图，不能写成已修复或据此判断唯一根因。新RWI发现主文档cgwindow:6491位于built_in=true的display1，bounds=[282,1190,1800,1131]；同PID当前只剩主文档，不能排除已消失/跨进程popover。后续调色需在触发后立即检查多屏与托管弹窗，不仅看主窗口截图，不因未见弹窗而重复输入。

中断前文本框唯一操作v14-title-textbox-current-layout-02回执returned，新观察确认Text层459×43已经存在且为空。没有重建文本框。CUA明确读取到焦点text entry area，填入“拉电线了诶嘿 (756)”并Escape；RWI截图确认独立标题文字层、22号黑色粗体。CUA保存完成，文件409694 bytes，SHA256=0f1aac441a56c5783c9dee0c18039649db014e1756bedfc70d780be04eac2795。本轮未提交/推送。

### 2026-09-20 用户Alt+Tab导致的误拦截修正

暂停搜索区绘制，优先修正用户报告：其他应用的全局修饰键不应当作Paint内的人机冲突。发现具体触发为AX效果不确定误设资源锁，恢复再检查全局HID；另有事件源使用HID共享状态的问题。已改Private source、pointer显式空flags，并只对原生AX“未持有按键资源”证据豁免资源恢复锁，保留uncertain/no-replay与真实清理失败锁。修正一个离线测试曾post到任意PID的问题，现为仅内存stamp测试。

443 tests passed / 10 ignored，fmt/clippy通过，固定证书重签部署且四项权限保持。真实Plugin已重新绑定并成功切换工具。用户持Alt+Tab的现场对照尚未完成；真正中断的CGEvent序列恢复仍为保守global fallback，后续需要RWI自身输入资源所有权证据，不能宣称所有后台并行问题已解决。详见docs/validation/2026-09-20-background-input-modifier-isolation.md。

搜索旧占位已被新Rectangle遮盖，灰色圆角搜索框与文字尚未绘制，当前工具Round Rectangle。该搜索遮盖尚未再次保存；标题已保存在此前409694-byte版本。未提交/推送。

### 2026-09-20 搜索区复刻与新输入隔离实测

RWI创建222×42浅灰圆角搜索底、14×14放大镜圆和手柄，保留为独立对象；CUA辅助设置RGB230、圆角10及常规18号字体，并为RWI创建的文本框填入“搜索”。原红色搜索占位已由可恢复矩形覆盖。保存文件411592 bytes，SHA256=77fa539be44255d9f2166e87bdde43530fa57fafd9028ac344aa892850ae5744；保存后RWI截图确认搜索区内容。仍属近似样式，未宣告整图1:1完成。

调色板出现后立即RWI discover，实际popover cgwindow:7732 bounds=[1263,1264,263,331]，归属display1 built_in=true；这次在内建屏，不否定用户上次扩展屏报告。

新部署实际验证：v14-search-glass-fill-confirmed-20260920-02及v14-search-text-tool-20260920-01的AX动作返回不确定，回执input_domain_fenced=false，独立读回确认工具/Fill状态改变，无全局按键恢复调用。此已补上此前仅离线覆盖的非零AX路径；仍未等同用户按住Alt+Tab的完整并行验收。一次JS15秒超时查询后确认Fill仍1、无新圆形，再按最新状态建立新操作；后续改25秒调用预算，不重放已派发动作。无提交/推送。

### 2026-09-20 加号按钮与只读观察修正

移除NativeMac.observe内的activate_background_window调用，避免截图向目标应用注入AppKit激活事件。443测试通过/10ignored，fmt/clippy通过；固定证书重签部署，四项权限保持。新实例实际截图可用，未借此宣称首击/后台兼容全部解决。代码依据及限定见2026-09-20-background-input-modifier-isolation.md。

部署后RWI创建39×43浅灰圆角按钮和两条加号线段，独立截图确认旧红色圆形占位消失。新消息提示仍待替换。开启其调色板时CUA返回windowNotFoundAtPosition；重新发现证实display1从[282,1152,1800,1169]变为[0,1440,1512,982]，主窗口变为[0,1565,1220,527]，旧坐标作废，没有补发同一点击。后续先重新bind与观察，再计算位置。

CUA保存当前进展，文件412182 bytes，SHA256=e9ccbcaa8217c99e39c6687d20e917085a61022d59af57298d437c9b2b225b11。无提交/推送。

### 2026-09-20 新显示器重新定位与新消息提示

用户确认布局变化来自接入新显示器。重新discover/bind：Paint PID2578/cgwindow:6491，主窗口[247,1148,1512,950]，内建display1=[247,1116,1512,982]；重新获取3024×1900原始帧到1024×643预览的仿射映射，未沿用旧屏坐标。

完成白色132×41圆角背景、独立100×30文字“1条新消息”、4个蓝色线段组成的双上箭头；文字/线条RGB87/107/149。背景由CUA创建，文字框和箭头由真实RWI Plugin创建，CUA辅助颜色、文本和保存。这是混合通道进展，不是纯RWI后台闭环。颜色对话框AX顺序不等于标签顺序：当前93是Green、95是Red；通过截图与色井回读发现并纠正，不能按相邻标签猜测。

RWI首次背景拖拽v14-message-pill-20260920-a returned但截图/AX无新增对象；随后显式CUA Raise+独立拖拽对照成功，不能断言Raise本身已使应用前台。后续RWI AXPress多次返回-25204但工具确实切换且fenced=false；4次箭头拖动及文本框创建后立即snapshot出现ax_attribute_unavailable，独立新观察确认各自对象实际存在，没有重放输入。问题仍在后台首次接收与变更后的即时AX读取，不能判定为用户切换窗口干扰。代码追踪发现Cf::attr丢失具体attribute/AXError，后续先补可定位诊断，再决定是否需要有界只读重查；不放宽原生身份和输入前校验。

CUA保存后文件414128 bytes，SHA256=9750f951b4b5617a654ef7edf6614a065845fa13736f6ad9d89bcd53edfcdcf3。RWI独立回读frame=3b5f981f-131d-47c2-a864-cf9bff2eecf5，fenced=false，实际截图保存在work/v14-readonly-observe-20260920/message-pill-rwi-preview.png。整体红色边框、头像/侧栏/顶栏与细节仍未完成，未称1:1验收。未修改产品代码、未新增回归结论、未提交/推送。

### 2026-09-20 AXWindows读回定位、部署与分隔线复刻

先补Cf::attr诊断并部署，真实RWI绘制v14-divider-header-20260920后明确复现：AXUIElementCopyAttributeValue(AXWindows)返回-25204；独立新观察确认808px原生线条已经创建，没有重发绘图。诊断只记录API、属性名、错误码和read类型，不记录属性值。Apple枚举将-25204标为cannotComplete（https://developer.apple.com/documentation/applicationservices/axerror/cannotcomplete）；不单凭该码推断超时或权限失效。

针对该实测路径，observe既有3次上限/150ms间隔的完整读取循环增加精确AXWindows/-25204只读重查。每次重新检查窗口/进程/会话、前后metadata与截图一致性。没有在Cf::attr、输入派发或动作错误上添加重试；其他错误保持失败。新增2项离线测试覆盖诊断字段与严格匹配，445 passed/10 ignored，fmt与all-targets/all-features clippy通过，release构建成功。

固定证书重签部署，生产Agent实例6360fca8-592a-469b-95fd-230852634972；四项系统权限仍true，持久journal未重置。备份在work/v14-ax-diagnostics-20260920/previous-bundle与diagnostic-only-bundle。随后真实Plugin连续完成输入区横分隔、列表纵分隔和侧栏纵分隔：即时绘后observe均成功，约1163/1180/1358ms。没有内部重查计数，不能据此声称每次都触发了新分支；只能确认本轮连续读回不再报原错误。AXPress动作的-25204仍如实保留uncertain，独立读回后继续，fenced=false。

本轮4条分隔线均为RGB220、4px原生可编辑线条，主要旧红线已遮盖；边缘及整体样式仍须最终对照。CUA只辅助调色/参数和保存。文件414852 bytes，SHA256=0d0850dc626e35f316fbf12175b1a27f9353f397a9af66cd21ac367acc7488bb；保存后RWI frame=f7ccf31c-73cb-45e0-8a3d-300bf9641780，预览work/v14-ax-diagnostics-20260920/dividers-rwi-preview.png。后台首次输入接收、原生AX动作不确定和完整复刻仍未解决；未提交/推送。

### 2026-09-20 顶栏右侧图标重绘

复核原始截图后，用真实RWI Plugin创建173×45背景遮盖，以及屏幕分享（矩形/支架/箭头）、四宫格加下拉箭头、添加会话（椭圆/加号/尾线）、更多（三个2×2椭圆）。共新增20个原生可编辑对象，旧底图保留。CUA只辅助RGB242背景、RGB20描边/2px与保存。现有电话/视频图标未重做，四宫格圆角/旋转菱形和气泡曲线仍为近似，不能称像素级复刻。

本轮20次绘制均有新对象截图，绘后即时observe未再出现ax_attribute_unavailable；AXPress仍频繁-25204，工具切换由独立观察确认、fenced=false，没有重发动作。此为绘后观察稳定性样本，不等同完全后台兼容，也没有新增产品代码或测试结论。

保存文件418605 bytes，SHA256=b7436619f79118c2e09a22ecd12f9ee8d451a8f2fa99e7657528d4164a66ac9f。独立RWI预览work/v14-ax-diagnostics-20260920/header-icons-rwi-preview.png。后续主要剩余侧栏/头像/外框及整体比例与字体，不要重复修已足够的第一头像。未提交/推送。

### 2026-09-20 侧栏底部图标及布局变化

新增51×130浅灰遮盖（CUA）和RWI创建的邮件矩形/两条折线、手机矩形/底线、菜单三条横线、红色未读椭圆，总计10个可编辑对象。样式仍为近似：手机/信封尚未做圆角，浅灰补丁与旧侧栏底色不一致，后续统一整个侧栏，不能宣称完全匹配。

首个v14-sidebar-bottom-mask拖动returned但RWI截图无新层，CUA独立AX及截图也确认没有对象；CUA对照拖动才创建遮盖。再次证明后台首输入接收问题仍存在。之后RWI9个对象均经截图确认，绘后读回无AXWindows错误；AXPress仍uncertain但独立回读确认切换，无重放。

过程中窗口布局再次改变，当前主窗口bounds=[282,1190,1800,1131]，display1=[282,1152,1800,1169]；由控件/截图变化发现并重新discover/bind，红点使用新预览位置绘制，未沿用旧坐标。CUA辅助样式和Save，最终RWI独立回读，预览work/v14-ax-diagnostics-20260920/sidebar-bottom-rwi-preview.png。保存文件420389 bytes，SHA256=f40a4db077be500f88ae58195b9aed68181ccbb5914990530a3bd5336dc97ea5。无产品代码变更，无提交/推送。

### 2026-09-20 连贯性、全局AX超时与调用冗余

发现input/anchor_native.rs的point_element创建system-wide AX对象并设置0.05s超时。这不是单次读取预算，而是修改本Agent进程的AX全局默认值。Apple文档明确该作用域（https://developer.apple.com/documentation/applicationservices/1459345-axuielementsetmessagingtimeout）；动作回调内处理也可能超时（https://developer.apple.com/documentation/applicationservices/1462091-axuielementperformaction）。不能把频繁-25204直接解释成应用不支持动作。

修正为目标application级hit-test和局部50ms读取预算，保留PID/窗口/原生身份检查；实际AX动作在精确对象上设500ms有界预算，配置失败时不派发。没有动作重试或吞掉错误。fmt、445 passed/10 ignored、clippy与release通过，固定证书部署，备份work/v14-latency-20260920/previous-bundle；四权限保持，新Agent实例9fc47a55-6409-42af-832f-e7111296e279。

优化实际computer.js调用脚本：工具选择后直接复用该次新preview进行绘制定位，去掉紧接着的重复observe；分页找到唯一工具就停止；绘制前明确读回工具value=1、mutation_ready、blocked/fenced。选择到绘后验证共3次observe，旧调用通常4次；失败不再在每步输出重复长错误，正常仅一条摘要和最终截图，完整调用轨迹/操作回执仍保留。脚本work/v14-latency-20260920/shape-helper.js（这是验收调用层优化，非MCP协议全局瘦身）。

真实Plugin创建联系人遮盖、头部椭圆、身体圆角矩形3个可编辑对象。三个样本5780/7162/7404ms，均tool_action_uncertain=false，均由模型检查新对象截图确认。旧步骤常7–9秒且频繁AXPress-25204；不同布局/图形及样本少，不作严谨性能百分比比较。原生动作单独probe585ms并正常返回。此次首次绘制生效但不能宣称所有后台首次输入问题根治。输出保留goal_verified=false直到调用方独立检查，不把returned当成验收。样本细项work/v14-latency-20260920/live-samples.json。

联系人仅近似形状，CUA辅助颜色/边框设置及保存。文件421242 bytes，SHA256=67c340468b4ca1bcdc452a1f9a29083739563ec378327553bc2e858d7aa04e3e。仍待：更多后台首输入场景、耗时拆分/紧凑协议、侧栏其余图标与整体复刻。未提交/推送。

### 2026-09-20 直调MCP工具：snapshot / click / drag

用户明确要求优化单步耗时、工具数量/便利性和临时JS依赖。复核实际CUA getAXState/getScreenshot、click、drag、setValue、pressKey及标题/增量输出，并研究Microsoft Playwright MCP的snapshot/ref工具、Anthropic Computer Use坐标动作。具体依据与参数例见docs/architecture/direct-computer-tools.md。

新增纯Rust、平台中立gateway组合工具computer.snapshot、computer.click、computer.drag，附人类可读title及read-only annotation。snapshot一次调用取得简短控件和映射图，默认64控件、行数据12KiB上限；完整原始观察保留observation_ref。click支持精确frame/element或view_id坐标；drag接收同一截图起终点并内部转为native偏移。两种输入内部claim/dispatch/release，稳定request_id，绝不重放，清理失败保留原动作和清理错误。动作后不自动截图，调用者明确snapshot核验；不是以returned为业务成功。JS仍保留高级编排，当前JS嵌套白名单尚未开放这三个组合入口，直接MCP调用不依赖JS进程。

回归450 passed / 10 ignored，fmt/clippy通过，release成功；测试覆盖参数/标题、真实MCP子进程工具目录、租约失败无派发、不确定动作不重放、清理失败原始证据、Windows控件保留和输出预算。这不是新工具的GUI端到端验收。

已原子部署稳定client-v1/bin/rwi-mcp，保留原客户端身份/profile，未重启Agent、未修改TCC；备份work/v14-direct-tools-20260920/previous-rwi-mcp。部署校验最初被rtk proxy对带空格可执行路径的拆分阻断，改为Python argv直接启动后成功。全新MCP进程tools/list确认29工具及三个新标题；证据work/v14-direct-tools-20260920/catalog-check.json。本会话的工具目录仍未刷新，新工具不可直接调用，故未绕过Plugin冒称实机验收；需Host重新连接/新会话加载后验证。未创建新任务，未提交/推送。

当前性能改进是减少临时代码和Host往返，原生AX/capture成本没有消失；未给未经对照的整体加速比例。后续：新工具真实Paint验收、type/key/scroll直调、语义检索/控件分页、增量快照和各阶段耗时。Paint保存版本仍为421242 bytes / 67c340468b4ca1bcdc452a1f9a29083739563ec378327553bc2e858d7aa04e3e。

### 2026-09-20 重启后直调工具实测：部分通过，拖动未通过

重启后本会话已实际加载snapshot/click/drag，直接通过Plugin调用，没有computer.js脚本。mac-host四权限true，重新discover/bind Paint PID2578/cgwindow6491，bounds=[282,1190,1800,1131]。snapshot返回截图和原生控件，耗时约945–1087ms；click的精确Line AXPress耗时516ms，独立快照确认Line=1，无AX不确定。

drag在左侧空白画布测试，500ms路径调用返回1412/1437ms，但RWI后截图与CUA独立AX/截图均无新对象，因此拖动验收失败，不能当作性能成功。坐标工具选择以及CUA AX选择Line后的新测试仍未产生图形。随后CUA自身drag实测1.73s产生94px测试线，CUA Undo明确显示Undo Add Line并恢复原图层；没有撤销任何既有绘图，没有保存临时线。原文件哈希保持67c340468b4ca1bcdc452a1f9a29083739563ec378327553bc2e858d7aa04e3e。

另定位到数次16–18ms的stale_reference为core/lib.rs的固定10秒snapshot年龄门禁（非窗口变化或原生命中失败），与独立模型工具调用往返不适配；未盲目重发，已确认派发前拒绝。需要设计显式有效期和保留全量revalidation的模型友好预算，不能靠每次临时JS把操作挤入10秒窗口。当前没有修改该门禁。

输出亦暴露改进点：snapshot包含Name:Move previous/Target/Selector等非标准AX动作噪音，64控件截断在编辑态会漏掉Undo；需要动作过滤、摘要归一化和直接控件搜索/分页。参考旧JS summary已有AX前缀过滤，而新Rust projection未沿用。本轮不宣称全链路通过；后续优先原生后台接收、引用有效期及输出筛选。回执保存在work/v14-direct-tools-20260920/live-receipts.json。未提交/推送。

### 2026-09-20 TTL/快照修正与流式架构补充

本轮将输入proposal年龄从10秒统一为120秒，与checked语义入口共享常量；保留逐次完整原生身份/窗口/布局/内容重验证，窗口placement旧10秒另行保留。观察的adapter_status由设备报告input_proposal_max_age_ms，新snapshot仅转述设备事实，旧设备缺失时不凭Host版本推断。增加30秒旧proposal成功、相同年龄布局改变失败、121秒超期拒绝测试，更新旧10秒假设测试。

Rust快照过滤非标准AX action字符串，将空name用description归一化，删除可省略的true/false显示字段但不虚构未知selected。完整原始元数据仍保留。新MCP二进制已原子安装client-v1，但本会话旧进程未重连，精简输出要下次连接生效。

背景输入移除以AXMain=true跳过AppKit激活准备的条件（AX主窗口不代表前台激活），并把该事件记入native dispatch计数。已部署Agent实例78019e68-5826-4adc-983a-891858b3625a，四权限保持。故意等待11秒后执行direct drag，1641ms返回且不再TTL拒绝，但第一条未画出；第二条新测试1467ms返回并实际新增94px Line。唯一新测试线已通过CUA Undo Add Line撤销，原文件未改。

进一步调研：web访问一度失败、GitHub tree API限流后，取得只读公开参考work/reference-cua-20260920，commit 9bbfa7dd3e27ca7f1861ede70aaca390174493f9。其libs/cua-driver/rust/crates/platform-macos/src/input/mouse.rs的post_mouse_moved_primer明确在目标点先发MouseMoved更新后台AppKit tracking。参考思路（未复制其双重派发/全局HID路径），RWI drag按下前增加已grounded起点的MouseMoved、12ms等待及重新guard；不warp系统光标、不额外点击、不重复down。最新源码453 passed/10 ignored、fmt/clippy与release构建通过；此MouseMoved候选尚未部署/实测。当前运行Agent仍是前一份AXMain/TTL修正版本。两份备份在work/v14-direct-fixes-20260920。

用户新增方向：考虑Streamable HTTP和双向流式状态。已查官方OpenAI MCP文档与MCP transport/progress规范：Codex支持STDIO及Streamable HTTP，stdio也可承载双向JSON-RPC notifications，换HTTP不等于模型获得实时视频/持续中途推理。计划将transport与执行事件流分层，先完善stage/progress、取消、断线事件游标与去重，再加可选本地Streamable HTTP入口；只恢复事件，不重放输入。暂无HTTP监听部署或配置迁移。

### 2026-09-20 MouseMoved候选部署通过样本与标准进度通知

部署上轮已通过453项回归的drag MouseMoved预定位候选；生产Agent实例393565eb-98ca-4ee8-a031-ae4899fadc99，四项权限true，持久journal保留。首次targets在服务重启瞬间无目标，第二次只读查询恢复，未发送输入或重放。重新绑定Paint后，完全通过直调MCP click/snapshot/drag执行：Line选择897ms、首条500ms drag返回1439ms，截图明确新增94px Line；随后从observation_ref分页取得Undo原生元素，用RWI click撤销597ms，独立截图确认测试线消失。没有借助CUA，也没有保存测试线；原文件哈希仍67c340468b4ca1bcdc452a1f9a29083739563ec378327553bc2e858d7aa04e3e。该样本是Agent重启后的首次拖动，不是Paint进程冷启动/任意失焦情形的全面证明。回执work/v14-pointer-primer-20260920/first-drag-receipt.json。

实现标准MCP notifications/progress，接入三个直调工具的gateway阶段：接收、读取、映射、claim、唯一派发、release返回、最终结果。仅Host传progressToken时发送；单请求计数单调，无假百分比；通知最多等待25ms且不改变输入结果、不重放，cleanup先执行再通知；取消请求不继续推状态。未增加HTTP监听、设备端事件订阅或持续图片流。

真实MCP子进程测试确认有token时两条递增通知先于错误最终结果，无token时无通知。最终454 passed/10 ignored，fmt/clippy通过，release成功；已原子更新稳定client-v1/bin/rwi-mcp。部署后的release二进制也通过无设备/无GUI进度通知测试，证据work/v14-pointer-primer-20260920/progress-deployment.json。当前会话仍运行旧MCP进程，进度通知和快照精简需要下次重连，尚未声称Codex界面实际显示已验证。Agent拖动修正本轮已生效。未提交/推送。

### 2026-09-20 控件查找、文本与快捷键直调入口

新增computer.controls：使用snapshot的observation_ref+frame，对原始缓存控件按name/description/role子串过滤并分页，默认32条。缓存校验来源必须computer.observe且frame匹配；不截图、不RPC、不续期、不自动选择同名控件。返回所有匹配及next_offset，原生ID和未知状态保留。输出超预算导致无法前进时明确报错，不产生相同游标死循环。新增缓存有效期/不续期、来源/帧错配、歧义分页、未知查询与超预算测试。

新增computer.type_text、computer.press_key：前者1..4096 UTF-8字节原生输入，后者1..128字节平台原有key_chord；要求exact target/frame/element/stable request_id，复用checked action和短租约管理。没有自动focus、清空字段、clipboard、全局键盘或shell回退；受原生焦点与secure/unknown分类门禁约束。进度通知使用既有标准阶段，不包含输入文字。包含Unicode保持、参数边界和真实MCP子进程目录/无效参数回归。

最终459 passed/10 ignored，fmt/clippy通过，release构建成功。已原子部署稳定client-v1/bin/rwi-mcp，完整清单32工具；新release进程确认三工具标题/read-only标记和无效参数拒绝，证据work/v14-controls-keyboard-20260920/deployment-check.json，备份同目录previous-rwi-mcp。未改Agent、权限或profile，未触碰Paint文档。此为实现/协议验证，不是三工具的原生GUI验收；当前连接尚未更新目录，待下一次MCP重连统一验证，不要求逐个工具重启。现有MCP合成工具仍不在JS嵌套白名单；直接调用。未提交/推送。

### 2026-09-20 重启后的 controls / keyboard 实机验收（部分通过）

本会话已加载三个新直调工具，mac-host 原实例四权限为 true；重新 discover/bind Paint PID2578/cgwindow6491。controls 的 Text/Undo/不存在查询各约 5ms（工具内 elapsed_ms=0），正确保留多个匹配/零匹配；snapshot 实测 965–1239ms。精确 Text 工具点击 755ms，截图确认选择；左侧空白画布点击 1943ms 创建独立临时空文字对象。首次坐标点击因 content_changed 明确在输入前拒绝，重读后使用新请求，不重放。

type_text 请求 accept0920-unicode-1 输入 RWI 验收，509ms 返回 uncertain；原请求查询明确 dispatch_error=secure_or_unknown_text_field，input_domain_fenced=true。独立截图没有测试文字，不能宣称输入通过。源码 TextClass::classify 对缺失/AXUnknown subrole 保持 Unknown；需补充原生属性证据后修正分类，不直接放开 unknown。另需追踪派发前文本校验失败为何产生 uncertain/fence。snapshot 同时 mutation_ready=true 与 input_domain_fenced=true 的摘要易误导，也待修正。

查询原请求后，recover_input 独立验证零按键/按钮及 writers idle，清除输入域 fence，未重发文字。RWI Select 与 Undo 仅返回回执，编辑框仍存在；明确切换到 CUA 做清理，Escape 约 0.63s（含 AX 观察）退出空编辑，AX 与截图确认空 Text 层消失。这是混合清理，不是 RWI 键盘验收通过。随后在 CUA 确认的聚焦 scroll area 上，用新 RWI snapshot 精确元素执行 press_key escape，483ms returned；后续截图无变化、fence=false。此为按键通路无错冒烟，不是带可见结果的快捷键功能验收。

发现便利工具把 is_error=false 的 uncertain 回执当普通成功压缩，隐藏 dispatch_error。已修正为只有 dispatch=returned、无 dispatch_error、未 fenced 才精简，其余保留完整原生证据；新增回归。fmt、workspace locked offline tests 460 passed/10 ignored（38 suites）、全特性 clippy -D warnings 通过。此次新修正仅源码完成，未部署、未要求再次重启。

Paint 原文件 SHA256 仍 67c340468b4ca1bcdc452a1f9a29083739563ec378327553bc2e858d7aa04e3e；未保存临时测试、未提交/推送。结论：重启加载和缓存控件查询通过；文本输入未通过；press_key 仅冒烟；后台全过程与 Codex 中途 progress 显示仍未验收。下一步优先文本分类原生证据、派发前拒绝/不确定状态区分及摘要一致性，再统一部署验收，继续 Paint V14。

### 2026-09-20 文本分类修复部署，纯 RWI 短 Unicode 与 Escape 验收通过

区分 AXSubrole 原生明确缺省（-25205/-25212/成功空字符串）与读取失败；前者普通 TextField/TextArea 可分类 Plain，后者/AXUnknown 仍 Unknown，安全子类型继续拒绝。Apple nullable subrole 文档及截图证据见 docs/validation/2026-09-20-text-input-acceptance.md。键盘目标/payload 校验移至后台激活之前，每个事件批次仍重验。MCP 完整保留异常回执，fenced 快照不再 mutation_ready=true。

fmt、463 passed/10 ignored、clippy、release 均通过。已用原稳定证书部署 Agent，实例81a811a6-9018-4f48-b3ef-2eef75de1de1，四权限 true；MCP 原子更新，但现有 Host 进程仍使用旧摘要，下一次自然重连才生效。备份 work/v14-text-classification-20260920，不改 journal/profile。

纯 RWI 新建空白区临时 Text，输入 RWI 验收 680ms，AX value/截图一致；Escape 706ms 确认编辑器消失；Undo 624ms 删除该层。无 CUA、无保存、fence=false。无效键名测试240ms，原请求证据 unsupported_key/native_dispatch_entered=false/input_domain_fenced=false，无需恢复；core receipt 仍写 uncertain（状态精度待修），未隐藏此限制。短文本样本不代表多批长文本/IME及任意后台失焦场景已通过。

原文件哈希仍67c340468b4ca1bcdc452a1f9a29083739563ec378327553bc2e858d7aa04e3e。三张按时间顺序实际截图在outputs/validation/2026-09-20-text-input/。未提交/推送。下一步细化明确零派发回执、长文本输入与增量快照/阶段耗时，继续 V14 原生编辑。

### 2026-09-20 零派发回执与多批长文本修复部署/验收

Core 输入/窗口移动失败仅以已知未饱和计数前后未变标记 rejected_before_dispatch；Observed 透传计数，unknown/已派发/饱和仍 uncertain。拒绝回执 durable 持久化，同 ID 跨重启仍禁止重放。实机非法键名217ms确认新状态、native_dispatch_entered=false/fence=false。

长文本首次只输入前20 UTF-16 单元，后续几何派生 ID 导致拒绝；首个增长候选仍失败，新增原生诊断证明同 AX 对象、原点不变，尺寸从7.5×16.5变为242.25×15.75。最终 Text 单次调用内以CFEqual对象/焦点、原身份/窗口/位置等连续性为约束允许尺寸变化，原点移动/替换/安全属性等仍拒绝，不续期或重放。最终43 UTF-16单元3批715ms输入完整，AX值逐字匹配、fence=false；RWI Escape676ms、Undo632ms，截图确认测试层消失。全过程无CUA；失败样本均独立查询/恢复/撤销，没有重试原输入。

最终fmt、465 passed/10 ignored、clippy -D warnings与release通过。Agent已按原证书部署实例3463cc61-c09d-4698-857f-7578e01cb41d，四权限true。证据与时间顺序截图：docs/validation/2026-09-20-longtext-acceptance.md、outputs/validation/2026-09-20-longtext/。原Paint文件哈希未变，未提交/推送。当前Host旧MCP摘要仍待自然重连；Agent改动已生效，无需用户重启。下一步V14实际编辑、增量观察与阶段耗时，多行/IME/极限长度仍需另验。

### 2026-09-20 分阶段耗时与 V14 侧栏 # 原生编辑

MCP direct tools增加stage_timings，按invoke工具名聚合次数/耗时，包含失败及release；亚毫秒先聚合再取整，不记录参数/输入文字。总elapsed含通知/呈现开销，阶段值是adapter墙钟时间，不宣称原生AX/capture细分或实际提速。新增聚合单测及真实MCP子进程测试：无效参数空阶段列表、非法目标保留失败observe阶段。最终fmt、466 passed/10 ignored、clippy通过；release已原子部署并核对安装二进制SHA一致。当前Host进程仍旧版，阶段字段待下一次自然重连，不要求立即重启。

纯RWI继续V14，新增侧栏#：1个矩形遮盖+4条可编辑Line，原底图保留。中途desktop_busy派发前拒绝，未清锁/抢占；后续重新观察的新请求成功。一次连续拖动误移矩形（Paint画完自动返回选择），已Undo Move Rectangle并核对恢复，后续每笔前重新选Line并检查value=1。已RWI cmd+s保存，文件422000bytes / SHA256 22fe04bf8331656d15e4d7a089228791c35b7403de41c78ddf815ad19c5c1d39；旧版备份work/v14-stage-timings-20260920/paint-before-hash.paint。无CUA、未提交/推送。

截图及边界见docs/validation/2026-09-20-sidebar-hash.md。遮盖底色与旧底图仍有轻微色差需修整，V14整体未完成；下一步继续侧栏其余图标/头像及背景统一，并用阶段耗时定位实际瓶颈。Agent未重启、权限未改。

### 2026-09-20 用户要求保留原生源文件、图层与操作历史

已新增交付快照outputs/paint-v14-source/paint-v14-20260920-sidebar-hash.paint，与当前工作源文件字节一致（422000 bytes，22fe04bf8331656d15e4d7a089228791c35b7403de41c78ddf815ad19c5c1d39）。只读解析两层NSKeyedArchiver确认117绘图对象：5图片/65线/26矩形/11椭圆/7圆角矩形/3文字，未重写归档。生成manifest及README操作记录，后续分阶段新增版本，不覆盖既有快照。尚未验证Paint Undo栈会持久化（未见history/undo/redo键），已明确告知不等同图层保存；没有关闭文档/清空会话撤销栈。

底色修整只完成诊断：现有侧栏像素217,217,218，与遮盖242,242,242不一致。填色popover在CG清单可见但不是独立AX窗口；owned_popup未实现，fresh initial绑定后observe报window_missing。回主窗口AX可见Input Color Manually；点击后popover关闭、没有新的颜色窗口或可见颜色更改，不能当作修色成功。本轮没有改色/新增图形，原文件与上一阶段一致。下一步需修正popover操作/核对原生动作路线后再继续底色和图标。备份work/v14-sidebar-polish-20260920/before-polish.paint。

### 2026-09-20 遮盖色修整完成、原生快照保存与双击便捷入口

RWI及CUA单次点击颜色控件未见弹窗，复核官方说明后CUA双击成功打开稳定popover（此前明确告知Raise做前台对照）。随后RWI显式AXPress手动颜色按钮返回uncertain/-25204，独立discover证明确已打开外接屏Input Color；查询原请求确认无held input/fence，不重放。RWI新鲜选择实际对话框，切HEX/输入#d9d9da/确认，并核对主窗AX填色。截图内外四处像素均217,217,218，补丁色差已消除。这是混合流程，不宣称纯RWI或完全后台通过。详见docs/validation/2026-09-20-mask-color.md。

已RWI保存原文件并新增outputs/paint-v14-source/paint-v14-20260920-mask-color.paint，不覆盖旧快照；422140bytes，SHA256 ab571735b04841b7b2914d48e96b5a68a649a45158054da8fef223ab3102d35a，仍117绘图对象。manifest与README记下过程；未关闭文档、未清撤销栈，跨重启Undo持久性不保证。

依据实际需求，computer.click增加可选click_count=1|2（默认1）；2映射单次native double_click intent，单request/lease，不循环重复click。显式AX action与2组合及其他count输入前拒绝。fmt、467 passed/10 ignored、clippy -D warnings及release通过；原子安装MCP，备份work/v14-doubleclick-20260920/previous-rwi-mcp。Host旧目录尚未刷新，新参数便捷入口实机验收待自然重连；不要求用户立即重启。Agent/TCC未改，未提交/推送。下一步继续侧栏其他图标、原生popover模型与后台双击验收。

### 2026-09-20 V14 收藏星形轮廓保存（128可编辑对象）

形状菜单CG存在但AX主窗无可读形状项目，独立绑定观察window_missing；CUA只用于Cancel菜单，没有猜选或绕过权限。RWI新建同底色Rectangle，并尝试Pen单次11路点闭合轮廓：Smooth开/关两次均丢失凹角，独立原始像素tile确认未达预期，均Undo Sketch，原因未确定、不归咎单一开关。

最终用10条独立Line完成星形轮廓，每笔重选Line/确认value=1并检查映射不变，错误或uncertain立即停止。最终放大截图确认五角轮廓，原图圆角及内部细节仍待精修。绘制/宽度输入/撤销/保存均通过RWI；CUA仅取消菜单。未修改产品代码、未提交/推送。

已保存并新增outputs/paint-v14-source/paint-v14-20260920-sidebar-star.paint，423768bytes，SHA256 3743a18e1d6379c9db029e58593d4598614f33acd481b49fac16b2912abcbd02。只读归档确认128对象（5图片/27矩形/75线/11椭圆/7圆角矩形/3文字），无Sketch残留，旧快照保留。证据docs/validation/2026-09-20-sidebar-star.md及outputs/validation/2026-09-20-sidebar-star/。下一步其余侧栏图标/头像、原生菜单/弹窗观察、多路点拖动真实几何保真验证。

### 2026-09-24 iPhone 副屏接入、mac-host TLS 配对到期修复

用户已将iPhone无线接为扩展副屏供RWI使用。系统只读显示器清单确认Sidecar在线，1434×660逻辑尺寸。最初computer.targets对mac-host返回证书过期；Agent进程与127.0.0.1:45129监听正常，问题不在显示器。查明provision固定3天leaf/7天CA；修改为180天leaf/365天CA，保持WebPKI时间/链和pin校验。fmt、467 passed/10 ignored、全workspace clippy及release provisioning构建通过。

新私有配对存于Host安装目录pairing-20260924，原配对/配置备份保留；只更新RWI Agent与mac-host profile，持久journal、Windows设备条目、TCC均不变。Agent重启后，fresh production MCP子进程initialize/computer.targets成功并报告四权限true。现有Codex任务MCP进程缓存旧pin，返回UnknownIssuer；终止本任务的该进程后工具Transport closed，未重启或终止其他任务进程。当前任务尚未重新获得Host原生RWI GUI工具，不能继续Paint实机操作或以standalone子进程冒充Plugin验收。需Codex重载MCP后按新显示器布局重新discover/bind/snapshot。证据docs/validation/2026-09-24-pairing-expiration.md；当前Paint源文件哈希仍3743a18e1d6379c9db029e58593d4598614f33acd481b49fac16b2912abcbd02，未移动窗口、未改图层、未提交/推送。

### 2026-09-24 BetterDisplay 虚拟工作区与反馈光标修正

用户重启后本任务实际Plugin恢复，四项TCC true。已创建唯一RWI Workspace虚拟屏（1920×1080 HiDPI、物理3840×2160，display7），通过RWI将Paint主文档与参考图移入；主屏与iPhone设置不变，遗留Open面板已取消。BetterDisplay本地PIP目标15fps、普通右下小窗观察虚拟屏。反馈光标旧版实际停主屏已复现并修正：显式frame/事务提交/最多50ms只读位置回读，最终三个不同点均落在display7且无error。静态截图底行抖动新增指纹边缘处理及对应输入边界约束，但选框动画仍误拒绝；后台菜单快捷键仍有回执无效果，未通过的PID-only候选已撤回。

第二行原图头像独立Image已定位48×48，最终CUA保存，不能算纯RWI闭环。新增outputs/paint-v14-source/paint-v14-20260924-avatar-row2.paint：438740bytes、f2b2d4e5615b24649355ceaba7cc5f514bae0b65f52d94ebf888e1db1f413f1c、129对象；旧快照保留，Undo跨重启持久性不保证。最终fmt、470 passed/10 ignored、全特性clippy、release通过；同证书部署Agent PID74634，四权限保持true，journal/profile/MCP未改。没有提交/推送。详情/实际截图/后续顺序：docs/validation/2026-09-24-virtual-workspace.md。用户要求另开归属Real World Interaction的任务专门研究虚拟屏方案，当前复刻任务继续保留。

### 2026-09-24 会话 Live 观察与本地 PIP 的范围澄清

用户指出 Computer Use Live 是当前会话的叠层，能随着应用调起系统文件、字体、颜色面板；不是具有经典三按钮的普通预览窗口。此为用户观察，尚未独立核对 Codex 内部关联规则。BetterDisplay PIP 是常驻应用进程的普通窗口，当前仅固定显示虚拟屏7；系统 Open 面板曾在内建屏1，说明固定屏画中画不能自动覆盖整个跨屏任务。RWI 当前 snapshot 单次绑定精确窗口，Mac popups_for_pid 范围仍是当前 PID，跨进程 owner-chain 切换未实现；反馈光标是 Agent 独立窗口，仅指示坐标。详细比较和下一步会话范围的多窗口观察需求已补到 docs/validation/2026-09-24-virtual-workspace.md。已把补充传给独立调研任务，并协调其短时 GUI 实测；本任务暂不触发桌面输入。

独立调研任务已归还桌面，报告了 TextEdit 在 BetterDisplay 虚拟屏成为真正前台应用的对照：Open 面板留在虚拟屏，Colors 面板转到内建主屏，RWI 单独发现/绑定/观察后者。逐步证据仍由该任务整理；这不等于 RWI `activate_window` 已实现或 Codex 会话 Live 机制已得到验证。本任务可继续 Paint V14，但跨屏观察设计仍应按相关窗口集合处理。

### 2026-09-24 BetterDisplay 移窗稳定回读与 V14 第三行头像

针对独立 TextEdit 实测的移动动画 `display:null`，Mac `move_window` 在唯一 AXPosition 后增加≤950ms只读稳定回读，目标显示器连续两次同几何才标 `placement_confirmed=true`；AX设置进入计数，错误不再误判零派发。真实Plugin将隔离 TextEdit `[152,72,586,488]` 从内建屏移到BetterDisplay display7 `[1536,24,586,488]`，2次回读/62ms确认，独立discover一致；未触碰V14。显示器桌面原点已从历史x2946变为x1512，旧坐标作废。

继续V14：参考图首次试选误画Ellipse，CUA Undo恢复，原参考PNG未改。RWI明确选择Rectangular Selection后取第三行企鹅头像82×82；被工作窗遮挡时键盘派发前拒绝，CUA Raise后RWI复制、切工作窗后RWI粘贴成第七个独立Image，RWI缩放至50×48、定位第三行。缩放提示由CUA关闭并结束编辑；一次无尺寸变化的短拖不算成功。前台/已结束编辑条件下RWI cmd+s此次实际改变磁盘，而非只收回执。新原生快照outputs/paint-v14-source/paint-v14-20260924-avatar-row3.paint，446815bytes、SHA256 b805184358b19b47e4a293f003a71349a4c044b4c40bf28ddcd84ce7cef53d23、130对象（7 Image）；旧版保留。来源仍是混合通道，不宣称后台Save或Live已通过。

曾试验放宽未知AX可见性以供聚焦滚动区快捷键使用，但现场拒绝来自明确 `visible=false/occluded=true`，故候选撤回并重新部署最终收紧版本。最终fmt、471 passed/10 ignored、clippy全目标全特性通过；固定证书签名Agent PID32328，四项权限true、input fence=false，MCP/profile/journal未改。本轮未提交或推送。详细分步证据见docs/validation/2026-09-24-placement-avatar-row3.md；剩余第三行宽2px精调、其他头像与主界面、Mac显式激活/跨屏面板、动态选框及会话Live。

### 2026-09-24 Live 只读观察底座与 BetterDisplay UUID

Mac `computer.capture_visual` 已实现并以当前任务真实 Plugin 在 Paint S 主窗口实测：ScreenCaptureKit 直接请求 512/1024/逻辑原尺寸，返回单窗 PNG，不遍历 AX、不创建输入 frame/引用；开始/结束复核原生窗口及显示器拓扑。已把当次所有 active displays 的 ColorSync UUID、id、bounds、像素尺寸/旋转加入 `computer.discover`，窗口记录携带所属显示器；`move_window.display.uuid` 可以与 id/built_in 同时 fail-closed 匹配。现场虚拟屏 UUID `13E4E9B0-47F2-4043-9CDC-878D5441BD41`，当次 id7 / `[1512,0,1920,1080]`，与 BetterDisplay Console 记录一致。

离线门禁 fmt、workspace locked offline **475 passed / 10 ignored（38 suites）**、all-targets/all-features Clippy -D warnings 全过；Agent 本地证书重新签名部署，最终 PID45416、四项 TCC true；rwi-mcp 原路径更新且插件重装为 `0.2.0+codex.20260924114855`。本任务加载的旧 MCP schema 仍在使用；UUID 工具参数需在新任务加载新版插件后做 Host 实测，本轮未移动 Paint。原生画稿快照 SHA 未变，未提交/推送。证据与原样截图：[2026-09-24-live-visual-display-uuid.md](../validation/2026-09-24-live-visual-display-uuid.md)。

**边界**：这只是 Live 的单帧视觉底座，不是会话绑定叠层或跨 PID/跨屏系统面板自动跟随。后续仍需显式关联窗口图、订阅生命周期、隐私范围和 Codex Host UI 承载契约；BetterDisplay PIP 只能固定预览虚拟屏。Paint V14 第三行头像仍待宽度精调，后续对象未完成。

### 2026-09-24 重启后 UUID 闭环、Live context 预览与单调用移窗

当前任务已实际加载 UUID schema，并用 UUID `13E4E9B0-47F2-4043-9CDC-878D5441BD41` 将 Paint 主窗口移到虚拟屏内 `[1536,24,1434,660]`，2 次/57ms稳定读回、独立discover确认。首次分步调用引用超时被拒绝，因此新增 `computer.place_window`，内部完成fresh observe/resolve/claim/move/release，保持单次派发和持久去重。

已实现 `computer.live`：现有 Agent 中的无标准标题栏、非激活浮层，当前 MCP device context 所有；显式新绑定切换来源，暂停/关闭清空图像，结束context/期限停止，迟到帧按generation丢弃；系统截图回调未释放时仍保留采集槽位。自动面板归属和 Codex 内部 Live UI 集成仍缺。新代码门禁481 passed/10 ignored、fmt/clippy全绿；Agent PID68622、四权限true，MCP及插件 `0.2.0+codex.20260924130816` 已部署。当前任务callable工具表尚无这两个新增入口，**Live浮层与place_window的Host验收待再次重载**；不能把编译/部署当作界面已通过。画稿快照SHA保持不变，未提交/推送。详情：[2026-09-24-live-context-preview.md](../validation/2026-09-24-live-context-preview.md)。

### 2026-09-24 Live Host 主路径验收、浮层修正与 V14 48×48 源文件

用户再次重载后，当前Plugin已实际加载live/place_window。place_window单调用773 ms并经原生稳定读回确认；这是已在目标虚拟屏的同屏放置样本，不宣称跨屏性能。Live主屏浮层实际显示虚拟屏Paint，显式bind可切换参考原图和内建屏上的提示弹窗；自Agent窗口排除有效。来源弹窗消失时paused/清空，显式重绑主文档后恢复；API pause/resume/stop、期限停止及CUA按钮对照已分别验证。仍是MCP context所属RWI浮层，不是Codex内置Live或自动面板归属。

实机发现并修复：自定义AppKit循环缺finishLaunching导致AX不可读；深色按钮对比度；Apple Silicon下暂停文字对齐枚举；增加来源屏幕/标题及清空占位、缓存UI chrome。又发现AppKit hidden先于窗口服务器收起动画结束，新增有界readback并禁用仅RWI浮层的默认窗口动画。最终start/pause/resume/stop的presenter_readback均settled=true；stop两次读回31 ms、on_screen=false，紧接着独立discover返回Agent窗口清单为空，worker_done=true、native_call_pending=false。保留未通过候选的原始记录，未重放不确定操作。

RWI拖动把第三行企鹅头像从50×48改为48×48；尺寸提示由CUA新鲜AX点击OK关闭，之后RWI Escape/cmd+s实际落盘。独立归档验证130对象（7 Image/27 Rectangle/75 Line/11 Ellipse/7 RoundRectangle/3 Text），第三行图片bounds=[476,361,48,48]。新快照 `outputs/paint-v14-source/paint-v14-20260924-avatar-row3-48x48.paint`，446815 bytes，SHA256 `1573f4f74b45a6c13014dd9c0efeb1d2d3a2185f9fa4368edab74c91ba8a9998`，与工作文件一致；旧快照保留，不承诺Undo栈跨重启持久化。

**新增未解决问题**：Paint NSAlert的可见CG3850与AXDialog3849不是同一ID/几何；CG全目录有逻辑3849但on-screen目录无它。Live视觉可读，RWI snapshot/语义绑定失败。已保存限定PID只读原生诊断，未靠同PID/相近几何放宽身份；后续需语义与采集目标分离。另一次RWI对自身浮层AXPress返回-25200/uncertain，但独立观察确认暂停；无重放，CUA使用相反的新操作验证继续/关闭。完全后台保存、其余头像/侧栏、自动系统面板关联仍待推进。

最终fmt、workspace locked offline **483 passed / 10 ignored（38 suites）**、all-targets/all-features Clippy -D warnings、diff check和release通过。签名部署Agent PID86935 / 实例ce37a10f-79d1-4f65-ae13-0bf97f480118，SHA256 `45fdf4c21756476d6db4de5b2f468e35256c458966badd86fdfa1a5d00be97f6`，四项TCC保持true。MCP/Plugin工具表未再改变，**无需再重启Codex**；未提交/推送，最终Live已停止、Paint保持打开并重新绑定。Jev咨询服务限流，不冒称其审查通过。完整逐步结果与实际截图：[Live Host验收](../validation/2026-09-24-live-host-acceptance.md)。


## 2026-10-10 综合原生验收推进（未封版）

- 用户确认 Live 叠层可见、任务切换返回；旧版晚期wrong-display失败保留，不宣称全面通过。
- 已实现、回滚验证并部署：可选自有环境sampler、Live首个停止原因保护、640点紧凑预览、失败几何保留。locked/offline workspace674pass/11ignored；fmt/Clippy/release0；Agent2234/66189a8f，MCP40与稳定签名/配对/权限保持。
- 两次独立5s拖拽均1/79/1/complete。第一次用户明确未切换；第二次确认框协调后在move44/68时捕捉不同NSWorkspace前台PID，durable释放且没有重放。接收者active/key/order改变仍是缺陷，不声称真后台隔离。
- 自有01–06均关闭退出0；第06完整发现0窗口发生在输入前，呈现/Space原因未知。新紧凑预览449/56帧呈现，无可见时几何读回。
- 当前源541份与历史231 commits secret扫描0；资产/日志/许可继续审，尚未commit/push/改public。标准PR #1已附。
- 完整A01–A07、F01–F16继续：原生Host Live绑定、前台接管/冲突/取消、tracking hover、modal/window-family、离屏/Space、DnD、browser route、压力与分层性能；补充问题不替代总计划。
- 详细记录：`docs/validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md`。


### 后续原生无指针激活修正（同一目标、尚未封版）

- `needs_background_activation` intent policy：pointer全不发送AppKit激活primer，keyboard兼容保留；explicit hover guard未弱化。675workspace/11ignored、fmt/Clippy/release0；独立example32。
- 实机09在active/keyfalse且cover顺序保持时完成1/79/1蓝线。10在同样状态完成普通single/double3pairs、scrollclip y200、covered AXPress计数1；这些是自有app效果/状态证据，不是通用应用承诺。
- 11实际Unicode回读通过；keyboard仍会改变appactive，left-key仅receipt不可作goal。12显式Regular fixture已到期关闭并detach；晚期前台变化来源未知，未发拖拽，不计前台接管验收。
- 最新Agent60659/9ff5b99a，稳定签名/配对/四权限保持，MCP40不变；源码与可执行rollback原hash恢复/同输入对照完成。
- 07超短fixture在模型两段间到期；08完整段Live gate隐藏0帧。真正Host Live任务绑定、modal/stack、hover、其它功能/性能和发布完整计划都继续，未commit/push/public。

### 系统级前台键盘（用户补充后，未封版）

- 用户指出 Command+Tab 可由工具发送，无需人工按键；已新增显式 `computer.hotkey`（`target/lease/request_id/key/expected_foreground`），与定向 `press_key` 分开。原始桌面授权、共享 lease、持久不重放、原生 foreground/session/HID 复核；有界 modifier/key-down 后逆序配对释放，取消仍清理自己的已发送键。没有后台失败转全局、自动 focus 或文本桥接。
- 全部 locked/offline workspace **685 passed / 0 failed / 11 ignored / 42 suites**；fmt、all-target/all-feature Clippy -D warnings、release0。独立 receiver example32沿用。新增10项离线测试不等于真实 Cmd+Tab 通过。
- 同输入 contract：BASELINE101（无独立入口）、MODIFIED0、ROLLBACK101（恢复同一缺入口行为）、REAPPLIED0；10份旧文件哈希+4个原始不存在状态恢复，root仍为修改版，完整四角色继续扩展。
- 签名 Agent22357 / 09186440-f561-4a87-bf18-d9e0c7257124 已部署；MCP新进程实际列41工具，当前任务工具表仍40。稳定本地签名、CA/证书/config/profile及四权限均保持；这次需要 Host 重载新增工具，不是重新授权。
- MCP首轮部署只读探针出现 operator Python缩进错误1，自动恢复旧MCP；保留错误/回滚事件，修正脚本后R2真实部署/新MCP initialize/list/targets0。不是原生热键失败，不曾发送任何全局按键。
- 下次重载后启动新的自有测试窗口，由RWI发送一次 `cmd+tab` 并独立读前台/原请求清理；不再要求用户手动切窗。合成系统切换与真人 HID/目标接管的验收分开，完整 A01–A07、F01–F16没有关闭。


### 2026-10-10 R4 — 最新整体验收专项，完整计划保留

- 新项目任务 `01a1250e-25ec-71f3-9e1d-2ea6e7ce177d` 真loaded41，typed Cmd+Tab实际从53515转回15516（延迟独立回读，非立即receipt）；parent40不冒充升级，不再等待重启完成这项。
- 自有定时foreground演员默认关闭、只显式分配窗口使用。19中down后3964ms接收者inactive→active/key/frontmost4672；5秒drag1/79/1和蓝线完成，terminal/released/detached/exit0；不是真人竞争输入证明。
- 21中1500ms JS deadline→精准native取消；实际1048ms/16moves+自身up，native terminal/released/无pending；partial输入保留uncertain/fence。显式恢复只在idle及独立两表0键0按钮后解除，input_sent=false，旧receipt字节语义完全相同、no replay；退出0。20未知nested便捷工具是派发前拒绝，已改用支持的native调用，不重放。
- 最新workspace685/0/11/42suites，example35，fmt/Clippy-all/fixturebuild0；同CLI BASELINE101/MODIFIED0/ROLLBACK101/REAPPLIED0、3原hash恢复。产品Agent/MCP/config未变，无新部署/权限/证书更换。
- 旧截图及Git历史的公开范围已获用户明确授权；尚未commit/push/public，完整A01–A07/F01–F16及资产许可、标准PR拆commit仍未封版。下一项优化nested capability错误和继续Live/窗口族矩阵。
- 当前原始证据：`/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/self-foreground`；详见 [整体验收阶段报告](/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md)。同一四角色继续扩展，不替换历史baseline。


### 2026-10-10 R5 — 真正document-modal缺口修正并部署

- Source-only命名诊断检查101→0；真实零设备MCP同命令101/0/101/0，抑制参数回显/限定128字符/保留native catalog gate；冻结副本include_str缺失的compile101保留并修正。新安装MCP实际输出已独立验证。
- 自有modal fixture默认关闭，typed nullable Block/public beginSheet/endSheet，native父关系/visible/key/CG ID与按钮counter独立。Source同CLI101/0/101/0、3原hash恢复，38example测试。
- Native23真实父计数误改1→新增确切AXSheet-child/AXParent关系范围检查；Native24部署后父blocked/no input/counter0，Sheet safe1/close1/parent restored，全部terminal/released/no replay/detached/exit0。仅此准确专项通过，不冒充远程OS面板/全部sibling/所有模态。
- 新Agent9721/69c18019，signed8d90970…；新MCPf958512…/fresh41，原证书/DR/CA/profile/config与四权限保持。Original inode排他lease+当前域unfenced及旧reserves真实terminal/released后交换；历史21uncertain回执保留，不靠改写/清fence部署。
- 最新full workspace686/0/11/42、example38、fmt/Clippy-all/releaseAgent+MCP0。只ROOT产品源编辑，85 first-managed baselines继续保留同四角色，未新commit/push/public。
- 官方SessionEnd并不是UI切任务通知；下一项真实MCP UI resource capability gate，再宿主渲染viewer接续，不能用假visibility或私有CUA绕过冒充完成。完整A01–A07/F01–F16仍未封版。
- 当前报告：`/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md`；Native24证据：`/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/modal-fixture/NATIVE24_ACCEPTANCE_RESULT.json`。


### 2026-10-11 R10 — Live真实关闭通过与真人切窗差异修正

- 真实已加载MCP Apps组件与builtin预览：用户切任务隐藏／回来恢复、活动Close在剩余361s时requested停止41帧、worker结束、清图；源仍running，后来timer进程0。不是browser标签可见假设／到期停止／原生task-ID认证。
- Native39 typed后台drag1/79/1完整蓝线、release/no replay/进程0；用户确认切到目标，但81回调仍ChatGPT前台。差异保留，真人目标接管不算通过。
- ROOT自有fixture新增128条有界环境变化历史及自身bundle／name／策略元数据，修正策略false no-op误拒；两个同输入101/0/101/0，原3hash恢复、最终角色重应用。Native40实际1留存；唯一名称RWI Receiver41.app已在虚拟4启动、before0/ackfalse/after0实际读回，真人gate待开始。
- 最终workspace697/0/11/42、example45、UI7、fmt/全targets/features Clippy-Dwarnings/releasefixture0。无Agent/MCP/签名/CA/权限变更，无新commit/push/public；完整A01–A07/F01–F16继续，标准PR #1沿用。
- [当前完整报告](/Users/vincentadamnemessis/AI Projects/Real World Interaction/docs/validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md)；最新checkpoint `/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/NEXT_CONTINUATION_STATE.json`。


#### R10 Native41收尾：真实切入目标发生在拖拽前

- 环境历史确认用户协调的前台17800切换，早于实际typeddrag1922ms。前台1/79/1正确接收、释放／不重放，源timer0并detach；不是中途接管通过。旧39差异保留，不归咎于用户。
- 后续按原生down／active-path可见信号协调，不再以回复按钮两秒为工具派发时钟；Native42待启动，尚未创建。source51a frozen、唯一.app模板沿用最新成功41 command；全部A01–A07/F01–F16及标准PR发布门继续。


### 2026-10-11 R15 · 系统浮层与sheet自动验收
- own Receiver51测试／workspace702及fmt/clippy/build/UI7均通过；新默认关闭system_panel_controls与独立原生oracle。
- Loaded RWI将真实Color／Fonts从内建屏移到虚拟屏；covered Color真实切tab；浮层下父count1，sheet下父dispatch前拒绝，独立sheet count1/close1，source exit0/全部detach/no replay。
- Native父Live420x386、Color252x420；明确Resume同source后实际采集，Color requested stop完成。父仅expiry，不称UIClose。
- 新问题：暂时window_missing就永久pause；失焦panel的AppKit visible与on-screen不同；父Live未合成独立sheet；字体无名／视口外rows输出和walk成本。继续解决而非缩减完整计划；不再请求人工配合。


### 2026-10-11 R16 · Live暂时丢失的有界只读恢复（已部署与实机验收）
- Mode::Recovering、State.capture_failed/source_retry_ready/capture_succeeded：同source最多8次失败、1s退避；权限／身份／超时／display错误不自动恢复。手动Hide/Pause/Stop、TTL/presence/native pending/no replay保持。
- Source contract101/0/101/0，原3hash精确恢复；7gates0，workspace708/Receiver51/UI7。Agent26064/b4e398..，签名226c167..、DR/证书/MCP/CA/profile与4权限不变；加载工具直接验收，无Codex重启或人工问询。
- 实际Color34733 running→recovering/window_missing→running，frames90→92→96；调用方明确恢复own52 app前台，worker仅再采同source，loss后没有LiveResume、rebind、自动focus/unhide或输入重发。长期失去来源达到8次真实paused，不冒充任意隐藏窗采集。
- 前台变化让旧view失效，首次drag unknown_frame／native_execution=false；独立newview/newrequest52b才实际1/79/1、16BG/65FG、own actor1，原输入未重放。
- own50/51/52/53实际close exit0/全部6detach/12mutations terminal/released/no replay；Live52 requestedStop worker_done/清图/no pending。IAB5/6临时页已关；不是MCPApps/Host任务绑定完成。
- Font默认输出优先级继续处理；完整A01–A07/F01–F16与标准多commit/PR/publication尚未完成。


### 2026-10-11 R17–R18 · 默认摘要保留关闭控件、小型Live部署与自主验收
- `compact_controls` 折叠无名不可用容器，匿名按钮保留；完整控件页原序／坐标／动作／总数／覆盖率不变。真实MCP进程65项夹具默认1close、完整分页65。不是AX-walk加速或当前旧Host新格式验收。
- `panel_size` 最长边360；SF隐藏eye.slash、×关闭、可访问标签／tooltip明确预览、28点hit area保持。同一Source54 PID65752/CG34996/1320x1104：实际420x386→360x336，面积-25.39%，采集质量不降。
- Agent67302/ad37bc3a…签名5fe8b595…已部署，同证书/DR/CA/profile/四权限。当前加载RWI实测原生hide→APIresume→原生close：2条自身AXPress仍uncertain(-25200)，独立Live状态达标、no replay；源随后单独close进程0/4detach/3原请求terminal释放；IAB7/8关，用户原页保留。不是任务ID或前台恒定证明。
- 两source合约101/0/101/0，原hash精确恢复；相同DR `.app` 副本0/0/0/0。R18七门0/workspace716/Receiver51/UI7，fmt/Clippy-all-Dwarnings。新MCP69fa4e26…另行更新，initialize/list/targets旧新回滚重应用各0/41，不重启Agent或当前父MCP。
- 用户睡觉不可配合：不问重启/展开/切窗，用分配窗口与机器演员自主验证，不能声称真人输入、真实Host渲染、解锁／授权被替代。完整A01–A07/F01–F16及PR/push/public保留；不在此提交或封版。
- 最新实机证据：`/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/small-live-r18/SMALL_LIVE_ACCEPTANCE_R18.json`；四角色仍同目录原97 baseline。


### 2026-10-11 R19 · 自主FG/BG冲突、取消与恢复（不缩减全计划）
- own56实际5秒FG→BG：26FG/55BG，firstBG1642.49ms，sameCG35390完整1/79/1/no orphan。机器own57 timer一次；不冒充真人。系统CmdTab在drag之后真实own57→56，paired4/释放；没有中途键盘介入证明。
- 新唯一drag1500ms JS deadline：native1340ms/1/20/1，release-only短线，不补完整路径；旧uncertain/fenced/terminal保留。明确idle/两表0keys0buttons后只读恢复，旧结果完全相同/no replay、当前unfenced。
- stale前台tuple foreground_changed/nativefalse，own57仍前台；旧56也已到期，仍需liveA/B隔离case。56expiry0/57独立close0/2detach/5原请求terminal释放。
- 新问题：inactive own57 AXWindows -25204两次但同窗SCK成功，active AX正常；不推论unsupported/destroyed、不自动focus，不复发输入。开始改进error保留+readonly visual degradation及真实MCP过程门。
- 产品源代码／Agent5fe8／MCP69fa／签名／权限未变，旧716gates不是本轮新跑。三managed docs和同四角色更新；PR/public/全scope未封版。证据 `/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/foreground-conflict-r19/FOREGROUND_CONFLICT_ACCEPTANCE_R19.json`。


### 2026-10-11 R30 · 精确 AX 读取恢复与无需人工的实机复验
- 单一产品根上修改 `NativeMac::resolve_window_element_traced`，`coverage.window_resolution_recovery` 保留原 AXWindows/-25204；仅 type/PID/CGWindowID/role/rect 全部符合时接受一条 CFEqual 去重的真实窗口别名。原成功列表路径、模态、输入、租约、让步和 no-replay 不变，不自动聚焦或换窗。
- R30 八门全0；provider变体后当前workspace723/0/11/42，Receiver53、全targets/features Clippy0。源合约1/0/1/0；四原fixture源精确恢复、新helper absent后重新应用；同DR完整 `.app` 副本签名0/0/0/0。首次在bundle外验证单文件返回invalid Info.plist，改用完整独立bundle，不归因于生产证书/权限。
- 已部署同证书Agent13847/96e02335…/签名36686a66…；当前loaded MCP已自动重连新实例，四权限true、不请求授权，CA/profile/MCP4a29未动。
- 专用虚拟屏68/69：真实120ms自身AXWindows getter被系统调用42次，真实读取-25204后精确AXMainWindow恢复；69后台safe0→1、drag1/14/1，16条mouse回调均AppInactive/KeyFalse/SystemBackground，蓝线像素确认，无orphan。真实owned sheet读取仍candidate0，原错误/无authority保留，parent输入在dispatch前拒绝。CUA只关闭自己的sheet作独立对照，不作为RWI通过。
- 不再需要人工：RWI明确focus69原生前台与receiver回读一致，随后全局cmd+tab实际69→68；4个平衡事件/paired release。receipt内瞬时after仍69，独立targets/两receiver已68，不将回执替代goal。
- Live当前实际360x336点/720x672像素，源1320x1104不降质，圆形28点eye.slash/×与可访问label/tooltip。真实兼容页面和API hide/resume均回读清图/恢复；MCPApps tabs=[]，不虚称Host任务切换通过。CUA浮层按钮模拟点击未观察到动作且无callback entry证明，待继续定位。浏览器关闭前已duration_expired，所以不归因关闭；terminal resume保持stopped。
- 8条原请求terminal/released/no pending/no replay，4detach/pointer隐藏；68显式AX close0非到期，69关闭控件在不完整RWI及CUA AX树均未列出，未猜点击，600s自己到期close0（expiry1）。以上差异保留，不宣称两源都显式关闭。
- 原97 baseline条目不变，当前139条延展同四角色。完整A01–A07/F01–F16、架构12债务与标准multi-commit/PR/push/public保持未完成；下一步精确AXFocusedUIElement→AXTopLevelUIElement读取支持sheet，并继续native按钮/Host与并发键盘验收。


### 2026-10-11 R31 · 精确sheet顶层恢复与原生Live按钮实测
- `resolve_window_element_traced` 在原 AXWindows/-25204 只读失败路径补 `AXFocusedUIElement→AXTopLevelUIElement`；focused provider必须真实AX type/同PID，最终对象仍严格type/PID/CGWindowID/role/rect，只有旧两alias无匹配才读取；不读focused值/文本、不把AXWindow当sheet、不焦点切换、不重放输入。
- 八门全0/workspace724/0/11/42、Receiver53/UI7、全targets/features Clippy0。源合约1/0/1/0，恢复原2hash后重应用；完整独立.app同DR签名0/0/0/0。已部署Agent57562/4be7b9d3…/签名ff542ac1…，loaded工具自动重连，四权限true、CA/profile/MCP4a29/证书未动。
- own70/CG37665 与独立真实sheetCG37670：120ms自身provider getter实际29次；真实AXWindows-25204后4属性读取恢复精确sheet720x300，子safe0→1/close1、parent0/前dispatch阻断。所有记录的NSButton回调inactive/system-background；KeyFalse仅最终独立parent/sheet回读，不能外推每callback。
- 原生Live自身按键使用loaded RWI AXPress各一次：Hide后确实hidden/clear，APIresume后同360x336恢复，Close后requested/stopped/worker_done/clear/no pending。两次selfAX仍返回-25200/uncertain，原回执保留；独立goal已观测，不伪称ACK、绝不重发。旧CUA模拟无效果不能当原生按钮故障的证据；模型通常应使用computer.live控制自己的预览。
- 新MCPApps tabs=[]；public navigate ack=true仍非实际可见任务证明，跨参考任务后预览仍visible，不能说task绑定通过，也不尝试绕过Codex原生访问限制。只创建/关闭自己的IAB15，不读取参考任务内容或操作游戏/文档。
- source70显式AX关闭exit0/expiry0，7原请求terminal/released/no pending/no uncertainty，3detach/pointer隐藏。原97baseline不变、139同四角色延展；完整A01–A07/F01–F16、架构12债务、PR/push/public未完成。
- 下一项回归原计划F12：真实分配71确认parent/owned sheet多层画面和精确关系，补齐layered Live；F13原生跨窗DnD、F14浏览器、其他范围均保留，不把一个alias修复当封版。


### 2026-10-11 R47 · 无需人工的执行中系统切窗与小型 Live 复验

- 唯一产品源仍为本仓库。本轮只修改 Rust 接收靶场的 `Options.command_tab` / `State.command_tab` 与默认关闭的 `command_tab::native::Actor::post_once`；不是新增生产后台桥。两个显式分配的虚拟屏靶场，由 loaded RWI 建立精确窗绑定及前台顺序；第一次真实后台 canvas down 触发一次原生系统 Command+Tab，拒绝/部分输入不重试。
- 保留 R46 的启动顺序/CG 发布延迟及慢 AX provider 失败；不把首个 PID 窗口误当主窗。按 UID、kernel birth、bundle、exact CG ID/geometry/title/layer 绑定；running 文件不等于 WindowServer 已发布，任何按键之前必须确认真实 peer surface。
- R47/102 暴露靶场自身 guard 错误：先误挡 combined-only 残留 key12，再把自己发出的 Command 误作 HID 外部键；真实只发 Command-down/up（2 调用），没有切窗。改成与生产 `native/hotkey.rs` 相同的分段：首次 down 前 held-resource preflight，之后仍逐 down 检查权限/foreground/peer/最近 HID；不把全局表当持续人类来源证明，不取消真实让步。失败的蓝线不重放，104 是新分配/新请求。
- R47/104 实机：固定系统 chord 4 调用及配对释放；同 CG40524 的5秒拖拽 1 down/78 dragged/1 up，18后台/62前台 callback，首次前台接收在 down 后1211.197ms，实际手势4970.729ms，completed1/orphan0。原生 NSWorkspace/接收记录独立确认30164→33600；receipt里的瞬时 after 仍是30164，未拿它替代成功。是机器系统切换，不是真人抢占证明。
- 当前已部署 Live 实际320×303点／截图640×606，源高清1320×1104未下降；原生圆形隐藏eye.slash、关闭xmark，AX名称明确，无经典三色窗口按钮。实际 Hide→清图/移除，显式Resume→恢复，活动Close→requested stop/worker done/清图，关闭时源仍running。两次自身AXPress仍返回-25200/uncertain，独立状态确认效果但不篡改回执、不重发。
- 兼容 viewer 先真实 queued，再通过公开任务导航显示，原生采集29帧/正确内建屏后才称可见；没有伪造 presence。它仍是实际 browser-panel visibility，不是正式 MCP Apps/Host task-ID 绑定。官方文档未给 PiP 精确尺寸，未声称1:1复制其私有界面。
- 102/103/104均真实 named-close、lifetime_close_requests0、进程exit0；11原请求全部terminal/released/no pending/no replay，两条AX effect uncertain如实保留。12个本轮及过期自有 binding detach；只读恢复观测0 keys/0 buttons/flags0、stale session key12保留，input_sent=false，无全局自动释放。
- 同一 CLI/input：BASELINE1（没有--check-only）、MODIFIED0（配置合法/noGUI/noinput/native binding false）、独立 binary copy执行ROLLBACK后1且SHA等于原始、重应用0。不能把纯配置检查当native成功。完整四角色继续沿用原150路径与原97基线；R47实际11门全部0：workspace736/0/11/42、Receiver63、UI7；fmt/全targets/features Clippy-Dwarnings、release Agent/MCP 与架构门通过（旧12债务仍保留），不借旧R45绿灯。
- 正式 Host 任务绑定、真人竞争输入、完整 F01–F16/其它应用覆盖仍未完成；小浮层是已有部署的实机复核，不是本轮新部署。证据：`/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/command-tab-native-r46`；截图按真实顺序保存在 `/Users/vincentadamnemessis/AI Projects/Real World Interaction/outputs/validation/2026-10-11-rwi-autonomous-native-r47`。用户休息期间不请求展开/切窗/重启/权限；不能自动代替管理员/系统授权。


### 2026-10-11 R48 · Live 原生 AX 回执修复、无标签页组件与新会话接力
- 本轮只在预览自己的 NSButton 子类实现公开 `accessibilityPerformPress`：enabled/明确target/已配置toggle或stop检查后，一次 `NSControl.sendAction:to:`，返回真实触发BOOL。失败false、不重试、不发键鼠、不改外部应用AX执行器；ACK仍不等于Live效果。
- 已部署Agent64062/2ead7588-7da3-44b4-b856-04df7f796bfb。复用同证书/DR，config/profile/CA/MCP哈希与四权限保持；排他原inode lease及全部当前durable终态门通过才交换APP。无新授权/密钥替换/Host重启。
- 自有105/CG40636位于虚拟4，预览实测320×303点/640×606：loaded RWI原生Hide及Close各一次，两个AX回执均returned；独立回读hidden/clear→APIresume/running→stopped/requested/worker_done/clear，源仍存在。旧R47两个-25200/uncertain结果不升级、不重放。
- 无任何IAB标签页时，`show_live`的旧v1会话组件已真采集并显示，live3同binding fffe4aca…：65帧/可见/有图→切另一任务76帧/隐藏/清图/暂停presence。mcpapps tabs=[]仅意味着没有侧栏tab，不能等同未内联渲染。返回第一次公开导航MessagePort错误保留，第二次导航ACK但76帧/仍隐藏，**完整隐藏/返回恢复仍未通过**，不拿导航ACK充数。
- 105后来原生lifetime到期closed/exit0（expiry1），不称显式关闭；业务safe0/drag0。两个原生按钮原请求terminal/released/no pending/no replay，两绑定退役；formal live3最终duration_expired，不把晚到Stop当活动Close。兼容测试页23已关闭。
- 当前源码11门均0：workspace737/0/11/42、Receiver63、UI7、fmt/全targets/features Clippy-Dwarnings/release Agent+MCP/架构；新helper纯单测1，不冒充所有App兼容性。匹配source配置probe1/0/1/0，独立副本执行rollback恢复两原hash/新module absent，再重应用。原97baseline保持，四角色扩展151。
- 上轮00f58ca真实Mac+Windows CI已success；本轮源码须单独提交与验证。依据用户已允许插件旧会话不可用时新会话接力，创建同项目「Real World Interaction：Live 新会话验收」01a12a1a-5f77-7153-b9e8-609f2c788d2a，只验新MCP v2组件、不改源码/设置、不操作用户应用，不要求人工配合。原A01–A07/F01–F16目标不缩减。
- 原生证据 `/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-button-accessibility-r48/NATIVE_RESULT_R48.json`；公开API依据：https://developer.apple.com/documentation/appkit/nsaccessibilityprotocol/accessibilityperformpress() （返回动作触发结果而非业务成功），https://developer.apple.com/documentation/appkit/nscontrol/sendaction(_:to:) 。


### 2026-10-11 R49 · 新Host Live v2闭环通过与真实WindowsCI失败修复
- 新会话Receiver106真加载Live v2，无IAB代替：实际内建屏预览截图320×303，切离131/131帧停采集/隐藏/清图，返回同live4/binding251c7283…恢复139帧与真实截图；原生Close returned，166/166帧 stopped/requested/worker_done/clear，源仍running。之后源namedClose/expiry0/exit0、2绑定detached。父会话已逐项回读原始工具ledger和所有manifest hashes，不单凭另一模型的all_passed。当前任务旧v1返回缺口仍保留；v2实际用户需求闭环已证实，不要求Host task-ID加密证明来替代行为验收。
- `a197d30`远程WindowsCI真实失败：`pending_native_ownership_survives_quota_cancel_and_context_close`把Instant::now往回减301秒，在年轻的Windows时钟epoch上panic overflow。保留完整原日志与watch exit1；不是推论、不是Live变更导致的native失败，亦不借旧00f58ca CI绿灯。
- 修正Execution::retirable_at/Runtime::resolve_execution_at，用私有显式query时钟做确定性测试；生产入口仍真实Instant::now，TTL常量/owner/session/principal/ref/cleanup/fence/no-replay都保持。测试改为完成时刻向前推进，验证截止前不退休、截止时stale，并额外确认未来query clock也不能退休pending native资源；不跳过、减弱断言或等待5分钟。
- 首个focused cargo调用没有fixture feature，因此实际0 tests，不能算通过；纠正命令加--features fixture并保留原结果。R49匹配source配置probe1/0/1/0，独立副本ROLLBACK原hash完全恢复后重应用，非Windows原生证明；真实新头Windows job仍须重跑验收。
- R49实际11项本地门禁均0，workspace737/0/11/42、Receiver63、UI7与strict Clippy通过；focused fixture case实际1 passed。结果见 `/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/execution-retention-clock-r49/final-gates/GATES_EVIDENCE_AGGREGATE.json` 为准，不宣称旧737覆盖新源。完整A01–A07/F01–F16仍保留；新Host专项见 `/Users/vincentadamnemessis/AI Projects/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-mcpapps-v2-receiver106-2026-10-11/SUMMARY.md`。


## 2026-10-11 · R50：只读截图有界排队，复合预览实机闭环

- `Context::read_waiters` / `Runtime::dispatch` / `read_admission::acquire`：明确仅 `computer.observe`、`computer.capture_visual`、`computer.image` 可在同一上下文内等待；队列最多 8 项、等待最多 5 秒。执行器仍串行；输入、绑定、恢复等保持立即拒绝，不排队、不重放。取消、关闭和丢弃 future 释放队列名额。
- 实际加载 MCP、同规格专用虚拟屏窗口：旧版 8 次并发 snapshot 成功 1 次、7 次 context_busy；首个候选虽修复 observe，但预览 image 仍忙，依旧 1/8，失败证据保留。补齐 image 后最终 8/8 同时返回画面和 7 个控件，整批 2452ms。不是把快速报错当“性能好”，也不声称并发执行原生 API。
- 探索性 n=8：串行 snapshot512 中位 247.5ms；缓存 controls 中位 7ms；纯视觉 capture_visual512 中位 98.5ms。均为 Host/tool wall time，非原生 CPU；纯视觉不提供语义控件或输入帧，不能与 snapshot 等价比较；不足以估计稳定尾延迟或通用应用性能。
- 7 个 admission 测试包括 Runtime 的 8 路 observe→image 复合链、独立输入许可未使用、终态和资源回收。当前完整 11 门禁 exit0：workspace 744 passed / 0 failed / 11 ignored / 42 suites；Receiver 63、Live UI 7；fmt、严格 Clippy、发布构建及架构棘轮通过。旧字段误接编译101、错误 finish 前验收断言101、无PNG测试 fixture 参数101均保留并修正，不记作通过。
- 两轮 Agent 用既有签名身份原子部署；最终 Agent PID46886 / instance70635301-549b-4a30-b6ad-012de8a8d4f0。MCP、配对 CA/profile、签名证书/DR、四项权限不变，不要求用户授权或重启。Receiver108/109 均由实际 AXClose 关闭、进程0、expiry0、已解绑；不操作用户游戏或文档。
- Live 已有真实 Host v2 验收：320×303pt、无经典标题栏三按钮，隐藏 eye.slash／恢复 play.fill／关闭 xmark，原生 tooltip 和可访问动作名。当前复核 Apple Buttons 主源（https://developer.apple.com/design/human-interface-guidelines/buttons）；不是私有 Codex 资产克隆，也不把当前旧缓存 v1 的失败改写为成功。
- 本轮源文件配置验收 BASELINE false/exit1 → MODIFIED true/exit0 → separate-copy ROLLBACK false/exit1 → REAPPLIED true/exit0；精确恢复原始哈希/新文件不存在。不是生产服务回滚后的性能验收。四角色继续沿用原事务。
- 证据：`work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/native-readonly-pressure-r50/`。完整 F01–F16 仍保留；hover tracking/tooltips、隐藏/最小化等窗口状态及跨应用 DnD 等未完成项不冒充验收。用户休息期间不再请求配合，只用已分配 own fixture 自主推进。

R50 封版补查：隔离 `cargo test -p rwi-agent --no-default-features --lib read_admission` 实际发现 fixture 测试未加 feature 条件（exit101），已为仅测试的 RasterFixture/复合测试补齐 cfg；同命令现 6 passed。最终重跑全部11门禁仍 744/0/11/42；发布 Agent、MCP 和 Receiver 三个二进制哈希与已实机验收版本完全相同，故不重复部署或重放输入。


## 2026-10-11 · R51：补齐当前验收事实，保留悬停／系统共享菜单缺口

- HEAD `3e1998b` 的实际远程 CI `38129247364`：Mac、Windows 两个 job 均 success，独立 gh run view 与原 watch exit0 已核对。不是把排队/进行中视为通过。
- 专用 Receiver110 在虚拟屏4、默认 first responder 是按钮，应用 active/key/frontmost；一次真实 typed RWI hover 返回，原生 App/Window 均收到精确 own-window MouseMoved（点落 hover zone），但视图 move、enter、exit、tooltip 全0。未开启 cooperative responder 校准，不重放输入；前台并不因此自动获得 tooltip。这是待修复/适配证据，不是“不可能”的结论。
- CUA 的当前公开 native App 接口不含 hover，所以未执行或声称 CUA hover 对照。只读 getApp 开始观察后，系统 Window sharing 替换了三颗标题栏按钮；CUA 可展开菜单看到 Close Window，RWI 当前 selected-window snapshot 未列出菜单项。只读 Rust probe 观察到 AXMenu/-25205、AXChildren/-25212、AXWindow/-25212；不能把属性读取失败当菜单不存在，菜单消失原因也未证实。
- cleanup 使用 CUA 共享菜单 Close Window 一次；随后 getAXState 返回 noWindowsAvailable/-10005 的原始错误保留。独立 fixture state=closed、expiry0、进程exit0、RWI detach=true、原 hover 操作 terminal/resources_released；并非 RWI 的菜单关闭验收。首次 cleanup 脚本在缺失 Close window 控件时 TypeError，发生于输入前，保留而不重跑原 hover。
- R47 Cmd+Tab 原始日志复核：首down1791705773463，系统 chord1791705774483，独立环境采样1791705774739变成目标前台，动作仍1/78/1。actor 的即时 after 值仍是旧PID，不覆盖随后真实采样；保留完整原记录，不重演已完成输入。
- 修正文档里过期的“正式 Host MCP Apps 未验收”：R48 fresh Host106 真正 v2 渲染、away停采清图、return恢复同绑定、Close停止且source存活均已有独立证据。F12 的 foreign-PID/system-menu 缺口仍在，不能混为一谈。整个 F01–F16 计划继续，未标全量完成。
- 产品 Rust 代码及安装 Agent/MCP 本轮未修改；本轮只更新事实账本，不再次提交或触发部署。


## 2026-10-11 · R52：显式前台悬停闭环，默认后台路径不降级

- 新增 `MovePointerOptions::ForegroundSystem`；仅调用者明确提供 `move_pointer.value.delivery=foreground_system` 与精确 `expected_foreground` 时，使用一次 CGEventPost(HID)。仍要求当前选定同窗口/PID/出生身份、原生 foreground、既有 post/listen 权限、HID 空闲、共享输入 lease、原生引用及持久化不重放；不自动激活、不把后台失败改成全局输入。默认 `background_window` 完全保留。
- 用同一 Receiver112、同一视图点512/280、同一 foreground tuple 与 options 对照：旧 Agent `invalid_input_value` / before-dispatch / hover0；新 Agent enter1、move1、tooltip callback1，真实绿色高亮，默认 first responder 仍是按钮、无 receiver 校准和鼠标按键。生产 Agent 已用同证书/DR 原子部署，PID15620 / instance05e73ec4-2f49-4524-a926-e6fbcf2fe816；MCP、配对、四项权限均保持，无 Host 重启或人工配合。
- 首轮构建 ENOSPC exit101 原样保留。只清理本项目可重建 incremental/debug dependency 缓存，未清理别的项目、源码、安装程序或验收证据。按原11命令恢复后全部0：workspace750/0/11/42，Receiver63、Live UI7、fmt/严格全targets/features Clippy/发布构建/架构门通过。
- 运行中再次 ENOSPC：一次 foreground exit 在 durable reservation 前拒绝，无原生输入；原操作已终态/释放，不重放。Receiver112 实际关闭/expiry0/解绑，但输出曾失败，进程 exit1，不改写成完整清洁验收。原默认 addressed reenter 因空白像素整帧变化 stale_reference 拒绝；随后真实光标自然重入不能算该请求成功。
- 独立 Receiver113 清洁复验：先显式移动到自有按钮外区，再进入、区内移动、退出；相对外区基线新增 enter1/move1/exit1/tooltip1，光标原生回读对应所请求点，down/up/safe actions均0，无校准。实际同 PID tooltip 窗口曾被控制器按 PID 误选，TypeError 在输入前；已保留、退役，改用精确 main CG41271。错误 tooltip-window foreground tuple 真被拒绝 `foreground_scope_mismatch`；最后 AXClose、expiry0、进程exit0、全部原请求terminal/released/no-replay、两绑定均退役。
- Live 既有小预览320×303pt和原生 eye.slash/play.fill/xmark按钮、tooltip及可访问名称继续沿用；官方 Computer Use 文档只说明 picture-in-picture，不提供精确像素规格，不声称私有 UI 1:1 克隆。正式 v2 隐藏/返回/关闭已有 R48 独立 Host 证据，不重复请求用户配合。
- 本轮是显式前台能力，不能代替尚未完成的后台 cold-start tracking、系统共享菜单、隐藏/最小化、跨应用 DnD 等 F01–F16 项；全量目标保持未完成。证据与真实时间顺序截图见 `outputs/validation/r52-foreground-hover-2026-10-11/REPORT.md`。


## 2026-10-11 · R53：显式后台能力隔离、发送侧时钟修正与未完成验收

- 真实新回归先4pass/1fail、exit101：`BackgroundWindow` 显式选项无条件通过未声明路由的后端。`MovePointerOptions::require_capability` 现要求 pointer_move implemented 与 default_delivery=background_window；Engine 只为显式 value 做新增检查，bare/default路径不变。6项 focused0，fixture证明显式拒绝后backend calls0、bare move calls1；已拆分 commit a2b0030。
- 纯 Rust/公开 CGEvent getter 观测：NSEvent move/enter/exit 转换 CGEvent 后，字段58=1e9 与timestamp相同；写58=1把timestamp改成1。旧 `PRIVATE_WINDOW_ROUTING_FIELD` 命名错误，现移除该写入，PID/window51/坐标/标志仍保留。匹配确定性测试原123456789→1失败101，修正后原timestamp保留/exit0；旧“新event应自带当前时间”假设101（实际0）和漏清旧常量编译101均保留。旧 App/Window 原生接收记录已是系统更新后的正常时间，所以**未证明这是hover0的原因**。
- 当前复合源码11门全0，workspace753/0/11/42、Receiver63、Live UI7、严格fmt/Clippy/发布构建/架构；中间752是仅能力修正版本，不混用。同证书/DR原子部署 Agent4091 / instance67e9b9d1-8935-4a5f-94f1-aa24a1c7a729，配对、MCP、四权限不变，不要求重启或配合。
- 真实 loaded MCP 在自有116（虚拟4）系统后台接受显式 background_window；App/Window 收到精确MouseMoved、hit hover_zone，但view/enter/tooltip仍0、无校准/按钮，不升级成全后台hover完成。随后拖拽两次都在snapshot阶段 AXWindows/-25204 停止，未调用 drag、不重放。capture_visual 能返回真实图片；CUA对同自有116只读也timeoutReached/-10005，因此不武断认定只属于RWI。采样main stack在environment_sampled→flush_sampled→NSString/CFString创建；只是一秒样本，不足以认定死锁或锁屏。PID1588实际是iStat Menus而非loginwindow。
- 114–117均实际lifetime到期、closed、进程exit0；不是显式RWI Close验收。相关source绑定已退役、唯一实际BG move原请求terminal/released/no replay。source配置BASELINE false1/MODIFIED true0/独立copy ROLLBACK false1精确4hash恢复/REAPPLIED true0，原97 baseline与同四角色保持。
- 前台R52、实际v2 Live和R47执行中切窗结果保留，不复演。完整F01–F16仍未完成；下一步继续隔离环境采样与AX消息可用性，并处理真正后台tracking、系统菜单等。


## 2026-10-11 · R54：AX只读失败仍保留画面，不授予输入

- `ax_unavailable_for_visual` 仅为精确AXWindows只读CannotComplete(-25204)、unsupported/no-value或完整无歧义AX搜索放行独立CG/SCK画面；原三次settle保留，权限、身份、其它属性、action/replay错误仍拒绝。`visual_only_consistency` 保留原Fault及三次attempts，不将timeout解释成AX不存在；binding、mapping、controls、mutation_ready均不生成。
- 新focused基线assert失败101，首次候选u8/usize编译101保留，修正后同命令1pass/0。当前全部11门exit0，workspace755/0/11/42、Receiver63/UI7、fmt/全targets/features Clippy-Dwarnings、release及架构门通过。匹配source配置1/0/1/0，独立copy执行rollback恢复精确四hash再重应用；不是生产回滚或后台业务成功。
- 同证书/DR原子部署Agent46538 / a05ac614-8360-4dc5-8a59-e44c7d3a40ea；排他原inode lease与当前durable终态门先通过，CA/profile/MCP/四项权限未变，没有Host重启或人工请求。
- loaded MCP实际own119及独立second cover121在真实AXWindows25204/三次attempts后返回各自原生画面；pixel/window resolve两次都target_binding_unknown/native_execution=false。own120正常alias路径在部署前后均7controls，不能说是本轮修好了AX provider；后续fresh own120又变visual-only，drag未调用，不重放。
- 去掉environment sampling的own118仍25204，因此它不是充分根因解释；一秒采样255/no-longer-running原结果保留，不能认定deadlock或锁屏。own118–121均到期closed/expiry1/进程exit0而非显式Close，safe/drag输入全0；独立PID检查均不再运行，所有新binding已detached。
- 真实顺序图片保存在 `outputs/validation/r54-readonly-ax-2026-10-11/`；03是原1320×1104，不将显示缩放当源分辨率。Live既有320×303pt、eye.slash/play.fill/xmark、真实v2任务隐藏/恢复/关闭继续保留，不复演已完成操作。
- Apple的CannotComplete说明是消息失败/未响应，不能当AX缺失（https://developer.apple.com/documentation/applicationservices/1462091-axuielementperformaction）；API timeout可按对象设定（https://developer.apple.com/documentation/applicationservices/1459345-axuielementsetmessagingtimeout）。本轮只重试read、不重发action。
- 完整F01–F16仍未完成，尤其真正后台tracking/tooltips、系统共享菜单、隐藏/最小化、跨应用DnD等；用户休息期间不再请求切窗、展开、密码或权限。唯一源根及同四角色不变；基线从155扩为156，新增此前未纳入的native visual源，原97全部不变。首次重构副本漏文件的验收失败1保留，修正后重跑。


## 2026-10-11 · R55：自然冷启动后台拖拽实测，悬停缺口分开保留

- 按R54 checkpoint真实启动own122（PID64052/CG42266/虚拟4），regular app、无environment sampler、默认first responder为NSButton、无cooperative校准。初次AX在第二次read恢复，返回7控件/正向输入binding，未把只读图当输入。
- loaded RWI一次显式background hover：App/Window都收到type5、正确own window/hover zone；view/move/enter/exit/tooltip仍0。一次不同的新typed drag：实际NSView接收1down/16dragged/1up、completed1/orphan0，1320×1104实际蓝线可见；18个回调采样均app inactive/window nonkey/frontmostPID35390。不是连续前台/硬件来源证明，不外推所有应用或拖放DnD。
- 原hover与drag durable请求均terminal/resources_released/no pending/no uncertainty/replay=false；volatile execution refs在保留期后expired的原错误不改写，按明确request重新只读查询，不重放动作。第一次release错误字段target被schema拒绝；纠正device_id时lease已过期unknown_lease，不假称显式release成功，也不是原生资源未清理。
- 122后来真实lifetime到期closed/expiry1/进程exit0、binding detached；Close尝试停在process_identity_unknown，未调用点击，不称显式Close验收。
- 本轮只更新事实，不改Rust、不部署、不为了每轮对话触发提交/Action；R54同一源码的755/0/11/42门禁及精确8d3f705 Mac/Windows CI证据保留，不能说是新性能/全量兼容性结论。原四角色与156原字节基线延展，完整F01–F16继续未完成。
- 再复核已有50仓库/150正文研究及Apple activeAlways公开契约：允许inactive tracking并不代表一条外部PostToPid必然生成所有tracking/tooltip；不伪造第三方tracking指针、不偷偷激活/warp来充当后台成功。https://developer.apple.com/documentation/appkit/nstrackingarea/options-swift.struct/activealways ；Hammerspoon app post实用CGEventPostToPSN，非本进程sendEvent的跨进程接口：https://github.com/Hammerspoon/hammerspoon/blob/master/extensions/eventtap/libeventtap_event.m 。


## 2026-10-11 · R56：sheet隔离通过，区分AppKit可见与系统面板呈现

- 存储映射后继续原唯一源路径 `/Users/vincentadamnemessis/AI Projects/Real World Interaction`，实际卷 `/Volumes/Codex-RWI/Real World Interaction`；当前shell显式workdir，不进入旧cwd壳。只读复验旧123已到期closed/exit0；不重放原sheet/颜色动作。只比较当前156受管源，未把另一会话的282951全树校验报告当成本任务自行执行。
- 原123 sheet：parentCG42287/input blocked，parent Safe动作checked_context_unavailable/native_dispatch=false/计数0；独立sheetCG42292安全按钮计数1、Close后visiblefalse/attachedfalse。首次typed click漏at.kind是schema拒绝/计数0，纠正参数和新request后执行成功，不是原生不可用。
- 为自有fixture的SystemPanelOracle补只读hides_on_deactivate/on_active_space/occlusion_state/quartz_description；通过公开CGWindowListCreateDescriptionFromArray只查一枚pointer-sized windowID，再核对自身PID/id，Create/Get由CF RAII释放。无全桌面枚举、图像、输入授权、panel策略修改。未读取保持null；CG可选onscreen字段缺失仍null，不能改成false。focused基线缺诊断101，同命令修改后1pass0；完整11门0/workspace755/0/11/42、Receiver64/UI7。
- 新124：Colors与Fonts分别真实CG42817/42831，初色彩窗在内建屏且不完全落单屏（0,771,266,454/displaynull），既有place_window已能原生移到虚拟4且两次settle确认；不为一个并不存在的placement错误改后端。各自原生画面与控件可读。
- getter明确两panel hidesOnDeactivate=true。新peer125启动时已自然成为前台，随后RWI focus125是already_foreground/native_requests0，不能称工具造成该切换；source124 inactive时AppKit isVisible仍true，但两panel退出on-screen catalog，exact-CG描述仍同owner、onscreen可选键缺失。一次明确的RWI focus124经public AXRaise/AXFrontmost使54126→48954，独立记录同panelID/位置及catalog重新出现/onscreentrue。符合AppKit hide policy；不是旧123所有window_missing原因的普遍证明，也不是后台hidden panel输入验收。
- 清理时两panel再次window_missing，未点不存在的Close；只对fresh parent/peer执行各一次AXClose，124/125 closed/expiry0/进程0，retained panels isVisiblefalse。123是到期expiry1而非显式Close。13原durable请求全部terminal/released/no pending/no uncertainty/no replay，所有6相关binding退役。
- 生产Agent/MCP/四项权限不改、不需要Host重启。源配置BASELINE1/MODIFIED0/独立copy ROLLBACK1精确3hash恢复/REAPPLIED0，原四角色继续扩展；不将source配置试验当生产回滚效果。完整F01–F16仍未完成，background hover、foreign-provider menu、hidden/minimized输入、跨应用DnD等保留。
- 主源：Apple hidesOnDeactivate（https://developer.apple.com/documentation/appkit/nswindow/hidesondeactivate）与Quartz描述指定IDs（https://developer.apple.com/documentation/coregraphics/quartz-window-services）；正式报告/原图在 `outputs/validation/r56-layered-panels-2026-10-11/`。


## 2026-10-12 · R57：精确缺窗诊断部署及同源原生对照

- NativeMac::window_record / visual_window仅在精确on-screen lookup miss后，以public CGWindowListCreateDescriptionFromArray查询一枚pointer-sized ID，核对PID/id；CF Create由RAII释放。window_record_probe::missing保持window_missing，同时报告native_record_present/owner_matches/native_onscreen；hidden/destroyed未分类保持null。不返回Window/图像/frame/reference，不激活/unhide/fallback/replay；AX visual-only策略不因此扩大。
- 新wiring测试真实基线101→修改0，四projection测试0。首次Clippy len_zero101保留，is_empty修正后当前完整11门exit0，workspace760/0/11/42、Receiver64/UI7、fmt和全targets/features Clippy-Dwarnings、两个release和架构门均通过。
- 使用既有成功控制器模板，gate路径纠正为final-gates-current；持有原inode排他lease，旧instance全部durable资源终态后原子交换同签名Agent。新PID34800 / instance84129a56-ab4a-4672-91dc-0b18ef867255；installed SHA256 abc4f24b8bea2bbbb656cd5b8a5f2107383ffba02f43b28bd475832aa07e0cb1。稳定证书/DR、MCP5cf8424、CA/profile/config及四权限不变，无Host重启/人工请求。
- 自有126/CG43051与Colors CG43059在Agent交换前后同一原生实例：旧snapshot/capture_visual只报window_missing；新两路径仍错误，无新pixels/输入binding，但准确读出same-owner native_record_present=true、native_onscreen=null。fixture getter isVisible=true/hidesOnDeactivate=true、inactive，说明不可把该getter或catalog absence当呈现/销毁证明。显式focus与独立rediscovery是单独的新动作；不隐藏focus后再次退到后台导致的新miss。
- 原Colors AXPress/-25204仍uncertain，早期计数0、晚期计数1；没有重放。七原请求全部terminal/released/no pending/no uncertainty/no replay。126与127各fresh AXClose一次，closed/expiry0/进程exit0，six bindings detached；没有点击隐藏panel的Close。顺序原图、hash和结果在outputs/validation/r57-window-missing-context-2026-10-12/。
- 同输入source配置BASELINE false1→MODIFIED true0→独立copy ROLLBACK false1/三个hash+module absence精确恢复→REAPPLIED true0。沿用同四角色从156扩为158，原97immutable基线不改；不称生产回滚。Live已部署320pt紧凑比例与eye.slash/play.fill/xmark，R48真实v2显隐/返回/close证据保留；官方页面未给私有UI精确像素规格。
- 完整F01–F16未完成；继续background cold tracking、window-local/offscreen、foreign-provider菜单、隐藏/最小化、跨应用DnD等。用户休息，不请求人工配合；不以本次诊断补齐代替后续原生实现。


## 2026-10-12 · R58：独立只读窗口画面不再误要求完整单屏

- 用上一轮checkpoint实际启动严格window-display边界合同（1pass/0），不复演已完成GUI。新增record_for_visual的窗口局部合同真实1pass/1fail/101，保留旧strict行为；修正为可选containing_display后同命令2pass/0。只改独立visual record，保持on-screen精确PID/ID、session/process birth、重复行、SCK owner/frame/contentRect/scale、pre/post拓扑/几何检查；无display时仍null，不赋予输入或假称hidden可拍。
- 完整11门exit0，workspace762/0/11/42、Receiver66/UI7，fmt/全targets/features Clippy-Dwarnings、release/架构门通过。新增fixture --boundary-right只在显式allocation启用，3/4宽在所选screen、1/4跨出，精确frame与screen回读，不回主屏；默认完整单屏、重复/混合模式拒绝保留。
- 同证书/DR原子部署Agent68669 / 4a4e2cf7-a45c-4996-8f79-5f8f2a40a22a，signed SHA256 f55c53358783bcfb29858d0f25e219db9d6ada9aa273ef5c522014a076a37b10；原inode排他lease与durable终态资源门先过。四权限、MCP5cf8424、CA/profile/config不变；没有Host重启、权限/人工请求。
- own128（PID68206/CG43156）前后同一个process_start/CGID/位置：[3225,504,660,552]，Virtual4右缘3720，catalog.display=null。旧独立capture_visual报visual_display_unknown，新返回真实完整1320×1104/122552bytePNG；普通snapshot在旧版已可读7controls，新版仍可读，但两者mutation_ready=false、input_reference_available=false、original_to_desktop=null。不是修好了已正常的snapshot，不把响应图的visual_to_desktop借作输入frame。
- fresh AXClose在checked_context_unavailable前置拒绝、native_dispatch=false；另一次明确的cleanup placement在AX读降级后target_binding_unknown/native_execution=false，未move、不重放。三个binding退役；源最终真实到期closed/expiry1/进程exit0，所有Safe/drag/hover/text/scroll输入计数0，不称显式Close成功。保留这些window-local输入/语义动作缺口，继续真正实现，不以只读成功替代。
- 配置BASELINE false1/MODIFIED true0/独立copy ROLLBACK false1/REAPPLIED true0，六源pristine hash精确恢复，非生产回滚。沿用同四角色/累计158路径与原97基线；真实顺序原图/报告在outputs/validation/r58-window-local-visual-2026-10-12/。整个F01–F16保持未完成；过去CmdTab、Host v2 Live、sheet等已完成结果不重演。


## 2026-10-12 · R59：已恢复，窗口局部后台输入原生闭环

- 合并后根/旧Codex-RWI/旧AI Projects alias实际同对象，158受管源hash一致；不改迁移记录、不重建卷。先按存下的controller真实核对fa580ba对应38161295476：watch0、Mac+Windows两job success；这是恢复后的首个未完成操作，不重复旧GUI。Goal服务仍返回paused，未调用不支持的resume或新建替代goal；执行依据用户此前“搞完恢复会话”的条件授权与已确认目录状态。
- native::window_mapping_ready/display_layout将完整单display包含从input映射移除，改为有限Window几何+实际active unrotated交集；on-screen exact native Window/AX/SCK核验、layout digest、object/properties、lease/no-replay和modal等不变，完整离屏/旋转受影响Surface仍拒绝。display assignment仍null。foreground_move::guard单独验证point唯一命中一个unrotated active display，不clamp/global fallback；新负向point规则本轮仅纯测试，不称HID实机负向完成。
- 新mapping合同基线101→修改2pass0；首workspace旧wiring字符串失败101/partial490/1/9/16保留，纠正到guard(self,foreground,target.point)后完整11门0/workspace765/0/11/42、Receiver66/UI7、fmt/严格Clippy/release/架构通过。首保存大JSON argv被OS拒绝Argument list too long（未启动命令），纠正逐event写入，保留error来源而不捏造exit。
- 同证书/DR部署Agent18993 / 73001bbe-91f1-4177-9114-7f45a3b236f1，signed hash d44ee05a5ed5d84e99e3b44ada745110f64f3aa06f0d09168abbb4866380d7a7，原lease inode排他/durable资源门先过；四权限、MCP5cf8424、CA/profile/config未变，无Host重启或人工请求。
- 同native129/PID15825/CG43580/process birth和[3225,504,660,552]旧snapshot有图但mutReady/inputReffalse；新Frame自身map[.5,0,0,.5,3225,504]与两ready true。源仍display=null/右165pt出屏。一次AXPress Safe1；一次typed BG drag实际1/16/1/completed1/orphan0，完整1320×1104蓝线；18鼠标callback均inactive/nonkey/frontPID97732，非连续/hardware证明，AX语义非mouse input。
- outside ScrollArea advertised AXScrollDownByPage却返回-25205/uncertain，scroll events0/clip0，未重放或改走其他输入。保留四原请求terminal/released/no pending/no uncertainty/no replay。Fresh AXClose一次后源closed/expiry0/进程exit0，两binding退役；不靠timer冒充Close成功。
- 配置false1/true0/独立copy ROLLBACKfalse1/REAPPLIEDtrue0，七源pristine hash精确恢复，非生产回滚；同四角色158与原97不改。真实顺序原图/报告在outputs/validation/r59-window-local-input-2026-10-12/；F01–F16全目标仍未完成，不以这一个窗口的成功推断通用App/hidden/DnD/hover等。


## 2026-10-12 · R60：偏出显示器的局部后台输入实机闭环

- point_element先正向区分物理屏坐标与仍有有效屏交集的window-local点；后者只从精确AX窗口的有界原生子树取包含实际点的对象，不借用应用级hit、不clamp、不改delivery。application_hit_geometry校验本身rect，same-window fallback必须CFEqual原生关系；树选窗口不继承empty-window application-hit证明。Facts::validate保留hit_rect等guard并补紧凑数值诊断，声明只阻止当前batch、先前batch可能已发送，不诱导replay。
- 130原refusal/0输入/expiry1exit0保留。第一候选在同一131仍拒绝，真实hitBounds[1800,0,1920,30]不含point[3745,844]且same_native_window=false；不能把其角色或clamp原因凭矩形猜出来。第二候选同131、同point、一次新wheel原生生效：inactive/nonkey/foreground95007，scroll0→1、clipY0→240、原图row00→08；385ms是该适配器调用墙钟，不是性能优越性。
- 一次明确RWI focus131实际95007→98005，然后同点foreground_system move得到foreground_point_unmapped/rejected_before_dispatch/native_dispatch=false；这是实机前台点guard执行，而不是先前hit_rect失败冒充它。131/132明确AXClose、expiry0、进程0，两个binding退役；7原durable请求terminal/released/no pending/no release uncertainty/no replay。
- 最终Agent2772/89dec9f4稳定同证书部署，四权限true，安装MCP/CA/profile/config不变，无用户配合或Host重启。最终当前源全11门0/workspace768/0/11/42，Receiver66/UI7。原四角色扩展，同输入source配置1/0/1/0及精确hash恢复；不声称生产回滚。
- Live沿用已部署的小320点上限/原生hide-close图标；保留R48真实Host闭环，不伪造本轮用户可见验收。全F01–F16未完成，generic tracking/tooltip、跨显示器drag、hidden/minimized、foreign-provider菜单和跨应用DnD仍保留。当前修改不因一轮对话自动commit/push；既有远程CI不是本候选CI。
- 正式报告及按实际时间顺序的原图：outputs/validation/r60-offdisplay-background-input-2026-10-12/REPORT.md。


## 2026-10-12 · R61：精确窗口与物理命中分离、真实canvas跨屏界拖拽

- 134原quarter边界没有让canvas跨界，未将它冒充验收。新增fixture-only boundary_canvas_right/Rect::place_boundary_canvas_right，原view/role/responder/oracle不变；parser1→0/check-only无GUI及2个纯测试。source/pristine hash记录未改原97。
- 135同PID的Colors/Fonts先于main，第一次误选只观察，按已分配CG44120纠正后真实drag在hit_rect拒绝/0输入；hitRect[3205,740,470,270]不同于point[3676,829]。面板出现原因未知，不把同PID当owned-provider证明。原135请求保留不replay；135/136到期expiry1/exit0。
- point_element快速application hit必须native CFEqual精确Window且geometry含point，其余独立查selected native Window child tree；不借用foreign hit、改delivery或继承empty-window application proof。foreground_move::guard新require_foreground_pointer_hit做物理screen positive owner/window/geometry/readable检查；background metadata不授权foreground event。
- 修正部署后新137明确inactive/nonkey，peer138前台：global[3676,829]→[3781,829]跨3720右界，真实down1/move16/up1/completed1/orphan0，18NSResponder callbacks全部inactive/nonkey/fg29079/ownCG44174，真实PNG蓝线，局部[196,79]→[301,79]。随后明确focus137，samepoint foreground_hit_unproven/no native dispatch；另一有效foreground point真实hover enter1/move1/tooltip1。137/138明确Close/expiry0/exit0/detach；9durable terminal/released/no pending/no uncertainty/no replay。
- 同稳定证书Agent28828/e57ec955已部署，4权限/CA/profile/config/安装MCP不变，无人工配合或Host重启。完整11门0/workspace769/0/11/42、Receiver68/UI7；源skill小幅补精确window选择及两种grounding，validator0，未覆盖当前cache。四角色保持同集合并扩展、matching source配置1/0/1/0及精确hash恢复，不称生产回滚。完整目标/计划未完成，剩余generic background tracking、复杂layered provider/whole offscreen/DnD等继续保留。
- 正式报告：outputs/validation/r61-exact-window-cross-edge-drag-2026-10-12/REPORT.md；原图按实际顺序排列，raw截图不提交Git。


## 2026-10-12 · R62：框架pointer状态、真实Computer Use对照及private field58内存校准

- fixture-only DispatchEvent::framework_pointer/UI::framework_pointer公开getter诊断：只own window匹配时读NSEvent.mouseLocation与own-window/hover转换，未知null，不改responder、鼠标位置、active/key或tracking counters。增加2纯测试，初msg_send comma warning保留，修正后全11门0/workspace769/0/11/42、Receiver70/UI7。
- 原139 inactive默认move app/window各1但view/tooltip0；140 even active/key，eventWindowPoint[100,382]与framework[-1151.03125,130.53125]不同且insidefalse。Cua真实一次无害click与RWI同点click均实际down/up、inactive/nonkey、hover0；不杜撰Cua独立hover方法或作异intent耗时比较。subtype3/0与flags1048576/0记录，来源未知不猜。明确focus140+foreground_system move后位置匹配/insidetrue/enter1move1tooltip1。
- 最终源141启动时指针已经在其hover，enter1/tooltip1是既有状态；其前台addressed move0→1不可算后台。focus不覆盖它的右peer142后141 inactive/nonkey/fg76688，既有tracking仍inside，独立新BG move1→2，条件性view接受已证实但泛化cold hover未完成。139/141/142明确Close expiry0/进程0；140到期expiry1/进程0，process_identity_unknown之后的JS读取elements TypeError保留，未发送Close，不replay；11durable全部terminal/released/无pending无uncertainty。
- 原生Rust skylight_event_field_probe仅本地event内存：SLEventSetIntegerValueField(58,987654321)使CGEvent timestamp123456789→987654321，post/record只查symbol不调用，无authentication/窗口/输入/cursor改变。重取primary pinned tree源码；trycua desktop hover源码确为warp+HID且两次post，不能当真后台copy；不照抄field58 gesture注释。
- 生产Agent/MCP/稳定证书/权限不改；诊断和条件对照不是“hover已修复”。全计划继续，source四角色同集合扩展及1/0/1/0 hash恢复；正式原图/报告outputs/validation/r62-native-tracking-framework-state-2026-10-12/REPORT.md。


## 2026-10-12 · R63：显式SkyLight实验通道与后台tracking接收对照

- MovePointerOptions新增background_skylight_experimental严格opt-in；仅MouseMoved、一条fresh guard后计数的SLEventPostToPid，无默认切换／认证／field58／warp／自动fallback。符号进程期缓存、失败关闭library，无每次输入泄漏。新核心3／native内存2测试，完整11门0/workspace774/0/11/42、Receiver70/UI7。
- 同稳定证书部署Agent2300/509117ee；实际loaded MCP返回新capavailable=true，四权限／CA／profile／安装MCP不变、不需人工重启。143既有tracking后自然到期0；新144右侧cold hover0，peer145前台：public与SPI各一条type5准确达App/Window，仍view/tooltip0且framework转换区域外。明确FGmove才enter1/move1、dwelltooltip1；再focus145，144inactive/nonkey的新SPI move1→2仅条件性tracking证明。未泛化冷态后台hover。
- 144/145明确Close expiry0/进程0/detach；9durable terminal/released/no pending/uncertainty/replay。保留初编译101、源接线断言101、warning与unknown_frame/schema拒绝；focus确会失效同desktop aliases，fresh snapshot后新操作成功，不重放已投递输入。
- 同四角色扩展166，source-copy matching配置1/0/1/0与精确哈希恢复，非生产回滚。正式报告／原图outputs/validation/r63-explicit-skylight-pointer-2026-10-12/REPORT.md；全计划继续未完成，优先改善失效范围反馈并补通用tracking／复杂provider等。


## 2026-10-12 · R64：切窗后明确失效范围，避免旧frame误用

- Engine::focus_window新增grounding_invalidated：current_executor／same_native_desktop／target_count／snapshot_then_resolve；只有原始调用执行失效时返回，持久重复读取不假装新失效。核心返回／拒绝／uncertain／未知counter断言覆盖，baseline新检查101→modified0；完整11门0/workspace774/0/11、Receiver70/UI7。
- 同稳定签名部署Agent34348/cc9272d1，四权限／CA／profile／安装MCP不变。真实147前台后反馈3个本执行器目标失效；146旧frame只读unknown_frame/nativefalse。fresh snapshot+一次AXPress独立Safe0→1，146inactive/nonkey／fg34877。两个明确Close expiry0/进程0/detach；4durable全terminal/released/无pending/uncertainty/replay。
- 四角色源配置1/0/1/0和精确哈希恢复，非生产回滚。当前改动待与后续功能组合理提交；远程CI仍是R63 f2204d02/macOS+Windows success，不把旧CI当本轮证明。同步F03真实实验已实现状态，不再以陈旧not_implemented反复重做；全目标未完成。
- 报告／原始顺序截图：outputs/validation/r64-focus-grounding-feedback-2026-10-12/REPORT.md；下一步系统文件面板／provider层级，不依赖人工。


## 2026-10-12 · R65：真实系统文件面板／模态拒绝／取消后后台恢复

- 仅显式fixture system-panel-controls增加真正NSOpenPanel own-parent sheet与空目录。SystemPanels.file及真实completion response分离visibility/CG/sheetParent；队列上限/drop计数，可重入调用不借UI。record私有导致初编译101保留，窄completed方法修正；新增2测试，完整11门0/workspace774/0/11、Receiver72/UI7。生产Agent仍R64，未重复部署。
- 148 Open原始AX25204/uncertain不改，后续实际sheet44629/attached/display4/open1。父Safe modal负例nativefalse/Safe0；精确Cancel response0。148最终expiry1/exit0，晚到Safe/Close未发，两detach，不假装显式关闭。
- 新149 Open仍uncertain，首次有界只读未发现不当终止、不重启、不replay；继续同process/handle后sheet44684真实可见。Cancel returned；独立发现仅parent44674，fresh unblocked＋Safe0→1/inactive/nonkey/fg97732。明确Close expiry0/exit0，两detach；7durable terminal/released/无pending/uncertainty/replay。
- 此例真实NSOpenPanel渲染owner仍fixture PID，不冒充foreign-provider；没有放松physical point守卫或把window截图当遮挡证明。下一项已有LiveFamilyCapture与真正文件sheet的层叠合成实测，全A01–A07/F01–F16仍未完成。报告／原图：outputs/validation/r65-native-system-file-panel-2026-10-12/REPORT.md。


## 2026-10-12 · R66：真正系统文件sheet的Live层叠合成

- 当前加载RWI＋真实Host MCP Apps v2可见，own150根44695/系统sheet44713为已验证AXSheet/AXParent；actual Live内建屏320×239点/640×478 PNG，两层合成1760×1104，same-PID Colors/Fonts不自动纳入。
- 原Open25204/uncertain不重放；首Live180秒到期，Resume仍stopped，另新观察不是输入重放。Cancel之后首次recovering清图即Close，所以R66根恢复未验，不判失败或宣称通过。第二Live原生Close stopped/requested/worker_done/source survives，源单独Close expiry0/exit0，3 detach/4durable全终态。
- 同源实际11门0/workspace774/0/11/42、Receiver72/UI7；无部署/人工请求。顺序原图与报告：outputs/validation/r66-live-native-file-family-2026-10-12/REPORT.md。

## 2026-10-12 · R67：取消系统文件面板后根窗口Live恢复通过

- 新own151 PID62667/根44733/sheet44747/虚拟4，实际Host tab3可见，RWI发一次Open25204/uncertain；35秒只读超时保留，随后同原进程真实sheet/open1，不重启/重发。
- 实际Live两层complete，原生预览44755/320×239点；Cancel returned/真实response0/visiblefalse/解除own-parent。连续只读500ms采样231frames→recovering清图attempt1→232frames/root1/running；后276frames仍root1，原生预览新44763/320×303点/640×606 PNG。约1.5秒为本次观测不是性能上限。
- 对新preview fresh selection再AXClose，stopped/requested/worker_done/清图隐藏，源仍可读；源单独Close expiry0/exit0，4detach/4durable终态释放、nopending/uncertainty/replay。没有用户配合或用户眼见宣称。
- 同四角色补两个报告170项，原97不变，源配置1/0/1/0哈希恢复/非生产回滚。源码逐字节未变，使用R66当前实际11门而非旧CI；生产Agent/MCP/证书不改。
- Live已部署320点上限/eye.slash/play.fill/xmark/28点AX可访问控件；复核Apple HIG与Codex PiP用户issue，未获取官方精确尺寸，不称私有UI1:1。正式原图/报告：outputs/validation/r67-live-native-file-return-2026-10-12/REPORT.md。全F01–F16未完成，优先冷态hover/foreign-provider/隐藏最小化/DnD/压力等未验范围，不重复本闭环充进度。


## 2026-10-12 · R68：系统菜单语义正例、视觉及恢复缺口保留

- own152/74718/root44766/sheet44776/虚拟4；Open25204/uncertain不重放，实际后open1。Grid菜单AXPress→菜单项，List→List/AXOutline回读；source已active，非后台no-raise。
- 原图不带菜单，after-menu/after-List原byte同。Icons请求returned但即时仍List，未等即Cancel，不称恢复或API必坏。Live Stop最后worker_done=false，detach前没确认worker，保留缺口。
- File Cancel response0/visiblefalse/解除parent，源独立Close expiry0/exit0，两detach/7durable清理无重放，反馈marker隐藏。报告outputs/validation/r68-native-system-menu-2026-10-12/REPORT.md。

## 2026-10-12 · R69：显式AX菜单动作声明与稳定部署

- native_semantic_actions增加AXShowMenu/AXCancel/AXPick，真实控件advertise且caller显式才可；原dispatcher执行体/默认click/exact object/window/provider/lease/noReplay不改。SDK Pick列Obsolete，不默认替代Press。
- 核心新增能力/element/去重错payload测试，Mac声明与strict-reference/click-only测试扩展。初regex错误1不算baseline，纠正后原pristine1→修改0→独立copy窄rollback三hash/1→reapply0。11门0/workspace776/0/11/42、Receiver72/UI7，3focused各1pass不重复计数。
- 原inode排他lease、旧instance durable终态下同证书原子部署Agent89552/cabc313d；signed SHA05e6e1ad668e7c78ea0682d5013fec144c61a8f95a941911060fae12b0ffda10。4权限true/CA/profile/config/MCP原hash不变，无人工配合/Codex重启。当前loaded MCP实读newinstance/3动作。
- 报告outputs/validation/r69-explicit-native-menu-actions-2026-10-12/REPORT.md；同四角色扩展173/原97不变，全目标未完。

## 2026-10-12 · R70：新动作语义效果、有界settle与停止顺序实测

- 新loadedMCP对own153/90874/root44814/sheet44824：ShowMenu→菜单控件，Pick List→List/AXOutline；Icons第一次仍List，read-only500ms后第二次Grid/AXList，未重放。AXCancel后同窗树无原菜单，但coverage partial/absence_proven=false。
- 五原PNG全同SHA66e6b962，不能称菜单/视图像素变化。Live只root+sheet2层，foreign-provider视觉缺口仍在，不以新Pick案例推断旧Press坏或性能优势。
- File Cancel response0/visiblefalse/解除parent；Live Stop先等worker_done=true/清图隐藏，源仍可读，再源独立Close expiry0/exit0、两detach/9durable终态/no replay，marker隐藏。真实Host tab5已可见，无假presence/IAB/人类宣称。
- 报告outputs/validation/r70-native-menu-actions-2026-10-12/REPORT.md。下一项继续系统菜单视觉/provider与F01–F16，不重复已完成三动作验收。


## 2026-10-12 · R71：真实渲染等待和另一PID系统菜单被捕获

- own154/30584/root44864/file44875/Virtual4。ShowMenu＋3秒/noAX/noLive的exact capture仍基线0f289cbe；List Pick＋2.5秒/noAX/noLive真实fb983d85列表像素，AX另读；Live真tab6/原生640×478显示List，Icons＋2.5秒/Live运行回到0f289cbe。不是旧缓存普遍故障或延迟上限。
- menu render为AppKit XPC openAndSavePanelService31294/CG44922，uid501/ppid1；host proxy node_window44876不是sheet44875或真实menu44922。仅explicit独立绑定/read-only capture得560×582/6e3f9427菜单，0输入/no frame/没有自动Live关联。PID/名字/几何不当ownership证明。
- 154到期480s/expiry1/exit0但真实draw RefCell panic两次，不称干净关闭。迟到snapshot无elements TypeError保留，Menu/FileCancel/SourceClose未发。实际source/menu catalog空、Live止采/clear/hidden/workerdone、4detach/6durable清理。报告outputs/validation/r71-native-menu-visual-isolation-2026-10-12/REPORT.md。

## 2026-10-12 · R72：fixture重入关闭与漏记callback错误修复通过

- 只receiver appkit.rs：RAII DetachedSlot/with_detached_ui令AppKit teardown不持UI_STATE借用；window_closed、failed lifetime stop、run退出涵盖，unwind仍恢复。callback失败count在UI之外黏性记录，不被无法borrow吞掉；file cancel后重采状态。三pure tests通过，不修改生产输入/授权/Live。
- 新155 file-open→120秒expire，156 file+实际AXMenu-open→120秒expire，均expiry1/exit0、无panic/output_error，file visible/key/attachedfalse、实际response0。stderr正常保留own fallback close日志，非MCP输入重放；3durable终态/无pending/uncertainty、3detach、feedback隐藏。120秒不是480秒稳定性上限。
- 当前11门0/workspace776/0/11/42，Receiver75/UI7。source配置1/0/1/0及原09c9a03f哈希恢复，原97不改/同四角色175，不称生产rollback。生产release Agent/MCP6bd444eb/871aef7a没变，无部署/人工重启。
- 报告outputs/validation/r72-fixture-reentrant-teardown-2026-10-12/REPORT.md。全F01–F16未完；下一步foreign renderer归属与Live合成及其他矩阵，不重复语义正例充进度。

## 2026-10-12 · R73：Live进一步缩小并完成自主真实卡验收

- panel_size cap320×360→280×300点，竖向限制允许160点宽保持比例；修正首次portrait测试exit101后9相关项通过。采集2048/源1320×1104不降，28点eye.slash/xmark及提示语保留。
- 稳定签名Agent93892/c6480c95已部署，旧Agent租约互斥/durable终态后原子换包；本会话loadedMCP自动重连，权限全true/MCP+pairing+cert不变，无人工/重启。
- 真实Host tab7可见，专用157在虚拟4，内建1浮层实际280×269点/560×538原PNG；卡隐藏清图、恢复77→90新帧、卡关闭worker_done/source存活；再源Close一次干净exit0/expiry0/空stderr/2detach/1durable终态no replay。不是睡着用户亲眼验收。
- 11门0/workspace776/Receiver75/UI7，源码同输入1/0/1/0原hash恢复；同四角色176。Windows .ui-os旧正式门禁仍exit1不改，不宣称跨平台或Codex像素UI一致。
- 报告outputs/validation/r73-compact-live-refinement-2026-10-12/REPORT.md。完整计划保留，下项F12 foreign-provider归属与Live合成，不重放已完成157。

## 2026-10-12 · R74：明确额外视觉窗口实现，真实新参数正例待fresh Host

- LiveOptions.additional_windows≤3，根+sheet+额外共≤4，native exact UID/session/process/window指纹；额外源无输入／无owner推断；同层去重，原生z顺序前后一致；消失省略不换ID，root rebind清源。新visual/additional.rs职责拆分，未抬architecture600上限。
- 首轮architecture视觉635>600 exit1已保留；修复后完整11门0/workspace779/Receiver75/UI7，focused core3/macLive43/MCP UI3。源码copy1/0/1/0恢复9hash+absence，同四角色178。
- 稳定Agent21019/236e3e9a部署权限全true；新MCP24f133e5原子安装，新进程真实tools/list有additional_windows，现有Host旧adapter负例unknown field/0mutation。禁止操作Codex宿主的原工具错误保留，无绕过／无人工要求。
- own158 Files uncertain/-25204后真实file45054出现，单次Cancel response0，源Close exit0/expiry0/stderr空；3durable终态／2detach。新formal未挂载／compat queued，均0frame并stop workerDone，不称新familyLive或additional-source正例通过。
- 报告outputs/validation/r74-explicit-live-sources-2026-10-12/REPORT.md。总计划未完；下一步实际新MCP负例契约及fresh Host的显式foreign正例、自动ownergraph，保留其他F01–F16。

## 2026-10-12 · R75/R76：实际新MCP负例与原生容量／回收验收

- R75 installed新MCP实际进程3负例duplicate/4sources/owned_popup均invalid_live_sources，exit0/空stderr；不是Host GUI。
- R76 own159/31064/45089 Virtual4：15attachment+desktop16，越界target_capacity；2×4并发capture全部返回/原SHA5ab54928/106227B，101..519ms caller await含队列，不称nativeCPU。lease禁止detach，明确释放后回收新ID，retired target resolve foreign_target；原图缓存仍在有界64MiB证据预算，不授予旧frame输入。
- 4未挂载idle Live worker，第5拒绝；stop均done/clear/hidden/0frame。释放slot后1000ms到期terminal，resume不复活。16detach最终target1；源Close单次exit0/expiry0/空stderr/1durable终态/no replay，safe/drag/hover0。不是活跃视频／15应用／physical用户连续性通过。
- R74完整gate源码/binary hash仍同，11门0/workspace779，不冒充本轮新跑；same四角色180 sourceconfig1/0/1/0。默认Codex proxy sock不存在exit1，无globalreload／配置变更／安全绕过／人工请求。
- 下一项R77 min按钮ROOT_WINDOW_STYLE及responder.window_miniaturized独立oracle fixture patch；继续最小化/隐藏状态，保留fresh Host多源正例及全F01–F16，不重放159。

## 2026-10-12 · R78：浮层状态缓存修正，原签名部署与自主实机通过
- R76 hide响应false但targets缓存true，完整原生目录0；保留旧断言exit1，没有重复输入或hide。修正Rust Runtime::describe/refresh_volatile_target_facts 的 pointer_feedback 新鲜度，同身份刷新，未知/跨身份null，不新增输入授权或锁竞争。
- 同输入离线真实函数BASELINE1/MODIFIED0/独立副本ROLLBACK1/REAPPLIED0，两个原hash恢复。第一轮rtk空格错误及测试命名空间编译exit101保留，修正后11门全0，workspace782/0/11/42、Receiver75、UI7。
- 原证书/DR与配对复用、排他租约+durable终态检查、Agent原子更新：PID78581/c51be93a；4权限仍有效，MCP不换，本会话自动重连。一次纯视觉show/hide在虚拟屏4：targets分别true/false，独立窗口45113出现；600ms后完整目录0。没有用户应用键鼠/真实光标/激活，也不宣称窗口已销毁。
- Live更小的R73实机结果与隐藏恢复关闭保留，私有Codex浮层尺寸未查到，不虚构1:1尺寸。完整F01–F16及标准PR拆分发布仍未完成；先继续R77 fixture最小化候选与hidden/minimized实测，不向睡觉的用户索取配合。

## 2026-10-12 · R77实机：后台最小化确实达成，观察路径限制已定位
- 补专用根窗ROOT_WINDOW_STYLE最小化位、公有isMiniaturized原生回读；sheet不动。同输入源码配置1/0/1/0，独立回滚两个原hash恢复。11门0，workspace782/0/11/42、Receiver75、UI7。
- 自身160/PID98397/CG45116/Virtual4仅启动一次；动作前在后台。一次Minimize window/AXPress返回-25204 uncertain且永不重放，但独立原生getterfalse→true，前台PID两样本仍97732。API确认≠效果；此案例正是已发生效果却收到不确定确认。
- 原绑定capture_visual window_missing但exact native record present/owner matches，onscreen目录0不证明销毁。当前onScreen选择/SCK路径限制确实存在，未伪称最小化捕获成功。
- 沿用159原600000ms模板自然到期，原进程exit0/stderr空/status closed/output_error null。durable terminal/released无pending/uncertainty；detach、反馈隐藏、目标回到1。生命周期602122ms不是单步性能数字。
- R79 pending Rust候选已准备：仅视觉读取指定ID/PID的offscreen native record并按需扩SCK枚举；输入/默认发现仍on-screen，身份/租约/no-replay不变。尚未应用或验收，先真实执行候选和离线门，再原签名部署＋新161实机；不索取人工、不重放160。

## 2026-10-12 · R79：精确离屏描述＋最小化后台原像素实机通过
- CG IncludingWindow在161最小化后仍无row；复用description-from-array解析，只为response-only视觉启用离屏SCK，正常input/observe仍on-screen。新selection/policy九测与完整11门0，workspace791/0/11/42。architecture600行限制不提高，抽取语法/编译失败保留后重跑。
- 原证书/DR/配对/四权限不变，Agent70150/ad38部署；MCP不换自动重连。163/70685/45159后台、最小化原生gettertrue、前台自身actor164/71454，实际MCP PNG1320×1104/108919/SHA b9cabf…可见自身文字/控件，非空白；没有input frame/authority。
- snapshot仍拒绝；旧proposal负例实为expiry，不夸成Min专属guard。161最小化时实际FG，标签不作证据；164明确RWI focus后163才真BG。晚期外部前台变化/最终恢复false保留，不倒改capture-time true。
- 四原进程exit0/stderr空，六durable操作终态释放无pending/uncertainty。中断造成内存MCP输出丢失，保留本任务有限检索/精确摘录/原PNG/原生oracle，不伪造全返回，不重启或重放。
- 同输入源码1/0/1/0、3原hash+2absences恢复，四角色继续扩展。Minimized Live单根层序、完整F01–F16/标准拆分PR发布仍未完成，下一步真实执行Live层序验证与补齐。

## 2026-10-12 · R80：单个最小化根 Live 4 帧，正式控制卡异常继续修复
- capture_layer_order 单离屏根不虚构层间顺序；多层严格、身份/出现状态前后校验不变。完整11门0/workspace794/0/11/42，Receiver75/UI7；最终元数据文字修正版部署 Agent26360/ee76ea21，原证书/配对/权限/MCP不变。
- own165/6999/45311 已真BG/min gettertrue的新Live3捕获4帧；源600390ms正常exit0/空stderr，stop worker_done/detach/隐藏反馈/原输入不重放。无新的MinLive原图或人类确认，最后文字未再native验。
- 真Host卡DOM拒绝/disabled、0帧保留；兼容页确实198帧，但到期累计237不全当Min帧。实际embeddedUI回归7pass1fail，结束组件的新cap未重启heartbeat；R81下一项修正，未归因唯一原因。
- 同输入源码配置1/0/1/0，原hash恢复，非生产回滚。四角色188/原97不变；完整F01–F16/合理提交标准PR发布仍未完，无人工请求。报告 outputs/validation/r80-single-offscreen-live-root-2026-10-12/REPORT.md。

## 2026-10-12 · R81：新cap恢复、关闭/teardown竞态修复与MCP部署
- embedded Live UI 对真正新cap重置状态/队列/sequence并替换唯一heartbeat；旧响应/错误/异步teardown按对象隔离，旧相同cap不复活，hidden不发布visible。首恢复红测7/1、追加关闭/teardown两红测均保留；最终12/0。
- 完整11门0/workspace794/0/11/42、Receiver75/UI12；同输入12case BASE9pass3fail(exit1)/MOD12pass(exit0)/独立ROLL9pass3fail(exit1)/REAPPLY12pass(exit0)，两原hash恢复，非生产rollback。
- 原子安装MCP83736a8b，新真实stdio resourceHTML与源码byte相同，实际Agent26360健康。Agent/Codex不重启、不kill其他adapter、profile/配对/证书不动、无键鼠或截图。当前长会话旧adapter/Host缓存的新UI尚未实机证明，不伪造刷新或眼见；全F01–F16继续。
- 同四角色189/原97不变。报告 outputs/validation/r81-live-ui-replacement-recovery-2026-10-12/REPORT.md；下一项新专用166/167显式多源native Live，不索取睡觉用户配合。

## 2026-10-12 · R82：两进程显式源实机发现/移动/退出通过，Live仍0帧
- 新own166/40576/45420＋167/40790/45425 Virtual4；独立绑定成功，166单次place1824,24/rendered confirmed，167不搬。两张1320×1104原PNG可读，是源图而不是多源Live。
- show_live additional exact167被加载接受；真Host browser3/tab2 visible却DOM拒绝/disabled，0frame；compat open queued/实际IAB精确URL不存在，0frame/suspended。均明确stop（formal返回本轮工具输出没有另存完整RPC），不假presence/不重放；多源acceptance=false。
- 各源Close一次，原进程exit0/stderr空/expiry0/output_errornull；3durable terminal/released/no pending/uncertainty，2detach/markerhide/target1。源码byte同R81，引用11门0/794/UI12，不冒称本轮新门或新部署。
- 下一项R83精确拒绝reason诊断，随后查多实例/缓存/上下文链路，不以source截图或兼容0帧定义成功。完整F01–F16与最终PR/合理commit/push目标仍未完；报告 outputs/validation/r82-explicit-native-multisource-live-2026-10-12/REPORT.md。

## 2026-10-12 · R83：精确reason与打包修订已部署，Host旧资源仍未刷新
- UI只显示三种已知拒绝reason，不反射任意message；14case红测→全过。package()新增外部binary分块SHA/env配置identity，6case验证同路径不同内容修订变化、command/args/私有profile不复制、不启动后端。
- 最终12门0/workspace794/0/11/42、Receiver75/UI14/packager6。UI、pkg、descriptor独立copy均同输入1/0/1/0和原hash恢复，非生产rollback；两新managed既有pkg源码首次baseline冻结，原97不变/四角色193。
- MCPa0a0f645已原子安装，新真实stdio资源与源码相同；Agent26360/证书/配对/权限/profile不换，无GUI输入或重启。RWI登记env binaryhash更新后真实Host仍旧9153B/7aee9229，无R81/R83代码；不宣称刷新成功。
- 默认appserverproxy实际exit1/socket不存在，schema只有null参数globalreload；没发送reload、没kill三个RWI进程。三个PID/资源旧代码是实况，不直接推断UI究竟路由到谁；R84下一项新adapter_instance诊断，baselineNode15里14过1失败，尚未应用。
- 完整F01–F16/正式Live多源实机/合理commit标准PR推送仍未完，不以新stdio或packager替代正式目标。报告 outputs/validation/r83-live-rejection-and-package-revision-2026-10-12/REPORT.md。

## 2026-10-12 · R84：Gateway实例诊断、v3资源、同项目新会话接力
- Gateway.instance clone保持、每真实实例新UUID；start_meta与rejected_app_event带adapter_instance，UI可明示mismatch，但不跨实例授权/转发、不冒充认证。资源v3，v1/v2读兼容。UI15/新增Rust1。
- 首v3 workspace101因stdio固定v2；installerguard1保护未部署；修正契约后12门全0/workspace795/0/11/42、Receiver75/UI15/pkg6。同输入源码/descriptor各1/0/1/0原hash恢复，非生产rollback。
- 新MCP9fe5ae6d真实v3资源byte同源码；RWI env修订同步，Agent26360/profile/配对/证书/权限不动，旧Host真实只列v2，未伪称Live通过或强杀刷新。
- 按用户此前条件性新会话授权，在同RWI项目local创建01a1305c-f868-79f3-a9b9-e0f2e26597a0并受支持导航，wait确认真实inProgress/mac-host；先只读，父四角色ready才释放共享修改。不建源码复制、不要求人工，新任务承接完整未完成目标，父任务只读跟进审核。报告 outputs/validation/r84-live-owner-instance-and-v3-2026-10-12/REPORT.md。

## 2026-10-12 · R84 新会话：正式 Host 双 PID Live 与完整清理
- 真实loaded resources/list/read=v3/10460bytes/420f80f4…与源码byte相同，installed9fe5ae6d…，Agent26360/配对/证书/四权限不改；父角色ready才继续，不重做R84 patch或12门。
- 全新168/169只在授权Virtual4；真实Host DOM可见/“预览连接已确认”，native第59帧为两独立PID显式来源，原生浮层在内建屏1。session3最终147帧/真实240s expiry；新session4恢复后双源31帧→附加169关闭精确omission、根168继续110帧→根关闭paused/imagefalse→真实卡Close/stopped/worker_done，最终111帧。
- 两source具名AXPress各一次、exit0/stderr空/nonexpiry，三durables terminal/released、不重放，两detach/剩一desktop target/反馈隐藏。保留初始异步race、过期卡selector失败、精确浮层截图及最终卡观察timeout；不声称浮层截图已保存、用户肉眼见证或密码学task-ID。
- 同源码hash复用R84已执行795/0/11/42、UI15/pkg6/Receiver75及12门；原四角色/baseline继续扩展报告并实测独立copy rollback。正式双源/生命周期已接受，full F01–F16仍false，不把这一项替代full计划。报告 outputs/validation/r84-fresh-host-native-multisource-2026-10-12/REPORT.md，公开文字 docs/validation/2026-10-12-r84-fresh-host-live.md；raw screenshots不入Git。

## 2026-10-12 · R84 发布与分层实测（完整目标仍未封版）
- 七组独立commit实际push至DestroyedTeam/RealWorldInteraction；PR1已非Draft/OPEN，仓库PUBLIC。首次push128/SSL_ERROR_SYSCALL保留，仅HTTP/1.1 correction成功0；无force-push/release。
- 源码head e83d38b的真实CI38261800260：Mac与Windows两job的fmt/tests/all-feature Clippy/architecture/负例全部success，watch0、readback0；非Windows native GUI。此后只补文档，不冒用源码CI作新doc head的CI。
- 三独立已安装MCP process均0/stderr空：各100resources、30schema、5mac-host Describe，只读/no capture/input/Host presence。read中位0.183–0.207ms、schema1.101–1.163ms、Describe18.308–32.420ms仅该样本/本地operator roundtrip；不是native CPU或通用速度优势。明细 docs/validation/2026-10-12-r84-mcp-measurement.md。
- 新正式Host及双源接受结果保留，同四角色198路径延续独立copy rollback；F13/F14等整个原矩阵仍未完成，下一native candidate须两个own端的真session/payload消费证据，不把canvas/ACK当DnD。其他app、VM、权限、安装身份不改。

## 2026-10-12 · R85：原生后台拖放接收器（同应用内）

- Rust fixture 的 typed pasteboard/native source/destination 已实现；实际后台174/175各消费1次，非canvas计数，external=false，跨应用仍未验。
- CU对照留下未结束会话9/12；修复自有fixture关闭后的native-loop挂起，最终两实例明确退出0。拒绝、AX -25204和原173退出143全部保留；没有重放不确定输入。
- 配置检查不创建GUI；最终workspace795/fixture83/Clippy全target全feature/架构规则通过。
- [验收与原图](../validation/2026-10-12-r85-native-dnd-fixture.md)。Agent、安装MCP、四项权限、证书未改变。
- 下一项：生产原生跨应用多endpoint输入路线；之后仍继续F14和完整F01–F16。不以fixture成功、PR或绿CI结束目标。

## 2026-10-13 · R86：跨应用原生后台拖放接口与实机阳性

新增 `Intent::DragBetween`、`paired_pointer_drag` 和 typed `computer.drag_between`。source / destination 使用各自 target、view_id、pixel point；网关独立解析两个视图，再持有同一原生桌面的短租约。核心复核两端身份、原生窗口、引用、映射与落点；macOS 按起始 PID/window 发送一次按下、设备节拍移动和配对松开，由 AppKit 原生拖放管理器交付目标。普通 `computer.drag` 仍要求全程留在自己的窗口内。Windows 明确不实现该路线，不降级为全局输入。

不提供激活、全局光标、剪贴板写入或输入重放 fallback。执行中仍检查两端窗口/进程/上下文、显示布局、模态及 TCC；本次输入的 primer 不再被 combined-session 活动计时器误判为另一名用户。微小浮点舍入允许阈值为 1e-7 desktop point，不允许像素级替代落点。

## 实际验收，按时间顺序

| 步骤 | 实际结果／问题 |
|---|---|
| 两扇专用 AppKit 窗口启动 | source PID82004/window46090；destination PID82005/window46089；同一 virtual4。启动最早 source 曾前台；**操作前独立记录两端 inactive/frontmost=false**，不将最早启动状态冒充后台。 |
| 新 Host 加载工具 | 原任务旧 MCP 未加载新 typed 工具；按已授权接续方式创建同项目新会话，实际 loaded `computer.drag_between`。没有请求人工重启、切窗或展开。 |
| 新鲜发现／绑定／截图 | 初次 attach `window_not_discovered`、native_dispatch_entered=false 保留；重新紧邻 exact-PID discovery 后绑定，无输入重放。01 source-before、02 destination-before 为原图。 |
| 单次1200ms拖放 | 唯一 `r86-native-source-to-destination-1`；source began/ended=1、moved=19、operation=copy；destination prepared/performed/concluded=1、consumed=1。 |
| 目标回读与原图 | `last_source_external=true`，payload.run_id=`r86-native-source`，native source_pid=82004，目标window=46089。03 source-after、04 destination-after。不是 canvas 计数，也不是同应用假装跨应用。 |
| 后台／资源回读 | 前后两端均 inactive/frontmost=false；500ms环境采样未记录动作中的前台变化，但不是连续性／物理人类来源证明。原 durable operation terminal/released、no pending/no release uncertainty；receipt 仍 `goal_verified=false`。 |
| 关闭／detach | 各自一次具名 End own fixture，实际两进程exit0；两个独立target已detach，不关其他程序。 |

原始截图仅保留本地 `outputs/validation/r86-cross-app-dnd-2026-10-13/`，不随源码提交。PNG含可读原生回调及payload；可用于重核验，不能由截图 alone 证明授权。

## 工程与回滚

807 workspace tests /0 failed /11 ignored /42 suites；83 receiver tests；12 paired API/core 专门测试。fmt、locked/offline workspace、all-target/all-feature Clippy -D warnings、architecture检查及10项规则测试均0。Architecture ratchet仍明确architecture_complete=false。首次 workspace101来自新工具未加入catalog期望；修正工具清单及无效参数负例后全套通过，未删负例。

Agent与MCP已构建部署，继续同一本地签名证书／designated requirement，四项权限有效；profile、CA、证书及密钥未替换。native Agent PID80314，instance4715f706-beeb-4199-b150-2226cef5b09e。原子部署前取得原共享租约文件的排他锁并核对当前实例 durable records，无输入pending，不恢复／清除fence。

相同 initialize + tools/list 输入：BASELINE 缺少 paired schema（probe1/server0）；MODIFIED 有 paired schema（probe0/server0）；独立副本运行可执行 ROLLBACK.sh 后再次缺少（probe1/server0），20源码字段hash/缺席及原binary hash全部恢复；REAPPLIED probe0。此处是真实 MCP schema和源／binary副本回滚，不是原生拖放的生产回滚。保留初始RTK单参数含空格路径执行错误；用cwd+相对二进制和原profile参数修正，不能把RTK失败算作MCP进程失败。

## 仍未完成，不扩大结论

本次只证明两专用不同PID AppKit目标的**一次**原生后台drop。原生DnD执行中 cancel、任一端销毁/改布局/TCC变更、目标切前台、file promises/其他 MIME、浏览器/WebView/第三方应用、性能并发边界仍需实机验收。一般Drag已录得的释放／切窗证据不自动等同原生DnD。F01–F16完整目标继续，不以一项阳性停止。

## 2026-10-13 · R87：真实Native取消与目标进程退出

- 两项均用部署的 `computer.drag_between`，各一条新的5000ms请求。服务-issued exact operation_ref用于取消，原始输入从未重放。RWI产品源码／Agent／MCP／证书／权限不变。
- source PID23247/window46257，destination PID23248/window46258，virtual4。两个真实不同进程；操作前后台条件由原生state与截图确认。

| 顺序 | 行为／实际结果 |
|---|---|
| 1：旧R87观察器 | 两次正常drop，但短观察窗口未覆盖输入活动期；cancel、SIGTERM均未发出。明确**未接受**，保留原记录，不重新解释为成功。 |
| 2：独立父控制器武装 | 不从MCP工具提交时间猜测开始；独立上下文等待实际source_began/active_sequence，输入仍只由新Host加载的RWI工具产生。没有新的隐藏input bridge。 |
| 3：执行中取消 | native active16、began1/ended0时查询原request获得服务ref；观察1791824925318，cancel提交1791824925433、返回1791824925449。ack仍executing/drag_wait，尚非停止。 |
| 4：取消终态 | `operation_cancelled`，原trajectory219ms、moves3、release_inserted=true；独立native ended1/cancelled1、operation0、destination consumed0。原receipt uncertain、fenced=true保持历史原样。 |
| 5：只读资源恢复 | writer idle、HID和combined样本pressed keys/buttons均0，recover_input没有native input；解除隔离但old_operations_replayable=false。非手工删除fence／重置权限。 |
| 6：执行中目标退出 | 新请求native active17、began2/ended1。PID、CG窗口、进程出生/完整命令、UID、bundle、run_id、binary hash均核对后，仅SIGTERM分配的destination，命令exit0。 |
| 7：退出后中止 | `process_identity_unknown`，trajectory152ms、moves1、release_inserted=true；原生累计began/end/cancel=2/2/2，operation0，目标consume仍0，未向其他目标发送fallback。 |
| 8：清理 | source具名AXPress一次，实际exit0；destination受控SIGTERM实际exit143，不冒称正常退出。两绑定detach；再次只读恢复后当前fence=false，历史原request仍uncertain／no replay。 |

原图按原时间线保存在本地 `outputs/validation/r87-native-interruption-2026-10-13/`；不随源码提交。旧R87原图/失败记录留在事务目录。

## 调度与耗时边界

旧R87取消实验外层tool到return12466ms，而实际MCP convenience elapsed5353ms（act5331ms，2次resolve合计15ms）；观察器只运行7秒。这说明该测试的观察窗口没有覆盖真实输入，**不能据此证明RWI取消实现失效，也不能把差额直接归为原生CPU耗时或某语言慢**。独立控制器复验获得实际活动期及原生终态，避免同一编排中的观察／action排队猜测。

MCP规范要求引用进行中的请求，说明取消可以迟到、接收者可忽略已完成请求；rmcp RequestContext cancellation token是通知机制，仍需资源/应用回读，不是业务成功保证。[MCP 2025-11-25 cancellation](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation)。同时复核项目R17控制优先级产物和Rust trajectory配对释放测试。

## 同一四角色与剩余范围

保留R86 `Intent::DragBetween` / `paired_pointer_drag` / `computer.drag_between`。同初始化+tools/list输入的实际MCP副本行为仍为BASELINE缺失(1/server0)、MODIFIED存在(0/server0)、ROLLBACK恢复缺失(1/server0)，原source20字段及binary hash恢复，REAPPLIED0。该副本回滚不是生产原生drag回滚。

R86 exact head ab38366f11fe445b4b07b9b6c2141f168523436c，Actions38278523521的Mac和Windows两job实际success。当前Rust源保持该已验版本；完整F01–F16仍未完：原生DnD中BG→FG、窗口几何变化/更广payload与客户端、冷后台hover、窗口族和browser等继续，不能以两个中断阳性替代全功能验收。

## 2026-10-13 · R88：原生拖放切窗靶场配置修复，GUI仍待验

- 仅修正专用接收器的配置组合：允许明确分配的 regular native-DnD 窗口沿用一次性的 first-down foreground actor；其他未分配／无关 panel、geometry 或 input actor 组合仍拒绝。该自助演员不是新生产投递桥，也不冒充真人输入。
- 同一分配参数的 `--check-only`：修正前exit1（`native DnD fixture cannot combine with a panel, geometry or input actor`），修正后exit0，literal `configuration_valid=true、gui_created=false、input_sent=false、native_binding_verified=false、native_dnd_controls=true`。接收器 **85 passed / 0 failed**；配置合法和单测不证明原生切窗或drop。
- 新GUI会话 **01a1312f-7b5d-7152-b09a-f2cf0981c5e9** 正在接续；**R88原生paired DnD执行中BG→FG仍pending，未声称成功**。需要由真实native session开始后触发演员，再独立核对foreground、原生end/consume或取消、原请求终态与no-replay。
- 用户不再提供人工配合，不再请求切窗／展开／重启；仅用明确分配的自有窗口与独立演员自主验收，敏感授权边界不变。

### 当前聚合更正，历史结果不改写

R86的“取消尚未验”保留为当时快照；当前取消及目标退出由R87覆盖。R47已实际验证普通canvas拖拽中OS Command+Tab（18后台／62前台、1/78/1、无orphan），不要求物理真人认证，但也不替代R88新原生DnD场景。R49已验任务切离冻结／清图、同binding返回恢复、关闭源仍存活；R84已验正式v3双PID与源失效生命周期，不再列作全新未验。

R79已证明指定后台最小化窗口的fresh原像素，R80已有4帧最小化根native Live；正式Host／动态hidden和输入支持仍分开pending，不再写“两个状态完全没有验收”。F15已有R87真实取消／配对释放及R49/R84 Live生命周期，后续专测丢失释放、hook/wake和竞争输入。F16旧formatter／版本记录按历史保留，现有stdio/schema/Describe计时不能冒充native capture/input或Host排队耗时。

R73小浮层上限 **280×300点**及 `eye.slash / play.fill / xmark` 隐藏／恢复／关闭控件已接受，无需重复大小／按钮门槛，也不要求私有Computer Use界面的精确像素复制。完整F01–F16范围保持未封版；随后仍推进冷后台hover／键盘接收、foreign-provider层叠、hidden/offscreen状态、浏览器多窗口／隐私生命周期、取消恢复与分层性能。

配置／测试原始证据：`work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/native-dnd-bg-fg-r88/ALLOCATED_NATIVE_ACTOR_CONFIGURATION_R88.command_execution.json`、`MODIFIED_CONFIGURATION_R88.command_execution.json`、`fixture_tests.command_execution.json`。

### R88 实机结果已回读

原生began/moved/end/cancel=1/31/1/1，前台与active/key转换成立，但目的consume=0；不能判定BG→FG后原生drop通过。原请求终态已释放／no replay，两专用应用退出0/0。下一项为有界native callback时间线后新实验，不是人工切窗。报告：/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r88-native-dnd-bg-fg.md

## 2026-10-13 · R89：同一原生会话后台切前台并由另一进程消费

fixture-only有界逐callback时间线已实现，89 receiver tests、807 workspace tests通过。实机native sequence19，30后台/49前台moved，began/end1/1、cancel0、目的external consume1；原receipt goal_verified=false保留，独立接收证明业务效果。两own fixtures退出0/0，原请求释放/no replay，Agent/MCP未部署。R88 cancel仍保留，不宣称其根因已修。下一项修复已证实单Catalog跨PID发现互相覆盖，采用独立TTL有界registry且不松原生身份校验。报告：/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r89-native-callback-timeline.md

## 2026-10-13 · R90：交错查询保留独立快照并部署实机验证

Catalog有界8份/2048总rows/独立10秒TTL，显示metadata进入epoch；NativeMacDesktop实际身份复验未改。旧Agent实际A/B查询丢A，新Agent两侧attach及原cursor保持通过，旧A TTL不被B刷新、错epoch拒绝。Agent-only稳定签名部署32995，四权限/config/profile/MCP不变，无人工重启；own fixtures退出0/0。818 workspace、16 Catalog、1实际MCP synthetic contract、89 fixture、fmt/clippy/架构gate通过；初次tests608超上限已拆分修复，保留失败。报告：/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r90-interleaved-discovery.md

## R99 实机补充 · 2026-10-13（最新原生接收结论）

独立 Chrome 155.0.8059.40／私有 profile／虚拟屏：新 AppKit 构造路径的首次前台点击 **0→1**，DOM 收到按下、松开、点击各1次（isTrusted=true，修饰键均 false）。没有旧路径、移动或悬停预热。暖后台相同位置只发送1次，新路径返回但计数 **1→1**，新增 DOM 三事件均0；因此**尚未修复 Chrome 后台点击**，不可把回执当成功，也不可从此断言所有应用都无法后台输入。

另一独立 Receiver 的键盘所有权验证：r99WXYZ →（后台点击前 Backspace）r99WXY →（后台点击后 Backspace）r99WX；期间前台 PID84897、window_key、app_active 的采样读回保持。50ms 状态采样不是持续物理真人证明。R97 focus_window 两种成功分支的 foreground 字段均已在新版实际回读。10项原始 mutation 全部 terminal/released=true、pending/uncertain/replay=false。

清理：本轮 Chrome83933 与 Receiver84897 真实退出0；Oracle83929 精确 TERM 后 -15；监督进程退出0。原始三PID现均不存在；用户907/896/71613仍存在，未作为输入目标。首次错误桌面选择在启动前被校验阻止（exit1），改为 targets 顶层唯一 original desktop 后真实启动；首试RTK带空格可执行路径exit1，改为 sh exec "$@" 后 Receiver真实启动/退出；完成后的多余poll unknown handle已保留，不重启、不重放。

源码372、Agent签名和配对未变。本轮不重跑已完成的9项Cargo/架构门禁、不再部署。旧源解析四相输出仍是 BASELINE1／MODIFIED0／ROLLBACK1／重应用0（compile均0），仅证明新mode识别；与本轮真实接收成功/失败分开。F01–F16及完整前后台验收未完成，不能现在宣称全部完成或仅凭本轮触发最终推送。

### 实际采样时间顺序（未经图像编辑）

- 2026-10-13T00:15:07.585Z · 冷前台点击前：计数0 · 原始调用序号 2

![冷前台点击前：计数0](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r99-appkit-click-native-2026-10-13/screens/01-cold-foreground-before.png)

- 2026-10-13T00:16:23.696Z · Receiver后台输入前：r99WXY，保留键盘焦点 · 原始调用序号 38

![Receiver后台输入前：r99WXY，保留键盘焦点](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r99-appkit-click-native-2026-10-13/screens/02-receiver-custody-before.png)

- 2026-10-13T00:16:36.871Z · Chrome已完成冷前台点击、暖后台点击前：计数1 · 原始调用序号 40

![Chrome已完成冷前台点击、暖后台点击前：计数1](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r99-appkit-click-native-2026-10-13/screens/03-post-cold-background-before.png)

- 2026-10-13T00:16:48.303Z · 暖后台点击后的Receiver：r99WX · 原始调用序号 50

![暖后台点击后的Receiver：r99WX](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r99-appkit-click-native-2026-10-13/screens/04-receiver-custody-after.png)

- 2026-10-13T00:16:48.508Z · 清理前Chrome后台读回：仍为1 · 原始调用序号 51

![清理前Chrome后台读回：仍为1](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r99-appkit-click-native-2026-10-13/screens/05-background-counter-after.png)

### 可复核原始证据

- [ACTUAL_NATIVE_TOOL_LEDGER_R99.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/appkit-plain-click-native-r99/ACTUAL_NATIVE_TOOL_LEDGER_R99.json)
- [SELECTED_CAPABILITY_BEFORE_COLD_R99.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/appkit-plain-click-native-r99/SELECTED_CAPABILITY_BEFORE_COLD_R99.json)
- [INDEPENDENT_NATIVE_EFFECT_RESULT_R99.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/appkit-plain-click-native-r99/INDEPENDENT_NATIVE_EFFECT_RESULT_R99.json)
- [ACTUAL_MUTATION_TERMINAL_SUMMARY_R99.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/appkit-plain-click-native-r99/ACTUAL_MUTATION_TERMINAL_SUMMARY_R99.json)
- [FINAL_OWNED_PID_CHECK_R99.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/appkit-plain-click-native-r99/FINAL_OWNED_PID_CHECK_R99.json)
- [SOURCE372_POST_NATIVE_STABLE_R99.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/appkit-plain-click-native-r99/SOURCE372_POST_NATIVE_STABLE_R99.json)

Live 仍保持已有280×300pt上限；新查证的 Apple Buttons 一般44pt命中区与现有28pt视觉大小是两种概念，44pt互不重叠的布局方案尚未实现/实机验收，不冒充Codex私有尺寸或已修复。参考 https://developer.apple.com/design/human-interface-guidelines/buttons 。

## R100 冷后台接收链补充 · 2026-10-13

专用校准 Receiver595（不是Chrome）在未激活、非key、冷启动无任何输入预热情况下，首次新factory单击使Safe count **0→1**。独立 Application/Window 各收到按下和松开各1次，类型序列1/1/2/2，Button目标动作1次；invalid/borrow_skips/dropped均0。应用与窗口前后仍未激活，原生前台完整tuple保持71613/cgwindow:46769，未操作该用户应用。明确fixture overrides acceptsFirstMouse=YES；阳性只证明此校准客户端可收后台点击，**不证明Chrome后台兼容已修复**、不定位Chrome的具体拒收层。

仅原pair+close共2mutation，原请求均终态释放且禁止重放。按AXPress关闭本轮测试窗口后，Receiver595和supervisor60073实际退出0，595已不存在。修正了生命周期consumer把desktop row误当有device_id字段的启动前KeyError（真实exit1）；保留完整错误/旧worker/metadata，不减弱设备/context守卫。一次父级只读绑定cell无法存undefined返回，原工具返回未保留；后续fresh targets表无attached target，重新fresh discover并建立唯一绑定。该cell没有调用act；不据此伪造任何回执或输入结果。

2026-10-13T00:31:05.190Z · 冷后台输入前：Safe count0、未激活

![冷后台输入前：Safe count0、未激活](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r100-owned-cocoa-receiving-2026-10-13/screens/01-inactive-before.png)

2026-10-13T00:31:36.234Z · 冷后台输入后：Safe count1、仍未激活

![冷后台输入后：Safe count1、仍未激活](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r100-owned-cocoa-receiving-2026-10-13/screens/02-inactive-after.png)

实际16工具调用、原生接收JSON、生命周期真实退出和源图片字节可复核：[/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-receiving-chain-r100/RESULT_NATIVE_R100.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-receiving-chain-r100/RESULT_NATIVE_R100.json)；[/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-receiving-chain-r100/ACTUAL_NATIVE_TOOL_LEDGER_R100.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-receiving-chain-r100/ACTUAL_NATIVE_TOOL_LEDGER_R100.json)。当前代码/签名Agent/MCP未再变；下一项是独立新冷Receiver默认路径对照，不把它作为当前失败的fallback或重放。F01–F16/Chrome后台问题仍未完整完成。

## R101 独立冷后台 DEFAULT 对照 · 2026-10-13

与R100同一编译二进制、同一虚拟屏及几何，但新进程/新窗口/新run、稍后采样：首次default点击（value字段完全省略）Safe count **0→1**，Application/Window各2回调，类型1/1/2/2，invalid/borrow_skips/drop均0。应用/窗口依旧inactive/key=false，完整前台71613 tuple前后不变。此为独立冷DEFAULT，不是R100同窗口primer、不是失败后fallback、更没有重放R100输入。

R100新factory与R101默认路径在 acceptsFirstMouse=YES 校准客户端均成功，**没有证明新构造方式更优或解决Chrome后台拒收**。下一步应对first-mouse接收策略进一步隔离；不能把Chrome的MouseMoved过滤分支拿来解释按下/松开丢失，也不能用零DOM直接定位WindowServer。两原请求均终态释放/无pendinguncertainty/禁重放，Receiver7669和supervisor48723真实退出0，7669已不存在；用户应用只读前台，不作为输入目标。source372/Agent/MCP未变。

2026-10-13T00:38:57.747Z · 默认冷后台输入前：Safe count0

![默认冷后台输入前：Safe count0](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r101-cold-default-2026-10-13/screens/01-before.png)

2026-10-13T00:38:58.883Z · 默认冷后台输入后：Safe count1，仍未激活

![默认冷后台输入后：Safe count1，仍未激活](/Volumes/ChatGPT/Real World Interaction/outputs/validation/r101-cold-default-2026-10-13/screens/02-after.png)

实际15工具调用及原生状态：[/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-default-cold-comparator-r101/RESULT_NATIVE_R101.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-default-cold-comparator-r101/RESULT_NATIVE_R101.json)；[/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-default-cold-comparator-r101/ACTUAL_NATIVE_TOOL_LEDGER_R101.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/owned-cocoa-default-cold-comparator-r101/ACTUAL_NATIVE_TOOL_LEDGER_R101.json)。实际唯一request suffix为cold-bg-pair-1（规划写cold-bg-default-pair-1），只改变label、不双发，原始identity/evidence完整保留。完整F01–F16、Chrome后台以及最终PR推送仍未完成。

# R102：显式首次后台点击接收策略（测试靶场，不是Chrome修复）

## 已执行结果

R100新factory与R101默认路径在明确acceptsFirstMouse=YES校准客户端均冷后台0→1，且应用/窗口inactive和前台tuple保持。为了避免固定YES策略形成乐观验收偏置，本轮只改专用Rust Receiver测试程序，不改生产Agent、MCP、输入策略或权限。

新增显式 --first-mouse=false，缺省及显式true仍为原YES行为。first_mouse selector从独立thread-local Cell读取固定策略并饱和记录调用数；不借UI_STATE RefCell、不发送事件、不激活应用。JSON分别记录configured_accept、selector_calls、last_returned_accept（未调用为null）、counter_saturated。

真实ROOT匹配CLI输入：旧代码compile0／未知flag拒绝1；新代码compile0／识别false且check-only gui_created/input_sent/native_binding均false／exit0。状态目录保持ABSENT。6项纯策略测试通过；fmt、workspace test、browser example test/build、Receiver example test、Clippy全features全targets -Dwarnings、架构检查/单测、git diff --check共9真实命令均0。源码账本373项已逐哈希冻结。

## 未完成、不应混淆的项目

本轮尚未运行firstMouseFALSE真实窗口；配置false不是selector被查询的证据。下一次实机必须看selector_calls增量/last_returned、Application/Window回调及按钮动作，并分别核对前台/窗口key状态。零回调不可直接判WindowServer拒收，NO校准结果也不可当Chrome源码或安装binary同一因果。完整F01–F16验收、Chrome后台、Live44pt命中区及最终PR推送仍未完成。生产签名Agent/配对证书、四项权限未变，无Codex重启要求。

## 四条精确源码路径

- /Volumes/ChatGPT/Real World Interaction/crates/rwi-macos/examples/receiver_fixture.rs
- /Volumes/ChatGPT/Real World Interaction/crates/rwi-macos/examples/receiver_fixture/model.rs
- /Volumes/ChatGPT/Real World Interaction/crates/rwi-macos/examples/receiver_fixture/appkit.rs
- /Volumes/ChatGPT/Real World Interaction/crates/rwi-macos/examples/receiver_fixture/first_mouse.rs

## 证据

- [candidate-transaction-r102/RESULT.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/fixture-first-mouse-policy-r102/candidate-transaction-r102/RESULT.json)
- [candidate-transaction-r102/BASELINE_CLI.command_execution.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/fixture-first-mouse-policy-r102/candidate-transaction-r102/BASELINE_CLI.command_execution.json)
- [candidate-transaction-r102/MODIFIED_CLI.command_execution.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/fixture-first-mouse-policy-r102/candidate-transaction-r102/MODIFIED_CLI.command_execution.json)
- [candidate-transaction-r102/MODIFIED_SOURCE_FROZEN_R102.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/fixture-first-mouse-policy-r102/candidate-transaction-r102/MODIFIED_SOURCE_FROZEN_R102.json)
- [proposal-first-mouse-policy-r102.patch](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/fixture-first-mouse-policy-r102/proposal-first-mouse-policy-r102.patch)
- [proof-preparation-r102/ROLLBACK_GENERATED_PARSE_R102.command_execution.json](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/fixture-first-mouse-policy-r102/proof-preparation-r102/ROLLBACK_GENERATED_PARSE_R102.command_execution.json)

同四角色254项补录及scoped/default回滚将由独立副本实际执行；原251（包含三个fixture源码全局ABSENT）不得重基。这里不把尚待完成的rollback或真实NO窗口验收写成已通过。


## 后续实际补齐（R103／R104，2026-10-13）
R102 同四角色254的实际默认配置及独立fixture CLI四相均1／0／1／0、各相编译0；全局原251及三个新ABSENT真实恢复后重应用。真实NO已验：selector0→1并返回false、Application2／Window2、Safe0→0。用同一个instrumented9122…二进制独立冷YES：selector0→1／true、Safe0→1，均未激活／改变原前台tuple。两个窗口已关闭、child／supervisor实际0，未重放输入。此处更新的是此前明确pending项，旧段落保留为当时状态，不以自有策略结果宣称Chrome修复。
详情：[/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r103-first-mouse-false-native.md](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-r103-first-mouse-false-native.md)


# Live44：紧凑外观与按钮区域补齐（源码已验证，部署待执行）
已实际应用自有NSButton 44pt框／28pt绘制数据方案，保留280×300预览上限。源码数据代理固定输入280／269：旧28框compile0／配置1，新44框+28绘制compile0／配置0；5项纯几何及ROOT九项门禁实际0，源码373→374冻结。不是原生AX／鼠标外围／绘制验收；旧Agent65656尚未替换，无人工请求，无新TCC授权。
[报告](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-live44-compact-native-controls.md)


# Live44稳定Agent实际部署完成


## 后续实际部署完成（同日）
前述部署待执行是候选生成时的状态。其后同四角色259的默认与source-data配置四相实际均1／0／1／0，scope四相编译均0；源和原基线哈希／ABSENT恢复及重应用已验证。
五条实际release build／复制／稳定签名／DR验证命令均0；原R98部署事务实际0、旧服务65656实际退出、原子替换、启动及post-smoke全部0。新Agent PID61970，instance e52390d8-8c73-472a-a79e-0b8f527aa9c7，签名程序SHA a54267d4b0602d45e9d9db206ddd071cc6a19c12a1075bd38361a07326184f5b。原cert24B346及DR保持；仅安装的Agent程序变化，受保护的其他11公共文件相同。
已加载MCP实际重连读到accessibility/listen_event/post_event/screen_capture四项true，requests_permission=false、input_domain_fenced=false、resource_domain保持。没有重启Codex／MCP、没有创建／导出证书密钥或更改配对、没有人工授权。
部署与传输验收不等于Native44外观／AX／鼠标外围命中验收；这些仍待专用源窗口。
[真实部署事件](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-44pt-hit-region-readonly-2026-10-13/ACTUAL_AGENT_DEPLOY_DISPATCH_LIVE44.command_execution.json)
[已加载工具新Agent实读](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/live-44pt-hit-region-readonly-2026-10-13/ACTUAL_LOADED_TARGETS_AFTER_DEPLOY_LIVE44.json)


## 当前：Live44有限原生验收与F16 typed opt-in实际格式（2026-10-13）

- Live44已部署Agent61970/e52390d8；实际原PNG约28pt绘制，8个hide外围/角点＋gap一点＋release-outside cancel一次＋close外围一点实机读回成立，12唯一mutation均终态释放/不重放，源关闭exit0。没有实际AX44矩形读回，不要求其他七close点/私有Codex像素或人工补测；不把有限矩阵夸为通用状态全部接受。
- F16只改3个MCP源：computer.targets新可选typed text_projection=exact_duplicates_v1，省略默认legacy text/structured不变；参数未知/null/bool/object提前拒绝。显式去除同设备确切重复status文本，versioned pointer解释，完整structured及原metadata cache/unknown/权限/身份保留。
- ROOT固定callercompile0、两独立releasebuild0；同synthetic mTLS oracle EXPECT1业务BASELINE101→MODIFIED0，已清理且未连接实际Agent/输入/截图；7tests及全9门禁实际0，source374冻结。确切相等样本text10588→6234 UTF-8 bytes、对应wire26319→19539；不等样本text10589保持完整。字节不是token，也不推断CPU/native时延或Host排队。
- 当前生产MCP仍fe135、当前Host新schema尚未加载，未部署新MCP；259全球基线/ABSENT不重基，两新报告进入同四角色261的源copy编译/runtime四相待真实执行。此前成功9gate不替代copyproof。
- 后续顺序：同四角色源copy/回滚闭合→MCP-only安全部署/实际新进程schema，接续F02/F03 Chrome非活跃接收单因素修正；F05冷hover、F07键盘、F08–10状态、F12foreign层叠、F13payload/DnD、F15取消恢复、F14内容route均保留。R99/R103/R104已完成校准不重放，整计划仍false。

报告：[/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-f16-typed-targets-text-projection.md](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-f16-typed-targets-text-projection.md)；Live原生有限审计见其补录报告。


## 后续实际闭合：F16四角色与MCP-only部署（2026-10-13）

前文“未部署／四相待执行”保留为当时状态；现同四角色261已实际完成：默认配置1／0／1／0，真实完整源码副本MCP各相编译0、同输入runtime101／0／101／0；原259基线及新增ABSENT恢复后重应用，未重放已完成ROOT门禁或原生输入。

- 生产MCP已从fe135…原子替换为c778a450…；旧安装、候选、安装后三个fresh独立stdio配对smoke全部exit0，均42项schema准确匹配对应冻结记录。候选与新安装的显式targets opt-in真实Describe成功；默认text／structured保留。新增schema仅targets可选text_projection及已部署Agent支持的独立AppKit click delivery变体。
- 只替换MCP程序，Agent仍61970／e52390d8／a54267d4…，profile439c46c9…及其他11项保护文件不变。四项权限true、requests_permission=false；smoke不输入、不截图、不请求OS权限。未重启Agent、Codex／Host或其他适配器。
- 当前Host仍保留旧映射进程／schema，未自动刷新；fresh独立MCP成功不等于新模型会话已验收，newModelReady=false。三次smoke实际callback均0；明确拒绝callback的处理器仅静态核对，本次没有拒绝运行验收。字节证据不转称token、native性能或模型信任提升。
- 两次可选checksum字段KeyError发生在项目runner启动前，保留原tool output／code1，不编造分离stdio；随后首次真实runner guard exit1混淆manifest文件SHA9df5…与规范映射SHA49c57…，发生在smoke／安装前。已分开严格绑定两种SHA、保留完整源与编译provenance检查，修正后的真实安装exit0；原错误及旧operator均保留。
- Chrome后台接收尚未修复。下一步仍为独立冷后台Chrome首pair→前台独立校准、F05冷entry／exit及其余键盘、状态、foreign层叠、payload／DnD、取消恢复、内容route；不重复已验收R99／R103／R104，也不要求休息中的用户配合。

[实际安装与独立审计](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/mcp-targets-output-audit-f16/typed-opt-in-proposal/mcp-deployment/READ_ONLY_ACTUAL_MCP_ONLY_DEPLOY_AUDIT_F16.json)；[安装后的12项保护哈希](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/mcp-targets-output-audit-f16/typed-opt-in-proposal/mcp-deployment/PROTECTED_POSTDEPLOY12_F16.json)。


## 当前：冷Chrome与F05 default冷hover有限实机结果（2026-10-13）

前文“冷后台首pair／F05 entry-exit未测”是当时待办。现在新隔离Chrome cold-BG-first已测：新factory pair的DOM down/up/click及counter均0；随后独立前台校准同pixel点1915.5,332，DOM down/up/click各1、counter0→1。不能把此后校准称cold前台、fallback或重播；Chrome后台兼容仍未通过，App/Window内部未仪表化，不假定其完全没收到事件。ownReceiver键盘custody保持；全部10原mutation终态释放，三own父进程已关闭。

F05新专用Receiver71885/cg47377在virtual4普通inactive/nonkey、default NSButton firstResponder条件下，三条default MovePointer（value缺省）走3086,562→3086,684→3086,744。App/Window各实际收3次type5，inside独立native hit_region=hover_zone/Windowbase50,372；状态采样dwell1501ms。View moves/enter/exit/tooltip均0，未触发冷view效果。physical framework pointer仍1927.5,881/ownHover外侧，未warp或校准responder/focus。四原操作全部终态释放/不重播，AX关闭+detach、child/outer均0、PID不存在。初次caller字段KeyError和Node64000拒绝导致stale preflight两exit1均完整保留，发生在GUI前，不是原生投递失败。

source374、Agent61970/e523/a542、MCPc778及12保护项保持；旧Host新typed schema仍未刷新，不影响本轮已加载generic工具的真实输入。新public NSEvent Move factory＋保持原default CGEventPostToPid只有提案／预检，未Root应用、部署或启动新Nativecase，不提前宣称修复。

全F01–F16仍未完成。下一步优先受审F05单因子构造／接收修正→Chrome非活跃client兼容→真实Native可读性/分层wall与剩余键盘、covered/whole-offscreen/OtherSpace/hidden/minimized输入、foreign层叠、payload/DnD、content-route、lost-release/disabled/wake。已验R65/R73/Live44有限矩阵、R46/51、R79/80、R86/87/89、R49/84不重复开门槛；physical_human_attestation=false只是自主actor证据限定，不要求休息中的用户配合。

[F05有限原生报告（待实际镜像）](/Volumes/ChatGPT/Real World Interaction/docs/validation/2026-10-13-f05-cold-default-hover-native.md)；[当前实际审计](/Volumes/ChatGPT/Real World Interaction/work/transactions/2026-10-06-mcp-output-compile-fix/implementation-2026-10-10/comprehensive-native-public-readiness/cold-default-hover-entry-exit-after-f16/READ_ONLY_ACTUAL_F05_COLD_HOVER_RECEIVING_AUDIT.json)。


## 当前：Source383 后台元素焦点策略基础已验证（2026-10-14）

- 新增 `semantic_focus::assess_focus_element` 与 `summarize_focus_readback`，仅 Core 纯类型/策略；不调用 AX setter，不增加 Intent/Backend/MCP 工具。现有 product Intent 对 `focus_element` 在所有四相均实际拒绝 unknown_variant，不能称后台焦点工具已完成。
- 同一66项输入矩阵的四相均编译/纯测试 exit0，目标判据 BASELINE/MODIFIED/ROLLBACK/REAPPLIED 为1/0/1/0：基础模块原先缺失，修改后真实策略矩阵通过，独立副本恢复 lib 原字节并移除新模块后再次缺失，重应用后通过。10项永久 Rust 单测实际通过；fmt/test/clippy各0，workspace合计932通过、0失败、11忽略。
- 已明确活动同应用 sibling/未知 application-focus custody 不可产生 setter plan；事件投递不等于焦点验证。元素 AXFocused、应用 AXFocusedUIElement、应用 AXFocusedWindow 三轴独立；系统前台变化单列。没有setter的no-op与已经尝试但缺失ACK分开，不重播、不暗加点击/切窗/键盘兜底。
- 当前生产 Agent 仍是已验 Source382，既有 A=false/B=true 只读实机结果和四项权限保留；本阶段未部署，无需重启/重新授权。Live原生240×236pt与隐藏清图/恢复/关闭停采集证据保留；源图像分辨率未缩减。
- 下一项为 Stage B 实际接线/独立 Native验收，包含共享应用焦点资源、setter专属 uncertainty/fence 与紧凑三轴输出。F05 View tracking/tooltip仍0；冷后台首击和其余F01–F16未完成项不被替换，不要求睡眠中的用户参与。

实际 Source4/门禁证据：`/Volumes/ChatGPT/Real World Interaction/work/semantic-focus-element-candidate/execution/RESULT.json`；独立回读：`/Volumes/ChatGPT/Real World Interaction/work/semantic-focus-element-candidate/execution/ACTUAL_ROOT_INDEPENDENT_SOURCE383_REOPEN.json`。


## 当前：Source387 完整 Focus 接线与 Live220 源码验收 · 2026-10-14

- Core真实 lease/deadline/持久 no-replay → macOS exact `element.AXFocused` 0/1 setter → Agent/fence →四字段 `computer.focus_element` MCP 已接通源码。实际同输入四相 compile/pure 0000、37-case predicate 1010；Mac guard counts 0/12/0/12、Agent synthetic pipeline 0/1/0/1、实际私有空配对 MCP catalog absent/present/absent/present。**这些不是 Native setter 效果。**
- Live默认宽度真实纯函数四相 **240→220→240→220pt**（compiler 0000/predicate 1010）；本样例高约218.62pt，capture2048、hit44、paint28、gap4及 eye.slash/play.fill/xmark 保持。关闭/隐藏旧Native证据保留，不冒称新版220已可见或已部署。
- 最终 Source387+Live220 三门实际 **0/0/0**，workspace **971 passed /0 failed /11 ignored**。最终manifest：`/Volumes/ChatGPT/Real World Interaction/work/focus-live-final-387/FINAL_CURRENT_SOURCE387_FOCUS_LIVE220.json`（SHA `23aa9d9a0c3b322ba2d550f93fb8b4e007018d169941ef529a88ebe2c2886657`）。旧四相whole manifests原样保留；Macro拆cap与let-chain只读等价/8truth rows说明分别归其真实版本，最后三门才绑定最终全图。
- 保留原失败：baseline external enum的 OUTPUT exit1（不是纯测试exit0失败）；Native巨json macro编译101后拆cap修正；clippy nested-if101后let-chain修正；ready=false dispatcher 0ac140/1、只读probe编译2cd593/1→552235/0及失配apply_patch工具拒绝均不改名为Native投递失败。
- 本机生产仍 **Source382 Agent**，当前Host旧schema未验 `focus_element`；只读Chrome admission启动后前台，App UIElement不可写而exactPlain属性可写且未focused，不能叫冷后台或setter成功。Source387/LIVE220 Native、签名、部署、真实效果仍未通过；features/F01-F16/Source383历史原字段保持，不要求睡觉中的用户人工配合。

**第一未完动作：** stable local certificate build/sign final387 → Agent/MCP deployment after quiescence → actual typed own-window Native focus three-axis/OSFG readback + Live220 visible acceptance; no replay of completed source/gates。

[完整Focus源结果](/Volumes/ChatGPT/Real World Interaction/work/semantic-focus-route-candidate/composite-execution/RESULT.json) · [Live220四相源结果](/Volumes/ChatGPT/Real World Interaction/work/live-220-candidate/execution-root-live220/RESULT.json) · [最终三门](/Volumes/ChatGPT/Real World Interaction/work/focus-live-final-387/RESULT.json) · [只读admission报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/plain-focus-readonly-admission-2026-10-14/REPORT.md)


## 当前：Source5 Enter/Exit 内存桥接已实证，真实冷 hover 仍待完成 · 2026-10-14

- 新增测试专用 `probe_tracking_constructor_roundtrip`；真实 kind8/9 的同事件 CG/AppKit 桥接保留 trackingNumber73、window0、point[10.25,20.75]及静态cookie相等性。不是序列化/跨进程或View/tooltip效果证明。
- 同过滤命令 BASELINE／MODIFIED／ROLLBACK／REAPPLIED 实际0／2／0／2，退出均0；393文件独立副本恢复原哈希后重应用。fmt/test/clippy实际000；1052 passed、11 ignored、44 suites。
- Source4真实加载只读 targets 已独立核验；45工具及135ms caller墙钟不等于adapter映像/GUI效果/CPU性能。Doc6四角色已闭合，不再启动旧CloseDoc6动作。
- 下一项公开事件序列化载体判别，按实际字段决定新Native刺激；旧三hoverroute不重放。Chrome inactive🙂 input0、F14内容route及有限F01–F16剩余计划保持未完。Live160×220及按钮实机验收保留；不要求休息中的用户参与，不重启/部署生产。

[本轮实际报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f05-enterexit-memory-bridge-2026-10-14/REPORT.md) · [原始交易](/Volumes/ChatGPT/Real World Interaction/work/f05-enterexit-memory-transaction-2026-10-14/RESULT.json)


## 当前：Source6 公开序列化载体已实证，下一项真实 tracking-phase 校准 · 2026-10-14

- 新增测试专用 `probe_tracking_serialization_roundtrip`；公开CGEventCreateData/CreateFromData在同进程重建两个不同CG对象，kind8/9与所测CG字段和AppKit trackingNumber73/window0/point/cookie等字段保留。CG点只与CG比较，eventNumber未读取，nil分支未实触发。
- 同过滤命令四相实际0／2／0／2，退出0000；独立393源copy完整恢复原哈希再重应用。fmt/test/clippy实际000；1054 passed、11 ignored、44 suites。
- 仍未证明crossprocess owner、View entry/exit或tooltip。下一项明确opt-in legacy注册tag+NULL userData新Native校准；官方compatibility说明tag内部可能是对象表示，因此用NSInteger全宽opaque/lossless decimal，禁止i32截断、猜值或解析foreign对象，不把校准范围升级为通用macOS hover。
- Source5/Doc7已闭合，Source6不是部署/GUI输入；生产Agent/MCP、证书/配对/TCC不变。Live160×220及隐藏/恢复/关闭原生验收保留，Chrome后台🙂 input0、F14和有限剩余完整计划/合理拆分PR推送继续。无需人工配合。

[实际报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f05-tracking-serialization-memory-2026-10-14/REPORT.md) · [四相原始交易](/Volumes/ChatGPT/Real World Interaction/work/f05-tracking-serialization-candidate-2026-10-14/transaction/RESULT_COMMITTED.json)


## 当前：Source7 全宽 tracking ABI 与独立回滚已执行，真实 owner 仍待 Source8 · 2026-10-15

- 精确分支 `MovePointerOptions::BackgroundAppKitTrackingExperimental` 接通strict canonical全宽signed decimal与公开kind8/9 factory；NULL userData／独立CGcopy。原raw foreign-tag lane永久unavailable，native在分配/投递前拒绝，不伪造owner见证。fixture legacy开关默认关闭，modern互斥／close移除一次。
- 同输入源测 BASELINE／MODIFIED／ROLLBACK／REAPPLIED **0／8／0／8**，compile0000；独立copy恢复393原hash＋新模块ABSENT再重应用394。最初copy缺5个compile include数据exit101保留，精确同字节补入后ROL/重应用0。不是产品失效，也未改Root源码修这个copy错误。
- fmt／workspace／clippy **000**，**1060 passed /11 ignored /44 suites**。合成tag9007199254740993保留，但合成点/window不是实际窗口映射；窗口创建/投递均0，View entry/exit/tooltip未证实。
- 下一项Source8可信cooperative owner实际登记／UI主线程public NSApp分发／新inactive Native验收；原foreign-tag永久关闭，不能把cooperative靶场升级普通third-party或modern兼容。Chrome inactive🙂、F14、有限状态/分层性能和合理拆commit/PR/push继续。生产Agent/MCP/配对/证书/TCC未变，无人工配合。既有Live160×220、隐藏/恢复/关闭证据保留。

[实际报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f05-registered-tracking-abi-2026-10-15/REPORT.md) · [四相交易](/Volumes/ChatGPT/Real World Interaction/work/f05-legacy-tracking-native-source7-candidate-2026-10-14/transaction/RESULT_COMMITTED.json)


## 当前：Source8 可信合作 owner 源码与独立回滚已完成，真实 GUI 仍待验收 · 2026-10-15

- 精确分支 `MovePointerOptions::BackgroundCooperativeTrackingExperimental` 已接通内核peer身份／私有witness／owner主线程public NSApp dispatch；原raw foreign-tag lane永久unavailable，默认delivery不变。本轮是源码/进程socket验收，不是实机hover成功。
- 同过滤输入实际四相 **0／13／0／13**、compile0000；最终394独立恢复＋三个模块ABSENT再重应用397，operation原文件PRESENT。fmt/test/clippy **000**；**1072 passed／11 ignored／44 suites**。
- 原MOD101（terminal close race）、workspace101（literal guard断行）、clippy101（clamp/参数组）及copy前KeyError1均按原scope保留。peer/check/deadline/noReplay/字段未削弱，无lint allow；旧7145copy完成记录独立保留。
- Source397最终hash `4ada822bcff27d7b18362593758c332f0185591e7ebcbec6a05c952fb8a02221`，生产Agent/MCP/Host/证书/配对/TCC未改、Native GUI=false、普通第三方/modern F05仍pending。Live160×220旧实机证据保留，Caption P2／Source9候选尚未应用；无需人工配合。
- 下一项：小Live标题Source9修正／验证→稳定证书build/sign及受保护部署→新allocated own inactive cooperative actual-loaded-RWI Enter/Exit GUI及独立App/Window/View/highlight/tooltip读回；然后继续普通F05、Chrome inactive🙂、F14、有限状态/分层性能、合理拆commit／PR／push，不重复已closed Native矩阵，不把合作靶场代替完整目标。

[实际报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/f05-cooperative-tracking-source8-2026-10-15/REPORT.md) · [最终四相](/Volumes/ChatGPT/Real World Interaction/work/f05-cooperative-tracking-native-source8-candidate-2026-10-15/INDEPENDENT_ROLLBACK_REAPPLY_FINAL_V2/transaction/PROOF_RESULT.json) · [最终三门](/Volumes/ChatGPT/Real World Interaction/work/f05-cooperative-tracking-native-source8-candidate-2026-10-15/FULL3_AFTER_CLIPPY_REFACTOR/RESULT.json)


## 当前：Source9 小Live标题／省略策略源码已验证 · 2026-10-15

- `PREVIEW_SHORT_HEADING`有意显示RWI；完整提供的任务描述保留WindowTitle／tooltip／heading AX；source单行尾省略，底层caption未截短，但producer既有48char限制仍保留。唯一panel.rs源码，双轴220／hit44／图像质量／HideClose默认语义不变。
- 同过滤四相 **0／2／0／2**，compile0000；独立全397原hash还原再重应用。fmt／workspace／clippy **000**，**1074 passed／11 ignored／44 suites**。不是新版字形／AX可见效果；Source8真实跨进程／View／tooltip仍pending，普通third-party／modern也未证实。
- 下一项稳定本地证书合并Source8＋9一次build/sign/deploy→新allocated own fixtures的真正loadedRWI Native／Caption有限验收，无人工或Host重启；Chrome inactive🙂／F14、有限状态／分层performance和合理拆commit／PR／push继续。

[实际报告](/Volumes/ChatGPT/Real World Interaction/outputs/validation/live-header-caption-source9-2026-10-15/REPORT.md) · [独立四相](/Volumes/ChatGPT/Real World Interaction/work/live-header-caption-small-candidate-2026-10-15/INDEPENDENT_ROLLBACK_REAPPLY/transaction/PROOF_RESULT.json)


## F405 · 2026-10-20 · 独立坐标反馈离线修复

- 原contract6/51项完成结果保留；本轮不以旧完成状态替代新反馈。
- 微信pixel_edge_clearance：完整96px普通锚点边距64→48，离线复现和负例回归通过；实际新请求未验收。
- 飞书搜索层：非精确AX命中不再冒称已遮挡，回报unknown/unknown；正向输入门槛不变。实际命中对象/父子/窗口关系及控件可操作性仍PENDING。
- Compose双击：新增可选Receipt.pointer_dispatch默认生产端逐事件记录，MCP简回执只保留路由/API/返回数/receiver_effect=unobserved，明细留在details_ref。业务未动作的归因仍UNVERIFIED，不转experimental、不重放旧输入。
- fmt/workspace test/all-target all-feature clippy/架构与负例均exit0。源码候选未部署，用户应用无键鼠/激活/新截图。
- 报告：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/f405-coordinate-feedback-2026-10-20/REPORT.zh-CN.md`；四角色框架：`/Volumes/ChatGPT/Real World Interaction/work/f405-delegated-coordinate-feedback-2026-10-20/LATEST_ROLE_FRAME.json`。


## F405 · 2026-10-20 · 运行时部署（Host刷新前快照）

- Agent与MCP已实际安装；Agent93133、SHA77547636…经实际加载及只读重连核对，四项权限true；签名DR与TLS身份沿用。
- 当前Host旧MCP98551仍加载旧inode；磁盘新MCP747b639d…已安装。按原授权执行精确Host刷新，是否完成只读后续回执，不把已安装当已加载。
- 部署快照与后续刷新回执：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/f405-coordinate-feedback-2026-10-20/DEPLOYMENT.json`、`/Volumes/ChatGPT/Real World Interaction/work/f405-delegated-coordinate-feedback-2026-10-20/deployment/host-refresh/HOST_RESTART_RESULT.json`、`/Volumes/ChatGPT/Real World Interaction/work/f405-delegated-coordinate-feedback-2026-10-20/deployment/host-refresh/HOST_RESTART_VERIFIED.json`。
- 原三项实机失败/unknown均保留；无用户应用输入或盲重放。精确修复包在`/Volumes/ChatGPT/Real World Interaction/outputs/runtime/f405-2026-10-20`。


## F405 · 2026-10-20 · 本会话新版运行时实载验证完成

- Codex已受控重启：95706→1269。本会话实际computer.targets已回读MCP3929/实例98649d027b76408680a2ecc82c69304b；lsof和父进程链确认它属于新Host，并加载新inode141103153/SHA747b639d…，不再仅是磁盘已安装或独立stdio测试。
- Agent93133/实例b388f19d-449e-4066-896d-a14b99005bf7，加载inode141103151/SHA77547636…；四项权限实际均true，context_valid=true、fenced=false。本会话模型实际暴露52个RWI工具。无需再重启或重新授权。
- 精确包及SHA：`/Volumes/ChatGPT/Real World Interaction/outputs/runtime/f405-2026-10-20/PACKAGE.json`；最新运行时证明：`/Volumes/ChatGPT/Real World Interaction/work/f405-delegated-coordinate-feedback-2026-10-20/deployment/host-refresh/ACTUAL_CURRENT_HOST_VERIFIED.json`。
- 新的微信、飞书、Compose业务输入均未执行；三条原失败/unknown保留。后续须新targets/discover/attach及新frame/lease/request，绝不复用原失败输入。源代码本轮未提交/推送。


## F406 · 2026-10-20 · 回执透传及有界命中诊断离线修复

- F405 原待提交源码与既有状态文档已分别保存为 25a46b1/a5cf04a，并推送到 fix/rwi-macos-followups；PR #2 保持 Draft/Open，不合并或删除分支。
- Observed::take_pointer_dispatch 新增内存透传；visibility_unknown 用观测三态解释未知而非笼统遮挡，保留正向准入、native-action 宣告及 disabled 条件。
- 命中诊断仍限八行（四普通、四已分类 plain），保留原 AX 错误/点路径与 system hit 独立谓词；没有增加原生查询或放宽 root/childless/scroll 判据。
- 十项新离线回归、全 workspace 1545 passed/0 failed/11 ignored、fmt/Clippy/架构及负例检查通过；实际四相和重建以新帧及 VERIFICATION.json 为准。
- 本轮未部署、未重启、未新建用户应用输入或截图；微信 local_canvas 与飞书 TextArea 原未投递结果仍待独立实机正证，新自有接收器成功不追认旧失败。
- mixed 来源及旧双击未动作根因仍未定；产品载荷去重、Handoff、DoubaoIme URL 均不替代/抵消已证实的 RWI 缺陷。没有打开私有恢复文件或改剪贴板。
- 报告：`/Volumes/ChatGPT/Real World Interaction/outputs/validation/f406-native-hit-diagnostics-2026-10-20/REPORT.zh-CN.md`；同四角色帧：`/Volumes/ChatGPT/Real World Interaction/work/f406-native-hit-diagnostics-2026-10-20/LATEST_ROLE_FRAME.json`。


## 2026-10-21 · F408 本机 Agent-only 已部署：资源拒绝可观测性，不改输入判据

- 已独立核验 NemessixPaste「Mac端」原始人类授权 userMessage 01a15e23-66d5-7081-ac27-7c0a943b885b；仅精确 Agent 更新与无输入诊断，不含 Host/MCP、权限或输入策略变更。
- F408 已验两文件源码集成到 canonical Root，按同一522项候选指纹构建/原证书签名；生产只替换 Contents/MacOS/rwi-agent，CodeResources/Info.plist/图标未变。旧映像 f1c36aa4… → 新映像 6fbb61749d9ac11e91c1b638db8b4d34eb9dc976782f72979bfd35e546990901。
- 先核对20条当前资源域请求终态释放、无已命名活动Live，非阻塞共同lease守卫持有期间仅 bootout/bootstrap 精确 RWI服务。新进程62262、实例35d5c087-8a7b-41da-abc6-c9777895ab90、映像inode142739714由实际进程映射及已加载MCP元数据核验；四项权限仍有效、DR仍为同一标识与24B346…leaf。
- 一次已加载MCP的无输入recover_input实际通过：两表flags0、pressed_keys/buttons0、无自动release事件、无旧操作重放。该调用是资源协调而非纯查询，业务goal未验证。由于此时资源已释放，新增held拒绝diagnostic未在本次真机触发；旧拒绝原因/箭头secondaryFn假设与完整键盘矩阵均未改记通过。
- MCP31191及调用方24435的进程身份、相关Host祖先进程、RWI非App受保护文件哈希前后相同；没有Host/MCP重启、配置/配对更改、未知键态强制释放、业务GUI或剪贴板操作。
- 已严格验证真实签名app副本的旧→新→独立副本回滚旧→重应用新，原四文件哈希/DR恢复；生产未为验回滚而额外重启。更新守卫已退出且原生诊断操作终态释放，已交还调用方，要求fresh targets/新绑定。实际交还与原始记录位于 outputs/validation/f410-controlled-agent-only-update-2026-10-21/HANDOFF.json；未重跑1550项离线矩阵代替真机缺口。


## 2026-10-22 · F413 发送端诊断已部署：Agent-only，无需重启 Codex

- 已按本任务当次人类授权，把 F413 34 文件候选严格集成 canonical Root；526 项构建输入逐项一致，沿用 24B346…本地证书签名。生产仅替换 Contents/MacOS/rwi-agent；权限、配对、Host/MCP 和图标/Info.plist/CodeResources 未变。
- 首次启动验收遇 launchd xpcproxy 过渡态，原校验脚本立即拒绝并安全回滚旧 6fbb6174…；修正部署脚本为在原20秒预算内等待 running 后仍严格核对映像/签名。第二次受控更新通过，不改产品输入规则、不释放键、不重放。
- 现运行 Agent PID 71868、实例 c1e57f33-d972-42e1-ad07-5dfb10a17fb1、SHA256 6092117ffd07a86f90f00639ad29b9013742cedcfb988ae72c4c1c1e6cbcc345；当前旧 MCP31191 实际 fresh targets 读到 healthy/context_valid，四项权限仍 true。调用方24435、当前MCP及其Host祖先身份前后相同。
- 安装中的同一旧 MCP 二进制用独立 loopback/TLS 数据夹具验证：直接回复保留 PointerPost.timing、Receipt.keyboard_dispatch 和 semantic diagnostic；JS 抛错摘要不重复完整元数据，但可按 calls[].result_ref 用 computer.result 读取 /receipt/keyboard_dispatch、/receipt/pointer_dispatch/events/0/timing 和 /diagnostic，原64位时间字符串保留。该验证不是生产设备输入验收。
- 本次无需重启 Codex；其他会话必须 fresh targets 后重新绑定窗口/获取 frame/view，不复用旧身份。没有发业务GUI输入或把旧 Fn/双击/B1 缺口改记通过。源候选1561通过/11忽略及3项节奏模型为此前同哈希已验结果，通用节奏没有接入投递。
- 精确部署、首次回滚与修正、原始命令/输出/退出码及最新角色帧：outputs/validation/f414-sender-diagnostics-deploy-2026-10-22/。本轮未自动提交/推送，也未更换或重启Host/MCP。
