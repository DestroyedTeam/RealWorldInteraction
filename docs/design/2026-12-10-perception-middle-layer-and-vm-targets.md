# 设计：VM/模拟器目标分级与 L1–L4 感知中间层

日期：2026-12-10。状态：**设计草案**，对应 [ADR 0008](../adr/0008-vm-emulator-targets-and-perception-middle-layer.md)。适用范围：**Windows VM、Debian VM、`Nexus Droid` 管理的 Android 模拟器（AVD；2026-12-11 用户确认原“Nexus Joy”为语音识别口误）**；明确**不包含** iPhone Mirroring 与实体手机。本文不代表任何代码已经实现。

## 1. 目标分级与 `GuestBinding` 身份 Schema

Tier G（guest agent）、Tier P（平台协议通道）与 Tier H（宿主画面代理）是三种独立 target，绝不合并；仅当 `binding_evidence >= correlated` 时才允许在视图/回执中关联同一 `guest_id`。

```json
{
  "target": {
    "target_id": "tgt_win11_guest_01",
    "device_kind": "windows_vm_guest",        // "macos_host" | "windows_host" | "windows_vm_guest" | "linux_vm_guest" | "android_emulator" | "host_vm_surface"
    "tier": "G",                              // "G" | "P" | "H"
    "identity": {
      "host": "mac-studio-01",
      "guest": {
        "guest_id": "smbios:421a9e10-...",
        "hypervisor": "parallels",
        "binding_evidence": "correlated",     // "unbound" | "asserted" | "correlated" | "attested"
        "host_surface_target_id": "tgt_mac_win_8842"
      },
      "session": "win-session-1",
      "seat": "console",
      "desktop": "Default"
    }
  }
}
```

### 1.1 宿主—Guest 关联证据采集

| 平台 | Guest 侧证据 | 宿主侧证据 | 达成 `correlated` 条件 |
|---|---|---|---|
| Windows VM | WMI COM 原生 FFI 读取 `Win32_ComputerSystemProduct.UUID`（SMBIOS UUID；Win11 24H2+ 已无 `wmic.exe`；Parallels Win11 ARM64 实测与宿主 UUID 大小写无关精确匹配） | 虚拟化平台只读元数据（Parallels / UTM / QEMU config UUID） | 归一化 UUID 字节相等且目标 VM 处于运行态 |
| Debian VM | 尝试只读 `/sys/class/dmi/id/product_uuid`（2026-12-11 Debian 13 实测该文件默认 `0400 root:root`，非 root `systemd --user` agent 读得 `EACCES`）；无读权限时严禁提权，改为读取非 root 可见的 `org.freedesktop.hostname1`（`Chassis="vm"`、`HardwareVendor`、`VSockCID`）并降级为 `unbound`/`asserted` | 同上 | 仅当管理员经 udev 规则或只读受限途径授权读取 `product_uuid` 且归一化相等时晋升 `correlated` |
| Android 模拟器 | ADB 读取 `ro.boot.qemu` / `ro.kernel.qemu` + `ro.boot.serialno` + AVD 名称 | 本机 ADB server 返回的 `emulator-<port>` serial | 确认 `ro.boot.qemu == "1"` 且 serial 命中 policy 白名单 |

- **实体机硬拒规则（Fail-Closed）**：必须**同时满足** `serial.starts_with("emulator-")` **且** `ro.boot.qemu == "1"`（或 `ro.kernel.qemu == "1"`）方才放行；只要**任一条件不满足**（`!serial.starts_with("emulator-") || ro.boot.qemu != "1"`），一律拒绝暴露为 target 并返回 `physical_mobile_out_of_scope`。

## 2. 无 Guest Agent 时宿主机视角局限与 Tier H 守卫

当 VM/模拟器内未运行 `rwi-agent` 且无 Tier P 协议时，宿主机只能将其视为 Tier H（`host_vm_surface`），必须如实暴露以下局限：

1. **无 Guest 语义树**：宿主 AX/UIA 只能看到虚拟化客户端的外框（如 Parallels/UTM 窗口标题与菜单栏），内部画面是一整块不透明像素面；
2. **HID 捕获与前台强制**：虚拟化软件仅在前台/捕获焦点时转发键盘鼠标至 guest，后台定向事件（如 `CGEventPostToPid`）无法保证送达 guest，因此 Tier H 的全部输入锁一律强制为 `DesktopDomain:X`（ADR 0007）；
3. **缩放与坐标不确定性**：若宿主机不知晓 guest 内部分辨率、DPI 缩放与黑边裁切（letterbox），映射只能声明 `assurance: "derived"`，且禁止把宿主像素当作 guest 逻辑坐标；
4. **窗口不可见即失败闭合**：VM 窗口最小化、隐藏或被遮挡时，Tier H 截图返回 `surface_unavailable_or_stale`，拒绝派发输入。

## 3. Debian VM（`rwi-linux`）驱动架构蓝图

仅在进入实际实现阶段时按 ADR 0001/0002 引入 `crates/rwi-linux/`，全程纯 Rust + 原生 FFI/socket，禁止 Python/shell 桥。2026-12-11 在真实 `Debian 13 (trixie)` Parallels VM 上实测确认：默认交互会话为 **GNOME Wayland**（`Type=wayland`、`pipewire 1.4.2`、`libei1 1.3.901`、`at-spi2-core 2.56.2`、`Xwayland`），且默认仅预装 `xdg-desktop-portal-gtk`、未预装 `xdg-desktop-portal-gnome`：

| 路线 | 显示协议与适用前提 | 截图与坐标 | 语义树（L2） | 输入路径 | 能力诚实声明边界 |
|---|---|---|---|---|---|
| **Wayland / GNOME（Debian 13 默认主路线）** | GNOME Wayland 默认会话（2026-12-11 实测安装 `xdg-desktop-portal-gnome` 48.0-2 后即解锁 `ScreenCast` / `RemoteDesktop` D-Bus 接口） | xdg-desktop-portal `ScreenCast` + PipeWire | AT-SPI2 over D-Bus（`zbus` + `atspi`；实测 GTK4 `gnome-text-editor` 48.3 叶子 `text` 深度达 **23 层**，遍历深度上限须 `>= 32`） | Portal `RemoteDesktop` + `libei`（及 AT-SPI2 语义动作如 `EditableText.insertText`） | 若仅装 `xdg-desktop-portal-gtk` 缺 GNOME 后端，`doctor` 与能力声明必须回报 `portal_backend_missing`；Wayland 无全局窗口几何表时声明 `unavailable`，不猜测坐标 |
| **X11（显式 Xorg 会话并列路线）** | 仅当 VM 显式选择 X11 会话（或仅操作 XWayland 窗口） | XShm / XComposite / XGetImage + RandR 显示拓扑与缩放 | AT-SPI2 over D-Bus（同上） | XTest（前台 `Desktop:X`）；AT-SPI `Action`（逐项实测是否后台隔离） | X11 无硬件安全桌面隔离时如实声明；原生 Wayland 窗口下不可用 |

- 托管与更新：复用 ADR 0006（`systemd --user` 独立 unit 管理 `rwi-helper` 与 `rwi-agent`）；跨网传输与配对复用 ADR 0005。

## 4. Android 模拟器（Tier P `android-adb`）纯 Rust 协议设计

### 4.1 协议通道与零子进程边界

- **直接对接 ADB Server 协议与本机归属核验**：在宿主 agent 内实现纯 Rust TCP 客户端连接 `127.0.0.1:5037`（遵守 AOSP `OVERVIEW.TXT` / `SERVICES.TXT` 的 4 字节十六进制长度前缀帧：`host:devices-l`、`host:transport:<serial>`、`shell,v2:...` 或 `exec:...`），**绝不 `std::process::Command::new("adb")`**。建立任何会话前，agent 必须经原生 OS 套接字/进程表接口核验监听 `127.0.0.1:5037` 的进程归属**同一 OS 用户 UID / SID**（macOS 经 `proc_pidinfo`/libproc FFI，Windows 经 `GetExtendedTcpTable` + `OpenProcessToken`）；归属不匹配或无法验证时 fail-closed 返回 `adb_server_owner_mismatch`，防止多用户主机上的本地端口劫持。
- **与模拟器管理器的边界**：无论外部管理器是本机 `Nexus Droid.app`（`dev.nexus.droid` 0.1.1，已确认原“Nexus Joy”为语音识别口误）还是 Android Studio AVD Manager，RWI **不调用其 CLI、不启动/停止 AVD、不使用其 root/代理/机型伪装能力**，只附着已运行且在 policy 白名单内的模拟器 serial。

### 4.2 观察与输入原语映射

```mermaid
sequenceDiagram
  participant MCP as rwi-mcp adapter
  participant AG as Host rwi-agent (android-adb)
  participant ADB as Local adb server (127.0.0.1:5037)
  participant EMU as Android Emulator (adbd)
  MCP->>AG: observe(target=emulator-5554)
  AG->>ADB: host:transport:emulator-5554 + shell:wm size && wm density && dumpsys input(rotation)
  ADB-->>AG: display_meta {w, h, density, rotation} → 计算 display_generation
  AG->>ADB: shell:uiautomator dump /dev/stdout
  ADB-->>AG: Hierarchy XML → 解析为 L1 ElementGraph (source=adb_uiautomator)
  AG->>ADB: exec:screencap -p
  ADB-->>AG: PNG (若 FLAG_SECURE 返回黑屏/失败则标 secure_surface_blocked)
  AG-->>MCP: Observation {display_generation, elements, view_mapping}
```

- **L1 节点映射与 Wire 尾行裁剪**：
  - 2026-12-11 `emulator-5554` 实测确认 `exec:uiautomator dump /dev/stdout` 会在 `</hierarchy>` 后附带非 XML 尾行 `UI hierchary dumped to: /dev/stdout\n`（实测耗时约 `2.24 s`，而 `exec:screencap -p` 约 `0.71 s`）；客户端解析前**必须截取 `<hierarchy` 至最后一个 `</hierarchy>`**，否则标准 XML 解析器将报错；
  - `uiautomator` XML 属性 → 统一 `ElementNode`：
  - `resource-id` → `native_id`
  - `class` → `role`（归一化映射表，如 `android.widget.Button` → `button`）
  - `text` / `content-desc` → `name` / `value`
  - `bounds="[x1,y1][x2,y2]"` → `rect`（命名空间 `android_display_px`）
  - `clickable` / `scrollable` / `editable` / `focused` / `checked` → `states` 与 `actuators`
- **输入原语、防 Shell 注入与不重放**：
  - 支持固定白名单命令：`input tap <x> <y>`、`input swipe <x1> <y1> <x2> <y2> <ms>`、`input keyevent <keycode>`、`input text <sanitized>`（数值参数强制按 Rust 整数解析后格式化，杜绝拼接任意字符串）；
  - **`input text` 防 `/bin/sh` 注入硬约束**：ADB `shell` 通道经 Android `/bin/sh` 解析命令行，因此 `input text` 必须执行严格字符白名单（仅允许安全可见 ASCII 字符子集；空格按 Android `input text` 语义编码为 `%s`；**严格拒绝**一切 POSIX shell 元字符与控制符：`;`、`|`、`&`、`$`、`` ` ``、`(`、`)`、`<`、`>`、`\`、`"`、`'`、`*`、`?`、`[`、`]`、`~`、`#`、`\n`、`\r`、`\t`、NUL，且外层以 POSIX 单引号包裹验证后的参数）；任何非 ASCII 或不在白名单内的字符一律 **fail-closed 返回 `unsupported_text_characters`**，绝不静默丢字，也绝不把未净化文本交给 `/bin/sh`；
  - 每次派发前核对 `display_generation`（分辨率 + 方向 + 当前顶层 Activity/Window 摘要），旋转或尺寸变化即拒绝（`display_generation_mismatch`）；
  - 派发前落盘持久 reservation，断线不重放，占用独立 `TargetProtocolDomain(emulator-5554):X`，不阻塞宿主桌面；
  - **严禁暴露通用 `adb shell` 给 MCP 调用方**。

## 5. L1–L4 感知路由器与统一 `ElementGraph` Schema

### 5.1 分层路由与 L2 覆盖率判定

对每个 `observe` 请求，感知路由器按 target 与区域（ROI）逐层求值：

1. **L1 应用原生协议**：
   - 自有 Chrome（`--remote-debugging-pipe` + 独立 `user-data-dir`，现状见 `crates/rwi-agent/src/browser_content/pipe.rs:163`）或**经用户显式配置授权**且以调试管道启动的 Electron 应用 → CDP `DOMSnapshot` + `Accessibility.getPartialAXTree`；
   - **硬拒边界**：拒绝附着用户默认浏览器 profile，拒绝连接对外网络暴露的 CDP TCP 端口；
   - Android 模拟器 → `adb_uiautomator`。
2. **L2 OS 无障碍树**：macOS AX / Windows UIA（含 MSAA 代理）/ Linux AT-SPI2。
3. **L2 覆盖率评估（触发 L3 的门控）**：计算目标窗口视口面积中被 L2 叶子可交互/文本节点覆盖的占比 `l2_coverage_ratio`，以及是否存在大面积无子节点区域（`unexplained_roi_area >= 35%` 或显式 `Canvas`/`WebArea`/`OpenGL`/`Direct3D` 空白容器）：
   - 覆盖充足且调用方未显式要求视觉补充 → 仅返回 L1/L2；
   - 存在无树 ROI（如游戏画布、自绘图表、裸编译 Linux GUI、Tier H 宿主画面）→ **仅对该 ROI 裁剪并触发 L3**，将 L3 节点挂载到对应 L2 父容器下，绝不覆盖或篡改已有的 L1/L2 权威节点。
4. **L4 像素与动态流兜底**：L1–L3 均不可满足时提供 `capture_visual` / `live_image` 与 `Locator::Pixel`（以及后续 Thread 4 流式观察）。

### 5.2 统一 `ElementGraph` 节点 Schema

```json
{
  "element_id": "el_l3_004",
  "parent_id": "el_l2_canvas_01",
  "layer": "L3",                              // "L1" | "L2" | "L3" | "L4"
  "source": "vision_ocr_som",                 // "cdp_dom" | "adb_uiautomator" | "macos_ax" | "windows_uia" | "linux_atspi" | "vision_ocr_som" | "pixel_anchor"
  "assurance": "derived",                     // "authoritative" (仅 L1/L2) | "derived" (L3/L4)
  "role": "inferred:button",                  // L3 必须带 "inferred:" 前缀
  "name": "Export PNG",
  "bounds": {
    "space": "image_px",                      // "desktop_pt" | "image_px" | "android_display_px" | "cdp_css_px"
    "rect": [412, 218, 96, 32]
  },
  "som_mark": 14,                             // 可选，仅在返回给模型的预览图上渲染
  "actuators": ["pointer.click"],             // L3 绝不声明语义动作如 ax.press / uia.invoke
  "provenance": {
    "observation_ref": "obs_01J...",
    "target_id": "tgt_mac_win_8842",
    "window_generation": 12,
    "display_generation": 3,
    "frame_generation": 42,
    "confidence": 0.91,
    "model_id": "macos-vision-fast+icon-det-v3-mit",
    "image_sha256": "<hex>"
  }
}
```

- **权威性铁律**：`assurance == "derived"` 的节点**禁止**单独作为原生派发前置条件（不可替代窗口/焦点/generation 校验），且每次基于 L3 节点的点击/输入**必须**附带后验证步骤（重新采集 L1/L2 或局部 ROI 像素/OCR 差分）。

## 6. L3 结构化视觉中间层流水线（OCR + 控件检测 + SoM）

```mermaid
flowchart LR
  ROI["L2 无树 ROI 裁剪图<br/>(附 image_sha256 + ViewMapping)"] --> CACHE{"按 ROI hash<br/>命中缓存?"}
  CACHE -- 命中 --> MERGE["伪无障碍节点合并器"]
  CACHE -- 未命中 --> OCR["本机 OCR<br/>macOS: VNRecognizeTextRequest<br/>Win: Windows.Media.Ocr<br/>Linux: 本地 ONNX/FFI"]
  CACHE -- 未命中 --> DET["轻量控件/图标检测<br/>本地 ONNX (MIT/Apache 权重)"]
  OCR --> MERGE
  DET --> MERGE
  MERGE --> GRAPH["输出 derived ElementNode<br/>(inferred:* + confidence)"]
  GRAPH --> SOM["rwi-imaging SoM 渲染器<br/>仅绘制在返回给模型的预览图上<br/>绝不绘制到用户屏幕"]
```

### 6.1 平台推理实现与许可边界

| 能力 | macOS | Windows | Linux（Phase 2） | 约束 |
|---|---|---|---|---|
| 本地 OCR | Vision `VNRecognizeTextRequest`（原生 ObjC/FFI；2026-12-11 实测冷态 `accurate` 44.1 s / 热态 179.4 ms，`fast` 冷态 223.1 ms / 热态 87.4 ms → **默认 `fast`，`accurate` 须异步预热**） | WinRT `Windows.Media.Ocr.OcrEngine`（`windows` crate 原生 FFI；实测冷态 39.6 ms / 热态 5.0 ms；须在能力中如实回报 `AvailableRecognizerLanguages`，不得假设中文包必装） | 评估 `ort` + 开源权重或 Tesseract 原生 C FFI | 100% 本机离线，绝不上传图像到云端；结果强制 `assurance: "derived"` |
| 图标/控件检测 | 可选 Cargo feature `vision-onnx`（本地 ONNX Runtime） | 同左 | 同左 | 严查权重许可证：**拒绝 AGPL-3.0 权重**（如 OmniParser v2 原始 `icon_detect`），首选 MIT/Apache 许可权重（如 `icon_detect_v3` 或等效自审权重） |
| 模型分发 | 经 ADR 0006 **数据热更新**签名包（Ed25519 + SHA-256）按需下载到 `models/` | 同左 | 同左 | 不硬编码进核心二进制，避免体积膨胀 |

### 6.2 伪无障碍节点融合与 SoM 渲染契约

1. **几何融合**：
   - 将 OCR 文本行框与控件检测框按 IoU（阈值 `>= 0.35`）或包含关系合并：框内文本自动成为该检测控件的 `name`；孤立文本行生成 `inferred:text`；孤立图标生成 `inferred:icon_button`；
   - 按阅读序（从上到下、从左到右）分配连续整数 `som_mark`（`1..=N`，上限可配置默认 `128`，超限按面积与置信度截断并回报 `omitted_count`）。
2. **坐标映射与零屏幕污染**：
   - SoM 编号标签仅由 `crates/rwi-imaging` 在**返回给模型的预览图副本**上绘制（复用 `ViewMapping`，见 `crates/rwi-imaging/src/lib.rs:234-273`）；**严禁**在用户桌面上创建 overlay 窗口绘制编号；
   - 点击 `som_mark` 时经 `ViewMapping::original_point` → `original_to_desktop` 换算到目标坐标空间；映射任一环为 `None` 或越界直接 `fail-closed`（`mapping_unavailable` / `outside_view`）。
3. **性能预算与防跨目标缓存串用**：
   - ROI LRU 缓存（默认 32 条目）必须以复合键 `(target_id, window_generation, display_generation, roi_rect, image_sha256, model_id)` 索引，**严禁仅按 `image_sha256` 缓存**，且返回的每个派生节点强制重写当次 `observation_ref` 与 `frame_generation`，杜绝缓存跨目标或跨窗口几何代际复用；
   - 延迟与内存占用必须按 AGENTS.md 基准规则在目标硬件上实测，不在文档中虚构毫秒数。

## 7. 与 Thread 4（L4 动态视频流 / 游戏交互调研）的衔接边界

Thread 4 调研产出（`docs/research/2026-12-10-video-stream-animation-and-game-interaction-survey.md`）若推动 L4 扩展（如 `observe_stream`、环形回溯缓冲、事件差分摘要、相对指针/游戏手柄路径），须遵守以下三条架构接口契约：

1. **统一身份与代际**：流式帧与回溯片段必须携带与静态 `Observation` 相同的 `Identity`、`target_id`、`display_generation` 和 `window_generation`；
2. **证据不越权**：视频流帧、光流/变化区域或流式摘要均属 `assurance: "derived"`，不能绕过原生聚焦/租约前置条件；
3. **租约与预算受控**：任何高频连续动作循环必须在 ADR 0007 的显式租约与干扰仲裁状态机内运行，拥有独立的时间/步数预算并在检测到 `sustained_human` 或 `session_change` 时立即硬停。

## 8. 测试分层

| 层 | 内容 |
|---|---|
| 单元（离线） | ADB host 协议帧编解码与 `uiautomator` XML 解析；实体机硬拒规则四组合真值表（确保仅 `emulator-* && ro.boot.qemu==1` 放行）；`input text` 字符白名单与 shell 元字符注入拒收（`;`/`$(...)`/`\|`/反引号/换行/NUL）及 `%s` 空格编码；L2 覆盖率评分与 ROI 提取；OCR+检测框融合、`inferred:*` 前缀与 `derived` 权威约束；L3 复合缓存键防跨目标/跨窗口串用；SoM 标号到 `ViewMapping` 坐标逆映射与越界拒收 |
| 集成（离线，模拟驱动） | 模拟本地 ADB server 验证 `127.0.0.1:5037` 同 UID/SID 归属校验与不匹配拒连、`observe` + `tap` + 旋转后 `display_generation_mismatch` 拒绝；模拟 L2 空 Canvas 自动降级 L3 且不篡改 L2 兄弟节点；CDP 拒绝附着默认用户浏览器 profile；Tier H 最小化返回 `surface_unavailable_or_stale` |
| 白盒 | 检查 `crates/` 零 `Command::new("adb")` 与零云端 OCR 请求；检查 SoM 渲染仅操作内存图像缓冲区、零 OS 窗口/overlay 调用；检查模型权重许可证清单无 AGPL 违规 |
| 实机（需分配目标） | Parallels Win11 VM Tier G vs Tier H 并存与 `correlated` UUID 校验；本机 Android AVD（Nexus Droid/SDK 启动后）ADB 视图树与点击闭环；macOS Vision + Windows WinRT OCR 在 Canvas/自绘窗口上的 ROI 识别与后验证；Debian X11 VM `rwi-linux` AT-SPI2 + XTest 闭环 |
