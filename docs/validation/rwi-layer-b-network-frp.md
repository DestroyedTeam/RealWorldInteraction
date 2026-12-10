# Layer B 本地隔离网络 / FRP 实测记录

本记录只覆盖本机 loopback disposable fixture，不代表公网或跨真实主机通过，也不把
外部 `frpc` relay fixture 冒充成产品已实现的 RWI Agent reverse attach。没有操作 ECS/VPS，
没有打开桌面窗口，没有绑定或接触 WeChat/Weixin/WXWork/WeCom。

## 真实执行结果

| 场景 | 结果 | 实测断言 |
|---|---|---|
| X45 | PASS | frps forwarded port 在 frpc 启动前 connection-refused；agent 只在 loopback 监听 |
| X46 | PASS | FRP 纯 TCP 后仍为 TLS 1.3、双向证书认证，服务端 SPKI digest 与期望值一致 |
| X47 | PASS | frpc 作为 outbound-only relay leg 向本机 frps 注册；没有公共 agent listener |
| X48 | PASS | mutation 处理后主动终止 frpc；重启后只发 readonly query，`delivery_count=1` |

四项由显式 `rwi_layer_b_frp_driver.py` 各自启动一次全新临时 fixture，均经过
`run_layer_b_scenarios.sh --run` 的双重显式门禁。`frps`/`frpc` 只绑定 loopback，token
只用于 FRP 控制面认证；它不替代 RWI 端到端 mTLS 或 SPKI pin。

## 证据

执行输出位于 `outputs/validation/rwi-layer-b-live-acceptance/network-frp/`：每个 X45–X48
目录包含 `results.json`、`run.log`、`frps.log`、两个 `frpc-*.log`、driver 回执和
`timeline.jpg`。JPEG 时间线是从真实事件日志派生的压缩证据卡，不是桌面截图；每张宽
1280px、远低于 2MB。原始 FRP 日志中的正常 listener teardown warning 是显式进程清理
产生的，不被隐藏。

## 边界与未完成项

- X47 证明的是本地 FRP outbound relay leg；当前仓库产品 transport 仍没有“RWI Agent
  仅外拨、controller 无入站监听”的生产 reverse-attach 实现，不能据此宣称该产品语义已完成。
- 本轮没有公网/隔离物理网段、Windows 实体机、Parallels、Debian 或 Android emulator
  的跨机实测；这些仍按真实端点分配与驱动可用性单独记为 `SKIPPED_ENV`，不冒充 PASS。
- 下一步若要覆盖真实跨网，应先分配用户指定的本地隔离网段/中继节点，并保持同一
  mTLS/SPKI、nonce/role、lease、断线不重放 oracle；未经明确节点授权不连接公网 VPS。
