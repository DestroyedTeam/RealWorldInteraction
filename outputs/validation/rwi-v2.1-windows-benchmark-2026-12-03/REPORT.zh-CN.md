# RWI v2.1 Windows 11 ARM64 升级、核心特性实机验证、8 路对称多模型基准与竞品对照报告（2026-12-03）

## 1. 版本基线、代码修复与离线门禁

- **分支与 PR**：`feat/rwi-windows-arm64-parity`（[PR #3](https://github.com/DestroyedTeam/RealWorldInteraction/pull/3)），合入 RWI v2.1 基线 `49afad6` 后新增 Windows 端专项修复提交 **`e7927dd`**。
- **被测生产环境**：`win11-vm`（Windows 11 Pro ARM64，Session 1，Medium IL `8192`，`4096×2228` @ 200% DPI，`10.211.55.3:45128`），运行已部署 `rwi-agent.exe`（SHA-256 `4c33ad18c8ff235cb6ead2dbb5dd741bdffd4f4fe3f2bb201fd9f443da67caf2`），搭配宿主机共享 `rwi-mcp`（SHA-256 `745ad5a9ea73f561d92ff6ca7d76028a25b0841faf7401a146b36b0d28676b1f`）。严格隔离，未改动根工作区与 `mac-host`。
- **本轮实机暴露并当场修复的两项 Windows 原生缺口（`e7927dd`）**：
  1. **全 Z-order 矩形相交遮挡与 3 级中断顶层透出**（`crates/rwi-windows/src/capture.rs`、`crates/rwi-windows/src/native/capabilities.rs`、`crates/rwi-mcp/src/gateway/convenience/snapshots.rs`）：将原先仅采样 5 个角/中心点的遮挡探测升级为自顶向下的全 Win32 Z-order 矩形相交遍历（计算精确 `bounds`、`overlap_bounds`、`overlap_ratio`、`owned_by_target`、`interruption_class`），并镜像到顶层 `adapter_status`，使 `computer.snapshot` 在 Windows 11 上原生透出 `window_occluded` 与 `interruption` 分级。
  2. **窗口内元素可见性与 macOS 对齐**（`crates/rwi-windows/src/uia.rs`、`crates/rwi-windows/src/uia/target.rs`、`crates/rwi-windows/src/uia/observation.rs`）：将外层跨窗 Z-order 遮挡继续如实留在窗口级 `window_occluded`/`occluding_windows`（且像素点击/拖拽仍在 `input.rs` 严格校验前台与 `hit_window`），而 `element.occluded` 对齐 macOS `scoped_visibility`（仅当窗口被自身模态弹窗阻塞或元素越界/离屏时为 `true`），打通了后台 `Notepad` 在被外部前台窗口物理覆盖 `>50%` 中心点下的零抢焦点 `computer.set_text`。
- **离线门禁（`e7927dd`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 主机与 `aarch64-pc-windows-msvc`（`cargo xwin`）双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,613 passed, 0 failed, 11 ignored`（49 suites）**。

---

## 2. RWI v2.1 四大核心能力 Windows 11 实机验收（`v21_feature_evidence.json`）

| 项 | 验收项 | 结论 | 关键实测指标 | 视觉实证截图（PIL 严格校验） |
|---|---|---|---|---|
| **W-HUD** | 统一指针光晕 + 右下角实时 `(x,y)` 坐标牌 + 边缘防裁切翻转 + `3200ms` 驻留 | **PASS** | `coordinates_badge: true`、`dwell_ms: 3200`、`fade_ms: 450`、`active_highlight_ms: 800`；`4096×2228` 实拍清晰可见青色 `RWI` 菱形光晕与 `1501,998` 坐标胶囊，靠近屏幕右下角自动左翻不裁切 | [w-hud-desktop-center.png](screenshots/w-hud-desktop-center.png) · [w-hud-zoom-crop.png](screenshots/w-hud-zoom-crop.png) · [w-hud-desktop-edge-flip.png](screenshots/w-hud-desktop-edge-flip.png) |
| **W-COOP** | 多会话并发协作租约 FIFO 排队与占用者归因 | **PASS** | `Session A`（`holder="session-A-primary-painter"`）持锁期间：`Session C`（`wait_ms=0`）立收结构化 `desktop_busy`（`contended_with: "cooperating_rwi_session"`）；`Session B`（`wait_ms=8000`）礼貌 FIFO 排队 **`waited_ms: 1825`**（`contended: true`, `previous_holder: "session-A-primary-painter"`）接棒；随后并发便捷拖拽中，A 落笔后 B 因像素锚点已被 A 改写被新鲜度守卫安全拒止，无盲写覆盖 | [w-coop-dual-session-paint.png](screenshots/w-coop-dual-session-paint.png) |
| **W-INT** | 意外前台中断 3 级分类 + `control_channels` + 自主恢复 | **PASS** | `Calculator` 突袭 Paint → `computer.snapshot` 顶层准确归类 **`ordinary_app_interruption`**（`overlap_ratio: 0.1741`、`requires_human_action: false`）；`#32770` `"Save as"` 弹出 → 归类 **`dismissible_os_dialog`**（`system_modal_present: true`、`owned_by_target: true`）；自主 `bring_to_front` / `UIAInvoke("Cancel")` / `return_to_owner` 恢复绘制通过 | [w-int-1-app-interruption-desktop.png](screenshots/w-int-1-app-interruption-desktop.png) · [w-int-2-os-dialog-desktop.png](screenshots/w-int-2-os-dialog-desktop.png) · [w-int-3-recovered-desktop.png](screenshots/w-int-3-recovered-desktop.png) |
| **W-BG-TRUE** | 客体内部真后台（前台 `Paint` 物理覆盖 `>59%` 与 `>71%` 下 `Notepad + Calculator` 并行零抢焦点） | **PASS** | 前台 `Untitled - Paint`（`hwnd:5e0302`）全程保持 Win32 前台（**0 次焦点抢占**），物理覆盖 `Notepad` **`59.52%`** 与 `Calculator` **`71.26%`**；后台 `Notepad` 零错误完成 `WM_SETTEXT` 写入、后台 `Calculator` `UIAInvoke` 算出 **`8,712`**，全屏 `4096×2228` 前后对比图可见左上角 `Notepad` 新文字与右上角 `Calculator` `8,712` 从仍在前景的 `Paint` 后方露出，`PrintWindow` 截屏零前景穿透 | [w-bg-true-1-guest-desktop-before.png](screenshots/w-bg-true-1-guest-desktop-before.png) · [w-bg-true-2-notepad-printwindow-clean.png](screenshots/w-bg-true-2-notepad-printwindow-clean.png) · [w-bg-true-3-calc-printwindow-clean.png](screenshots/w-bg-true-3-calc-printwindow-clean.png) · [w-bg-true-4-guest-desktop-after.png](screenshots/w-bg-true-4-guest-desktop-after.png) |

---

## 3. Windows 11 Paint（`1400×900`「鹈鹕骑单车」）8 路对称多宿主 × 多模型 × 显式推理/速度档实机基准

全部 8 组均严格在 `win11-vm` 同一空白 `1400×900` Windows Paint 画布上 100% 仅通过 `real_world_interaction` MCP 工具绘制，并走通原生 `#32770` `"Save as"` `set_text` + `UIAInvoke("Save")` 落盘，零脚本生图、零作弊。

| 编号 | 宿主（Harness） | 模型 | 显式档位参数 | 状态 | 墙钟耗时 | RWI 调用数 | `batch` 批 / 总笔数（曲线） | 色数 | 落盘 PNG 大小 | 实机截图（窗口 / 画布） |
|---|---|---|---|---|---:|---:|---|---:|---:|---|
| **V2.1-M1** | `magpie-codex` | `casa/gpt-6.2-sol` | `reasoningEffort=medium, serviceTier=ultrafast` | **PASS** | `531.3s` (`8m51s`) | 43 | 5 批 / 30 笔（11 曲线） | 4 | `35,947 B` | [窗口](screenshots/v21-codex-sol-window.png) / [画布](screenshots/v21-codex-sol-canvas.png) |
| **V2.1-M2** | `magpie-codex` | `codex/gpt-5.6-luna` | `reasoningEffort=high` | **PASS** | `522.4s` (`8m42s`) | 45 | 6 批 / 30 笔（30 曲线） | 5 | `61,473 B` | [窗口](screenshots/v21-codex-gpt56-luna-window.png) / [画布](screenshots/v21-codex-gpt56-luna-canvas.png) |
| **V2.1-M3** | `magpie-codex` | `group/glm-5.4` | `reasoningEffort=low` *(目录仅含 low/high/max/ultra)* | **PASS** | `805.7s` (`13m26s`) | 60 | 7 批 / 42 笔（16 曲线） | 5 | `53,854 B` | [窗口](screenshots/v21-codex-glm54-window.png) / [画布](screenshots/v21-codex-glm54-canvas.png) |
| **V2.1-M4** | `magpie` (Claude Code) | `codex/gpt-6-luna` | `effort=high, thinking=true` | **PASS** | `728.8s` (`12m09s`) | 55 | 8 批 / 40 笔（22 曲线） | 5 | `47,417 B` | [窗口](screenshots/v21-claude-gpt6-luna-window.png) / [画布](screenshots/v21-claude-gpt6-luna-canvas.png) |
| **V2.1-M5** | `magpie` (Claude Code) | `codex/gpt-5.6-luna` | `effort=high, thinking=true` | **PASS** | `579.3s` (`9m39s`) | 53 | 8 批 / 46 笔（7 曲线） | 5 | `47,657 B` | [窗口](screenshots/v21-claude-gpt56-luna-window.png) / [画布](screenshots/v21-claude-gpt56-luna-canvas.png) |
| **V2.1-M6** | `magpie` (Claude Code) | `casa/gpt-6.2-astra` | `effort=medium, thinking=false` | **PASS** | `469.9s` (`7m50s`) | 45 | 6 批 / 31 笔（13 曲线） | 5 | `42,417 B` | [窗口](screenshots/v21-claude-astra-window.png) / [画布](screenshots/v21-claude-astra-canvas.png) |
| **V2.1-M7** | `magpie` (Claude Code) | `auto/deepseek-v4-pro[1m]` *(纯文本零视觉)* | `effort=high, thinking=true` | **PASS** | `979.9s` (`16m20s`) | 52 | 8 批 / 36 笔（36 曲线） | 3 | `44,922 B` | [窗口](screenshots/v21-claude-ds-v4-pro-window.png) / [画布](screenshots/v21-claude-ds-v4-pro-canvas.png) |
| **V2.1-M8** | `antigravity` | `claude-opus-5-5` | `thought_level=medium` | **PASS** | **`407.9s` (`6m48s`)** | **40** | 7 批 / 35 笔（14 曲线） | 5 | `50,005 B` | [窗口](screenshots/v21-agy-opus-window.png) / [画布](screenshots/v21-agy-opus-canvas.png) |

**核心观察**：
- **全矩阵 8/8（100%）闭环成功**，`#32770` 原生 `set_text` + `UIAInvoke("Save")` 8/8 一次落盘成功，无单次退化或焦点失控。
- **最快且画质最佳**：`antigravity / claude-opus-5-5 (medium)` 仅用 **`407.9s` / 40 次调用** 完成双线 S 形长颈、屈膝踩踏板、双层大喉囊与五色车架；其次 `magpie / codex/gpt-5.6-luna (high)`（`579.3s`）与 `magpie / casa/gpt-6.2-astra (medium)`（`469.9s`，免费池性价比最优）构图同样工整清晰。
- **纯文本零视觉模型突破**：`auto/deepseek-v4-pro` 在路由关闭图像输入的情况下，仅靠 RWI 精确 UIA 元素树 + `view_to_original` 仿射几何换算，精准把鹈鹕双脚落在了上下脚踏杆上（`979.9s`，较 RWI v1 `deepseek-v4-pro` 的 74 分钟提速 **`4.53×`**）。

---

## 4. Windows 11 竞品控制变量实机探测与横向对比（`competitor_sky0726_live.json`）

| 竞品 / 方案 | Win11 ARM64 实机状态 | 多点曲线 / 批处理 | 后台零抢焦点 | `#32770` 语义保存 | 指针 HUD `(x,y)` / 协作 FIFO 租约 / 3 级中断 | 实测结论与出处 |
|---|---|---|---|---|---|---|
| **RWI v2.1 (`e7927dd`)** | **已部署运行** (`4c33ad18...`) | **原生 `drag(points)` + `batch`（24 步）** | **PASS（>71% 遮挡 0 抢焦点）** | **8/8 一次成功** | **全部实机通过** | 平台中立 MCP 基础设施，跨 `Codex` / `Claude Code` / `Antigravity` 统一接入 |
| **OpenAI Codex Desktop `@oai/sky` v`0.7.26`** (`26.1120.6357.0` Arm64) | **已装并实机探测** (`codex-computer-use-arm64.exe`) | Window2 模式仅 `from→to` 直线、无 `batch`；`windows-desktop` 有 `path` 但**完全无 UIA 树与窗口枚举** | **结构性不支持**（官方 `windows/SKILL.md` 明示输入方法自动 `activate_window` 抢前台） | Round 1 `set_value` 报 `0x80070057` 失败；Round 2 退回打字绕过（`201s` / 100 次请求 / 79 直线，[截图](screenshots/competitor-codex-sky-nemessix.png)） | 均无 | 实机调用 `sky.list_windows()` 成功，但首步操作即被强耦合弹窗锁拦截：`Error: Computer Use requires app approval but elicitations are unavailable`；`windows-desktop` 默认禁用（`The Sky configuration must enable the desktop API`） |
| **`trycua/cua` (`cua-driver-rs 0.66.0`)** | 未装于 `win11-vm`（复核本地 `work/reference-cua-20260920` @ `a662b36f`） | 无 RWI 风格有界单租约 `batch` | 支持部分路径 | 依赖 UIA | 无 RWI 坐标胶囊与 3 级中断模型 | 官方 `platform-support.mdx` 明确标注 Windows 存在 `WPF/WinUI 3 gestures`、`WebView2 native input`、`background_uipi_blocked` 与虚拟桌面光标抑制缺口 |
| **Claude Desktop / WorkBuddy / ZCode CUA** | `Get-AppxPackage` & `Get-Command` 实证均未安装于 `win11-vm` | — | — | — | — | WorkBuddy 为 Mac 侧安装应用（见 Mac 端 `C-WB-1` 实测）；T3 Code `preview_*`/`device_*` 仅限网页预览与移动端模拟器 |

---

## 5. 产物清单

- 指标汇总：[metrics.json](metrics.json)
- RWI v2.1 四特性原始回执：[v21_feature_evidence.json](v21_feature_evidence.json)
- Win11 `@oai/sky` v`0.7.26` 实机探测回执：[competitor_sky0726_live.json](competitor_sky0726_live.json)
- 全部 28 张 PIL 完整性校验通过的截图位于 `outputs/validation/rwi-v2.1-windows-benchmark-2026-12-03/screenshots/`。
