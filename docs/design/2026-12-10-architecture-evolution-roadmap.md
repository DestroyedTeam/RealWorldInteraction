# 架构演进路线图（ADR 0005 – ADR 0008）

日期：2026-12-10（2026-12-11 补录 5 端点真机架构前提实证与用户 Q4/Q5/Q9 拍板；2026-12-13 补录跨网优先级纠偏、Track C `AUDIT-20261213-001` `ADR0005-CROSSNET-DEFERRED-FINAL` 终门禁裁决与 MCP/Agent/Skills 锁步约束）。状态：**提议（Proposed）**，综合 [ADR 0005](../adr/0005-cross-network-transport-and-auxiliary-channels.md)、[ADR 0006](../adr/0006-rwi-helper-supervisor-and-signed-updates.md)、[ADR 0007](../adr/0007-controller-topology-and-concurrent-input-leases.md) 与 [ADR 0008](../adr/0008-vm-emulator-targets-and-perception-middle-layer.md) 的分阶段落地里程碑与协作边界。五端点真实环境前提实证见 [2026-12-11 架构前提实证验收报告](../validation/2026-12-11-adr-0005-0008-live-acceptance.md)。本路线图不代表任何研发里程碑已开始编码或通过完整产品验收。

## 1. 架构演进总览与依赖关系

```mermaid
flowchart LR
  P0["Phase 0<br/>架构评审与门禁基线<br/>(产品边界静态门禁 / Describe版本字段 / 治理文档对齐)"]
  P1["Phase 1<br/>安全基座与本机配对<br/>(ADR 0005 D4/D5/D7 + ADR 0006 IPC/排空)"]
  P2["Phase 2<br/>多粒度租约与前台仲裁<br/>(ADR 0007 D1-D6)"]
  P3["Phase 3<br/>跨网穿透、Helper与一键引导<br/>(ADR 0005 D2/D3/D6/D8 + ADR 0006 D1-D7)"]
  P4["Phase 4<br/>L3视觉中间层与Android模拟器<br/>(ADR 0008 D1/D2/D4/D5/D6)"]
  P5["Phase 5<br/>Debian VM与高阶演进<br/>(ADR 0008 D3 rwi-linux + ADR 0005 R2 QUIC/WS)"]

  P0 --> P1
  P1 --> P2
  P1 --> P3
  P2 --> P3
  P2 --> P4
  P3 --> P4
  P4 --> P5
```

- **核心约束延续**：
  - 全部阶段严格遵守 [ADR 0001](../adr/0001-rust-workspace-boundaries.md) 与 [ADR 0002](../adr/0002-headless-control-infrastructure-review.md)：纯 Rust 后端 + 原生 FFI、零 Python/PowerShell/AppleScript 桥接、无业务任务耦合、输入绝不自动重放。
  - **严格产品边界**：Magpie 代理与远程桌面工具（UU 远程 / 向日葵 / ToDesk / RustDesk）**永不进入**任何阶段的 RWI 产品依赖图或运行时链路。

## 2. 分阶段里程碑与验收门禁

### Phase 0：评审冻结与架构治理门禁（先决条件）

- **范围**：
  - Track C 独立终审官审阅并批准 ADR 0005–0008 及配套设计文档，用户拍板 §5 开放决策；
  - `tools/check_architecture.py` 新增规则：`crates/` 禁止出现 `magpie` 标识；
  - 同步更新 `docs/governance/rwi-autonomous-governance.md`，明确“竞品/Issue 巡检聚焦 macOS/Windows”不限制 ADR 0008 的 Debian VM 与 Android 模拟器架构范围；
  - Describe 与 `computer.targets` 新增 `build_version`、`exe_sha256`、`helper_version`、`protocol_features`、`update_channel` 与 MCP/Agent 版本漂移显式告警（只读字段，保持 `device_protocol_version = 2`），并建立多 Harness Skills 原子锁步同步脚本（对齐 `AUDIT-20261213-001` Rubric v1.16-1）。
- **准出门禁**：`cargo fmt/test/clippy`、`check_architecture.py` 全绿，终审官 PASS。

### Phase 1：安全基座——去中心化密钥、细粒度授权、即时吊销与排空 IPC

- **对应决策**：ADR 0005 D4/D5/D7、ADR 0006 D3/D5（Agent 侧基础）。
- **交付项**：
  1. `rwi-link-trust`：本机独立生成 CA/leaf 密钥（私钥永不出设备）、SPAKE2（RFC 9382）配对码协议与迁移工具（清除被控端旧 CA 私钥）；
  2. `rwi-agent`：`exposure` 显式白名单（默认 `loopback`，拒绝隐式 `0.0.0.0`）、握手前限速、细粒度 `principals` 授权模型、热加载 `revocations` 与 `audit/transport.jsonl`；
  3. `rwi-agent`：本机受保护管理 IPC（UDS `0600`+`LOCAL_PEERCRED` / Windows Named Pipe+SID DACL），实现 `admin.status`、`admin.drain`、`admin.reload_policy`、`admin.shutdown`（补齐 SIGTERM 处理）。
- **验收对应**：ADR 0005 `X-05`、`X-06`、`X-08`、`X-09`；ADR 0006 `U-04`。

### Phase 2：多粒度输入租约、Fencing Token 与前台防误触仲裁

- **对应决策**：ADR 0007 D1–D6。
- **交付项**：
  1. `rwi-core` / `rwi-agent`：拆分全局 `InputDomain` 为 `DesktopDomain → ProcessFocusDomain → WindowLane` + 正交 `ClipboardDomain` / `TargetProtocolDomain`，实现 IS/IX/S/X 意向锁与 Writer-Barrier FIFO；
  2. 持久化单调 `fencing_token`、`computer.claim` 续期、解除派发期 `LeaseBook` 长时间持锁、基于被控端 `priority_class` 与 `preempt` 授权的抢占及 `desktop_busy` 隐私脱敏；
  3. `rwi-macos` / `rwi-windows`：事件源 PID 精准自排除、Windows 低级钩子（`LLMHF_INJECTED`/`LLKHF_INJECTED`）区分物理输入 vs 外部 CUA 注入、干扰分类状态机（`noise`/`transient`/`sustained_human`/`external_automation`/`session_change`）、`interference_policy` 单向收紧校验与 `interference_trace` 回执；
  4. 实测验证 macOS AX 后台并发与 Windows 各 UIA pattern 的 `background_isolated` 证据等级（无证据者保守保留 `Desktop:X`）。
- **验收对应**：ADR 0007 `L-01` – `L-09`（含真实人工竞争输入与系统通知瞬态恢复实机验收）。

### Phase 3：跨网穿透（T2/T4）、受控辅助通道、`RWI Helper` 与一键引导

- **对应决策**：ADR 0005 D1–D3/D6/D8、ADR 0006 D1–D7。
- **交付项**：
  1. `rwi-native-link` / `rwi-mcp`：Profile 多路径候选（`lan`/`overlay`/`forward`/`reverse`）只探测不双发选路、Agent 反向出站 R1 预拨连接池及可选自托管盲中继 `rwi-relay`；
  2. `transfer.*`（独立 ALPN 分块断点续传 + SHA-256 + 原子 rename + OS quarantine/Zone.Identifier）与 `clipboard.*`（显式读写 + 敏感标记拒读 + `request_id` 不重放）；
  3. `rwi-helper` 二进制与 OS 托管集成（macOS `SMAppService`/独立 LaunchAgent + 防 LaunchServices 重复归档；Windows 用户级计划任务 + 内容寻址切换）；
  4. Ed25519 + SHA-256 精简 TUF 验签、DR 变更强制降级 `cold`、原子 `current.json` 切换 + 自动回滚与 24h 熔断、AI 防自批确认（`rwi.consent.dialog` 拒绝门禁）；
  5. CI 跨平台打包工作流与 `rwi-helper bootstrap`（验证经远程桌面首次引导后关闭远控直连，以及 Windows 主控 ↔ Mac `rwi-agent` 双向独立授权闭环）。
- **验收对应**：ADR 0005 `X-01` – `X-04`、`X-07`（**真实跨网验收受 `ADR0005-CROSSNET-DEFERRED-FINAL` 约束，固定在所有非跨网实机验收闭环后作为最终独立门禁按 `P2P/Overlay → ICE/STUN/QUIC → T4 PARK/CLAIM → relay` 顺序执行，FRP STCP 仅可选兼容**）；ADR 0006 `U-01` – `U-03`、`U-05` – `U-08`。

### Phase 4：L3 结构化视觉中间层、VM 关联证明与 Android 模拟器（Tier P）

- **对应决策**：ADR 0008 D1/D2/D4/D5/D6/D7。
- **交付项**：
  1. `rwi-core` / `rwi-agent`：统一 `ElementGraph`（`L1–L4`、`assurance: authoritative|derived`、`inferred:*` 前缀）、`GuestBinding`（Win/Linux SMBIOS UUID 采集与 `correlated` 关联）、Tier H 最小化 fail-closed；
  2. `rwi-agent` 新增纯 Rust `android-adb` 协议客户端（直连 `127.0.0.1:5037`、`ro.boot.qemu=1` 实体机拒连、`uiautomator` XML → L1 节点、`screencap`、`display_generation` 校验与不重放账本）；
  3. L3 感知管线：macOS Vision `VNRecognizeTextRequest` + Windows `Windows.Media.Ocr` 本机 OCR + 可选 feature `vision-onnx`（MIT/Apache 许可权重经 ADR 0006 数据热更新分发）+ `rwi-imaging` 内存预览图 SoM 渲染（零用户屏幕绘制）；
  4. 与 Thread 4（PR #39）调研结论及 `AUDIT-20261213-002`（`RWI-TICKET-20261213-003`）对齐 L4 连续帧池与 Live 预览统一管线：macOS `SCStream` / Windows WGC `FrameArrived`（自适应 5–15 FPS、1 槽丢旧帧、JPEG 直出、与 `context.gate` 排他锁解耦、隐藏即 `stopCapture` 防指示灯泄漏）及宿主 Harness 激活态绑定可见性策略。
- **验收对应**：ADR 0008 `V-01` – `V-06`、`V-08`。

### Phase 5：Debian VM（`rwi-linux`）与高阶传输演进（按需开启）

- **对应决策**：ADR 0008 D3、ADR 0005 D3(R2)。
- **交付项**：
  1. 新增 `crates/rwi-linux/`（Phase 1：X11 XShm/XComposite/XTest + AT-SPI2 over D-Bus via `zbus`/`atspi`；Phase 2：Wayland Portal ScreenCast/RemoteDesktop + PipeWire + libei）；
  2. 配套 Linux `systemd --user` 托管（ADR 0006）与 Debian VM 实机验收（`V-07`）；
  3. 仅在强受限 443 出口需求明确时，单独立项评审 ADR 0005 R2（QUIC / WebSocket 外层封装 + 双层 TLS 实测基准）。

## 3. Workspace Crate 影响矩阵与依赖红线

| Crate | 涉及演进项 | 必须守住的 ADR 0001/0002 红线 |
|---|---|---|
| `rwi-core` | 多粒度域标识、意向锁与 fencing、干扰状态机纯逻辑、`ElementGraph`、`GuestBinding`、能力/回执 Schema | 零 OS FFI、零网络 IO、零 MCP 依赖 |
| `rwi-link-trust` | 每端独立 CA/leaf、SPAKE2 配对、双 pin 轮换、本地吊销表、Ed25519 更新清单验签 | 零网络栈耦合、私钥文件权限强校验 |
| `rwi-native-link` | 多路径只探测选路、反向预拨连接池、`transfer.*` / `clipboard.*` 帧与独立 ALPN | **生产依赖图零平台 FFI、零 Magpie 标识** |
| `rwi-imaging` | ROI 裁剪辅助、内存预览图 SoM 标签渲染（复用 `ViewMapping`） | 仅内存图像操作，零 OS 窗口或屏幕绘制 |
| `rwi-macos` | 事件源 PID 排除、`NSWorkspace`/AX 干扰监听、Vision OCR FFI、DR 校验与 Helper 确认窗识别 | 遵守 TCC 边界，不伪造权威 |
| `rwi-windows` | `WH_MOUSE_LL`/`WH_KEYBOARD_LL` 钩子、`SetWinEventHook`、WinRT OCR FFI、WMI SMBIOS UUID、UIA 后台隔离逐项验证 | 交互会话运行，不以 Session 0 冒充桌面 |
| `rwi-agent` | `exposure` 门控、管理 IPC（`drain`/`reload_policy`）、多粒度租约执行、审计日志、纯 Rust `android-adb` 驱动 | 设备侧唯一授权/租约/账本权威点 |
| `rwi-mcp` | 多路径 profile、Describe 新字段透传、辅助通道工具注册（按能力门控） | 平台无关，不缓存越权状态，零平台 FFI |
| `rwi-helper`（新增，Phase 3） | 独立监督器二进制：OS 托管、签名更新、回滚熔断、配对码与吊销 CLI | **不执行截图/输入，不持有设备链路私钥** |
| `rwi-linux`（新增，Phase 5） | Debian VM X11/Wayland + AT-SPI2 驱动 | 等真实实现时再加入 workspace，不提前建空壳 |
| `rwi-relay`（可选独立工具，Phase 3） | 可自托管无状态盲中继（仅 `PARK`/`CLAIM` 字节拼接） | 不终结内层 TLS，不进入 `rwi-agent`/`rwi-mcp` 必选依赖 |

## 4. 跨线程协作与验收边界

| 线程 / 角色 | 职责与衔接点 |
|---|---|
| **Thread 1（实体 Win x86_64 部署与局域网实测线）** | 负责实体 Windows x86_64 目标机的安装部署、LAN/Overlay 连通验证与跨机真机回归（对齐 ADR 0005/0006 实体机验收项） |
| **Thread 2（研发实现线）** | 按本路线图 Phase 0 → Phase 5 顺序在独立功能分支实现源码、CI 打包与核心单元/集成测试 |
| **Thread 3（本线程 · 架构演进线）** | 产出并维护 ADR 0005–0008、四份详细设计文档、路线图与目录索引；**不改 `crates/` 源码** |
| **Thread 4（动态视频流与游戏调研线）** | 产出 `docs/research/2026-12-10-video-stream-animation-and-game-interaction-survey.md`；其 L4 流式扩展与 ADR 0008 §D7 接口对接 |
| **Thread 5（独立测试工程线）** | 建设并维护 500+ 用例独立测试工程矩阵、故障注入与离线/集成回归门禁（覆盖 `X-*`、`U-*`、`L-*`、`V-*` 自动化测试层） |
| **Track C（独立冷峻终审官）** | 对本架构包做独立审阅（架构一致性、安全盲区、反越界审查），并在后续每个 Phase 合入前把关最终 `PASS` 门禁 |

## 5. 开放决策清单与用户拍板状态

以下汇总自 ADR 0005–0008 的 §5（Q4、Q5、Q9 已由用户于 2026-12-11 正式拍板；其余 Q1–Q3、Q6–Q8、Q10–Q11 已获 Track C `AUDIT-20261211-003` 技术侧建议批准）：

| 编号 | 来源 | 决策项 | 当前状态与裁定 |
|---|---|---|---|
| Q1 | ADR 0005 | 默认配对方式升级为 SPAKE2 配对码，并逐步淘汰“中心化 CA 私钥随 bundle 分发” | Track C 建议批准（含 `KEY-CONFIRM`/AAD/T4-only 补强） |
| Q2 | ADR 0005 | T4 反向出站先落 R1 预拨连接池，且仅提供可自托管盲中继、不运营托管云 | Track C 建议批准（含外层 TLS + 双向签名 `PARK`/`CLAIM`） |
| Q3 | ADR 0005 | leaf 证书默认寿命由 180 天缩至 90 天，并启用 `next_pin` 换密钥轮换 | Track C 建议批准 |
| Q4 | ADR 0006 | OS 状态托盘/菜单栏图标安装策略 | **用户已拍板（2026-12-11）：默认必须安装并启用**（不允许默认不装）；限定为轻量状态展示与最小安全入口，不承载业务 UI |
| Q5 | ADR 0006 | macOS 跨机分发签名与公证策略 | **用户已拍板（2026-12-11）：不申请 Apple Developer ID，不做公证，仅采用 ad-hoc 签名**（接受 ad-hoc 下 `cdhash` 变化归类 `cold` 更新与 Gatekeeper 人工放行） |
| Q6 | ADR 0006 | 默认更新策略设为 `update_policy = notify`（冷更新始终强制人工确认） | Track C 建议批准 |
| Q7 | ADR 0007 | 前台干扰仲裁默认参数（`8 px`、`250 ms`、`600 ms`、`1500 ms`、`max_resumes=2`、`auto_resume_after_human=false`）作为首版基线 | Track C 建议批准 |
| Q8 | ADR 0007 | 主体 `priority_class` 与 `preempt` 抢占授权仅由被控端 policy authority 配置 | Track C 建议批准 |
| Q9 | ADR 0008 | 确认“Nexus Joy”命名映射 | **用户已确认（2026-12-11）：为语音识别口误，即本机 `Nexus Droid.app`**（RWI 保持仅依赖 ADB serial 与管理器零耦合） |
| Q10 | ADR 0008 | 同步更新治理文档说明：巡检聚焦 macOS/Windows 不限制 ADR 0008 对 Debian VM 与 Android 模拟器的架构范围 | Track C 建议批准 |
| Q11 | ADR 0008 | L3 ONNX 控件检测运行时作为 Cargo 可选 feature（`vision-onnx`）还是默认编入核心二进制 | Track C 推荐可选 feature `vision-onnx` + 数据热更新分发权重 |
