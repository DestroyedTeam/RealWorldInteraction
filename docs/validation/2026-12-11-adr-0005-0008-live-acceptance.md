# ADR 0005–0008 真实多端环境架构前提实证验收报告（2026-12-11）

- **日期**：2026-12-11（UTC+8 01:55–02:05）
- **分支 / 基准**：`docs/architecture-adr-evolution`（基于 `origin/main` `5916a67`，零修改 `crates/` 源码）
- **安全边界**：全程只读/隔离探针，未改动任何现网生产服务（`RWI Agent.app`、`rwi-agent.exe`、LaunchAgent、计划任务、profile）；**严格 0 微信接触**（全部窗口与进程表均先校验无微信后才截图）；所有截图均压缩为 `<=1280px` JPEG 存于 `outputs/validation/2026-12-11-adr-0005-0008-live-acceptance/`（被 `.gitignore` 忽略，不提交原始大图入 Git）。
- **结论摘要**：**全部 5 个真实在线端点均完成实测**，并在实测中主动捕获 **4 处 ADR 纸面前提与真实 OS 行为的偏差**，已全部如实回写修正至 ADR 0006/0008 及配套设计文档。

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

## 3. 时间序实机截图证据索引（全部 `<=1280px` JPEG，0 微信）

全部截图位于 `outputs/validation/2026-12-11-adr-0005-0008-live-acceptance/`：

| 序号 | 文件名 | 端点 | 尺寸 / 体积 | 实测画面内容与验证点 |
|---|---|---|---|---|
| 01 | `01-android-initial.jpg` | `emulator-5554` | `576x1280` / `34.4 KB` | 初始 Android 13 桌面（`Fri, Dec 11`, `1:57`），确认清晰非黑屏、0 微信 |
| 02 | `02-android-settings.jpg` | `emulator-5554` | `576x1280` / `40.5 KB` | 隔离打开 Android Settings（`64` XML 节点，定位 `search_bar` 框） |
| 03 | `03-android-search-focused.jpg` | `emulator-5554` | `576x1280` / `31.0 KB` | 点击 `(540, 932)` 后 `EditText`（`open_search_view_edit_text`）聚焦就绪 |
| 04 | `04-android-text-readback.jpg` | `emulator-5554` | `576x1280` / `45.9 KB` | 经白名单编码发送 `'Display%ssize'` 后，搜索框显示 `Display size` 且匹配独立 XML 回读（`Display size` / `Font size` 等搜索结果清晰可见） |
| 05 | `05-debian13-vm.jpg` | `Debian 13` VM | `1280x777` / `12.6 KB` | Debian 13 (trixie) GNOME Wayland 桌面实况（顶部栏含无障碍与网络图标，0 微信） |
| 06 | `06-win11-vm.jpg` | `Windows 11` VM | `1280x777` / `9.6 KB` | 后台未呈现状态下 `prlctl capture` 宿主截图呈黑屏残条，对照同时段在线健康的 Tier G `rwi-agent.exe`，实证 Tier H 局限 |

## 4. 回写修正汇总

本次真机实证直接促成以下 4 处架构与设计文档的事实校准：
1. **ADR 0008 §D2 + 感知设计 §1.1**：修正 Linux `/sys/class/dmi/id/product_uuid` 默认 `0400 root:root` 导致非 root `rwi-agent` 读得 `EACCES` 的权限边界（严禁提权，降级 `unbound`/`asserted`）；记录 Windows 11 24H2+ 无 `wmic.exe` 且 WMI UUID 与 Parallels 宿主 UUID 精确匹配。
2. **ADR 0008 §D3 + 感知设计 §3**：修正 Debian 13 (trixie) 默认桌面为 **GNOME Wayland** 而非 X11，且需检查 `xdg-desktop-portal-gnome` 缺失（回报 `portal_backend_missing`）。
3. **ADR 0008 §D4 + 感知设计 §4.2**：补明 `uiautomator dump /dev/stdout` 尾行 `UI hierchary dumped to: /dev/stdout\n` 裁剪规则与实测秒级耗时（`~2.24 s` vs `screencap ~0.71 s`）。
4. **Helper 设计 §2.3**：补明 macOS ad-hoc 签名无显式 `designated =>` blob，需通过 `SecCodeCopySigningInformation` 读 `kSecCodeInfoUnique`（CDHash）核验。
