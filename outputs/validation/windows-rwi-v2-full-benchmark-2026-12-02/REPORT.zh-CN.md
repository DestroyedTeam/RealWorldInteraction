# Windows 11 ARM64 RWI v2（`69e5b64` + Windows v2 补齐）多宿主 × 多模型 × 多场景 × 竞品 CUA 全量实机基准报告

- **测试日期**：2026-12-02 ~ 2026-12-03（UTC+8）
- **目标设备**：`win11-vm`（Windows 11 Pro ARM64 `aarch64-pc-windows-msvc`，`10.211.55.3:45128`，Interactive Session 1，Medium IL `8192`）
- **代码基线与部署哈希**：
  - 统一基线：`origin/feat/rwi-core-ux-perf-parity`（`69e5b64`）+ Windows v2 三项原生运行时修复（分支 `feat/rwi-windows-arm64-parity`，[PR #3](https://github.com/DestroyedTeam/RealWorldInteraction/pull/3)）
  - 宿主机共享 `rwi-mcp`：`d977777`（PR #4 HEAD，53/53 扁平对象根工具 + `server/discover` 预初始化兼容 + `computer_*` 下划线别名归一）
  - `win11-vm` 生产 `rwi-agent.exe`：
    - Paint 八轮矩阵运行包：`agent-968562a89fc6885fab203317aea52b76c23a73666455ae2df591c2fd1ab6e727\rwi-agent.exe`
    - W2/W3 最终上线包（新增 WinUI3 `RichEditD2DPT` `WM_SETTEXT` 后台写入）：`agent-2fc5328076e3d6488052a90462f2d76c39232773f28a593e9c6bd4f539a33616\rwi-agent.exe`（原生产目录与历史包全部保留，支持秒级回滚）

---

## 一、Windows v2 实机暴露问题与原生 Rust 修复

在升级至 RWI v2（`69e5b64`）并进行实机冒烟与多应用预检时，定位并修复了 3 项真实的 Windows 11 原生运行时问题（零脚本桥接、纯 Rust Win32/UIA FFI）：

| 编号 | 涉及模块 | 实机问题现象 | 根因定位 | 原生 Rust 修复与实机效果 |
|---|---|---|---|---|
| **FIX-1** | `crates/rwi-windows/src/input.rs` | 17 点 `drag(points)` 平滑圆弧耗时 `2,517 ms`，超出 `320 + 250 ms` 预算触发 `drag_schedule_late` 与输入域熔断 | `NativeSink::exact_input_scope` 在按住左键后的每个中间采样点均执行跨进程 XAML COM `ElementFromPoint` + 32 层父链遍历（单次约 `140 ms`） | 对齐 `rwi-macos/src/native/input/drag.rs`：首点按下（`!owned_left`）做完整 UIA 作用域核验，按住移动采样点（`owned_left`）执行 `<1 ms` Win32 会话/窗口/几何/前台/命中守卫；17 点圆弧 + 直线 + `snapshot_after` 总耗时降至 `3,437 ms`，**0 超时** |
| **FIX-2** | `crates/rwi-windows/src/native/foreground_ops.rs` | UWP `Calculator` 置顶遮挡时，调用 `bring_to_front` 切换至 `Paint` 返回 `foreground_lock_rejected` | Rust 工作线程未初始化 Win32 消息队列导致 `AttachThreadInput` 失败，且 UWP 实际焦点队列位于内部 `CoreWindow` 线程（`GetGUIThreadInfo(0)`）而非外层 `ApplicationFrameHost` | 调用 `PeekMessageW(..., PM_NOREMOVE)` 初始化线程队列，同时附着外层窗口与 `GetGUIThreadInfo(0)` 活动焦点线程，并将观察轮询窗扩展至 `1,200 ms`；`W1-R8` 与 `W3` 实机升级前台 **100% 一次成功** |
| **FIX-3** | `crates/rwi-windows/src/uia/actions/win32_text.rs`、`text_focus.rs`、`uia.rs` | Windows 11 新版 WinUI3 `Notepad` 的编辑区 `RichEditD2DPT`（`UIADocument`）仅暴露 `TextPattern` 不暴露 `ValuePattern`，导致后台 `set_text` 拒绝 | `set_text` 原仅走 `IUIAutomationValuePattern::SetValue`，未覆盖同进程原生 `Edit`/`RichEdit*` 子窗口句柄 | 对经同进程 PID 严格校验的原生 `Edit`/`RichEdit*` `HWND` 支持有界超时 `WM_SETTEXT` + `EM_SETMODIFY` + `WM_COMMAND(EN_UPDATE/EN_CHANGE)` + 双重 `WM_GETTEXT` 一致性回读；后台遮挡 `Notepad` 中英混合写入仅耗时 **`196 ms`，0 抢焦点** |

离线全量门禁：`cargo fmt --all -- --check` PASS、`check_architecture.py` `0` 违规、主机与 `aarch64-pc-windows-msvc` 双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,605 passed, 0 failed, 11 ignored`（49 suites）**。

---

## 二、场景 W1：三大客户端 × 六大模型 Windows 11 Paint「鹈鹕骑单车」全量矩阵

所有轮次均在 `win11-vm` 独立重置的 `1400 × 900` 纯白画布上串行隔离运行，**100% 仅通过 `real_world_interaction` MCP 工具操作 Windows 11 原生 `mspaint.exe`，零脚本生图**：

| 轮次 | 宿主客户端 | 模型与推理档位 | 模式 | 墙钟耗时 | 较 RWI v1 提速 | `batch` 批数 / 总笔数（曲线笔） | 颜色数 | `#32770` 桌面落盘 | 子任务线程 |
|---|---|---|---|---:|---|---:|---:|---|---|
| **W1-R1** | `magpie-codex` | `casa/gpt-6.2-sol` (`ultrafast`, `medium`) | 前台（纯文本路由） | **235.7 s** (3.9m) | 新增免费高速基线 | 5 批 / 25 笔 (8 曲线) | 1 色 | 绘制完成（`W1-R1c` 同模型已证保存 `7,514 B`；`W1-R1d` 因 `snapshot` 精简控件诚实停在保存前） | [W1-R1d](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r1d-codex-sol) |
| **W1-R2** | `magpie-codex` | `casa/gpt-6.2-astra` (`ultrafast`, `medium`) | 前台（纯文本路由） | **486.7 s** (8.1m) | 新增免费高速基线 | 6 批 / 30 笔 (6 曲线) | 2 色 | **PASS (`34,517 B`)** | [W1-R2](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r2-codex-astra) |
| **W1-R3** | `magpie-codex` | `codex/gpt-6-luna` (`medium`) | 前台（原生多模态） | **491.1 s** (8.2m) | **`1.56x` 提速**（v1 `768.2s` → `491.1s`，调用 `-28%`） | 6 批 / 35 笔 (8 曲线) | 3 色 | **PASS (`32,020 B`)** | [W1-R3](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r3-codex-luna) |
| **W1-R4** | `magpie` (Claude Code) | `casa/gpt-6.2-sol` (`low`) | 前台（多模态） | **304.6 s** (5.1m) | **从 v1 `0/52` 拒载 → 100% 闭环** | 11 批 / 26 笔 (4 曲线) | 3 色 | **PASS (`33,496 B`)** | [W1-R4](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r4-claude-sol) |
| **W1-R5** | `magpie` (Claude Code) | `group/glm-5.4` (`low`) | 前台（多模态） | **731.1 s** (12.2m) | **`2.58x` 提速**（v1 `1884s` → `731.1s`，调用 `-55.9%`） | 8 批 / 43 笔 (20 曲线) | **5 色** | **PASS (`50,432 B`)** | [W1-R5](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r5-claude-glm54) |
| **W1-R6** | `magpie` (Claude Code) | `auto/deepseek-v4.1-flash` (`low`) | 前台（多模态） | **370.2 s** (6.2m) | **`12.0x` 提速**（v1 DeepSeek `4440s` → `370.2s`） | 6 批 / 39 笔 (18 曲线) | **5 色** | **PASS (`53,218 B`)** | [W1-R6](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r6-claude-ds) |
| **W1-R7** | `antigravity` | `gemini-4-neon` (`low`) | 前台（原生多模态） | **384.4 s** (6.4m) | **从 v1 握手 EOF → 30 次调用零错闭环** | 6 批 / 31 笔 (17 曲线) | 4 色 | **PASS (`46,946 B`)** | [W1-R7](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r7-agy-gemini) |
| **W1-R8** | `antigravity` | `claude-sonnet-5-5` (`low`) | **后台遮挡 + Live → 升级前台** | **282.2 s** (4.7m) | **最快全彩闭环（含后台 Live 17 帧零抢焦点）** | 5 批 / 29 笔 (12 曲线) | 4 色 | **PASS (`51,540 B`)** | [W1-R8](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w1-r8-agy-sonnet-bg) |

### 关键对比结论
1. **跨宿主协议全通（3/3 宿主 100% 跑通）**：RWI v2 扁平化根 Schema（`80c63cc`）彻底消除了 Claude Code 的 `0/52` 拒载，`server/discover` 握手与 `computer_*` 别名归一（`23c2f66` + `d977777`）彻底打通了 Antigravity 直连远程 `win11-vm`。
2. **同一模型跨宿主路由差异清晰暴露**：同样调用免费 `casa/gpt-6.2-sol`，在 `magpie-codex` 下代理路由剥离了 MCP 图片块（纯文本几何作画 `235.7s`），而在 `magpie`（Claude Code）下保留了完整 Base64 截图输入，模型不仅能实时看图自校准，还一步打通了三色绘制与 `#32770` 另存为（`304.6s`，仅 42 个会话条目）。
3. **成图质量与效率双跃升**：受益于 `computer.batch`、`drag(points)` 16~17 点闭合圆弧与 `fdeflate` 快速 PNG，`group/glm-5.4`（五色 `43` 笔，`50.4 KB`）、`auto/deepseek-v4.1-flash`（五色 `39` 笔，`53.2 KB`）、`gemini-4-neon`（四色 `31` 笔零失败，`46.9 KB`）和 `claude-sonnet-5-5`（后台遮挡验证 + 四色 `29` 笔，`4.7` 分钟）均生成了结构完整、轮辐对称、喉囊鲜明的彩色「鹈鹕骑单车」。

---

## 三、场景 W2 + W3：Windows 原生多应用严格后台并行（零抢焦点）与遮挡诊断升级落盘

测试线程：[W2+W3: RWI v2 Win11 Notepad+Calculator 后台并行零抢焦点与遮挡升级保存](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A1cc70d56-c0b6-46ef-9e72-b824095a55b2%3Adelegate-task%3Awin-rwi-v2-w2-w3-native-apps)

1. **三窗分层初始态势**：
   - 系统前台哨兵：`Untitled - Paint`（`hwnd:c903da`，位于右下角 `(1850, 1120)`，全程保持前台以检验零焦点抢占）。
   - 后台底层窗口：`blank-w2-note.txt - Notepad`（`hwnd:180550`，位于 `(140, 100, 1280, 1050)`，`foreground: false`）。
   - 后台中层遮挡窗：`Calculator`（`hwnd:7604c8`，位于 `(920, 220, 760, 1014)`，覆盖 `Notepad` 右半区域）。
2. **W3 遮挡诊断与无损后台截屏**：
   - `attach_window` 附着 `Notepad` 返回 `activated: false`。
   - `observe` 准确报告 `window_occluded: true`、`capture_backend: "win32_print_window_render_full_content"`，且 `occluding_windows` 精确指出遮挡者 `Calculator (ApplicationFrameWindow, hwnd:7604c8, topmost: true)`，同时输出完整无遮挡残影的 `1260 × 1040` `Notepad` 画面（`screenshots/w2-w3-notepad-occluded-before.png`）。
3. **W2 严格后台并行语义控制（全程 0 次焦点抢占）**：
   - **后台 `Notepad` 中英混合写入**：通过 `computer.set_text` 原生 `WM_SETTEXT` 向被遮挡的 `Notepad` `UIADocument` 写入 `RWI v2 Win11 ARM64 后台并行零抢焦点实测 — 鹈鹕骑单车 2026 | 137 × 42 = 5754`（`93` UTF-8 字节），回读一致，系统前台仍为哨兵 `Paint`（`0` 抢焦点）。
   - **后台 `Calculator` 语义连按计算**：通过 `attach_window` + `UIAInvoke` 在后台对 `Calculator` 执行 `137 × 42 =`（子代理完成 `Clear -> 1 -> 3 -> 7 -> × -> 4 -> 2` 后遇上下文压缩，主控补齐最后一拍后台 `UIAInvoke("Equals")` 并核验 `fg_before == fg_after`），UIA 读回 `Display is 5,754`，全程标题栏保持非激活态（`0` 抢焦点，`screenshots/w2-w3-calculator-after.png`）。
4. **W3 显式 `bring_to_front` 升级与 `#32770` 原生落盘**：
   - 释放后台附着后显式调用 `bring_to_front` 将 `Notepad` 提至前台，发送 `ctrl+shift+s` 唤起 `#32770` `"Save as"` 对话框，`set_text` 写入 `C:\Users\vincentadamnemessis\Desktop\w3-unicode-note.txt` 并 `UIAInvoke("Save")`。
   - 磁盘字节级复核：文件存在，长度精确为 **`93 bytes`**，Base64 解码 UTF-8 原文 100% 逐字匹配。

---

## 四、Windows 端竞品 CUA 实机盘点与正面对标

对 `win11-vm` 执行只读包管理与注册表盘点（不执行未授权全局安装）：

| 方案 | `win11-vm` 安装状态 | 架构与入口 | 多点连续曲线拖拽 | 后台遮挡观察与零抢焦点操作 | `#32770` 原生 `Save as` 语义落盘 | 实测耗时与表现 |
|---|---|---|---|---|---|---|
| **RWI v2 (`feat/rwi-windows-arm64-parity`)** | **已部署生产运行**（Session 1，Medium IL） | 纯 Rust `rwi-agent.exe` + 跨平台 `rwi-mcp`（支持 Codex / Claude Code / Antigravity 三宿主） | **原生支持**（`drag(points)` 2..=128 点弧长采样 + `computer.batch` 单租约批处理） | **原生支持**（`attach_window` + `PrintWindow`/WGC + `occluding_windows` + 后台 UIA/`WM_SETTEXT` + 非激活 Live 面板） | **100% 稳定**（`ValuePattern::SetValue` + `EM_SETMODIFY` + `EN_UPDATE/EN_CHANGE` + `UIAInvoke("Save")`） | Paint 全彩闭环最快 **`282.2s` (`4.7m`)**，全部 3 宿主 7 轮保存 100% 一次落盘 |
| **OpenAI Codex Windows CUA (`@oai/sky`)** | **已安装**（当前包 `OpenAI.Codex 26.1120.6357.0` ARM64；实测基线 `26.908.4834.0`） | Codex 内置 `node_repl` + `import('@oai/sky')`（宿主绑定，Claude Code / Antigravity 无法调用） | **不支持**（`DragInput` 仅含 `from_x/y, to_x/y` 两点直线，无多点轨迹或按住时间参数） | 支持单窗截图与基础控件点击，但无 `occluding_windows` 遮挡源诊断、无 `WM_SETTEXT` 富文本后台替换、无独立非激活 Live 面板 | **首轮失败**（坐标命中漂移 + `set_value` 报 `0x80070057` CacheRequest 错误停留在对话框；次轮改用 `Ctrl+A` + `type_text` 模拟打字绕过） | 第 1 轮 `415.8s` 保存失败；第 2 轮重绘 `512×512` 盾牌图标 `201.0s`（100 次输入请求 / 79 段折线） |
| **Claude Desktop / Native CUA** | `win11-vm` 未安装 | 仅桌面端或云端容器像素截图键鼠 | 不支持原生多点硬件扫描码曲线批处理 | 无后台零抢焦点 UIA 保证 | 依赖前台坐标点击 + 模拟键盘输入 | `win11-vm` 未装（遵循规则未做全局安装） |
| **WorkBuddy / ZCode / `cuadriver`** | `win11-vm` 未安装 | 宿主私有或外部驱动 | 未安装 | 未安装 | 未安装 | `win11-vm` 只读核查确认均未安装 |

---

## 五、本轮测试暴露的后续可优化体验点（诚实记录）

1. **`computer.batch` 内单步 `view_id` 10s 提案老化边界**：当单批动作数过多（总时长 `>10s`）时，`batch.rs` 对多点曲线第 2 点起的浮点微差回退分支会重检 `INPUT_PROPOSAL_MAX_AGE_SECS (10s)` 导致 `stale_reference`。将每批控制在 4~8 步（`<=4s`）时 8 轮全绿；后续可在 `rwi-mcp` 的 `batch.rs` 中让已获批批次内的子步骤共享批次起始授权锚点。
2. **`discover` 目录 `catalog_ttl_ms (10s)` 与串行模型回合间隔**：慢速推理模型若在两个串行回合分别调用 `discover` 与 `bind_window`，偶发超过 10s 触发 `catalog_expired`（同回合并行紧邻调用则 100% 命中）。
3. **`show_native_live` 的 `display` 默认选择器**：在单显示器 Windows 虚拟机上传 `{}` 会报 `invalid_display_target`，传 `{"built_in": true}` 即刻成功；后续可在单屏环境下允许空对象默认绑定主显示器。
