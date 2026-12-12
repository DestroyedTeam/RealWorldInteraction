# ADR 0008：虚拟机和模拟器目标分级，以及 UIA 到纯 GUI 之间的感知中间层

日期：2026-12-10。状态：**提议（Proposed）**，等待 Track C 独立终审官审阅和用户确认。本文不是实现声明，本轮不改 `crates/`。

配套设计：[感知中间层与 VM/模拟器设计](../design/2026-12-10-perception-middle-layer-and-vm-targets.md)。分阶段里程碑：[架构演进路线图](../design/2026-12-10-architecture-evolution-roadmap.md)。

**范围**：Windows VM、Debian VM、`Nexus Droid` 管理的 Android 模拟器（AVD；任务书原称“Nexus Joy”经 2026-12-11 用户确认系语音识别口误）。**暂不考虑** iPhone Mirroring 和实体手机。

## 1. 背景：当前已核实事实

| 主题 | 事实 | 出处 |
|---|---|---|
| VM 定位 | ADR 0002 把 VM/RDP 定义为"部署和路由关系，不是单独的 OS 后端"。guest agent 和宿主画面代理是两个分级；宿主 VM 窗口最小化、RDP 断开、guest 锁屏是三个不同的场景 | `docs/adr/0002-headless-control-infrastructure-review.md:89,218` |
| 现有 VM | Parallels Win11 ARM64 guest 里运行它自己的 `rwi-agent.exe`，走 guest agent 路线。Parallels 只承担搭建和传字节，它的截图和输入不能替代已测试的操作 | `docs/m1-windows-observe.md:9,18,34`、`docs/windows-live-acceptance.md:8` |
| 宿主与 guest 绑定 | `Identity.guest` 目前恒为 `None`；Windows 端无法证明自己与 Parallels VM UUID 的关系 | `crates/rwi-windows/src/desktop.rs:209`、`crates/rwi-macos/src/session.rs:92`、`docs/m1-windows-observe.md:9` |
| Linux | 没有 Linux crate，也没有 AT-SPI 代码；"Debian"只出现在 CrossMacro 的历史事件计数里 | `docs/evidence.md:17,32,51` |
| Android | 未实现；仓库里搜不到 adb、uiautomator 或 emulator 的代码 | ADR 0002:216；对 `crates/` 做 grep |
| `Nexus Droid` | 本机已安装 `/Applications/Nexus Droid.app`（`dev.nexus.droid` 0.1.1）：它是一个基于 Android SDK AVD 的模拟器管理器，CLI 提供 `list/create/start/stop` 等子命令。**2026-12-11 用户已确认任务书中的“Nexus Joy”为语音识别口误，即指 `Nexus Droid`** | 本机 `Info.plist`、`nexus-droid --help`、2026-12-11 用户确认 |
| L1（CDP） | 只在 macOS 上、只对 RWI 自己启动的 Chrome：用 `--remote-debugging-pipe` 启动，读取 `DOMSnapshot`、`Accessibility.getPartialAXTree`，输入只有 hover 和左键单击。**明确不附着到用户自己的浏览器或 Electron** | `crates/rwi-agent/src/browser_content.rs:5`、`browser_content/pipe.rs:163,213-244`、`crates/rwi-core/src/device/catalog/browser.rs:36-60` |
| L2 | macOS 用 AX，Windows 用 UIA；MSAA 只作为零散的探测；没有 AT-SPI | `crates/rwi-macos/src/native/*`、`crates/rwi-windows/src/uia*.rs`、`uia.rs:144` |
| L3 | **完全没有**：没有 OCR、Vision 框架、`Windows.Media.Ocr`、图标检测或 SoM。macOS 后台调研文档明确警告：不能把 OCR 合成的节点当作 AX 权威 | 对 `crates/` 做 grep；`docs/research/2026-10-08-macos-background-survey.md:81,170,183` |
| L4 | 已有 `capture_visual`（不能用于定位）、`live_image`、`Locator::Pixel`、`view_id` 坐标映射，以及红点聚类的局部定位 | `docs/architecture/visual-observation-channel.md:6-10`、`crates/rwi-imaging/src/lib.rs:234-273`、`crates/rwi-core/src/pixel_anchor.rs:1-2` |
| 治理范围冲突 | 治理文档的竞品和 Issue 巡检"忽略纯 Android 和纯 Linux"；本 ADR 把它们纳入架构范围。两者针对的对象不同，但需要在治理文档里显式说明 | `docs/governance/rwi-autonomous-governance.md:61,75` |

## 2. 决策

### D1. 虚拟机和模拟器的三种接入分级

```mermaid
flowchart TB
  subgraph HOST["宿主 Mac (rwi-agent host)"]
    HV["Tier H: 宿主画面代理<br/>VM/模拟器窗口 = 像素 surface"]
    HP["Tier P: 平台协议通道<br/>ADB / 虚拟化管理协议"]
  end
  subgraph GUEST["Guest (Win VM / Debian VM)"]
    GA["Tier G: guest 内 rwi-agent<br/>原生 UIA / AT-SPI / 截图 / 输入"]
  end
  subgraph EMU["Android 模拟器 (AVD)"]
    ADBD["adbd + uiautomator"]
  end
  MCP["rwi-mcp adapter"] -- "RWI mTLS (ADR 0005)" --> GA
  MCP -- "RWI mTLS" --> HOST
  HP -- "adb server 127.0.0.1:5037" --> ADBD
```

| 分级 | 含义 | 能力上限 | 适用对象 | 优先级 |
|---|---|---|---|---|
| **Tier G**（guest agent） | 在 guest 里安装 `rwi-agent`，按一台独立设备配对（ADR 0005/0006） | 完整的原生树、截图、输入、租约，以及 guest 自己的会话身份 | Windows VM（已有）、Debian VM（需要 Linux 后端） | **首选** |
| **Tier P**（平台协议通道） | 宿主 agent 通过模拟器或虚拟化平台提供的协议通道操作 guest | 有结构化树和协议级输入，但没有 guest OS 的通用无障碍树 | Android 模拟器（ADB）；QEMU guest agent 等管理协议只用于身份和生命周期，**不用于 GUI 输入** [^qga] | 模拟器首选 |
| **Tier H**（宿主画面代理） | 把宿主上的 VM 或模拟器窗口当作像素 surface | 只有 L3/L4。没有 guest UIA 树；输入受 HID 捕获和缩放影响 | 没法装 agent 的临时场景；兜底 | 兜底 |

不变式：

- **三个分级是三种不同的 target**，绝不合并。宿主窗口 target 和 guest 原生 target 共享同一个 `Identity.guest`，**前提是绑定已被证明**（D2）；否则只能声明"正在操作宿主的远程画面"（ADR 0002 §3.5）。
- Tier H 的局限必须在能力描述里如实回报：
  - VM 窗口抓取了输入之后，宿主的合成事件经虚拟 HID 进入 guest，只在**前台**有效。向 VM 进程发 `CGEventPostToPid` 能不能进 guest **尚未核实**，所以 Tier H 的输入一律按 `DesktopDomain:X` 处理（ADR 0007）；
  - 不知道 guest 分辨率和缩放时，坐标映射的证据等级只能是 `derived`；
  - VM 窗口最小化或被遮挡时，截图不可用或已过时，必须标注出来。
- 模拟器管理器（`Nexus Droid`、Android Studio AVD Manager）**只是外部工具**，RWI 不依赖它，也不调用它。RWI 只附着到**已经在运行**的模拟器 serial，模拟器的启停由用户或调用方负责。管理器的代理、身份伪装、root 等功能与 RWI 无关，RWI 不使用。

### D2. 宿主与 guest 的身份绑定：证据分级

- guest agent 回报 VM 平台标识：
  - Windows 用 SMBIOS UUID（`Win32_ComputerSystemProduct.UUID`，经 WMI COM 原生 FFI 读取；2026-12-11 Win11 VM 实测确认 `wmic.exe` 已移除，且 WMI/CIM 返回的 `1D91CE65-B3EF-4BDD-A60C-5E556EE4AD4A` 与 Parallels 宿主 UUID 大小写无关精确匹配，无混合端序字节翻转）；
  - Linux 优先尝试只读 `/sys/class/dmi/id/product_uuid`（2026-12-11 Debian 13 VM 实测确认其值与 Parallels 宿主 UUID 精确一致，但默认权限为 `0400 root:root`，非 root 的 `systemd --user` agent 读取会得 `EACCES`；此时禁止提权至 root，改为结合非 root 可读的 `org.freedesktop.hostname1` D-Bus 虚拟化属性 `Chassis="vm"` / `HardwareVendor` / `VSockCID` 并诚实降级为 `binding_evidence: "unbound"` 或 `"asserted"`，仅在管理员经 udev 规则或只读 helper 显式授权读取 `product_uuid` 时方可晋升 `correlated`）。
  宿主侧通过平台提供的接口读取 VM UUID。
- 绑定的证据分级：
  - `unbound`：默认；
  - `asserted`：配置文件里声明了，但没有核对；
  - `correlated`：两侧 UUID 一致；
  - `attested`：硬件或平台证明。**本 ADR 不承诺实现这一级。**
- Android 模拟器必须**同时满足** ADB serial 以 `emulator-` 开头（例如 `emulator-5554`）**且** `ro.boot.qemu == "1"`（或 `ro.kernel.qemu == "1"`）方才作为模拟器身份放行；**任一条件不满足一律拒绝**（实体手机不在范围内）。
- 只有达到 `correlated` 及以上，才允许在 UI 和回执里把"宿主窗口画面"和"guest 原生目标"标成同一个 guest。

### D3. Debian VM：Linux guest agent 按能力分级

- 新增 Linux 平台驱动（未来的 `rwi-linux` crate，等有真实实现时再加入 workspace，ADR 0001/0002 §9），**纯 Rust 加原生 FFI**：
  - **2026-12-11 Debian 13 (trixie) VM 实测校正**：默认桌面会话已是 **GNOME Wayland（`Type=wayland`、`pipewire 1.4.2`、`libei1 1.3.901`、`at-spi2-core 2.56.2`、`Xwayland`）**而非原生 Xorg，且默认未预装 `xdg-desktop-portal-gnome`（仅装 `xdg-desktop-portal-gtk`，无法支撑 GNOME Wayland ScreenCast/RemoteDesktop）。因此路线按真实环境调整为：
  - **Wayland / GNOME Portal（Debian 13 默认主路线）**：用 `xdg-desktop-portal` 的 ScreenCast 和 RemoteDesktop，加 PipeWire 和 libei（ADR 0002 §8 已有定位）；2026-12-11 实测确认安装 `xdg-desktop-portal-gnome`（48.0-2）并重启用户 portal 服务后，`org.freedesktop.portal.ScreenCast` 与 `org.freedesktop.portal.RemoteDesktop` 即在普通用户 D-Bus 在线；`rwi-helper doctor` 必须检查 `xdg-desktop-portal-gnome` 是否就位，缺失时诚实回报 `portal_backend_missing`；全局窗口表或坐标无法证明时，标为 `unavailable`，不伪造。
  - **X11（显式 Xorg 会话并列路线）**：仅当目标 VM 显式切换到 X11 会话（或仅针对 XWayland 窗口）时启用：截图用 XGetImage 或 XShm、XComposite；输入用 XTest；窗口表用 EWMH。
  - **语义树（两条路线共用）**：AT-SPI2 走 D-Bus（Debian 13 实测 `org.a11y.Bus` 与 `org.freedesktop.a11y.Manager` 已随普通用户会话在线，且在 GTK4 `gnome-text-editor` 48.3 上实测通过 `EditableText.insertText` 完成纯 L2 语义编辑与回读；实测 GTK4/Adwaita 叶子 `text` 节点嵌套达 **23 层**，因此 AT-SPI2 遍历深度预算不得低于 `32`），可以用纯 Rust 的 `atspi` crate 族（基于 `zbus`）[^atspi][^atspi2]。
- 安装和更新沿用 ADR 0006（systemd `--user`），配对沿用 ADR 0005。

### D4. Android 模拟器：Tier P，ADB 原生协议驱动

- **宿主 agent 新增 `android-adb` 驱动**，每个获准的模拟器 serial 映射为一个独立的 target（`DeviceKind::AndroidEmulator`），拥有自己的资源域，不占用宿主的 `DesktopDomain`。
- **不去调用 `adb` 命令行子进程**：AGENTS.md 和 ADR 0002 禁止隐形子进程桥。改为用 Rust 实现 ADB host 协议客户端，与本机的 adb server（`127.0.0.1:5037`）通信。协议按 AOSP `packages/modules/adb` 的文档（OVERVIEW / SERVICES）[^adbproto] 实现。adb server 的生命周期属于用户安装的 SDK，不属于 RWI。**连接前必须核验 `127.0.0.1:5037` 监听进程归属同一 OS 用户 UID/SID**（无法证明或跨用户时 fail-closed 拒绝，防止共享主机上的本地端口劫持）。
- 观察：
  - `uiautomator dump /dev/stdout` 得到视图层级 XML，每个节点带 `resource-id`、`text`、`content-desc`、`bounds`、`clickable` 等字段 [^uia-android]，映射成统一元素图（D6）里 `source=adb_uiautomator` 的 L1 节点；**2026-12-11 `emulator-5554` 实测确认**：Android 会在 `</hierarchy>` 后追加非 XML 状态尾行 `UI hierchary dumped to: /dev/stdout\n`（且单次 dump 实测耗时约 `2.24 s`），解析器必须严格截取 `<hierarchy` 至 `</hierarchy>` 区间，否则将触发 XML 解析失败；
  - 截图用 `exec:screencap -p`（`emulator-5554` 实测约 `0.71 s`）；
  - 已知的限制要如实回报：dump 耗时在秒级，动画期间可能失败；`FLAG_SECURE` 窗口不能截图 [^flagsecure]。
- 输入：`input tap`、`swipe`、`text`、`keyevent`，坐标空间是 `android_display_px`。每次派发都要先校验 display 尺寸和方向的 generation，并按 ADR 0002 §6 记入不重放账本。**`input text` 经 Android `/bin/sh` 解释执行，必须实施严格可见 ASCII 字符白名单、空格转 `%s` 与零 shell 元字符注入防护**（拒绝 `;`、`|`、`&`、`$`、反引号、换行、NUL 等任何可触发 shell 解释的字符，无法安全表示的字符 fail-closed 拒绝，不静默丢字）。
- 后续可选：在设备端放一个 UiAutomator2 或 AccessibilityService 辅助组件，以获得更快的树和事件。它是 Android 侧的声明壳，受 ADR 0002 §11.3 约束（只能调用 Rust 核心，业务和截图输入逻辑不能偷偷迁过去），**需要单独评审，不进入首批里程碑**。
- 安全：ADB 等同于设备上的 shell。驱动只能操作 policy 白名单里的模拟器 serial；`shell` 能力**不暴露**成通用 exec，只使用上面列出的固定服务（ADR 0005 D8 的 exec 预留规则同样适用）。

### D5. 感知中间层：L1–L4 分层，统一为一个元素图

```mermaid
flowchart TB
  R["感知路由器 (per target)"]
  R --> L1["L1 应用原生协议<br/>CDP DOM/AX (自有浏览器/经授权的 Electron)<br/>ADB uiautomator (模拟器)"]
  R --> L2["L2 OS 无障碍树<br/>macOS AX / Windows UIA(+MSAA 代理) / Linux AT-SPI2"]
  R --> L3["L3 结构化视觉<br/>本地 OCR + 轻量控件检测 + SoM 标注 → 伪无障碍节点"]
  R --> L4["L4 像素 / 动态流兜底<br/>capture_visual / live_image / 衔接 L4 动态流观察调研"]
  L1 & L2 & L3 & L4 --> EG["统一元素图 ElementGraph<br/>source + assurance + actuators + 坐标命名空间 + 新鲜度"]
  EG --> ACT["执行路由: 语义动作优先 → 窗口定向事件 → 前台 HID → 像素点击(需后验证)"]
```

**层级职责与权威性**：

| 层 | 来源 | 语义权威 | 能否作为派发前置条件 | 动作路径 |
|---|---|---|---|---|
| L1 | CDP（`DOMSnapshot`、`Accessibility`）、ADB uiautomator | 高（应用自身的模型） | 能 | CDP `Input.*`、ADB `input` |
| L2 | AX、UIA（MSAA 经 UIA 代理）、AT-SPI2 | 高（OS 无障碍） | 能 | AX action、UIA pattern、AT-SPI Action |
| L3 | OCR 加检测器 | **派生**（`derived`） | **不能单独作为**，只能定位，派发后必须验证 | 像素或窗口定向的指针事件 |
| L4 | 原始像素或视频流 | 无 | 不能 | 像素点击，需要后验证 |

**路由规则**（每个 target、每个区域分别判断）：

1. 有可用的 L1 时优先用 L1。CDP 只用于 RWI 自己启动、带 `--remote-debugging-pipe` 和独立 user-data-dir 的浏览器，或者**经用户显式授权**、以调试管道启动的 Electron 应用。**禁止附着到用户日常使用的浏览器 profile**（Chrome 136 起，默认 user-data-dir 上本来也不再响应远程调试开关 [^chrome136]）。CDP 端口或管道等同于代码执行权限，不能对网络暴露。
2. 计算 L2 的覆盖分：节点数、具名节点比例、可交互节点比例，以及有没有大块 Canvas、Web 或 GL 区域没有子节点。覆盖足够就用 L2。
3. **只对 L2 覆盖不足的 ROI** 调用 L3。L3 的节点附在 L2 父节点之下，标为 `derived`，不覆盖 L2 已有的节点。
4. 前面都不可用时退到 L4。高频或动态画面的连续感知交给 L4 动态流观察调研方向（`observe_stream`、环形回溯缓冲，见下文的衔接说明）。

### D6. L3 结构化视觉中间层：本地、按需、只作为派生证据

- **OCR**：只做本机推理，不上传云端。
  - macOS 用 Vision 框架的 `VNRecognizeTextRequest`，支持中英文识别，有 fast 和 accurate 两档 [^vision]；**2026-12-11 macOS 27.3 实测**：`accurate` 首次冷启动（Neural Engine 模型加载）耗时高达 **`44.1 s`**（热态 `179.4 ms`），而 `fast` 冷态 `223.1 ms` / 热态 `87.4 ms`，因此默认必须采用 `fast` 档或在后台异步预热 `accurate`，严禁阻塞首次 `observe`；
  - Windows 用 WinRT 的 `Windows.Media.Ocr.OcrEngine`，经 `windows` crate FFI 调用 [^winocr]；**2026-12-11 Win11 VM 实测**：冷态 `39.6 ms` / 热态 `5.0 ms`，但 `AvailableRecognizerLanguages` 默认可能仅含 `["en-US"]`（未预装中文 OCR 包），能力声明与 `doctor` 必须如实回报可用语言列表；
  - 实测中双端 OCR 均出现字符微错（macOS `"Font size"` → `"-ont size"`，Windows `"L3"` → `"LB"`），进一步印证 L3 节点必须强制标为 `derived` 且不得单独充当派发前置条件；
  - Linux 在第二阶段评估本地 ONNX 推理（例如 `ort` crate 加 PaddleOCR 系模型），或 Tesseract 的原生 FFI。
- **控件和图标检测**：轻量 YOLO 类检测器，用 ONNX 本地推理，思路参考 OmniParser [^omniparser]。
  - **许可证约束**：OmniParser v2 的原始 `icon_detect` 权重是 AGPL-3.0，替代权重 `icon_detect_v3` 是 MIT [^omni-hf]。RWI 源码是 GPL-3.0-only，模型权重作为数据单独分发；选型前必须做许可证审查，首选 MIT 或 Apache 许可的权重。
  - 模型文件按 ADR 0006 的**数据热更新**分发，同样经过签名和哈希校验。
- **Set-of-Mark（SoM）** [^som]：
  - 标号**只画在返回给模型的预览图上**（由 `rwi-imaging` 渲染），**绝不画在用户屏幕上**；
  - 每个标号映射到 `view_id` 坐标和元素 id，复用现有 `ViewMapping`（`crates/rwi-imaging/src/lib.rs:234-273`）。
- **伪无障碍节点**：把 OCR 文本行、检测框、几何邻近关系组合成元素。
  - `role` 一律带 `inferred:` 前缀，`actions` 只给 `pointer.click` 这类像素动作；
  - 带上 `observation_ref`、`target_id`、`window_generation`、`display_generation`、`confidence`、`model_id` 和 `image_sha256`，防止缓存跨目标或跨窗口复用。
- **预算**：
  - 只在 ROI 上运行，按图像哈希缓存，只在显式请求或 L2 覆盖不足时触发；
  - 延迟和内存必须实测，不能凭语言或模型名推断（AGENTS.md）。
- 坐标契约：L3 节点的边界在"图像像素"命名空间里，换算到桌面坐标时沿用现有映射。映射证明不了就标 `unavailable`（ADR 0002 §5.3）。

### D7. 与 L4 动态视频流、Live 预览统一管线和游戏交互调研的接口

- L4 的扩展能力（连续流感知、环形回溯缓冲、事件化摘要、相对指针等）以专项调研结论为准。本 ADR 规定统一接口与 Live 预览演进约束（2026-12-13 吸收 Track C `AUDIT-20261213-002` / `RWI-TICKET-20261213-003` 实证根因）：
  1. 流式观察的帧必须携带与 `Observation` 相同的身份、target 和拓扑 generation；
  2. 由流推出的结论属于 `derived` 证据，不能当作原生派发前置条件；
  3. 高频动作环（如果以后实现）同样必须遵守 ADR 0007 的租约和干扰仲裁，并在租约内用独立的预算记账；
  4. **Live 预览宿主作用域与非侵入可见性**：优先使用 **Host 内联 MCP Apps（`show_live`, `host_image_only: true`）** 限定在当前激活会话内渲染；本地前台窗口操作默认**不弹出**全局原生悬浮 Live 窗；仅在**跨端远控**或**后台/被遮挡窗口**启用原生浮窗（`NSPanel` / Win32），且必须绑定操控方宿主 Harness 激活态（切至无关应用自动 `orderOut:` 隐藏，仅用户显式 Pin 时置顶，支持点击浮窗直切目标窗口），严禁全局无条件 `NSFloatingWindowLevel` / `orderFrontRegardless` 侵入无关应用或会话；
  5. **Live 预览中期连续帧池与 T4（`SCStream` / WGC）统一**：废除“每帧一次性 `SCScreenshotManager` + 2–3× 全分辨率无损 PNG 重编 + 每帧重型 AX/CG/NotificationCenter 探针 + 1500 ms `ViewGate` 串行 3-RPC”的轮询热路径，统一接入 **macOS `SCStream` / Windows WGC `FrameArrived` 连续帧池**——自适应 `5–15 FPS`、单槽丢旧帧（`1-slot drop-oldest`）、JPEG q60–70（`960–1280px`）直出、元数据/AX 探针降频缓存至 `2–3 s`、与 `context.gate` 排他锁彻底解耦（见 ADR 0007 §D3）；同时遵循**隐藏/空闲/视图失效即刻 `stopCapture`** 硬约束，杜绝 macOS 紫色录屏指示灯泄漏。
- 专项调研交付路径：`docs/research/2026-12-10-video-stream-animation-and-game-interaction-survey.md`（独立调研线产物 / PR #39；本 ADR 与之对齐连续帧池接口，不复制其内容）。

## 3. 后果

- 好处：
  - VM 和模拟器有明确的分级与身份规则，不会再把"操作宿主画面"误报成"取得了 guest 原生树"；
  - Android 模拟器获得结构化的 L1 通道；
  - 无障碍树缺失的区域（Canvas、游戏、裸编译的 Linux 程序）有了一致的 L3 降级路径，且不污染语义权威。
- 代价：
  - 需要新的 Linux 平台驱动、ADB 协议客户端和 L3 推理依赖（ONNX 运行时会显著增大二进制体积，可以考虑做成可选 feature）；
  - 要建立模型分发与许可证审查流程；
  - 治理文档的范围说明需要同步。
- 风险：
  - L3 误识别。对策：L3 结果标为 `derived`，派发前用 L1/L2 复核，没有 L1/L2 时派发后做像素或 OCR 复核，一律 fail-closed；
  - ADB dump 太慢，影响交互节奏。对策：按需调用加缓存，后续用设备端辅助组件替代（单独评审）。

## 4. 验收矩阵

| 编号 | 场景 | 通过条件 |
|---|---|---|
| V-01 | Win VM 同时有 Tier G 和 Tier H 两个 target | 两者不合并；绑定证据为 `correlated` 时才标同一 guest |
| V-02 | Tier H 下 VM 窗口最小化 | 截图标为不可用或过时，输入被拒绝 |
| V-03 | ADB 只允许模拟器 serial | 连接实体设备 serial 被拒绝 |
| V-04 | 模拟器旋转后用旧坐标派发 | 因 generation 校验失败而被拒，不重放 |
| V-05 | Canvas 区域的 L3 节点 | 标为 `derived`；不能作为前置条件；派发后有验证记录 |
| V-06 | 要求 CDP 附着到用户的默认浏览器 | 拒绝，并说明原因 |
| V-07 | Debian X11 guest agent | `targets`、`observe`、AT-SPI 树、XTest 输入各自独立验收，能力如实回报 |
| V-08 | SoM 标注 | 只出现在返回的预览图里，用户屏幕上没有任何绘制 |

## 5. 用户拍板记录与待确认项

1. **已确认（2026-12-11 · Q9）**：任务书原称“Nexus Joy”为语音识别口误，确认为本机 `Nexus Droid.app`（基于 AVD 的模拟器管理器）。RWI 保持仅通过 ADB serial 接入、与管理器零耦合。
2. **待确认（Q10）**：是否接受在治理文档中注明：巡检范围的"忽略 Android/Linux"不限制架构范围；Debian VM 和 Android 模拟器属于本 ADR 的范围（Track C 技术侧建议批准）。
3. **待确认（Q11）**：L3 引入 ONNX 运行时是做成可选 feature，还是默认编译进去（Track C 技术侧推荐可选 feature `vision-onnx`）。

## 参考

[^qga]: QEMU Guest Agent 文档，https://www.qemu.org/docs/master/interop/qemu-ga.html
[^atspi]: AT-SPI2（freedesktop.org），https://www.freedesktop.org/wiki/Accessibility/AT-SPI2/
[^atspi2]: `atspi` crate（Odilia 项目，基于 zbus 的纯 Rust 实现），https://crates.io/crates/atspi
[^adbproto]: AOSP `packages/modules/adb`（OVERVIEW.TXT / SERVICES.TXT 等协议文档），https://android.googlesource.com/platform/packages/modules/adb/
[^uia-android]: Android Developers, "UI Automator", https://developer.android.com/training/testing/other-components/ui-automator
[^flagsecure]: Android Developers, `WindowManager.LayoutParams.FLAG_SECURE`, https://developer.android.com/reference/android/view/WindowManager.LayoutParams#FLAG_SECURE
[^chrome136]: Chrome for Developers, "Changes to remote debugging switches to improve security"（Chrome 136），https://developer.chrome.com/blog/remote-debugging-port
[^vision]: Apple Developer, `VNRecognizeTextRequest`, https://developer.apple.com/documentation/vision/vnrecognizetextrequest
[^winocr]: Microsoft Learn, `Windows.Media.Ocr.OcrEngine`, https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine
[^omniparser]: Y. Lu et al., "OmniParser for Pure Vision Based GUI Agent", arXiv:2408.00203, https://arxiv.org/abs/2408.00203
[^omni-hf]: Hugging Face, microsoft/OmniParser-v2.0 模型卡（icon_detect 为 AGPL-3.0，icon_detect_v3 为 MIT），https://huggingface.co/microsoft/OmniParser-v2.0
[^som]: J. Yang et al., "Set-of-Mark Prompting Unleashes Extraordinary Visual Grounding in GPT-4V", arXiv:2310.11441, https://arxiv.org/abs/2310.11441
