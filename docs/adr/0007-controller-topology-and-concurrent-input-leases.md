# ADR 0007：主控↔被控拓扑、多粒度输入租约与前台干扰仲裁

日期：2026-12-10。状态：**提议（Proposed）**，等待 Track C 独立终审官审阅和用户确认。本文细化 ADR 0002 §6.3 与 §6 表中 "Input lease" 一行，不是实现声明；本轮不改 `crates/`。

配套设计：[租约仲裁与干扰分类设计](../design/2026-12-10-lease-arbitration-and-interference.md)。分阶段里程碑：[架构演进路线图](../design/2026-12-10-architecture-evolution-roadmap.md)。

## 1. 背景：当前已核实事实

| 主题 | 事实 | 出处 |
|---|---|---|
| 两层互斥 | A 层是 agent 本地的 `InputDomain{key, gate: Semaphore(1), fenced: AtomicBool}`；B 层是 `LeaseBook`，由 `computer.claim/release` 驱动，底层用 flock 文件 | `crates/rwi-agent/src/runtime.rs:40-44`、`crates/rwi-core/src/lease.rs` |
| 粒度 | 两层的键都是 `Identity::key()`，也就是 `{host, guest, session, seat, desktop}` 的摘要，所以是**桌面级**；窗口、PID 和元素所在的 `Scope` 是另一个类型，并不参与互斥 | `crates/rwi-core/src/lib.rs:115-133`、`lib.rs:823-837` |
| 写入路径 | 所有 `writes:true` 的工具（包括后台 AX/UIA 语义动作）都要**同时**拿到桌面租约和全局 InputDomain gate。用 `try_acquire`，拿不到就返回 `input_busy`，不排队 | `crates/rwi-core/src/device/catalog.rs:25-152`、`crates/rwi-agent/src/runtime/dispatch.rs:127-150` |
| 隔离（fence） | 原生输入结果不确定或未释放时，fence 按桌面键置位；它从持久账本重建，只有 `computer.recover_input` 能清除，而且需要证明没有按键或鼠标按钮仍处于按下状态 | `dispatch.rs:215-234`、`runtime/recovery.rs:44-129`、`runtime/dispatch/fence.rs:4-55,156-207` |
| 租约属性 | TTL 100–60000 ms；**没有续期 API，没有单调递增的 fencing token**；等待是进程内 FIFO，`wait_ms` ≤ 30 s；没有抢占、优先级或接管；LeaseBook 的互斥锁会在整个原生派发期间一直持有 | `lease.rs:19-20,137-174,240-242,262-289,311`、`engine_mutation.rs:55-58` |
| 多主体 | 主体就是 mTLS 对端的 pin。回执按主体分开存放，但租约根目录 `shared-native` 由所有主体共享；拒绝时会返回持有者的 pid、目标、标签和剩余时间 | `runtime.rs:159-173,229-235` |
| macOS 干扰检测 | 只看 `CGEventSourceSecondsSinceLastEventType` 报告的 mouse-down 和 key-down，忽略移动；自身投递按 50 ms 时间窗扣除；**单次采样，阈值 1.2 s，失败即判为 `user_active`**，没有排队也没有恢复。前台激活、热键、可见桌面这几条路径不论什么情况都让路 | `crates/rwi-macos/src/activity.rs:12-20,69-123,160-172`、`native/input.rs:74-101`、`native/activation.rs:370-377,535` |
| Windows 干扰检测 | 每批次检查按键是否按住，并要求前台窗口一致，否则中止；激活前只要 `GetLastInputInfo` 的 tick 有**任何变化**就让路；`physical_motion_takeover_detection:false` | `crates/rwi-windows/src/input.rs:~270-288,347-372`、`crates/rwi-core/src/lifecycle_activation.rs:122,249`、`native/capabilities.rs:52` |
| 已登记的缺口 | 全局 HID 年龄 + 前台 PID 不能真正定位到窗口级活动；真实人工竞争输入和接管场景尚未验收；单凭"前台 PID 不变"不能证明没有干扰 | `docs/product/implementation-status.md:3168,4268`、`docs/research/2026-10-08-macos-background-survey.md` §4.4 |

**用户纠偏（任务书原文要点）**：前台策略**不能一碰到外部 CUA 或鼠标、焦点的轻微扰动就盲目让路放弃**，必须区分"瞬态误触或噪声"和"持续性的人工或外部接管"，并提供防抖、仲裁和可配置的恢复策略。

## 2. 决策

### D1. 拓扑：以 1 个主控对 N 个被控为主，多个主控接入同一被控时由租约强互斥

```mermaid
flowchart LR
  subgraph C1["主控 A (adapter, principal A)"]
  end
  subgraph C2["主控 B (adapter, principal B)"]
  end
  C1 -- "observe 并发" --> T1["被控 1 agent"]
  C1 --> T2["被控 2 agent"]
  C1 --> T3["被控 N agent"]
  C2 -- "observe 并发 / write 需租约" --> T1
  T1 --- AR["agent 侧仲裁: 多粒度租约 + fencing token + 干扰分类"]
```

- 主要形态是 1 个主控对 N 个被控：每个被控端的 agent 独立执行授权和租约，主控之间不共享状态。
- 多个主控接入同一被控端时：
  - 只读观察可以并发，但不能被慢的写请求拖住（沿用现有的读准入，`read_admission.rs:6-16`）；
  - **写入一律经过被控端 agent 侧的租约仲裁**；adapter 的本地状态永远不构成独占（ADR 0002 §6.3）；
  - 主控优先级（`priority_class`：`owner` > `operator` > `automation`）**由被控端的 policy authority 在主体授权里配置**，主控在请求里自报的优先级无效；
  - 抢占需要显式的 `preempt` 能力授权。被抢占方会收到 `lease_preempted`，附带抢占者的类别（是否显示抢占者标签取决于对方是否有权限看），并且**不会被重放**。
- 拒绝信息的隐私：`desktop_busy` 里的持有者 pid、标签和目标，**只有经过授权的主体能看到**；其他主体只拿到 `busy` 和剩余时间的上界。

### D2. 把全局 InputDomain 拆成多粒度资源层级

```mermaid
flowchart TB
  D["DesktopDomain<br/>key = Identity{host,guest,session,seat,desktop}"]
  P1["ProcessFocusDomain pid=101"]
  P2["ProcessFocusDomain pid=202"]
  W1["WindowLane win=A gen=g1"]
  W2["WindowLane win=B gen=g7"]
  W3["WindowLane win=C gen=g2"]
  CB["ClipboardDomain (per session, ADR 0005)"]
  D --> P1 --> W1
  P1 --> W2
  D --> P2 --> W3
  D -.-> CB
```

- 三级资源：
  - `DesktopDomain`：物理 HID 流，以及系统焦点和前台；
  - `ProcessFocusDomain`：按进程划分的焦点状态。在 macOS 上，同一进程的 key window、focused element 和"后台伪激活"状态由所有窗口共享；
  - `WindowLane`：窗口身份加 generation。
- 剪贴板是独立的 per-session 域，与上面的层级正交。
- 锁协议借鉴数据库的**多粒度锁**（意向锁 IS/IX/S/X）[^gray]：
  - 要锁一个 `WindowLane`，先对它的 `ProcessFocusDomain` 和 `DesktopDomain` 加意向锁；
  - 桌面上的 X 锁和任何窗口锁都互斥；
  - 不同窗口的 X 锁可以共存（前提见 D3）；
  - 固定按"桌面 → 进程 → 窗口"的顺序获取，避免死锁。
- 兼容矩阵和每种动作需要哪些域，详见设计文档 §2–§3。核心映射如下：

| 动作类别 | 例子 | 需要的锁 |
|---|---|---|
| 前台 HID 输入 | Windows `SendInput`；macOS HID 层 `CGEventPost`、可见光标移动、全局热键、跨应用拖放 | `DesktopDomain:X` |
| 前台激活或抢焦 | `activate_window`、`focus_window`、`bring_to_front` | `DesktopDomain:X` |
| 进程内焦点变更 | macOS `AXFocused`、后台伪激活 primer、`select_window_local` | `Desktop:IX` + `ProcessFocus:X` + `Window:X` |
| 后台语义动作（不改焦点） | AX `AXPress` 和 `AXValue`；UIA Invoke、Toggle、Scroll、`ValuePattern.SetValue` | `Desktop:IX` + `ProcessFocus:IX` + `Window:X` |
| 窗口定向的合成事件 | macOS `CGEventPostToPid`（按窗口寻址） | `Desktop:IX` + `ProcessFocus:X` + `Window:X`；经实测证明不改焦点后，可降到 `ProcessFocus:IX` |
| 自有浏览器 CDP | `browser.act`（ADR 0008） | 只锁 browser target 自己的 `WindowLane:X`，与桌面无关 |
| 只读 | observe、capture、snapshot | 无写锁，只走读准入 |
| Live 预览帧通道 | `live_image`、`present_remote`、`view_update` | **无排他锁**：独立无锁 1 槽最新帧缓冲 + 独立控制通道，绝不与 `context.gate` / `context.executor` 争锁 |

### D3. 窗口级后台并发只在证据成立时开放

- 一条后台路径要在 `WindowLane` 粒度上并发，必须在对应平台的能力描述里声明 `background_isolated: true`，并给出证据等级（`native_verified` 或 `fixture_only`）。**没有证据的路径保守地升级为 `DesktopDomain:X`**。
- 现状对照：
  - macOS 的 AX 语义动作和 `CGEventPostToPid` 已有后台验收记录，可以首批开放（`docs/design/computer-use-reference-notes-20260915.md`）；
  - Windows `SendInput` 要求前台，**永远是 `DesktopDomain:X`**；
  - Windows 的 UIA pattern 是否需要前台，目前**未核实**，必须逐个 pattern 实测后才能开放。
- 同一个 Host 上多个 Session（例如多个 AI 会话分别操作 Finder 和 Notes）：
  - 各自 claim 不同的 `WindowLane`，后台语义动作可以真正并发；
  - 任何一方要做前台 HID 动作时，都要升级为 `DesktopDomain:X`，与其他会话按 FIFO 排队；
  - 升级时**不能**偷偷抢占其他会话已经持有的窗口租约，而是等待，或者返回 `desktop_busy`。
- 原生线程亲和性：每个 `ProcessFocusDomain` 或窗口执行上下文可以有自己的 actor/worker（ADR 0002 §6.3）。并发上限从当前"每 context 一个 executor"演进为"每个锁域一个 executor 加全局有界池"，具体数值以实测为准。
- **Live 预览非争锁约束（2026-12-13 对齐 `AUDIT-20261213-002` / `RWI-TICKET-20261213-003`）**：Live 画面采集、呈现推送与 `ViewGate` 心跳必须与工具执行排他锁（`context.gate` / `context.executor`）完全解耦，采用无锁单槽丢旧帧（`1-slot drop-oldest`）和独立低延迟通道，杜绝长耗时原生工具调用期间因 `context_busy` 丢帧导致 Live 画面冻结 5–20 s；详细预览管线与宿主作用域规则见 ADR 0008 §D7。

### D4. 租约协议升级：fencing token、续期、精准隔离

- **单调 fencing token**：每个资源域维护一个持久化的 u64 计数，按十进制字符串序列化（ADR 0002 §5.1）。每次授予租约就加一；每次派发都携带当前 token，agent 原生派发前再比较一次，**过期的 token 一律拒绝**（`lease_fenced_stale`）[^kleppmann]。这样被暂停的老持有者恢复以后，也无法误发输入。
- **续期**：`computer.claim` 增加 `renew: {lease_token}`；TTL 上限维持 60 s。长任务靠心跳续期，**不再把 LeaseBook 的互斥锁持有过整个原生派发**（目前 `engine_mutation.rs:55-58` 是这样做的，改为派发前检查 token、派发后核对）。
- **隔离范围跟着不确定性走**：
  - 后台语义动作结果不确定（已证明没有按键或按钮被按住）：只隔离那一条 `WindowLane`，如果涉及焦点变更再加上 `ProcessFocusDomain`；
  - HID 层结果不确定（可能有键或按钮还按着）：隔离 `DesktopDomain`。这与现在 `fence.rs` 的"no-held-input proof"豁免是同一个思路，ADR 把它正式化；
  - `recover_input` 只需要对隔离所在的那一层取得独占，不必让整个桌面静默。
- 吊销主体（ADR 0005 D7）或 agent 换 epoch 时，这个主体的所有租约立即失效，token 增加。

### D5. 前台干扰仲裁：区分噪声、瞬态、持续接管和外部自动化

把"单次采样、1.2 s 阈值、一律让路"替换为**信号采集 → 分类 → 按策略处置**的状态机。

**信号**（按平台能力如实声明覆盖范围）：

1. **人工 HID 事件**：
   - macOS：通过只读 `CGEventTap`（`kCGEventTapOptionListenOnly`，需 Input Monitoring / ListenEvent 授权）逐事件读取 `kCGEventSourceUnixProcessID` [^cgpid]：`0` 判定为硬件 HID 物理输入（能力声明中如实注明虚拟 HID 驱动或内核级远控守护进程亦可能呈现为 `0` 的边界），等于 `agent_pid`（辅以 RWI 自身事件 user-data 标记）则精确排除，其他非 `0` PID 归因为外部软件注入（`external_automation`）；`CGEventSourceSecondsSinceLastEventType` 仅返回距上次事件的 `CFTimeInterval` 秒数、不携带事件对象或 PID，仅在未启用 EventTap 时作为粗粒度补充信号，取代当前 50 ms 时间窗近似扣除；
   - Windows：低级钩子 `MSLLHOOKSTRUCT` 和 `KBDLLHOOKSTRUCT` 里的 `LLMHF_INJECTED` / `LLKHF_INJECTED` 标志，可以区分"物理输入"和"注入输入" [^llhook]。**其他 CUA 的注入输入会带这个标志但不是 RWI 发的，因此能被识别为外部自动化**；`GetLastInputInfo` [^glii] 只作为粗粒度的补充信号。
2. **前台和焦点变化及其归因**：
   - macOS 用 `NSWorkspace` 的激活通知和 AX focused-window 通知；
   - Windows 用 `SetWinEventHook(EVENT_SYSTEM_FOREGROUND / EVENT_OBJECT_FOCUS)` [^winevent]；
   - 需要区分"RWI 自己的激活"和"外部原因"。
3. **指针位移**：实际光标位置和 RWI 预期位置之间的偏差，以及位移的幅度。
4. **会话事件**：锁屏、RDP 断开、安全桌面（UAC 或 Secure Desktop）、快速用户切换。这一类属于硬事件。

**分类与处置**：

| 分类 | 判据（默认值可配置） | 处置 |
|---|---|---|
| `noise`（噪声） | 只有移动、没有按钮或按键事件，位移 < 8 px；或焦点闪烁 < 250 ms 后回到原窗口 | **继续执行**，写入证据日志 |
| `transient`（瞬态干扰） | 单次的无主瞬态弹窗、通知横幅抢焦；或单个不在目标窗口内的点击；且在 `quiet_ms` 内恢复安静 | **暂停**未派发的批次 → 等待安静期 `quiet_ms`（默认 600 ms）→ **重新校验前置条件**：前台、目标 generation、指针位置、按键状态 → **只继续还没派发的步骤**。最多恢复 `max_resumes` 次（默认 2）；超出后升级为 `sustained` |
| `sustained_human`（持续人工接管） | 在 `sustain_window_ms`（默认 1500 ms）内，目标窗口或桌面出现 ≥ 2 次物理按键或按钮事件；或用户在目标窗口内的任何 key-down 或 mouse-down | **立即停止当前批次** → 让路：交出 `DesktopDomain:X`，状态变为 `suspended_by_human`，回报 `human_takeover` 并附证据。只有出现新的调用方意图，或策略允许在空闲 ≥ `auto_resume_idle_ms` 后自动恢复（**默认关闭**），才会恢复 |
| `external_automation`（外部自动化） | 不是 RWI 发出的注入输入，或者另一个协作 CUA 持有 RWI 租约 | 协作方按 D1/D4 的租约规则处理；非协作方先暂停并退避，超过预算后上报调用方。**禁止抢焦拉锯**：重新激活每 5 s 最多 1 次，每批次最多 2 次 |
| `session_change`（会话变化） | 锁屏、RDP 断开、安全桌面 | 硬停止；如果可能有键或按钮按着，就隔离 `DesktopDomain`；旧引用全部失效 |

**两条不可放宽的安全底线**：

1. **真实的人工点击或按键永远不会被"忽略"**：发生在目标窗口里的物理 key-down 或 mouse-down 一定会让当前批次停下。区别只在于停下之后是暂停后恢复，还是让路放弃。
2. **恢复永远不重放已经派发的动作**（ADR 0002 §6.1）。恢复的对象只能是还没派发的步骤，而且前置条件必须重新校验通过。

**后台窗口通道**：人在**其他窗口**活动，不影响后台 `WindowLane` 上的语义动作；人在**同一个窗口**里操作（例如点进了 RWI 正在后台操作的窗口），按该窗口上的 `sustained_human` 处理。这和现有"后台目标不让路"的行为（`activity.rs:160-172`）一致，并且把它精确到窗口。

**策略的配置权**：`interference_policy` 由被控端的 policy authority 配置；调用方在单次调用中**只能把它改得更保守**，比如缩短恢复次数或关闭自动恢复，不能放宽。完整参数见设计文档 §5。

```mermaid
stateDiagram-v2
  [*] --> Running
  Running --> Running: noise
  Running --> Paused: transient
  Paused --> Revalidate: quiet_ms 内无新信号
  Revalidate --> Running: 前置条件仍成立且 resumes < max
  Revalidate --> Yielded: 前置条件失效或 resumes 用尽
  Paused --> Yielded: sustained_human
  Running --> Yielded: sustained_human
  Running --> Backoff: external_automation
  Backoff --> Revalidate: 退避结束
  Backoff --> Yielded: 超出预算
  Running --> Stopped: session_change
  Yielded --> [*]: 回报 human_takeover / external_contention, 等待新意图
  Stopped --> [*]: 必要时 fence DesktopDomain
```

### D6. 对外的能力和证据契约

- 能力描述新增 `interference_detection`：列出可用信号（`hid_physical`、`injected_flag`、`foreground_events`、`focus_events`、`pointer_delta`、`session_events`）及各自的覆盖范围；不支持的项必须如实标为 `unavailable`（沿用 ADR 0002 §6.3 的"检测覆盖不足须明示"）。
- 每次暂停、恢复、让路都写进操作回执的 `interference_trace`，内容包括分类、信号摘要、时间戳和已派发的步数，供调用方和验收复核。**不记录**按键内容或屏幕像素。

## 3. 后果

- 好处：
  - 同一台机器上的多个会话可以在不同窗口上真正并发执行后台动作；
  - 前台不再因为噪声而轻易放弃，同时对真实的人工接管保持零容忍；
  - fencing token 消除了"老持有者恢复后误发输入"这类问题。
- 代价：
  - 锁层级、token 持久化、Windows 低级钩子（必须运行在 agent 的交互会话里，并且有性能预算）、macOS 事件源归因，都需要新的原生代码和测试；
  - 每个 UIA pattern 是否需要前台，要逐项实测。
- 风险：
  - 分类阈值不当会造成误判。因此默认值偏保守，并且必须用"真实人工竞争输入"做验收，不能拿 fixture 引起的前台切换来充数（`docs/validation/2026-10-10-comprehensive-native-acceptance-and-public-readiness.md:288,306`）。

## 4. 验收矩阵

| 编号 | 场景 | 通过条件 |
|---|---|---|
| L-01 | 两个主体同时写同一窗口 | 一方得到租约，另一方排队或收到 `desktop_busy`；拿着过期 token 的派发被拒 |
| L-02 | 两个会话分别后台操作两个不同 App（macOS AX） | 都成功且时间上重叠；可以看到并发证据 |
| L-03 | 后台会话持有窗口租约时，另一会话请求前台 HID | 排队等待，不抢占 |
| L-04 | 注入 < 8 px 的鼠标抖动 | 继续执行，`interference_trace` 记为 noise |
| L-05 | 系统通知横幅抢焦 400 ms 后回落 | 暂停 → 校验 → 恢复；已派发的步骤计数不变 |
| L-06 | 真人在目标窗口内点击 | 立即停止，回报 `human_takeover`；不自动恢复（默认） |
| L-07 | 另一个 CUA 用 SendInput 注入（Windows） | 识别为 `external_automation`；重新激活次数在上限之内 |
| L-08 | 锁屏或 RDP 断开 | 硬停止；需要时隔离，旧引用失效 |
| L-09 | 吊销主体 | 它的租约立即失效，token 增加 |

## 5. 需要用户或终审确认

1. D5 默认值（8 px、250 ms、600 ms、1500 ms、`max_resumes=2`，自动恢复默认关闭）是否可以作为首版基线。
2. 是否批准 D1 里由被控端配置主体优先级和 `preempt` 授权的模型。

## 参考

[^gray]: J. Gray, R. Lorie, G. Putzolu, I. Traiger, "Granularity of Locks and Degrees of Consistency in a Shared Data Base", IBM Research, 1976.
[^kleppmann]: M. Kleppmann, "How to do distributed locking"（fencing token），https://martin.kleppmann.com/2016/02/08/how-to-do-distributed-locking.html
[^cgpid]: Apple Developer, `CGEventField.eventSourceUnixProcessID`, https://developer.apple.com/documentation/coregraphics/cgeventfield/eventsourceunixprocessid
[^llhook]: Microsoft Learn, `MSLLHOOKSTRUCT`（`LLMHF_INJECTED`），https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-msllhookstruct ；`KBDLLHOOKSTRUCT`（`LLKHF_INJECTED`），https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-kbdllhookstruct
[^glii]: Microsoft Learn, `GetLastInputInfo`, https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo
[^winevent]: Microsoft Learn, `SetWinEventHook`, https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook
