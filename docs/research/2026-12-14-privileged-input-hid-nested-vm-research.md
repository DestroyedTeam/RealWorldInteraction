# Real World Interaction (RWI) 专项技术调研报告：高权限弹窗输入拦截、虚拟/硬件 HID 与嵌套虚拟机（“套娃”）通用操控架构

- **文档编号**：`RWI-RES-20261214-PRIVILEGED-HID-NESTED-VM`
- **日期**：2026-12-14
- **研究范围**：严格只读 RWI 仓库代码 + 官方文档 / 一手技术来源实证调研（零代码改动、零触碰实机 GUI/VM/微信）
- **用户架构拍板结论（2026-12-14 · 已定调）**：
  - **正式关闭 / 搁置硬件 `KVM-over-IP` 与外置硬件 HID 路线（`SHELVED / CLOSED`）**：鉴于单口单屏、物理接线、无直接中文注入、独占桌面等现实局限，**下个大版本不走硬件 KVM 方案**（本报告第五章仅作为技术可行性档案留存备查）。
  - **确立 100% 纯软件优先的嵌套 VM / 远控操控总路线（供下个大版本直接开工）**：
    1. **宿主机直管虚拟机（如 Mac → RWI Agent → Windows 里的 VMware Workstation）**：走 **纯软件 Hypervisor 原生控制台（VMware 内置 VNC/RFB + 客体开机后可选 RDP / `vmrun`；QEMU QMP；Hyper-V WMI）**，免每层装 Guest Agent，彻底绕开 `MKSEmbedded` (`System IL`) 的 UIPI 拦截。
    2. **Windows 内再远控其他黑盒机器/虚拟机（无法开 VNC/RDP 或不可装 Agent）**：走 **纯软件「本地轻量视觉感知 / 空间伪树（Track 2）」+ 宿主机软件输入增强（`KEYEVENTF_SCANCODE` / 相对鼠标；极端高权限弹窗按需评估显式授权的软件提权路径）**，全栈零额外硬件。
- **核心议题**：
  1. **高墙一（高权限弹窗与合成输入拒止）**：Windows UIPI / UAC Secure Desktop（`Winlogon`）/ 2026 `KB5080542` 凭据硬化 / 反作弊 `LLMHF_INJECTED` 过滤，以及 macOS TCC / `SecurityAgent` / `SecureInput` / 锁屏的底层机制；能否通过虚拟 HID（驱动/内核）、蓝牙 HID 或硬件 USB HID 破解，以及各方案的真实工程坑。
  2. **高墙二（嵌套虚拟机 / 模拟器输入劫持“套娃”）**：Mac → Windows 物理机 → VMware Workstation（及 QEMU / Hyper-V / VirtualBox / Parallels / Android Emulator）等深层嵌套场景下合成输入失效的根本原因，以及**无需在每一层嵌套客体机内安装 `rwi-agent`** 的三层通用解法。

---

## 执行摘要（TL;DR）

1. **RWI 现状基线**：当前 RWI 严格遵守 **ADR 0002**“安全失败闭环（fail-closed）、绝不暗中提权、绝不伪造语义”的原则。
   - **Windows 端**：在 `SendInput` 前强制执行 UIPI 完整性校验（`uipi_integrity_mismatch`），显式拒绝 Session 0 / 锁屏 / `Winlogon` 安全桌面（`inactive_or_locked_desktop`）；键盘文本走 `KEYEVENTF_UNICODE`（`VK_PACKET`），快捷键未置 `KEYEVENTF_SCANCODE`，鼠标恒走绝对虚拟桌面坐标（`MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`）。
   - **macOS 端**：在键盘派发前强制校验 `IsSecureEventInputEnabled()`（`secure_event_input_active`）和 `CGSSessionScreenIsLocked`（`desktop_locked`），并已建有跨屏 `desktop_system_modals` 雷达与 macOS 27.3+ Split TCC 检测。
2. **关于 VMware Workstation 输入失效的“决定性真相”（2026-12 Broadcom 官方确认）**：
   - VMware 主窗 `vmware.exe`（`VMUIFrame`）运行在 **Medium IL (`0x2000`)**，但嵌入虚拟机画面子窗 `MKSEmbedded`（`MKSWindow#0`）由 `vmware-authd.exe` 拉起的 `vmware-vmx.exe` 拥有，运行在 **System IL (`0x4000`)**！
   - 因此，**哪怕将 `rwi-agent` 以管理员（High IL `0x3000`）或 `uiAccess="true"` 运行，Windows UIPI 仍会静默丢弃发往 `MKSEmbedded` 的全部 `SendInput` / `SetCursorPos`！** 外加 VMware 抓取 Raw Input（`RIDEV_NOLEGACY`）、不吃 `VK_PACKET`、无 Guest Tools 时吃相对位移。Broadcom VMware 输入团队工程师（2026-12-01）明确回复：**宿主机常规 GUI 合成输入不受支持，官方推荐走 VM 内置 VNC 或 Guest 侧自动化。**
3. **关于“软件模拟虚拟 HID / 蓝牙 HID / 硬件 USB HID”的硬核结论**：
   - **Windows `uiAccess="true"`**：仅能跨越同桌面（`WinSta0\Default`）到 High IL 管理员窗，**到不了 `Winlogon`（UAC/锁屏），也到不了 `vmware-vmx.exe`（System IL），且仍带 `LLKHF_INJECTED` 标记**。
   - **Windows `LocalSystem` 服务 + 交互会话 Helper（TeamViewer/AnyDesk/RustDesk/Sunshine 路线）**：唯一能穿透 `Winlogon` 与 `MKSEmbedded` 的纯软件方案，但必须采用**双进程架构**（WGC 抓屏在 `LocalSystem` 下报 `0x80070424` 失效，必须用户态 WGC + `SYSTEM` 态 GDI/DDA + `SendInput`），且 **2026-01 微软 `KB5080542`（`CVE-2026-20824`）** 已对凭据框合成输入发出长期收紧警告，权限暴露面极大，仅宜作为“默认关闭、显式授权”的高阶可选组件。
   - **Windows 内核虚拟 HID（VHF / KMDF）**：能消除 `LLKHF_INJECTED`/`LLMHF_INJECTED` 并进入 `kbdhid`/`mouhid` 内核栈，但 **Win11 Secure Boot + HVCI 强制要求 EV 代码签名证书 + Microsoft Partner Center Attestation/WHQL 签名**；第三方驱动 **Interception 被 Vanguard/EAC/BattlEye 拦截**、**ViGEmBus 已于 2023 底正式 EOL 归档且仅支持手柄**，全部**不推荐**。
   - **macOS DriverKit 虚拟 HID（Karabiner 路线）**：可穿透 `SecureInput`、锁屏和 `SecurityAgent` 密码框，但强依赖 Apple 人工审批的受限 Entitlement（`com.apple.developer.hid.virtual.device` + DriverKit 全家桶）、公证（Notarization）、用户手动批准系统扩展及 `root` 守护进程，且无法伪造 Touch ID。
   - **Mac 蓝牙直连模拟 BLE HID（HOGP）**：Apple CoreBluetooth 官方禁止 `0x1812`（`CBError Code 8`），虽然用 128-bit 完整 UUID `00001812-0000-1000-8000-00805F9B34FB` 存在非公开绕过，但属于**随时可被 macOS 更新封堵的未文档化行为**，且对 Windows 配对/休眠重连极不稳定、无法用于 BIOS/锁屏前阶段，**严禁用于生产**。
   - **真正的“零代理通用核武器”**：
     - **纯输入硬件桥（￥15–60）**：**WCH CH9329**（串口转标准 USB 键鼠芯片）或 **ESP32-S3 / RP2040 / RPi Zero 2 W USB OTG**。插在目标机上即被识别为 100% 物理 USB 键鼠，零驱动、零 `LLMHF_INJECTED`，通吃 BIOS、UAC、macOS 锁屏/TCC 与 VMware！
     - **全功能带外 KVM-over-IP（$39–$275）**：**GL.iNet Comet (`GL-RM1`, ~$99, 4K@30 H.264 ~54ms)**、**JetKVM (~$103 / Mini ~$39, 1080p@60 H.264/H.265 ~60ms, 全栈开源)**、**PiKVM V4 Mini (~$275, 企业级 `kvmd` API)** 或 **Sipeed NanoKVM (~$25–$79, 需升级固件修复历史漏洞并隔离 VLAN)**。
     - **与 Track 2（本地视觉感知 / 伪 UI 树）的王炸组合**：`KVM-over-IP 硬件盒（HDMI 帧缓冲 + 物理 USB HID） + Host 侧本地视觉伪树` = **100% 零代理、跨 OS、不可阻断、无视任意层“套娃”与保密机零安装限制的终极通用 RWI 端点！**
4. **嵌套 VM（“套娃”）的推荐 RWI 三层组合拳**：
   - **第一优先级（软件零 Guest Agent）**：依托 **ADR 0002 可插拔 Device Provider**，直接对接 Hypervisor 原生带外控制台——**VMware 内置 VNC (`RemoteDisplay.vnc.*`) + `vmrun`/`vmrest`**、**QEMU QMP (`input-send-event` + `screendump`)**、**Hyper-V WMI (`Msvm_Keyboard`/`Msvm_SyntheticMouse`)**、**VirtualBox (`VBoxManage` + COM)**、**Parallels (`prlctl`)**、**Android (`scrcpy --keyboard=uhid/--otg`)**。无需在 Guest 装任何 Agent，不抢宿主机焦点，BIOS/UEFI/安装期即可操控！
   - **第二优先级（物理全栈通吃）**：为物理被控主机/保密机/多层异构套娃接入 **KVM-over-IP（`kvm_hid` Provider）** 或 **CH9329 USB HID 桥**。
   - **第三优先级（宿主机输入保真度补齐）**：为 `rwi-windows` 补充可选 `KEYEVENTF_SCANCODE`（含完整 `0xE0` 扩展键）与相对鼠标位移模式，提升对同 IL 游戏/终端/轻量模拟器的兼容性。

---

## 第一章：RWI 代码库现状基线审计（Ground Truth）

以下事实均直接核验自 仓库根目录 只读源码，精确到文件路径与行号。

### 1.1 Windows 侧现状（`crates/rwi-windows/src/`）

| 能力/防护面 | 代码位置 | 当前精确实现行为 | 遇到高权限/套娃时的表现 |
|---|---|---|---|
| **完整性级别 & UIPI 模型** | `crates/rwi-windows/src/integrity_policy.rs:5-11, 56-78` | 定义 `INTEGRITY_LOW (0x1000)` 到 `INTEGRITY_PROTECTED (0x5000)`；`uipi_blocks()` 准确建模：**无 `uiAccess` 时 `target_rid > agent_rid` 阻断；有 `uiAccess` 时仅放行至 `< INTEGRITY_SYSTEM (0x4000)`**。`OpenProcess`/`OpenProcessToken` 遇 `ERROR_ACCESS_DENIED (5 / 0x80070005)` 且自身 `< SYSTEM` 时 fail-closed 推断 `uipi_blocked = Some(true)`。 | 对管理员窗（High `0x3000`）和 VMware MKS 窗（`vmware-vmx.exe`，System `0x4000`）均会精确拦截，不盲发输入。 |
| **派发前 UIPI 硬门禁** | `crates/rwi-windows/src/desktop/integrity.rs:18-75, 187-270`<br>`crates/rwi-windows/src/input.rs:82` | 读取 `TokenElevation`、`TokenUIAccess`、`TokenIntegrityLevel`；`input::dispatch()` 第 82 行在发送任何 `SendInput` 前调用 `require_uipi_compatible(window.pid)?`，不匹配直接返回 `uipi_integrity_mismatch`。 | 避免了“静默吞键”，但当前没有高权限/硬件替代通道，只能升级交由人工处理。 |
| **安全桌面 / Session 0 守卫** | `crates/rwi-windows/src/desktop.rs:1, 165-208` | 模块声明 `"Never switches desktops"`；`desktop::identity()` 检查 `sid == 0`、`info.SessionState != WTSActive`、`info.SessionFlags != WTS_SESSIONSTATE_UNLOCK`、`station != "WinSta0"`、`desk != input_name`（通过 `OpenInputDesktop` 比对）。 | 一旦系统切至 `WinSta0\Winlogon`（UAC、锁屏、`Ctrl+Alt+Del`），立刻返回 `inactive_or_locked_desktop`；绝不静默切换桌面。 |
| **系统安全弹窗雷达** | `crates/rwi-windows/src/popup_policy.rs:93-143`<br>`crates/rwi-windows/src/system_modal_policy.rs:101-238` | `desktop_system_modals` 识别 `ConsentUI`、`SecureDesktop`、`Credential Dialog Xaml Host`、`Shell_SystemDialog` 及 `consent.exe`/`credentialuibroker.exe`/`smartscreen.exe`/`lockapp.exe`/`logonui.exe` 等，分类为 `protected_security_modal`（`escalate_to_human_and_wait`）与 `elevated_uipi_modal`（`escalate_to_human_or_run_elevated`）。 | 具备高精度的检测与分级能力，但对“用户已授权需要远程自动化通过”的场景缺乏合法执行通道。 |
| **键盘注入方式** | `crates/rwi-windows/src/input.rs:415-446`<br>`crates/rwi-windows/src/input_plan/keyboard.rs:103-116` | ① 文本输入使用 `KEYEVENTF_UNICODE`（`wVk=0, wScan=utf16` → 注入 `VK_PACKET`）；<br>② 快捷键/单键使用 `wVk` + `MapVirtualKeyW(vk, MAPVK_VK_TO_VSC)`，**未设置 `KEYEVENTF_SCANCODE` (`0x0008`)**，且 `KEYEVENTF_EXTENDEDKEY` 仅覆盖 11 个键（`0x21..0x28, 0x2d, 0x2e, 0x5b`，缺少右 Ctrl/右 Alt/小键盘 Enter 等）；<br>③ 显式拒绝 `Ctrl+Alt+Delete` 与 `Win+L`（`unsupported_chord`）。 | 依赖硬件扫描码的虚拟机控制台、DirectInput/Raw Input 应用会忽略 `VK_PACKET` 和缺少 `KEYEVENTF_SCANCODE` 的事件。 |
| **鼠标注入方式** | `crates/rwi-windows/src/input.rs:447-479` | `move_to()` 恒定发送 `MOUSEEVENTF_MOVE \| MOUSEEVENTF_ABSOLUTE \| MOUSEEVENTF_VIRTUALDESK`（归一化到 `0..65535` 虚拟桌面坐标）。 | 在抓取鼠标且无绝对指针（USB Tablet/Guest Tools）的虚拟机、3D/FPS 画面或远程控制台内，绝对坐标会被忽略或导致光标锁死在角落。 |

### 1.2 macOS 侧现状（`crates/rwi-macos/src/`）

| 能力/防护面 | 代码位置 | 当前精确实现行为 | 遇到高权限/受保护界面时的表现 |
|---|---|---|---|
| **锁屏检测** | `crates/rwi-macos/src/session.rs:69-83, 199-202` | 通过 `CGSessionCopyCurrentDictionary()` 读取 `CGSSessionScreenIsLocked`，锁定时 fail-closed 返回 `desktop_locked`（`"unattended unlock is unsupported"`）。 | 锁屏后无法通过 `CGEvent` 唤醒或输入密码。 |
| **Secure Event Input 检测** | `crates/rwi-macos/src/session.rs:225-239`<br>`crates/rwi-macos/src/native/input.rs:180-182`<br>`crates/rwi-macos/src/native/hotkey.rs:110` | 每次键盘事件派发前调用 `IsSecureEventInputEnabled()`，开启时直接返回 `secure_event_input_active`，阻止向密码框、Terminal Secure Keyboard Entry、1Password/Keychain 静默丢键。 | 诚实报错而非假装成功；但 `CGEvent` 本身在 OS 层就无法向 SecureInput 进程注入键盘。 |
| **TCC 与 macOS 27.3+ Split TCC** | `crates/rwi-macos/src/session.rs:264-309` | 探测 `AXIsProcessTrusted`、`CGPreflightScreenCaptureAccess`、`CGPreflightPostEventAccess`、`CGPreflightListenEventAccess`，并已识别 macOS 27.3+ 的 `System & App Protection Override` 逐应用权限模型。 | 即使全局 TCC 已授，系统安全弹窗或被单独限制的 App 仍可能拦截合成输入。 |
| **OS 安全模态弹窗雷达** | `crates/rwi-macos/src/native/occlusion/desktop_modals.rs:46-84, 155-168` | 识别 `SecurityAgent`、`AuthorizationHost`、`CoreAuthUI`、`universalAccessAuthWarn`、`LocalAuthenticationRemoteUI`、`TCC`、`CoreServicesUIAgent`；对非控制台 UID（如 UID 92 `_securityagent`）合规脱敏标题并标记 `ProtectedSecurityModal`。 | 可发现弹窗并上报人类，但合成 `CGEvent` 无法点击/输入这些受保护窗。 |
| **事件投递路径** | `crates/rwi-macos/src/native/keyboard.rs:4-42, 191-205`<br>`crates/rwi-macos/src/native/input.rs:224-225` | 后台窗口默认 `CGEventPostToPid`（不更新全局键鼠状态）；前台点击/拖拽通过 opt-in `ForegroundSystem` 走 `CGEventPost(HID)`（PR #49/#55）；显式拒止 `Cmd+Opt+Esc`、`Cmd+Ctrl+Q`、`Cmd+Shift+Q`。 | 均属于 WindowServer 合成事件（携带源 PID / synthetic 标志），被 `SecurityAgent`、锁屏和部分 TCC 弹窗丢弃。 |

### 1.3 ADR 0002 架构基线约束（`docs/adr/0002-headless-control-infrastructure-review.md`）

- **安全边界归位（第 21 行）**：*“本评审的关键结论不是‘取消安全检查’，而是：将安全检查放回正确的层次和影响范围。”*
- **嵌套 VM/RDP 诚实边界（第 89 行）**：*“宿主远程桌面窗口与客体原生桌面是两个不同 target。没有 guest agent 时，只能声明操作宿主的远程画面，不能伪称取得 guest 原生窗口树和坐标。”*
- **可插拔设备与五维能力模型（第 109–130 行 & `crates/rwi-core/src/device.rs:43-59`）**：`DeviceInfo { device_id, instance, platform, availability, capabilities, native_context }` 与 `Capability { id, implemented, available, authorized, reason }` 天然支持非传统桌面 OS 的新设备类型（如硬件 KVM、Hypervisor 控制台）作为一等公民接入，只要**诚实披露能力边界、保留单写租约、保留防重放账本、保留 `goal_verified=false` 后验语义**。

---

## 第二章：高墙一（Windows）——高权限弹窗、2026 安全硬化与虚拟 HID 深度剖析

### 2.1 Windows 拦截合成输入的四道硬墙

1. **UIPI（User Interface Privilege Isolation）**：Microsoft Learn《[SendInput function](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)》明确规定：`SendInput` 只能向**等于或低于自身完整性级别（IL）**的窗口注入输入；被 UIPI 拦截时，**`SendInput` 的返回值和 `GetLastError()` 都不会告诉你是因为 UIPI 被拦**（静默丢弃）。
2. **Secure Desktop 隔离（`WinSta0\Winlogon`）**：Microsoft Learn《[Desktops](https://learn.microsoft.com/en-us/windows/win32/winstation/desktops)》说明，交互式窗口站 `WinSta0` 下默认有三个桌面：`Default`、`ScreenSaver`、`Winlogon`。触发 UAC、锁屏或 `Ctrl+Alt+Del` 时，系统切换到 `Winlogon` 桌面，其安全描述符（DACL）**仅允许 `LocalSystem` 等极少数系统账户访问**；普通用户进程（包括 High IL 管理员和 `uiAccess="true"`）既无法截屏，也无法 `OpenInputDesktop` / `SendInput`。
3. **注入标记与 Raw Input 源检查（`LLKHF_INJECTED` / `LLMHF_INJECTED` / `hDevice == NULL`）**：
   - Microsoft Learn《[KBDLLHOOKSTRUCT](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-kbdllhookstruct)》与《[MSLLHOOKSTRUCT](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-msllhookstruct)》：所有通过 `SendInput` 产生的事件都会被内核强制打上 `LLKHF_INJECTED (0x10)` / `LLMHF_INJECTED (0x01)`（以及跨低完整性时的 `*_LOWER_IL_INJECTED (0x02)`）。
   - 同时，在 Raw Input（`WM_INPUT`）中，`SendInput` 产生的事件其 `RAWINPUTHEADER.hDevice` 为 **`NULL`**（而非真实的物理/HID 设备句柄），安全软件、银行控件、反作弊与部分虚拟机引擎可直接据此丢弃合成输入。
4. **【2026 最新重磅收紧】微软 `KB5080542`（`CVE-2026-20824`，2026-01-13 发布）**：
   - 官方公告《[New behavior restricting certain applications to autofill credentials introduced by the Windows January 2026 security update](https://support.microsoft.com/en-us/servicing/os/windows/docs/2026/01/new-behavior-restricting-certain-applications-to-autofill-credentials-introduced-by-the-windows-janu)》（覆盖 Windows 10/11 23H2–26H2 及 Server 2016–2025）：Windows 身份验证/凭据对话框现在**只接受受信任的本地输入源**（物理键盘、具备 `UIAccess` 的受信任辅助功能应用、或提权管理员应用）；远程桌面/屏幕共享/自动化工具的虚拟键盘注入会被凭据界面忽略。微软明确将“以管理员运行”标注为**仅限临时缓解**，并建议长期放弃向凭据界面模拟按键。

### 2.2 方案分层深挖：Tier A / Tier B / Tier C

#### Software Tier A：`uiAccess="true"` + Authenticode 签名 + `%ProgramFiles%`

- **官方条件**（Microsoft Learn《[Security Considerations for Assistive Technologies](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-securityoverview)》）：
  1. Manifest 声明 `<requestedExecutionLevel level="asInvoker|highestAvailable" uiAccess="true" />`；
  2. 二进制文件必须使用系统信任的 **Authenticode 代码签名证书**签名（自签证书必须导入本机 `Trusted Root` + `Trusted Publishers`）；
  3. 必须安装在受 UAC 保护的目录（如 `C:\Program Files\` 或 `%SystemRoot%\System32\`）。
- **权限陷阱（很多人踩坑）**：
  - 官方文档明确指出：**非管理员组用户启动 `uiAccess="true"` 进程，仅获得 `Medium+` (`0x2100`) IL，依然无法操作 High IL (`0x3000`) 管理员窗口！** 只有管理员组成员启动时才获得 High IL 交互能力。
- **能解锁什么**：可从非提权（但位于管理员组）进程向同桌面（`WinSta0\Default`）上的 High IL 管理员窗（任务管理器、管理员终端、提权安装器）执行 UIA 读取与 `SendInput`，且能置顶于系统 UI 之上。
- **仍然打不开的墙**：
  1. **无法进入 `WinSta0\Winlogon` 安全桌面**（UAC 弹窗、锁屏、`Ctrl+Alt+Del`）：微软明确写出 *“None of the previously listed scenarios provide access to UI running under the system IL. In this case, setting UIAccess has no effect.”*
  2. **无法穿透 `vmware-vmx.exe`（System IL `0x4000`）**：见第四章。
  3. **仍携带 `LLKHF_INJECTED` / `LLMHF_INJECTED`**：无法绕过反作弊或检查 `hDevice == NULL` 的保护控件。

#### Software Tier B：`LocalSystem` 服务（Session 0）+ 交互会话 `SYSTEM` Helper（AnyDesk / TeamViewer / RustDesk / Sunshine 模式）

这是当前商业与开源远控软件在 Windows 上操控 UAC、锁屏与高权限窗口的**唯一纯软件成熟路径**（参考 Microsoft Q&A [6079966](https://learn.microsoft.com/en-us/answers/questions/6079966/supported-windows-11-integration-for-remote-assist) / [6092977](https://learn.microsoft.com/en-nz/answers/questions/6092977/supported-api-for-remote-interaction-with-windows)、`rustdesk/rustdesk` `windows.rs`、`punktfunk/docs/windows-secure-desktop.md`、`readori/RemoHop` `unattended.go`、`ET Ducky Security`）：

1. **核心机制**：
   - Windows 服务以 **`LocalSystem`（`0x4000`）** 常驻 Session 0（无桌面），不直接做 GUI 操作（符合 Microsoft《[Interactive Services](https://learn.microsoft.com/en-us/windows/win32/services/interactive-services)》）。
   - 当活动控制台会话（`WTSGetActiveConsoleSessionId()`）存在时，服务复制自身 `SYSTEM` 主令牌（`DuplicateTokenEx`），调用 `SetTokenInformation(TokenSessionId)` 将令牌重定向到目标交互会话 ID，再用 **`CreateProcessAsUserW`** 启动独立无窗口 Helper 进程（`lpDesktop = "winsta0\\winlogon"` 或 `"winsta0\\default"`）。
   - Helper 在输入线程中采用 **Sunshine 延迟切换模型**：平时绑定当前桌面；当 `SendInput` 返回 `0`（桌面刚切入 `Winlogon` 或切回 `Default`）时，调用 **`OpenInputDesktop` + `SetThreadDesktop`** 切到当前输入桌面并单次重试（注意：RWI 严禁盲目重放不确定输入，必须先检测桌面切换再决定是否派发）。
   - 若需触发 `Ctrl+Alt+Del`，由 Session 0 服务本身（**不可在模拟用户令牌时调用**）调用 **`SendSAS(FALSE)`**，前提是注册表 `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System\SoftwareSASGeneration` 为 `1`（Services）或 `3`（Both）。
2. **血泪工程坑——必须采用双进程抓屏架构**：
   - 经实机验证（`punktfunk/docs/windows-secure-desktop.md`）：**Windows Graphics Capture (`WGC`, `CreateForMonitor`) 在 `LocalSystem` 下无法激活（返回 `0x80070424`）**，即使线程调用 `ImpersonateLoggedOnUser` 依然失败！
   - 而 Secure Desktop（`Winlogon`）的画面捕获（GDI `BitBlt` / DXGI DDA）和 `SendInput` 又必须 `LocalSystem`。因此，完整支持必须拆成：**用户会话 Helper（WGC + UIA） + `SYSTEM` 会话 Helper（仅在安全桌面/System IL 场景按需接管 GDI/DDA + `SendInput`）**，两者通过严格限制仅 `LocalSystem` ACL 的随机命名管道 + PID 校验通信。
3. **仍然存在的硬限制与安全红线**：
   - 仍走 `SendInput`，因此 **仍带 `LLKHF_INJECTED`/`LLMHF_INJECTED` 且 `WM_INPUT.hDevice == NULL`**，无法对抗反作弊或部分网银/安全控件。
   - 2026 `KB5080542` 后，微软在 Q&A [6092977](https://learn.microsoft.com/en-nz/answers/questions/6092977/supported-api-for-remote-interaction-with-windows) 中明确声明：**微软不提供官方认证背书，长期不鼓励向凭据 UI 注入键盘事件**（未来补丁随时可能进一步收紧）。
   - **安全风险极高**：一个接收远端输入的 `SYSTEM` 进程本质上等同于全机最高控制权。按 **ADR 0002**，若未来在 RWI 中提供此能力，**绝不能默认开启**，必须像 ET Ducky 一样采用“双开关默认关闭 + 管理员本地显式启用 + 逐次步进确认 + 独立审计日志 + 物理急停”。

#### Kernel Virtual HID Tier C：Windows Virtual HID Framework (`VHF` / `Vhf.sys`) 与第三方驱动审计

1. **VHF（KMDF）vs UMDF2 HID Minidriver**：
   - 根据 Microsoft Learn《[Write a HID Source Driver by Using Virtual HID Framework (VHF)](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/virtual-hid-framework--vhf-)》与《[Creating WDF HID Minidrivers](https://learn.microsoft.com/en-us/windows-hardware/drivers/wdf/creating-umdf-hid-minidrivers)》：
     - **VHF (`Vhf.sys`)**：微软内置下层过滤驱动，你的驱动作为 **KMDF/WDM 内核源驱动**链接 `Vhfkm.lib`，调用 `VhfCreate` 创建虚拟 HID 设备，通过 `VhfReadReportSubmit` 提交标准 HID 键鼠报文。微软文档明确注明：*“In this release, VHF supports a HID source driver only in kernel mode.”*
     - **UMDF2 HID Minidriver (`vhidmini2` + `MsHidUmdf.sys`)**：用户态驱动框架（减少蓝屏风险），但仍需 INF 安装为驱动包并经过签名策略校验。
2. **VHF 的真实能力边界**：
   - **能否消除 `LLKHF_INJECTED` / `LLMHF_INJECTED`？能！** HID 报文经由 `Vhf.sys` → `Hidclass.sys` → `kbdhid.sys` / `mouhid.sys` → `kbdclass.sys` / `mouclass.sys` → `win32k` Raw Input Thread（RIT）进入系统，**完全不触发用户态 `SendInput` 注入标志**，且 `WM_INPUT` 中的 `RAWINPUTHEADER.hDevice` 为真实有效的虚拟 HID 设备句柄（如 `Rubylight` 文档对比表所验证）。
   - **能否穿透 UAC Secure Desktop 与 VMware？** 在驱动/RIT 层，虚拟 HID 报文与真实键盘一样送往当前活动桌面（包括 `Winlogon`）及 `MKSEmbedded`。**但需注意两点**：① Microsoft Q&A [6092977](https://learn.microsoft.com/en-nz/answers/questions/6092977/supported-api-for-remote-interaction-with-windows)（2026-12-07）明确提醒，`KB5080542` 未承诺 Winlogon 永久信任 VHF 虚拟设备；② 单一 HID 绝对鼠标（`0..32767`）在**多显示器异构分辨率/负坐标布局下难以精确跨屏映射**（`Rubylight` 实测多屏绝对定位仍被迫回退 `SendInput`），且 HID 键盘无法直接输入任意 Unicode/中文字符（必须依赖目标端 IME 或剪贴板）。
3. **Windows 11 下部署内核驱动的残酷现实**（Microsoft Learn《[Driver Signing Policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-)》、《[Driver Signing Options](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings)》、《[Driver Code Signing Requirements](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs)》、《[Device Health Attestation / HVCI](https://learn.microsoft.com/en-us/windows/security/operating-system-security/system-security/protect-high-value-assets-by-controlling-the-health-of-windows-10-based-devices)》）：
   - 自 Win10 1607 起，在开启 **UEFI Secure Boot** 的零售 Windows 11 上，内核驱动必须由 **Microsoft Hardware Dev Center（Partner Center）** 签名才能加载（个人自签/交叉签名均被拒，除非关闭 Secure Boot 并开启测试模式——这会破坏生产机安全、触发 DRM/BitLocker/反作弊报错）。
   - 注册 Partner Center 硬件账户**强制要求持有有效 EV 代码签名证书**（需企业资质审核 + 硬件 HSM/USB Key，年费约 $300–$600）。
   - **Attestation Signing（证明签名）**：免 HLK 测试、可用于 Win10/11 桌面，但**不可发布零售 Windows Update**、非 Windows Certified，且必须满足 **HVCI（内存完整性）** 的严格代码合规要求（禁止 `W+X` 内核页、禁用非安全池分配）；**WHQL/HLK 认证**则需要搭建物理 HLK 测试集群。
   - **维护成本极高**：一个小 Bug 即可导致用户主机 BSOD，且任何内核输入驱动都会面临未来被 EDR/反作弊拉黑的合规风险。
4. **常见第三方驱动现状审计（全部不建议作为 RWI 生产输入后端）**：

| 第三方驱动 | 定位 | 2026 维护状态 | 反作弊 / 合规风险 | RWI 采纳建议 |
|---|---|---|---|---|
| **Interception** (`oblitum/Interception`) | 传统内核键鼠过滤驱动 | 多年停滞，仍存 Win11 兼容问题 | **极高**：Riot Vanguard 直接阻止游戏启动；Easy Anti-Cheat 长期拦截（GitHub Issue #202 持续至 2026-03 仍报 `"Please close Interception before starting the game"`）；BattlEye 封锁已知可滥用内核驱动。会污染用户整机游戏环境。 | **强烈否决** |
| **ViGEmBus** (`nefarius/ViGEmBus`) | 虚拟游戏手柄总线（Xbox 360 / DS4） | **已正式 EOL 归档（2023-12 退役，v1.22.0 `"It's dead, Jim"`）**，因 ViGEM GmbH 商标协议永久停更 | 仅模拟手柄而非键鼠；旧版自动更新器存在域名过期泄 IP 隐患。 | **强烈否决** |
| **HidHide** (`nefarius/HidHide`) | KMDF HID 设备隐藏防火墙 | 仍在 Nefarius 名下维护 | 它是**隐藏**物理设备以防双输入冲突的工具，**不能注入输入**。 | 非本问题解法 |
| **Parsec VDD** (`IddCx`) | 虚拟显示器驱动（最高 4K@240Hz） | 社区独立封装可用（v0.41/0.45） | 它是**虚拟显卡/显示器**驱动而非输入驱动，且需交互用户会话与定期心跳保活。仅适合搭配无头宿主机抓屏场景。 | 仅作无头显示辅助，非输入解法 |

---

## 第三章：高墙一（macOS）——虚拟 HID、DriverKit 与受保护弹窗的硬真相

### 3.1 macOS 虚拟 HID 的技术路径与 Apple 权限高墙

macOS 上存在两代官方虚拟 HID API：
1. **用户态 IOKit `IOHIDUserDevice` / macOS 15+ CoreHID `HIDVirtualDevice`**（Apple Developer Documentation《[HIDVirtualDevice](https://developer.apple.com/documentation/corehid/hidvirtualdevice)》）。
2. **DriverKit 系统扩展 `IOUserHIDDevice` / `IOUserHIDEventService`**（典型开源实现：[`pqrs-org/Karabiner-DriverKit-VirtualHIDDevice`](https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice)，支持至 macOS 26 Tahoe / macOS 27 Golden Gate）。

**源码级验证的硬门槛**（Apple OSS [`IOHIDFamily/IOHIDResourceUserClient.cpp`](https://github.com/apple-oss-distributions/IOHIDFamily/blob/02b1f53c/IOHIDFamily/IOHIDResourceUserClient.cpp)）：
- 创建虚拟 HID 设备必须拥有受限权限 **`com.apple.developer.hid.virtual.device`**。
- 该 Entitlement **不可自签**，必须向 Apple 提交 [System Extension / Virtual HID 专项申请表](https://developer.apple.com/contact/request/system-extension/) 获批后绑定到专属 Provisioning Profile；若普通开发者自行写入 entitlements 并签名，进程启动瞬间即被 AMFI 以 `SIGKILL (137)` / `AppleMobileFileIntegrityError Code=-413` 击杀。
- 走 DriverKit 方案还需同时获批 `com.apple.developer.driverkit`、`com.apple.developer.driverkit.family.hid.device`、`com.apple.developer.driverkit.family.hid.eventservice`、`com.apple.developer.driverkit.transport.hid` 与 **`com.apple.developer.driverkit.userclient-access`**，且在 SIP 开启的正常 Mac 上**必须通过 Apple Developer ID 签名与公证（Notarization）**，用户需手动在 *系统设置 → 登录项与扩展 → 驱动程序扩展* 批准。
- **权限隔离**：为防止恶意软件滥用，Karabiner 架构强制 `Karabiner-VirtualHIDDevice-Daemon` 以 **`root` 权限**运行，且控制套接字 `/Library/Application Support/org.pqrs/tmp/rootonly/karabiner_virtual_hid_device_service.sock` 仅允许 `root` 客户端写入（参见 [Karabiner Security 文档](https://karabiner-elements.pqrs.org/docs/help/advanced-topics/security/)）。

### 3.2 核心追问：就算上了 DriverKit 虚拟键盘，能绕过 macOS 的哪些墙？哪些依然不能？

| macOS 受保护界面 | 常规 `CGEventPost` | DriverKit 虚拟 HID（Karabiner 级） | 实证依据与限制说明 |
|---|---|---|---|
| **SecureInput（`EnableSecureEventInput`、密码框、Terminal 安全键盘输入）** | **被拦截 / 静默丢弃** | **✅ 可送达** | DriverKit 虚拟键盘位于 WindowServer 合成层之下，macOS 视同物理硬件（`kCGEventSourceUnixProcessID == 0`），经 `freddie.rs`、Karabiner 官方文档与 `drkostas/claude-human` 实测可穿过 SecureInput。 |
| **锁屏（`loginwindow`）** | **被拦截** | **✅ 可键入密码**（需 `root` + 屏幕唤醒） | `claude-human/unlock.py` 实测经 Karabiner 虚拟 HID 唤醒并输入登录密码解锁。但极具风险：若解锁瞬间窗口变化，后续按键会误发入前景应用。 |
| **`SecurityAgent` / `LocalAuthentication` 密码弹窗** | **被拦截** | **⚠️ 仅限密码回退路径，无法 Touch ID** | ① **Touch ID 永远无法由任何软硬件键盘绕过**（Secure Enclave 硬件生物特征）；② 必须先切到“使用密码”（如 Return），且需系统开启 **Full Keyboard Access** 才能用 `Tab` + `Space` 确认 OK 按钮；极易受 macOS 大版本焦点序变化破坏。 |
| **TCC / Gatekeeper / 系统扩展审批弹窗** | **被拦截**（WindowServer `CGXSenderCanSynthesizeEvents` 校验 `hid-control` 与发送者 PID） | **⚠️ 物理/DriverKit 级可触达，但存在“鸡生蛋”与合规红线** | ① 虚拟 HID 自身安装与激活时**必须人类手动审批**，且 `IOHIDDevice.cpp` 对虚拟键鼠同样标记 `kIOHIDRequiresTCCAuthorizationKey`；② macOS 27.3+ 引入 Split TCC（`System & App Protection Override`），自动越权点击 TCC “允许”违背 Apple 安全模型和 RWI ADR 0002 红线。 |
| **重编译导致 TCC 失效陷阱** | Ad-hoc 签名改 1 字节即改变 `CDHash`，TCC 静默失效 | 同上（必须固定 Developer ID 证书） | `HIDTouch` 与 RWI 实践均证实，必须用固定签名证书而非 ad-hoc `-` 签名，否则每次编译都需在系统设置中删除并重新授权。 |

---

## 第四章：高墙二——嵌套虚拟机 / 模拟器（“套娃”）的根因解剖与三层通用解法

### 4.1 深度复盘：为什么 VMware Workstation 会彻底吞掉 RWI 的合成输入？

根据 2026 年 11–12 月 Broadcom VMware 官方社区的两个重磅实测与官方回复（[VMware Workstation Pro 26.0.1 MKS console & System IL 实测](https://community.broadcom.com/vmware-cloud-foundation/question/synthetic-mouse-and-keyboard-input-fails-in-vmware-workstation-pro-26-0-1-mks-console-and-system-integrity-level) 与 [Remote desktop software unable to control VMware Workstation 对比贴](https://community.broadcom.com/vmware-cloud-foundation/discussion/vmware-workstation-remote-desktop-software-unable-to-control-guest-mouse-and-keyboard-while-teamviewer-anydesk-and-microsoft-rdp-work-correctly)），VMware Workstation 吞输入不是单一原因，而是 **4 重叠加壁垒**：

1. **【头号元凶 · 实测铁证】`MKSEmbedded` 嵌入式画面窗口运行在 `System IL (0x4000)`！**
   - 实测进程完整性级别：
     - `vmware.exe`（外层菜单/工具栏 `VMUIFrame`）：**Medium IL (`0x2000`)**
     - **`vmware-vmx.exe`（虚拟机画面子窗 `MKSEmbedded` / `MKSWindow#0`，由 `vmware-authd.exe` 启动）**：**System IL (`0x4000`)**！
   - 后果：哪怕 `rwi-agent` 以 **Administrator（High IL `0x3000`）** 或 **`uiAccess="true"`** 运行，只要鼠标移入 VM 画面区域，**Windows UIPI 就会静默拦截全部 `SendInput`**，且 `SetCursorPos` 直接返回 `FALSE`（`GetLastError() == 0`）！
   - 这也完美解释了为什么 **TeamViewer / AnyDesk**（通过 `LocalSystem` 服务驱动交互会话）和 **Microsoft RDP**（内核会话输入通道）能操控 VMware，而普通用户态甚至管理员态自动化工具全部失灵。
2. **Raw Input 劫持（`RIDEV_NOLEGACY`）与 `hDevice == NULL` 过滤**：
   - VMware 抓取控制台时注册 Windows Raw Input（`RegisterRawInputDevices` 配合 `RIDEV_NOLEGACY`）以截获 `Win` 键、`Alt+Tab` 和原始鼠标流。`SendInput` 产生的事件 `RAWINPUTHEADER.hDevice == NULL` 且带有 `LLKHF_INJECTED`，极易被 MKS 输入管线过滤或错乱。
3. **扫描码（Scancode）vs 虚拟键码 / `VK_PACKET` 冲突**：
   - RWI 当前在 `crates/rwi-windows/src/input.rs:415-446` 中，打字走 `KEYEVENTF_UNICODE`（生成 `VK_PACKET`，**无硬件扫描码**），虚拟机 PS/2 / USB 键盘仿真器无法将 `VK_PACKET` 翻译为客体机硬件按键；快捷键虽填了 `wScan`，却**未设置 `KEYEVENTF_SCANCODE` (`0x0008`)**，且扩展键列表不全。
4. **绝对坐标 vs 相对位移（Cursor Grab）冲突**：
   - RWI 当前在 `crates/rwi-windows/src/input.rs:462-479` 中，恒定使用 `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`。若 Guest 未装 VMware Tools（`vmusbmouse` 绝对指针过滤驱动）或处于 BIOS/Linux 安装器/全屏抓取态，虚拟机只消费**相对鼠标增量（relative delta）**；绝对坐标跳变会被忽略或把光标钉死在角落，且抓取后无法自动 `Ctrl+Alt` 释放。

> **Broadcom VMware 官方工程团队结论（Michael Banack，2026-12-01）**：
> *“No, conventional Windows GUI automation on the Host is not supported, and there are known issues trying to inject input into a VM console window. Our input team recommends using a VNC connection to the VM, or use in-Guest input injection/automation.”*

---

### 4.2 “套娃”通用操控三层架构（无需在每一层 Guest 安装 `rwi-agent`）

#### Layer 1：宿主机注入保真度补齐（低成本收益，解决非 System-IL 模拟器/终端/游戏）

针对不运行在 System IL、但依赖硬件扫描码或相对鼠标的宿主机窗口（如部分轻量模拟器、远程客户端、终端、3D 视口），可在 `crates/rwi-windows/src/input.rs` 增加显式 opt-in 投递模式：
- **硬件扫描码键盘模式**：启用 `KEYEVENTF_SCANCODE`（`wVk = 0`，`wScan = 完整 Set 1 扫描码`），补齐全部 `0xE0` `KEYEVENTF_EXTENDEDKEY`（含右 Ctrl、右 Alt、小键盘 Enter、方向/编辑/Win 键），并为 ASCII 文本提供“扫描码键入”选项替代 `KEYEVENTF_UNICODE`。
- **相对鼠标位移模式**：新增无 `MOUSEEVENTF_ABSOLUTE` 的相对增量（`dx, dy`）脉冲轨迹，适配无绝对指针设备的抓取窗口。
- **诚实边界**：Layer 1 **无法突破** VMware `MKSEmbedded` 的 System IL UIPI 墙，也不解决反作弊 `LLMHF_INJECTED` 检测。

#### Layer 2：Hypervisor 原生带外控制通道（软件最优解——零 Guest Agent、不抢焦点、BIOS 即可控！）

几乎所有主流 Hypervisor 与模拟器都内置了**宿主机直连虚拟硬件帧缓冲 + 虚拟键鼠控制器**的原生 API。只需宿主机侧具备访问权，**客体机内部零安装、零网络配置、零 Guest 账号**，且天然工作在 UEFI/BIOS、OS 安装器、蓝屏恢复、UAC 与锁屏界面，完全不抢占宿主机前台焦点！

| 虚拟化 / 模拟器平台 | 零 Guest Agent 画面采集 | 零 Guest Agent 键鼠输入 | 关键工程细节与实测坑 | 一手官方文档 / 验证来源 |
|---|---|---|---|---|
| **VMware Workstation / Player** | 内置 **RFB/VNC**（`RemoteDisplay.vnc.enabled="TRUE"`）或 `vmrun captureScreen` | 内置 **RFB/VNC**（支持坐标点击、滚轮、`Ctrl+Alt+Del`、物理按键）+ `vmrest` / `vmrun` 管生命周期 | ① 必须在 VM 关机时写入 `.vmx` 绑定 `127.0.0.1` + 独立 1–8 位 ASCII 密码；<br>② 推荐用 `vmrun start <vmx> nogui` 无头启动（**注意**：Player GUI 启动会强制覆盖 `vnc.enabled=FALSE`）；<br>③ 2026-11 已在 Workstation 26.0.1 实测通过（含 BIOS/UEFI，宿主机保持其他前景窗 0 抢焦）；点击需先随 move 触发以免丢按。 | [`vmware-workstation-mcp/console.md`](https://github.com/mdaneri/vmware-workstation-mcp/blob/main/vmware-workstation/console.md)、[`zxrobin01/vmware-console-mcp`](https://github.com/zxrobin01/vmware-console-mcp)、Broadcom 官方回复 |
| **QEMU / KVM**（含 UTM / Proxmox / Linux KVM） | **QMP `screendump`**（PNG/PPM）或 SPICE / VNC | **QMP `input-send-event`**（`key` QKeyCode、`btn`、`rel`、`abs` 0..0x7ffff）+ `send-key` | ① 绝对鼠标需要 VM 挂载 `usb-tablet` 设备；<br>② **PS/2 键盘队列仅 16 字节深**，QMP 持有 BQL 期间 vCPU 无法消费，连续打字必须逐字间隔 ~20ms，否则静默丢字。 | [QEMU QMP Reference Manual](https://qemu.eu/doc/7.2/interop/qemu-qmp-ref.html)、[`Jackson-Brooks/vm-use`](https://github.com/Jackson-Brooks/vm-use) |
| **Microsoft Hyper-V** | WMI `Msvm_VirtualSystemManagementService::GetVirtualSystemThumbnailImage` 或 VMConnect/RDP | WMI `Root\Virtualization\V2`：**`Msvm_Keyboard`**（`TypeScancodes` / `TypeCtrlAltDel`）+ **`Msvm_SyntheticMouse`**（`SetAbsolutePosition` / `ClickButton`） | ① 访问 WMI `Root\Virtualization\V2` 需宿主机管理员权限（受 UAC 过滤）；<br>② `Msvm_SyntheticMouse` 需 Guest 内核含 Hyper-V 集成鼠标驱动（Win8+/现代 Linux 内置），BIOS 期退回 `Msvm_Ps2Mouse`。 | Microsoft Learn [Msvm_Keyboard](https://learn.microsoft.com/en-us/windows/win32/hyperv_v2/msvm-keyboard)、[Msvm_SyntheticMouse](https://learn.microsoft.com/en-us/windows/win32/hyperv_v2/msvm-syntheticmouse) |
| **Oracle VirtualBox** | `VBoxManage controlvm <vm> screenshotpng` 或 VRDE | `VBoxManage controlvm <vm> keyboardputscancode`（PS/2 Set 1）+ COM/XPCOM `IConsole::Mouse::PutMouseEventAbsolute`（1-based 坐标） | ① 绝对鼠标需 VM 指向设备设为 `USB Tablet`；<br>② 长文本按 240 字节分块发扫描码并加 30ms 节流。 | [Oracle VirtualBox 7.2 `VBoxManage`](https://docs.oracle.com/en/virtualization/virtualbox/7.2/user/vboxmanage.html) |
| **Parallels Desktop (macOS)** | `prlctl capture <vm>` 或内置 VNC | `prlctl send-key-event -k/-s/-j`（支持 JSON 组合键与延时） | 键码使用 Parallels 专用 `PRL_KEY_*` 表或扫描码；鼠标图形操控需配合 VNC/Guest 工具或宿主机窗口。 | [Parallels `prlctl send-key-event`](https://docs.parallels.com/landing/parallels-desktop-developers-guide/command-line-interface-utility/manage-virtual-machines-from-cli/general-virtual-machine-management/send-a-keyboard-event-to-a-virtual-machine) |
| **Android 模拟器 / 真机** | `scrcpy`（H.264/H.265 镜像，支持独立 `--new-display` 虚拟屏） | **`scrcpy --keyboard=uhid --mouse=uhid`**（内核 `uhid` 模拟物理 HID）或 **`--otg`**（USB AOAv2 物理 HID，**甚至无需开启 USB 调试**） | UHID 模式下 Android 视同物理键鼠，彻底解决 `adb shell input` 不支持组合键、部分国产 ROM（如小米）拒止 `INJECT_EVENTS`、以及中文输入法限制。 | [`Genymobile/scrcpy` Keyboard Doc](https://github.com/Genymobile/scrcpy/blob/master/doc/keyboard.md) |

> **多层“套娃”怎么穿透？**
> - **2 层嵌套（Mac → 物理 Windows → VMware Guest）**：直接通过物理 Windows 上运行的 RWI Provider 连接该 VM 的 `127.0.0.1:<vnc_port>`（由 RWI 设备网关路由），**Guest 零安装**。
> - **3 层+ 异构嵌套（Mac → 物理 Windows → VMware → 嵌套 QEMU/Android Emulator）**：要么将内层 Hypervisor 控制台（VNC/QMP/ADB）端口转发至外层统一注册为独立 `DeviceId`，要么直接祭出 **Layer 3（硬件 KVM-over-IP）** 一锤定音！

---

## 第五章：硬件 / 带外 HID 与 KVM-over-IP 终极方案（及蓝牙直连辟谣）

当目标设备满足以下任一条件时，**软件路线将撞上 OS 设计级别的物理墙**：
- 存在不可控的高权限/安全桌面/反作弊/网银控件/macOS 锁屏与 TCC；
- 保密机、测试裸机、生产工控机**严禁安装任何第三方 Agent 或内核驱动**；
- 存在 3 层以上任意异构“套娃”（VMware 里面套 Android 模拟器、BIOS/BitLocker/FileVault 启动期调试）。

此时，**物理级 USB HID 硬件桥**与 **KVM-over-IP 盒子**是**绝对的终极解**——在目标操作系统眼里，它就是一根插在主板 USB 口上的普通罗技键鼠 + 一台普通 HDMI 显示器：**0 驱动、0 `LLMHF_INJECTED`、0 UIPI 拦截、0 `SecureInput` 拦截、0 VMware MKS 拦截、100% OS 无关！**

### 5.1 三类硬件方案横向对比

#### A. 纯输入 USB HID 硬件桥（￥15–140 / $2–$20，输入专用，配合软抓屏或 HDMI 采集卡）

| 器件方案 | 成本 | 原理与能力 | 核心优势 | 真实坑与限制 |
|---|---|---|---|---|
| **WCH CH9329 / CH9329F**（沁恒串口转 USB HID 芯片） | **￥15–30**（含 CH340 成品双头 USB 棒） | 控制端通过串口（默认 9600，最高 115200；CH9329F 达 15Mbps）发 14 字节协议帧（头 `0x57 0xAB` + 校验和），芯片硬件打包为标准 USB 键盘 + 相对/绝对鼠标（或触摸屏）报文（[WCH 官方手册 V1.2](https://file.wch.cn/download/file?id=277)）。 | **成本最低、免写固件、插上即用**；支持自定义 VID/PID；内置相对+绝对鼠标；支持 BIOS/Win/Mac/Linux/Android。 | ① 非通用 MCU，**不可任意自定义 HID 报告描述符**；<br>② 标准键盘模式 6 键无冲；<br>③ 无法直接传任意 UTF-8 中文（仅硬件按键码，需依赖目标 IME/ASCII）；<br>④ 绝对鼠标跨多显示器时需校准映射。 |
| **ESP32-S3 / RP2040（Pico / KB2040）** | **￥25–60** | 运行自定义 TinyUSB / Rust 固件（如 `panio` 双板 `hidrig` 协议），自定 NKRO 键盘 + 16-bit 相对/绝对鼠标 + 触摸屏描述符；支持串口/Wi-Fi/BLE 接收控制指令。 | 描述符完全可控、可做高帧率平滑曲线、可自定义防卡键硬件看门狗（断连自动 `releaseall`）。 | ① 需自行烧录维护固件；<br>② **ESP32-S3 接线大坑**：内部 USB Serial/JTAG 与 USB OTG 共用 PHY，必须用独立 CH340 串口板或双板架构隔离控制口与目标 HID 口（[iArm 硬件核查](https://atompilot.github.io/reports/2026/10/iarm-hardware-primer/)）。 |
| **Raspberry Pi Zero 2 W（USB OTG Gadget）** | **￥110–140** | 启用 `dtoverlay=dwc2` + `libcomposite`（[`pi-hid`](https://github.com/thiagofeijodev/pi-hid)），在 Linux 内直接向 `/dev/hidg0`（键盘）、`/dev/hidg1`（鼠标）写原始 HID 报告，同时可模拟虚拟 U 盘。 | 可直接用 **Rust 编译原生 RWI HID Bridge 守护进程**跑在 Pi 上，走 mTLS + RWI 账本，支持 SSH/Wi-Fi 管理。 | 需注意供电隔离（防止反灌目标机 USB 口），启动需 ~15–20s。 |

#### B. 一体化 KVM-over-IP 硬件盒（$39–$385，HDMI 采集 + 物理 USB HID + 虚拟 ISO + ATX 电源）

结合 2026 年 6–11 月多家独立实测（[Jeff Geerling 2026](https://www.jeffgeerling.com/blog/2026/i-tested-every-ip-kvm/)、[ComputingForGeeks Nov 2026](https://computingforgeeks.com/best-ip-kvm-homelab/)、[Jensin / WarpKVM Nov 2026 玻璃到玻璃实测](https://gitde.com/posts/2026-11-14-ip-kvm-comparison/)、[RunZero 安全审计](https://www.runzero.com/blog/oob-p1-ip-kvm/) 及 **2026-03 Eclypsium 联合漏洞披露**）：

| 型号 | 2026 参考价 | 视频采集 / 编码 | 独立实测延迟（1080p60 有线） | 网络与电源 / ATX | 开源与 API 编程性 | 2026 安全合规与必须打的补丁 |
|---|---|---|---|---|---|---|
| **GL.iNet Comet (`GL-RM1` / `RM1PE` PoE / `RM10` Pro)** | **$99.99**（PoE $115.99；Pro 含环出+Wi-Fi 6 $179.99） | 4K@30 / 1080p@60，硬件 H.264 | **54.1–57.3 ms** | 千兆网口；ATX 选配（$16） | 基于 PiKVM `kvmd`（GPL-3.0 应用层），REST/WebSocket/WebRTC 易接入 | **必须升级**：修复 `CVE-2026-32290–32293`（RM1 ≥ V1.8.2）；关闭默认云/仅走内网或 Tailscale。 |
| **JetKVM / JetKVM Mini** | **$103**（PoE $119；**Mini $39–$42**） | 1080p@60 硬件 H.264/H.265（Mini 1080p30） | **59.8 ms** | 100Mbps 有线（Mini W 支持 Wi-Fi 6）；ATX 选配（$19–$20） | **固件 + Web + 云 100% 开源（GPL-2.0, Go）**，最适合深度二次开发对接 RWI | **必须升级**：修复 `CVE-2026-32294/32295`（固件 ≥ `0.5.4`）；默认禁公网直露。 |
| **Sipeed NanoKVM（Cube Full / Pro / USB）** | Lite $25 / **Cube Full ~$77–$79** / USB $39–$49 / **Pro ~$120** | Cube 1080p@60 MJPEG；Pro 4K@30 / 2K@60 H.264/H.265 | Cube **145 ms**；Pro **53.3 ms** | Cube 100Mbps（含 ATX 套件）；Pro 千兆 | GPL-3.0（Go），支持 Web/HTTP API 与 Tailscale | **重点预警**：2025 年曾曝默认弱口令/硬编码密钥/闭源组件（后已开源修复），2026 曝 `CVE-2026-32296`（**必须升至 ≥ v2.3.1 / Pro ≥ v1.2.4**），强烈建议仅放隔离 VLAN + 强密码 + Tailscale。 |
| **PiKVM V4 Mini / V4 Plus** | **$243–$275**（Plus $339–$385 含双 HDMI 环出） | 1920×1200@60 H.264 + MJPEG | **57.3 ms** | 千兆；盒装**自带 ATX 控制** | **GPLv3+ 行业标杆 `kvmd`**，API 文档最完善，支持 IPMI / Redfish，无厂商云绑定 | 安全口碑最佳、生态最成熟；预算充足且追求企业级稳定时的首选。 |

#### C. 蓝牙直连（Mac → Windows BLE HOGP 零硬件方案）的硬核辟谣

用户常问：*“Mac 自带蓝牙，能不能不买任何硬件，直接把 Mac 模拟成蓝牙键盘连到 Windows 上？”*

- **官方封锁事实**：Apple DTS 明确答复“CoreBluetooth 不向 App 暴露 HID 外设服务能力”。在 macOS/iOS 上向 `CBPeripheralManager` 注册标准 HID Service UUID `0x1812` 会立即报错 **`CBErrorDomain Code 8: "The specified UUID is not allowed for this operation"`**；而经典蓝牙 HID（`0x1124`）自 macOS Catalina (10.15) 起也已被系统锁死（[`ArthurYidi/Bluetooth-Keyboard-Emulator`](https://github.com/ArthurYidi/Bluetooth-Keyboard-Emulator)）。
- **非公开绕过的真相**：社区发现（[`yp260/PocketTrackpad`](https://github.com/yp260/PocketTrackpad) 2026-11 真机验证、[`InpuDeck/direct-ble-hid.md`](https://github.com/keefeere/InpuDeck/blob/main/docs/direct-ble-hid.md)）CoreBluetooth 仅对短 UUID `1812` 做字符串拦截，若在 `CBPeripheralManager.add()` 时改用等价的 **128-bit 完整蓝牙基础 UUID `00001812-0000-1000-8000-00805F9B34FB`**，并在广播包放入 16-bit `0x1812` 及完整 `Report Map`/`Report Reference (0x2908)`，可绕过拦截被部分主机识别为蓝牙键鼠。
- **为什么严禁作为 RWI 生产方案？**
  1. **随时失效**：属于未文档化漏洞级行为，任意一次 macOS 补丁都可能封堵；
  2. **Windows BLE HOGP 极其脆弱**：Windows 蓝牙栈对 HOGP 加密配对（MITM/Bonding）、休眠唤醒重连和报告描述符校验远比 iPadOS 苛刻，经常断连或需手工删设备重配；
  3. **覆盖不了最痛的场景**：BIOS/UEFI、BitLocker/FileVault 预启动阶段蓝牙驱动尚未加载，依然无解；
  4. **性价比倒挂**：一根 **￥20 的 CH9329 USB 棒** 或 **￥35 的 ESP32-S3** 即可提供 100% 稳定、免折腾的物理 USB/BLE HID，毫无理由去赌 CoreBluetooth 私有灰产通道。

---

### 5.2 王炸架构联动：KVM-over-IP + Track 2（本地视觉感知 / 伪 UI 树）

将本调研与 RWI 治理中心的 **Track 2（本地视觉感知 / 伪 UI 树）** 结合，将诞生一种全新等级的 RWI 端点形态：

```text
[AI Host / MCP Client]
         │ 标准 MCP (computer.snapshot / click / type_text / press_hotkey)
[rwi-mcp Adapter + 本地视觉伪树管线 (Host Mac: OCR / UI Detector / VLM)]
         │ mTLS / 局域网 API (kvmd / JetKVM WebRTC / CH9329 Serial)
[带外硬件桥: GL.iNet Comet / JetKVM / PiKVM  (或 CH9329 + 采集卡)]
         │ 物理 HDMI 信号 (读画面)   +   物理 USB-HID 信号 (发键鼠)
┌────────▼───────────────────────────────────────▼────────┐
│  任意目标物理机 / 保密机 / BIOS / UAC / macOS 锁屏       │
│  └── VMware Workstation (System IL MKS)                 │
│      └── 嵌套 Linux / Windows / Android Emulator        │
│          (全链路零 Agent、零驱动、零系统权限改动！)        │
└─────────────────────────────────────────────────────────┘
```

**该架构的战略价值与诚实取舍**：
- **解锁的不可替代能力**：
  1. **零侵入**：目标机不装任何 exe/dmg/驱动，可用于合规要求极严的办公/保密/测试机；
  2. **全生命周期**：从按下 ATX 电源键 → BIOS 设置 → BitLocker/FileVault → 锁屏登录 → UAC/TCC 弹窗 → 桌面应用 → 任意层“套娃”虚拟机，一条链路通吃；
  3. **免疫 OS 输入硬化**：物理 USB 键盘是 Microsoft `KB5080542` 与 Apple `SecurityAgent` 明确永久信任的唯一输入源。
- **必须诚实面对的工程局限**（符合 ADR 0002 能力分级原则）：
  1. **无原生 UIA/AX 树**：必须依赖 Track 2 视觉伪树，对超长滚动文档、屏幕外控件、微小密集表格的语义精度和速度逊于原生 `rwi-agent`（因此**不是替代原生 Agent，而是互补通道**）；
  2. **无原生剪贴板与中文直接注入**：USB HID 只能发物理按键码，输入中文需依赖目标机 IME 切换，传大段文本/文件需配合虚拟 USB 优盘或独立终端通道（ADR 0002 明确 GUI 与 Terminal 是平行互补通道）；
  3. **单口单屏限制**：单台 KVM 仅采集一路 HDMI 输出，多物理显示器需多路 KVM 或切回软件 Agent；
  4. **带外设备安全加固**：KVM 盒等同于目标机的物理控制台，**严禁暴露公网**，必须部署在受控内网/Tailscale、及时升级固件修复 2026 CVE、强制强密码/mTLS 认证。

---

## 第六章：ADR 0002 架构集成设计、安全治理红线与落地路线图

### 6.1 如何优雅融入 RWI `ADR 0002` 可插拔 Device Provider 架构

RWI 的 `crates/rwi-core/src/device.rs:43-59` 已定义平台中立的 `DeviceInfo` 与五维 `Capability` 契约，无需破坏现有 `rwi-windows` / `rwi-macos` 任何逻辑，即可新增两类一等公民 Provider：

1. **`hypervisor_console` Provider**（运行在宿主机侧或独立桥接进程，子类型：`vmware_vnc`、`qemu_qmp`、`hyperv_wmi`、`vbox_control`、`android_scrcpy_uhid`）：
   - **诚实身份（`Identity`）**：显式标识 `host = <hypervisor_host>`, `guest = Some("<vm_id>")`, `seat = "hypervisor-framebuffer"`, `desktop = "console"`；**绝不伪装成客体 OS 的 `WinSta0\Default` 或原生 UIA/AX 窗口树**（严守 ADR 0002 第 89 行）。
   - **能力声明（`Capability`）**：
     - `framebuffer.capture`: `implemented: true, evidence: "native_hypervisor_framebuffer"`
     - `input.hardware_scancode` / `input.pointer_abs|rel`: `implemented: true`
     - `semantic.native_tree`: `implemented: false`（若接入 Track 2 则显式声明 `evidence: "derived_vision_pseudo_tree"`）
     - `security.uipi_subject`: `false`, `security.secure_desktop_reachable`: `true`
2. **`kvm_hid` Provider**（对接 `PiKVM / GL.iNet Comet kvmd API`、`JetKVM API` 或本地 `CH9329 + UVC Capture`）：
   - 同样作为独立 `DeviceId` 注册，复用 RWI 既有的 **单写冲突域租约（Input Lease）**、**防重放持久化账本（`OperationRef`）** 与 **硬件断连全键释放看门狗**（等价于 RWI 的 release-only cleanup，绝不重放按下事件），且严格保持 `goal_verified: false` 直至新帧读回验证状态变化。

### 6.2 安全与 ADR 0002 治理红线（强制约束）

无论是硬件 KVM、Hypervisor 控制台，还是未来可选的 Windows `SYSTEM` Helper，都**绝不能破坏 RWI 的安全基石**：

1. **绝不静默越权**：任何具备穿透 UAC / Windows 凭据框 / macOS `SecurityAgent` / TCC / 锁屏能力的通道，**默认状态必须为受限或需显式授权**。当视觉伪树或原生雷达检出 `protected_security_modal`（UAC、凭据、TCC、支付/删除确认）时，必须触发 **Step-up 人类确认策略**，严禁模型在未经用户明确授权的批处理中静默替用户点“允许 / 是”。
2. **身份与证据诚实**：带外 KVM 与 Hypervisor VNC 的输入回执仅代表“HID/RFB 报文已发送”，绝不伪称目标应用已接受或业务目标已达成（保持 `goal_verified: false`）。
3. **高危通道最小化与物理急停**：
   - Windows 若未来引入 `SYSTEM` Helper：仅作可选安装模块、双开关默认关闭、仅限 `LocalSystem` ACL 管道、禁止跨机暴露、每次安全桌面操作写不可篡改本地审计日志。
   - 硬件 KVM / CH9329：固件保持最新（修复 2026 CVE）、仅绑定内网/Tailscale/本地串口、支持一键物理断电/急停与断连自动 `releaseall` 防卡键。
   - 严禁触碰微信/企业微信排除红线（若 KVM 采集整屏，视觉管线需在 Host 侧前置敏感应用过滤与脱敏规则）。

### 6.3 RWI 优先级落地路线图（按 ROI 排序）

| 阶段 | 提案方向 | 解决的痛点 | 工程量 / 成本 | 风险与前置依赖 |
|---|---|---|---|---|
| **P0（立即可做 · 最高 ROI）** | **新增 `hypervisor_console` Provider（优先 VMware VNC/RFB + QEMU QMP）** | 彻底根治 Mac → Win → VMware “套娃”输入失效，**零 Guest Agent、不抢宿主机焦点、BIOS/UAC 通吃** | 中（纯 Rust RFB 3.8 客户端 + QMP JSON 客户端，无驱动签名成本） | 低；需 VM `.vmx` 一次性启用 `127.0.0.1` VNC 密码并用 `vmrun nogui` 启动 |
| **P1（立即可买即验 · 物理终极保底）** | **新增 `kvm_hid` Provider（优先支持 PiKVM/`kvmd` 协议族，一举兼容 PiKVM + GL.iNet Comet，并预留 CH9329 串口后端）** | 一劳永逸解决物理机 UAC/锁屏/macOS TCC/保密机/3层+异构套娃；与 Track 2 视觉伪树形成**零代理通用端点** | 中（硬件采购 $99 GL.iNet Comet 或 ￥20 CH9329；纯 Rust HTTP/WebSocket/Serial 驱动） | 低；需做好 KVM 局域网/Tailscale 隔离与固件升级 |
| **P2（宿主机增量增强）** | **`rwi-windows` 输入层增加 opt-in `KEYEVENTF_SCANCODE`（完整 `0xE0` 表）与相对鼠标增量模式** | 提升宿主机同 IL 终端、游戏引擎、部分远程窗口/模拟器的输入兼容性 | 小（局部扩展 `crates/rwi-windows/src/input.rs`） | 极低；保持现有默认路径 100% 向后兼容 |
| **P3（按需评估 · 谨慎推进）** | **Windows `uiAccess="true"` 签名发布版** | 解决普通桌面下管理员应用（TaskMgr、提权安装器）的 UIPI 阻断，而不引入 `SYSTEM` 服务风险 | 中（Authenticode 证书 + `%ProgramFiles%` 安装器改造） | 低–中；需明确其**不解决** `Winlogon` 与 VMware MKS |
| **P4（严控暂缓 / 明确否决）** | **① `LocalSystem` Winlogon 双进程 Helper**（仅在企业级纯软件无硬件强需求下按需立项，且受 `KB5080542` 长期政策制约）；<br>**② 自研 Windows VHF 内核驱动 / macOS DriverKit 驱动**（EV/WHQL/Apple 审批与维护成本极高，性价比远不如 $40–$100 KVM 硬件盒）；<br>**③ Interception / ViGEmBus / Mac BLE HOGP 灰产绕过**（**永久否决**）。 | — | 极高 / 不可控 | 极高（BSOD、反作弊拦截、OS 升级封堵、安全审计面暴涨） |

---

## 附录：全部一手参考来源清单

### A. RWI 仓内源码与架构文档（只读核验）
1. `docs/adr/0002-headless-control-infrastructure-review.md`（Lines 21, 89, 109–130, 212, 218–221）
2. `crates/rwi-core/src/device.rs`（Lines 41–59）& `crates/rwi-core/src/backend.rs`（Lines 14–80）
3. `crates/rwi-windows/src/integrity_policy.rs`（Lines 5–11, 56–78）
4. `crates/rwi-windows/src/desktop/integrity.rs`（Lines 18–75, 187–270）
5. `crates/rwi-windows/src/desktop.rs`（Lines 1, 165–208）
6. `crates/rwi-windows/src/input.rs`（Lines 82, 318, 415–479, 546–591）& `input_plan/keyboard.rs`（Lines 103–116）
7. `crates/rwi-windows/src/popup_policy.rs`（Lines 93–143）& `system_modal_policy.rs`（Lines 101–238）
8. `crates/rwi-macos/src/session.rs`（Lines 69–83, 199–202, 225–239, 264–309）
9. `crates/rwi-macos/src/native/input.rs`（Lines 180–182, 224–225）、`native/keyboard.rs`（Lines 4–42, 191–205）、`native/occlusion/desktop_modals.rs`（Lines 46–84, 155–168）

### B. Microsoft Windows 官方文档与 2026 安全公告
10. Microsoft Learn — `SendInput` & UIPI: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
11. Microsoft Learn — `KEYBDINPUT` (`KEYEVENTF_SCANCODE` / `KEYEVENTF_UNICODE`): https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-keybdinput
12. Microsoft Learn — `KBDLLHOOKSTRUCT` (`LLKHF_INJECTED`) & `MSLLHOOKSTRUCT` (`LLMHF_INJECTED`): https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-kbdllhookstruct & https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-msllhookstruct
13. Microsoft Learn — Security Considerations for Assistive Technologies (`uiAccess`): https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-securityoverview
14. Microsoft Learn — Desktops (`WinSta0\Default` / `Winlogon`) & `OpenInputDesktop` & `CreateProcessAsUserW`: https://learn.microsoft.com/en-us/windows/win32/winstation/desktops
15. Microsoft Support — **KB5080542 (`CVE-2026-20824`, Jan 2026 Windows Credential Input Hardening)**: https://support.microsoft.com/en-us/servicing/os/windows/docs/2026/01/new-behavior-restricting-certain-applications-to-autofill-credentials-introduced-by-the-windows-janu
16. Microsoft Q&A (2026-11 / 2026-12) — Remote interaction with Winlogon / Secure Desktop / VHF: https://learn.microsoft.com/en-us/answers/questions/6079966/supported-windows-11-integration-for-remote-assist & https://learn.microsoft.com/en-nz/answers/questions/6092977/supported-api-for-remote-interaction-with-windows
17. Microsoft Learn — Virtual HID Framework (VHF) & `VhfReadReportSubmit` & WDF HID Minidrivers: https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/virtual-hid-framework--vhf- & https://learn.microsoft.com/en-us/windows-hardware/drivers/wdf/creating-umdf-hid-minidrivers
18. Microsoft Learn — Kernel-Mode Code Signing, Attestation/HLK, EV Cert, HVCI: https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later- & https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings & https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs
19. Microsoft Learn — Using Raw Input (`RIDEV_NOLEGACY`): https://learn.microsoft.com/en-us/windows/win32/inputdev/using-raw-input
20. 第三方驱动状态：Nefarius ViGEmBus EOL https://docs.nefarius.at/projects/ViGEm/End-of-Life/ ；Interception EAC 拦截 https://github.com/oblitum/Interception/issues/202 ；HidHide https://github.com/nefarius/HidHide/ ；Parsec VDD https://github.com/nomi-san/parsec-vdd ；双进程 WGC+SYSTEM 实测 https://git.unom.io/unom/punktfunk/src/commit/67608944f08d93356abae7318feaaa26eb8229f3/docs/windows-secure-desktop.md ；ET Ducky 安全双开关模型 https://etducky.com/documentation/security

### C. Apple macOS 官方文档与安全/DriverKit/蓝牙实证
21. Apple Developer Documentation — CoreHID `HIDVirtualDevice`: https://developer.apple.com/documentation/corehid/hidvirtualdevice
22. Apple OSS — `IOHIDFamily/IOHIDResourceUserClient.cpp` (`com.apple.developer.hid.virtual.device`): https://github.com/apple-oss-distributions/IOHIDFamily/blob/02b1f53c/IOHIDFamily/IOHIDResourceUserClient.cpp
23. Karabiner-DriverKit-VirtualHIDDevice & Security Architecture: https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice & https://karabiner-elements.pqrs.org/docs/help/advanced-topics/security/
24. macOS SecureInput / Lock Screen / Virtual HID 实证：https://www.freddie.rs/docs/interacting-with-macos/grabbing-the-keyboard/ & https://github.com/drkostas/claude-human/blob/main/src/claude_human/unlock.py
25. macOS Synthetic Click & TCC 防护机制（Patrick Wardle / Jamf）：https://www.jamf.com/blog/synthetic-reality/
26. macOS CoreBluetooth BLE HOGP 限制与 128-bit UUID 非公开绕过实证：https://stackoverflow.com/questions/70187751/emulate-a-bluetooth-keyboard-on-mac 、https://github.com/yp260/PocketTrackpad 、https://github.com/keefeere/InpuDeck/blob/main/docs/direct-ble-hid.md

### D. 硬件 USB HID / KVM-over-IP 与 Hypervisor 带外控制官方资料
27. WCH CH9329 官方芯片手册 V1.2（2025-05）：https://file.wch.cn/download/file?id=277 & https://www.wch.cn/products/CH9329.html
28. USB HID 硬件桥参考：Raspberry Pi Zero `libcomposite` https://github.com/thiagofeijodev/pi-hid ；RP2040/CH9329 `panio` 协议 https://panio.dev/dev/hid-serial-protocol/ ；ESP32-S3 OTG/PHY 硬件核查 https://atompilot.github.io/reports/2026/10/iarm-hardware-primer/
29. 2026 KVM-over-IP 对比与安全公告：ComputingForGeeks (2026-11) https://computingforgeeks.com/best-ip-kvm-homelab/ ；Jeff Geerling (2026-06) https://www.jeffgeerling.com/blog/2026/i-tested-every-ip-kvm/ ；Jensin/WarpKVM 玻璃到玻璃延迟与 2026-03 Eclypsium CVE 汇总 (2026-11) https://gitde.com/posts/2026-11-14-ip-kvm-comparison/ ；RunZero 审计 https://www.runzero.com/blog/oob-p1-ip-kvm/
30. Broadcom VMware Workstation MKS System IL 与官方 VNC 建议（2026-11 / 2026-12）：https://community.broadcom.com/vmware-cloud-foundation/question/synthetic-mouse-and-keyboard-input-fails-in-vmware-workstation-pro-26-0-1-mks-console-and-system-integrity-level & https://community.broadcom.com/vmware-cloud-foundation/discussion/vmware-workstation-remote-desktop-software-unable-to-control-guest-mouse-and-keyboard-while-teamviewer-anydesk-and-microsoft-rdp-work-correctly
31. VMware VNC/RFB 控制台实践：https://github.com/mdaneri/vmware-workstation-mcp/blob/main/vmware-workstation/console.md & https://github.com/zxrobin01/vmware-console-mcp
32. QEMU QMP 官方手册：https://qemu.eu/doc/7.2/interop/qemu-qmp-ref.html ；Hyper-V WMI `Msvm_Keyboard`/`Msvm_SyntheticMouse`：https://learn.microsoft.com/en-us/windows/win32/hyperv_v2/msvm-keyboard & https://learn.microsoft.com/en-us/windows/win32/hyperv_v2/msvm-syntheticmouse ；Oracle VirtualBox `VBoxManage`：https://docs.oracle.com/en/virtualization/virtualbox/7.2/user/vboxmanage.html ；Parallels `prlctl`：https://docs.parallels.com/landing/parallels-desktop-developers-guide/command-line-interface-utility/manage-virtual-machines-from-cli/general-virtual-machine-management/send-a-keyboard-event-to-a-virtual-machine ；Android `scrcpy` UHID/AOAv2：https://github.com/Genymobile/scrcpy/blob/master/doc/keyboard.md
