# 设计：多粒度输入租约仲裁与前台干扰分类状态机

日期：2026-12-10。状态：**设计草案**，对应 [ADR 0007](../adr/0007-controller-topology-and-concurrent-input-leases.md)。本文细化当前全局桌面锁（`crates/rwi-agent/src/runtime.rs:40-44`、`crates/rwi-core/src/lease.rs`）演进为多粒度租约、单调 fencing token 及前台防误触仲裁的契约。本文不代表任何代码已经实现。

## 1. 资源层级与多粒度标识 Schema

将原先仅由 `Identity::key()` 索引的全局 `InputDomain` 细分为四类具名资源域（前三类构成树状层级，第四类正交）：

```json
{
  "resource_domain": {
    "kind": "window_lane",
    "desktop_key": "sha256:<host|guest|session|seat|desktop>",
    "process_key": {
      "pid": 4120,
      "start_epoch": "1733821120042"
    },
    "window_key": {
      "native_window_id": "CGWindowID:8421",
      "generation": 12
    }
  }
}
```

| 域类型 | 唯一键 | 含义 |
|---|---|---|
| `DesktopDomain` | `Identity::key()` | 物理 HID 流（键盘/鼠标）、系统前台窗口、桌面级热键与激活 |
| `ProcessFocusDomain` | `(desktop_key, pid, process_start_epoch)` | 同一进程共享的焦点状态（如 macOS 进程内 key window / focused element / 后台伪激活 primer） |
| `WindowLane` | `(process_key, native_window_id, window_generation)` | 单窗口后台语义/定向操作通道；窗口销毁或句柄复用导致 generation 变化时自动失效 |
| `ClipboardDomain` | `(desktop_key, "clipboard")` | 按会话正交隔离的剪贴板写冲突域（ADR 0005 §D8），不阻塞也不被桌面输入租约阻塞 |
| `TargetProtocolDomain` | `(target_kind, target_id)` | 独立协议目标域（如自有 Chrome CDP target、Android 模拟器 serial，见 ADR 0008），与宿主 `DesktopDomain` 完全隔离 |

- **持久化 Fencing 计数器**：每个域在 `state/fencing/<domain-hash>.counter` 持久化一个单调递增的 `u64`（十进制字符串，写入后 fsync + 原子替换）。每次成功授予新租约、租约抢占或主体吊销均将其递增。

## 2. 意向锁兼容矩阵与死锁避免

采用多粒度意向锁（`IS` 意向共享、`IX` 意向排他、`S` 共享、`X` 排他；只读观察无需写锁，保留现有 `read_admission.rs` 有界准入）：

| 已持有 \ 新请求 | `IS` | `IX` | `S` | `X` |
|---|---|---|---|---|
| **`IS`** | 兼容 | 兼容 | 兼容 | 冲突 |
| **`IX`** | 兼容 | 兼容 | 冲突 | 冲突 |
| **`S`** | 兼容 | 冲突 | 兼容 | 冲突 |
| **`X`** | 冲突 | 冲突 | 冲突 | 冲突 |

### 2.1 加锁顺序与防死锁规则

1. **严格自顶向下顺序**：任何多域租约必须按 `DesktopDomain → ProcessFocusDomain → WindowLane` 顺序一次性原子申请或按序获取；**禁止**在已持有子节点锁的情况下原地阻塞升级父节点锁（防止两个窗口会话同时升级 `DesktopDomain:X` 造成死锁）。
2. **后台升级前台协议**：若会话 A 已持有 `WindowLane(W1):X` 且需要执行前台 HID 动作，必须通过 `computer.claim(upgrade_from: token_A, scope: desktop)`：
   - 仲裁器先检查是否允许无等待升级；若 `DesktopDomain` 上存在其他会话持有的 `IX`（例如会话 B 正持有 `WindowLane(W2):X`），**绝不抢占会话 B**，而是按策略返回 `desktop_busy` 或由调用方先释放自有窗口锁后进入 `DesktopDomain:X` FIFO 队列等待。
3. **防饥饿（Writer-Barrier FIFO）**：当有 `DesktopDomain:X` 请求在队首等待时，新的 `DesktopDomain:IX`（新的后台窗口申请）必须排在该 `X` 请求之后，避免源源不断的后台窗口会话把前台任务永久饿死；已持有的后台窗口租约继续自然执行并在 TTL 或 release 时退出。

## 3. 动作类别到锁域与隔离（Fence）范围的完整映射

### 3.1 动作锁域映射与 `background_isolated` 准入门槛

| 动作类别 | 代表操作 / 平台 API | 默认锁要求 | 降级/开放前提 |
|---|---|---|---|
| **前台 HID 输入** | Win `SendInput`；macOS HID `CGEventPost`、可见光标移动、全局热键、跨应用拖拽 | `Desktop:X` | 永久 `Desktop:X`，永不降级 |
| **前台激活 / 切窗** | `activate_window`、`focus_window`、`bring_to_front` | `Desktop:X` | 永久 `Desktop:X` |
| **进程内焦点/窗口状态** | macOS `AXFocused`、后台伪激活 primer、`select_window_local`；窗口 resize/minimize/restore | `Desktop:IX` + `ProcessFocus:X` + `Window:X` | 若平台实现需激活前台（如未验证无抢焦），退化为 `Desktop:X` |
| **后台语义动作** | macOS AX `AXPress`/`AXValue`；Win UIA `Invoke`/`Toggle`/`Scroll`/`ValuePattern`；Linux AT-SPI Action | `Desktop:IX` + `ProcessFocus:IX` + `Window:X` | 仅当平台能力声明 `background_isolated: true` 且 `evidence_level == "native_verified"` 时启用；否则保守升级为 `Desktop:X` |
| **窗口定向合成事件** | macOS `CGEventPostToPid`（按窗口寻址） | `Desktop:IX` + `ProcessFocus:X` + `Window:X` | 同进程串行；仅当实测证明不改进程焦点且无事件串扰时，方可降至 `ProcessFocus:IX` |
| **自有浏览器 CDP / 模拟器 ADB** | `browser.act`（自有 `--remote-debugging-pipe`）、`android-adb` 输入 | `TargetProtocolDomain:X` | 与宿主 `DesktopDomain` 完全并行 |
| **剪贴板写入** | `clipboard.write`（ADR 0005） | `ClipboardDomain:X` | 与输入锁正交 |
| **只读观察** | `observe`、`capture_visual`、`snapshot`、`targets` | 无写锁（走 `read_admission`） | 不被慢写阻塞 |

### 3.2 不确定性与隔离（Fence）范围精准收窄

| 故障/不确定场景 | 隔离（Fence）范围 | 对同机其他会话的影响 | 解除条件（`computer.recover_input`） |
|---|---|---|---|
| 后台语义动作结果不确定（无按键/鼠键按下） | 仅 `WindowLane`（涉焦点则含 `ProcessFocusDomain`） | 其他窗口会话与前台桌面不受影响 | 仅需独占该 `WindowLane` 并确认窗口状态可读、无挂起动作 |
| 窗口定向事件按键释放状态不明 | `DesktopDomain`（保守，因 OS 修饰键/按键状态可能全局可见） | 阻止同桌面新写，只读继续可用 | 需 `DesktopDomain:X` + 证明零按键/按钮处于按下状态（沿用 `fence.rs`） |
| 前台 HID 派发中断或释放证明失败 | `DesktopDomain` | 阻止同桌面新写，只读继续可用 | 需 `DesktopDomain:X` + 物理/逻辑按键释放证明 |
| 会话切换 / 锁屏 / 安全桌面 | `DesktopDomain`（若在途有按住输入）且全部旧引用失效 | 所有旧 token 与 ref 立即过期 | 会话回到交互态后按需恢复并重新 `observe` |

## 4. 租约协议升级：Fencing Token、续期与多主控仲裁

### 4.1 `computer.claim` / `renew` / `release` 扩展契约

```json
// 请求: computer.claim
{
  "target_ref": "win:8421@gen12",
  "lane": "window_background",        // "desktop_foreground" | "process_focus" | "window_background" | "clipboard"
  "ttl_ms": 15000,                    // 100..=60000
  "wait_ms": 5000,                    // 0..=30000
  "renew_token": null,                // 续期时传入既有 lease_token
  "request_preempt": false            // 仅当被控端授予该主体 preempt 能力且 priority_class 高于现持有者时有效
}
```

```json
// 响应: ClaimGrant (v2)
{
  "lease_token": "lse_01J...",
  "domain_key": "winlane:9f3a...",
  "lock_mode": "X",
  "fencing_token": "4821",            // 单调 u64 的十进制字符串
  "acquired_unix_ms": 1765382400100,
  "expires_unix_ms": 1765382415100,
  "waited_ms": 120,
  "contended": true
}
```

### 4.2 解除 LeaseBook 长时间持锁与派发前 Fencing 核对

解决现有 `crates/rwi-core/src/engine_mutation.rs:55-58` 在整个原生派发期间持有 `LeaseBook` 互斥锁的并发瓶颈：

1. **派发前**：短暂锁定 `LeaseBook`，核对 `lease_token` 未过期、`fencing_token == domain.current_fencing_token`、`domain` 未被 fence，记录 `dispatch_guard`（标记该域有在途派发，防止 TTL 到期在清理完成前把锁交给别人），随后**立即释放 `LeaseBook` 互斥锁**。
2. **派发中**：执行原生操作前，再次在原子变量上核对 `domain.current_fencing_token == expected` 且未被抢占/吊销；过期则立刻中止并返回 `lease_fenced_stale`。
3. **派发后**：释放 `dispatch_guard` 并写入操作结果回执；若在途发生取消/抢占/超时，沿用 `operation::resource_release_uncertain()` 与账本不重放规则。

### 4.3 多主控优先级、抢占与隐私脱敏

- **优先级归属**：`priority_class`（`owner` > `operator` > `automation`）仅从被控端 `principals` 配置读取（ADR 0005 §5），请求中任何自报字段被拒绝或忽略。
- **抢占协议**：
  1. 仅当调用方主体持有 `preempt` 能力且 `caller.priority_class > holder.priority_class`（或 `owner` 显式强制回收同级僵尸租约）时允许抢占；
  2. 被控端递增 `fencing_token`，向旧持有者的在途操作发出协作取消信号，等待至多 `preempt_grace_ms`（默认 1500 ms）让其完成按键释放；若旧持有者未证明释放，则对对应域置 fence，不把“脏桌面”直接交给新持有者；
  3. 旧持有者后续调用收到 `lease_preempted{preempted_by_class}`，**不重放**任何已发出步骤。
- **拒绝信息脱敏**：当主体 B 因主体 A 持锁而被拒时，除非主体 B 具有 `inspect_holders` 授权，否则 `desktop_busy` **只返回** `busy: true`、`retry_after_ms_bound` 与 `domain_kind`，**隐藏**主体 A 的 `pid`、窗口标题与 `holder` 标签。

## 5. 前台干扰分类、防抖状态机与 `interference_policy` 完整参数

本节落地用户纠偏：**不再遇到鼠标微抖、通知横幅或外部 CUA 瞬时扰动就盲目让路放弃**，同时坚守“绝不忽略目标窗口内的真实人工点击/按键”和“恢复永不重放已派发步骤”两条底线。

### 5.1 平台信号采集与归因

| 信号 | macOS 原生来源 | Windows 原生来源 | 自身事件排除方式 |
|---|---|---|---|
| `hid_physical` | 只读 `CGEventTap`（`kCGEventTapOptionListenOnly`）读取 `kCGEventSourceUnixProcessID == 0`（`CGEventSourceSecondsSinceLastEventType` 仅返秒数无 PID，作无 Tap 时的粗粒度降级补充；需如实注明虚拟 HID/内核级远控守护进程边界） | 低级钩子 `WH_MOUSE_LL` / `WH_KEYBOARD_LL`（运行在交互会话独立消息泵线程，超时预算 `< 5 ms`） | macOS 校验 `kCGEventSourceUnixProcessID == agent_pid` 且排除自身 user-data 标记；Windows 检查 `LLMHF_INJECTED` / `LLKHF_INJECTED` 为 `0` 视为物理输入 |
| `injected_flag` | 只读 `CGEventTap` 读取 `kCGEventSourceUnixProcessID != 0 && != agent_pid`（无 ListenEvent 授权时如实标 `unavailable`） | `LLMHF_INJECTED` / `LLKHF_INJECTED == 1` 且 `dwExtraInfo != rwi_magic_tag` | 精准识别**非 RWI 的第三方 CUA 注入** |
| `foreground_events` | `NSWorkspaceDidActivateApplicationNotification` | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` | 与 RWI 自己发起的激活事务 ID 与时间窗比对 |
| `focus_events` | AX `kAXFocusedWindowChangedNotification` | `SetWinEventHook(EVENT_OBJECT_FOCUS)` | 同上 |
| `pointer_delta` | `CGEventGetLocation` vs RWI 预期末位置 | `GetCursorPos` vs RWI 预期末位置 | 计算欧氏距离 `delta_px` |
| `session_events` | `CGSessionCopyCurrentDictionary`（锁屏/切换通知） | `WTSRegisterSessionNotification` + `OpenInputDesktop`（安全桌面/UAC/RDP） | 硬信号，不可被噪声过滤 |

> Windows 低级钩子注意事项：若系统因性能原因卸载钩子或权限不足，能力面板必须把 `hid_physical` / `injected_flag` 降级回报为 `unavailable`，并退回保守的 `GetLastInputInfo` + 前台句柄校验，绝不伪装成已完整检测。

### 5.2 分类决策规则（按优先级从高到低判定）

```mermaid
flowchart TD
  S["收到新信号事件"] --> C1{"session_change?<br/>(锁屏 / UAC安全桌面 / RDP断开)"}
  C1 -- 是 --> A1["Stopped: 硬停止 + 必要时 fence + 失效旧 ref"]
  C1 -- 否 --> C2{"目标窗口内物理 key-down / mouse-down<br/>或 sustain_window_ms 内物理按键/点击 >= 2?"}
  C2 -- 是 --> A2["sustained_human: 立即停批 + 释放 Desktop:X + 回报 human_takeover"]
  C2 -- 否 --> C3{"非 RWI 注入输入<br/>(external_automation)?"}
  C3 -- 是 --> A3["Backoff: 暂停退避 + 受限重激活预算(防抢焦拉锯)"]
  C3 -- 否 --> C4{"纯指针微移 < noise_pointer_px<br/>或焦点闪烁 < noise_focus_flicker_ms 已回原窗?"}
  C4 -- 是 --> A4["noise: 忽略扰动继续执行 + 写入 interference_trace"]
  C4 -- 否 --> A5["transient: 暂停未派发步骤 → 等 quiet_ms → 复核前置条件 → 仅继续未派发步"]
```

- **后台窗口特例**：当会话持有的是 `WindowLane` 后台租约时：
  - 人类在**其他窗口**上的所有鼠标/键盘操作 → 对本后台会话视为无关（不暂停、不让路）；
  - 人类点击或按键**落入本后台租约绑定的目标窗口** → 立即按该窗口的 `sustained_human` 停批并交出该 `WindowLane`，回报 `human_takeover`。

### 5.3 `interference_policy` 完整配置 Schema（被控端权威）

```json
{
  "interference_policy": {
    "noise_pointer_px": 8,
    "noise_focus_flicker_ms": 250,
    "transient_quiet_ms": 600,
    "transient_max_resumes": 2,
    "sustain_window_ms": 1500,
    "sustain_min_events": 2,
    "target_window_physical_input_immediate_yield": true,
    "external_backoff_initial_ms": 500,
    "external_backoff_max_ms": 3000,
    "external_max_attempts": 3,
    "reactivate_min_interval_ms": 5000,
    "reactivate_max_per_batch": 2,
    "auto_resume_after_human": false,
    "auto_resume_idle_ms": 10000
  }
}
```

- **单向收紧约束（Caller-Can-Only-Tighten）**：
  - 上述策略由被控端 policy authority 持久化在 agent 配置中（支持 ADR 0006 数据热更新）；
  - 调用方在单次 `act` / `claim` 中可传入可选覆盖 `interference_override`，但被控端逐项校验：只允许把行为改得**更保守**（例如减小 `noise_pointer_px`、减小 `transient_max_resumes`、增大 `transient_quiet_ms`、关闭 `auto_resume_after_human`），任何试图放宽的字段直接返回 `policy_override_rejected`。
  - `target_window_physical_input_immediate_yield` 在首版作为安全底线固定为 `true`，不可被调用方关闭。

### 5.4 `interference_trace` 回执证据 Schema

每次发生非空闲干扰事件（`noise` / `transient` / `sustained_human` / `external_automation` / `session_change`），操作回执附加脱敏追踪（不含按键字符、不含屏幕像素）：

```json
{
  "interference_trace": [
    {
      "ts_unix_ms": 1765382405210,
      "classification": "transient",
      "signal_kind": "foreground_events",
      "summary": "unowned_notification_banner_280ms",
      "steps_dispatched_before": 3,
      "steps_remaining": 4,
      "action_taken": "paused_then_resumed",
      "resume_index": 1
    }
  ]
}
```

- **恢复校验清单（`Revalidate` 阶段）**：安静期 `transient_quiet_ms` 满后，继续第 `steps_dispatched_before + 1` 步前必须全部满足：
  1. 当前 `fencing_token` 未变化且租约未过期；
  2. 目标窗口 `native_window_id` 与 `generation` 仍匹配且可见/未最小化；
  3. 无按键/鼠标按钮处于意外按住状态；
  4. 若需要前台，检查是否消耗 `reactivate_max_per_batch` 预算（未超限且距上次激活 `>= reactivate_min_interval_ms`）。
  任一失败立即转入 `Yielded`，回报 `interrupted_precondition_lost`，**绝不重放已执行的 3 步**。

## 6. 能力声明扩展（Describe）

在 `capabilities` 中新增两个自描述块，确保检测覆盖不足时诚实声明：

```json
{
  "concurrency_lanes": {
    "window_background_supported": true,
    "verified_background_actions": ["ax.press", "ax.set_value"],
    "foreground_only_actions": ["hid.click", "hid.key_chord", "send_input"]
  },
  "interference_detection": {
    "hid_physical": "available",
    "injected_flag": "available",
    "foreground_events": "available",
    "focus_events": "available",
    "pointer_delta": "available",
    "session_events": "available"
  }
}
```

## 7. 测试分层

| 层 | 内容 |
|---|---|
| 单元（离线） | IS/IX/S/X 兼容矩阵全组合；Writer-Barrier 防饥饿；单调 fencing token 过期拒绝；`interference_policy` 单向收紧校验；分类状态机全部边迁移（`noise`、`transient` 恢复上限、`sustained_human`、`external_automation` 重激活限流、`session_change`） |
| 集成（离线，模拟驱动） | 两个并发窗口会话各自持 `WindowLane:X` 重叠执行；第三个会话申请 `Desktop:X` 排队不抢占；高优先级主体带 `preempt` 抢占低优先级且旧持有者不重放；`desktop_busy` 对未授权主体的隐私脱敏；故障注入后台语义不确定仅 fence 单窗口不波及同机其他窗口 |
| 白盒 | 验证原生派发期间 `LeaseBook` 互斥锁已释放（读请求与不同窗口租约零阻塞）；验证 `interference_trace` 无键码明文与像素 |
| 实机（需分配目标） | macOS 双 App 后台 AX 真并发；Windows 注入低级钩子区分物理点击 vs 外部 `SendInput` CUA；真实人工竞争输入与系统通知弹窗瞬态恢复验收 |
