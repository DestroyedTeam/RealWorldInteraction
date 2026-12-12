# ADR 0005：跨网络传输、双向互联安全边界与受控辅助通道

日期：2026-12-10（2026-12-13 依用户跨网优先级纠偏与 Track C `AUDIT-20261213-001` 裁决补充 `ADR0005-CROSSNET-DEFERRED-FINAL`）。状态：**提议（Proposed）**，等待 Track C 独立终审官审阅和用户确认；其中跨网真机验收已正式登记为 **`ADR0005-CROSSNET-DEFERRED-FINAL`（最终独立门禁，不阻断其他非跨网验收）**。本文是 ADR 0002 的架构细化与演进，**不是实现或能力验收声明**。本轮只改文档，不改 `crates/`。

配套设计细节：[跨网传输与辅助通道设计](../design/2026-12-10-cross-network-transport-and-channels.md)。分阶段里程碑：[架构演进路线图](../design/2026-12-10-architecture-evolution-roadmap.md)。

## 1. 背景：当前已核实事实

下表的结论都来自 `origin/main` `5916a67` 的只读核查，路径相对仓库根。

| 主题 | 已核实事实 | 出处 |
|---|---|---|
| 拨号方向 | 只有 adapter（`rwi-mcp`）主动拨 agent，没有 agent 主动拨出、反向连接或中继路径 | `crates/rwi-native-link/src/device/client.rs:227`、`crates/rwi-agent/src/main.rs:135,181` |
| 监听地址 | `Config.bind: SocketAddr` 只拒绝多播；`0.0.0.0` 和局域网 IP 都能通过校验。只有 Fixture 平台强制 loopback | `crates/rwi-agent/src/config.rs:28,73,118` |
| 帧格式 | 换行分隔的 JSON。请求上限 1 MiB，响应上限 32 MiB，内联 artifact 上限 8 MiB；wire 协议 v2 | `crates/rwi-native-link/src/protocol/frame.rs:9-55`、`device.rs:17-18,163-193`、`crates/rwi-core/src/lib.rs:69` |
| TLS | rustls 0.23，仅 TLS 1.3，强制双向证书；禁用 early data 和会话恢复；SNI 固定为 `rcu-agent.local`，它是名字，不是地址 | `crates/rwi-link-trust/src/lib.rs:44,319-370`、`verifier.rs:70-71` |
| 证书固定（pinning） | 先按私有 CA 做 WebPKI 校验，再追加 leaf 固定。两种形态：`spki:` 前缀表示 SPKI SHA-256（可续期配对用这种），无前缀表示旧式整张 leaf DER 的 SHA-256 | `lib.rs:1-6,53-95`、`verifier.rs:20-31`、`renewal.rs:199,274` |
| 证书寿命 | leaf 180 天，到期前 30 天用同一把密钥续期，所以 SPKI 不变；根证书轮换需要显式迁移；**没有 CRL/OCSP，也没有吊销通道** | `renewal.rs:16-19,381-386,416-419` |
| 配对 | 没有配对码，也没有网络配对协议；在 Unix 主机上离线生成配对材料，再把私有 bundle 带到 Windows | `provision.rs:147-198`、`crates/rwi-agent/src/bin/rwi-agent-package.rs:53-184` |
| ⚠ 私钥集中 | Windows 初始 bundle 带着 **CA 私钥以及 controller 和 model 的私钥**，导入后存放在 `renewable-win11\` | `rwi-agent-package.rs:143-161`、`crates/rwi-agent/src/install.rs:206-221` |
| 主体（principal）授权 | `Principal{certificate, observe, input}`，粒度是主体级全有或全无，没有按能力、目标或时效划分的 scope | `config.rs:9-22,77-88`、`runtime.rs:150-174` |
| 剪贴板 / 文件传输 | 明确不做：`set_text` 和输入路径写着 "no clipboard"；文件只能按字节范围读取 PNG artifact | `crates/rwi-core/src/set_text.rs:38`、`crates/rwi-core/src/device/catalog.rs:29,175` |
| Magpie | 产品代码、tools 和 integrations 里零命中；只出现在治理和状态文档里，作为跨模型评审记录 | 对 `crates/ tools/ integrations/ architecture/` 做 grep |

结论：当前链路适合**本机和同一二层网络**。跨 NAT、受限出口、多操控方和双向互控有三个硬缺口：入站可达性、配对信任，以及授权粒度和吊销。

## 2. 决策总览

```mermaid
flowchart LR
  subgraph OP["操控方 (Operator Host)"]
    H["AI Harness + MCP client"] --> A["rwi-mcp adapter"]
  end
  subgraph UL["底层承载 (Underlay，一律视为不可信字节管道；按优先级排序)"]
    L1["T1 直连: LAN / 公网 IPv6 / 端口转发"]
    L2["T2 Overlay (跨网首选): Tailscale / WireGuard / ZeroTier"]
    L25["T2.5 原生打洞 (远期 R2): ICE/STUN + QUIC, TURN 兜底"]
    L4["T4 Agent 反向出站: PARK/CLAIM + 可选自托管盲中继"]
    L3["T3 可选兼容/测试承载: FRP stcp/xtcp / SSH -L (非默认)"]
  end
  subgraph TG["被控端 (Target Device)"]
    G["rwi-agent: 身份 / 授权 / 租约 / 账本"]
  end
  A -- "端到端 mTLS 1.3 + SPKI pin" --> L1 & L2 & L25 & L4 & L3 --> G
```

### D1. 承载无关的端到端 mTLS（最高优先约束）

- RWI 设备链路的**唯一安全边界是端到端 TLS 1.3 双向认证 + SPKI pin**。LAN、Tailscale、WireGuard、FRP、SSH 隧道和盲中继都只是**不可信的 L3/L4 字节管道**，网络层加密不替代 RWI 身份。
- **禁止任何中间层终结 RWI 的 TLS**，包括 TLS 终结型反向代理、HTTP 网关、CDN、"HTTPS 穿透"产品和 FRP 的 `https2http` 插件。需要 443 出口时，只能把 RWI TLS 原样封装在外层通道里（见 D3）。
- 地址不等于身份：同一个 `DeviceId` 可以有多条候选路径（LAN IP、tailnet IP、FRP visitor 端口、反向会话），**换路径不换 pin，也不换授权**。
- SNI `rcu-agent.local` 继续作为固定的服务身份名，不随地址变化。改名到 `rwi-agent.local` 需要单独做兼容迁移：双名接受加 wire 能力声明。

### D2. 承载层分级与默认优先级：选什么，以及为什么

先厘清四个常被混用的维度：**P2P**（两端最终直连）、**隧道**（把一种协议封装进另一条连接，可直连也可经中继）、**打洞**（让两个 NAT 后端点尝试建立直连）、**中继**（直连失败时由第三方转发密文字节）。在物理网络边界上，**若两个端点均位于私有 IPv4 NAT/CGNAT 之后，既无公网 IPv6、无端口转发、无现成 Overlay，又没有任何公网协调/打洞/中继点（STUN / rendezvous / DERP / TURN / 自建 relay），则网络层不可能保证互通**。因此"免自建公网服务器"可通过公网 IPv6 或现成 Overlay 实现，但不能脱离网络可达性定律。

跨网默认优先级（从首选到可选兼容）：

| 优先级 / 层级 | 场景 | RWI 需要做什么 | 安全前提 | 定位与结论 |
|---|---|---|---|---|
| 0 · T0 本机 | Host 和 agent 在同一台机器 | 继续用 loopback；后续可改为 Unix socket 或 Windows named pipe 并校验对端 OS 身份 | OS 用户隔离 | 保留（ADR 0002 §3） |
| 1 · T1 直连（LAN / 公网 IPv6 / 显式端口转发） | 同一网段、VM 桥接/共享网，或一端具备可达公网 IPv6 / 显式端口转发 | `exposure` 显式声明网卡或 CIDR（D4） | 端口只暴露在声明的网卡上 | **默认直连方案** |
| 2 · T2 Overlay VPN | 跨 NAT 或异地公网（如上海↔北京、手机流量↔家庭 WiFi），用户使用 Tailscale / WireGuard / ZeroTier | 零协议改动，只把虚拟网卡地址当成 T1 的一种 `exposure` | WireGuard 端到端加密，P2P 打洞优先、失败回落 DERP 只转发密文 [^ts-nat][^ts-derp][^wg]；建议配合 ACL 收窄可达端口 [^ts-acl] | **当前跨网首选方案**（无需用户自建 `frps`） |
| 3 · T2.5 原生 P2P 打洞（远期 R2） | 无现成 Overlay 时的 P2P 优先跨网 | 另立 R2 评审：ICE/STUN 发现公网映射 + QUIC 打洞，失败回落 TURN/盲中继 | 仍受 D1 端到端 mTLS 约束；仅在 R2 独立立项评估 | 远期演进方向 |
| 4 · T4 Agent 反向出站 | 被控端在严格 CGNAT/企业防火墙后、零入站端口 | **新增能力**：agent 主动出站拨号，外层 TLS + 双向签名 `PARK`/`CLAIM`，内层 TLS 角色不变（D3） | 同 D1；盲中继仅见加密字节与元数据 | 新增，面向零入站环境（分阶段实施） |
| 5 · T3 L4 转发（FRP `stcp`/`xtcp` / SSH `-L`） | 用户已有公网 VPS 或仅作受控 L4 透传测试载体 | 零协议改动；只能用纯 TCP 透传 | 优先 FRP `stcp`/`xtcp`（visitor + secretKey，不在公网开业务端口）[^frp]；禁止无白名单 `tcp` 裸露 | **`optional compatibility underlay / test carrier`（可选兼容承载，非 RWI 默认跨网方案）**：本质是需自备公网 `frps` 的中继，不满足开箱即用 |

不采用的做法：

- **不把 FRP 当作 RWI 默认跨网方案**：FRP 依赖用户自备公网服务器与服务端运维，仅保留为可选兼容承载与受控实验载体。
- RWI 自建或托管中继云、厂商账号体系。ADR 0002 §11.4 "暂缓中继穿透平台"的立场延续：只提供**可自托管**的盲中继，不提供 SaaS。
- 常驻局域网扫描和 mDNS 自动发现。地址由配对和 profile 显式给出。
- 把 Tailscale、WireGuard 或 FRP 的客户端库编译进 RWI 二进制。它们是用户自装的 underlay，RWI 不替用户配置网络。

### D3. Agent 反向出站：TCP 方向与 TLS 角色解耦

- **TCP 由谁发起，和 TLS 里谁当 server、谁当 client 是两回事。** 反向模式下，agent 主动发起 TCP 连接，连到操控方的 rendezvous 监听器（或盲中继）；连上之后**仍由 agent 当 TLS server、adapter 当 TLS client**。这样现有的 verifier、SNI、客户端证书强制和 pin 逻辑可以原样复用，授权语义也不变（ADR 0002 §3.4 已要求"身份、授权、路由语义不变"）。
- 第一阶段（R1）用**预拨连接池**：agent 维持 k 条（默认 2，上限 8）空闲的反向连接，挂在 rendezvous 上。adapter 每发一个请求就取走一条，按现有"一连接一请求"或 keepalive ALPN 语义使用；agent 发现池子少了就补拨，补拨用指数退避加抖动。这样**不引入新的多路复用协议**，不确定结果、不重放等语义也不变。
- **反嗅探与反连接池耗尽（DoS）硬约束**：**禁止在不可信网络上以明文发送长期静态 `rendezvous_id`**。`PARK` 与 `CLAIM` 控制前导必须经由外层 TLS（`rwi-rendezvous-v1`）或已加密 overlay 传输，且 `CLAIM` 必须携带由已配对操控方签名的短时认领票据（覆盖 `rendezvous_id + claim_nonce + issued_at + expiry`，有效期 ≤ 30 s，rendezvous 侧做 nonce 防重放校验）；`PARK` 同样携带被控端 rendezvous 密钥签名或准入凭证。外层 TLS 与认领鉴权只防 DoS 与未授权拼接，**不替代内层端到端 RWI mTLS 1.3 + SPKI pin**。
- 第二阶段（R2，需要另行评审）可以评估 QUIC（RFC 9000）[^quic] 的流多路复用，或者 WebSocket（RFC 6455）[^ws] 封装，用来穿过只放行 443 的出口。两者都只作为**外层承载**，内层仍是 D1 的 RWI TLS（双层 TLS），外层 TLS 不参与 RWI 授权。
- 盲中继（`rwi-relay`，自托管、可选）：
  - 在外层 TLS 通道上校验 `PARK` 与签名 `CLAIM` 后，将两条出站连接按 `rendezvous_id` 拼接为字节隧道，**不终结内层 RWI TLS，不解析 RWI 帧，不保存业务数据**；
  - 中继自己的准入（外层 TLS + relay token 或签名 `CLAIM`）只用于防连接池耗尽滥用和计量，**不是 RWI 授权**；
  - 中继看得到的只有元数据：来源 IP、时长、字节数，必须写进隐私说明。
- 反向会话的上线和下线只影响 Transport 层状态（ADR 0002 §6），**不会让操作重放**；重连之后只做 Describe 和状态恢复。

### D4. 端口暴露策略（默认最小）

- agent 配置新增 `exposure` 字段：`loopback`（默认）、`interface:<name>`、`cidr:<a.b.c.d/n>`、`overlay:<name>`、`any`。
  - `any` 必须显式配置，并且会在 Describe 的能力和告警中回报 `exposure_any_warning`；
  - 拒绝"省略字段却监听 `0.0.0.0`"这种隐式行为。这一条在 Phase 1 研发阶段于 `config.rs` 落地，本 ADR 只规定契约。
- TLS 握手前的防护：每个来源 IP 的握手速率上限、握手超时（建议 ≤ 5 s）、并发握手上限独立于现有的 32 连接信号量，以及失败计数退避。这些都在握手阶段完成，不影响已认证的连接。
- 反向模式下 agent **不监听任何非 loopback 端口**，对外入站暴露为零。

### D5. 配对：每台设备自己生成密钥，不再分发私钥

当前的初始 bundle 把 CA 私钥和其他角色的私钥都分发到被控端。一台设备被攻破，就会泄露所有角色的身份，还能被拿来签发新的 leaf。这也阻碍"Windows 主控访问 Mac agent"这类双向部署。决定如下：

1. **私钥不出生成它的设备。** 每个端点（agent、adapter 或 controller 实例）在本机生成自己的长期身份密钥，以及一个只给自己签发 leaf 的本地 CA（path-length 0）。对端只保存**这个 CA 证书、当前 SPKI pin 和下一个 SPKI pin**。
2. **配对 = 交换"CA 证书 + pin"，并且经过认证的带外确认。** 默认用一次性配对码加 PAKE：
   - 协议用 SPAKE2，RFC 9382 [^spake2]；固定双方角色标识（`idA = "rwi-controller-v1"`、`idB = "rwi-target-v1"`），完整握手转录 `TT`（含角色、公开值与共享秘密）同时用于**显式双向密钥确认（Key Confirmation）**以及后续证书/授权交换的 **AEAD AAD 绑定**；密钥确认未通过前绝不发送证书或写入信任库；
   - 被控端通过一次性配对命令（由 `rwi-agent --pair-listen` / 独立一次性配对工具执行，运行态 Helper 不碰私钥，见 ADR 0006 §D1）生成并显示 8 位配对码，有效期 5 分钟，只能用一次，失败 3 次即作废；
   - 双方完成密钥确认并交换 CA 证书与 SPKI 后，被控端在写入 `principals` 前必须展示由转录派生的 SAS 指纹与对端标签，经本机用户显式确认（交互式 TTY 或 OS 原生模态对话框）方才落盘；
   - **纯 NAT 后（T4-only，零入站）目标的首次配对**：在尚无持久化 `rendezvous_id` 前，支持两条等价路径——(a) 反向一次性配对槽：被控端在生成 8 位配对码时同时生成一个一次性 `pair_slot`（有效期 5 分钟、单次使用），主动经外层 TLS 外拨到操控方 rendezvous 或用户自托管盲中继挂起，操控方凭 `pair_slot` 接入并走完 SPAKE2 + Key Confirmation 后再下发持久化 `rendezvous_id` 与双方证书；(b) 离线公钥包交换（仅含 CA 证书与 SPKI pin，**不含任何私钥**）；
   - 配对码（及 T4-only 的 `pair_slot`）可以通过 UU 远程、向日葵、ToDesk、RustDesk 或口头传递。**这些远程工具只是人工带外渠道，不进入 RWI 架构**（见 ADR 0006 §D6）。
3. 备选方式：双方各显示一个 SAS 指纹（例如 6 组 emoji 或数字）由人工比对，或者用已有的私有 bundle 离线导入（兼容现有流程，但升级版 bundle **不再包含任何私钥**）。
4. 迁移：现有的 renewable 配对保持可用，但标记为 `legacy_centralized_ca`，Describe 回报告警。迁移工具会为每个端点重新生成密钥、执行一次 D5 配对、删除被控端上的 CA 私钥，并留下审计记录。

### D6. 双向互联：两条独立的单向授权

```mermaid
flowchart LR
  WC["Windows 操控方 adapter<br/>(principal: win-op)"] -- "mTLS: win-op 证书" --> MA["Mac rwi-agent<br/>(principals 列表含 win-op, observe-only 默认)"]
  MC["Mac 操控方 adapter<br/>(principal: mac-op)"] -- "mTLS: mac-op 证书" --> WA["Windows rwi-agent<br/>(principals 列表含 mac-op)"]
```

- "Mac ↔ Windows 互控"等于**两次独立配对、两份独立授权**，没有隐式互信：A 能控制 B，不代表 B 能控制 A。同一台机器的 controller 身份和 agent 身份是两把不同的密钥。
- 最小权限主体：
  - 授权从现在的 `observe`/`input` 两级，扩展为**能力集合**：`observe`、`input`、`lifecycle`、`transfer.read`、`transfer.write`、`clipboard.read`、`clipboard.write`、`exec`（预留）；
  - 每个能力都可以带上 `targets`（可选的 app、窗口或桌面范围）和 `expires_at`；
  - 新配对的默认值是 `observe`，高影响能力需要在被控端由 policy authority（本机用户通过 Helper 或 CLI）再确认一次；
  - **授权写在被控端**，操控方自报的能力声明无效（ADR 0002 §6.3）。
- Mac 作为被控端时，agent 要暴露到非 loopback 网卡。这需要 D4 的显式 `exposure`，同时 macOS 应用防火墙会弹出入站提示，属于 OS 交互、需要用户批准，RWI 不绕过。
- 跨 OS 的共同约束：授权主体与 agent 运行所在的 OS 用户和会话绑定（现状：Windows 校验 SID，macOS 校验 `user_uid`，见 `install.rs:277-296`、`config.rs:47-54`），远端主体不会因此获得 OS 提权。

### D7. 证书轮换、吊销与审计

- **轮换**：leaf 默认寿命缩短到 90 天，到期前 30 天续期。续期时可以换密钥：新 SPKI 先作为 `next_pin` 预告，经已认证通道下发给所有已配对的对端，双 pin 重叠一段时间后再切换。根 CA 轮换用"旧根签署的轮换声明"，模式类似 TUF 的 root N 签 root N+1 [^tuf]，不需要重新配对。
- **吊销**：被控端维护本地 `revocations`，即 SPKI 拒绝表加原因和时间，支持热加载（不重启）。命令是 `rwi-helper revoke <principal>`；吊销立即断开该主体的已有连接，并让它的租约失效（ADR 0007 fencing）。不引入 CRL/OCSP 基础设施：设备规模小、配对显式，本地拒绝表就够了，也更容易审计。
- **审计**：新增追加写、有界轮转的 `audit/transport.jsonl`，记录：
  - 握手结果、对端 pin 摘要、来源地址、承载类型（T0–T4）；
  - 配对、授权变更、吊销、exposure 变更。
  
  它和操作账本是两套记录，不包含屏幕内容和输入文本。

### D8. 受控辅助通道：文件分块传输与剪贴板

前提：不违反 ADR 0002 的 GUI/Shell 分离，也不违反 AGENTS.md 中"GUI 与终端是并行互补通道，互不作为对方的 fallback"的约束。

- **独立能力命名空间，独立授权，默认关闭。**
  - `transfer.*`、`clipboard.*` 不复用 `input` 授权，也不占用桌面输入租约（ADR 0007）；
  - 剪贴板有自己的 per-session 冲突域；
  - `computer.set_text` 继续"不用剪贴板"，**不能把剪贴板当作输入失败后的兜底**。
- **文件传输**：内容寻址加分块加断点续传（schema 见设计文档 §6）。
  - 单块原始 512 KiB，base64 后约 683 KiB，低于现有 1 MiB 请求帧上限；
  - 每块带 SHA-256，`commit` 时校验整个文件的 SHA-256，然后**原子 rename** 到被控端配置的 `transfer_roots`（inbox/outbox 沙箱目录）；
  - 禁止写任意路径、禁止跟随符号链接或 reparse point、禁止执行；实现必须使用固定目录句柄加防跟踪打开原语（Unix `O_DIRECTORY | O_NOFOLLOW` + `openat`/`renameat`，Windows `FILE_FLAG_OPEN_REPARSE_POINT` + 句柄相对校验与提交），杜绝校验与提交之间的 TOCTOU 路径逃逸；
  - 收到的文件打上 OS 来源标记：macOS 的 `com.apple.quarantine` 扩展属性，Windows 的 Mark-of-the-Web `Zone.Identifier`。具体 API 在实现时按官方文档核实；
  - 传输走**独立的连接或通道**，不和状态、取消、控制请求挤在同一个不可抢占的队列里（ADR 0002 §4）；
  - 有配额：单文件上限、每日字节数、并发会话数。
- **剪贴板**：
  - 只提供显式的 `clipboard.read` / `clipboard.write`，默认**不做持续同步**；
  - 类型限于 text/plain、image/png、file-list，其中 file-list 只给出 `transfer` 引用，不内联文件内容；
  - 读取时尊重 OS 的敏感标记，遇到就拒读：macOS `org.nspasteboard.ConcealedType` 和 `TransientType` [^nspb]，Windows `ExcludeClipboardContentFromMonitorProcessing` 等格式 [^wincb]；
  - `clipboard.write` 是对用户会话的副作用，必须带 `request_id`，遵循持久不重放规则；
  - **"写剪贴板"和"粘贴热键"是两个独立操作**，RWI 不提供自动粘贴组合。
- **受控命令通道（`exec`）**：保持 ADR 0002 §7 的结论，首期不做万能 shell。如果以后做，必须满足：
  - 结构化 argv、可执行文件白名单、`cwd` 限定在授权根目录内；
  - 超时和输出上限；
  - 独立授权、独立审计；
  - 不被任何 GUI 工具在内部调用。
  
  本 ADR 只为它预留能力名，不纳入里程碑。

### D9. Magpie 及其他验收便利工具的边界

- Magpie（以及 Codex、T3 Code、WorkBuddy 等 AI Harness 的模型代理、计费或路由组件）**只是测试验收时的便利工具，不属于 RWI 产品架构**：
  - 不出现在 RWI 架构图、产品依赖图、profile schema、配对流程或传输分级里；
  - RWI 不依赖它们才能联网、认证、更新或中继。
- 远程桌面工具（UU 远程、向日葵、ToDesk、RustDesk）同样只是**首次引导的人工载体**（ADR 0006）。
- 建议的门禁（在 Phase 0 架构治理门禁阶段落地，本 ADR 只提出要求）：`tools/check_architecture.py` 增加规则，`crates/` 里出现 `magpie` 标识即判为违规。

## 3. 后果

- 好处：跨网能力主要靠"承载层分级 + 反向出站"获得，**内层安全契约零变化**；去掉被控端上的 CA 私钥，消除单点泄露；双向互控在模型上自然成立。
- 代价：
  - 新增 PAKE 配对、吊销表、审计日志、反向连接池和传输与剪贴板 RPC，wire 需要声明新能力（建议 `device_protocol_version` 保持 2，用 capability 位协商，避免大版本破坏）；
  - 双层 TLS（R2）有额外 CPU 和 RTT 开销，必须实测，不能凭语言或协议名推断性能（AGENTS.md 基准规则）。
- 风险：
  - FRP `xtcp` 和 Tailscale 直连失败时会回落到中继，延迟上升，需要在 Describe 中回报路径类型；
  - 企业网络的 TLS 中间人设备会让 D1 直接失败，这是正确的 fail-closed 行为，应当报告 `transport_intercepted` 而不是降级。

## 4. 验收矩阵（离线优先 + 跨网终门禁顺序）

> **治理延期裁决（`ADR0005-CROSSNET-DEFERRED-FINAL`，Track C `AUDIT-20261213-001` `APPROVE`）**：
> 1. 全部既有 FRP / loopback 跨网记录严格锁为 **`PARTIAL / EVIDENCE ONLY`**，绝不标 `PASS`；
> 2. 真实跨网验收冻结并延期至**最终独立门禁**（待 LAN、VM、Android、桌面应用、Helper 与租约等非跨网实机验收全部闭环后再执行），期间不得改动端点网络/防火墙或阻断其他验收线；
> 3. 终门禁按 **P2P/Overlay → ICE/STUN/QUIC（若可用）→ T4 `PARK`/`CLAIM` → relay fallback** 顺序执行（FRP STCP 仅作可选兼容项）；严禁未经用户另行显式授权连接任何公网 VPS/ECS 或读取 `~/.ssh/config` 云端目标；所有脚本必须使用隔离 fixture 与按本次 PID 精确清理。

| 编号 | 场景 | 通过条件 |
|---|---|---|
| X-01 | 同一设备在 LAN 和 tailnet 两条路径之间切换 | pin 和授权不变；路径切换不引发任何输入重放；Describe 回报的 `path_kind` 正确 |
| X-02 | TLS 终结代理插入路径 | 握手失败，`transport_intercepted`；没有降级成明文或单向 TLS |
| X-03 | 反向池耗尽或断线 | 补拨退避有界；进行中的操作得到 `effect_unknown` 记录，没有被重发 |
| X-04 | 盲中继抓包 | 只能看到 TLS 1.3 密文和元数据 |
| X-05 | 配对码爆破或重放 | 3 次失败即作废；过期的码被拒绝；PAKE 转录不可离线穷举 |
| X-06 | 吊销主体 | 已有连接立即断开，租约失效，重连时拒绝，审计中有记录 |
| X-07 | 传输或剪贴板没有授权 | 拒绝，且不影响 `observe`/`input`；大文件传输期间 `cancel`/`status` 的延迟有上界 |
| X-08 | 被控端在 D5 迁移之后 | 磁盘上不存在任何对端私钥或 CA 私钥（白盒检查） |
| X-09 | Magpie 门禁 | `crates/` 中出现 magpie 标识时，架构检查失败 |

## 5. 需要用户或终审确认的决定

1. 是否批准用 SPAKE2 配对码作为默认配对方式（D5），并逐步淘汰"中心化 CA 私钥随 bundle 分发"。
2. 是否批准 T4 反向出站的 R1 阶段（预拨池），以及只提供"可自托管盲中继"、不做托管服务。
3. leaf 默认寿命从 180 天缩短到 90 天，并支持换密钥轮换（D7）。

## 参考

[^ts-nat]: Tailscale, "How NAT traversal works", https://tailscale.com/blog/how-nat-traversal-works
[^ts-derp]: Tailscale KB, "DERP servers", https://tailscale.com/kb/1232/derp-servers
[^ts-acl]: Tailscale KB, "Access control lists", https://tailscale.com/kb/1018/acls
[^wg]: J. Donenfeld, "WireGuard: Next Generation Kernel Network Tunnel", https://www.wireguard.com/papers/wireguard.pdf
[^frp]: fatedier/frp README：STCP / XTCP（secretKey + visitor，不需要在服务端开公网端口），https://github.com/fatedier/frp
[^quic]: RFC 9000, QUIC, https://www.rfc-editor.org/rfc/rfc9000
[^ws]: RFC 6455, The WebSocket Protocol, https://www.rfc-editor.org/rfc/rfc6455
[^spake2]: RFC 9382, SPAKE2, a Password-Authenticated Key Exchange, https://www.rfc-editor.org/rfc/rfc9382
[^tuf]: The Update Framework Specification（root 轮换、回滚和冻结防护），https://theupdateframework.github.io/specification/latest/
[^nspb]: NSPasteboard.org 标记类型约定（ConcealedType / TransientType），http://nspasteboard.org/
[^wincb]: Microsoft Learn, "Clipboard Formats — Cloud clipboard and clipboard history formats", https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats
