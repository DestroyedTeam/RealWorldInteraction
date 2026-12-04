# RWI 多端操控方（Operator Host）与远端主机互联演进规划

> 依据用户 2026-12-04 架构澄清及 ADR 0002（`docs/adr/0002-headless-control-infrastructure-review.md`）整理。

## 1. 核心架构原则：Live View 永远属于「操控方（Operator / AI Harness 宿主）」

- **角色分离**：
  - **操控方（Operator Host / Viewer）**：用户实际面向的机器与 AI Harness 运行环境（Codex / Claude Code / Antigravity / WorkBuddy / T3 Code 等）。Live View 属于操控方观察窗——支持 MCP Apps 的 Harness 在对话内渲染，不支持的由操控方本机单个原生随行 Live 面板呈现。
  - **被控端（Target Endpoint / Device Agent）**：被操作的本机、本地虚拟机或远端主机。当被控端不是操控方本机时，**绝不在被控端桌面上自动弹出本地 PiP 浮窗**，仅以无头推流模式（`companion: true, host_image_only: true, host_view_id`）抓帧、叠加 HUD 遥测并经 `rwi-native-link` 认证通道将有界 PNG 帧与原生应用图标推回操控方。
- **单面板跨设备热切换**：操控方本机维护单一伴随 Live 面板槽位，同一会话在 Mac 本机应用 ↔ Win11 虚拟机应用（及未来远端主机）间切换时，在操控方屏幕上原位无缝热切换并标注设备来源（如 `win11-vm · Calculator`）。

## 2. 分阶段路线图（明确当前重心，不分散精力）

### Phase 1（当前生产重心 · PR #6 已落地核心协议与双端实现）
- **形态**：**Mac 宿主机作为唯一主操控方**，供 Mac 上各类 AI Harness 同时操控 **Mac 本机（`mac-host`）** 与 **本地 Windows 11 ARM64 虚拟机（`win11-vm`）**。
- **行为**：
  - 操作 `mac-host`：Mac 本机直接驱动原生 Liquid Glass `NSPanel` 随行 Live 面板。
  - 操作 `win11-vm`：`win11-vm` 端 `rwi-agent.exe` 以无头模式抓帧推流（Win11 桌面严格 `0` 浮窗），平台无关 `rwi-mcp` 经 `computer.live_image` → `present_remote` 中继至 Mac `RWI Agent.app`，由 Mac 本机随行 Live 面板实时显示 Win11 画面、原生 Fluent 图标与操作涟漪，收尾在 Mac 侧本地播放 900ms 翠绿 `✓ RWI DONE` 动画并立即停止远端抓帧。
  - 零配置默认生效：`AdapterProfile.companion_live.presenter_device_id` 缺省自动识别本机回环设备（`127.0.0.1` / `::1`）。

### Phase 2（中期规划 · 待 Windows AI Harness 生态就绪后推进，暂不投入当前主线精力）
- **形态**：**Windows 本机作为操控方（Windows Operator Host）**，供 Windows 上的 AI Harness 操控 Windows 本机、本地虚拟机及其他远端主机。
- **架构复用**：
  - 无需改动协议：`rwi-mcp` 在 Windows 上运行时，本机回环设备自动解析为 Windows 宿主本身。
  - 既有纯 Rust `Win32PanelPresenter`（含 `d87c08b` 面积加权缩放与竖屏等比适配）可直接复用于 Windows 操控方本地显示，并按同样 `companion_live_present_remote` 契约承接来自 macOS/Linux 远端机的无头帧流。

### Phase 3（中远期规划 · 远端多 OS 主机互联）
- **形态**：通过 RWI 通信协议统一操控**远端 Windows / 远端 Linux / 远端 macOS**（局域网、Tailscale/WireGuard 专网或受控隧道），不要求远端具备实体显示器。
- **协议与安全演进方向**：
  - 保持 mTLS 双向证书固定（SPKI/Leaf Pinning）、独立设备上下文、协作租约、不可重放执行回执与有界 10s `ViewGate` 断线自停。
  - 扩展远端主机配对/发现体验、低带宽自适应帧率/分辨率（`max_edge`/`interval_ms`）以及 Linux Wayland/X11 无头后端与操作者端统一多设备路由视图。
