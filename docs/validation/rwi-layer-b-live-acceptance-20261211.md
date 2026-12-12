# Layer B 实机验收报告（冻结复核）

- 日期：2026-12-11
- 分支 / PR：test/offline-500-suite / PR #42（暂停合入）
- 验收结论：BLOCKED_ENV；真实 Layer B 完成数 **4/86**。X45–X48 为本机隔离 FRP fixture 实测 PASS；其余 82 项仍不得宣称通过
- driver：tools/validation/rwi_layer_b_driver.py
- 证据目录：work/layer-b-live-evidence/
- 截图约束：已保存 2 张关键步骤 JPEG，均 <=1280px、<2MB；没有把不可见窗口或静态清单算作动作成功。

## 1. 设备发现与安全结论

| 设备 | RWI 结果 | 实测事实 |
|---|---|---|
| macOS mac-host | available，Accessibility/ScreenCapture 可用 | 单显示器；当前桌面存在 UU远程、Parallels Desktop（Windows 11）、Clash Party、T3 Code 等窗口 |
| Windows win-phys-x64 | available，x86_64，session 2 | 317 个窗口枚举；未发现本轮要求的 Vivaldi/VS Code/Obsidian/Postman/Blender/Wireshark 等可绑定第三方目标窗口 |

macOS 发现结果里出现了一个被固定拒止的微信族窗口。本次没有绑定、聚焦、截图该窗口，也没有向其发送输入；driver 的 NFKC/零宽字符拒止与固定 token 检查仍保持开启。

## 2. 已执行的真实 MCP 观察链

这些是 RWI MCP 的真实读取/绑定/快照，不是离线 JSON 校验；由于下面的窗口均被 UU远程或其他窗口遮挡，未执行任何 mutation，故不计入 82 个场景的 PASS。

### O-01：macOS Clash Party 主窗（复杂第三方自定义 UI）

1. computer.discover(owner_contains=Clash Party)：观察到 PID 50646、cgwindow:1730、native_epoch 4a59…1068c。
2. computer.attach_window(relation=initial)：返回独立固定 target，input_authority_granted=false。
3. computer.snapshot(max_edge=1280)：真实 PNG 已转为 JPEG；AX 控件 3 个，native-attested；窗口被 UU远程整窗遮挡，window_occluded=true。
4. 独立 oracle：同一窗口 PID/native_epoch 仍与绑定记录一致；RWI 返回 input_sent=false。因遮挡，不执行点击/键盘，避免把遮挡窗口当作可操作目标。

证据截图：[20261211T-clash-pre.jpg](../../work/layer-b-live-evidence/20261211T-clash-pre.jpg)

### O-02：macOS Parallels Desktop / Windows 11 宿主窗（VM / 多层目标）

1. 新鲜 computer.discover(owner_contains=Parallels)：观察到 PID 45078、cgwindow:4817、标题 Windows 11。
2. computer.attach_window(relation=initial)：返回独立固定 target，input_authority_granted=false。
3. computer.snapshot(max_edge=1280)：真实截图显示 Windows 11 guest surface；宿主窗口被 UU远程整窗遮挡，且存在 Parallels 同 PID owned popup。
4. computer.wait_for(kind=unblocked, allow_ordinary_occlusion=false, timeout=1200ms)：真实超时；oracle 明确 window_occluded=true、top interrupter=UU远程、input_sent=false。不把宿主表面当作 guest semantics，不执行 VM 内应用动作。

证据截图：[20261211T-parallels-pre.jpg](../../work/layer-b-live-evidence/20261211T-parallels-pre.jpg)

## 3. 新增本机隔离网络 / FRP 实测（X45–X48）

本轮在 macOS 本机只启动 loopback disposable `frps 0.72.0` / `frpc 0.72.0`，没有连接公网
ECS/VPS，没有打开桌面窗口。四项均通过显式 `rwi_layer_b_frp_driver.py` 与
`run_layer_b_scenarios.sh --run` 真跑，每项使用新的临时 CA、server/client 证书、端口与进程：

| 场景 | 实测结果 | 独立回读 / 证据 |
|---|---|---|
| X45 直连失败基线 | PASS | 不启动 frps/frpc；forwarded port connection-refused，`mutation_sends=0` |
| X46 FRP 纯 TCP + mTLS/SPKI | PASS | 仅 TLS 1.3、client cert、server SPKI digest 与 readonly query，`delivery_count=0` |
| X47 反向外拨 relay fixture | PASS | 仅验证 frpc 外拨注册与 relay reachability；无 application mutation，不是产品 reverse-attach |
| X48 断线重连不重放 | PASS | 唯一 mutation 后断开重连只发 readonly query，`delivery_count=1`、`replay_count=0` |

每项目录均有 `results.json`、`run.log`、`frps.log`、`frpc-1.log`、`frpc-2.log` 与
`timeline.jpg`。时间线 JPEG 是从真实事件日志派生的压缩证据卡（1280px，非桌面截图）；
FRP 清理时产生的 listener teardown warning 原样保留。token 只认证 FRP 控制面，不替代
端到端 mTLS/SPKI。完整边界说明见 [`rwi-layer-b-network-frp.md`](rwi-layer-b-network-frp.md)。

## 4. 指标

| 指标 | 数值 |
|---|---:|
| Layer B 清单场景 | 86 |
| 真实 PASS | 4（X45–X48，本机网络 fixture） |
| 已完成的真实跨机/多跳 mutation | 0 |
| 真实 RWI MCP 观察/绑定链 | 2 |
| SKIPPED_ENV | 82（未满足第三方应用/guest-agent/授权 relay/真实跨机网络前置条件） |
| 微信族接触 | 0（发现但未绑定/未操作/未截图） |
| 输入注入 mutation | 0 |
| 失败后重放 | 0 |
| 截图/证据图 | 2 张桌面观察 JPEG + 4 张日志派生 timeline JPEG，均 <=1280px |

## 5. 未完成与原因（如实记录）

- Windows 实体机缺少当前可绑定的目标第三方复杂应用窗口；仅有系统/隐藏窗口，不满足主体覆盖前置条件。
- macOS Parallels guest surface 当前被 UU远程遮挡；没有 guest-agent / simulator / Debian 13 可证明的独立绑定，不执行猜测性键鼠。
- 当前 Host 没有可执行的 RWI_MCP_BRIDGE 外部 stdio 客户端，因此 driver 已实现为 fail-closed bridge contract；无 bridge 时输出 SKIPPED_ENV，绝不将静态清单/聊天回执升级为实机 PASS。
- 因此 PR #42 仍应保持冻结，等待 Track C 分配不遮挡的 macOS/Parallels/guest 或 Windows 第三方应用与可审计 RWI bridge 后再复验。

## 6. 复验命令

~~~bash
# 默认零桌面副作用
bash tools/validation/run_layer_b_scenarios.sh --validate

# 显式 driver 合约；无 bridge 时诚实产生 SKIPPED_ENV
RWI_LAYER_B=1 RWI_TARGET_ALLOCATED=1 \
  RWI_LAYER_B_DRIVER="$PWD/tools/validation/rwi_layer_b_driver.py" \
  RWI_LAYER_B_EVIDENCE_DIR="$PWD/work/layer-b-live-evidence" \
  bash tools/validation/run_layer_b_scenarios.sh --run X39
~~~

本报告只把真实 MCP 的发现、固定绑定、快照、独立遮挡 oracle 计为观察证据；它没有把其余 82 项说成通过，也没有触碰微信族应用。

## 7. 针对本次 FAIL 的修复

- 新增 [`rwi_acceptance_sandbox.html`](../../tools/validation/fixtures/rwi_acceptance_sandbox.html)
  与纯状态机 [`rwi_acceptance_sandbox.mjs`](../../tools/validation/fixtures/rwi_acceptance_sandbox.mjs)：
  空白或全空格 nonce 在勾选/提交路径均拒绝，不再生成 `ORACLE_CONFIRMED: | checked=true`；
  Undo 只回到固定 `acceptance` route，不触发错误页或隐式导航。
- 新增 3 项离线回归，已观察 `3 passed`；GitHub workflow 现在在两端默认测试中显式执行该回归。
- 修正 `rwi-agent` 配置集成测试把 POSIX `/tmp` 硬编码为绝对路径的问题，改用
  `std::env::temp_dir()`；这对应 CI run 48617995102 中 Windows 的 6 个误失败用例。
- 原有 Windows 实机 FAIL 证据仍保持 FAIL，未被离线 fixture PASS 替代；必须重新分配
  360ChromeX 目标后，以 fresh discover/attach/snapshot 和独立 oracle 重跑 E2E 才能关闭该项。
- X45–X48 已拆为四个 scenario-specific probe 分支：X45 无 relay/无 mutation，X46
  只读 TLS/mTLS/SPKI，X47 只做 outbound relay reachability，X48 才发送一次 mutation；
  X48 独立回读 `delivery_count=1` 且 `replay_count=0`（按 `ADR0005-CROSSNET-DEFERRED-FINAL` 锁为 `PARTIAL / EVIDENCE ONLY`）。

## 8. 2026-12-13 实体机 `win-phys-x64` 隔离 360ChromeX 复跑闭环（`LIVE-WIN-360-RERUN-001` · PASS）

2026-12-13 在 `win-phys-x64`（`192.168.31.156:45128`）上独占执行隔离 `360ChromeX.exe`（PID `12352` / `hwnd:902ea`）实机复跑修复版沙箱 `tools/validation/fixtures/rwi_acceptance_sandbox.html`，退出码 `0`：
- 空白与全空格 nonce 均在勾选/提交路径被拒止（`ORACLE_REJECTED: nonce_required`，复选框不勾选，HWND 标题未变）；
- 有效 nonce `rwit520261213` 经 RWI 原生键入+勾选+提交后，独立 HWND 标题变为 `CONFIRMED · RWI Acceptance Sandbox - 360极速浏览器X 23.1`，画面显示 `ORACLE_CONFIRMED: rwit520261213 | checked=true`；
- 点击 Undo 后确定性回退至 `ORACLE_REJECTED: idle` 与原标题，无任何错误页；
- PID `12352` 已通过 RWI `alt+f4` 精确关闭（`computer.discover(pid=12352)` 残留窗口 `0`），临时 Mac HTTP 服务已停止（0 监听）；0 微信接触、0 唤醒 VM，原有 `LIVE-WIN-360-NEG-001` 历史 `FAIL` 原样保留。
- 详细报告、可重跑脚本、JSON 指标与 5 张 `1200×800` 时间序 JPEG 见 `tools/validation/rwi_layer_b_win360_rerun.py` 与 `outputs/validation/rwi-layer-b-live-acceptance/`（`REPORT.zh-CN.md`、`results.json`、`20261213T-win360-rerun-metrics.json`、`20261213T-win360-01..05-*.jpg`）。
