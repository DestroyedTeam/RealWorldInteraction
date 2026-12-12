# 设计：跨网传输分级、反向出站、配对与受控辅助通道

日期：2026-12-10。状态：**设计草案**，对应 [ADR 0005](../adr/0005-cross-network-transport-and-auxiliary-channels.md)。下文的 schema 是契约草案；字段名在实现评审时可以调整，但语义约束不变。本文不代表任何代码已经实现。

## 1. Profile：同一设备的多条候选路径

现有的 `AdapterProfile.devices[]` 每台设备只有一个 `endpoint`（`crates/rwi-native-link/src/device.rs:96-147`）。演进为：

```json
{
  "device_id": "win11-office",
  "identity": "identity/win-op",
  "agent_trust": {
    "ca_certificate_der_b64": "…",
    "pins": ["spki:<sha256-hex>"],
    "next_pins": ["spki:<sha256-hex>"]
  },
  "paths": [
    {"kind": "lan",     "endpoint": "192.168.1.20:45128", "priority": 10},
    {"kind": "overlay", "endpoint": "100.101.102.103:45128", "label": "tailnet", "priority": 20},
    {"kind": "reverse", "rendezvous": "rv-7c1e…", "priority": 30},
    {"kind": "forward", "endpoint": "127.0.0.1:6000", "label": "frp-stcp-optional-compat", "priority": 40}
  ]
}
```

- `paths` 只说明**怎么到达**；信任材料只放在 `agent_trust` 里。任何一条路径的 TLS 都必须满足同一组 pin。
- `kind` 取值 `lan | overlay | forward | reverse | local`。Describe 回报实际使用的 `path_kind` 和 `path_label`。
- 兼容规则：老 profile 只有 `endpoint` 时，等价于一条 `{"kind": "lan"}` 路径。

## 2. 选路算法：只探测，不重复派发

1. 按 `priority` 升序，**只用 Describe 并发探测**。每条路径的超时沿用现有的 Describe 连接超时 1.5 s（`device.rs:19-21`）。
2. 第一条认证成功的路径成为本会话的**活动路径**；其余路径按 30 s 周期做后台健康检查（只发 Describe）。
3. 活动路径断开时：
   - 已经发出的写请求按现有语义变成 `effect_unknown`，**不在另一条路径上重发**；
   - 切换路径后先执行 Describe 和状态恢复，再接受新的写请求。
4. 同一个请求**永远不会**在两条路径上同时发送（不做 happy-eyeballs 式的双发）。

## 3. 反向出站 R1：防劫持预拨连接池

```mermaid
sequenceDiagram
  participant AG as rwi-agent (被控, NAT 后)
  participant RV as rendezvous 监听 (操控方 adapter 或自托管盲中继)
  participant AD as rwi-mcp adapter
  AG->>RV: 外层 TLS 1.3 (ALPN: rwi-rendezvous-v1)
  AG->>RV: PARK {rendezvous_id, pool_slot, nonce, expiry, agent_sig}
  Note over AG,RV: 验签通过后连接挂起, 等待已授权 adapter 认领
  AD->>RV: 外层 TLS 1.3 (ALPN: rwi-rendezvous-v1)
  AD->>RV: CLAIM {rendezvous_id, claim_nonce, issued_at, expiry, ctrl_sig}
  Note over RV: 验签 + expiry <= 30s + nonce 防重放; 失败直接断开
  RV-->>AD: 拼接到一条已挂起连接 (此后仅双向转发字节)
  AD->>AG: 内层端到端 TLS 1.3 ClientHello (SNI rcu-agent.local, 客户端证书)
  AG-->>AD: ServerHello + 证书 (agent 仍是内层 TLS server)
  AD->>AG: 现有 wire v2 请求 (一连接一请求 或 keepalive ALPN)
  AG->>RV: 补拨新连接 (池水位 k)
```

- **禁止明文静态 `rendezvous_id`**：`PARK` 与 `CLAIM` 前导必须运行在外层 TLS 1.3（ALPN `rwi-rendezvous-v1`）之上，防止被动窃听者嗅探 `rendezvous_id` 并反复伪造 `CLAIM` 耗尽反向连接池（DoS）。
- **双向签名与防重放**：
  - `PARK` 携带 `{rendezvous_id, pool_slot, nonce, expiry, agent_sig}`，由被控端在配对时注册的 rendezvous 身份密钥签名（或与中继预共享的准入密钥做 MAC），防止未授权节点占坑；
  - `CLAIM` 携带 `{rendezvous_id, claim_nonce, issued_at, expiry, ctrl_sig}`，由该 `rendezvous_id` 对应的已配对操控方密钥签名覆盖全部字段；rendezvous 核对 `expiry - issued_at <= 30 s` 且 `claim_nonce` 未在滑动防重放窗口中出现过，校验失败立即断开且**绝不消耗**挂起的被控端连接；
  - 前导长度上限 512 字节，2 s 内未完成合法前导立即断开。
- **与内层安全的职责边界**：外层 TLS 与 `PARK`/`CLAIM` 鉴权仅用于防池耗尽 DoS 与防非法拼接，**绝不替代内层端到端 RWI mTLS 1.3 + SPKI pin 认证**。
- 操控方 adapter 自己做 rendezvous 时，在本机或 overlay 上监听，这只要求**操控方**有入站可达性。
- 池参数：默认 k=2，上限 8；补拨采用指数退避 1 s → 60 s，带 ±20% 抖动；空闲连接每 25 s 发 TCP keepalive（R1 不加应用层心跳）。
- 盲中继 `rwi-relay`（可选，自托管）：
  - 外层仅维护 `rendezvous_id -> {agent_pub, controller_pub}` 注册映射以校验 `PARK`/`CLAIM`，拼好后只做双向字节拷贝，**不终结内层 RWI TLS**；
  - 中继日志只记录 `rendezvous_id` 的哈希、来源 IP、开始和结束时间、字节数；
  - 每个 `rendezvous_id` 有并发挂起连接上限，按 IP 与 `rendezvous_id` 限速。

## 4. 配对：SPAKE2 密钥确认、转录绑定与 T4-only 首次配对

```mermaid
sequenceDiagram
  participant T as 被控端一次性配对进程 (rwi-agent --pair-listen)
  participant O as 操控方 rwi-mcp pair
  T->>T: 本机生成 CA + leaf (私钥不出本机, Helper 不碰私钥), 生成 8 位配对码 C (5 分钟, 单次)
  Note over T: 屏幕显示 C (+ T4-only 时附一次性 pair_slot)
  O->>T: 经 LAN/Overlay 入站, 或 T4-only 经外层 TLS 反向一次性 pair_slot 汇聚
  O->>T: PAIR-HELLO {protocol: rwi-pair-v1, role: "rwi-controller-v1"}
  O->>T: SPAKE2(pA, C)
  T-->>O: SPAKE2(pB, C)
  Note over O,T: 计算转录 TT = H(idA || idB || pA || pB || K_shared)<br/>派生 Ke_enc, Ke_kc_A, Ke_kc_B, SAS (失败计数 +1, 3 次作废)
  O->>T: KEY-CONFIRM {macA = MAC(Ke_kc_A, TT)}
  T-->>O: KEY-CONFIRM {macB = MAC(Ke_kc_B, TT)}
  Note over O,T: 任一方密钥确认失败立即中止, 绝不发送证书
  O->>T: AEAD(Ke_enc, AAD=TT||"ctrl-payload") { ctrl CA 证书, ctrl SPKI, ctrl_rv_pub, 请求能力 }
  T-->>O: AEAD(Ke_enc, AAD=TT||"tgt-payload") { agent CA 证书, agent SPKI, agent_rv_pub, rendezvous_id?, 授予能力(默认 observe) }
  Note over T: 终端/OS 模态框展示 SAS 指纹与对端标签, 本机人工显式批准后才落盘
  O->>O: 写 profile.agent_trust (+ rendezvous 注册材料)
  T->>T: principals += ctrl SPKI (默认 observe), 通知运行态 agent 热加载
  O->>T: 用新信任材料走正常内层 mTLS Describe 验证
```

- **角色与转录强绑定**：`idA = "rwi-controller-v1"`、`idB = "rwi-target-v1"` 固定不可互换（防反射攻击）；全部配对载荷的 AEAD 均以完整 SPAKE2 转录哈希 `TT` 加角色/序号作为 AAD，且必须在双向 `KEY-CONFIRM` 通过后才允许交换证书与授权。
- **一次性配对入口与零 Helper 私钥暴露**：
  - LAN / Overlay 场景下，`rwi-pair-v1` 运行在一次性配对监听上（由 `rwi-agent --pair-listen` / 独立一次性配对进程按 `exposure` 绑定，不与正式设备端口混用）；
  - **纯 NAT 后（T4-only，零入站）场景下**：被控端在尚无持久化 `rendezvous_id` 时，由一次性配对进程同时生成短时 `pair_slot`（128 位随机值，有效期 5 分钟，单次消费），主动经外层 TLS 拨向操控方 rendezvous 或用户自托管盲中继挂起；操控方输入 `pair_slot` + 8 位配对码 `C` 接入并走完 SPAKE2 + Key Confirmation，确认后双方再交换并持久化正式的 `rendezvous_id` 与 `PARK`/`CLAIM` 验签公钥；
  - 若目标完全离线或无法访问任何中继，可使用离线公钥包（仅含 CA 证书 + SPKI pin，**零私钥**）+ 人工核对 SAS 指纹完成配对。
- **本机人工批准**：被控端在落盘新主体或授予 `observe` 以外任何能力前，必须经本机人工确认（交互式 TTY 核对 SAS 并输入一次性确认码，或 OS 原生模态对话框签发短时 `consent_token`，见 ADR 0006 §D7）。
- 审计事件：`pair_started`、`pair_failed{reason}`、`pair_completed{peer_spki_digest, granted, transport_mode}`。

## 5. 被控端授权 schema（替代 `observe` / `input` 布尔值）

```json
{
  "principals": [
    {
      "spki": "spki:<sha256>",
      "label": "mac-operator",
      "priority_class": "owner",
      "grants": [
        {"capability": "observe"},
        {"capability": "input", "targets": [{"app_bundle": "com.apple.Notes"}], "expires_at": "2027-01-01T00:00:00Z"},
        {"capability": "transfer.write", "roots": ["inbox"]},
        {"capability": "preempt"}
      ]
    }
  ],
  "revocations": [
    {"spki": "spki:<sha256>", "revoked_at": "2026-12-10T12:00:00Z", "reason": "device_lost"}
  ],
  "exposure": {"mode": "overlay", "name": "tailscale0"},
  "transfer_roots": {"inbox": "<abs>", "outbox": "<abs>"}
}
```

- 兼容规则：旧配置的 `observe:true` 等价于 `grants:[observe]`，`input:true` 等价于再加一项 `input`（不带 targets 限制）。
- `revocations` 支持热加载：agent 监视文件变化，或者由 Helper 通过本机 IPC 通知。加载后立刻断开相关连接，并让这些主体的租约失效。

## 6. 文件传输 RPC（`transfer.*`）

| 方法 | 请求要点 | 结果 |
|---|---|---|
| `transfer.offer` | `request_id`、`direction: put/get`、`root`、`name`（只允许文件名，不能带路径）、`size`、`sha256`、`chunk_size ≤ 524288` | `transfer_ref`、`missing_chunks` 位图（用于断点续传） |
| `transfer.put_chunk` | `transfer_ref`、`index`、`bytes_b64`、`chunk_sha256` | `accepted` 或 `duplicate`（同一 index 同一哈希时幂等）；index 相同但哈希不同则返回 `conflict` |
| `transfer.get_chunk` | `transfer_ref`、`index` 或字节范围 | `bytes_b64`、`chunk_sha256` |
| `transfer.commit` | `transfer_ref` | 校验整个文件的 SHA-256 → 打上来源标记 → 原子 rename；返回 `final_name` 和 `sha256` |
| `transfer.abort` / `transfer.status` | `transfer_ref` | 清理临时文件，或查询进度 |

- 临时文件放在 `root/.rwi-partial/`，以 `transfer_ref` 命名；超过 24 h 没有活动的会被清理。
- **防 TOCTOU 目录句柄与防跟踪原语**：打开 `transfer_roots` 时必须先以目录句柄固定根目录（Unix 使用 `open(O_DIRECTORY | O_NOFOLLOW)`，后续分块写入与最终提交一律基于该 `dirfd` 执行 `openat(..., O_NOFOLLOW)` 与 `renameat`；Windows 使用 `CreateFileW` 配合 `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT` 核验无 reparse point 并核对 `GetFinalPathNameByHandleW` 后基于目录句柄执行相对创建与 `SetFileInformationByHandle(FileRenameInfo)` 提交）。
- 拒绝的情况：文件名里有 `/`、`\`、`..`，有 NUL 或保留设备名（Windows `CON` 等）；目标已存在且没有声明 `overwrite`；目标路径或任一中间组件为 symlink / reparse point 或解析后落到 root 之外。
- 传输使用**独立的连接**（ALPN `rwi-transfer-v1`），与控制请求分开，这样 `computer.cancel` 和 `status` 的延迟不会因为大文件而上升。
- 上限（默认值，可配置）：单文件 2 GiB，每日 20 GiB，每个主体并发 2 个传输。

## 7. 剪贴板 RPC（`clipboard.*`）

| 方法 | 说明 |
|---|---|
| `clipboard.read` | `formats: [text, png, file_list]`。遇到敏感或临时标记时返回 `clipboard_concealed`，不返回内容；文本上限 1 MiB，图片按 artifact 机制返回 |
| `clipboard.write` | 必须带 `request_id`（持久不重放）；`format` 加内容（image 通过 artifact 或 transfer 引用）；返回 OS 的 change count / sequence number 作为证据 |
| `clipboard.watch`（R2，可选） | 订阅 change count 的变化，**只推送元数据**，不推送内容 |

- macOS 的证据用 `NSPasteboard.changeCount`，Windows 用 `GetClipboardSequenceNumber`。
- 冲突域是 per-session 的 `ClipboardDomain`（ADR 0007 D2），与输入租约无关。

## 8. 审计日志条目（`audit/transport.jsonl`）

```json
{"ts":"2026-12-10T15:00:00.123Z","event":"handshake","result":"ok","peer":"spki:ab12…(digest8)","path_kind":"overlay","remote":"100.101.102.103:51234","alpn":"rcu-device-v2-keepalive-v1"}
```

- 事件类型：`handshake`、`pair_*`、`grant_changed`、`revoked`、`exposure_changed`、`transfer_committed`、`clipboard_write`。
- 轮转：单文件 8 MiB，保留 8 个。不记录内容，只记录摘要。

## 9. 测试分层

| 层 | 内容 |
|---|---|
| 单元（离线） | profile 和授权 schema 的解析与兼容映射；外层 TLS `PARK`/`CLAIM` 验签、过期与 nonce 防重放；transfer 目录句柄/`O_NOFOLLOW`/文件名拒绝表；SPAKE2 角色绑定、Key Confirmation 失败中止与 3 次作废 |
| 集成（离线，loopback） | 两条模拟路径之间的切换；未签名/重放/过期 `CLAIM` 被拒且不消耗反向连接池；T4-only 一次性 `pair_slot` 首次配对闭环；盲中继拼接后内层 pin 依然成立；TLS 终结代理（测试内置一个 MITM）被拒绝；大文件传输期间 `cancel` 的延迟；symlink 竞态替换在 `commit` 时被 `O_NOFOLLOW`/reparse 守卫拦截 |
| 白盒 | 迁移后被控端目录里不存在对端私钥；审计日志里不出现内容字段 |
| 实机（`ADR0005-CROSSNET-DEFERRED-FINAL` 终门禁） | 待所有非跨网实机验收闭环后启动：P2P/Overlay（Mac ↔ Win 走 tailnet/WireGuard）→ ICE/STUN/QUIC（若可用）→ T4 `PARK`/`CLAIM` → relay fallback → 控制与 `transfer.*` 独立回读 → MITM/不重放；FRP `stcp` 仅作可选兼容项。公网 VPS/ECS 须用户另行显式授权，脚本须隔离 fixture + PID 级清理 |
