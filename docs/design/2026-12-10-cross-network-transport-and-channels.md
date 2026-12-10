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
    {"kind": "forward", "endpoint": "127.0.0.1:6000", "label": "frp-stcp-visitor", "priority": 30},
    {"kind": "reverse", "rendezvous": "rv-7c1e…", "priority": 40}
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

## 3. 反向出站 R1：预拨连接池

```mermaid
sequenceDiagram
  participant AG as rwi-agent (被控, NAT 后)
  participant RV as rendezvous 监听 (操控方 adapter 或自托管盲中继)
  participant AD as rwi-mcp adapter
  AG->>RV: TCP connect (出站)
  AG->>RV: PARK {rendezvous_id, pool_slot, nonce}  (明文前导, 仅路由用)
  Note over AG,RV: 连接挂起, 等待 adapter 认领
  AD->>RV: CLAIM {rendezvous_id}
  RV-->>AD: 拼接到一条已挂起连接
  AD->>AG: TLS 1.3 ClientHello (SNI rcu-agent.local, 客户端证书)
  AG-->>AD: ServerHello + 证书 (agent 仍是 TLS server)
  AD->>AG: 现有 wire v2 请求 (一连接一请求 或 keepalive ALPN)
  AG->>RV: 补拨新连接 (池水位 k)
```

- 明文前导 `PARK` 只包含路由所需的 `rendezvous_id`（配对时生成的随机 128 位值）、槽位号和 nonce，**不包含身份或授权**。认证完全由随后的 TLS 完成。前导长度上限 256 字节，2 s 内收不到就断开。
- 操控方 adapter 自己做 rendezvous 时，在本机或 overlay 上监听，这只要求**操控方**有入站可达性。
- 池参数：默认 k=2，上限 8；补拨采用指数退避 1 s → 60 s，带 ±20% 抖动；空闲连接每 25 s 发 TCP keepalive（R1 不加应用层心跳）。
- 盲中继 `rwi-relay`（可选，自托管）：
  - 中继只认 `PARK` 和 `CLAIM` 两种前导，按 `rendezvous_id` 一对一拼接，拼好后只做双向字节拷贝；
  - 中继准入（relay token）与 RWI pin 无关；
  - 中继日志只记录 `rendezvous_id` 的哈希、来源 IP、开始和结束时间、字节数；
  - 每个 `rendezvous_id` 有并发挂起连接上限，可以按 IP 限速。

## 4. 配对：SPAKE2 配对码

```mermaid
sequenceDiagram
  participant T as 被控 rwi-helper/agent
  participant O as 操控方 rwi-mcp pair
  T->>T: 生成本地 CA + leaf (私钥不出本机), 生成 8 位配对码 C (5 分钟, 单次)
  Note over T: 屏幕显示 C 与本机 SPKI 指纹前 8 位
  O->>T: TCP (经任一路径) + PAIR-HELLO {protocol: rwi-pair-v1}
  O->>T: SPAKE2(A, C)
  T-->>O: SPAKE2(B, C)
  Note over O,T: 派生 K; 失败计数 +1 (3 次作废)
  O->>T: AEAD_K { controller CA 证书, controller SPKI, 请求能力 }
  T-->>O: AEAD_K { agent CA 证书, agent SPKI, rendezvous_id?, 授予能力(默认 observe) }
  O->>O: 写 profile.agent_trust
  T->>T: principals += controller SPKI (能力=被控端确认后的集合)
  O->>T: 用新信任材料走正常 mTLS Describe 验证
```

- 配对协议 `rwi-pair-v1` 运行在一个**独立的、一次性的配对监听**上：只在 `rwi-helper pair --listen` 期间开启，绑定 `exposure` 允许的地址，配对成功、超时或失败作废时立即关闭。它与正式的设备端口分开，避免设备端口暴露出未认证的协议面。
- 被控端在授予 `observe` 以外的任何能力之前，都需要本机用户确认（Helper CLI 或 OS 对话框）。
- 审计事件：`pair_started`、`pair_failed{reason}`、`pair_completed{peer_spki_digest, granted}`。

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
- 拒绝的情况：文件名里有 `/`、`\`、`..`，有 NUL 或保留设备名（Windows `CON` 等）；目标已存在且没有声明 `overwrite`；目标路径解析后落到 root 之外（包括 symlink 或 reparse point）。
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
| 单元（离线） | profile 和授权 schema 的解析与兼容映射；`PARK` 前导的解析边界；transfer 文件名和路径拒绝表；SPAKE2 状态机的失败计数 |
| 集成（离线，loopback） | 两条模拟路径之间的切换；反向池耗尽和补拨；盲中继拼接后 pin 依然成立；TLS 终结代理（测试内置一个 MITM）被拒绝；大文件传输期间 `cancel` 的延迟 |
| 白盒 | 迁移后被控端目录里不存在对端私钥；审计日志里不出现内容字段 |
| 实机（需要分配目标） | Mac ↔ Win11 VM 走 LAN 和 tailnet；Windows 操控方对 Mac agent（Phase 2）；FRP stcp visitor 路径 |
