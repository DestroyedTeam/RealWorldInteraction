# Layer B 实机验收报告（冻结复核）

- 日期：2026-12-11
- 分支 / PR：test/offline-500-suite / PR #42（暂停合入）
- 验收结论：BLOCKED_ENV；真实 Layer B 完成数 0/82，不得宣称通过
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

## 3. 指标

| 指标 | 数值 |
|---|---:|
| Layer B 清单场景 | 82 |
| 真实 PASS | 0 |
| 已完成的真实跨机/多跳 mutation | 0 |
| 真实 RWI MCP 观察/绑定链 | 2 |
| SKIPPED_ENV | 82（未满足第三方应用/guest-agent/授权 relay 前置条件） |
| 微信族接触 | 0（发现但未绑定/未操作/未截图） |
| 输入注入 mutation | 0 |
| 失败后重放 | 0 |
| 截图 | 2 张 JPEG，均 <=1280px |

## 4. 未完成与原因（如实记录）

- Windows 实体机缺少当前可绑定的目标第三方复杂应用窗口；仅有系统/隐藏窗口，不满足主体覆盖前置条件。
- macOS Parallels guest surface 当前被 UU远程遮挡；没有 guest-agent / simulator / Debian 13 可证明的独立绑定，不执行猜测性键鼠。
- 当前 Host 没有可执行的 RWI_MCP_BRIDGE 外部 stdio 客户端，因此 driver 已实现为 fail-closed bridge contract；无 bridge 时输出 SKIPPED_ENV，绝不将静态清单/聊天回执升级为实机 PASS。
- 因此 PR #42 仍应保持冻结，等待 Track C 分配不遮挡的 macOS/Parallels/guest 或 Windows 第三方应用与可审计 RWI bridge 后再复验。

## 5. 复验命令

~~~bash
# 默认零桌面副作用
bash tools/validation/run_layer_b_scenarios.sh --validate

# 显式 driver 合约；无 bridge 时诚实产生 SKIPPED_ENV
RWI_LAYER_B=1 RWI_TARGET_ALLOCATED=1 \
  RWI_LAYER_B_DRIVER="$PWD/tools/validation/rwi_layer_b_driver.py" \
  RWI_LAYER_B_EVIDENCE_DIR="$PWD/work/layer-b-live-evidence" \
  bash tools/validation/run_layer_b_scenarios.sh --run X39
~~~

本报告只把真实 MCP 的发现、固定绑定、快照、独立遮挡 oracle 计为观察证据；它没有把 0/82 说成通过，也没有触碰微信族应用。
