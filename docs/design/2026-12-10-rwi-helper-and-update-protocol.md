# 设计：RWI Helper 守护进程、签名更新协议与跨平台引导

日期：2026-12-10。状态：**设计草案**，对应 [ADR 0006](../adr/0006-rwi-helper-supervisor-and-signed-updates.md)。下文的 schema 与命令面是契约草案；字段名在实现评审时可以微调，但安全边界与不变式不变。本文不代表任何代码已经实现。

## 1. 目录布局与隔离不变式

更新器**永远不覆盖**运行中的二进制，也不主动写 `trust/` 或 `state/`。

### 1.1 macOS（按用户安装）

```text
~/Library/Application Support/RealWorldInteraction/
├── helper/
│   ├── current -> versions/0.5.0/RWI Helper.app
│   ├── versions/<ver>/RWI Helper.app
│   └── helper.json                    # update_policy, channel, rollback_floor, circuit_breaker
├── agent/
│   ├── current.json                   # 原子指针: {version, bundle_path, exe_sha256, dr_hash}
│   ├── active/RWI Agent.app           # LaunchAgent 固定指向此稳定路径（仅指向当前激活版）
│   ├── versions/<ver-sha8>/           # 内容寻址版本包（不注册到 LaunchServices）
│   ├── staging/<tx-id>/               # 下载与校验暂存区（失败整目录清理）
│   └── rollback-archive/              # 保留最近 N=2 个已归档版本（.tar.zst，避免 .app 被 LS 扫描）
├── trust/                             # 配对证书、本地 CA、principals、revocations（0700）
├── state/                             # 不重放账本、租约文件、fencing token、service.lock（0700）
├── run/
│   └── agent-admin.sock               # Helper ↔ Agent 本机 IPC（0600）
└── audit/
    ├── transport.jsonl                # ADR 0005 传输与授权审计
    └── updates.jsonl                  # 更新检测、校验、切换、回滚审计
```

- **LaunchServices 防重复条目规则**：旧版本回滚包以压缩归档（或去 `.app` 扩展名的非 bundle 目录）存放在 `rollback-archive/`，绝不在磁盘上留下 `RWI Agent.before-*.app`（规避 `docs/product/implementation-status.md:398` 的历史问题）。切换版本时通过 `lsregister -u` 注销已移除的临时 bundle 路径。
- **权限不变式**：`trust/`、`state/`、`run/` 沿用 `crates/rwi-link-trust/src/private_files.rs` 的 `0700` / 同 UID / 非 symlink 校验。

### 1.2 Windows（按用户安装，`%LOCALAPPDATA%\RealWorldInteraction\`）

```text
%LOCALAPPDATA%\RealWorldInteraction\
├── helper\
│   ├── helper-<sha12>\rwi-helper.exe
│   └── helper.json
├── agent\
│   ├── current.json                   # MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH) 原子替换
│   ├── agent-<sha256>\rwi-agent.exe   # 沿用 crates/rwi-agent/src/install.rs:193-257 内容寻址布局
│   ├── staging\<tx-id>\
│   └── rollback-archive\
├── trust\                             # 兼容迁移现有 renewable-win11\，仅当前用户 SID ACL
├── state\                             # 兼容现有 agent-v1\state\，账本永不清空
└── audit\
    ├── transport.jsonl
    └── updates.jsonl
```

- **规避 Windows 文件锁**：运行中的 `.exe` 不可原地覆盖；新版本解包到全新的 `agent-<sha256>\` 目录，切换时更新计划任务 `RealComputerUse-Interactive-Agent`（或新名 `RWI-Interactive-Agent`）的 `ExecAction` 与 `current.json`，再重启任务。

## 2. 签名信任链与 Release Manifest Schema

采用精简版 TUF 双层密钥结构（离线 Root + 在线 Release），均使用 Ed25519（RFC 8032）。

### 2.1 根信任文件（`root.json`，随 Helper 内嵌初始版本）

```json
{
  "schema": "rwi-update-root-v1",
  "root_version": 1,
  "expires_at": "2028-12-31T00:00:00Z",
  "root_pubkeys": ["ed25519:<hex-pubkey-1>"],
  "release_pubkeys": ["ed25519:<hex-release-pubkey-1>"],
  "revoked_release_pubkeys": [],
  "signatures": [
    {"key_id": "sha256:<pubkey-digest>", "sig": "base64:..."}
  ]
}
```

- 根轮换：新 `root.json`（`root_version = N+1`）必须同时包含旧 `root N` 的有效签名和新 `root N+1` 的自签名，且 `expires_at` 未过期。

### 2.2 发布清单（`release-manifest.json`）

```json
{
  "schema": "rwi-release-manifest-v1",
  "channel": "stable",
  "version": "0.6.0",
  "version_ordinal": 600,
  "rollback_floor": 500,
  "published_at": "2026-12-15T08:00:00Z",
  "expires_at": "2027-01-15T08:00:00Z",
  "update_class": "process-hot",
  "min_helper_version": "0.5.0",
  "device_protocol_version": 2,
  "state_migration": "none",
  "notes_summary": "新增多粒度窗口租约与排空 IPC",
  "artifacts": [
    {
      "platform": "aarch64-apple-darwin",
      "component": "rwi-agent",
      "url": "https://releases.example/rwi/0.6.0/rwi-agent-macos-arm64.tar.zst",
      "size": 14820352,
      "sha256": "<hex>",
      "exe_sha256": "<hex>",
      "expected_os_signature": {
        "kind": "macos_designated_requirement",
        "requirement": "identifier \"com.destroyedteam.real-world-interaction.rwi-agent\" and certificate leaf = H\"<sha1>\""
      }
    },
    {
      "platform": "aarch64-pc-windows-msvc",
      "component": "rwi-agent",
      "url": "https://releases.example/rwi/0.6.0/rwi-agent-win-arm64.zip",
      "size": 12410880,
      "sha256": "<hex>",
      "exe_sha256": "<hex>",
      "expected_os_signature": {
        "kind": "windows_authenticode",
        "signer_thumbprint": null
      }
    }
  ],
  "signature": {
    "key_id": "sha256:<release-pubkey-digest>",
    "sig": "base64:<ed25519-over-canonical-json>"
  }
}
```

### 2.3 强制校验管线（Fail-Closed）

1. **规范化验签**：剥离 `signature` 字段后按 RFC 8785（JCS）规范化 JSON，核对 `key_id` 在 `root.json` 的 `release_pubkeys` 中且不在 `revoked_release_pubkeys`，校验 Ed25519 签名。
2. **防冻结**：当前 UTC 时间 `< expires_at`；拒绝超前超过 24 h 的 `published_at`。
3. **防回滚**：`version_ordinal > installed_ordinal` 且 `version_ordinal >= max(local_rollback_floor, manifest.rollback_floor)`；提交成功后把本地 `rollback_floor` 单调推高到 `max(local, manifest.rollback_floor)`。
4. **有界下载**：流式写入 `staging/<tx-id>/`，字节数超过 `artifact.size` 或全局上限（默认 128 MiB）立即中止删除。
5. **完整性**：校验压缩包 `sha256`，解压后禁止 zip-slip（拒绝绝对路径、`..`、symlink），再校验主二进制 `exe_sha256`。
6. **OS 签名与 DR 本地复核**：
   - macOS：调用 `SecStaticCodeCreateWithPath` + `SecStaticCodeCheckValidityWithErrors` 验证 `expected_os_signature.requirement`；再比对新包与当前已安装 `RWI Agent.app` 的实际 DR（`SecCodeCopyDesignatedRequirement`）。**若 DR 发生变化，即使 manifest 声明 `process-hot`，本地强制降级为 `cold` 并要求用户确认**（因为 TCC 授权可能重置）。
   - Windows：若 `signer_thumbprint` 非空，调用 `WinVerifyTrust` 核对 Authenticode 链与指纹。
7. **协议与迁移门控**：若 `min_helper_version > current_helper_version` 或 `state_migration != "none"` 或 `device_protocol_version` 跨大版本，强制归为 `cold`。

## 3. Helper ↔ Agent 本机受保护 IPC 与 Describe 扩展

### 3.1 传输与对端鉴权

- **macOS**：Unix Domain Socket `run/agent-admin.sock`（权限 `0600`）；`rwi-agent` accept 后用 `getsockopt(LOCAL_PEERCRED)` 核对对端 `uid == current_uid`，否则立即断开。
- **Windows**：Named Pipe `\\.\pipe\rwi-agent-admin-<sid-hash>`，创建时附带仅允许当前用户 SID 的 SDDL DACL，accept 后用 `GetNamedPipeClientProcessId` + 打开进程 token 复核 SID。
- **帧格式**：沿用换行分隔 JSON，单帧上限 256 KiB，请求超时 3 s（`drain` 除外）。

### 3.2 IPC 方法清单

| 方法 | 参数 | 返回 | 语义 |
|---|---|---|---|
| `admin.status` | `{}` | `{pid, instance, build_version, exe_sha256, uptime_ms, active_leases, inflight_writes, fenced_domains, listen_endpoints, reverse_pool}` | 实时探活与状态查询，不触发任何 OS 窗口/截图 API |
| `admin.drain` | `{deadline_ms: 10000, reason: "update"|"shutdown"}` | `{accepted, inflight_at_start, completed, remaining_unknown}` | 立即拒绝新写请求（返回 `service_draining`）；读请求允许完成；等待在途原生派发至多 `deadline_ms`；fsync 账本与 fencing 计数；释放监听套接字后优雅退出 |
| `admin.reload_policy` | `{sections: ["principals","revocations","exposure","interference_policy"]}` | `{reloaded, disconnected_peers, invalidated_leases}` | 对应 ADR 0006 数据热更新与 ADR 0005 D7 即时吊销 |
| `admin.pair_window` | `{action: "open"|"close", ttl_sec: 300}` | `{active, expires_at}` | 控制一次性 SPAKE2 配对窗口状态（或由 Helper 自身承载） |
| `admin.shutdown` | `{grace_ms: 3000}` | `{stopping: true}` | 优雅退出；替代 `crates/rwi-agent/src/main.rs:144-152` 缺失的 SIGTERM 处理 |

### 3.3 Describe 新增版本字段（对应 `crates/rwi-agent/src/runtime/capabilities.rs:157-176`）

`DeviceInfo` 附带的 `result.data` 新增只读字段（保持 `device_protocol_version: 2`）：

```json
{
  "build_version": "0.6.0",
  "exe_sha256": "<64-hex>",
  "helper_version": "0.5.0",
  "update_channel": "stable",
  "update_state": "idle"
}
```

- Helper 在 `Verifying` 阶段通过本机受保护 IPC `admin.status` 与一次本机 Describe 双重核对 `build_version` 与 `exe_sha256`，确认新进程已进入可服务状态。

## 4. 原子切换、崩溃循环熔断与自动回滚

```mermaid
sequenceDiagram
  participant HP as rwi-helper
  participant OLD as rwi-agent (旧版)
  participant OS as launchd / Task Scheduler
  participant NEW as rwi-agent (新版)
  HP->>OLD: admin.status (检查 active_leases)
  Note over HP,OLD: 若有活跃写租约且未 --force: 推迟至租约空闲
  HP->>OLD: admin.drain(deadline_ms=10000)
  OLD->>OLD: 拒新写(service_draining) → 等在途派发 → fsync 账本 → exit(0)
  HP->>HP: 原子更新 current.json (fsync + rename/MoveFileExW)
  HP->>OS: 更新目标路径 / kickstart 新版 agent
  OS->>NEW: 启动 (新 instance/epoch, 旧 ref/lease 失效)
  HP->>NEW: 轮询 admin.status (最长 15s)
  alt 健康且 build_version + exe_sha256 匹配
    HP->>HP: 推高 rollback_floor, 归档旧版(保留 N=2), 写 updates.jsonl
  else 超时 / 崩溃 / 哈希不符
    HP->>OS: 停止新版
    HP->>HP: 恢复旧 current.json (fsync + rename)
    HP->>OS: 拉起旧版 agent
    HP->>HP: 写入熔断表 (该版本 24h 内不再自动尝试)
  end
```

### 4.1 监督器崩溃退避与熔断

- 非更新期间，若 `rwi-agent` 异常退出：
  - 退避序列：`1s → 2s → 5s → 15s → 30s`（带 ±20% 抖动）；
  - 滑动窗口内（10 分钟）连续崩溃 ≥ 5 次且每次存活 `< 30s`：触发**崩溃循环熔断**，停止自动拉起，发送一次 OS 原生通知，并在 `rwi-helper status --json` 报告 `state: "circuit_open"`；
  - 若距离上次更新切换 `< 5 分钟` 且发生崩溃循环，自动回滚到 `rollback-archive/` 中最近一个已验证健康版本。
- `service.lock` 竞争防护：Helper 在拉起新进程前确认旧 PID 已退出（或经 OS 服务管理器确认停机），避免新旧实例同时争夺 `state/service.lock`。

## 5. `rwi-helper` CLI 契约

所有子命令均支持 `--json`，退出码：`0` 成功、`2` 参数/策略拒绝、`3` 签名或校验失败、`4` 需要用户确认（非交互模式 fail-closed）、`5` 健康验证失败并已回滚。

| 命令 | 作用 |
|---|---|
| `rwi-helper bootstrap [--exposure loopback\|overlay:<name>\|interface:<name>] [--listen-pair]` | 一键初始化目录、本机生成 CA/leaf 私钥、注册 OS 托管、引导 TCC 检查、可选直接进入配对 |
| `rwi-helper status [--json]` | 输出 Helper/Agent 版本、PID、托管状态、监听/反向连接状态、TCC/权限摘要、熔断与待更新状态 |
| `rwi-helper start \| stop \| restart` | 经 OS 服务管理器控制 `rwi-agent`（stop/restart 默认先发 `admin.drain`） |
| `rwi-helper update check [--source <url\|path>]` | 拉取并校验清单，输出更新分类（`data-hot` / `process-hot` / `cold`）与 DR 变更警告 |
| `rwi-helper update stage --manifest <path\|url>` | 下载、验签、验 OS 签名并暂存到 `staging/` |
| `rwi-helper update apply [--confirm] [--force-drain]` | 执行切换；`cold` 或 `policy=notify` 缺少 `--confirm` 且无 GUI 确认时返回退出码 `4` |
| `rwi-helper update rollback [--to <version>]` | 回滚到上一个已归档的健康版本（受 `rollback_floor` 约束，安全降级需显式 `--allow-floor-override` 并人工确认） |
| `rwi-helper pair --listen [--ttl 300]` | 启动一次性 SPAKE2 配对窗口，打印 8 位配对码与本机 SPKI 前 8 位 |
| `rwi-helper grant <principal> --cap <cap> [--target ...] [--expires ...]` | 被控端 policy authority 变更主体授权并热通知 agent |
| `rwi-helper revoke <principal> --reason <str>` | 立即写入吊销表、热通知 agent 断连并失效租约 |
| `rwi-helper doctor [--json]` | 检查文件权限、签名 DR、TCC 权限、端口绑定、账本完整性与 LaunchServices 无重复条目 |

## 6. 跨平台打包与首次远程引导规范

### 6.1 CI 产物契约（由 Thread 2 实现）

- 产出物：
  - macOS arm64：`rwi-bundle-<ver>-macos-arm64.tar.zst`（含 `RWI Helper.app`、`RWI Agent.app`、`rwi-helper` CLI 软链说明）+ 可选 `.pkg`；
  - Windows x64 / arm64：`rwi-bundle-<ver>-windows-<arch>.zip`（含 `rwi-helper.exe`、`rwi-agent.exe`、`rwi-mcp.exe`）；
  - 根附带：`SHA256SUMS`、`release-manifest.json`、`release-manifest.json.sig`。
- **绝对不打包**：任何私钥、预配对证书、用户 profile、Magpie 配置或第三方远控软件。

### 6.2 借远程桌面工具（UU/向日葵/ToDesk/RustDesk）首次引导边界

| 步骤 | 执行者 | 通道 | 安全属性 |
|---|---|---|---|
| 1. 传入安装包与 `SHA256SUMS` | 用户 | 远程桌面文件传输 | 公开/已签名产物，不含任何秘密 |
| 2. 运行 `rwi-helper bootstrap --exposure overlay:tailscale0 --listen-pair` | 用户 | 被控端终端 | 私钥在本机生成并锁 `0700`/当前 SID；不经远控传输 |
| 3. 授权 OS 权限（macOS TCC / 防火墙） | 用户 | 远程桌面点击 OS 弹窗 | 人工批准，RWI 不绕过 |
| 4. 读出 8 位配对码与 SPKI 指纹 | 用户 | 远程画面（一次性、5 分钟、3 次作废） | SPAKE2 防离线爆破 |
| 5. 操控方执行 `rwi-mcp pair --code XXXX-XXXX --endpoint ...` | 用户/操控方 | RWI 直连/反向链路 | 交换 CA 证书与 SPKI pin |
| 6. `Describe` 验证直连正常后关闭远程桌面 | 用户 | RWI 链路 | 远程桌面退出历史舞台，零运行时依赖 |

## 7. AI 防自批确认（Self-Approval Guard）

- Helper 弹出的所有敏感确认窗口（更新确认、高危能力 `input`/`transfer`/`preempt` 授权确认、降级确认）必须带有稳定的进程与窗口标识：
  - macOS：独立 bundle ID `com.destroyedteam.real-world-interaction.rwi-helper` + 窗口标识符 `rwi.consent.dialog`；
  - Windows：进程可执行名/签名属于 Helper 目录 + 窗口类/属性 `RWI_CONSENT_DIALOG`。
- `rwi-agent` 在所有输入路径（包括前端点击、热键、后台 AX/UIA 动作）的派发前门禁中，检查目标窗口或当前前台/命中窗口是否归属 `rwi-helper` 确认对话框：若是，**无条件拒绝**并返回 `human_consent_required`，与系统 TCC/UAC 弹窗同等待遇。

## 8. 测试分层

| 层 | 内容 |
|---|---|
| 单元（离线） | JCS 验签、根轮换链验证、`rollback_floor` 防回滚、`expires_at` 防冻结、zip-slip 拒绝、DR 变化强制降级为 `cold`、CLI `--json` 退出码 |
| 集成（离线，故障注入） | `current.json` 切换中 SIGKILL 断电模拟（验证不断裂且 `trust/`、`state/` SHA256 零变化）；模拟在途派发超时 `drain` 保留 `effect_unknown`；模拟新版启动即崩溃触发自动回滚与 24h 熔断；本机 IPC 拒绝非同 UID/SID 连接 |
| 白盒 | 检查安装包与 `bootstrap` 后目录中零对端私钥、零 Magpie 标识；检查 `rwi-agent` 拒绝向 `rwi.consent.dialog` 派发输入 |
| 实机（需分配目标） | macOS 同 DR 进程热更新验证 TCC 4/4 保留且 LaunchServices 无重复条目；Windows 非管理员账户 `bootstrap` + 内容寻址热升级 + 计划任务恢复 |
