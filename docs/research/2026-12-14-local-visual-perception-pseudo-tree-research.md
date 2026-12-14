# Real World Interaction (RWI) · 本地轻视觉预感知、空间伪树构建与动态流量化前沿调研报告（2026-12-14）

> **文档角色**：RWI 治理研究汇总中心（SubAgent 2）独立只读调研交付物，面向未来 **vNext+ / Tier 4 纯黑盒无 Agent 表面（RDP/VNC/UU 远控、HTML5 Canvas、3D 视口、游戏、空 UIA 树 DirectUI 应用如微信 4.1.13+）**，并与 `ADR 0002`、`ADR 0008`（L1–L4 感知中间层）及 `rwi-text-v1` 协议演进对齐。
> **撰写日期**：`2026-12-14`
> **范围红线**：100% 只读仓库代码与外部一手资料；不修改任何 Git 追踪文件；不触碰实机 GUI/VM/微信；全部技术数据、模型指标、延迟与内存基准均附一手出处链接或 RWI 实测记录，零杜撰。

---

## 目录

- [0. 执行摘要与核心架构裁决](#0-执行摘要与核心架构裁决)
- [1. 2025–2026 本地 UI 视觉解析与 Grounding 模型全景实证](#1-20252026-本地-ui-视觉解析与-grounding-模型全景实证)
  - [1.1 专用视觉屏幕解析器（OmniParser v2、ScreenParse/ScreenVLM/ScreenParser）](#11-专用视觉屏幕解析器omniparser-v2screenparsescreenvlmscreenparser)
  - [1.2 2025–2026 轻量级 GUI Grounding 小型 VLM（0.8B–8B）与实机延迟](#12-20252026-轻量级-gui-grounding-小型-vlm08b8b与实机延迟)
  - [1.3 极速路径（<50–100ms）：OS 原生 OCR + 经典 CV + 轻量检测/分割](#13-极速路径50100msos-原生-ocr--经典-cv--轻量检测分割)
  - [1.4 Rust 原生推理与打包选型（`ort` / OS FFI / `candle` / `mlx-rs` / Sidecar）](#14-rust-原生推理与打包选型ort--os-ffi--candle--mlx-rs--sidecar)
- [2. 表征设计深度对比：空间伪树 vs 平铺 SoM vs 混合融合](#2-表征设计深度对比空间伪树-vs-平铺-som-vs-混合融合)
  - [2.1 学术与工业界四大代表范式复盘](#21-学术与工业界四大代表范式复盘)
  - [2.2 三种视觉表征方案横向对比](#22-三种视觉表征方案横向对比)
  - [2.3 推荐架构：浅层空间包含伪树 + 轻标注压缩图 + UFO² 式混合融合](#23-推荐架构浅层空间包含伪树--轻标注压缩图--ufo²-式混合融合)
  - [2.4 扩展 `rwi-text-v1` 的视觉伪树协议草案（兼容 ADR 0002 / 0008）](#24-扩展-rwi-text-v1-的视觉伪树协议草案兼容-adr-0002--0008)
- [3. 视觉 UI 状态估计（Disabled / Active / Focus / Temporal Diff）与诚实边界](#3-视觉-ui-状态估计disabled--active--focus--temporal-diff与诚实边界)
  - [3.1 被动单帧视觉线索与不可回避的失效场景](#31-被动单帧视觉线索与不可回避的失效场景)
  - [3.2 时序差分与主动探针（Hover Probing & Post-Action Diff）](#32-时序差分与主动探针hover-probing--post-action-diff)
  - [3.3 ADR 0002 证据分级铁律：视觉状态恒为 `inferred`](#33-adr-0002-证据分级铁律视觉状态恒为-inferred)
- [4. 动态视频与游戏流量化（30–60fps → 紧凑语义对象与事件增量）](#4-动态视频与游戏流量化3060fps--紧凑语义对象与事件增量)
  - [4.1 前沿实时 Game Agent 的延迟教训与双速共识](#41-前沿实时-game-agent-的延迟教训与双速共识)
  - [4.2 RWI 四级流式量化管线（对齐 ADR 0008 §D7 连续帧池）](#42-rwi-四级流式量化管线对齐-adr-0008-d7-连续帧池)
- [5. 诚实的工程现实检验、跨平台硬件预算与风险矩阵](#5-诚实的工程现实检验跨平台硬件预算与风险矩阵)
  - [5.1 六大硬物理极限与工程陷阱](#51-六大硬物理极限与工程陷阱)
  - [5.2 跨平台延迟与内存预算表（Apple Silicon vs Windows x64/ARM64）](#52-跨平台延迟与内存预算表apple-silicon-vs-windows-x64arm64)
  - [5.3 风险矩阵与 Fail-Closed 缓解策略](#53-风险矩阵与-fail-closed-缓解策略)
- [6. 分阶段架构演进路线图（Stage 0 → Stage 1 → Stage 2）](#6-分阶段架构演进路线图stage-0--stage-1--stage-2)
- [7. 一手参考文献与实证出处索引](#7-一手参考文献与实证出处索引)

---

## 0. 执行摘要与核心架构裁决

当 RWI 面对 **Tier 4 纯黑盒 / 无 Agent 像素面**（例如：因合规/保密无法安装 `rwi-agent` 的 RDP/VNC/UU 远程桌面窗口、HTML5 `<canvas>`、3D 视口、商业游戏、或暴露空 UIA 树的自绘 DirectUI 应用）时，当前直接将原始高分辨率截图喂给云端重型 MLLM 存在三重结构性痛点：**Token 与延迟高昂、极小目标坐标定位脆弱（GPT-4o 在 ScreenSpot-Pro 单次直出仅 `0.8%`）、连续帧画面缺乏结构化记忆与变更增量**。

本调研综合 2025–2026 年计算机视觉、GUI Grounding、OS 原生推理与实时游戏智能体的一手学术论文、开源基准及 RWI 实机数据，给出五项明确工程裁决：

1. **核心架构路线：采用「检测/OCR 与语义描述解耦」的三层渐进式本地轻感知，绝不将重型 VLM 硬塞进 RWI Rust 主二进制**。
   - **关键实证**：在 Apple M4 Max 上将 Microsoft OmniParser v2 量化到 Core ML `W8A16` 后，MIT 许可的 `icon_detect_v3`（YOLOv9-E）在 ANE 上仅需 **`24.1 ms`**，而对 20 个图标逐个跑 `Florence-2` 描述却高达 **`1,448–2,340 ms`**（慢 60 倍且吃掉 `720–1,401 MB` 内存）[^omni-coreml]。既然下游云端 MLLM 本身就具备视觉能力且会收到压缩预览图，**本地主热路径只需「OS 原生 OCR + 轻量控件检测 + 空间伪树 + 轻标注压缩图」**，即可在 `<100 ms` 内完成结构化预感知，**默认跳过重型局部 Icon Captioner**，仅在纯文本模式或显式请求时按需触发。
2. **表征设计裁决：选用「2–3 层浅层空间包含伪树（`Spatial-Containment Pseudo-Tree`）+ 轻标注 SoM 压缩图 + UFO² 式混合融合」**。
   - 纯平铺 SoM 列表丢失上下文（例如两个同名“删除”按钮无法区分属于侧边栏还是主弹窗）；但试图从纯像素逆向 10 层精确 DOM 树会造成严重的层级误差放大。
   - 最佳实践是通过**几何包含（`containment >= 0.85`）+ Gestalt 对齐聚类**生成 **2–3 层浅层区域伪树**（`Viewport → Region(Header/Sidebar/Toolbar/Main/Dialog/StatusBar) → Group/Row → Leaf`），在部分 AX/UIA 存在时采用 **UFO² 的 IoU 去重融合**（仅对覆盖不足的 ROI 补充 `derived` 节点，绝不篡改 L1/L2 权威节点）[^ufo2-arxiv]，并无缝扩展 RWI 的 `rwi-text-v1`（以 `f3:v14` 视觉帧绑句柄明确区分于原生 `f3:e14`）。
3. **视觉状态估计裁决：单帧低对比度/灰度启发式与主动 Hover/Post-Action 像素差分并举，且强制标为 `inferred`**。
   - WCAG 2.2 与 Material Design 3 明确免除禁用控件的对比度底线并常以 `38%–40%` 不透明度/低饱和度呈现，但在暗黑主题、自定义紫色/艺术风按钮、输入框 `placeholder` 与游戏 UI 上必然存在系统性误判。因此视觉状态只能输出 `state?=dimmed(conf)` 这类概率提示，**绝不能等同于 OS 证明的 `enabled=false` 阻断派发**；而动作后的 **ROI 像素/OCR 差分验证** 则是闭环 `ADR 0002`（“输入确认不等于目标达成”）的必备刚需。
4. **动态视频/游戏流量化裁决：复用 `ADR 0008 §D7` 连续帧池，构建「硬件脏矩形 → 感知哈希/SSIM 关键帧门控 → Rust `ByteTrack` 亚毫秒跟踪 → 结构化事件增量」四级 System-1 管线**。
   - `VideoGameBench`（Gemini 2.5 Pro 实时仅 `0.48%`）与 `CRADLE`（每步等待云端模型需暂停游戏）已充分证明云端 MLLM 无法直接驱动 30–60fps 流。借助 macOS `ScreenCaptureKit` `dirtyRects` 与 Windows `DXGI` `GetFrameMoveRects`/`GetFrameDirtyRects` 零拷贝裁剪变化区，结合 `<1 ms/帧` 的纯 Rust `ByteTrack` 跟踪器，可将高频视频压缩为 `0.5–2 Hz` 的紧凑语义增量流。
5. **Rust 工程与合规落地裁决：严格遵守 `GPL-3.0-only` 与 `ADR 0006` 数据热更新边界**。
   - **Stage 0（零模型下载、`<30–90ms`）**：OS 原生 OCR（macOS `objc2-vision` + Windows `windows::Media::Ocr`，须内置 macOS 27 `.accurate` 冷启动 44s/E5RT 卡死防护与 Win 语言包诚实探测）+ 纯 Rust 经典 CV 区域/脏矩形差分。
   - **Stage 1（可选 `vision-onnx` Feature）**：`ort` 启用 `load-dynamic`（避免核心二进制暴增 30–67 MB），权重经 `ADR 0006` 签名热更新分发；**严禁采用 AGPL-3.0 的 OmniParser 旧 `icon_detect`（YOLOv8）**，首选 **MIT `icon_detect_v3`（YOLOv9-E）** 或 **Apache-2.0 `ScreenParser`（YOLO11-L 55 类）/ `RT-DETRv2`**。
   - **Stage 2（可选本地 VLM Sidecar）**：2B–4B 端侧 Grounder（如 Apache-2.0 `UI-Venus-1.5-2B`、316M `ScreenVLM`、`Qwen3-VL-4B`）走独立本地 HTTP/UDS Sidecar（`llama-server` / `mlx-vlm`），用于 4K 极小图标与疑难黑盒界面的 **Coarse-to-Fine 局部放大精定位（Zoom-In）**。

---

## 1. 2025–2026 本地 UI 视觉解析与 Grounding 模型全景实证

### 1.1 专用视觉屏幕解析器（OmniParser v2、ScreenParse/ScreenVLM/ScreenParser）

#### A. Microsoft OmniParser v2（及 MIT 许可 `icon_detect_v3` 关键更新）

Microsoft Research 于 2025 年 2 月发布 **OmniParser v2**（论文 `arXiv:2408.00203`，仓库 `microsoft/OmniParser`）[^omniparser-blog][^omniparser-hf]，采用三段式纯视觉解析流水线：
1. **可交互区域检测器**：早期为微调 **YOLOv8**（`icon_detect`，**AGPL-3.0** 许可）；**重大合规更新**：Microsoft 后续在 HuggingFace 模型库中新增了 **`icon_detect_v3`**——基于 MIT 许可的 `MultimediaTechLab/YOLO` 实现微调自 **YOLOv9-E**，权重以 **MIT 许可**发布，彻底解除了 YOLOv8 AGPL-3.0 的商业/集成阻断（其 Python 仓库代码本身为 CC BY 4.0，但单独部署 ONNX/CoreML 权重配合 MIT `icon_caption` 可构成全 MIT 权重管线）[^omniparser-hf][^brasspage-omni]。
2. **OCR 文本提取**：上游默认支持 EasyOCR 或 PaddleOCR，用于识别文字框并与图标检测框做重叠合并。
3. **图标功能描述器（`icon_caption`）**：微调自 **Florence-2-base（~0.23B 参数，MIT）**，对每个非文字图标裁剪出 `64×64` 小图批量生成功能短语。

**实测精度、速度与关键工程瓶颈**：
- **精度**：`OmniParser v2 + GPT-4o` 在高分辨率专业软件基准 **ScreenSpot-Pro** 上取得 **`39.6%`** 平均准确率（将裸 GPT-4o 从 `0.8%` 提升近 50 倍）[^omniparser-blog]。
- **云端 GPU 延迟**：官方报告较 v1 提速 60%，NVIDIA A100 平均 **`0.6 s/帧`**，单卡 RTX 4090 平均 **`0.8 s/帧`**[^omniparser-hf]；在 Replicate T4 GPU 上端到端预测约 18s（含框架调度波动）[^omniparser-replicate]。
- **CPU / Apple Silicon 实测踩坑（决定性发现）**：
  - 上游 PyTorch 代码在 Mac CPU 上存在严重缺陷（`util/utils.py` 漏传 `do_resize=False` 导致每个 `64px` 图标被放大至 `768px` 送入 Florence-2），Apple M5 Max 4 线程 CPU 实测单帧高达 **`45.5 s`**、峰值内存 **`10.0 GB`**；修复该参数后降至 **`4.1 s`**、内存 `4.3 GB`，图标描述正确率从 `15/51` 提升至 `39/51`[^brasspage-omni]。
  - 社区优化版 `omniparser-macos`（PyTorch MPS 常驻 Worker，关闭 OCR，降采样 `imgsz=384` / `icon_crop_size=32` / `max_new_tokens=3`）在 Apple M4 Pro 上冷启动 CLI 仍需 `5.38 s`，热态 Worker 降至 **`412–686 ms`**[^omniparser-macos]。
  - **最具指导意义的 Apple Silicon Core ML 实测**（`1of2/omniparser-v2-coreml-w8`，Apple M4 Max，macOS 15+，`W8A16` 量化，`icon_detect_v3` + `Florence-2`）[^omni-coreml]：

| 阶段 / 工作负载（Apple M4 Max，`640` 检测器） | 官方 PyTorch (`mps` FP16) | Core ML `.gpu` (`W8A16`, p50) | Core ML `.neuralEngine` (`W8A16`, p50) | 工程解读 |
|---|---:|---:|---:|---|
| **仅检测 (`icon_detect_v3`, YOLOv9-E)** | `309.5 ms` *(CPU 回退)* | `31.3 ms` | **`24.1 ms`** *(795/795 ops 100% ANE)* | **极快！足以放进热路径** |
| **描述 `B=1`（1 个图标）** | `279.4 ms` | `129.7 ms` | `149.4 ms` | 单图标开销已达检测的 5–6 倍 |
| **描述 `B=8`（8 个图标）** | `1,166.3 ms` | `567.6 ms` | `922.4 ms` | 吞吐 `71 ms/icon` (GPU) |
| **完整解析 `N=20`（检测 + 20 图标描述）** | `3,210.8 ms` | **`1,448.4 ms`** | `2,340.5 ms` | **98% 延迟消耗在 Florence-2！** |
| **进程峰值 RSS 内存** | `2,244 MB` | `720–1,401 MB` | **`339–894 MB`** | ANE 内存较 PyTorch 降 6.6× |

> **架构启示**：OmniParser v2 的真正瓶颈**不是检测（`24ms`），而是对每个图标跑 Florence-2 自回归描述（`1.5–2.3s`）**。且即使启用 Florence-2，对极小图标（`<20×20px`）的泛化描述仍频繁出错（例如将铅笔图标误述为橡皮擦）[^brasspage-omni]。对于 RWI，**将“检测+OCR”（~50–100ms）与“图标描述”（按需可选）彻底解耦**，可立即获得 15×–20× 的延迟收益。

#### B. 2026 新星：IBM Research & ETH Zurich `ScreenParse` / `ScreenParser` / `ScreenVLM`（ICML 2026）

2026 年 2–5 月发布并被 **ICML 2026** 录用的 **ScreenParse**（`arXiv:2602.14276`，Apache-2.0 模型权重 / CC-BY-4.0 数据集）[^screenparse-arxiv][^screenparse-site] 代表了 2026 年“轻量本地全屏结构化解析”的最新范式跃迁：
- **数据集规模**：v1 含 `771K` 截图 / `21M` 标注；2026 年 5 月 v2 扩充至 **`1,447,100`** 张多分辨率截图 / **`25.58M`** 精细控件标注，涵盖 **55 种语义控件类别**（`Button`, `Navigation Bar`, `Tab Bar`, `Side Bar`, `Toolbar`, `Text Input`, `Search Field`, `Checkbox`, `Switch`, `List Item`, `ContextMenu`, `Modal/Alert` 等）并保留父子容器层级[^screenparse-hf-ds]。
- **模型 1：`ScreenParser`（目标检测器，Apache-2.0）**：基于 **YOLO11-Large（25.3M 参数）**在 `1280×1280` 高分辨率上微调，专攻 55 类细粒度 UI 组件定位。独立 ONNX 导出实测（`christianengel/ScreenParser-ONNX`，零 Ultralytics 运行时依赖）[^screenparser-onnx]：
  - `FP32` (`102.1 MB`)：RTX 3090 CUDA ORT **`76.9 ms`**（`13 FPS`）；Ryzen 9 5950X CPU `4,327.8 ms`。
  - `Mixed FP16` (`54.5 MB`)：CPU ORT **`963.0 ms`**（注意 `1280×1280` 高分辨率带来高小目标召回，但在无加速 CPU 上仍接近 1s；另 `ScreenParse` 论文同时验证了 **RT-DETRv2 (43M)** 在同一数据集上达到 `PageIoU 0.600`、`mAP@50 0.362`，高于 YOLO 的 `0.299` 和 OmniParser v2 的 `0.270` PageIoU）[^screenparse-site]。
- **模型 2：`ScreenVLM`（316M 参数超轻量结构化 VLM，Apache-2.0）**：基于 `Idefics3`（`SigLIP2-base-patch16-512` 视觉编码器 + `Granite 165M` 语言骨干），单次前向直接生成带父子嵌套与 `[0, 500]` 离散坐标的 **`ScreenTag`** 树结构（例如 `<navigation_bar><loc_0>...<button>Submit</button></navigation_bar>`）[^screenvlm-hf]：
  - 在 `ScreenParse` 测试集上取得 **`0.606 PageIoU`**，远超 25 倍大的 `Qwen3-VL-8B-Instruct`（`0.294`）与 `OmniParser v2`（`0.270`）[^screenparse-site]。
  - 在 Apple M4（MLX 4-bit 量化，`olragon/ScreenVLM-MLX-4bit`）实测：权重仅 **`288 MB`**，峰值内存 **`1.1–1.2 GB`**，生成速度 **`432–462 tok/s`**，单帧（172 tokens）耗时 **`~1.7 s`**（较同机 PyTorch CPU 快 ~500×）[^screenvlm-mlx]。
- **诚实局限**：官方明确声明 `ScreenParse` 数据目前以 **Web 渲染截图为主**，在原生桌面软件（Win32/DirectUI）、移动端和 3D 游戏上存在域迁移差距，且 `ScreenVLM` 仅支持英文文本[^screenvlm-hf][^screenparse-site]。但作为 **Apache-2.0 开源 55 类检测器与层级解析先验**，对 Electron/Web/跨平台企业软件具有极高直接价值。

---

### 1.2 2025–2026 轻量级 GUI Grounding 小型 VLM（0.8B–8B）与实机延迟

2025 至 2026 年，通过大规模合成数据（如 `Jedi`）与在线强化学习/测试时扩展（GRPO、`GTA1`、`UI-Venus-1.5`、`VISTA`、`Holo2`），**2B–8B 本地端侧 VLM 在高分辨率专业软件基准 `ScreenSpot-Pro`（最高 4K `3840×2160`，23 款专业软件）上的定位准确率从不足 10% 跃升至 57%–73%**。

> **口径严谨性声明**：不同评测框架在分辨率缩放、是否开启多轮 `Zoom-In / Cascade` 搜索、以及 `UI-TARS-1.5`（闭源大模型 `61.6%`）与开源 `UI-TARS-1.5-7B`（字节 README 报 `49.6%`，第三方论文不同 prompt 测得 `35.7%–42.0%`）上存在显著差异，下表严格区分单次直出（Single-pass）与多轮缩放（Multi-round）并标注出处。

#### A. ScreenSpot-Pro 关键模型演进与 2025–2026 小模型梯队

| 模型 | 参数量 | 开源许可 / 来源 | ScreenSpot-Pro 准确率（Single-pass） | Text / Icon 细分或备注 | 一手出处 |
|---|---:|---|---:|---|---|
| **GPT-4o** *(基准)* | 闭源 | OpenAI | `0.8%` | Text `1.3%` / Icon **`0.0%`**（裸图直出几乎失明） | [ScreenSpot-Pro arXiv:2504.07981](https://arxiv.org/html/2504.07981) |
| **ShowUI-2B** | 2B | 开源 | `7.7%` | Text `10.8%` / Icon `2.6%`；高分屏小目标严重退化 | [NeurIPS 2025 Jedi 论文表](https://proceedings.neurips.cc/paper_files/paper/2025/file/22c868099177ee278eb7baccec649f35-Paper-Datasets_and_Benchmarks_Track.pdf) |
| **Aria-UI** | 3.9B | 开源 | `11.3%` | Text `17.1%` / Icon `2.0%` | 同上 |
| **OS-Atlas-7B** | 7B | 开源 | `18.9%` | Text `28.1%` / Icon `4.0%`（加多轮 ScreenSeekeR 升至 `48.1%`） | [ScreenSpot-Pro arXiv:2504.07981](https://arxiv.org/html/2504.07981) |
| **Qwen2.5-VL-3B / 7B** | 3B / 7B | Apache-2.0 | `16.1%–25.9%` / `26.8%–27.6%` | 不同分辨率设定差异大；7B 图标仅 `7.1%–7.6%` | [ICLR 2026 UI-Ins](https://proceedings.iclr.cc/paper_files/paper/2026/file/5965f3a748a8d41415db2bfa44635cc3-Paper-Conference.pdf) / [Leaderboard](https://benchmarklist.com/benchmarks/screenspot_pro) |
| **UI-TARS-2B / 7B-SFT** | 2B / 7B | Apache-2.0 | `27.7%` / `35.7%` | 2B Icon `8.4%`；7B Icon `16.2%` | [NeurIPS 2025 Jedi 论文](https://proceedings.neurips.cc/paper_files/paper/2025/file/22c868099177ee278eb7baccec649f35-Paper-Datasets_and_Benchmarks_Track.pdf) |
| **UGround-V1-2B / 7B** | 2B / 7B | 开源 | `25.0%–26.6%` / `31.1%` | 7B Icon `8.1%`；72B 版 `34.5%` | [EACL 2026](https://aclanthology.org/2026.findings-eacl.144.pdf) / [OSU-NLP/UGround](https://github.com/OSU-NLP-Group/UGround) |
| **Jedi-3B / 7B** | 3B / 7B | 开源 | `36.1%` / `39.5%` | 7B Text `52.6%` / Icon `18.2%` | [NeurIPS 2025 Jedi](https://proceedings.neurips.cc/paper_files/paper/2025/file/22c868099177ee278eb7baccec649f35-Paper-Datasets_and_Benchmarks_Track.pdf) |
| **OmniParser v2 + GPT-4o** | 0.25B+云 | MIT+闭源 | `39.6%` | 检测+OCR+Florence-2 结构化后由 GPT-4o 决策 | [Microsoft Research Blog](https://www.microsoft.com/en-us/research/articles/omniparser-v2-turning-any-llm-into-a-computer-use-agent) |
| **Qwen3.5-0.8B** | **0.8B** | 开源 | `46.5%` | 亚十亿参数级突破（Lab model card） | [Benchmark Almanac](https://www.benchmarkalmanac.com/benchmarks/screenspot-pro) |
| **UI-TARS-1.5-7B** *(vs 1.5)* | 7B *(大版)* | Apache-2.0 | `49.6%` *(大版 `61.6%`)* | 第三方不同分辨率实测 `35.7%–42.0%`；HF 榜单部分标 `61.6%` | [bytedance/UI-TARS README](https://github.com/bytedance/ui-tars) / [UI-Venus 论文](https://arxiv.org/html/2602.09082) |
| **GTA1-7B** | 7B | Salesforce | `50.1%` *(榜单 `55.5%`)* | 7B 击败 72B UGround；Text `65.5%` / Icon `25.2%`（32B 达 `63.6%`） | [ICLR 2026 GTA1](https://arxiv.org/html/2507.05791v4) / [HF Leaderboard](https://huggingface.co/datasets/likaixin/ScreenSpot-Pro?leaderboard_max_params=12B) |
| **Qwen3-VL-2B / 4B / 8B** | 2B / 4B / 8B | Apache-2.0 | `40.6%` / `55.5%` / `52.7%` | 通用小 VLM 底座；4B/8B 表现已超过旧一代 32B | [UI-Venus 论文](https://arxiv.org/html/2602.09082) / [VISTA 论文](https://arxiv.org/html/2606.14579) |
| **Holo2-4B / 8B** | 4B / 8B | H Company | `57.2%` / `58.9%` | 235B-A22B 单步 `70.6%` / Agentic `78.5%` | [ObscureBench](https://obscureai.mooo.com/leaderboard/screenspotpro) / [UI-Venus 论文](https://arxiv.org/html/2602.09082) |
| **UI-Venus-1.5-2B / 8B** | **2.4B** / 8B | **Apache-2.0** | **`57.7%`** / **`68.4%`** | 2B 加 ZoomIn 达 **`64.6%`**；强化学习+中英文生态友好 | [arXiv:2602.09082](https://arxiv.org/html/2602.09082) / [Arsenal 实测](https://github.com/TobyNoSkillSon/Arsenal/blob/main/models/ui-venus-1.5-2b/README.md) |
| **VISTA-4B** | **4B** | 开源 | **`63.4%`** | 基于 Qwen3-VL-4B；加多视图聚合 MVP 达 **`71.6%`** | [arXiv:2606.14579](https://arxiv.org/html/2606.14579) |
| **Indeed-UI-8B** | 8B | 榜单 | **`73.37%`** | Text `83.6%` / Icon `56.8%`（单次直出 2026 年底领先梯队） | [Agent-Benchmark-Radar](https://github.com/H20Zhang/Agent-Benchmark-Radar/blob/main/benchmarks/screenspot-pro.en.md) |

#### B. 本地端侧 VLM 的真实速度、显存与量化代价（Apple Silicon 实测）

1. **`UI-Venus-1.5-2B`（2.4B，基于 Qwen3-VL，Apache-2.0）**：
   - 在 Apple M5 Max 上对 `1024×1280` 截图执行单次 `ground_screen` 热推理（MLX）：**`0.74 s`（int4，峰值内存 `4.37 GB`）** / **`0.76 s`（int8，峰值 `5.90 GB`）** / **`0.80 s`（FP16，峰值 `8.49 GB`）**[^arsenal-venus]。
   - GGUF 量化体积（`llama.cpp`）：`Q4_K_M` 磁盘仅 **`1.28 GB`**，8K 上下文运行内存约 **`2.6–2.8 GB`**[^venus-selfhost][^venus-gguf]。
2. **11 款开源模型在真实 macOS 屏幕上的端侧实测（Apple M5，2026-09）**[^m5-11models]：
   - **`Qwen3-VL-8B` (4-bit)**：总命中 `73.5%`（普通 Mac App `94%`，4K 专业 App `38.9%`），**`3.6 s/次`**，峰值 **`6.8 GB`**。
   - **`Qwen3-VL-4B` (8-bit)**：总命中 `72.8%`（普通 Mac App `96%`，4K 专业 App `30.6%`），**`2.26 s/次`**，峰值 **`6.1 GB`**。
   - **4-bit 量化对精准定位的隐性伤害**：同一组 136 张截图上，`Qwen3-VL-4B` 从 8-bit 降至 4-bit 后，内存从 `6.1 GB → 4.1 GB`、延迟从 `2.26 s → 1.66 s`，但**命中率直降 `5.2 pp`（`72.8% → 67.6%`），其中 4K 小目标与真实点击掉点达 `5–8 pp`**；`UI-TARS-1.5-7B` 从 6-bit (`7.8 GB, 3.71 s`) 降至 4-bit (`5.7 GB, 2.98 s`) 同样掉点 `4.4 pp`（`65.4% → 61.0%`）[^m5-11models]。
   - **Prefill 是 VLM 延迟的真正杀手**：高分辨率截图会产生大量视觉 Token（如 `UI-TARS-1.5-7B` 单图 `1,283` 视觉 token，3.7s 中有 `3.0s` 耗在 prefill；在 `ml-explore/mlx#4806` 的 profile 中，高视觉 Token 负载下 Prefill 占总耗时的 **`78%–96%`**）[^mlx-4806][^m5-11models]。
3. **学术反脆弱警示（EACL 2026 Findings）**：论文 *"Do GUI Grounders Truly Understand UI Elements?"* 对 12 款主流 Grounder 进行扰动测试发现：**高 ScreenSpot-Pro 分数不等于真正理解 UI 元素**——将目标窗口置于背景桌面（Window-in-Background）或仅做局部裁剪时，即便 `UI-TARS-1.5-7B`（SS-Pro `61.6%`）的越界率 `s_oob` 仍达 **`38.94%`**，`Jedi-7B` 更高达 **`87.94%`**[^eacl2026-grounders]。这从根本上证明：**本地小 VLM 只能作为按需定位助手（Sidecar），绝不能替代确定性的几何校验与动作后验证**。

---

### 1.3 极速路径（<50–100ms）：OS 原生 OCR + 经典 CV + 轻量检测/分割

对于需要 `<100 ms` 响应的交互闭环，**OS 原生 API + 轻量检测器 + 经典 CV** 具有不可替代的体积与延迟优势：

| 组件 | 平台 / 运行方式 | 实测延迟（附条件与出处） | 额外分发体积 | 优势与实测坑点（Honest Reality） |
|---|---|---|---:|---|
| **Apple Vision `VNRecognizeTextRequest`** | macOS (`objc2-vision` 原生 FFI，自动调度 ANE) | **RWI 2026-12-11 macOS 27.3 实测**：`.fast` 冷 `223.1ms` / 热 **`87.4ms`**；`.accurate` 冷 **`44.1 s`** / 热 `179.4ms`[^adr0008]。<br>M4 Pro 实测：ROI `400×150` **`38.4ms`**，FHD `94.8ms`，4K `165.2ms`[^qiita-ane]；13 样本热态 `15.8–135.6ms`[^filens-bench]。 | **`0 MB`**（桥接仅 ~96 KB） | ① **极小字盲区**：`7px` 中文 100% 漏检（返回空）[^filens-bench]；② **macOS 27 严重回归**：`VNRecognizeTextRequest` Revision 3 + `.accurate` 存在 E5RT 首次编译挂起 15–30s 及后续永久返回 0 块/死锁 Bug（Apple FB25403069），**必须默认用 `.fast`、设 10s 超时回退，或在 macOS 15+ 考虑 Revision 2 / Swift `RecognizeTextRequest`**[^macshot-439]；③ 偶发字符微错（`"Font size"` → `"-ont size"`）[^adr0008]。 |
| **Apple Vision `VNDetectRectanglesRequest`** | macOS (`objc2-vision`) | 毫秒级（同 `VNImageRequestHandler` 并行提交）[^apple-rect] | **`0 MB`** | 适合快速定位卡片/弹窗/按钮外框（单次上限 16 个观察对象），不适用于密集小图标。 |
| **WinRT `Windows.Media.Ocr`** | Windows 10/11 (`windows` crate 原生 FFI) | **RWI 2026-12-11 Win11 VM 实测**：冷 `39.6ms` / 热 **`5.0ms`**[^adr0008]；ARM64 字幕条实测 `5–17ms`[^meowcal-ocr]；合成标签 `9–23ms`[^win-ocr-4way]。 | **`0 MB`** | ① **零下载、全平台最快**；② **语言包陷阱**：`AvailableRecognizerLanguages` 默认可能仅含 `en-US`，未装中文 OCR 包无法识别中文，需在能力声明中诚实上报[^adr0008]；③ 混排与小字精度不如 PP-OCR（如 `"L3"` → `"LB"`、`l`→`1`），且无法通过简单图像预处理显著改善[^winlauncher-ocr]。 |
| **Windows 11 `OneOCR`** | Win11 Snipping Tool (`oneocr.dll` + 加密 `.onemodel`) | 密集 105 行书页 CPU 约 `2.6–3.1s`（单行识别串行，未批处理）；屏幕短文本极快[^oneocr-onnx]。 | 专有加密 | 精度明显优于 `Windows.Media.Ocr`，但**模型属微软专有加密资产（`oneocr.onemodel`），严禁随 RWI 分发或逆向捆绑**[^oneocr-onnx]。 |
| **RapidOCR / PP-OCRv4/v5/v6 (ONNX)** | 跨平台 (`ort` ONNX Runtime，Apache-2.0) | PP-OCRv4 全管线 `15.8 MB` OpenVINO `76ms`[^polyreid-rapidocr]；**PP-OCRv5 640×640 检测模型**：CPU `48.9ms` → **DirectML GPU `13.1ms`**[^csharp-dml]；ARM64 4 线程 CPU 实测 PP-OCRv5 mobile 检测 `15–16ms` + 单行识别 `25–27ms`[^meowcal-ocr]；M4 Pro 热态全图 `75–215ms`[^filens-bench]。 | **`16–25 MB`**（权重）+ ORT | **Linux 必选 & macOS/Win 极小字高精度可选增强**：`7px` 中文 CER `26.3%`（Apple Vision 为 `100%` 漏检）[^filens-bench]；注意高分辨率大图须限边长（`960–1500px`）并在有界工作队列运行[^polyreid-rapidocr]。 |
| **UIED + Gestalt 经典 CV** | 纯算法（Rust `image`/`imageproc`，Apache-2.0 思想） | CPU 毫秒至数十毫秒级（无神经网络） | **`0 MB`** | 边缘/连通域/泛洪填充定位非文字框 + OCR 交叉剔除文字假阳性 + Gestalt 连通性/对齐聚类容器[^uied-fse][^gestalt-ui]。**缺点**：对毛玻璃、渐变阴影、暗黑无边框 UI、3D 游戏画面参数高度敏感，需与轻量检测器互补。 |
| **轻量检测器 (`YOLO11/26` / `icon_detect_v3` / `RT-DETRv2`)** | `ort` ONNX + CoreML / DirectML EP | `YOLO26n (640)` CoreML FP16 **`2.1ms`**（CPU `18.3ms`，权重 `5.0MB`）[^ultra-rust]；`YOLO11n (640)` DirectML FP16 **`3.9ms`**（CPU `33ms`）[^d3d12-ort]；`icon_detect_v3 (YOLOv9-E)` CoreML ANE **`24.1ms`**[^omni-coreml]；`RT-DETR-R18` RTX 4090 `19.6ms` / CPU `188ms`[^rtdetr-bench]。 | `5–77 MB`（按模型） | **`icon_detect_v3`（MIT）**与 **`RT-DETRv2` / `ScreenParser`（Apache-2.0）**是许可证干净且针对 UI 微调的首选。注意 RT-DETR 天然 NMS-free，密集重叠控件漏检率更低[^rtdetr-cvpr]。 |
| **轻量分割 (`MobileSAM` / `FastSAM`)** | ONNX Runtime | `MobileSAM` (`9.66M`) 单 GPU 编码 `8ms` + 解码 `4ms` = **`12ms`**（CPU 约 `3s`）；`FastSAM-s` (`11.8M`–`68M`) 高通 NPU `3–8ms`，GPU `40–64ms`[^mobilesam-arxiv][^fastsam-qcom]。 | `40–140 MB` | `MobileSAM` 适合**已知粗略点击点后的精确边缘掩码精修**（Point-prompt），不适合无提示的全屏控件初筛。 |

---

### 1.4 Rust 原生推理与打包选型（`ort` / OS FFI / `candle` / `mlx-rs` / Sidecar）

RWI 遵循 `ADR 0002`（纯 Rust + 原生 OS FFI，禁止隐藏 Python/PowerShell/AppleScript 桥）与 `ADR 0006`（签名更新与小核心体积）。实证评估 Rust 生态 5 条推理路线：

| 路线 | 代表 Crate / 运行方式 | 硬件加速 | 二进制体积与分发实测 | 成熟度与已知坑点（2026 现状） | RWI 推荐定位 |
|---|---|---|---|---|---|
| **1. OS 原生视觉 FFI** | macOS: `objc2-vision` / `apple-vision`；Win: `windows` (`Media_Ocr`) | macOS ANE/GPU；Win 原生引擎 | **`~0.1 MB`**（零外部依赖） | 零冷装体积；需绕开 macOS 27 `VNRecognizeTextRequest` `.accurate` 挂起回归及 Win 语言包缺失问题[^macshot-439][^adr0008]。 | **Stage 0 必选底座**（内置于 `rwi-macos`/`rwi-windows`） |
| **2. `ort` (ONNX Runtime) + `load-dynamic`** | `ort 2.0.0-rc.14/15` (`ORT 1.28–1.32`) | macOS **CoreML EP**；Win **DirectML EP** (全 D3D12 显卡免 CUDA)；可选 CUDA/OpenVINO | **静态编译体积过大**：`macOS+CoreML 8.9MB`，`Win+DirectML 30.3MB`，`Win+CUDA 66.8MB`[^ort-luxforge]。**开启 `load-dynamic` 后核心增量 `~0 MB`**，按需 `dlopen` 签名分发的 dylib[^ort-linking]。 | ① DirectML 要求 **Opset ≤ 20** 且固定输入维度（`with_dimension_override`），否则静默回退 CPU[^d3d12-ort][^ort-dml-docs]；② CoreML EP 存在部分 FP16 算子回退风险，需在目标芯片上逐模型实测校验[^ort-luxforge]；③ 避免 `download-binaries` 破坏离线/沙箱构建[^ort-nix]。 | **Stage 1 核心检测/跨平台 OCR 首选**（可选 feature `vision-onnx` + `load-dynamic`） |
| **3. `candle` (HuggingFace 纯 Rust)** | `candle-core` + `candle-nn` (`crane-inference-rs` 等) | CPU / Metal / CUDA | 纯 Rust 编译、无 C++ 动态库 | 适合小 CNN/ViT，但对最新多模态 VLM 架构（如 Qwen3-VL / ScreenVLM / Florence-2）算子与量化内核跟进滞后，且缺乏 DirectML / ANE 支持。 | 备选（仅在极简纯 Rust 分类器需要零 C++ 依赖时评估） |
| **4. `mlx-rs` / `mlxcel`** | Rust 绑定 Apple MLX | 仅 Apple Silicon Metal | 需链接 MLX Metal Shader | 2026 年在 Apple Silicon 上 `Qwen3-VL-2B/4B/8B 4-bit` 推理性能已追平甚至超越 `mlx-vlm`（`M5 Max` 达 `177–338 tok/s`）[^mlxcel-m5]，但**仅限 macOS Apple Silicon**，无 Windows/Linux 能力。 | 仅限 macOS 可选外部 Sidecar 参考，不入 `rwi-core` |
| **5. 独立可选本地 VLM Sidecar（HTTP/UDS）** | 外部 `llama-server` (`llama.cpp` `libmtmd`) 或 `mlx-vlm` / `vllm-mlx` | macOS Metal / Win Vulkan·DirectML·CUDA | **`rwi-agent` 增量 0 MB**；用户按需拉取 `1.3–4.5 GB` 权重 | 进程故障/OOM 与 `rwi-agent` 严格隔离；协议标准（OpenAI-compatible `/v1/chat/completions` 或专用 Grounding 契约）；可热切换 `UI-Venus-1.5-2B` / `ScreenVLM` / `Qwen3-VL-4B`。 | **Stage 2 疑难黑盒 / Zoom-In 精定位首选**（用户显式启用） |

---

## 2. 表征设计深度对比：空间伪树 vs 平铺 SoM vs 混合融合

### 2.1 学术与工业界四大代表范式复盘

1. **Set-of-Mark (SoM) 与 OmniParser（平铺检测 + 编号覆盖图）**：
   - Yang et al. (2023) 提出在截图上叠加唯一数字标签框，将自由坐标回归转化为离散 ID 检索，显著提升 GPT-4V/4o 定位精度；OmniParser v2 沿用此范式，输出带编号的预览图 + 平铺元素列表 `[{type, bbox, interactivity, content}]`[^omniparser-arxiv]。
   - **局限**：当桌面出现 60–120 个控件时，平铺列表丧失分组语境（例如多个“更多”、“编辑”、“×”图标无法从文本区分归属哪个面板或列表项），且密集编号在预览图上容易互相遮挡文字。
2. **Screen Parsing（Wu et al., Apple / CMU, UIST 2021）与 ScreenParse / ScreenTag（IBM / ETH, ICML 2026）**：
   - Wu et al. (`arXiv:2109.08763`) 首次系统定义了面向像素的 **Screen Parsing** 三大性质：**完整性（Complete）**、**接地性（Grounded，叶子指向具体控件）**与**抽象性（Abstractive，合成 `Nav Bar`/`Tab Bar`/`List View` 等容器节点）**，将屏幕表示为有向层级树，较平铺检测提升结构理解最高 `23%`[^screen-parsing-uist21]。
   - 2026 年的 **ScreenTag**（`arXiv:2602.14276`）进一步证明，深度优先、左上到右下阅读序的嵌套标记树能以极紧凑 Token 表达整屏控件与容器关系[^screenparse-arxiv]。
3. **UIED + Gestalt 心理学无监督感知分组（`arXiv:2206.10352`）**：
   - 完全不依赖运行期 DOM/AX 或监督训练，利用格式塔心理学原则——**连通性（Connectedness，矩形边框/背景色块）**、**邻近性（Proximity）**与**对齐性（Alignment）**——从纯像素中自底向上聚类出卡片、列表项、导航栏与按钮组[^gestalt-ui]。这对未知私有软件、游戏 HUD、远程桌面界面具备天然的跨领域泛化能力。
4. **UFO² 混合控件检测与 IoU 去重融合（Microsoft, `arXiv:2504.14603`, TMLR 2026）**：
   - UFO² 在 Windows 上同时运行原生 UIA 与 OmniParser v2，采用 **IoU 空间去重**：若视觉检测框与已有 UIA 控件高度重叠则丢弃视觉框（保留高精度原生 UIA 权威）；仅将不重叠的漏检视觉框转换为“伪 UIA 对象（pseudo-UIA）”补充进统一视图，在 WindowsAgentArena 评估中将最高 **`9.9%`** 原先失败的任务转化为成功[^ufo2-arxiv][^ufo2-alphaxiv]。
   - 另参考 Apple **Ferret-UI 2**（ICLR 2025, `arXiv:2410.18967`）的视觉标注细节：在生成 SoM 训练图时采用**角标样式边框 + 同类控件同色编码**，有效缓解密集/嵌套控件的编号遮挡与混淆[^ferret-ui2]。

### 2.2 三种视觉表征方案横向对比

针对用户的核心问题——**像素提取后应转换为“伪树”、空间区域图还是平铺分组列表？**——下表从 MLLM 理解力、抗误差放大、Token 效率和 RWI 协议兼容性四维对比：

| 维度 | 方案 A：纯平铺 SoM（编号图 + 平铺列表） | 方案 B：深层像素逆向 DOM 伪树（企图 1:1 复原 6–10 层树） | 方案 C（推荐）：**浅层空间包含伪树（2–3 层区域/容器）+ 轻标注压缩图 + 混合融合** |
|---|---|---|---|
| **上下文消除歧义**（如 5 个同名“×”关闭按钮） | 弱：必须强迫云端 MLLM 反复看图比对像素位置 | 强，但一旦父容器误判反而诱导 MLLM 点错 | **强**：每个控件挂在明确 `Region[sidebar]` / `Dialog` / `Row` 之下，文本即自解释 |
| **误差放大风险** | 低（无结构假设） | **极高**：单帧边缘漏检会导致整棵子树错挂 | **低**：仅构造 2–3 层确定性几何包含与明显布局带（Header/Sidebar/Main/Dialog），不确定则平挂于所属 Region |
| **Token 消耗（对照 `rwi-text-v1` 实测）** | 较低，但需携带更多坐标文本弥补位置语义 | 高（大量无意义中间容器节点） | **最优**：2 空格缩进几乎零额外 Token，契合 `rwi-text-v1`（已证实缩进树比 JSON 节省 `66.6%` 单载荷 / `83.4%` MCP 线缆 Token 且提升 LLM 理解 `+8.8~11.8 pp`）[^rwi-text-v1] |
| **对纯黑盒/游戏/RDP 适应性** | 通用，但大画面信息密度低 | 极差（游戏/3D 画面根本不存在 DOM 树） | **极好**：桌面/RDP 产出 `Header/Sidebar/Main/Dialog` 伪树；游戏/Canvas 自然退化为 `HUD(Top/Bottom/Minimap)` + `Viewport Entities` 区域图 |
| **与部分 AX/UIA 的融合性** | 容易产生双份重复控件 | 难与真实 AX 树深度对齐 | **原生融合**：完美承接 `ADR 0008 §D5`——L3 伪子树直接挂载于 L2 空 Canvas/Pane 父节点下，且做 UFO² 式 IoU 去重 |

### 2.3 推荐架构：浅层空间包含伪树 + 轻标注压缩图 + UFO² 式混合融合

建议在 RWI 中实现确定性的 **Rust `SpatialPseudoTreeBuilder`**（纯几何算法，`< 2 ms`），流程如下：

1. **Step 1：多源框归一化与融合（Hybrid Deduplication）**
   - 当窗口存在部分 L1/L2 树时，仅对 `ADR 0008` 定义的**无树 ROI**（`unexplained_roi_area >= 35%` 或已知空 `Canvas`/`WebArea`/`DirectUI`/`Tier H VM Surface`）运行 L3。
   - **L2 vs L3 去重**：若 L3 检测框与已有 L1/L2 节点 `IoU >= 0.50`（或中心落入且面积比在 `0.5..2.0`），丢弃 L3 节点，保留 L1/L2 权威节点。
   - **OCR vs 检测框融合**：OCR 文本行与控件检测框按 `IoU >= 0.35` 或文本 `>= 80%` 被控件框包含时合并，OCR 文本赋为控件 `name`；剩余孤立文本成为 `inferred:text`；剩余无字控件成为 `inferred:icon` 或 `inferred:button`（结合分类器标签）。
2. **Step 2：确定性 2–3 层空间包含与区域聚类（Shallow Pseudo-Tree）**
   - **第 1 层（语义布局区域，Regions）**：基于几何位置启发式 + 水平/垂直分割线投影（或 `ScreenParser` 检测出的 `Navigation Bar`/`Side Bar`/`Toolbar`/`Modal` 容器）将视口划分为最多 6 类宏观区域：`region:header`（顶部 `y < 10%` 条带）、`region:sidebar`（左/右侧对齐纵栏）、`region:modal_overlay`（居中高对比度封闭矩形框，优先级最高）、`region:main`、`region:footer`（底部状态/输入条）、`region:hud`（游戏模式）。
   - **第 2 层（局部容器与行分组，Containers/Rows）**：
     - 严格包含建边：若大框 `A`（非全屏、面积 `< 65%` 视口）包含小框 `B` 的面积 `>= 85%` 且 `Area(A) > 1.5 * Area(B)`，则 `B` 挂为 `A` 的子节点（取最小包含父框，避免跨越式错挂）。
     - 同行聚合（Row Clustering）：对共享相近 `y_center`（容差 `<= 0.5 * median_height`）且垂直间距规律的列表/表格/工具栏元素，按水平阅读序折叠为 `group:row` 或 `group:toolbar`。
   - **第 3 层（叶子控件）**：保留完整归一化/图像像素坐标、中心点击点、置信度、与视觉状态估计。
3. **Step 3：轻标注压缩预览图（Lightly Annotated JPEG）**
   - 严格遵守 `ADR 0008 §D6`：**SoM 编号仅由 `crates/rwi-imaging` 绘制在返回给 MLLM 的内存预览图副本上，绝不绘制到用户屏幕**。
   - 预览图压缩为 `960–1280px` 长边、`JPEG q65–70`（大幅削减云端 MLLM 视觉 Token 与传输耗时）；采用 **角标样式细框 + 微小反白编号徽章**（置于框左上外沿或避让文字中心），只标注可交互候选与关键无字图标（上限默认 64–128 个，避免纯文本段落贴满红框遮挡阅读）。

### 2.4 扩展 `rwi-text-v1` 的视觉伪树协议草案（兼容 ADR 0002 / 0008）

为与已获批准进入 vNext 的 `rwi-text-v1`（`AI-FRIENDLY-RWI-FORMAT-RESEARCH-20261213.md`）[^rwi-text-v1] 保持零割裂的统一体验，并严格捍卫 `ADR 0002 / 0008` 的证据权威边界，推荐如下视觉伪树文本扩展：

- **显式句柄命名空间隔离**：
  - 原生 L1/L2 权威元素沿用 **`f3:e14`**；
  - L3 视觉派生元素使用 **`f3:v14`**（`v` = visual-inferred，编号同时对应轻标注预览图上的 SoM 标签 `v14`）。调用方传入 `ref="f3:v14"` 时，`rwi-mcp` 与 `rwi-agent` 一眼识别其为 `assurance=derived` 的视觉目标，自动走 `ViewMapping` 坐标逆映射、拒绝语义动作（如 `AXPress`/`UIAInvoke`），并强制要求动作后像素/OCR 验证。
- **独立不可信围栏 + 强制单行防注入转义**：
  - 远程桌面或恶意网页渲染在像素上的文字经 OCR 提取后，同样构成**间接提示词注入（Indirect Prompt Injection）**面！所有 OCR 文本与图标描述必须 100% 经过 `rwi-text-v1` 的 `escape_ui_text` 单行转义（转义 `\n`, `\r`, `` ``` ``, C0/C1, BiDi 控制符），并关进显式声明的 ```` ```visual-tree (untrusted-visual-inferred) ... ``` ```` 数据围栏。

**Concrete Output Prototype（场景：Mac 通过 RDP/UU 远控一台无 Agent 的 Windows 主机，或操作空 UIA 树应用）**：

```text
Snapshot f3 of w1 ("Windows Remote Desktop — FinanceVM", host_surface · Tier H · 1440x900)
Perception: L2=empty(0 native controls) -> L3=visual_pseudo_tree (ocr=apple-vision-fast 64ms, det=icon_detect_v3 24ms, img=1280x800 jpeg q68)
NOTICE: All [vis] nodes below are visually inferred (assurance=derived); verify effect after any pointer action.

```visual-tree (untrusted-visual-inferred)
- region:header [0,0 1440x48]
  - inferred:tab "Overview" [vis ref=f3:v1 conf=0.96 @(82,24) state?=selected(0.84)]
  - inferred:tab "Exports" [vis ref=f3:v2 conf=0.95 @(184,24)]
  - inferred:icon [vis ref=f3:v3 conf=0.89 @(1396,24)]
- region:sidebar [0,48 240x852]
  - inferred:search_field "Search reports..." [vis ref=f3:v4 conf=0.91 @(120,84) state?=placeholder(0.76)]
  - inferred:list_item "Q4_Ledger.xlsx" [vis ref=f3:v5 conf=0.94 @(118,142)]
  - inferred:list_item "Tax_2026.csv" [vis ref=f3:v6 conf=0.93 @(118,184)]
- region:modal_overlay "Confirm Export" [460,290 520x310]
  - inferred:text "Overwrite existing file on remote host?" [vis ref=f3:v7 conf=0.97 @(720,378)]
  - inferred:checkbox "Include audit trail" [vis ref=f3:v8 conf=0.88 @(548,438) state?=unchecked(0.72)]
  - inferred:button "Cancel" [vis ref=f3:v9 conf=0.96 @(760,552)]
  - inferred:button "Export" [vis ref=f3:v10 conf=0.94 @(888,552) state?=dimmed(0.79)]
```
[rwi] target=w1 frame=f3 view=v3 evidence=derived(L3:ocr+det) modals=none fenced=false post_verify=required details=r4a1c
```

> **设计亮点**：
> 1. 顶部 `NOTICE` 与底部不可伪造 `[rwi]` 尾注全部在围栏外由 Rust 枚举生成，`evidence=derived(L3:ocr+det)` 与 `post_verify=required` 明确告知所有 MLLM 宿主这是派生视觉证据；
> 2. 无字图标 `[vis ref=f3:v3 @(1396,24)]` 不强行浪费 1.5s 跑 Florence-2，而是由云端 MLLM 直接对照同包返回的 1280px 轻标注预览图上的 `v3` 编号秒懂（右上角齿轮/关闭图标）；
> 3. `state?=dimmed(0.79)` 带问号后缀与置信度，直观提醒 MLLM “该 Export 按钮看起来置灰，可能需要先勾选 `f3:v8` 或做一次 Hover 探测确认”，但绝不越权谎称 `enabled=false`。

---

## 3. 视觉 UI 状态估计（Disabled / Active / Focus / Temporal Diff）与诚实边界

### 3.1 被动单帧视觉线索与不可回避的失效场景

依据 **W3C WCAG 2.2**（SC 1.4.3 正文对比度 `>= 4.5:1`、SC 1.4.11 非文本/焦点环对比度 `>= 3:1`、SC 2.4.7 Focus Visible）[^wcag-focus][^texas-ds]、**Material Design 2/3**（禁用态 `38%` 不透明度、降低阴影层级且免除对比度要求）[^m3-states][^m2-states] 及 **Nielsen Norman Group** 交互指南[^nng-button]，单帧静态像素可提取四类轻量 CPU 启发式特征（单控件耗时 `< 0.1 ms`）：

| 目标视觉状态 | 可提取的像素启发式指标 | 典型触发阈值参考 | 诚实失效案例（False Positive / False Negative） |
|---|---|---|---|
| **Disabled / Grayed-out** (`state?=dimmed`) | ① 文字/图标前景与按钮背景的 **WCAG 相对亮度对比度**；② 按钮区域 **HSV 饱和度均值 $S$**；③ 同组兄弟按钮间的对比度/亮度相对比值（**组内相对比较远比绝对阈值可靠！**） | 绝对对比度 `< 2.5:1` 且低饱和度，**或**对比度低于同容器兄弟按钮中位数的 `55%` | **极易误判**：① 非标准主题/游戏 UI 用紫色、暗红、半透明毛玻璃或加锁小图标表示禁用（饱和度与对比度未必低）；② 暗黑模式下正常的灰色次级按钮（Secondary / Cancel）对比度本来就低于主按钮（Primary CTA）；③ 输入框 `placeholder` 占位文字天然低对比度，但输入框处于可编辑启用态；④ 某些应用仅禁用点击逻辑但不改变按钮样式。 |
| **Focus Ring / Caret** (`state?=focused`) | ① 控件外缘 `1–4px` 环形带相对外部背景呈现 `>= 3:1` 闭合高对比度轮廓（如蓝色/双色黑白环）；② 输入框内部垂直 `1–2px` 高对比度短竖线（若跨 `500ms` 间隔两帧出现/消失闪烁则置信度极高）。 | 4 条边环带均存在连续高对比边缘；或双帧闪烁竖线检测 | **失效**：Web 常见 `:focus-visible` 仅在键盘 Tab 时显示、鼠标点击后不显示焦点环；部分设计系统自定义移除 outline；输入法/静态边框可能伪装成光标。 |
| **Selected / Checked** (`state?=selected` / `checked`) | ① Tab/列表项在同组兄弟中拥有唯一显著不同的背景填充色或底边指示条（组内异常值检测）；② 复选框/开关内部填充像素占比与连通域重心偏左/偏右（Switch 滑块位置判定）。 | 兄弟项色差 $\Delta E > 15$ 的唯一高亮项；Switch 滑块圆心位于左 `35%` vs 右 `65%` | **失效**：Hover 高亮与 Selected 高亮在静态单帧中视觉完全相同；部分极简风复选框打勾细线在缩放后仅 2–3px 易丢失；多选列表中不存在“唯一异常值”。 |
| **Loading / Busy** (`state?=busy`) | 控件内部出现圆形旋转弧（单帧难判，双帧局部循环像素差分易判）。 | 连续 `200ms` 间隔局部周期变化 | 动图、广告、播放进度条、闪烁通知红点会产生假阳性。 |

> **关键工程技巧——同组相对归一化（Intra-Group Relative Comparison）**：
> 单独看一个按钮的像素，极难判断它是“暗色主题正常灰按钮”还是“浅色主题禁用按钮”。但在**空间伪树构建完成后**，把同一容器/同一行（如弹窗底部的 `Cancel` + `Export` 按钮，或侧边栏 6 个导航 Tab）做**组内对比度与色差比较**，能显著提高 `selected`（唯一高亮行）和 `dimmed`（显著低于同组基准）的区分度。即便如此，依然无法解决“自定义颜色代表禁用”的本质歧义。

### 3.2 时序差分与主动探针（Hover Probing & Post-Action Diff）

在纯黑盒表面上，**时序交互证据（Temporal Evidence）远比静态单帧外观可靠**：

1. **轻量主动悬停探针（Active Hover Probing，可选非破坏动作）**：
   - Material Design 3 与主流桌面规范明确指出：**禁用控件在悬停时不发生 hover 样式变化**[^m3-states]。
   - 当 MLLM 对一个 `state?=dimmed` 控件拿不准时，可执行一次非破坏性 `hover` 并对比悬停前与悬停后 `120–150ms` 目标 ROI（向外扩 `16px` 以捕获 Tooltip）的像素变化（`DSSIM` / 局部 `L1` 差分）及 OS 光标形状变化（例如从箭头变为手型/工字型）：
     - 若局部背景/边框变色、浮现 Tooltip 或光标切换 → 强证据支持 `hover_responsive=true`（大概率可交互）；
     - 若完全无变化 → 仍不能 100% 断言禁用（某些 Web/Canvas 按钮不写 `:hover` 样式），但可大幅降低盲目点击风险。
2. **动作后确定性像素/OCR 差分验证（Post-Action Delta Verification）**：
   - 在每一次针对 `fN:vM` 视觉句柄的点击或输入前后，由 `rwi-agent` 自动截取前帧与后帧（经过短暂 settle 延迟如 `150–300ms`），计算：
     - 目标 ROI 像素变化率（`local_delta_pct`）与多尺度结构差异（`dssim`）；
     - 全局脏矩形面积占比（`global_dirty_pct`）；
     - 脏矩形局部重跑极速 OCR，生成文本增量（如 `dialog "Confirm Export" disappeared`, `text "Saved" appeared`）。
   - 该增量直接附着在动作回执中返回给 MLLM，真正落实 `ADR 0002` **“输入已发出 ≠ 目标已达成（`goal_verified: false`）”** 的核心安全铁律。

### 3.3 ADR 0002 证据分级铁律：视觉状态恒为 `inferred`

必须在架构契约与单元测试中写死三条红线：
1. **严格命名隔离**：原生 L1/L2 属性使用 `disabled` / `focused` / `checked`；视觉推测状态**强制使用带不确定语义的命名**（协议 JSON 中置于 `visual_inferred_states: [{state: "dimmed", confidence: 0.79, method: "wcag_contrast_relative"}]`，`rwi-text-v1` 中渲染为 `state?=dimmed(0.79)`），绝不写入原生 `enabled: bool` 字段。
2. **不得充当 Fail-Closed 硬门槛**：`rwi-agent` **不得**仅因视觉启发式判定某按钮为 `dimmed` 就拒绝执行用户/MLLM 的点击（防止非标准紫色/暗黑按钮被永久误杀），也**不得**仅凭视觉状态绕过窗口租约、前景归属、UIPI 或代际校验。
3. **强制后验证标记**：所有基于 `fN:vM` 的输入回执必须携带 `evidence=derived` 与 `post_verify=required`（或附带自动采样的 `visual_delta` 摘要）。

---

## 4. 动态视频与游戏流量化（30–60fps → 紧凑语义对象与事件增量）

### 4.1 前沿实时 Game Agent 的延迟教训与双速共识

2024–2026 年的实时游戏与通用视频智能体研究给出了极其一致的工程结论：**云端大 MLLM 绝对无法直接消费 30–60fps 原始视频流，必须构建“高频本地轻量感知/追踪（System 1）+ 低频关键帧语义规划（System 2）”的双速架构**：

- **`VideoGameBench`（Princeton, `arXiv:2505.18134`, 2025–2026）**[^vgbench-arxiv]：在 10 款经典游戏（Doom II、Quake、Warcraft II、Zelda 等）上实测，**在实时不暂停模式下，顶级前沿模型 Gemini 2.5 Pro 仅完成 `0.48%`、GPT-4o 仅 `0.09%`、Claude 3.7 Sonnet `0%`**；即便改为每步暂停等待模型思考的 Lite 模式也仅 `1.6%`。论文明确指出：**推理延迟（秒级 RTT）是实时视觉交互的首要瓶颈**。
- **`CRADLE`（BAAI / NTU, ICML 2025, `arXiv:2403.03186`）**[^cradle-icml25]：首次用纯截图 + 键鼠控制完成 AAA 大作《荒野大镖客 2》（RDR2）小时级主线任务，但在论文第 25 页坦承：由于云端 LMM 两次动作间隔可达近一分钟，**必须强制暂停游戏进程等待响应**，无法原生应对不可暂停的实时画面。
- **`NitroGen`（NVIDIA / Stanford / Caltech, CVPR 2026, `arXiv:2601.02427`）**[^nitrogen-cvpr26][^nitrogen-hf]：在 40,000 小时 / 1,000+ 款游戏视频上训练出 `493M` 参数 `SigLIP2 + DiT` 视觉-动作模型（256×256 RGB → 手柄动作块），其官方 README 精准界定了其定位——**“它是快速反应的 System-1 感官模型，只看当前帧，不具备长视野规划或跨任务推理能力”**。
- **`SIMA 2`（Google DeepMind, `arXiv:2512.04797`, 2025-12）与 `Gamer`（miHoYo, `arXiv:2611.18397`, 2026-11）**[^sima2-arxiv][^gamer-arxiv]：均明确分离了实时感知流与高层规划记忆（`SIMA 2` 结合 Gemini 2.5 Pro + Flash-Lite；`Gamer` 设计了 `Streaming-vLLM` 应对连续到达的视觉帧，面向 `StreamingBench` / `OVO-Bench` 实时理解评估）。

### 4.2 RWI 四级流式量化管线（对齐 ADR 0008 §D7 连续帧池）

`ADR 0008 §D7` 已规划将 RWI Live 预览与高频观察统一收敛至 **macOS `SCStream` / Windows WGC `FrameArrived` 连续帧池**（`1-slot drop-oldest`，告别逐帧 PNG 重编）。面向 Tier 4 动态视频/游戏流，可在该连续帧池之上叠加四级零拷贝量化管线，将 `30–60 fps` 原始帧流压缩为低带宽、低 Token 的结构化事件增量：

```text
  [30–60 fps 原生捕获流]
   macOS: ScreenCaptureKit (IOSurface + SCStreamFrameInfo.dirtyRects)
   Windows: DXGI Desktop Duplication (GetFrameMoveRects + GetFrameDirtyRects) / WGC
        │
        ▼  Level 0: 硬件级脏矩形与移动块过滤 (< 0.2 ms, 零像素扫描)
        │   • 空 dirtyRects → 直接丢弃静止帧（0 CPU/GPU 开销）
        │   • MoveRects → 直接识别滚屏/窗口平移，更新既有对象坐标偏移而无需重跑检测！
        │   • DirtyRects → 合并为 1–4 个紧致变化 ROI
        ▼  Level 1: 毫秒级关键帧门控 (< 1–3 ms, Rust 原生)
        │   • dHash/pHash (`image_hasher`, 64-bit 汉明距离) 过滤微小闪烁/视频压缩噪点
        │   • 多尺度 DSSIM (`dssim`, L*a*b* 感知差异) + `scenesdetect` 判定场景切换 (SCENE_CUT)
        │   • 仅当“显著变化稳定窗口”或“周期心跳”满足时放行关键帧进入环形缓冲 (Ring Buffer)
        ▼  Level 2: 增量局部感知 + 亚毫秒跨帧多目标跟踪 (< 1 ms 跟踪 + 20–50 ms ROI 检测)
        │   • 仅对 Dirty ROI 跑轻量检测器 + 原生 OCR（未变动区域复用上一帧伪树节点）
        │   • Rust `ByteTrack` / `OC-SORT` (`trackforge` / `jamtrack-rs`, 实测 < 1 ms/帧)
        │     分配跨帧稳定 `track_id` + Kalman 速度向量 (vx, vy)，容忍短暂遮挡与低分抖动
        ▼  Level 3: 结构化语义事件增量流 (Delta Quantization -> rwi-text-v1)
            • 向云端 MLLM 吐出紧凑事件时间线 + 1 张最新轻标注关键帧（必要时附带 2–3 帧关键变化缩略图）
```

**核心技术原语与实测依据**：
1. **OS 硬件级脏矩形与移动块（零额外算力）**：
   - **macOS**：`ScreenCaptureKit` 在每个 `CMSampleBuffer` 附件字典中原生提供 `SCStreamFrameInfo.dirtyRects`（重绘与移动区域的矩形并集），并配合 `IOSurface` 实现零拷贝访问[^sck-dirty][^wwdc22-sck]。
   - **Windows**：`IDXGIOutputDuplication` 同时提供 `GetFrameMoveRects`（源点 + 目标矩形，非拉伸平移）与 `GetFrameDirtyRects`（非重叠更新矩形）[^dxgi-dup][^dxgi-dirty][^dxgi-move]；微软规范要求**先处理 MoveRects 再处理 DirtyRects**，Rust 已有成熟封装如 `dxgi-capture-rs`[^dxgi-rs]。对于滚动网页、拖动窗口或 2D 卷轴画面，`MoveRects` 可直接揭示像素整体位移方向与距离，无需昂贵的稠密光流计算！
2. **Rust 亚毫秒关键帧与场景门控**：
   - `image_hasher`（Rust 原生 `dHash`/`pHash`）[^image-hasher]、`dssim`（Rust 原生多尺度 L*a*b* SSIM，无 OpenCV 依赖）[^dssim-rs] 及 `scenesdetect`（Sans-I/O 纯 Rust 帧流切分与关键帧择优状态机，支持 YUV 直方图、pHash、HSV+Canny 内容变化检测）[^scenesdetect-rs]，均可在单帧 `1–3 ms` 内完成关键帧筛选。
3. **Rust 亚毫秒多目标跟踪（`ByteTrack` / `OC-SORT`）**：
   - `ByteTrack`（ECCV 2022）通过两阶段关联（高置信度优先匹配 + 低置信度二次召回），可在 UI 动画淡入淡出或游戏角色短暂遮挡时保持稳定 ID[^bytetrack-eccv]。
   - Rust 原生实现（如 `trackforge`、`jamtrack-rs`、`ioutrack_rs`、`edgefirst-tracker`）实测单帧跟踪耗时 **`< 1 ms`**（`ioutrack_rs` 实测 Rust ByteTrack **`0.71 ms/帧`**，比 Python Ultralytics ByteTrack `2.21 ms` 快 3 倍以上）[^trackforge][^ioutrack-rs]。
4. **结构化事件流输出示例（压缩 5 秒 30fps = 150 帧至 ~120 Tokens）**：

```text
StreamDelta w1 (t=12.40s..17.40s · 150 raw frames -> 3 keyframes · scene_cuts=1):
- t=12.90s ~SCROLL_UP dy=-240px (via dxgi_move_rect)
- t=14.15s +APPEARED inferred:modal "Connection Lost" [track=trk_12 @(720,450)]
- t=14.15s +APPEARED inferred:button "Reconnect" [track=trk_13 @(720,520) ref=f9:v4]
- t=16.80s ~MOVED trk_07 (inferred:entity @(310,420)->(495,418) v=(+71,-1)px/s)
- t=17.40s ~TEXT_CHANGED trk_03 "HP: 85%" -> "HP: 62%"
[rwi] stream=s1 frame=f9 keyframes_buffered=3 evidence=derived(L3+L4_stream)
```

---

## 5. 诚实的工程现实检验、跨平台硬件预算与风险矩阵

### 5.1 六大硬物理极限与工程陷阱

在决定立项投入前，必须直面本地视觉预感知的 6 项硬边界，**切忌把本地视觉当成“万能银弹”**：

1. **极小与低对比度元素漏检（Resolution Wall）**：
   - Apple Vision 在 `7px` 小字上实测 **`100%` 漏检**[^filens-bench]；高分辨率（4K）专业软件（CAD/IDE/创意工具）里 `16×16px` 纯图标，即使 `UI-TARS-7B` 单次直出图标准确率也仅 `16.2%`、`GTA1-7B` 仅 `25.2%`、`Indeed-UI-8B` 提升至 `56.8%`[^jedi-neurips25][^ui-ins-iclr26][^abr-ssp]。
   - **唯一可靠解法**：**两阶段 Coarse-to-Fine 局部放大重扫（Zoom-In）**——第 1 步在全屏伪树/预览图上定位所属区域（如 `region:toolbar`），第 2 步以原始原生分辨率（1:1 物理像素）裁剪该区域 `400×200` 放大重跑 OCR/检测/Grounder。论文 `ScreenSeekeR` 证明仅靠多轮聚焦即可将同一模型在 ScreenSpot-Pro 上暴涨 `+29.2 pp`（`18.9% → 48.1%`）[^abr-ssp]，且 Apple Vision 在 `400×150` ROI 上的延迟反而降至 `38.4 ms`[^qiita-ane]。
2. **遮挡、离屏与安全桌面物理盲区（Occlusion Blindness）**：
   - 任何视觉层都无法看到滚动条下方未渲染的内容、被折叠的菜单、被系统弹窗遮挡的窗口，或受 `FLAG_SECURE` / `WDA_EXCLUDEFROMCAPTURE` / UAC 安全桌面保护的黑屏区域。RWI 必须延续 `ADR 0002 / 0008` 的诚实汇报原则——不可见即报 `surface_unavailable_or_stale` 或 `capture_protected`，绝不猜测离屏坐标。
3. **跨屏 DPI / Retina / 远程桌面黑边（Letterbox）导致的系统性坐标漂移**：
   - 在 Tier H（Mac 控 RDP/VM 窗口）场景下，宿主机不知道客体内部缩放比例与窗口内黑边宽度，任何直接将视觉框映射到桌面指针的操作都必须经过 `rwi-imaging::ViewMapping` 严格换算并保留 `assurance=derived`；同时 4-bit 量化对小目标的坐标精度损失达 `5–8 pp`[^m5-11models]，因此**本地检测器权重优选 FP16/W8A16，不轻易下压至 4-bit**。
4. **OS 原生 API 的隐藏坑点（RWI 实机已踩坑）**：
   - macOS 27 `VNRecognizeTextRequest` `.accurate` 冷启动高达 **`44.1 s`** 且存在 E5RT 永久返回 0 块/死锁回归[^adr0008][^macshot-439]；
   - Windows `Windows.Media.Ocr` 默认可能缺失中文语言包[^adr0008]；
   - ONNX Runtime 在 Windows DirectML 下若模型 opset > 20 或动态尺寸变化（如逐行变宽 OCR 识别），会静默退回 CPU 甚至比纯 CPU 更慢（`oneocr-onnx` 实测未固定宽度的 CUDA 调用反而慢 `2.4×`）[^oneocr-onnx][^d3d12-ort]。
5. **Rust 产品打包体积与内存常驻预算**：
   - 将 ONNX Runtime 静态编入 `rwi-agent` 会使 Windows 二进制直接增加 **`30.3 MB`（DirectML）至 `66.8 MB`（CUDA+DirectML）**[^ort-luxforge]；若再常驻 2B–4B VLM（`2.8–6.1 GB` 内存），会严重冲击普通 16 GB 笔记本的日常多任务体验。因此必须坚持：**默认核心零 ML 体积膨胀；ONNX 走 `load-dynamic` + 按需加载 + 空闲卸载（Idle Unload，如 120s 无 L3 调用释放 Session）；VLM 走独立可选 Sidecar**。
6. **许可证与安全合规红线**：
   - RWI 源码为 `GPL-3.0-only`[^adr0008]；OmniParser 旧 `icon_detect`（YOLOv8）为 **AGPL-3.0**，Surya 为 GPL，Windows `OneOCR` 为微软加密专有模型——**一律排除**。仅选用 **MIT**（`icon_detect_v3`、`Florence-2`）或 **Apache-2.0**（`ScreenParser`、`ScreenVLM`、`RT-DETRv2`、`RapidOCR/PP-OCR`、`UI-Venus-1.5-2B`、`Qwen3-VL`）权重，且经 `ADR 0006` 签名校验作为独立数据包分发。

---

### 5.2 跨平台延迟与内存预算表（Apple Silicon vs Windows x64/ARM64）

> 下表区分**已验证一手实测值（标 `[实测]`）**与**基于分量实测的组合目标预算（标 `[目标预算]`）**，遵守 `AGENTS.md` 严禁凭语言推断性能之规范；最终落地前须在 `mac-host`、`win11-vm`（ARM64）及 `win-phys-x64` 上实跑基准校验。

| 阶段 / 管线组合 | Apple Silicon (M1–M5, 统一内存) | Windows x64 (有 DX12 GPU / DirectML) | Windows x64 / ARM64 (纯 CPU 无独显) | 额外磁盘体积 | 峰值内存预算 (RSS) |
|---|---|---|---|---:|---:|
| **Stage 0**：OS 原生 OCR + 纯 Rust 经典 CV 聚类 + 脏矩形/dHash + SoM 渲染 | 热 **`45–95 ms`**（`.fast` 87ms `[实测]` / ROI 38ms `[实测]`）；冷 ~230ms | 热 **`10–30 ms`**（WinRT OCR 5–17ms `[实测]` + CV）；冷 ~50ms | 热 **`10–40 ms`**（WinRT OCR `[实测]`）；若启用 RapidOCR CPU 则 `200–600ms` | **`0 MB`**（仅代码） | **`< 60 MB`**（瞬时缓冲） |
| **Stage 1（推荐主路径）**：OS OCR + `icon_detect_v3` / `RT-DETRv2` (ONNX FP16/W8) + 空间伪树（**无 Florence-2**） | **`80–140 ms`** `[目标预算]`（CoreML ANE 检测 `24ms` `[实测]` + OCR 并行 `~87ms`） | **`40–100 ms`** `[目标预算]`（DirectML YOLO `4–20ms` `[实测]` + WinRT OCR `5–17ms`） | **`150–450 ms`** `[目标预算]`（ONNX CPU `YOLO11n 33ms` / `RT-DETR-R18 188ms` `[实测]`） | **`~25–90 MB`**（ORT dylib + 检测权重，按需下载） | **`200–450 MB`**（空闲 120s 自动卸载归零） |
| **Stage 1+（可选图标描述）**：上述 + 按需局部 Florence-2（仅对 N≤8 无字图标） | `450–750 ms`（CoreML GPU `B=4..8` `293–568ms` `[实测]`） | `350–800 ms`（视 GPU） | `2.0–4.5 s`（不推荐纯 CPU 开启） | `+250–500 MB` | `700–1,400 MB` |
| **Stage 2（可选本地 Sidecar）**：`UI-Venus-1.5-2B` (int4/int8) 或 `ScreenVLM` (316M 4-bit) 按需 Zoom-In 精定位 | `UI-Venus-2B`: **`0.74–0.80 s`** (`4.4–5.9 GB` `[实测]`)；`ScreenVLM`: **`~1.7 s`** (`1.2 GB` `[实测]`) | `0.5–1.5 s`（RTX 3060/4070+ GGUF Q4/Q8） | `5–15 s`（**不推荐无 GPU 机器启用**） | `0.3–2.2 GB`（用户显式拉取） | `1.2–5.9 GB`（独立 Sidecar 进程） |
| **动态流 System-1 跟踪层**：硬件脏矩形 + dHash/DSSIM + Rust `ByteTrack`（不含重跑检测） | **`< 3 ms/帧`**（可轻松支撑 30–60fps 门控） | **`< 3 ms/帧`**（DXGI Move/Dirty + Rust ByteTrack `0.71ms` `[实测]`） | **`< 5 ms/帧`** | **`< 1 MB`** | **`< 40 MB`**（含 3–5 帧环形缓冲） |

---

### 5.3 风险矩阵与 Fail-Closed 缓解策略

| 编号 | 风险项 | 严重度 | 根因分析 | 确定性缓解与 Fail-Closed 守卫 |
|---|---|---|---|---|
| **R-1** | **视觉伪树冒充原生权威导致误操作高危按钮** | **P0** | MLLM 把 OCR 错字或误检框当作 OS 确认的控件直接盲点 | 强制句柄隔离（`fN:vM` vs `fN:eM`）、`role="inferred:*"`、`assurance="derived"`；禁止执行语义动作；动作后强制局部像素/OCR 差分回报；遵守现有一切租约/不可重放账本。 |
| **R-2** | **macOS 27 `VNRecognizeTextRequest` `.accurate` 挂死 44s / 永久空结果** | **P0** | Apple OS 侧 E5RT 回归（FB25403069）与 RWI 2026-12-11 实测确认 | 默认使用 `.fast`；任何 OCR 请求包裹独立 Worker 线程与硬超时（如 `3s`），超时/0 块自动熔断并降级；异步后台预热 `.accurate` 或在 macOS 15+ 验证新 `RecognizeTextRequest` 桥接。 |
| **R-3** | **屏幕像素文本触发间接提示词注入** | **P0** | 远控桌面/恶意网页像素文字经 OCR 进入 `rwi-text-v1` 伪造 `[rwi]` 尾注 | 100% 复用 `escape_ui_text` 单行化转义与 ```` ```visual-tree (untrusted-visual-inferred) ``` ```` 数据围栏；`ALERT:` 与 `[rwi]` 尾注只由 Rust 强类型字段生成。 |
| **R-4** | **4K / 高分屏小图标漏检与点偏** | **P1** | 单次 `640px` 缩放会抹平 `16px` 图标特征；4-bit 量化再掉 5–8 pp | 支持 **`zoom_roi` 两阶段局部 1:1 物理像素重扫**（选定区域后原生分辨率裁切重跑 OCR/检测）；检测器固定使用 FP16/W8A16，不降 4-bit。 |
| **R-5** | **Windows 原生 OCR 缺中文语言包静默漏识** | **P1** | Win11 精简/英文版未预装 `zh-Hans` OCR 包 | `rwi-helper doctor` 与能力声明如实暴露 `ocr_languages: [...]`；若检测到用户环境为中文/请求中文但缺系统包，明确提示安装系统包或启用可选 `RapidOCR` ONNX 后端，不静默假装识别成功。 |
| **R-6** | **ONNX Runtime 体积膨胀与 DirectML 静默退回 CPU** | **P1** | 静态链入 ORT 增重 30–67MB；动态 shape / Opset > 20 触发静默 CPU 回退 | Cargo 可选 feature `vision-onnx` + `ort/load-dynamic`；所有导出 ONNX 强制锁定 `Opset <= 20` 与固定静态维度（如 `640×640`）；启动自检日志记录真实 EP 与单次耗时，防止静默退化。 |
| **R-7** | **许可证污染（AGPL / 专有模型）** | **P1** | 误引入 YOLOv8 (`icon_detect` AGPL-3.0) 或微软 `oneocr.onemodel` | CI/发布清单强制白名单校验权重哈希与许可证（仅限 MIT / Apache-2.0 / BSD），拒绝 AGPL 与未授权专有文件；模型经 `ADR 0006` 独立签名包下发。 |
| **R-8** | **跨目标/跨帧视觉缓存串线** | **P1** | 仅按图像哈希缓存导致不同窗口或缩放代际复用过期坐标 | 严格落实 `ADR 0008 §6.2` 复合缓存键 `(target_id, window_generation, display_generation, roi_rect, image_sha256, model_id)`，返回前强制覆写当次 `observation_ref` 与 `frame_generation`。 |

---

## 6. 分阶段架构演进路线图（Stage 0 → Stage 1 → Stage 2）

为避免过度设计并最大化单位工程 ROI，建议将 Tier 4 视觉预感知与动态流量化拆为三个可独立验收、可独立回滚的演进阶段：

### Stage 0：零模型下载、极速 `<30–90ms` 原生视觉基础层（vNext+ 首批首选）
- **核心交付**：
  1. **跨平台 OS 原生 OCR 适配**：macOS `objc2-vision`（默认 `.fast` + 硬超时/熔断守卫 + ROI 裁剪）与 Windows `windows::Media::Ocr`（诚实回报 `AvailableRecognizerLanguages`）；
  2. **纯 Rust 经典 CV 轻量几何聚类 + 浅层区域伪树器**：按 `Header / Sidebar / Main / Modal / Footer` 分区与同行聚组，把 OCR 文本与明显边界框转化为 `rwi-text-v1` 的 ```` ```visual-tree ``` ```` 与 `fN:vM` 句柄；
  3. **零屏幕污染 SoM 轻标注预览图**：`rwi-imaging` 在 `1280px JPEG q68` 副本上绘制避让角标编号；
  4. **动作后 ROI 像素/OCR 差分验证**：为所有 `fN:vM` 点击/输入提供 `local_delta_pct` + `dssim` + 文本变更回执；
  5. **L2 覆盖率门控（`ADR 0008 §5.1`）**：仅对 `unexplained_roi_area >= 35%` 或空 Canvas / Tier H 宿主窗口按需触发。
- **价值与代价**：**零模型下载、零二进制体积暴增、离线 100% 隐私**，立即可覆盖 RDP/VNC 远程桌面、WeChat 空 UIA 树文字列表、Canvas 标签图表 **65%–75%** 的高频交互。
- **验收门禁**：在 macOS / Win11 VM / Win x64 上实测热态 OCR+聚类 `<100ms`；离线单测覆盖 `fN:vM` 句柄代际拒止、防注入转义、复合缓存防串线、零屏幕 overlay 绘制。

### Stage 1：可选 `vision-onnx` 轻量控件检测 + 完整空间伪树 + Zoom-In（vNext+ 主力版）
- **核心交付**：
  1. **动态加载 ONNX 推理后端**：在 `rwi-agent` 引入可选 feature `vision-onnx`（`ort` + `load-dynamic` + CoreML EP / DirectML EP + 120s 空闲卸载）；
  2. **许可证干净的 UI 检测权重热更新（`ADR 0006`）**：默认下发 **MIT `icon_detect_v3`（YOLOv9-E）**，并同步评估 **Apache-2.0 `ScreenParser`（YOLO11-L 55 类）/ `RT-DETRv2`**（以及面向 Linux / Win 缺中文包场景的可选 **Apache-2.0 `RapidOCR` PP-OCRv5**）；
  3. **UFO² 式 L2+L3 混合融合 & 完整 3 层空间包含伪树**：解决无字图标（齿轮、加号、关闭、侧栏工具图标）的检测与定位；**默认不运行 Florence-2**，由轻标注预览图交给云端 MLLM 直接识别；
  4. **同组相对 WCAG/HSV 视觉状态启发式（`state?=dimmed` / `selected`）+ 非破坏性 Hover 探针**；
  5. **`zoom_roi` 两阶段局部 1:1 放大重扫原语**：专门攻克 4K 专业软件、IDE 与密集工具栏的小目标漏检。
- **价值与代价**：端到端全屏预感知控制在 **`80–140 ms`**（Apple Silicon / Win DX12 GPU），补齐全部无文字图标与复杂自绘控件。

### Stage 2：可选本地 Tiny VLM Sidecar + 动态视频/游戏流量化跟踪器（Game Stream 并行线）
- **核心交付**：
  1. **标准化本地 `VisualGrounder` Trait 与可选 Sidecar 协议**：对接用户显式启用的本地 `llama-server` / `mlx-vlm`（推荐模型：**Apache-2.0 `UI-Venus-1.5-2B`** 用于高难单点精定位，或 **Apache-2.0 `ScreenVLM 316M`** 用于纯文本免传图整屏解析），故障/OOM 100% 进程隔离；
  2. **四级动态流量化管线**：接入 `ADR 0008 §D7` `SCStream`（`dirtyRects`）与 `DXGI`（`GetFrameMoveRects` + `GetFrameDirtyRects`）连续帧池，串联 `image_hasher` + `dssim` + `scenesdetect` 关键帧门控与纯 Rust `ByteTrack`（`<1ms/帧`）多目标跟踪；
  3. **结构化流增量工具（`observe_stream_delta`）**：输出 `+APPEARED` / `-DISAPPEARED` / `~MOVED` / `~TEXT_CHANGED` / `SCENE_CUT` 紧凑事件时间线 + 环形关键帧回溯索引，服务实时游戏、动画调试与远程视频流监控。

---

## 7. 一手参考文献与实证出处索引

### RWI 仓库内部架构与实测基线（只读核实）
- [^adr0002] RWI `ADR 0002`：无自有 UI 的多端控制基础设施架构基线，`docs/adr/0002-headless-control-infrastructure-review.md`
- [^adr0008] RWI `ADR 0008`：虚拟机和模拟器目标分级，以及 UIA 到纯 GUI 之间的感知中间层（含 2026-12-11 macOS 27.3 Vision OCR & Win11 VM `Windows.Media.Ocr` 实机基准数据），`docs/adr/0008-vm-emulator-targets-and-perception-middle-layer.md` 及 `docs/design/2026-12-10-perception-middle-layer-and-vm-targets.md`
- [^rwi-text-v1] RWI 研究报告 `RWI-RESEARCH-20261213-001`：`rwi-text-v1` AI 友好操控数据格式调研，`work/governance/research/AI-FRIENDLY-RWI-FORMAT-RESEARCH-20261213.md`

### 屏幕视觉解析器与 2025–2026 GUI Grounding 模型
- [^omniparser-blog] Microsoft Research (2025-02-12), *OmniParser V2: Turning Any LLM into a Computer Use Agent*: https://www.microsoft.com/en-us/research/articles/omniparser-v2-turning-any-llm-into-a-computer-use-agent
- [^omniparser-hf] HuggingFace `microsoft/OmniParser-v2.0`（含 MIT 许可 `icon_detect_v3` YOLOv9-E 发布说明与 A100/4090 延迟数据）: https://huggingface.co/microsoft/OmniParser-v2.0
- [^omniparser-arxiv] Y. Lu et al. (2024), *OmniParser for Pure Vision Based GUI Agent*, `arXiv:2408.00203`: https://arxiv.org/html/2408.00203v1
- [^omniparser-replicate] Replicate `microsoft/omniparser-v2` T4 运行时实测: https://replicate.com/microsoft/omniparser-v2
- [^omni-coreml] HuggingFace `1of2/omniparser-v2-coreml-w8`（Apple M4 Max Core ML W8A16 ANE vs Metal GPU vs PyTorch MPS 完整分项基准）: https://huggingface.co/1of2/omniparser-v2-coreml-w8
- [^brasspage-omni] Brasspage (2026-11-27), *OmniParser v2 tested: 20 app screenshots on a Mac CPU*（`do_resize=False` 45.5s→4.1s 实测与许可拆解）: https://brasspage.com/omniparser
- [^omniparser-macos] GitHub `muratangin187/omniparser-macos`（M4 Pro MPS Worker 实测）: https://github.com/muratangin187/omniparser-macos
- [^screenparse-arxiv] A. S. Gurbuz et al. (IBM Research Zurich & ETH Zurich, ICML 2026), *ScreenParse: Moving Beyond Sparse Grounding with Complete Screen Parsing Supervision*, `arXiv:2602.14276`: https://arxiv.org/abs/2602.14276
- [^screenparse-site] ScreenParse Project Page（ScreenVLM 316M / ScreenTag / PageIoU 对比）: https://saidgurbuz.github.io/screenparse/
- [^screenparse-hf-ds] HuggingFace `docling-project/screenparse` (v2 1.44M 截图数据集): https://huggingface.co/datasets/docling-project/screenparse
- [^screenvlm-hf] HuggingFace `docling-project/ScreenVLM` (Apache-2.0): https://huggingface.co/docling-project/ScreenVLM
- [^screenvlm-mlx] HuggingFace `olragon/ScreenVLM-MLX-4bit`（Apple M4 MLX 4-bit 实测 288MB / 1.1–1.2GB / 432–462 tok/s）: https://huggingface.co/olragon/ScreenVLM-MLX-4bit
- [^screenparser-onnx] HuggingFace `christianengel/ScreenParser-ONNX`（YOLO11-L 55 类纯 ONNX Runtime 实测）: https://huggingface.co/christianengel/ScreenParser-ONNX
- [^jedi-neurips25] NeurIPS 2025 Datasets & Benchmarks, *Scaling Computer-Use Grounding via User Interface Decomposition and Synthesis* (Jedi / ShowUI / Aria-UI / OS-Atlas / UGround / UI-TARS 表): https://proceedings.neurips.cc/paper_files/paper/2025/file/22c868099177ee278eb7baccec649f35-Paper-Datasets_and_Benchmarks_Track.pdf
- [^abr-ssp] ScreenSpot-Pro 原论文 (`arXiv:2504.07981`) 及 2026 年底 101 模型榜单汇总: https://github.com/H20Zhang/Agent-Benchmark-Radar/blob/main/benchmarks/screenspot-pro.en.md
- [^ui-ins-iclr26] ICLR 2026, *UI-Ins: Enhancing GUI Grounding with Multi-Perspective Instruction-as-Reasoning*: https://proceedings.iclr.cc/paper_files/paper/2026/file/5965f3a748a8d41415db2bfa44635cc3-Paper-Conference.pdf
- [^gta1-iclr26] Y. Yang et al. (Salesforce, ICLR 2026), *GTA1: GUI Test-time Scaling Agent*, `arXiv:2507.05791`: https://arxiv.org/html/2507.05791v4
- [^uivenus-arxiv] Ant Group Venus Team (2026-02), *UI-Venus-1.5 Technical Report*, `arXiv:2602.09082`: https://arxiv.org/html/2602.09082
- [^vista-arxiv] VISTA (2026-06), *View-Consistent Self-Verified Training for GUI Grounding*, `arXiv:2606.14579`: https://arxiv.org/html/2606.14579
- [^uitars-gh] ByteDance `UI-TARS` 官方仓库与 ScreenSpot-Pro 规模对照: https://github.com/bytedance/ui-tars
- [^arsenal-venus] Arsenal `UI-Venus-1.5-2B` Apple M5 Max int4/int8/fp16 实测: https://github.com/TobyNoSkillSon/Arsenal/blob/main/models/ui-venus-1.5-2b/README.md
- [^venus-selfhost] SelfHost Directory `UI-Venus-1.5-2B` 显存/量化参考: https://selfhost.directory/models/inclusionai/ui-venus-1.5-2b
- [^venus-gguf] HuggingFace `noctrex/UI-Venus-1.5-2B-GGUF` 量化大小: https://huggingface.co/noctrex/UI-Venus-1.5-2B-GGUF
- [^m5-11models] Substack (2026-09-21), *I Pointed 11 Open-Source Models at a Real macOS Screen on an M5*（含 8-bit vs 4-bit 精度损失实测）: https://talkaiwith.substack.com/p/i-pointed-11-open-source-models-at
- [^mlx-4806] `ml-explore/mlx#4806`（VLM Prefill 占比 78–96% 实测 profile）: https://github.com/ml-explore/mlx/issues/4806
- [^mlxcel-m5] `lablup/mlxcel` Apple Silicon Rust MLX VLM 基准: https://github.com/lablup/mlxcel/blob/main/docs/benchmark_results/model_tests_m5max.md
- [^eacl2026-grounders] EACL 2026 Findings, *Do GUI Grounders Truly Understand UI Elements?*: https://aclanthology.org/2026.findings-eacl.144.pdf

### OS 原生 OCR、经典 CV、轻量检测与 Rust 推理栈
- [^filens-bench] `orca-zhang/filens`（2026-10-30 Apple M4 Pro Apple Vision vs RapidOCR 13 样本热/冷态及 7px 极小字实测）: https://github.com/orca-zhang/filens/blob/main/docs/macos-ocr-benchmark.zh-CN.md
- [^macshot-439] `sw33tLie/macshot#439`（2026-09-30 macOS 27 Golden Gate `VNRecognizeTextRequest` Revision 3 `.accurate` E5RT 挂起与 0 块返回回归实证）: https://github.com/sw33tLie/macshot/issues/439
- [^qiita-ane] Apple Silicon ANE + Vision ROI 延迟实测（4K 165ms / FHD 95ms / ROI `400×150` 38.4ms）: https://qiita.com/dayu510/items/31dcbfeef16784848c12
- [^apple-rect] Apple Developer Documentation, `VNDetectRectanglesRequest` & `VNRecognizeTextRequest`: https://developer.apple.com/documentation/vision/vndetectrectanglesrequest
- [^meowcal-ocr] `PeterShanxin/Meowcal-Sub`（2026-11-05 Win11 ARM64 `Windows.Media.Ocr` vs PP-OCRv5/v6 ONNX 实测）: https://github.com/PeterShanxin/Meowcal-Sub/blob/main/docs/plans/2026-11-05-ocr-stability-experiment.md
- [^win-ocr-4way] 4 款免费 OCR 引擎（RapidOCR / PaddleOCR / Tesseract / Windows.Media.Ocr）同图测速: https://note.com/mute_quince5942/n/n8bd0581a66fe
- [^winlauncher-ocr] WinLauncher (Tauri/Rust) `Windows.Media.Ocr` 实测极限复盘: https://zenn.dev/hidecode365/articles/d0c4b5cd57ccc5
- [^oneocr-onnx] GitHub `oneocr/onnx`（Windows 11 OneOCR 架构、加密模型版权界限及未批处理 CUDA 倒退实测）: https://github.com/oneocr/onnx
- [^csharp-dml] C# 4 路 OCR 实测（PP-OCRv5 检测 CPU `48.9ms` vs DirectML GPU `13.1ms`）: https://adityamangal98.medium.com/i-tested-4-ways-to-ocr-images-in-c-one-took-just-41-ms-913782bb5e32
- [^polyreid-rapidocr] PolyReID (2026-08-11), *RapidOCR + ONNX Runtime in Production*（PP-OCRv4 15.8MB / 76ms 及生产限流架构）: https://polyreid.com/blog/en/rapidocr-onnx-runtime-production
- [^uied-fse] M. Xie et al. (ESEC/FSE 2020), *UIED: a hybrid tool for GUI element detection*, `arXiv:2008.05132` / `MulongXie/UIED`: https://github.com/MulongXie/UIED
- [^gestalt-ui] *Psychologically-Inspired, Unsupervised Inference of Perceptual Groups of GUI Widgets from GUI Images*, `arXiv:2206.10352`: https://arxiv.org/html/2206.10352v2
- [^ultra-rust] `ultralytics/inference`（Rust `ort` YOLO26n CoreML FP16 `2.1ms` vs CPU `18.3ms`）: https://github.com/ultralytics/inference
- [^d3d12-ort] `hash1018/media-pp`（Rust `ort` DirectML FP16 YOLO11n `3.9ms` vs CPU `33ms` 及 Opset ≤ 20 约束）: https://github.com/hash1018/media-pp/blob/main/docs/d3d12-inference.md
- [^rtdetr-cvpr] Y. Zhao et al. (CVPR 2024), *DETRs Beat YOLOs on Real-time Object Detection* (RT-DETR / RT-DETRv2): https://github.com/lyuwenyu/RT-DETR
- [^rtdetr-bench] ModelsThatRun (2026-11), RT-DETR RTX 4090 & CPU 实测（Apache-2.0）: https://modelsthatrun.dev/models/rt-detr
- [^mobilesam-arxiv] C. Zhang et al. (2023), *Faster Segment Anything (MobileSAM)* (`9.66M`, `12ms` GPU, 比 FastSAM 小 7× 快 5×): https://arxiv.org/html/2306.14289
- [^fastsam-qcom] Qualcomm AI Hub `FastSam-S` ONNX NPU 实测: https://huggingface.co/qualcomm/FastSam-S
- [^ort-linking] `ort` 官方文档 — Linking (`load-dynamic`) & DirectML EP: https://ort.pyke.io/setup/linking
- [^ort-dml-docs] `docs.rs/ort` DirectML 固定维度优化说明: https://docs.rs/ort/latest/ort/ep/directml/struct.DirectML.html
- [^ort-luxforge] `luxforge` 推理运行时调研（ORT 1.30 预编译二进制体积与 CoreML/DirectML 评估）: https://github.com/Willyham/luxforge/blob/main/docs/research/object-removal/inference-runtimes.md
- [^ort-nix] P. Stark (2025-11-02), *Bundling ONNX Runtime in Rust with Nix, Docker and GitHub Actions* (`ort-load-dynamic`): https://blog.stark.pub/posts/bundling-onnxruntime-rust-nix

### 表征融合、UI 状态与动态视频/游戏流量化
- [^ufo2-arxiv] C. Zhang et al. (Microsoft, TMLR 2026), *UFO2: The Desktop AgentOS*, `arXiv:2504.14603`: https://arxiv.org/abs/2504.14603
- [^ufo2-alphaxiv] UFO2 Hybrid Control Detection (UIA + OmniParser IoU 去重，转化最高 9.9% 失败任务): https://www.alphaxiv.org/abs/2504.14603
- [^screen-parsing-uist21] J. Wu et al. (CMU & Apple, UIST 2021), *Screen Parsing: Towards Reverse Engineering of UI Models from Screenshots*, `arXiv:2109.08763`: https://arxiv.org/abs/2109.08763
- [^ferret-ui2] Z. Li et al. (Apple, ICLR 2025), *Ferret-UI 2: Mastering Universal User Interface Understanding Across Platforms*, `arXiv:2410.18967`: https://arxiv.org/html/2410.18967v2
- [^wcag-focus] W3C WAI WCAG 2.2 SC 2.4.7 (Focus Visible) & SC 1.4.11 (Non-text Contrast): https://www.w3.org/WAI/WCAG22/UNDERSTANDING/focus-visible.html
- [^texas-ds] Texas Design System (2026-05), *Interaction States*（Disabled `opacity 0.4`, Focus `3:1` 对比度规范）: https://dir.texas.gov/txds/accessibility/interaction-states
- [^m3-states] Material Design 3, *Applying States*（Disabled 免除对比度要求且不响应 Hover）: https://m3.material.io/foundations/interaction/states/applying-states
- [^m2-states] Material Design 2, *States*（Disabled `38%` opacity）: https://m2.material.io/design/interaction/states.html
- [^nng-button] Nielsen Norman Group (2025-04-25), *Button States: Communicate Interaction*: https://www.nngroup.com/articles/button-states-communicate-interaction
- [^vgbench-arxiv] A. L. Zhang et al. (Princeton, 2025–2026), *VideoGameBench: Can Vision-Language Models complete popular video games?*, `arXiv:2505.18134`: https://arxiv.org/html/2505.18134
- [^cradle-icml25] W. Tan et al. (ICML 2025), *CRADLE: Empowering Foundation Agents Towards General Computer Control*, `arXiv:2403.03186`: https://arxiv.org/pdf/2403.03186
- [^nitrogen-cvpr26] L. Magne et al. (NVIDIA / Stanford / Caltech, CVPR 2026), *NitroGen: An Open Foundation Model for Generalist Gaming Agents*, `arXiv:2601.02427`: https://openaccess.thecvf.com//content/CVPR2026/papers/Magne_NitroGen_An_Open_Foundation_Model_for_Generalist_Gaming_Agents_CVPR_2026_paper.pdf
- [^nitrogen-hf] HuggingFace `nvidia/NitroGen`（493M DiT System-1 定位说明）: https://huggingface.co/nvidia/NitroGen
- [^sima2-arxiv] Google DeepMind SIMA Team (2025-12), *SIMA 2: A Generalist Embodied Agent for Virtual Worlds*, `arXiv:2512.04797`: https://arxiv.org/abs/2512.04797
- [^gamer-arxiv] miHoYo Honkai AI R&D Team (2026-11), *Gamer: A Generalist Vision-Language-Action Foundation Model for Long-Horizon Real-Time Game Agent*, `arXiv:2611.18397`: https://arxiv.org/html/2611.18397v2
- [^sck-dirty] Apple Developer Documentation, `SCStreamFrameInfo.dirtyRects`: https://developer.apple.com/documentation/screencapturekit/scstreamframeinfo/dirtyrects
- [^wwdc22-sck] Apple WWDC22 Session 10155, *Take ScreenCaptureKit to the next level*（Dirty Rects & IOSurface）: https://developer.apple.com/videos/play/wwdc2022/10155/
- [^dxgi-dup] Microsoft Learn, *Desktop Duplication API*（MoveRects 先于 DirtyRects 规范）: https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api
- [^dxgi-dirty] Microsoft Learn, `IDXGIOutputDuplication::GetFrameDirtyRects`: https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutputduplication-getframedirtyrects
- [^dxgi-move] Microsoft Learn, `IDXGIOutputDuplication::GetFrameMoveRects`: https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutputduplication-getframemoverects
- [^dxgi-rs] GitHub `RobbyV2/dxgi-capture-rs`（Rust DXGI 脏矩形与移动块封装）: https://github.com/RobbyV2/dxgi-capture-rs
- [^bytetrack-eccv] Y. Zhang et al. (ECCV 2022), *ByteTrack: Multi-Object Tracking by Associating Every Detection Box*: https://github.com/ifzhang/ByteTrack
- [^trackforge] Crates.io `trackforge`（纯 Rust ByteTrack / OC-SORT / BoT-SORT `< 1ms/帧`）: https://crates.io/crates/trackforge
- [^ioutrack-rs] GitHub `Y-T-G/ioutrack_rs`（Rust ByteTrack `0.71ms` vs Python `2.21ms` 实测）: https://github.com/Y-T-G/ioutrack_rs
- [^image-hasher] Crates.io `image_hasher`（Rust dHash/pHash）: https://crates.io/crates/image_hasher
- [^dssim-rs] Crates.io `dssim`（Rust 多尺度 L*a*b* SSIM）: https://crates.io/crates/dssim
- [^scenesdetect-rs] Docs.rs `scenesdetect`（Sans-I/O 纯 Rust 场景切分与关键帧择优）: https://docs.rs/scenesdetect/latest/scenesdetect/index.html
