# RWI Layer B 真机操作链验收报告

- 日期：2026-12-11
- 分支：test/offline-500-suite
- PR：[#42](https://github.com/DestroyedTeam/RealWorldInteraction/pull/42)（继续冻结，不合入）
- driver：tools/validation/rwi_layer_b_driver.py
- 结构化结果：results.json
- 结论：**真实 Layer B 清单 0/82 PASS；清单 82 项均为 SKIPPED_ENV；新增实机链 1 条，结果 FAIL。**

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
| Layer B manifest 场景 | 82 |
| manifest PASS | 0 |
| 新增真实操作链 | 1 |
| 新增真实链 PASS / FAIL | 0 / 1 |
| SKIPPED_ENV 端点组 | 5 |
| 输入重放 | 0 |
| 未经独立 Oracle 的成功计数 | 0 |
| 禁接触应用族绑定/操作/截图 | 0 |
| 输出截图 | 2 张 JPEG，<=1280px |

发现桌面上存在禁接触应用族窗口，但本轮没有绑定、聚焦、截图或发送输入。

## 5. Driver 与默认门禁

tools/validation/rwi_layer_b_driver.py 已为可执行 fail-closed 外部驱动：它只接受配置的 RWI_MCP_BRIDGE 返回的 native attestation、逐步 oracle_readback 和 JPEG 证据；无 bridge 时只输出 SKIPPED_ENV，伪造 PASS 会被拒绝。默认 runner 仍不触碰桌面。

本轮离线回归保持：

- cargo test --workspace --locked --offline：2524 passed, 11 ignored, 70 suites
- Layer B manifest --validate：通过
- 实机输入发送：仅隔离 360ChromeX 沙箱；无跨机输入

PR #42 必须继续冻结，先修复上述真实缺陷并配对 Debian/Android 端点、授权外部 bridge，再提交 Track C 逐图复审。
