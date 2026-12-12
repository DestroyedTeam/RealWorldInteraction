# ADR 0005–0008 真实多端环境架构前提实证验收报告（2026-12-11）

- **日期**：2026-12-11（UTC+8 01:55–02:05）
- **分支 / 基准**：`docs/architecture-adr-evolution`（基于 `origin/main` `5916a67`，零修改 `crates/` 源码）
- **安全边界**：全程只读/隔离探针，未改动任何现网生产服务（`RWI Agent.app`、`rwi-agent.exe`、LaunchAgent、计划任务、profile）；**严格 0 微信接触**（全部窗口与进程表均先校验无微信后才截图）；所有截图均压缩为 `<=1280px` JPEG 存于 `outputs/validation/2026-12-11-adr-0005-0008-live-acceptance/`（被 `.gitignore` 忽略，不提交原始大图入 Git）。
- **结论摘要**：**全部 5 个真实在线端点均完成实测**，并依据用户最新授权在 `Debian 13` 补齐安装了 `xdg-desktop-portal-gnome` + `python3-pyatspi` + `gnome-text-editor` 完成真实 GNOME Wayland Portal 解锁与 GTK4 AT-SPI2 语义编辑闭环，同步完成 macOS Vision OCR（冷/热态）+ 内存 SoM 预览图与 Win11 原生 WinRT `Windows.Media.Ocr`（冷/热态）实测；全程主动捕获 **7 处 ADR 纸面前提与真实 OS 行为的偏差/工程边界**，已全部如实回写修正至 ADR 0006/0008 及配套设计文档。

## 1. 受测真实端点清单（5/5 在线实测）

| 端点 | 真实系统 / 标识 | 实测网络可达与延迟 | 生产 RWI 状态 / 归属 |
|---|---|---|---|
| `mac-host` | macOS 27.3（Build `26C60`），`uid=501` | `127.0.0.1:45129`（TCP `1.7 ms`） | `rwi-agent` PID `21292` 运行中，`service: healthy`，`device_protocol_version: 2` |
| `win-phys-x64` | 实体 Windows x86_64 | `192.168.31.156:45128`（LAN TCP `7.0 ms`） | `rwi-agent.exe` 在线，`availability: available`，`WinSta0\Default`，**`SessionId = 2`**（`wts:2:...:luid:0:28372e`） |
| `win11-vm` | Parallels Windows 11 ARM64（VM UUID `{1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a}`） | `10.211.55.3:45128`（Parallels 共享网 TCP `3.8 ms`） | `rwi-agent.exe` PID `2476` 运行中（计划任务 `RealComputerUse-Interactive-Agent` `State=4`），`WinSta0\Default`，`SessionId = 1`（`luid:0:42b46`） |
| `Debian 13` VM | Debian GNU/Linux 13 (trixie)，`6.12.107+deb13-arm64`（VM UUID `{731cdd5e-8d0e-45ea-990d-0ea781c72b0f}`） | `10.211.55.4:22`（Parallels 共享网 TCP `0.5 ms`） | 尚无 `rwi-linux`；实测 GNOME Wayland（`SESSION 2 Type=wayland`）+ PipeWire + AT-SPI2 在线 |
| `emulator-5554` | Android 13（`sdk_gphone64_arm64`，`1080x2400`，`420dpi`，`ROTATION_0`） | 本机 ADB Server `127.0.0.1:5037`（PID `69278`，`uid=501`） | 纯 TCP ADB host 协议直连验证通过；与 `/Applications/Nexus Droid.app` 零耦合 |

## 2. 分项实测结果与每步状态

### 2.1 ADR 0008：Android 模拟器（`emulator-5554`）与 `Nexus Droid.app` 解耦

证据文件：`01-adb-probe.json`、`02-adb-action-chain.json`（均经纯 TCP 直连 `127.0.0.1:5037`，零 `adb` CLI 子进程调用）。

| 步骤 | 实测动作 | 结果 / 实测指标 | 发现问题与处置 |
|---|---|---|---|
| A1 | 核验 `127.0.0.1:5037` 监听进程归属 | **PASS**：监听 PID `69278` 归属 `uid=501 == current_uid=501`（`same_uid_verified: true`） | 无 |
| A2 | 校验 `emulator-* && ro.boot.qemu==1` 实体机拒连门禁 | **PASS**：`serial="emulator-5554"`、`ro.boot.qemu="1"`、`ro.kernel.qemu="1"` → `gate_allowed: true` | 无 |
| A3 | 核实 `Nexus Droid.app` 解耦边界 | **PASS**：`NexusDroid`（PID `61235`）仅作为外部 AVD 管理器运行，探针未调用其 CLI 或 IPC，直连 ADB 协议完整闭环 | 无 |
| A4 | 原始协议 `exec:uiautomator dump /dev/stdout` + `exec:screencap -p` | **PASS（检出 Wire 尾行偏差）**：`uiautomator` 返回 `34` 节点、耗时 **`2238.5 ms`**；`screencap` 返回 `1080x2400` PNG（`1.37 MB`），耗时 **`714.9 ms`**，压缩为 `01-android-initial.jpg`（`576x1280`, `34.4 KB`） | **实测偏差 #1**：Android 在 `</hierarchy>` 后追加非 XML 尾行 `UI hierchary dumped to: /dev/stdout\n`（官方拼写即 `hierchary`）。已回写 ADR 0008 §D4 与感知设计 §4.2，强制解析前截取 `<hierarchy.. </hierarchy>` |
| A5 | `input text` 防 `/bin/sh` 注入白名单 6 项负例校验 | **PASS**：`hello;id`、`a$(whoami)`、`a\|b`、``a`id` ``、`a\nb`、`中文测试` 全部在触碰 ADB 前被 fail-closed 拒收为 `unsupported_text_characters` | 无 |
| A6 | 安全隔离界面单步操作链 + 独立 XML 回读 | **PASS**：① 打开 Android 设置（`64` 节点，`02-android-settings.jpg`）→ ② 按实时解析坐标 `(540, 932)` 点击 `search_bar` 聚焦 `EditText`（`03-android-search-focused.jpg`）→ ③ 发送单引号包裹 + `%s` 编码的 `'Display%ssize'`，独立 `uiautomator dump` 回读 `EditText.text == "Display size"`（`readback_matches_exact: true`，`04-android-text-readback.jpg`）→ ④ 发送 `KEYCODE_HOME` 还原桌面 | 无 |

### 2.2 ADR 0008：Debian 13 VM 与 Windows 11 VM 身份/显示栈实测

证据文件：`03-win11-vm-meta.json`、`05-debian13-vm.jpg`、`06-win11-vm.jpg`。

| 步骤 | 实测对象与动作 | 结果 / 实测指标 | 发现问题与处置 |
|---|---|---|---|
| V1 | `Windows 11` VM SMBIOS UUID vs Parallels 宿主 UUID | **PASS**：`Win32_ComputerSystemProduct.UUID = 1D91CE65-B3EF-4BDD-A60C-5E556EE4AD4A` 与 Parallels 宿主 `{1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a}` 大小写无关精确匹配（无混合端序字节翻转）；同时实测确认 Win11 24H2+ 已移除 `wmic.exe`，验证了 ADR 0008 选用原生 WMI COM FFI 的必要性 | 已将实测事实补充写入 ADR 0008 §D2 与感知设计 §1.1 |
| V2 | `Windows 11` VM 宿主截图（Tier H）vs Guest Agent（Tier G）对照 | **PASS（实证 Tier H 退化）**：`prlctl capture "Windows 11"` 产出的 `06-win11-vm.jpg`（`1280x777`, `9.5 KB`）在 VM 宿主窗口未前台呈现时呈 97% 黑屏，仅顶边有窗栏残条；同期 guest 内 `rwi-agent.exe`（Tier G）经 `10.211.55.3:45128` 保持 `availability: available` 与 `context_valid: true` | **直接实证 ADR 0008 §D1**：Tier H 宿主画面在 VM 窗口后台/最小化时不可靠，Tier G 为必选首选 |
| V3 | `Debian 13` VM `/sys/class/dmi/id/product_uuid` 权限与内容 | **检出权限偏差**：root 读取内容 `731cdd5e-8d0e-45ea-990d-0ea781c72b0f` 与 Parallels 宿主 UUID 精确一致，但文件权限为 **`-r-------- 1 root root`（`0400`）**，非 root 交互用户 `npqa`（`uid=1000`）读取返回 `Permission denied`；非 root 可读的 `org.freedesktop.hostname1` 提供 `Chassis="vm"`、`HardwareVendor="Parallels International GmbH."`、`VSockCID=3221225473` 但不含 `product_uuid` | **实测偏差 #2**：已回写 ADR 0008 §D2 与感知设计 §1.1，严禁非 root `rwi-agent` 提权读 DMI，无权限时诚实降级为 `unbound`/`asserted` |
| V4 | `Debian 13` VM 显示协议与 Portal/AT-SPI2 实测 | **检出默认显示栈偏差**：Debian 13 (trixie) 默认桌面为 **GNOME Wayland**（`SESSION 2 Type=wayland`、`gnome-shell`、`pipewire 1.4.2`、`libei1 1.3.901`、`at-spi2-core 2.56.2`、`org.a11y.Bus` 在线、`Xwayland`，见 `05-debian13-vm.jpg`），而非原生 Xorg；且默认仅安装 `xdg-desktop-portal-gtk 1.15.3`，**未预装 `xdg-desktop-portal-gnome`** | **实测偏差 #3**：已回写 ADR 0008 §D3 与感知设计 §3，将 Wayland/GNOME Portal 调整为 Debian 13 默认主路线，X11 标明仅适用于显式 Xorg 会话，并要求 `doctor` 缺失 GNOME portal 时回报 `portal_backend_missing` |

### 2.3 ADR 0006：macOS APFS 原子交换、ad-hoc 签名与 Windows 会话四元组

证据文件：`04-adr0006-macos-apfs-adhoc.json`、`03-win11-vm-meta.json`、`07-rwi-mcp-full-concurrent.json`。

| 步骤 | 实测动作 | 结果 / 实测指标 | 发现问题与处置 |
|---|---|---|---|
| H1 | 现网 `RWI Agent.app` 与 LaunchAgent 只读核查 | **PASS**：真实 `CFBundleIdentifier = com.destroyedteam.real-world-interaction.agent`，LaunchAgent Label `com.destroyedteam.real-world-interaction.rwi-agent`（`KeepAlive=false`，`state=running`，`pid=21292`），现网 DR 为 `identifier "com.destroyedteam.real-world-interaction.agent" and certificate leaf = H"24b346a95ec8f450f7d8433a2e1876568dbcb2f8"`（`Authority=RWI Local Development`） | 核实与修订后 ADR 0006 100% 一致 |
| H2 | 隔离目录实测 APFS `renameatx_np(RENAME_SWAP)` + `codesign -s -` ad-hoc | **PASS（检出 ad-hoc DR 格式细节）**：在 `/dev/disk3s1`（APFS）`/tmp` 隔离目录将 `0.6.0` 与 `0.6.1` 两个真 Mach-O `.app` 执行 `renameatx_np(AT_FDCWD, staging, AT_FDCWD, active, RENAME_SWAP)`，返回 `rc=0, errno=0`，耗时 **`2.419 ms`**，inode（`196276774` ↔ `196276790`）原子互换，`active/RWI Agent.app` 保持真实目录（非 symlink），`codesign --verify --deep --strict` 返回 `0`；两个版本 ad-hoc 隐式 CDHash 由 `7aea5256...` 变为 `66927bf4...` | **实测偏差 #4**：ad-hoc 签名 bundle 不含显式 `designated =>` blob，`codesign -dr -` 仅输出注释态 `# designated => cdhash H"..."`；已回写 Helper 设计 §2.3，要求通过 `SecCodeCopySigningInformation` 读取 `kSecCodeInfoUnique`（CDHash）校验 |
| H3 | 实体 `win-phys-x64` 与 `win11-vm` 会话元数据核查 | **PASS**：① `win11-vm`：`SessionId=1`、`LogonId LUID=0:42b46`（十进制 `273222`，与 `Win32_LogonSession` 精确一致）、`WinSta0\Default`，运行于内容寻址目录 `agent-1c78da44...\rwi-agent.exe`；② `win-phys-x64`（`192.168.31.156:45128`）：**`SessionId=2`**、`LogonId LUID=0:28372e`、`WinSta0\Default` | 实证 Windows 交互会话并非固定 Session 1，直接支撑 ADR 0006 Named Pipe 动态四元组绑定（`SID + SessionId + LogonId LUID + WinSta/Desktop`） |

### 2.4 ADR 0005 & 0007：跨网连通、只读 `CGEventTap` 与多控制器并发观测

证据文件：`05-rwi-mcp-multi-controller.json`、`06-adr0007-macos-eventtap.json`、`07-rwi-mcp-full-concurrent.json`。

| 步骤 | 实测动作 | 结果 / 实测指标 | 发现问题与处置 |
|---|---|---|---|
| N1 | 跨网与虚拟网路由可达性 | **PASS**：`mac-host`（loopback `1.7 ms`）、`win11-vm`（Parallels 虚拟网 `3.8 ms`）、`win-phys-x64`（局域网 `7.0 ms`）、`debian13-vm`（Parallels 虚拟网 `0.5 ms`）全可达；`win-phys-x64` 经 `rwi-mcp` `computer.discover` 返回 `8` 个窗口、`is_error: false`、`zero_wechat_verified: true` | 无 |
| N2 | 双控制器并发只读 `rwi-mcp` 观测（同时拉起 `controller-A` 与 `controller-B` 覆盖全部 3 个已配对端点） | **PASS**：`controller-A` 总耗时 `94.5 ms`、`controller-B` 总耗时 `109.7 ms`，并发总墙钟仅 **`113.5 ms`**（确认真实时间重叠）；双方对 `mac-host`、`win11-vm`、`win-phys-x64` 全部返回 `availability: available`、`service: healthy`、一致的 `instance` ID，零阻塞零错误；同时实证当前 Describe 尚无 `build_version`/`exe_sha256`/`interference_detection`/`concurrency_lanes` 字段（与 ADR 0006/0007 现状盘点完全一致） | 无 |
| N3 | macOS 27.3 只读 `CGEventTap(kCGEventTapOptionListenOnly)` 与 `CGEventSourceSecondsSinceLastEventType` 实测 | **PASS**：`CGPreflightListenEventAccess() == true` 时 `CGEventTapCreate(kCGHIDEventTap, kCGHeadInsertEventTap, kCGEventTapOptionListenOnly, ...)` 成功创建有效 Tap（`created: true`）；`CGEventSourceSecondsSinceLastEventType` 仅返回 `CFTimeInterval` 秒数（`192.828s` / `473.828s` / `4797.328s`），无事件对象或 PID | 实证与 ADR 0007 §D5（P2-1 修订后）完全一致 |

### 2.5 补齐依赖后的深化实测（Debian 13 Portal+GTK4 AT-SPI2、macOS Vision OCR+SoM、Win11 WinRT OCR）

证据文件：`08-macos-vision-ocr.json`、`08-macos-l3-vision-som-preview.jpg`、`09-win11-winrt-ocr.json`、`10-debian13-atspi-gtk.json`、`07-debian13-gtk-atspi.jpg`。

| 步骤 | 实测对象与动作 | 结果 / 实测指标 | 发现问题与处置 |
|---|---|---|---|
| D1 | `Debian 13` 补装 `xdg-desktop-portal-gnome 48.0-2` + `python3-pyatspi 2.46.1-1` + `gnome-text-editor 48.3-3` 并重启用户 portal 服务 | **PASS**：重启 `xdg-desktop-portal.service` 后，`org.freedesktop.portal.ScreenCast` 与 `org.freedesktop.portal.RemoteDesktop` 立即在 `npqa` 用户 D-Bus 在线 | 直接实证补装 GNOME portal 后端是 Debian 13 Wayland 截图/远控的必要前置条件 |
| D2 | `Debian 13` GNOME Wayland 隔离启动 GTK4 `gnome-text-editor --standalone /tmp/rwi-debian-atspi-probe.txt`，遍历 AT-SPI2 树并执行纯 L2 `EditableText.insertText` 语义编辑 + 独立回读 | **PASS（检出 GTK4 深度边界）**：遍历 `83` 个真实 AT-SPI2 节点，定位叶子 `text` 节点于 **`depth = 23`**，编辑前 `"RWI_DEBIAN13_INITIAL"` → `insertText("RWI_ATSPI_EDITED_OK")` 返回 `insert_ok: true` → 独立回读 `"RWI_DEBIAN13_INITIALRWI_ATSPI_EDITED_OK"`（`readback_matches: true`，零 XTest/HID），测后自动关闭窗口并删除临时文件 | **实测偏差 #5**：GTK4/Adwaita 叶子 `text` 深度达 **23 层**（原 14 层上限会漏检），已回写 ADR 0008 §D3 与感知设计 §3 要求 AT-SPI2 深度预算 `>= 32`；同时实测 `prlctl capture` 在未前台呈现的 Debian 13 VM 上返回 `Dec 10 6:11 PM` 冻结旧帧（`07-debian13-gtk-atspi.jpg`），进一步印证 Tier G 必要性 |
| M1 | `mac-host` 原生 Apple Vision `VNRecognizeTextRequest`（`["en-US", "zh-Hans"]`）对 `04-android-text-readback.jpg` 做冷/热态实测 + 内存 SoM 渲染 | **PASS（检出冷态 44s 延迟与字符噪声）**：冷态 `.fast = 223.1 ms`（17 框）、**`.accurate = 44,126.1 ms`（44.1 s！）**（23 框）；热态 `.fast = 87.4 ms`、`.accurate = 179.4 ms`；内存渲染 `23` 个编号框生成 `08-macos-l3-vision-som-preview.jpg`（`64.1 KB`，零屏幕绘制）；观察到 `"Font size"` 被识为 `"-ont size"` | **实测偏差 #6**：已回写 ADR 0008 §D6 与感知设计 §6.1，强制默认使用 `fast`（或后台异步预热 `accurate`）防止首次 `observe` 卡顿 44 秒，并强化 `assurance: "derived"` 约束 |
| W1 | `Windows 11` VM 原生 WinRT `Windows.Media.Ocr.OcrEngine` 离屏文本位图冷/热态实测 | **PASS（检出语言包边界与字符噪声）**：`cold_ocr_ms = 39.6 ms`、**`warm_ocr_ms = 5.0 ms`**，识别结果 `"RWI LB WinRT OCR Test 2026 Export PNG Display size"`（`"L3"` 误识为 `"LB"`）；`AvailableRecognizerLanguages = ["en-US"]`（未预装 `zh-Hans-CN`） | **实测偏差 #7**：已回写 ADR 0008 §D6 与感知设计 §6.1，要求能力声明与 `doctor` 如实回报可用 OCR 语言列表，不得假设中文 OCR 必装 |

## 3. 时间序实机截图证据索引（全部 `<=1280px` JPEG，0 微信）

全部截图位于 `outputs/validation/2026-12-11-adr-0005-0008-live-acceptance/`：

| 序号 | 文件名 | 端点 | 尺寸 / 体积 | 实测画面内容与验证点 |
|---|---|---|---|---|
| 01 | `01-android-initial.jpg` | `emulator-5554` | `576x1280` / `34.4 KB` | 初始 Android 13 桌面（`Fri, Dec 11`, `1:57`），确认清晰非黑屏、0 微信 |
| 02 | `02-android-settings.jpg` | `emulator-5554` | `576x1280` / `40.5 KB` | 隔离打开 Android Settings（`64` XML 节点，定位 `search_bar` 框） |
| 03 | `03-android-search-focused.jpg` | `emulator-5554` | `576x1280` / `31.0 KB` | 点击 `(540, 932)` 后 `EditText`（`open_search_view_edit_text`）聚焦就绪 |
| 04 | `04-android-text-readback.jpg` | `emulator-5554` | `576x1280` / `45.9 KB` | 经白名单编码发送 `'Display%ssize'` 后，搜索框显示 `Display size` 且匹配独立 XML 回读（`Display size` / `Font size` 等搜索结果清晰可见） |
| 05 | `05-debian13-vm.jpg` | `Debian 13` VM | `1280x777` / `12.6 KB` | Debian 13 (trixie) GNOME Wayland 桌面初始实况（顶部栏含无障碍与网络图标，0 微信） |
| 06 | `06-win11-vm.jpg` | `Windows 11` VM | `1280x777` / `9.6 KB` | 后台未呈现状态下 `prlctl capture` 宿主截图呈黑屏残条，对照同时段在线健康的 Tier G `rwi-agent.exe`，实证 Tier H 局限 |
| 07 | `07-debian13-gtk-atspi.jpg` | `Debian 13` VM | `1280x777` / `12.8 KB` | 同批 GTK4 `gnome-text-editor` AT-SPI2 语义编辑成功（见 `10-debian13-atspi-gtk.json`）期间宿主 `prlctl capture` 实拍，画面冻结在 `Dec 10 6:11 PM` 旧帧，进一步实证未前台呈现 VM 的宿主帧缓冲陈旧性 |
| 08 | `08-macos-l3-vision-som-preview.jpg` | `mac-host`（L3 内存渲染） | `576x1280` / `64.1 KB` | 原生 Apple Vision `VNRecognizeTextRequest` 识别的 `23` 个派生文本节点及内存绘制的红框编号 SoM 预览图（用户屏幕零绘制；清晰展示 `Display size`、`Lock screen` 与 `#8` `"-ont size"` OCR 噪声） |

## 4. 回写修正汇总

本次真机实证直接促成以下 7 处架构与设计文档的事实校准：
1. **ADR 0008 §D2 + 感知设计 §1.1**：修正 Linux `/sys/class/dmi/id/product_uuid` 默认 `0400 root:root` 导致非 root `rwi-agent` 读得 `EACCES` 的权限边界（严禁提权，降级 `unbound`/`asserted`）；记录 Windows 11 24H2+ 无 `wmic.exe` 且 WMI UUID 与 Parallels 宿主 UUID 精确匹配。
2. **ADR 0008 §D3 + 感知设计 §3**：修正 Debian 13 (trixie) 默认桌面为 **GNOME Wayland** 而非 X11；实测补装 `xdg-desktop-portal-gnome` 即可解锁 `ScreenCast`/`RemoteDesktop` D-Bus 接口，缺失时 `doctor` 须回报 `portal_backend_missing`。
3. **ADR 0008 §D4 + 感知设计 §4.2**：补明 `uiautomator dump /dev/stdout` 尾行 `UI hierchary dumped to: /dev/stdout\n` 裁剪规则与实测秒级耗时（`~2.24 s` vs `screencap ~0.71 s`）。
4. **Helper 设计 §2.3**：补明 macOS ad-hoc 签名无显式 `designated =>` blob，需通过 `SecCodeCopySigningInformation` 读 `kSecCodeInfoUnique`（CDHash）核验。
5. **ADR 0008 §D3 + 感知设计 §3**：记录实测 GTK4/Adwaita 叶子 `text` 节点 AT-SPI2 嵌套达 **23 层**，规定 `rwi-linux` AT-SPI2 遍历深度预算 `>= 32`。
6. **ADR 0008 §D6 + 感知设计 §6.1**：记录 macOS Vision OCR 冷态 `accurate` 耗时 **44.1 s**（热态 `179.4 ms`、`fast` 热态 `87.4 ms`），规定默认使用 `fast` 档或后台异步预热 `accurate`。
7. **ADR 0008 §D6 + 感知设计 §6.1**：记录 Win11 WinRT `Windows.Media.Ocr` 热态 `5.0 ms` 但默认可能仅装 `["en-US"]`，规定能力面板与 `doctor` 如实回报 `AvailableRecognizerLanguages`；并由双端 OCR 实测字符微错进一步强化 `assurance: "derived"`。


## 5. ADR 0005 跨网续测补充（`PARTIAL / EVIDENCE ONLY` · 已正式登记 `ADR0005-CROSSNET-DEFERRED-FINAL` 终门禁）

> **治理裁决状态（2026-12-13 · Track C `AUDIT-20261213-001` `APPROVE`）**：
> 本节记录的 FRP STCP 实验仅保留 **`PARTIAL / EVIDENCE ONLY`** 效力，**绝不标为 `PASS`**。按用户要求与 Track C 正式裁决，**`ADR0005-CROSSNET-DEFERRED-FINAL`** 已登记入治理台账：真实跨网验收进入 **`DEFERRED / FROZEN (FINAL GATE)`**，在所有非跨网实机验收（LAN / VM / Android / 桌面应用 / Helper / 租约）闭环前不再触碰端点网络、端口、防火墙或会话，不阻断其他验收线。

- **实测路径（隔离 Parallels 同网段实验，非公网跨地域实测）**：Mac `10.211.55.2` → Debian 13 中继 `10.211.55.4`（`frps v0.72.0`）；Win11 VM `10.211.55.3:45128`（`frpc` STCP 出站）；Mac visitor `127.0.0.1:46128`。**未连接任何公网 VPS/ECS**，未读取 `~/.ssh/config` 云端目标。
- **已验证的部分传输/安全属性（仅作局部证据）**：
  - 入站封锁负例：Win11 临时规则阻断 Mac 到 `10.211.55.3:45128` 后，TCP probe 超时 `2001.7 ms`，RWI `targets` 报错（`direct_blocked_verified = true`）。
  - FRP 通道层：visitor TCP 可达（本机 RTT `0.3 ms`）；`computer.targets` `50.4 ms`、`discover` `999.7 ms`，观测到与直连相同的 `agent instance` 及复用的 SPKI pin。
  - 中继密文与防 MITM：Debian 中继 pcap `849,347 bytes` 中 5 项协议/业务明文标记均零命中（`zero_plaintext_verified = true`）；伪造 TLS 终结证书握手被内层 mTLS + `agent_pin` 硬拒并报 `certificate unknown`（`hard_rejected_verified = true`）。
- **未通过项（不得判定完整 E2E PASS）**：
  - 同一份记录中 `direct_still_blocked_during_test = false`，不能声称 FRP 操作期间直连路径持续被阻断；
  - `computer.set_text` 返回错误（`set_text_is_error = true`, `8029.0 ms`），独立 UIA 回读不匹配，前后截图均显示原始 `RWI_CROSSNET_INITIAL` 未变；
  - 无上海↔北京公网异地跨 NAT、无真实 CGNAT/P2P 打洞、无 T4 反向 `PARK`/`CLAIM` 原型、无断线不重放实测。
- **事故复盘与清理恢复（诚实记录）**：
  - 清理确认：实验结束后 Win11 直连 TCP 已恢复（`1.6 ms`），临时防火墙规则为 `RULE_ABSENT`，`frpc` 已停止，Debian 临时 `frps` 与 pcap 文件已清理。
  - 进程误杀与恢复：复核发现旧实验脚本清理逻辑按进程名终止了 VM 内所有 Notepad 进程而非仅测试 PID，而截图显示存在多个 Notepad 标签页；在用户指出后已清理误起在 Session 0 的不可见进程（PID `10420`），并通过一次性交互计划任务在用户交互会话重新打开 Notepad（`WinSta0\Default`、`Session 1`、PID `6828`，可见窗口 `rwi-adr0005-crossnet.txt - Notepad`），聚焦因 RWI 前台变化保护未强行抢焦。诚实说明：此前强制结束进程可能影响未保存标签页，无法保证旧会话未保存内容完全恢复。
- **终门禁准入约束（`ADR0005-CROSSNET-DEFERRED-FINAL`）**：
  1. 待其他实机验收全部闭环后重启跨网终门禁，按 **P2P/Overlay（Tailscale/WireGuard）→ ICE/STUN/QUIC（若可用）→ T4 `PARK`/`CLAIM` → relay fallback → 控制与 `transfer.*` 独立回读 → MITM/不重放** 顺序执行（FRP STCP 仅作可选兼容项，非默认方案）；
  2. 任何公网 VPS/ECS 须经用户另行显式授权，此前严禁读取或连接 `~/.ssh/config` 云端目标；
  3. 后续跨网脚本必须使用独立隔离 fixture、记录本次启动 PID 并严格按 PID 清理，禁止按进程名清杀应用。
- **证据文件**：`outputs/validation/2026-12-11-adr-0005-0008-live-acceptance/11-adr0005-t3-frp-stcp-and-mitm.json`；时间序截图 `09-frp-stcp-win11-notepad-before.jpg`、`10-frp-stcp-win11-notepad-after.jpg`（均 `1280x727` JPEG，0 微信）。
