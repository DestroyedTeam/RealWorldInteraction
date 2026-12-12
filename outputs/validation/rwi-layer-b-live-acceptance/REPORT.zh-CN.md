# RWI Layer B 真机操作链验收报告

- 日期：2026-12-11
- 分支：test/offline-500-suite
- PR：[#42](https://github.com/DestroyedTeam/RealWorldInteraction/pull/42)（继续冻结，不合入）
- driver：tools/validation/rwi_layer_b_driver.py
- 结构化结果：results.json
- 结论：**真实 Layer B 清单 4/86 PASS（新增 X45–X48；其余 82 项仍未通过）；清单 82 项均为 SKIPPED_ENV；新增实机记录 3 条（1 FAIL、2 SKIPPED_ENV）。**

## 1. 端点核验

本轮没有根据用户描述推断设备身份，而是重新调用 RWI targets/discover：

- mac-host：available / macOS。发现 Vivaldi、Parallels Desktop/Windows 11、Clash Party、UU远程；Vivaldi 是用户既有 profile/页面，且窗口被 UU远程遮挡，未执行输入。
- win-phys-x64：available / Windows x86_64。发现并绑定 360ChromeX 隔离验收沙箱。
- win11-vm：available / Windows，但 fresh discovery 未返回可见、可绑定第三方应用窗口。
- debian13-vm：RWI 返回 device_unknown：当前网关未配对。
- emulator-5554：RWI 返回 device_unknown：当前网关未配对。

因此当前证据**不能**支持“5 端点均已形成可操作 RWI route”的结论。

## 2. 已执行真实操作链

### LIVE-WIN-360-NEG-001 — Windows 实体机 360ChromeX 隔离沙箱

真实序列：

1. fresh discover：360ChromeX.exe / PID 28980 / hwnd:90e72 / native_epoch 精确匹配。
2. attach_window：生成固定 window target。
3. bring_to_front：回读 already_foreground。
4. snapshot：确认页面为 RWI Third-Party Browser Acceptance Sandbox。
5. 点击 nonce 字段：回读 system_accepted=true；后续 snapshot 保持同一窗口。
6. 尝试输入临时 nonce：RWI 在 native dispatch 前以 text_value_precondition_unavailable 拒绝，未进行 fallback 或重放。
7. 勾选确认框：fresh snapshot 回读 checked=true。
8. 提交空 nonce：fresh snapshot 回读 ORACLE_CONFIRMED: | checked=true。
9. 取消勾选：fresh snapshot 显示网页错误页。
10. 尝试浏览器返回：stale_reference/native_epoch_changed，native_input_dispatched=false；没有重放。

**结果：FAIL。**  
安全层表现正确（无未知输入重放、无伪造成功），但业务沙箱暴露两个真实缺陷：空 nonce 被确认；取消勾选后状态机进入错误页。

截图：

- [确认回读](20261211T-win360-confirmed.jpg)
- [取消后错误页](20261211T-win360-unchecked.jpg)

## 3. 真实跨机/VM/模拟器链

本轮未冒充完成：

- macOS → Windows / Windows → macOS：SKIPPED_ENV，未形成可核验 paired route。
- Parallels Windows 11 guest：SKIPPED_ENV，宿主/guest 应用目标不可独立绑定。
- Debian 13 VM：SKIPPED_ENV，device_unknown / not paired。
- Android emulator-5554：SKIPPED_ENV，device_unknown / not paired。
- Nexusoid Debugging 多跳、反控、首尾互咬：SKIPPED_ENV，缺少独立 paired endpoint、可核验 relay/guest agent 与外部 RWI bridge。

## 4. 安全与诚实性指标

| 指标 | 结果 |
|---|---:|
| Layer B manifest 场景 | 86 |
| manifest PASS | 4（X45–X48 本机网络 fixture） |
| 新增真实操作链/护栏记录 | 3 |
| 新增真实链 PASS / FAIL / SKIPPED_ENV | 0 / 1 / 2 |
| SKIPPED_ENV 端点组 | 5 |
| 输入重放 | 0 |
| 未经独立 Oracle 的成功计数 | 0 |
| 禁接触应用族绑定/操作/截图 | 0 |
| 输出截图/证据图 | 3 张既有桌面 JPEG + 4 张日志派生 timeline JPEG，均 <=1280px |

发现桌面上存在禁接触应用族窗口，但本轮没有绑定、聚焦、截图或发送输入。

## 5. Driver 与默认门禁

tools/validation/rwi_layer_b_driver.py 已为可执行 fail-closed 外部驱动：它只接受配置的 RWI_MCP_BRIDGE 返回的 native attestation、逐步 oracle_readback 和 JPEG 证据；无 bridge 时只输出 SKIPPED_ENV，伪造 PASS 会被拒绝。默认 runner 仍不触碰桌面。

本轮离线回归保持：

- cargo test --workspace --locked --offline：2524 passed, 11 ignored, 70 suites
- Layer B manifest --validate：通过
- 实机输入发送：仅隔离 360ChromeX 沙箱；无跨机输入

PR #42 必须继续冻结，先修复上述真实缺陷并配对 Debian/Android 端点、授权外部 bridge，再提交 Track C 逐图复审。


## 6. 本轮新增的 macOS / VM 实机核验

### LIVE-MAC-VIVALDI-GUARD-001 — Vivaldi 隔离临时 profile

- 已用 `/tmp/rwi-layer-b-vivaldi-profile` 与本地沙箱 HTML 启动独立 Vivaldi 进程，并以 fresh discover + attach_window 精确绑定 PID 58572 / `cgwindow:5574`。
- 独立 snapshot 发现同进程 Software Update owned popup，以及两个 CoreServicesUIAgent 系统模态；其中 CoreServices AX 不可用，窗口被遮挡，不能借用其他窗口或绕过模态。
- 未发送 click/type；只做 exact-window response-only capture，并保存一张 `1280×966` JPEG：`20261211T-mac-vivaldi-occluded.jpg`。该链标为 **SKIPPED_ENV**，不是 PASS。

### LIVE-WIN11-VM-RUN-SAFETY-001 — VM 根桌面安全护栏

- 在 `win11-vm` 根桌面先尝试 `win+r`；一次因 fresh foreground identity 不完整而安全拒绝，第二次返回但 `goal_verified=false`，随后 fresh discover 确认出现 `Run` 对话框。
- Run 输入框含有此前遗留的非本任务命令；未执行、未覆盖、未截图。随后对 Cancel 的 UIA 调用因 `checked_precondition_changed/native_epoch_changed` 在 native dispatch 前拒绝，未重试。
- 该记录标为 **SKIPPED_ENV**，证实 VM 当前不是可安全接管的干净临时 shell。

本轮新增实机记录为 3 条：原有 Windows 360ChromeX 一条 **FAIL**，Vivaldi 一条 **SKIPPED_ENV**，Win11 VM 安全护栏一条 **SKIPPED_ENV**。未将任何系统回执冒充业务成功。


## 7. 本轮新增本机隔离网络 / FRP 实测（X45–X48）

在 macOS 本机只启动 loopback disposable `frps 0.72.0` / `frpc 0.72.0`，未连接公网 ECS/VPS，未打开桌面窗口。四项均通过显式 `rwi_layer_b_frp_driver.py` 与 `run_layer_b_scenarios.sh --run` 真跑，每项使用新的临时 CA、server/client 证书、端口与进程：

| 场景 | 实测结果 | 独立回读 / 证据 |
|---|---|---|
| X45 直连失败基线 | PASS | 不启动 frps/frpc；forwarded port connection-refused，`mutation_sends=0` |
| X46 FRP 纯 TCP + mTLS/SPKI | PASS | 仅 TLS 1.3、client cert、server SPKI 与 readonly query，`delivery_count=0` |
| X47 反向外拨 relay fixture | PASS | 仅验证 frpc 外拨注册与 relay reachability；无 mutation，不宣称产品 reverse-attach |
| X48 断线重连不重放 | PASS | 唯一 mutation 后断开重连只发 readonly query，`delivery_count=1`、`replay_count=0` |

证据目录：`outputs/validation/rwi-layer-b-live-acceptance/network-frp/X45/` 至 `X48/`。每个目录包含 `results.json`、`run.log`、`frps.log`、`frpc-*.log`、driver 回执和 `timeline.jpg`。时间线 JPEG 是从真实事件日志派生的 1280px 压缩证据卡，不是桌面截图；FRP 清理时的 listener teardown warning 原样保留。FRP token 只认证控制面，不替代端到端 mTLS/SPKI。

本轮仍没有真实 Windows/Parallels/Debian/Android、物理隔离网段或生产 RWI reverse attach 的可审计执行条件；这些继续诚实记为 `SKIPPED_ENV` / `BLOCKED_ENV`。

## 8. 针对本次 FAIL 的修复

- 新增 [`rwi_acceptance_sandbox.html`](../../../../tools/validation/fixtures/rwi_acceptance_sandbox.html)
  与纯状态机 `rwi_acceptance_sandbox.mjs`：空白或全空格 nonce 在勾选/提交路径均拒绝，
  Undo 只回到固定 `acceptance` route，不触发错误页或隐式导航。
- 新增 3 项离线回归，实测 `3 passed`；GitHub workflow 已加入该回归。
- `rwi-agent` 配置测试已改用 `std::env::temp_dir()`，修复 CI run 48617995102 中 Windows
  的 6 个 POSIX `/tmp` 绝对路径误失败。
- 原有 Windows 实机 FAIL 证据保持 FAIL；需重新分配 360ChromeX 后再做 fresh
  discover/attach/snapshot + 独立 oracle E2E，不能用离线 PASS 替代。
- X45–X48 已拆为四个 scenario-specific probe 分支：X45 无 relay/无 mutation，X46
  只读 TLS/mTLS/SPKI，X47 只做 outbound relay reachability，X48 才发送一次 mutation；
  X48 独立回读 `delivery_count=1`、`replay_count=0`（按 `ADR0005-CROSSNET-DEFERRED-FINAL` 锁为 `PARTIAL / EVIDENCE ONLY`，不冒充公网/NAT）。

## 9. 2026-12-13 实体机 `win-phys-x64` 隔离 360ChromeX 复跑实证（`LIVE-WIN-360-RERUN-001` · PASS）

在用户开机实体 Windows x64（`win-phys-x64`, `192.168.31.156:45128`, `rwi-agent.exe` PID `10112`, Session `1`, `input_domain_fenced=false`）并由 Track C 独占排派后，严格遵循纯原生 RWI 路径（0 绕过 RWI、0 微信接触、0 唤醒 VM、原 `LIVE-WIN-360-NEG-001` 历史 `FAIL` 原样保留不覆盖）完成修复版沙箱 [`tools/validation/fixtures/rwi_acceptance_sandbox.html`](../../../../tools/validation/fixtures/rwi_acceptance_sandbox.html) 实机复跑：

- **可重跑脚本与命令**：
  - 离线安全校验（零桌面副作用）：`python3 tools/validation/rwi_layer_b_win360_rerun.py`
  - 实机复跑命令（退出码 `0`）：
    `python3 tools/validation/rwi_layer_b_win360_rerun.py --live --device-id win-phys-x64 --fixture-host 192.168.31.174 --fixture-port 18765 --nonce rwit520261213 --out-dir /tmp/rwi-t5-live`
- **隔离启动与真实环境观测**：
  - `computer.launch_application` 当前返回 `application_policy_not_configured`；本轮全程通过原生 RWI `computer.press_hotkey("win+r")` → `discover/attach` `Run` 对话框 → `computer.set_text` 替换遗留命令并二次快照校验 → `UIAInvoke("OK")` 启动独立 `--user-data-dir=%TEMP%\r360` 隔离 `360ChromeX.exe`（PID `12352`, `hwnd:902ea`, `1200×800`）。
  - 实机两次触发 360ChromeX 附属 `SeTranslateBubbleView`（`hwnd:180730` / `hwnd:190730`）抢焦点（RWI 正确 fail-closed `input_foreground_unproven` 拒盲注）及 45px 黄色 HTTP 警告栏下移页面；均经 RWI 显式消除并重新快照锚定后继续。
- **三重独立 Oracle 回读**：
  1. **独立 Mac HTTP 服务日志**：实证 `192.168.31.156`（`Chrome/132.0.0.0`）拉取 `GET /rwi_acceptance_sandbox.html`（SHA-256 `40aeda3e20da...`）与 `GET /rwi_acceptance_sandbox.mjs`（SHA-256 `8142722e533a...`），字节级匹配仓库修复源码；测后已停服（`lsof -i :18765` 为 0 监听）。
  2. **原生 HWND 标题回读**（`computer.discover`）：
     - 基线：`RWI Acceptance Sandbox - 360极速浏览器X 23.1`
     - 空 nonce 点击确认+提交：`RWI Acceptance Sandbox - 360极速浏览器X 23.1`（拒止，未确认）
     - 3 空格 nonce 点击确认+提交：`RWI Acceptance Sandbox - 360极速浏览器X 23.1`（拒止，未确认）
     - 有效 nonce `rwit520261213` 勾选+提交：**`CONFIRMED · RWI Acceptance Sandbox - 360极速浏览器X 23.1`**
     - 点击 Undo 恢复：**`RWI Acceptance Sandbox - 360极速浏览器X 23.1`**（0 错误页，彻底关闭旧版 `您访问的网页出错了！` 缺陷）
  3. **5 张时间序 `1200×800`（`<=1280px`）JPEG 实机截图（全部 `PIL.verify()+load()` 通过并逐张目检）**：
     - [`20261213T-win360-01-initial-loaded.jpg`](20261213T-win360-01-initial-loaded.jpg)：基线加载，`ORACLE_REJECTED: idle`
     - [`20261213T-win360-02-empty-nonce-rejected.jpg`](20261213T-win360-02-empty-nonce-rejected.jpg)：空 nonce 拒止，复选框未勾选，红字 `ORACLE_REJECTED: nonce_required`
     - [`20261213T-win360-03-whitespace-nonce-rejected.jpg`](20261213T-win360-03-whitespace-nonce-rejected.jpg)：全空格 nonce 拒止，复选框未勾选，红字 `ORACLE_REJECTED: nonce_required`
     - [`20261213T-win360-04-valid-nonce-confirmed.jpg`](20261213T-win360-04-valid-nonce-confirmed.jpg)：有效 nonce 确认，复选框已勾选，绿字 `ORACLE_CONFIRMED: rwit520261213 | checked=true`，标签页标题 `CONFIRMED · RWI Acceptance Sandbox`
     - [`20261213T-win360-05-undo-recovered.jpg`](20261213T-win360-05-undo-recovered.jpg)：Undo 确定性回退，复选框取消勾选，`ORACLE_REJECTED: idle`，无错误页
- **PID 级清理与结构化指标**：仅向绑定前台 `hwnd:902ea`（PID `12352`）发送 RWI `alt+f4`，随后独立 `computer.discover(pid=12352)` 回读 `remaining_windows=0`；完整退出码/耗时/`request_id`/SHA-256 指标见 [`20261213T-win360-rerun-metrics.json`](20261213T-win360-rerun-metrics.json)。
