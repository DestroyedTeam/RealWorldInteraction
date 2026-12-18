# RWI-TICKET-20261216-001 / Issue #75 离屏 NSAlert 捕获门禁证据

- 代码分支：`fix/rwi-ticket-20261216-001-offscreen-modal-capture`（基于 `origin/main @ 597e582`）
- 主机：macOS 27.3（`26C60`，arm64）
- 状态：离线 10/10 门禁通过 + 隔离 fixture 实机 Oracle 通过；Issue #75 仍 OPEN，待 Track C 独立复审后合流，不宣称已发布。

## 实现

- `onscreen_only()` 恒为 `true`，移除 `onScreenWindowsOnly:NO` 离屏枚举。
- 所有 `visual_capture`/`observe` 路径在 `Capturer` 与 `SCContentFilter` 创建前检查 `on_screen_inventory_match` 与目标 AX `AXRole/AXSubrole`；`capture.rs` 回调在选中精确 `SCWindow` 后立即检查 `SCWindow.isOnScreen`，再经 `with_safe_capture` 才进入 filter/capture 闭包。
- 拒绝离屏目标时返回 `visual_capture_offscreen_modal_unsafe`（普通离屏目标为 `visual_capture_offscreen_unsafe`），诊断含精确 `window`/`pid`、`capture_attempted:false`、`filter_created:false`、`input_authority:false`、`replay_allowed:false`；不抬窗、不改层序、不抢焦、不发送输入。
- `offscreen_policy.rs` 单测证明离屏 alert 的 filter/capture 计数均为 0，普通 on-screen 窗与 on-screen AXSheet 正例仍捕获，并做源码顺序断言。

## 隔离 NSAlert fixture 结果

- Fixture：自有 bundled AppKit 进程 `pid=52017`；base window `17893`、逻辑 alert panel `17894`（`_NSAlertPanel`）、on-screen `_NSGlassEffectWindow 17896`。
- SCK metadata（观察前后一致）：alert `isOnScreen=false`、base `isOnScreen=true`。
- 物理点击路由 Oracle：`NSWindow.windowNumber(at: button center [900,714], belowWindowWithWindowNumber: 0)` 观察前为 `17894/_NSAlertPanel`，观察后仍为 `17894/_NSAlertPanel`；alert 保持 key/visible。RWI 未发送输入，未发送合成点击。
- RWI `capture_visual` 原始返回：`code=visual_capture_offscreen_modal_unsafe`，`capture_attempted=false`，`filter_created=false`，`input_authority=false`，`on_screen_inventory_match=false`，`window=17894`，`pid=52017`；`observe` 同步 fail-closed 返回 `window_missing`。
- 时间序截图：`evidence/before_base.jpg` 与 `evidence/after_base.jpg`（仅捕获 on-screen base window；1264×928 RGB、61,200 B，PIL verify+load 通过；刻意不逐窗捕获离屏 alert panel）。
- 原始 stdout/stderr、退出码、机器 JSON、Oracle、清理与哈希：见本目录 `evidence/`、`fixture_summary.json`、`cleanup.json`、`artifact_hashes.json`。

## 离线门禁

`cargo fmt --all -- --check`；`tools/check_architecture.py`（0 违规）；Python 34/34；Node 69/69；macOS workspace clippy、`rwi-agent --no-default-features` clippy、Windows ARM64/x86_64 `xwin clippy` 均 0 告警；`cargo test --workspace --locked --offline` 2,705 passed / 0 failed / 11 ignored；`catalog_budget` 7/7。
