# RWI 架构设计文档索引

本目录存放与 [docs/adr/](../adr/README.md) 配套的详细协议 Schema、状态机、测试分层与分阶段路线图。标记为**设计草案**的文档仅定义目标契约，不代表代码已实现。

## 设计文档列表

| 文档 | 日期 | 状态 | 对应 ADR / 用途 |
|---|---|---|---|
| [架构演进路线图（ADR 0005 – ADR 0008）](2026-12-10-architecture-evolution-roadmap.md) | 2026-12-10 | 提议（Proposed） | 汇总 Phase 0–5 里程碑、Workspace Crate 影响矩阵与待拍板清单 |
| [跨网传输分级、反向出站、配对与受控辅助通道](2026-12-10-cross-network-transport-and-channels.md) | 2026-12-10 | 设计草案 | [ADR 0005](../adr/0005-cross-network-transport-and-auxiliary-channels.md) |
| [RWI Helper 守护进程、签名更新协议与跨平台引导](2026-12-10-rwi-helper-and-update-protocol.md) | 2026-12-10 | 设计草案 | [ADR 0006](../adr/0006-rwi-helper-supervisor-and-signed-updates.md) |
| [多粒度输入租约仲裁与前台干扰分类状态机](2026-12-10-lease-arbitration-and-interference.md) | 2026-12-10 | 设计草案 | [ADR 0007](../adr/0007-controller-topology-and-concurrent-input-leases.md) |
| [VM/模拟器目标分级与 L1–L4 感知中间层](2026-12-10-perception-middle-layer-and-vm-targets.md) | 2026-12-10 | 设计草案 | [ADR 0008](../adr/0008-vm-emulator-targets-and-perception-middle-layer.md) |
| [Computer Use 参考材料调研与 RWI 落点](computer-use-reference-notes-20260915.md) | 2026-09-15 | 历史参考笔记 | 早期 macOS 后台 Computer Use 外部材料拆解 |
