# RWI 500+ 双层测试矩阵

## 验收结果

- Layer A 新增独立可执行测试：**680**（T5 原始交付 678 = 21 个集成测试文件 579 + 6 个 macOS 私有策略文件 99；后续修复 PR 在这 6 个 macOS 私有策略文件中追加 2 项回归后该文件组为 101，现合计 680；最低门槛 500，不设上限）。
- Layer B 新增显式触发真实应用/跨机场景规格：**86**（按实际场景增长，不设上限）。
- 矩阵总量：**766** 个独立验证项（680 + 86）；Layer B 不计入默认 `cargo test`，因此不改变离线门禁。
- 全 workspace 通过（2026-12-15 于 `origin/main @ dadad55` 重新冻结）：**2703 passed, 11 ignored**（70 suites）。PR #42 合入时为 2524 passed、11 ignored；基线运行结果为 1846 passed、11 ignored（原始新增 678；后续 179 个来自修复/演进 PR）。
- **2026-12-15 台账刷新观察**：`cargo fmt --all -- --check` PASS；`check_architecture.py` `passed: true` / 0 违规；`live_ui.test.mjs` **69/69 PASS**；`python3 -m unittest discover -s tools -p "test_*.py"` **34/34 OK**；`cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` 0 告警。
- **Layer B 实机进展（非全量完工）**：按独立 QA 会话维护的治理台账 `layer-b-86-coverage-tracker.json`（治理区 `work/governance/hub/`，不入 Git；2026-12-14 Wave A–D 收口）为 **45/86 `VERIFIED_FULL`**（macOS 15/20、Windows 16/18、CrossPlatform 14/48），另有 7 项 `FAIL_PRODUCT_BUG`、6 项 `BLOCKED_ENV`、28 项 `NOT_RUN`（多跳 Nexusoid 图）；专职 Layer B 实机 QA 会话继续推进后续波次。`X45–X48` 仅为本机回环 FRP 夹具，按 `ADR0005-CROSSNET-DEFERRED-FINAL` 锁为 `PARTIAL / EVIDENCE ONLY`，不等同公网/NAT 或生产 reverse-attach。
- 运行环境：`T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off`。
- Layer A 为全离线 Rust 单元/集成测试；默认不激活窗口、不截屏、不注入真实输入、不唤醒 VM。
- Layer B 只通过 [`tools/validation/rwi_layer_b_scenarios.json`](../../tools/validation/rwi_layer_b_scenarios.json) 显式选择，并要求已分配目标与授权 driver；严禁 WeChat/Weixin/WXWork/WeCom/企业微信及其包标识。

### 本轮专项回归组成

新增测试按零冲突策略分布在 21 个 `comprehensive_*.rs` 集成文件和 6 个 macOS 私有
策略文件，共 680 个 `#[test]` / `#[tokio::test]`（T5 原始交付 678；后续修复 PR 在 macOS 私有策略文件追加 2 项回归）。MCP 覆盖工具目录、16 KiB/分页/错误保真、无设备路由；
macOS 覆盖几何、捕获、AX/WebKit、遮挡、recovery 与停止排空。每次门禁都以当前冻结树
重新计数，不沿用历史 `cargo test` 数字。

## 分类台账

| 模块 | 测试文件 | 独立用例数 | 覆盖重点 |
|---|---|---:|---|
| rwi-core | `crates/rwi-core/tests/comprehensive_core_a.rs` | 38 | 摘要/ID/键名边界、scroll、输入值 |
| rwi-core | `crates/rwi-core/tests/comprehensive_core_b.rs` | 43 | scroll 解析、窗口尺寸/状态、drag path |
| rwi-core | `crates/rwi-core/tests/comprehensive_core_c.rs` | 9 | lease 获取/释放、防错、目录策略 |
| rwi-core | `crates/rwi-core/tests/comprehensive_core_d.rs` | 1 | catalog 缓存/可执行策略 |
| rwi-core | `crates/rwi-core/tests/comprehensive_virtual_targets.rs` | 51 | VM/模拟器/嵌套 host-guest identity、窗口呈现、Windows 路径、LifecycleGrant |
| rwi-core | `crates/rwi-core/tests/comprehensive_route_chain.rs` | 23 | 多跳/cycle identity、route/grant、过期/重复授权/参数预算 |
| rwi-core catalog | `crates/rwi-core/tests/comprehensive_catalog.rs` | 11 | 工具目录唯一性、schema、按类别缺参反例、读写标记 |
| rwi-link-trust | `crates/rwi-link-trust/tests/comprehensive_pinning_a.rs` | 59 | pin 正反匹配、固定 server name、peer digest |
| rwi-link-trust | `crates/rwi-link-trust/tests/comprehensive_pinning_b.rs` | 13 | 私有身份布局、authenticated peer |
| rwi-native-link | `crates/rwi-native-link/tests/comprehensive_transport_a.rs` | 35 | SHA/配置/endpoint/重复设备 |
| rwi-native-link | `crates/rwi-native-link/tests/comprehensive_transport_b.rs` | 16（`#[tokio::test]`） | framed JSON 正反例、截断/无换行 |
| rwi-agent | `crates/rwi-agent/tests/comprehensive_config_a.rs` | 13 | principal、平台身份、配置字段 |
| rwi-agent | `crates/rwi-agent/tests/comprehensive_config_b.rs` | 21 | observe/input 权限、容量、Windows/macOS 边界 |
| rwi-imaging | `crates/rwi-imaging/tests/comprehensive_bounds_a.rs` | 45 | Rect、PNG encode/decode、损坏输入 |
| rwi-imaging | `crates/rwi-imaging/tests/comprehensive_bounds_b.rs` | 22 | max_edge、视图点映射、crop、BGRA |
| rwi-pointer | `crates/rwi-pointer/tests/comprehensive_motion.rs` | 56 | DPI、HUD 边缘、NaN/Inf、motion envelope |
| rwi-windows | `crates/rwi-windows/tests/comprehensive_policy_a.rs` | 32 | ROI、catalog page、grant 正例 |
| rwi-windows | `crates/rwi-windows/tests/comprehensive_policy_b.rs` | 5 | grant 负例、relation 边界 |
| rwi-mcp | `crates/rwi-mcp/tests/comprehensive_mcp_a.rs` | 20 | stdio JSON-RPC、targets/result 错误保真 |
| rwi-mcp | `crates/rwi-mcp/tests/comprehensive_mcp_b.rs` | 45 | 参数拒绝、资源、compact surface、JS 不重放 |
| rwi-mcp | `crates/rwi-mcp/tests/comprehensive_mcp_c.rs` | 21 | 工具目录 schema/title、对象输入边界 |
| rwi-macos | `crates/rwi-macos/src/geometry_comprehensive_tests.rs` | 20 | 几何与 DPI/窗口边界 |
| rwi-macos | `crates/rwi-macos/src/recovery_comprehensive_tests.rs` | 21 | recovery、held resource、停止排空 |
| rwi-macos | `crates/rwi-macos/src/capture/sheet_filter_comprehensive_tests.rs` | 6 | sheet/filter 角色边界 |
| rwi-macos | `crates/rwi-macos/src/native/ax_walk_comprehensive_tests.rs` | 13 | AX walk 缺失/截断/角色边界 |
| rwi-macos | `crates/rwi-macos/src/native/occlusion_comprehensive_tests.rs` | 19 | 遮挡、minimized/cloaked、可见性策略 |
| rwi-macos | `crates/rwi-macos/src/native/semantic_focus/set_text/webkit_guard_comprehensive_tests.rs` | 22 | WebKit/semantic focus/set_text guard |
| **合计** | 21 个新增集成测试文件 + 6 个 macOS 私有策略文件 | **680** | 正例、负例、边界、故障输入、嵌套身份 |

## Layer B：真实应用与具体功能验收（86 项）

Layer B 是 ADR 0002 所述的测试/调用层业务场景与独立预言机集合，不会被默认 `cargo test` 自动触发。每一项都有具体应用、UI 技术栈、前置条件、动作、独立回读预言机、临时沙箱和清理要求；主体覆盖异构第三方 UI，而不是只覆盖系统自带应用。 场景数量只设最低门槛，不设上限；新增循环操控、反向操控、重复入环、扇出/汇聚、角色反转与多跳故障注入，均要求每一跳独立身份和独立 Oracle。

本轮重心核对：原有 48 项中 **38 项（79.2%）** 面向复杂第三方应用；新增 34 项全部面向 Nexusoid Debugging、跨主机桥接、Parallels/模拟器/Debian 13、多跳断线、循环操控、图状拓扑、反向 relay、调试状态与并发窗口；另新增 X45–X48 四项本机隔离网段/FRP 传输验收。系统自带应用与简单 OS 对话框仍仅作最小基线。所有 86 项都使用同一隔离契约：新建临时文档/项目/profile、可回滚 VM snapshot 或 disposable network fixture，禁止用户数据与凭据，完成后关闭并清理。

| 分组 | 场景数 | 覆盖应用/边界 |
|---|---:|---|
| macOS | 20 | Vivaldi、VS Code、Obsidian、Notion、Postman、Wireshark、OBS、Blender、GIMP、Figma、LibreOffice、Firefox、Chrome、Safari，以及少量 TextEdit/Calculator/Finder 基线 |
| Windows | 18 | Vivaldi、VS Code、Obsidian、Edge、Firefox、Wireshark、OBS、Blender、LibreOffice、Qt Creator、IntelliJ、Flutter、WinUI/WebView2，以及 Notepad/Calculator/Paint/Explorer/Print 基线 |
| 跨机/虚拟化/隔离网络 | 48 | LAN 双向、双设备并发、后台多窗、断线重连、Parallels、Debian 13、模拟器、Nexusoid 多跳、循环/图状操控、FRP 与 no-replay |
| **Layer B 合计** | **86** | 真实应用具体功能、独立回读、失败/断线/多窗口/虚拟化/隔离网络边界 |

### 复杂应用陷阱与 Layer A 对抗回归映射

| 典型陷阱 | Layer B 验收场景 | Layer A 离线回归承载 | 必须保持的不变量 |
|---|---|---|---|
| 自定义标题栏/Chrome 偏移与 DPI 坐标漂移 | M01、M02、W01、X01 | `rwi-core/comprehensive_core_b,c`、`rwi-pointer/comprehensive_motion`、`rwi-windows/comprehensive_policy_a` | 目标窗口/frame/ROI 不漂移；越界、NaN/Inf、错误 DPI 均拒止 |
| 虚拟滚动、虚拟表格与长列表分页 | M02、M06、M07、W03、W05、W14 | `rwi-core/comprehensive_core_a,b,c`、既有 `rwi-mcp` 分页/预算回归 | 游标单调、页界限明确；滚动不改变绑定目标或窗口 epoch |
| 残缺/怪异 AX、UIA、Shadow DOM 或 iframe 树 | M09、M12、M15、M16、M17、W04、W10、W16、W17 | `rwi-agent/comprehensive_config_b`、`rwi-windows/comprehensive_policy_a,b`、既有 `rwi-macos`/`rwi-mcp` 专项 | 缺失能力 fail-closed；不猜测控件、不把树节点当授权 |
| 非标准模态、权限、打印与 Open/Save 弹窗 | M16、M20、W09、W13、W17、W18、X08、X09、X10 | `rwi-core/comprehensive_core_b,c,d`、`rwi-native-link/comprehensive_transport_b`、既有 `rwi-macos` 停止/排空回归 | modal/foreground/epoch 变化使动作失效；失败码与不确定性保真 |
| Canvas + 控件/侧栏混排与自定义渲染 | M11、M12、M13、W08、W12、X06、X07 | `rwi-imaging/comprehensive_bounds_a,b`、`rwi-pointer/comprehensive_motion`、`rwi-core/comprehensive_core_b` | 裁剪、分辨率、轨迹和坐标映射有界；损坏图与超限输入不落到 native |
| 多窗焦点竞争、后台窗口与停靠面板 | M05、M06、M10、W03、W11、W14、X03、X04 | `rwi-core/comprehensive_core_c,d`、`rwi-agent/comprehensive_config_a,b`、`rwi-windows/comprehensive_policy_a` | lease/owner/desktop/session 绑定不串线；后台切换不偷焦点、不重放 |
| 断线重连、跨机路由与一次性输入 | X01、X02、X03、X04、X05、X08 | `rwi-link-trust/comprehensive_pinning_a,b`、`rwi-native-link/comprehensive_transport_a,b`、`rwi-core/comprehensive_catalog` | 断线后不重放 mutation；设备错误隔离；证书/帧/身份失败可诊断；反向 relay 只在明确 nonce/pin/role 下建立 |
| Nexusoid/VM/模拟器多跳、循环反控与图状拓扑 | X11–X44 | `rwi-core/tests/comprehensive_virtual_targets.rs`、`rwi-link-trust`、`rwi-native-link`、`rwi-agent` | 每一跳 host/guest/session/seat/desktop/epoch 独立绑定；内层动作不越界；断线不重放；安装/回滚只发生在 disposable snapshot |
| 隔离网段、FRP 纯 TCP、mTLS/SPKI、反向外拨与断线不重放 | X45–X48 | `tools/validation/rwi_layer_b_frp_probe.py`、`tools/validation/rwi_layer_b_frp_driver.py`、`rwi-native-link` no-replay 回归 | X45–X47 分别拒止直连、只读验证或 relay reachability 且不发 mutation；X48 单次 mutation 后只读重连，delivery_count=1/replay_count=0；本地 fixture 不等同于生产 RWI Agent reverse attach |

Layer B runner 只校验上述规格与显式 driver 合约；它不自行发现、激活、截图、注入输入、唤醒 VM 或重试。所有场景均拒绝包含 WeChat/Weixin/WXWork/WeCom/WeCom 包标识的清单内容；runner 还用固定常量、NFKC 与零宽字符剥离做离线否定回归。

### Layer B 精确执行方式

```bash
# 默认只验证清单，不触碰桌面：
bash tools/validation/run_layer_b_scenarios.sh --validate
bash tools/validation/run_layer_b_scenarios.sh --list macOS

# 真实验收必须由调用方显式分配目标和授权 driver；本仓库 runner 不自选窗口、不隐藏重试：
RWI_LAYER_B=1 RWI_TARGET_ALLOCATED=1 \\
  RWI_LAYER_B_DRIVER=/absolute/path/to/authorized-driver \\
  bash tools/validation/run_layer_b_scenarios.sh --run M01

# 本轮实测的本机隔离网络 fixture（不接触公网 ECS/VPS）：
RWI_LAYER_B=1 RWI_TARGET_ALLOCATED=1 \\
  RWI_LAYER_B_DRIVER="$PWD/tools/validation/rwi_layer_b_frp_driver.py" \\
  RWI_LAYER_B_EVIDENCE_DIR="$PWD/outputs/validation/rwi-layer-b-live-acceptance/network-frp" \\
  bash tools/validation/run_layer_b_scenarios.sh --run X48
```

`run_layer_b_scenarios.sh` 的默认路径只有清单校验/列举；没有 AppleScript、PowerShell、窗口激活、截屏、真实输入或 VM 唤醒桥接。driver 必须自行提供目标绑定、一次性动作、独立 oracle 回读和清理证据。

## 精确门禁命令

```bash
T3CODE_THREAD_ID="thread:delegated-task:test" RWI_COMPANION_LIVE=off \
  cargo test --workspace --locked --offline --no-fail-fast
cargo fmt --all -- --check
python3 tools/check_architecture.py --workspace "$PWD" --rules "$PWD/architecture/baseline.json"
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
node --test crates/rwi-mcp/tests/live_ui.test.mjs
```

2026-12-15 刷新实测：fmt PASS、workspace Clippy PASS（0 告警）、`live_ui.test.mjs` **69/69 PASS**、`tools` unittest **34/34 OK**、`check_architecture.py` `passed: true` 且 `violations: []`、`cargo test --workspace --locked --offline` **2703 passed, 11 ignored**（70 suites，`origin/main @ dadad55`）。审计指定的精确 Windows xwin Clippy 命令已分别对 `aarch64-pc-windows-msvc` 与 `x86_64-pc-windows-msvc` 实测 PASS（均 0 告警）。workspace 离线测试数字只在最后一次冻结树门禁完成后登记；其余报告的 `existing_debt` 均为既有生产源码热点，不是本次新增测试文件违规。

## 质量说明

每个用例均直接调用真实 crate API，至少断言一个成功契约、失败码/失败状态、边界值、序列化不变量、预算/分页约束或故障输入结果；没有以恒真断言或未执行目标 API 作为占位。新增测试文件均控制在 500 行以内，避免架构检查的单文件行数红线。
