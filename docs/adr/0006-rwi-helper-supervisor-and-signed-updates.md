# ADR 0006：RWI Helper 守护进程、签名安全的热更新与冷更新、跨平台打包与一键引导

日期：2026-12-10。状态：**提议（Proposed）**，等待 Track C 独立终审官审阅和用户确认。本文不是实现声明，本轮不改 `crates/`。

配套设计：[Helper 与更新协议设计](../design/2026-12-10-rwi-helper-and-update-protocol.md)。分阶段里程碑：[架构演进路线图](../design/2026-12-10-architecture-evolution-roadmap.md)。

## 1. 背景：当前已核实事实

| 主题 | 事实 | 出处 |
|---|---|---|
| macOS 安装 | 仓库里没有任何代码生成 `.app`、LaunchAgent plist 或 `Info.plist` 模板。现有部署是手工完成的：用户级 LaunchAgent `com.destroyedteam.real-world-interaction.rwi-agent`，登录时加载，`KeepAlive=false`，监听 `127.0.0.1:45129` | `docs/validation/2026-09-19-rwi-agent-cutover.md:6-9,20` |
| macOS 更新 | 手工替换 `RWI Agent.app` 里的可执行文件，用同一张本地证书重新签名，然后重启 LaunchAgent；配置、配对和不重放状态保持不变 | `docs/product/implementation-status.md:3881,3112-3115` |
| TCC 风险 | 本地自签名证书 "RWI Local Development" 的 Designated Requirement（DR，指定要求）是"标识符 + leaf 证书"，所以重新签名后 TCC 授权 4/4 保留。ad-hoc 签名的 DR 绑定 cdhash，替换二进制后授权丢失 | `docs/product/rwi-brand-and-local-signing.md:23-34`、`implementation-status.md:3864` |
| LaunchServices 副作用 | 遗留的 `RWI Agent.before-*` 回滚 `.app` 曾导致系统设置里出现重复条目，后来是删掉它们并刷新 LaunchServices 才解决 | `implementation-status.md:398` |
| Windows 安装 | 按用户安装在 `%LOCALAPPDATA%` 下：v2 是内容寻址目录 `agent-<sha256>\`，永不覆盖；信任材料在 `renewable-win11\`，状态在 `agent-v1\state`，升级时都会保留。启动靠一个操作员在仓库外手工创建的计划任务 `RealComputerUse-Interactive-Agent`（交互用户、Highest 权限、无触发器、RestartCount 0） | `crates/rwi-agent/src/install.rs:193-257,396-445`、`docs/validation/2026-09-12-interaction-remediation.md:110-113` |
| 进程生命周期 | 只处理 ctrl_c/SIGINT，没有 SIGTERM 处理；没有监督器，也没有重启策略；`state_root/service.lock` 保证单实例；启动健康状况只打印到 stdout | `crates/rwi-agent/src/main.rs:144-152`、`runtime.rs:~120-126` |
| 版本回报 | Describe 回报协议版本和 `instance`（每个进程一个 UUIDv4，事实上的 epoch），**不回报构建版本和可执行文件哈希** | `crates/rwi-agent/src/runtime/capabilities.rs:157-176` |
| 签名与产物 | 没有 Ed25519 或其他分离签名；Windows 没有 Authenticode；CI 只跑 fmt、test、clippy，**不产出任何安装产物** | `install.rs:121,236-241`、`.github/workflows/ci.yml` |

用户痛点（来自任务书）：Mac 和 Windows 都没有开箱即用的部署产物；每次升级都靠手工 SSH 或 SCP、手工签名、手工重启。

## 2. 决策

### D1. 两进程模型：稳定的 Helper 加可替换的 Agent

```mermaid
flowchart TB
  subgraph US["用户登录会话 (同一 OS 用户)"]
    HP["rwi-helper<br/>监督 / 状态 / 更新 / 配对 UI 提示"]
    AG["rwi-agent (当前版本)<br/>原生执行 / 授权 / 租约 / 账本"]
    HP -- "本机受保护 IPC: status / drain / shutdown" --> AG
    HP -- "OS 服务管理器: 启停 / 健康检查" --> AG
  end
  CLI["rwi-helper CLI (--json)"] --> HP
  OSN["OS 原生通知 / 确认对话框"] <--> HP
  UPD["更新源: HTTPS / 本地文件 / 已认证 RWI 链路推送"] --> HP
```

- `rwi-helper` 用纯 Rust 实现，体积小、依赖少，**极少更新**。职责：
  1. 管理 `rwi-agent` 的生命周期：启动、健康检查、崩溃退避重启、崩溃循环熔断；
  2. 状态查询：CLI 一律提供 `--json` 输出；
  3. 检测更新、校验签名、暂存、请求用户确认、原子切换、健康确认，失败时回滚；
  4. 显示配对码、执行吊销（与 ADR 0005 D5/D7 对接）；
  5. 保证 agent 在监听，或在反向模式下保持外拨连接。
- `rwi-agent` 仍是**设备侧唯一的授权、租约和副作用账本执行点**（ADR 0002 §9）。Helper **不执行**任何截图、输入或 UI 树访问，运行态**绝不持有、不读取、不访问** RWI 设备链路的任何私钥；首次引导与配对时的密钥生成由一次性 `rwi-agent --init-identity` / `rwi-agent --pair-listen` 独立进程完成并退出，Helper 仅读取公钥指纹与公开配置元数据。
- Helper 和 agent 运行在**同一个 OS 用户的交互会话里**，不以 Windows Session 0 服务身份冒充用户桌面（ADR 0002 §8，Session 0 隔离 [^session0]）。

### D2. 各 OS 的托管方式

| OS | Helper 托管 | Agent 托管 | 理由 |
|---|---|---|---|
| macOS | 用户级 LaunchAgent（`KeepAlive=true`）。在 macOS 13+ 上，优先由 Helper 用 `SMAppService.agent(plistName:)` 注册 agent 的 LaunchAgent [^smapp] | **agent 保持独立的 launchd job 和独立的 `.app`**；Helper 通过 launchd 的 kickstart/bootout 管理它，而不是 fork/exec 出子进程 | TCC 按"责任进程"归属授权。如果 agent 是 Helper 的子进程，辅助功能和屏幕录制的授权可能被记到 Helper 头上，这需要实测确认。保持 agent 自己的 bundle ID、签名和 DR，就能延续现有的 4/4 TCC 结论 |
| Windows | 用户登录时启动：HKCU Run 或用户级计划任务（`OnLogon` 触发） | 继续用现有的交互计划任务（交互用户，权限级别由配置决定）。Helper 通过任务计划程序 API 启动和停止它，并改写任务的 Action，指向新的内容寻址目录 | 保留"普通/管理员只是权限配置，不是两套工具目录"（ADR 0002 §8）；Helper 本身不需要提权运行 |
| Linux（后续） | systemd `--user` unit | 同上，用独立的 user unit | 等到 ADR 0008 的 Linux 后端实现时再落地 |

托盘或菜单栏图标（**2026-12-11 用户拍板确认**）：默认**必须安装并启用**轻量 OS 原生状态托盘/菜单栏图标（macOS 使用 `NSStatusItem`，Windows 使用 `Shell_NotifyIconW`），与 CLI 及 OS 原生通知/确认对话框（`NSAlert` / `UNUserNotification`，Windows 用 `TaskDialog` 或 Toast）一并作为默认交付。该状态面是对 ADR 0002"无自有产品 UI"在运维可见性上的细化授权，严格限定为只读状态与最小安全入口：仅显示运行、暂停、待更新、待配对四种状态，并提供"查看状态"、"打开更新/配对确认"和"立即停止 RWI"入口，**绝不承载业务流程或复杂控制面板**；同时纳入防自批门禁，禁止 RWI 输入工具操作 Helper 菜单或确认弹窗。

### D3. "热更新"与"冷更新"的精确定义

Rust 原生二进制不能在进程内替换代码。为了不制造误解，定义如下：

| 类型 | 定义 | 典型内容 | 用户可感知的影响 |
|---|---|---|---|
| **数据热更新** | 不重启进程，配置或数据原子替换后热加载 | 能力策略、吊销表、exposure 白名单、L3 OCR 和检测模型（ADR 0008）、干扰策略参数（ADR 0007） | 无 |
| **进程热更新**（快速重启） | 只重启 agent 进程；不重新登录、不重启机器、不重新授予 TCC、不重新配对，也不需要重启 Host 或 MCP | 普通 agent 版本升级 | 断开几秒，adapter 自动用 Describe 重连；持有的租约和瞬时引用随新 epoch 失效（ADR 0002 §6） |
| **冷更新** | 满足下列任一条件：需要 Helper 自身升级、需要提权、需要重启 OS 或注销、签名身份或 DR 会变、配对或账本需要迁移、协议大版本变化 | Helper 升级、签名证书更换、账本格式迁移 | 需要用户显式确认；可能需要重新授予 TCC 或重新配对，必须事先告知 |

清单（manifest）里必须声明 `update_class`。Helper **在本地复核**：如果新包的签名 DR 与已安装版本不一致，就强制当作冷更新处理，manifest 自称的类型不算数。

### D4. 签名与信任链：Ed25519 + SHA-256，采用 TUF 精简版

- **签名清单（release manifest）**：一份 JSON，内容包括 `version`、`channel`、`platform`、`artifacts[{url, size, sha256}]`、`min_helper_version`、`device_protocol_version`、`update_class`、`rollback_floor`（单调防回滚下限）、`expires_at`（防冻结）、`expected_os_signature`（macOS 的 DR 或证书 SHA-1，Windows 的 Authenticode 指纹，可以为空）。用 Ed25519（RFC 8032 [^ed25519]）做分离签名。
- **密钥层级**（借鉴 TUF [^tuf]，不引入完整的 TUF 仓库）：
  - **根密钥**离线保存，只签发"发布密钥授权"和"根轮换声明"（root N 签 root N+1）；
  - **发布密钥**日常签署清单，可以被根密钥撤销；
  - Helper 内嵌初始根公钥，此后只接受经过链式签名的根轮换；
  - 门限签名（M-of-N）留作以后的增强，不作为首期要求。
- **校验顺序**，任何一步失败都 fail-closed 并留下审计记录：
  1. 校验本地 `root.json` 自身未过期（`current_utc < root.expires_at`）且自签名/轮换链完整
  2. 清单签名有效（签名密钥在 `root.json` 的 `release_pubkeys` 中且未吊销）
  3. 清单 `expires_at` 尚未过期
  4. `version_ordinal` 大于已安装版本，且 ≥ `max(local_rollback_floor, manifest.rollback_floor)`
  5. 下载过程中执行大小上限
  6. SHA-256 一致
  7. OS 签名校验：macOS 用 `SecStaticCodeCheckValidity` 校验 ad-hoc 签名及 `cdhash`（真实 `CFBundleIdentifier` 为 `com.destroyedteam.real-world-interaction.agent`，见 `tools/sign_rwi_macos_app.sh:12`；若用户在本机启用了自签名证书重签路线则校验其 Designated Requirement），Windows 用 `WinVerifyTrust`
  8. 结果与 `expected_os_signature` 一致（**ad-hoc 签名下每次版本变更 `cdhash` 必变，本地复核自动归类为 `cold` 并提示可能需要重新授予 TCC**；仅当同机使用同一本机自签名证书重签且 DR 不变时才走 `process-hot`）
  9. 暂存
- **更新源与信任无关**：HTTPS URL、本地文件、经已认证 RWI 链路由操控方推送（适合纯局域网或离线设备）三种都允许。**通道本身不被信任**，安全性完全由签名链保证。RWI 不运营强制性的更新服务器。

### D5. 原子切换、排空与回滚：保住配对证书和不重放账本

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Checking: 定时 / 手动 / 推送
  Checking --> Idle: 无更新或校验失败
  Checking --> Staged: 签名+哈希+OS签名通过, 解包到新版本目录
  Staged --> AwaitConsent: policy=notify 或 cold
  AwaitConsent --> Staged: 用户推迟
  AwaitConsent --> Draining: 用户确认
  Staged --> Draining: policy=auto 且 class=process-hot
  Draining --> Switching: 无进行中原生派发或已达排空截止
  Switching --> Verifying: 原子切换 current 指针并启动新 agent
  Verifying --> Committed: Describe 回报期望 version/exe_sha256 且健康
  Verifying --> RolledBack: 超时/崩溃循环/版本不符
  RolledBack --> Idle: 恢复旧指针并启动旧 agent, 记录失败
  Committed --> Idle: 保留 N=2 个旧版本用于回滚
```

- **目录不变式**：可执行版本目录（`versions/<ver-or-sha>/`）**与信任目录（`trust/`）、状态目录（`state/`）严格分开**。更新器**永远不写** `trust/` 和 `state/`；只有清单显式声明的迁移步骤可以写，而且要先备份，并且只能向前迁移。这与 Windows 现有的内容寻址布局一致，macOS 也按同一模型落地。
- **原子切换**：
  - 用一个小指针文件 `current.json` 记录"版本目录 + 期望的 exe SHA-256"，写完后 fsync，再原子 rename；Windows 上用 `ReplaceFileW` 或 `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` [^movefileex]；
  - 在 macOS 上，LaunchAgent 的 ProgramArguments 指向稳定真实目录路径 `active/RWI Agent.app`（**严禁使用指向 `versions/` 的 symlink**，避免 TCC 与 LaunchServices 解析到 `versions/` 真实路径导致授权错绑或重复条目）。切换时在同一 APFS 卷的 `active/.staging-RWI-Agent.app` 暂存验签后的新包，排空旧进程后执行 APFS 原子目录交换 `renameatx_np(AT_FDCWD, staging, AT_FDCWD, active/RWI Agent.app, RENAME_SWAP)`，随即将换出的旧包压缩归档到 `rollback-archive/`（`.tar.zst`，不被 LaunchServices 扫描）并删除临时目录加 `lsregister -u`，彻底杜绝 `implementation-status.md:398` 的重复条目问题。
- **排空**：agent 新增本机 IPC 命令 `drain`：
  1. 拒绝新的写请求（`service_draining`），读请求照常处理；
  2. 等待进行中的原生派发完成，或到达截止时间（默认 10 秒）；
  3. 对账本执行 fsync；
  4. 退出。
  
  到截止时间还没结束的派发保持 `effect_unknown`，**不清除、不重放**（ADR 0002 §6.2）。新 agent 启动时生成新 epoch，旧的 `operation_ref` 和租约自然失效（ADR 0003）。
- **健康确认、版本锁步告警与 `rollback_floor` 安全回滚边界**：Describe 需要新增 `build_version`、`exe_sha256`、`helper_version`、`protocol_features` 和 `update_channel` 字段（在 Phase 0 研发阶段落地）。Helper 只有在拿到期望值并且健康时才提交更新；否则回滚并熔断，同一版本 24 小时内不再自动尝试。
  - **MCP / Agent / 多 Harness Skills 原子锁步约束（对齐 `AUDIT-20261213-001` Rubric v1.16-1）**：`rwi-mcp` 在握手与 `computer.targets` 中同时暴露自身 `build_version`/`exe_sha256` 并与各已连 `rwi-agent` 核对协议特性位；一旦检测到 `rwi-mcp` 与 `rwi-agent` 版本分裂（如老 MCP 调用新 Agent 导致新工具参数/编码契约缺失），必须在 `targets` 顶层显式返回版本漂移告警（不静默降级）。操控方升级/部署管线须将 `rwi-mcp`、`rwi-agent` 与各已装 AI Harness（Claude / Codex / Gemini / T3 / Antigravity 等）的 RWI Skills 纳入同一原子同步校验流程（含 SHA-256 闭环验证），杜绝工具实现与调用指南分裂。
  - **防安全降级与 5 分钟稳定期回滚的协调**：`manifest.rollback_floor` 是**安全单调下限**，仅在安全修补版本推进（普通功能版本保持上一次安全基线值，不盲目抬高至 `version_ordinal`）；本地持久化 `rollback_floor` 在新版本通过 5 分钟健康稳定窗口后才推高提交。若新版清单声明了强制安全下限且高于旧版本（`manifest.rollback_floor > prev_ordinal`），则禁止自动回滚至受漏洞影响的旧版，新版本崩溃循环时 fail-closed 进入 `circuit_open` 并向用户告警，需人工介入。
- **自动重连**：adapter 现有的"断线后只重连 Describe、输入永不重试"策略保持不变；在反向模式下（ADR 0005 D3），由新 agent 主动外拨补池。

### D6. 跨平台打包与一键引导（含远程桌面工具首次 60 秒引导）

- **产物**（CI 工作流在 Phase 3 研发阶段实现，本 ADR 规定契约）：

  | 平台 | 产物 | 签名 |
  |---|---|---|
  | macOS `aarch64-apple-darwin` | `RWI Helper.app`（含默认启用的菜单栏状态图标）和 `RWI Agent.app` 打成 tar.zst/zip，按用户安装到 `~/Library/Application Support/RealWorldInteraction/` | **2026-12-11 用户拍板：不申请 Apple Developer ID，不做公证，分发产物仅采用 ad-hoc 签名（`codesign -s -`）**。跨机首次运行由用户按 macOS 系统提示解除隔离/放行，RWI 不绕过 Gatekeeper [^notary]；ad-hoc 每次升级因 `cdhash` 变化自动归类 `cold` 更新（若自用机需保持 4/4 TCC 热更新，可显式在本机用既有自签名证书重签） |
  | Windows `x86_64-pc-windows-msvc` / `aarch64-pc-windows-msvc` | 按用户安装的 zip，加上 `rwi-helper.exe bootstrap`，不需要管理员权限 | Authenticode 可选，影响 SmartScreen 信誉 |
  
  每个产物都附带 `SHA256SUMS` 和 Ed25519 签名清单。
- **一键引导 `rwi-helper bootstrap`**：
  1. 解压到按用户安装的目录；
  2. 调起一次性子步骤 **`rwi-agent --init-identity`** 在本机生成 CA 与 leaf 私钥并直接写入 `trust/`（`0700` / 当前用户 SID）后立即退出（ADR 0005 D5），**运行态 Helper 永不读取私钥**；
  3. 写入最小配置（`exposure=loopback`，或用户选择的网卡或 overlay）；
  4. 注册 Helper 和 Agent 的托管（D2）；
  5. 启动 agent，并引导用户授予 OS 权限（TCC），只提示，不绕过；
  6. 若需立即配对，调起一次性 `rwi-agent --pair-listen` 显示 8 位配对码和 SPKI 指纹。
  
  不需要编辑 JSON，不需要 SSH，不需要 Python 或 PowerShell 脚本（ADR 0002 禁止它们充当后端桥）。
- **借助远程桌面工具的首次引导**：

```mermaid
sequenceDiagram
  participant U as 用户
  participant RD as 远程桌面工具 (UU/向日葵/ToDesk/RustDesk)
  participant T as 被控端 rwi-helper
  participant O as 操控方 rwi-mcp
  U->>RD: 建立临时远程会话
  U->>T: 经远程会话传入安装包并运行 bootstrap
  T->>T: 本机生成密钥 / 启动 agent / 显示 8 位配对码
  U->>O: rwi-mcp pair --code XXXX-XXXX --endpoint (LAN/tailnet/反向)
  O->>T: SPAKE2 + 交换 CA 证书与 SPKI pin (经 RWI 端口或反向会话)
  T-->>O: 配对完成, 授权默认 observe
  O->>T: Describe 直连验证 (path_kind 回报)
  U->>RD: 关闭远程会话
```

  - 远程桌面工具**只承载人工动作**：拷贝文件、看配对码、点击 OS 授权对话框。**私钥、配对材料和后续控制流量都不经过它**；
  - 配对完成后，RWI 走 ADR 0005 的 T1–T4 直连或反向链路，远程工具就可以关掉了。它不出现在 RWI 架构图或依赖里，地位和 Magpie 相同（ADR 0005 D9）；
  - "60 秒"是体验目标，不是验收承诺：TCC 授权、防火墙提示和下载耗时都由 OS 和网络决定，验收时如实计时。

### D7. 更新策略和用户确认

- 用 `update_policy` 控制，取值 `manual`、`notify`（**默认**）、`auto-process-hot`。冷更新**总是**需要用户确认。
- 确认请求交给 OS 原生通知或模态确认对话框，或者交互式终端确认；**非交互式 CLI 传入 `--confirm` 一律不得跳过人工确认**。冷更新、安全下限覆写回滚以及高危能力 `grant`（`input` / `transfer` / `preempt`）必须携带以下二者之一：
  1. 交互式 TTY 的当场一次性确认码输入（`isatty` 校验）；
  2. 由 OS 原生模态对话框（`NSAlert` / `TaskDialog`）在人工点击后签发的短时单次 `consent_token`（TTL ≤ 60 s，绑定操作哈希与目标版本/主体）。
- **AI 模型不能替用户点击确认**：RWI 自己的输入工具在操作 Helper 确认对话框时一律拒绝，使用的是与 TCC 对话框相同的"需人工"语义。
- 被控端正处于活跃写租约时（ADR 0007），默认推迟进程热更新，直到租约空闲或用户强制执行。

## 3. 后果

- 好处：
  - 部署和升级从"手工 SSH + 手工签名"变成签名可验证、可回滚、可审计；
  - 配对证书和不重放账本在架构上不会被更新动作误删；
  - 远程桌面引导与 RWI 安全边界彻底分离。
- 代价：
  - 新增 Helper 二进制、两个托管单元和发布签名基础设施（离线根密钥的保管流程）；
  - Describe 和 agent 的 IPC 需要扩展；
  - macOS 分发产物采用 ad-hoc 签名（不申请 Developer ID 与公证），因此每次 ad-hoc 升级都会触发 `cdhash` 变更并归类为 `cold` 更新（可能需要重新授权 TCC），且跨机首次运行需用户手动处理 Gatekeeper 提示；自用机如需保留 4/4 TCC 进程热更新，需显式启用本机自签名证书重签流程。
- 风险：
  - 子进程模式下 TCC 的归属行为必须实测；
  - Windows 上替换正在运行的 exe 依赖内容寻址的新目录，不做原地覆盖，以避开文件锁。

## 4. 验收矩阵

| 编号 | 场景 | 通过条件 |
|---|---|---|
| U-01 | 清单签名错误、过期、版本回滚、哈希不符 | 全部拒绝，且留下审计记录；已安装版本不受影响 |
| U-02 | 切换过程中断电或杀进程（离线故障注入） | 指向的要么是旧版本，要么是完整的新版本；`trust/` 和 `state/` 的字节和 SHA 不变 |
| U-03 | 新版本启动即崩溃 | N 次以内自动回滚，熔断生效 |
| U-04 | 排空时仍有进行中的原生派发 | 记录为 `effect_unknown`，新 agent 不重放；旧的 ref 过期 |
| U-05 | macOS 同 DR 的进程热更新 | TCC 4/4 保留（在指定的实机目标上验收） |
| U-06 | DR 变化 | 被强制归为冷更新，并要求用户确认 |
| U-07 | `bootstrap` 在全新的 Windows 和 Mac 上运行 | 无需管理员（Windows），磁盘上没有对端私钥；配对完成后关闭远程工具，链路依旧可用 |
| U-08 | AI 试图点击 Helper 的确认对话框 | RWI 输入工具拒绝 |

## 5. 用户拍板记录与待确认项

1. **已拍板（2026-12-11 · Q4）**：**默认必须安装并启用**轻量 OS 状态托盘/菜单栏图标（D2），不允许默认不安装；保持仅作状态展示与最小安全控制入口，不承载业务 UI。
2. **已拍板（2026-12-11 · Q5）**：**不申请 Apple Developer ID，不做公证**（D6），macOS 分发产物仅做 ad-hoc 签名；如实接受 ad-hoc 下 DR 随 `cdhash` 变化归类 `cold` 更新与 Gatekeeper 人工放行前提。
3. **待确认（Q6）**：默认的 `update_policy=notify` 是否可以接受（Track C 技术侧建议批准）。

## 参考

[^session0]: Microsoft Learn, "Interactive Services"（Session 0 隔离），https://learn.microsoft.com/en-us/windows/win32/services/interactive-services
[^smapp]: Apple Developer, "SMAppService", https://developer.apple.com/documentation/servicemanagement/smappservice
[^ed25519]: RFC 8032, Edwards-Curve Digital Signature Algorithm (EdDSA), https://www.rfc-editor.org/rfc/rfc8032
[^tuf]: The Update Framework Specification, https://theupdateframework.github.io/specification/latest/
[^movefileex]: Microsoft Learn, "MoveFileExW", https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw
[^notary]: Apple Developer, "Notarizing macOS software before distribution", https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution
