# RWI 架构决策记录（ADR）索引

本目录维护 Real World Interaction（RWI）的正式架构决策记录。每篇 ADR 均明确区分**已批准架构基线**、**提议草案（Proposed）**与**历史评审输入**，均不代表对应能力已完成实现或真机验收。

## 决策列表

| 编号 | 标题 | 日期 | 状态 | 配套设计 / 说明 |
|---|---|---|---|---|
| [ADR 0001](0001-rust-workspace-boundaries.md) | 单 workspace、明确边界、薄进程入口 | 2026-09-11 | Adopted（渐进实施） | 根 workspace crate 分层与边界 |
| [ADR 0002](0002-headless-control-infrastructure-review.md) | 无自有 UI 的多端控制基础设施 | 2026-09-11 | Approved Baseline | 全产品架构总基线（含历史评审输入：[2026-09-11 架构纠偏与评审输入](2026-09-11-multi-endpoint-architecture-review-request.md)） |
| [ADR 0003](0003-execution-reference-and-durable-request-identity.md) | 执行引用与耐久请求身份分离 | 2026-09-12 | Confirmed Refinement | ADR 0002 契约细化 |
| [ADR 0004](0004-shared-pointer-presentation-boundary.md) | 共享指针呈现叶子包边界 | 2026-10-11 | Adopted Boundary Note | 纯呈现指针包依赖隔离 |
| [ADR 0005](0005-cross-network-transport-and-auxiliary-channels.md) | 跨网络传输、双向互联安全边界与受控辅助通道 | 2026-12-10 | Proposed（待终审） | [跨网传输与辅助通道设计](../design/2026-12-10-cross-network-transport-and-channels.md) |
| [ADR 0006](0006-rwi-helper-supervisor-and-signed-updates.md) | RWI Helper 守护进程、签名安全的热更新与冷更新、跨平台打包与一键引导 | 2026-12-10 | Proposed（待终审） | [Helper 与更新协议设计](../design/2026-12-10-rwi-helper-and-update-protocol.md) |
| [ADR 0007](0007-controller-topology-and-concurrent-input-leases.md) | 主控↔被控拓扑、多粒度输入租约与前台干扰仲裁 | 2026-12-10 | Proposed（待终审） | [租约仲裁与干扰分类设计](../design/2026-12-10-lease-arbitration-and-interference.md) |
| [ADR 0008](0008-vm-emulator-targets-and-perception-middle-layer.md) | 虚拟机和模拟器目标分级，以及 UIA 到纯 GUI 之间的感知中间层 | 2026-12-10 | Proposed（待终审） | [感知中间层与 VM/模拟器设计](../design/2026-12-10-perception-middle-layer-and-vm-targets.md) |

## 总体演进路线

- [架构演进路线图（ADR 0005 – ADR 0008）](../design/2026-12-10-architecture-evolution-roadmap.md)：涵盖 Phase 0–Phase 5 里程碑、crate 依赖红线、跨线程协作边界及待拍板决策汇总。
- 配套设计目录索引：[docs/design/README.md](../design/README.md)。
