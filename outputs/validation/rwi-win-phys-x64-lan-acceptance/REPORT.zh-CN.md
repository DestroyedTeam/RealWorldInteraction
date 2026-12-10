# 实体 Windows 11 x86_64（`win-phys-x64`）RWI 局域网部署、实机对比与多 Harness 双向控制验收报告

- **验收日期**：2026-12-10 ~ 2026-12-11（UTC+8）
- **分支与代码基线**：`feat/win-phys-lan-acceptance`（基于 `origin/main` @ `5916a67`，含实机暴露的 3 项原生 Rust 修复与 `AUDIT-20261211-010` 安全加固 `e925f0a`）
- **被测实体机（`win-phys-x64`）**：
  - 硬件：`Intel(R) Core(TM) i7-8750H @ 2.20GHz`（`x86_64` / `AMD64`）、`15.9 GB RAM`、`NVIDIA GeForce GTX 1060` + `GameViewer Virtual Display Adapter`
  - 系统：`Microsoft Windows 11 Pro for Workstations`（Build `26200`），`1920×1080` @ 120 DPI（125% PMv2），Interactive Session `2`，Medium IL（`8192`，`elevated: false`）
  - 局域网地址：`192.168.31.156:45128`（Windows 入站防火墙规则 `RWI-Agent-TCP-45128-Mac-LAN` 严格限定源 IP `192.168.31.174`、端口 TCP `45128` 与目标可执行文件路径）
- **编译与部署产物精确 SHA-256（`x86_64-pc-windows-msvc`）**：
  - `rwi-agent.exe`（初版基线，保留作可逆回滚目录）：`378c0c62e2eb43bb95080cb0f91707a5543ffe8fb49067e7cbb59af4616d9c89`
  - `rwi-agent.exe`（`22155c0` 首发修复版，保留作可逆回滚目录）：`c34e87c987bdaf241e98392304fab5ce4225ee156b92258289f08b4ff95b4a77`
  - **`rwi-agent.exe`（`e925f0a` 加固现网运行版，PID `26360`，`9,399,296 B`）**：`8f70b5ccc5aef8332320bb7f152b09d02888198525b31777d5c26a510695be41`（`%LOCALAPPDATA%\RealComputerUse\agent-8f70b5ccc5aef8332320bb7f152b09d02888198525b31777d5c26a510695be41\rwi-agent.exe`）
  - `rwi-mcp.exe`（初版）：`09587f9330113daba983b991e7167905e2061b3f5ecf2f711d5d479dcc9bf84b`
  - `rwi-mcp.exe`（`22155c0` 首发 ACL 版）：`9177872c93a5794b481ff23ffed39f0ea15816d586a1f19abd90fcc161c237eb`
  - **`rwi-mcp.exe`（`e925f0a` 加固现网运行版，`10,726,912 B`）**：`7ab4788d2b82abf7d8a0678cf0622ed4ac9335ee949cdce5768fe3dae1a5e825`（`%LOCALAPPDATA%\RealWorldInteraction\client-v1\bin\rwi-mcp.exe`）
  - 可逆回滚目录保留：`agent-378c0c62...`、`agent-c34e87c9...`、`agent-8f70b5cc...`、`agent-v1`
- **Mac 既有生产配置保护**：
  - 修改前自动备份：`~/Library/Application Support/RealWorldInteraction/client-v1/profile.json.bak-20261211-004031-pre-win-phys-x64`
  - `mac-host`（`127.0.0.1:45129`）与 `win11-vm`（`10.211.55.3:45128`）条目字节级零改动；全程未唤醒 `win11-vm`；全程未接触微信（WeChat）；验收结束后已关闭所有临时中继与 HTTP 引导服务并清除临时密文与传输密钥。

---

## 一、全新实体机与 Windows Host 实机暴露的 3 项原生 Rust 缺陷与修复

在从未安装过旧版 `agent-v1` 的全新实体 Windows 11 `x86_64` 上执行首次冷装机与 Windows 侧 `rwi-mcp.exe` 反向启动时，暴露出 3 项此前在既有 `win11-vm` 环境中被历史状态掩盖的真实产品缺陷（均以纯 Rust 原生修复，零脚本桥接）：

| 编号 | 涉及文件 | 实机原始报错现象 | 根因定位 | 原生 Rust 修复 |
|---|---|---|---|---|
| **WIN-PHYS-FIX-1** | `crates/rwi-agent/src/install.rs` | 全新机器完成 `--import-bundle-transfer` 后首次启动 `rwi-agent.exe --config agent.json` 立即退出：`agent_private_open_failed: Native Windows error 0x80070002`（`ERROR_FILE_NOT_FOUND`） | `import_renewable_bundle` 仅创建了 `RealComputerUse`、`renewable-win11` 和 `agent-<sha>`，遗漏创建 `agent-v1` 父目录；启动时 `PrivateDirectory::create(agent-v1\state)` 逐级以 `OPEN_EXISTING` 校验祖先目录时在缺失的 `agent-v1` 失败（`win11-vm` 因历史安装已存在该目录而未触发） | 在 `import_renewable_bundle` 中检查并调用 `PrivateDirectory::create(&parent.join("agent-v1"))` |
| **WIN-PHYS-FIX-2** | `crates/rwi-windows/src/agent_binding/file_policy.rs` | 补齐 `agent-v1` 目录后首次启动写入 `service.lock` 与 `namespace-attempt-*.pending` 后报错退出：`The process cannot access the file because it is being used by another process. (os error 32)`，未能生成 `device-namespace.json` | `main.rs` 持有 `_state_guard`（通过 `open_literal(..., true)` 打开 `state_root`），原代码对目录句柄仅授 `FILE_SHARE_READ` 而未授 `FILE_SHARE_WRITE`，阻塞了 NTFS `CreateHardLinkW` 首次原子发布 `device-namespace.json`（`win11-vm` 因已有 `device-namespace.json` 走了早退分支而未触发） | 对目录句柄授予 `FILE_SHARE_READ \| FILE_SHARE_WRITE`，**继续严禁 `FILE_SHARE_DELETE`** 以保留防删改/防重解析替换不变量；文件句柄保持严格 `FILE_SHARE_READ` |
| **WIN-PHYS-FIX-3** | `crates/rwi-link-trust/Cargo.toml`、`src/private_files.rs`、`src/private_files_windows.rs` | Windows 端 `rwi-mcp.exe --profile profile.json` 启动加载私有配置与 mTLS 身份时被 `trust_native_private_acl_reader_required` 拒绝 | `rwi-link-trust::private_files::Reader` 仅实现了 `#[cfg(unix)]`（`openat(O_NOFOLLOW)` + uid/`0o077`），Windows 端全部为 fail-closed 占位实现 | 在 `rwi-link-trust` 补齐 `#[cfg(windows)]` 原生 Win32 `Reader`：`GetDriveTypeW == DRIVE_FIXED` + 逐级 `FILE_FLAG_OPEN_REPARSE_POINT` 句柄锚定 + `GetFinalPathNameByHandleW` 字面路径核验 + 单硬链接检查 + `GetSecurityInfo` 所有者 SID 与受保护单 ACE 用户独占 DACL 校验（与 Unix 严格同级，不放宽安全边界） |

### 离线回归门禁（5/5 全绿）
- `cargo fmt --all -- --check`：**PASS**
- `python3 tools/check_architecture.py --workspace . --rules architecture/baseline.json`：**PASS（`0` 违规，未新增债务文件）**
- macOS Host `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings`：**PASS（`0` 告警）**
- Windows `x86_64-pc-windows-msvc` & `aarch64-pc-windows-msvc` `cargo xwin clippy -p rwi-link-trust -p rwi-windows -p rwi-agent --all-targets --locked --offline -- -D warnings`（含 `x86_64` `rwi-mcp`）：**PASS（`0` 告警）**
- `T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off cargo test --workspace --locked --offline`：**`1,853 passed, 0 failed, 11 ignored`（49 suites，含新增 7 项跨平台回归单测 + 2 项 Windows 原生单测）**

---

## 二、局域网跨机实测（`win-phys-x64` vs `win11-vm` 对比）

### 1. 网络基线与大文件/剪贴板/命令通道体验实录
- **Wi-Fi 局域网 RTT（10 包 `ping 192.168.31.156`）**：`min 5.92 ms / avg 21.05 ms / max 62.03 ms / stddev 19.56 ms`，丢包率 `0.0%`。
- **局域网大文件吞吐**：通过 Mac 临时只读 HTTP 下发 `rwi-mcp.exe`（`10,027,520 B` / `9.56 MiB`，SHA-256 校验通过）耗时 **`10,801.8 ms`（`0.89 MB/s`）**。
- **真实痛点与瓶颈观察（诚实记录）**：
  1. **Wi-Fi 带宽成为视觉帧回传主瓶颈**：单帧 `1280×701` Notepad PNG 约 `430 KB`，在 `~0.89 MB/s` 真实 Wi-Fi 吞吐下，单次 LAN 抓帧 `capture_visual` 均值 `371.0 ms`（相比 `win11-vm` 本机虚拟网卡显著偏高），说明后续在无线 LAN 场景下自适应 JPEG/WebP 或有界增量帧压缩收益极高。
  2. **`WindowsTerminal.exe` 画布控件未在 UIA 投影暴露**：`WindowsTerminal.exe` 的 `snapshot`/`controls` 仅返回 `11` 个壳层控件（标题栏按钮、标签页、滚动条按钮），终端文本输入区（`TermControl`）未暴露为可 `type_text` 元素，导致纯 RWI 下驱动终端需走 `press_hotkey` 或外部命令通道。
  3. **跨机引导与剪贴板同步延迟**：UU远程跨机剪贴板同步存在约 `1–2 s` 异步延迟（紧邻 `pbcopy` 立即发 `ctrl+v` 会落空，留出 `~1.5–2.0 s` 等待后稳定粘贴）；此外 RWI 按架构不包含隐藏命令/文件传输通道，首次冷装机及批量运维仍需显式外部通道（如临时源 IP 锁定的 HTTP / OpenSSH）协同，印证了“GUI 与终端并行互补”的设计定位。
  4. **细节观察（非阻塞）**：Windows `set_text` 后台回读成功（`state: "observed_ax_replacement"`，双次 SHA-256 一致），但 `verification_scope` 文案仍沿用 macOS 措辞 `"two full CFString AXValue reads..."`；另外对 WinUI3 Notepad `RichEditD2DPT`（无 `ValuePattern`）调用独立 `computer.verify(predicate="element_value")` 返回 `storage_or_transport_error`（`91 µs`），而 `set_text` 自带的 `value_readback` 正确完成了双次一致性回读。

### 2. 实体机 `win-phys-x64`（Wi-Fi LAN x86_64）vs `win11-vm`（本机虚网 ARM64）实测对比

| 测项 | `win-phys-x64`（实体机 x86_64 · Wi-Fi LAN） | `win11-vm` 基线（ARM64 · 本机虚网） | 结果与观察 |
|---|---|---|---|
| `computer.targets`（单端） | **`35.6 ms`** 均值（3 次；首次冷连接 `168.5 ms`） | `~20–50 ms`（本机虚网） | **PASS**；`mac-host` 与 `win-phys-x64` 并存 `available`，`win11-vm` 未唤醒 |
| `computer.discover`（全窗口枚举） | **`239.2 ms`** 均值（`329` 个原生窗口，`complete: true`） | `~120–215 ms`（`120` 个原生窗口） | **PASS**；实体机常驻进程/窗口数是 VM 的 `2.7×` |
| 后台 `computer.attach_window`（遮挡 Notepad） | **`151.0 ms`**，`activated: false`，`focus_steal: false` | `activated: false`，`0` 抢焦点 | **PASS**；严格零抢焦点 |
| 后台 `snapshot` / `controls`（遮挡 Notepad） | `snapshot` **`939.6 ms`**（28 控件 + 430 KB PNG）；`controls` **`0.4 ms`** | `snapshot` `~250–400 ms` | **PASS**；`window_occluded: true`，策略广告 `PrintWindow(PW_RENDERFULLCONTENT) -> WGC D3D11/WARP` |
| 后台 `computer.capture_visual`（3 次均值） | **`371.0 ms`**（1280×701，430 KB PNG 经 0.89 MB/s Wi-Fi） | `~90–150 ms` | **PASS**；受 Wi-Fi 传输带宽主导 |
| 后台 `UIAScroll`（Wave 8+9，120 行被遮挡 Notepad） | **`892.0 ms`**，`dispatch: "returned"`, `system_accepted: true`，**`0` 抢焦点** | 新增 Wave 8+9 特性 | **PASS**；前台始终保持 Calculator（`hwnd:120e18`），无焦点抖动 |
| 后台 `set_text` + `value_readback`（被遮挡 Notepad 写入 97B 中英混合文本） | **`550.8 ms`**（`claim 19ms + set_text 510ms + release 19ms`），双次 SHA-256 匹配，**`0` 抢焦点** | `196 ms`（93B 中英混合，0 抢焦点） | **PASS**；`synthetic_keyboard_or_pointer_events_sent: false` |
| 后台 `UIAInvoke`（被遮挡 Calculator `137 × 42 =`） | **8/8 步 `0` 错**，均耗时 **`908.4 ms`/步**，回读 **`Display is 5,754`**，**`0` 抢焦点** | `~235 ms`/步，回读 `Display is 5,754`，0 抢焦点 | **PASS**；前台哨兵始终保持 `WindowsTerminal.exe`（`hwnd:3037e`） |
| UIPI High-IL 安全边界负例（`Administrator: Windows PowerShell`） | 只读观测 `mutation_ready: false`，写入前 fail-closed 拒绝（`native_dispatch_entered: false`） | `uipi_blocked: true` / `native_dispatch_entered: false` | **PASS**；中权代理未越权派发至高权窗口 |

---

## 三、实体 Windows 多 AI Harness 安装与双向控制实测

> **明确边界声明**：本阶段在 Mac 侧临时启用的 Magpie 代理转发（`192.168.31.174:13333 -> 127.0.0.1:3333`）**仅作为验收便利手段**（避免在实体 Windows 上逐个 OAuth 登录各模型账号），**不属于 RWI 产品架构特性**，且已于验收完成后关闭。

### 1. 实体 Windows 已安装并验收的 5 款 AI Harness（均使用 `$0` 免费优先路由 `auto/deepseek-v4.1-flash`）

| 序号 | AI Harness | 安装版本 | 安装耗时 | Magpie 代理连通性 | RWI MCP 反向控 Mac 实测 |
|---|---|---|---|---|---|
| 1 | **OpenAI Codex CLI**（`@openai/codex`） | `codex-cli 0.175.0` | `20.7 s` | **PASS**（Responses API） | **PASS（`20.0 s`，`exit=0`）**：自主调用 `computer_targets` + `computer_discover(mac-host)`，准确回报双端 `available` 与 `27` 个 macOS 原生窗口 |
| 2 | **Claude Code CLI**（`@anthropic-ai/claude-code`） | `2.1.341` | `20.8 s` | **PASS**（Anthropic Messages API） | **PASS（`12.5 s`，`exit=0`）**：自主调用 `computer.targets` + `computer.discover(mac-host)`，准确回报 `win-phys-x64` (`wts:2`) 与 `mac-host` (`macOS 27.3, uid 501`) 均 `available` 及 `27` 个 macOS 窗口 |
| 3 | **OpenCode CLI**（`opencode-ai`） | `1.19.6` | `22.2 s` | **PASS（`5.6 s`，`OPENCODE_MAGPIE_OK`）** | 已写入 `~/.config/opencode/opencode.json` 接入 `rwi-mcp.exe` |
| 4 | **Pi Coding Agent CLI**（`@mariozechner/pi-coding-agent`） | `0.73.0` | `30.0 s` | **PASS（`3.3 s`，`PI_MAGPIE_OK`）** | 已写入 `~/.pi/agent/models.json` |
| 5 | **Cline CLI**（`cline`） | `3.0.76` | `30.9 s` | 已完成安装与 Magpie 配置落盘 | 配置文件 `~/.cline/acceptance-magpie-config.json` |

> **实测日志口径补充说明**：
> 1. `metrics.json` 中 Codex CLI（`Model metadata for auto/deepseek-v4.1-flash not found`）与 Claude Code CLI（`Claude Code doesn't recognize the model "auto/deepseek-v4.1-flash"`）打印的告警仅为客户端对 Magpie 自定义模型 ID 的上下文窗口元数据提示，实际推理与 MCP `computer.targets` / `computer.discover` 工具调用均经 Mac Magpie 代理按 `auto/deepseek-v4.1-flash` 完整走通；
> 2. `mac-host` `computer.discover` 的只读窗口枚举结果中被动列出了宿主机原本已打开的 `WeChat` 窗口名称，属于系统窗口清单如实上报；本轮全部脚本与人工操作均严格遵守红线，对微信未做任何绑定、点击、输入或截屏交互。

### 2. 反向控 Mac 安全边界与端到端 mTLS 架构
- **零侵入 Mac `RWI Agent.app`**：Mac 端 `rwi-agent` 全程保持原有 `127.0.0.1:45129` 监听与签名/TCC 权限零修改。
- **受控源 IP 锁定的纯 TLS 透传**：验收期间在 Mac 临时启动 `lan_relay.py`（`192.168.31.174:45139 -> 127.0.0.1:45129`），**不做任何 TLS 终结**，在 `accept()` 层硬拒所有非 `192.168.31.156` 的局域网连接；Windows `rwi-mcp.exe` 与 Mac `rwi-agent` 之间维持完整端到端 mTLS + SPKI `agent_pin` + 固定 `SERVER_DNS_NAME` 双向校验。验收结束后已立即停止该中继进程。
- **直连 `rwi-mcp.exe` 反向控 Mac 指标**：
  - `tools/list`：`55` 项完整工具；
  - `computer.targets`：**`171.2 ms`**（`win-phys-x64` 与 `mac-host` 双 `available`）；
  - `mac-host` `computer.discover`：**`30.6 ms`**（`27` 个原生窗口，`complete: true`）；
  - `mac-host` 后台 `computer.attach_window`：**`94.6 ms`**（`activated: false`，零抢 Mac 焦点，绑定 `T3 Code (Beta)`）；
  - `mac-host` 后台 `computer.snapshot`：**`1,193.7 ms`**（`30` 个 macOS AX 元素 + `visual_available: true`）。

### 3. 双端并发后台 UIA/AX 冲突实测（Mac ↔ Win 同时操作）
在同一时间窗口内同步并发执行：
- **方向 A（Mac → Win）**：Mac `rwi-mcp` 对实体 Windows 后台 `Calculator` 执行 `attach_window` + `snapshot` + 6 步 `UIAInvoke`（`Clear -> 2 -> 5 -> Multiply by -> 4 -> Equals`）+ 回读；
- **方向 B（Win → Mac + 本地 Win）**：Windows `rwi-mcp.exe` 并发执行 6 轮 `mac-host` 后台 `snapshot`（`329.8–543.6 ms`，16 AX 元素）与 `win-phys-x64` `discover`（`96.5–233.1 ms`）。
- **实测结果**：
  - Mac → Win：`mac_ok: true`，Calculator 准确回读 **`Display is 100`**，**`0` 错误，`0` 次 Windows 焦点抢占**；
  - Win → Mac + Win：`win_ok: true`（6/6 轮全过），**`0` Mac 错误、`0` Win 错误、`0` 次 Mac 焦点抢占**；
  - 并发后台读写与单端租约语义操作互不干扰、无死锁、无状态破坏。

---

## 四、`e925f0a` 加固版二进制实机重部署与 5/5 原生安全门禁实测

针对 `AUDIT-20261211-010` 加固提交 `e925f0a`（新增 `private_files_windows_policy.rs` + 加固 `private_files_windows.rs` 的 NTFS ADS / DOS 保留名 / `IsValidSid` + `AceSize` + `AceFlags` + `ACCESS_MASK` / `Zeroizing` / 空文件拒止 / 读写前后 `BY_HANDLE_FILE_INFORMATION` 双复核），已重新交叉编译 `x86_64-pc-windows-msvc` release 二进制并实际部署到实体机 `192.168.31.156`：

- **实际部署状态**：
  - `rwi-agent.exe` 通过 `--import-bundle-transfer`（升级包 SHA-256 `52646c8f9d50cc140a42c65b7cb54676ede137c0b767ca52a5ab0e71f2308d12`）部署至 `agent-8f70b5ccc5aef8332320bb7f152b09d02888198525b31777d5c26a510695be41\rwi-agent.exe`（PID `26360`），`RWI-Interactive-Agent` 计划任务与防火墙规则 `RWI-Agent-TCP-45128-Mac-LAN` 已同步更新，旧版 `agent-378c0c62...` / `agent-c34e87c9...` 回滚目录完整保留。
  - `rwi-mcp.exe`（`7ab4788d2b82abf7d8a0678cf0622ed4ac9335ee949cdce5768fe3dae1a5e825`）部署至 `%LOCALAPPDATA%\RealWorldInteraction\client-v1\bin\rwi-mcp.exe`。
  - Mac 端与 Windows 端实测 `computer.targets` 均确认 `win-phys-x64` 运行镜像路径为 `agent-8f70b5ccc5aef8332320bb7f152b09d02888198525b31777d5c26a510695be41\rwi-agent.exe`（`availability: "available"`）。

### 新版 `rwi-mcp.exe` 真实 Windows NTFS 5/5 安全门禁实测

| 测例 | 构造条件（真实实体 Win11 NTFS） | 实际结果 | `devices` 数量 | `profile_error` |
|---|---|---|---|---|
| `positive_strict_acl` | 生产受保护单 ACE 私有目录 `%LOCALAPPDATA%\RealWorldInteraction\client-v1\profile.json` | **PASS**（`win-phys-x64` + `mac-host` 双 `available`，实证新 `agent-8f70b5cc...` 镜像） | `2` | `null` |
| `negative_weak_acl` | `%TEMP%\rwi-weak-acl-test\profile.json`（授予 `Users:(R)` 弱权限） | **PASS（精准拒止）** | `0` | `trust_windows_acl_not_user_only` |
| `negative_ntfs_ads` | 私有目录下 NTFS Alternate Data Stream `profile.json:hidden` | **PASS（精准拒止）** | `0` | `trust_windows_private_name_invalid` |
| `negative_empty_file` | 私有目录下 `0` 字节私有文件 | **PASS（精准拒止）** | `0` | `trust_file_empty_or_oversize` |
| `negative_dos_reserved` | 私有目录下 DOS 保留设备名 `...\CON` | **PASS（精准拒止）** | `0` | `trust_windows_private_name_invalid` |

---

## 五、复杂第三方应用完整多步操作链实测与独立 Oracle 回读

为补足此前仅覆盖 Notepad/Calculator 系统应用的缺口，在实体 Windows 11 `x86_64` 上选用两款已安装的真实复杂第三方应用（严禁微信/企业微信，全程隔离临时目录与本地沙箱，测后完整清理），由 Mac 端经局域网驱动新版 `e925f0a` `rwi-agent.exe` 跑通两条完整多步操作链（观察 → 定位 → 后台/前台交互 → 独立 Oracle 回读）：

### 操作链 1：`360极速浏览器X 23.1`（`360ChromeX.exe`）隔离沙箱页面多步交互 + 独立 HTTP Oracle

- **隔离环境**：使用独立临时配置目录 `--user-data-dir=%TEMP%\rwi-v3\360-isolated-profile` 打开本机回环沙箱 `http://127.0.0.1:18991/sandbox.html`，严禁接触用户真实浏览器配置与网络会话。
- **操作链路与实测耗时**：
  1. **弹窗感知与基线观测**：首次加载英文沙箱页时，360ChromeX 自动弹出附属翻译气泡 `SeTranslateBubbleView`（`hwnd:100892`）抢占前台焦点，RWI 严格 fail-closed 拒绝对主窗口盲注输入（`input_foreground_unproven`）；经显式 `escape` 消除气泡后锚定主窗口 `hwnd:90e72`（PID `28980`），`snapshot` 耗时 **`451.0 ms`**（`1280×840`，截图 `06`）。
  2. **区域滚轮滚动**：在日志区执行指针滚轮滚动，耗时 **`616.1 ms`**（`dispatch: "returned"`，页面 `scrollTop` 增至 `400`）。
  3. **点击聚焦与原生键入**：点击 `RWI Nonce Input`（**`704.7 ms`**）并通过原生 `SendInput` 键入唯一验证码 `rwi360x64ok`（**`1,453.7 ms`**，`11` 字符，`0` 键错误）。
  4. **复选框勾选与表单提交**：点击 `Confirm Isolated Acceptance` 复选框（**`826.8 ms`**）及 `Submit Acceptance Oracle` 按钮（**`514.4 ms`**）。
  5. **回读与独立 HTTP Server Oracle**：浏览器标题实时更新为 `CONFIRMED: rwi360x64ok - 360极速浏览器X 23.1`（截图 `07`）；独立回环 HTTP Server 收到 `POST /submit` 落盘证据：`{"nonce":"rwi360x64ok","checked":true,"scrollTop":400,"ua":"...Chrome/132.0.0.0..."}`（**100% 匹配**）。
- **实机洞察**：即便显式传入 `--force-renderer-accessibility`，`360极速浏览器X` 定制皮肤仍向 UIA 暴露 **`0`** 个 DOM 控件；RWI 依托视觉坐标投影（`view_id`）+ 物理输入通道与前台 fail-closed 护栏顺利完成了全链路闭环。

### 操作链 2：`WinRAR`（`WinRAR.exe`）评估弹窗后台消除 + 三标签 `#32770` 模态解压 + 独立磁盘 SHA-256 Oracle

- **隔离环境**：在 `%TEMP%\rwi-v3\winrar-work\test-bundle.zip` 构造隔离压缩包，内置 `rwi-winrar-payload.txt`（`104 B`，预期 SHA-256 `50c8bcce81bb47f81dd5de11fe447e5ea6da51efb2bfcf3712a20a4415c5db8f`）。
- **操作链路与实测耗时**：
  1. **后台零抢焦点消除评估弹窗**：WinRAR 启动时弹出附属模态框 `RarReminder`（`hwnd:80ef0`）阻塞主窗口，RWI 通过后台 `UIAInvoke("Close")` 静默关闭（**`690.4 ms`**，`fg_unchanged: true`，**`0` 抢焦点**）。
  2. **后台绑定与 UIA 观测**：后台 `attach_window`（**`33.5 ms`**）+ `snapshot`（**`647.1 ms`**，`fg_unchanged: true`，**`0` 抢焦点**），观测到 `35` 个原生 UIA 控件并确认压缩包条目 `rwi-winrar-payload.txt` 可见（截图 `08`）。
  3. **唤起并锚定三标签中文模态框**：`bring_to_front`（**`831.5 ms`**）+ `alt+e`（**`97.5 ms`**）唤起 WinRAR 复杂三标签（`常规`/`高级`/`选项`）`#32770` 模态对话框 `解压路径和选项`（`hwnd:100ef4`），`snapshot` 耗时 **`705.5 ms`**，枚举 **`40`** 个 UIA 控件（截图 `09`）。
  4. **目标路径注入与触发解压**：对 `UIAEdit "目标路径(如果不存在将被创建)(P)"` 执行 `computer.set_text` 写入隔离解压目录（**`537.4 ms`**，`value_readback: observed_ax_replacement`），再通过 `UIAInvoke("OK")` 触发解压（**`826.0 ms`**，`dispatch: "returned"`），测后观测耗时 **`910.9 ms`**（截图 `10`）。
  5. **独立磁盘文件系统 Oracle**：实机读取 `%TEMP%\rwi-v3\winrar-work\extracted\rwi-winrar-payload.txt`——`exists: true`、`bytes: 104`、SHA-256 `50c8bcce81bb47f81dd5de11fe447e5ea6da51efb2bfcf3712a20a4415c5db8f`（**字节级 100% 一致**）。

### 测后清理与隔离复核
- Windows 侧已停止 `360ChromeX.exe`、`WinRAR.exe`、`sandbox_server.mjs` 并删除 `%TEMP%\rwi-v3`（`cleanup_ok: true`）；
- Mac 侧已停止全部临时 `diag_srv.py` 与 `lan_relay.py`（`ps` 验证 `0` 残留）；
- Mac `~/Library/Application Support/RealWorldInteraction/client-v1/profile.json` 中 `mac-host` 与 `win11-vm` 经脚本比对与备份文件 **字节级完全一致**；全程 **`0`** 次微信/企业微信交互。

---

## 六、时间序脱敏实机截图索引（仅保留本机验收目录，不入 Git）

所有截图均已按降本防膨胀规范缩放到 `<=1280px` JPEG（q=70），并经 `PIL.Image.verify()` + `load()`（`LOAD_TRUNCATED_IMAGES=False`）10/10 完整解码校验，保存在 `outputs/validation/rwi-win-phys-x64-lan-acceptance/screenshots/`：

| 序号 | 文件名 | 尺寸 / 体积 | 验收阶段与画面说明 |
|---|---|---|---|
| 01 | `screenshots/01-bg-notepad-occluded.jpg` | `1280×701` · 125 KB | 阶段二：后台 `attach_window` 观测被 Calculator 遮挡的 120 行 Notepad（完整无遮挡残影，前台保持 Calculator） |
| 02 | `screenshots/02-bg-notepad-after-uiascroll.jpg` | `1280×701` · 129 KB | 阶段二：对被遮挡 Notepad 执行后台 `UIAScroll`（`892.0 ms`，0 抢焦点）后的滚动位置实拍 |
| 03 | `screenshots/03-bg-notepad-after-set-text.jpg` | `1280×701` · 30 KB | 阶段二：对被遮挡 Notepad 执行后台 `set_text` 写入 97B 中英混合文本（`550.8 ms`，双次 SHA-256 一致，0 抢焦点）后的实拍 |
| 04 | `screenshots/04-bg-calc-5754.jpg` | `402×667` · 20 KB | 阶段二：对被遮挡 Calculator 后台 8 步 `UIAInvoke` 计算 `137 × 42` 后的实拍（显示 `5,754`，前台保持 `WindowsTerminal`） |
| 05 | `screenshots/05-mac-observing-win-harnesses-bidir.jpg` | `1280×657` · 129 KB | 阶段三/四：Mac 端经 RWI 观测实体 Windows 终端完成多 Harness 反向控 Mac 与双向并发测验后的实拍 |
| 06 | `screenshots/06-chain1-360chromex-before.jpg` | `1280×840` · 66 KB | 阶段五·链 1：`360极速浏览器X 23.1` 消除翻译气泡后加载隔离沙箱页基线画面（0 UIA 控件，视觉模式锚定） |
| 07 | `screenshots/07-chain1-360chromex-after-submit.jpg` | `1280×840` · 67 KB | 阶段五·链 1：`360极速浏览器X 23.1` 滚轮滚动 + 原生键入 `rwi360x64ok` + 勾选提交后的成功确认画面（HTTP Oracle 实证） |
| 08 | `screenshots/08-chain2-winrar-before.jpg` | `1280×821` · 49 KB | 阶段五·链 2：`WinRAR` 后台零抢焦点关闭 `RarReminder` 评估弹窗并后台观测 `test-bundle.zip` 压缩包内容（35 UIA 控件） |
| 09 | `screenshots/09-chain2-winrar-extract-dialog.jpg` | `619×580` · 61 KB | 阶段五·链 2：`WinRAR` `alt+e` 唤起并锚定三标签 `#32770` 中文模态框 `解压路径和选项`（40 UIA 控件） |
| 10 | `screenshots/10-chain2-winrar-after.jpg` | `1280×821` · 53 KB | 阶段五·链 2：`WinRAR` 完成 `set_text` 路径注入与 `UIAInvoke(OK)` 解压后的主界面复核画面（磁盘 SHA-256 100% 匹配） |

完整脱敏结构化数据见同目录 [`metrics.json`](./metrics.json)。

## 七、本轮续验范围与环境状态（与既有 E2E 证据分开）

2026-12-11 03:25（Asia/Singapore）对实体目标 win-phys-x64 执行只读 computer.targets 能力核对：设备/服务为 available / healthy，平台 windows、执行架构 x86_64；但 computer.launch_application 虽已实现，当前不可用，精确原因为 application_policy_not_configured；输入能力 input=false、input_grant=null，且未选定窗口（window_selected=false）。因此本轮未尝试安装、启动应用或执行 GUI 输入，状态记为 SKIPPED_ENV（环境策略/授权缺失，不是应用测试失败）。没有据此声称本轮安装或 GUI PASS。

本报告第五节的 360ChromeX 与 WinRAR 两条多步 E2E、独立 Oracle 与第六节 10 张截图属于此前已完成的验收运行记录，并非本轮新执行；本轮重新打开报告与 metrics，并对截图 01–10 逐张复核：10/10 JPEG 完整解码、均不超过 1280px，画面与索引说明一致。
