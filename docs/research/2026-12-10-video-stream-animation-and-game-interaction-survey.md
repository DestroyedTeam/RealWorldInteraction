# 动态视频流 / 动效捕捉与游戏实时交互

## 深度调研、开源生态对标与 RWI 分阶段演进 RFC

- **日期**：2026-12-10
- **范围**：端侧视频/动效流采集、非结构化画面 → 结构化事件、多模态上下文成本、游戏实时交互、RWI `rwi-agent` / `rwi-imaging` / `rwi-mcp` 演进提案
- **约束**：本报告只写 `docs/research/` 与 `work/research/`，不修改 `crates/` 源码；不采集用户桌面、不注入输入、不启动未授权窗口
- **修订**：2026-12-11 v2。响应 `AUDIT-20261211-002`（Track C 裁决，见 `work/governance/audits/AUDIT-20261211-002.md`）：文件迁回 T4 worktree；补齐 ADR 0002/0003 的 `request_id`/`operation_ref`；补齐 ADR 0008 §D7 的 `Identity`/`display_generation`/`window_generation`/`assurance:"derived"`；只读流改用 `ViewGate`，不再要求桌面写输入租约。
- **配套**：
  - 结构化来源索引：[`2026-12-10-video-stream-game-sources.json`](./2026-12-10-video-stream-game-sources.json)
  - 可复现成本模型：[`work/research/t4_cost_model.py`](../../work/research/t4_cost_model.py) → [`work/research/t4_cost_model.json`](../../work/research/t4_cost_model.json)

### 调研方法

- **官方优先**：平台能力以 Apple/Microsoft/Google/Anthropic/OpenAI 官方文档与头文件为准；算法以 OpenCV/FFmpeg 官方源码与论文为准。
- **论文核对**：Agent/机器人相关结论通过 arXiv 摘要或 PDF 原文核对，不依赖二手博客。
- **数字复算**：token/内存/带宽由 `work/research/t4_cost_model.py` 按公开规则复算；文档未给出的值明确标 `*` 或 `C`。
- **未实测标注**：本机没有在未授权窗口上采集/注入；所有 native 延迟与吞吐均为 `D` 目标，不进验收结论。
- **局限**：未访问付费数据库；未对每个游戏逐一验证反作弊行为；token 价格与 tier 可能随版本变化。

### 证据等级

| 等级 | 含义 |
|---|---|
| **A** | 厂商官方文档、同行评审论文、官方源码/头文件 |
| **B** | 官方项目页、官方博客、开源仓库 README |
| **C** | 基于 A/B 规则的本报告推导计算（公式与假设均给出） |
| **D** | 工程估算/设计目标，尚未在本机实测，必须进入验收基准 |

> 本报告严格区分「文档给出的数字」「本报告按公式算出的数字」「工程估算」。凡未实测者均标 **C/D**，不写成既成事实。

---

## 0. 一页结论

| # | 结论 | 关键证据 | 对 RWI 的动作 |
|---|---|---|---|
| 1 | 离散截图在 1 Hz 下 60 秒≈**46,620** Claude 输入 token（默认 `max_edge=1024`），且仍会漏掉 <1 s 的瞬态事件 | 本报告 §4 测算；RWI 默认 `max_edge=1024`、PNG ≤4 MB | 停止把「高频截图」当作视频理解方案 |
| 2 | 连续采集应使用 **ScreenCaptureKit `SCStream`** 与 **Windows.Graphics.Capture 帧池**，而不是反复单帧截图 | Apple `SCStreamConfiguration`；微软 WGC 文档；WWDC22 明确 SCK 开销低于 `CGWindowListCreateImage` | 在现有单帧 `SCScreenshotManager` / WGC 路径上增加「流会话」而非替换 |
| 3 | 端侧环形缓冲必须**压缩存储 + 低分辨率代理**；1080p BGRA 60 fps 原始缓冲 60 秒≈**29.9 GB**，不可行 | §2.1.3 / §4.5 精确算术；HEVC 8 Mbps 60 秒≈**60 MB** | 60–120 s 硬件编码环 + 480×270 luma 代理环 |
| 4 | 「非结构化画面 → 结构化事件」的可行管线是：**降采样帧差 → 分块变化 → ROI → SSIM/光流复核 → 场景切换 → OCR/语义分类 → 事件状态机** | OpenCV MOG2/KNN、Farneback/DIS；FFmpeg `scene` 分数；SSIM 论文 | `rwi-imaging` 增加纯 Rust motion 原语，不引入 OpenCV 运行时 |
| 5 | 关键帧拼图的价值不是「按面积省 token」，而是**减少帧数、保留时序、降低请求数**；按面积计费的 tokenizer 上拼图与单图面积成本接近 | Claude 28×28 patch；OpenAI 32×32 patch | 拼图用于「叙事/连续性」，精确操作仍用 ROI 原图 |
| 6 | 原生视频输入是最便宜的「观看」方式，但默认 **1 fps**、无法给出坐标；Gemini 3/4 为 **70 token/帧**（high 280），1 fps 60 秒≈**4,500** token | Google Gemini 视频文档 | 混合：原生视频负责「发生了什么」，事件时间轴负责「点哪里」 |
| 7 | 游戏与桌面应用的差异不是「画面更花」，而是**无无障碍树、相对 HID、高帧率、低延迟、反作弊红线**五件事 | Cradle 仅截图+键鼠；微软 Raw Input/MOUSEINPUT；VPT 20 Hz；Helix 200 Hz | 不能用桌面 `AX/UIA` 假设套游戏 |
| 8 | 双速率分层已有强证据：**π0 50 Hz 执行、每 0.5 s（2 Hz）重规划**；**Helix S2 7–9 Hz + S1 200 Hz**；GR00T N1 双系统 | π0 论文 §D；Figure Helix；GR00T N1 | RWI 采用 30–60 Hz 端侧环 + 0.5–2 Hz LLM 规划 |
| 9 | MCP 不能作为 60 Hz 控制平面；高频环必须在设备代理内本地运行，LLM 只下发**目标、约束、策略与有效期**；只读流用 `ViewGate`，写操作才用 `DesktopDomain:X` 租约 + fencing | MCP 请求/响应语义；π0 action chunk；Helix 分层；ADR 0002/0003 | 新增 `control_start/status/stop`，而不是每帧一次工具调用；读写授权分离 |
| 10 | 「1 分钟前窗口消失」可由 **ring_buffer_digest** 直接回答：事件时间轴 + 6–8 张关键帧 + 4 s 切片，约 **3.5k** token | §4 测算；OBS Replay Buffer 同类机制 | Phase 2 交付 `computer.ring_buffer_digest` |

**一句话架构**：

> 端侧 30–60 Hz 负责「看见与反射」，0.5–2 Hz 的 LLM 负责「理解与意图」；两者之间用**有界事件时间轴 + 关键帧证据 + 有效期租约**连接，而不是用截图洪水连接。

---

## 1. 现状、问题与设计边界

### 1.1 RWI 当前是「单帧观测」

当前代码路径的能力边界非常明确：

- macOS：`crates/rwi-macos/src/capture.rs` 使用 **ScreenCaptureKit `SCScreenshotManager`** 做单帧截图；旧系统保留 `SCStreamConfiguration` 路径。
- Windows：`crates/rwi-windows/src/capture_wgc.rs` 使用 **Windows.Graphics.Capture** 抓取单帧，再经 D3D11 staging 读回 CPU。
- 图像：`crates/rwi-imaging/src/visual.rs` 只做有界缩放与 PNG 编码；`crates/rwi-imaging/src/compare.rs` 只做逐像素容差比较，返回 `changed_pixels / changed_ratio`。
- 预算：`rwi-core/src/visual.rs` 规定单帧源最多 **16,000,000** 像素、PNG 最多 **4 MB**、`max_edge` 范围 **64–2048**，默认 **1024**。
- 动作：Windows 输入以**绝对目标点**为主（`Batch::Move` 到 `target.point`），代码库中没有 `relative pointer` 语义。
- 性能：`docs/performance.md` 明确记录「真实 native capture/AX verify 延迟仍为 null」；合成 `observe` 的 P50/P95 为 **0.0103 / 0.0240 ms**，但那不是截图速度。

这意味着三件事：

1. **没有连续流**：两次 `observe` 之间发生什么，系统结构上不知道。
2. **没有环形回溯**：用户问「刚才那一分钟」，没有可回放的像素/事件。
3. **没有相对指针**：3D 游戏/相机控制需要的 `dx/dy` 相对位移无法表达。

### 1.2 三类根本盲区

#### 盲区 A：采样定理意义上的漏帧

设事件持续时间为 `d`，采样间隔为 `T`。若 `d < T`，均匀采样**必然可能完全错过**该事件。1 Hz 采样对 300 ms 的 toast、弹窗、场景切换没有保真度保证。

这不是模型能力问题，是采集策略问题。即使把截图从 1 Hz 提到 10 Hz，也只是把漏检概率降低，仍然没有「事件边界」和「前后证据」。

#### 盲区 B：没有连续性，只有状态快照

两张静态图之间缺少：

- 运动方向与速度（光流/轨迹）
- 变化区域（bbox / mask）
- 事件因果顺序（先弹窗，后窗口消失，还是相反）
- 过渡过程（淡入淡出、滑动、加载动画）

多模态模型可以从两张图「猜」发生了什么，但猜不出顺序与中间态；在游戏/视频场景里，这个猜测错误率不可接受。

#### 盲区 C：上下文瞬间爆炸

按默认 `max_edge=1024`（16:9 → 1024×576），Claude 28 px patch 计费约 **777 token/帧**（C）。60 秒 1 Hz 就是 **46,620 token**；10 Hz 就是 **466,200 token**。这还没有算系统提示、工具定义、DOM/AX 文本。

RWI 当前的设计把「视觉」当作一次性证据，而不是持续流；一旦持续化，token 预算是第一个崩溃点。

### 1.3 设计目标与非目标

**目标**

- G1：连续采集，但**有界**（帧率、分辨率、内存、时长、事件数）。
- G2：把像素流压缩成**可审计的结构化事件**，每个事件带时间、ROI、分数、证据。
- G3：支持**环形回溯**：任意时刻可回答「过去 N 秒发生了什么」。
- G4：支持**相对指针**与低延迟本地控制环，但不绕过 OS 输入栈。
- G5：所有能力保持 RWI 的租约、绑定、前台校验、去重、不重放原则。

**非目标**

- 不做游戏内存读取、DLL 注入、反作弊绕过、硬件伪装。
- 不做云端持续录屏；默认内存态、短 TTL、显式授权。
- 不把「输入已注入」当作「目标已达成」；仍以独立观测验证。
- 不在本阶段训练新的 VLA；先做确定性感知与控制基础设施。

---

## 2. 端侧采集：ScreenCaptureKit、WGC 与 DXGI

### 2.1 macOS ScreenCaptureKit

ScreenCaptureKit 是 Apple 从 macOS 12.3 起提供的屏幕采集框架。对本课题最重要的不是「能截图」，而是它提供**持续流**语义。

#### 2.1.1 关键配置与硬约束

Apple 文档（A，[S01]–[S04]）：

- `SCStreamConfiguration.minimumFrameInterval`：期望的最小帧间隔，单位秒；默认 `0` 表示系统最大支持帧率；**配置 60 fps 就传 `1/60`**。
- `SCStreamConfiguration.queueDepth`：队列最大帧数；**默认最小值为 3 帧，最大不要超过 8 帧**。
- `SCStreamConfiguration.pixelFormat`：支持 `BGRA`、`l10r`、`420v`、`420f`。
- `SCStreamConfiguration.showsCursor`：默认显示光标。
- `SCStreamConfiguration.width/height/sourceRect/destinationRect`：输出尺寸与裁剪。

这三条直接决定了工程预算：

1. `queueDepth` 不是越大越好。3–5 帧足够吸收抖动；8 帧是硬上限。
2. 60 fps 的 `minimumFrameInterval=1/60` 只表示「最多 60」，实际帧率仍受内容、显示器、编码/消费速度影响。
3. `420v/420f` 是视频范围/全范围 YCbCr 4:2:0，适合直接送硬件编码器；`BGRA` 适合需要像素级比较/OCR 的路径。

WWDC22「Meet ScreenCaptureKit」明确给出定性结论（A）：

> ScreenCaptureKit has lower overhead than OBS's `CGWindowListCreateImage`-based capture.

这为「用 SCK 持续流替代反复单帧截图」提供了厂商侧依据 [S05]。注意这是定性结论，不是本机实测。

#### 2.1.2 单帧 vs 持续流

RWI 现在的 `SCScreenshotManager` 是**按需单帧**：每次调用建立一次性捕获上下文。它的优点是简单、权限模型清晰；缺点是：

- 每次都有建立/拆除成本；
- 两帧之间没有队列、没有时间戳连续性；
- 无法做环形缓冲；
- 无法在事件发生时保留「前 2 秒」。

持续流应使用 `SCStream` + `SCContentFilter` + `SCStreamOutput`：

```text
SCShareableContent (windows/apps/displays)
        │
        ▼
SCContentFilter(desktopIndependentWindow: window)
        │
        ▼
SCStreamConfiguration(width, height, minFrameInterval=1/60,
                      queueDepth=5, pixelFormat='420v', showsCursor=false)
        │
        ▼
SCStream(filter, configuration, delegate)
        │  addStreamOutput(.screen, queue:)
        ▼
CVPixelBuffer (IOSurface-backed)
        ├──► 低分辨率 luma 代理（CPU/GPU，10 fps）
        └──► 硬件编码环（VideoToolbox HEVC/H.264，30–60 fps）
```

**关键点**：`CVPixelBuffer` 通常是 IOSurface 支撑的 GPU 表面。正确做法是「GPU 上直接缩放/转码/送编码器」，只有在需要逐像素算法时才 `CVPixelBufferLockBaseAddress` 读回。当前 `rwi-windows` 的 WGC 路径是 staging 读回 CPU，这对单帧合理，对持续流会产生不必要的 PCIe/内存带宽开销。

#### 2.1.3 内存预算（精确算术，C）

| 格式 | 单帧 | 30 fps × 60 s | 60 fps × 60 s |
|---|---:|---:|---:|
| 1080p BGRA | 8.29 MB | 14.93 GB | 29.86 GB |
| 1080p NV12 | 3.11 MB | 5.60 GB | 11.20 GB |
| 1440p BGRA | 14.75 MB | 26.54 GB | 53.08 GB |
| 4K BGRA | 33.18 MB | 59.72 GB | 119.44 GB |
| 720p BGRA | 3.69 MB | 6.64 GB | 13.27 GB |

结论：**原始帧环形缓冲不可行**。必须走「压缩环 + 代理环」。

| 存储策略 | 码率/帧率 | 60 s | 120 s |
|---|---:|---:|---:|
| HEVC/H.264 | 4 Mbps | 30 MB | 60 MB |
| HEVC/H.264 | 8 Mbps | 60 MB | 120 MB |
| HEVC/H.264 | 12 Mbps | 90 MB | 180 MB |
| HEVC/H.264 | 20 Mbps | 150 MB | 300 MB |
| 480×270 luma 代理 | 10 fps | 77.8 MB | 155.5 MB |

1080p60 的常见直播码率区间是 **4–12 Mbps**（YouTube 官方编码设置，A）。因此「1080p60、8–12 Mbps、60–120 秒」是一个现实预算：**120–180 MB**。再加 10 fps 的 480×270 灰度代理（约 78–156 MB），总内存约 **200–340 MB**，对桌面代理可接受，但必须设为显式上限并在超限时降级。

### 2.2 Windows.Graphics.Capture（WGC）

微软官方文档（A，[S06]–[S08]）给出的最小路径：

1. `GraphicsCapturePicker` 让用户选择显示器/窗口，返回 `GraphicsCaptureItem`；
2. 用 D3D11 设备创建 `Direct3D11CaptureFramePool`，指定 `DXGI_FORMAT_B8G8R8A8_UNORM`、**期望帧数（任意整数）**、帧尺寸；
3. `CreateCaptureSession(item)`，`StartCapture()`；
4. 每帧通过 `TryGetNextFrame()` 签出，`Direct3D11CaptureFrame` 生命周期结束即归还；
5. `Recreate` 会丢弃所有现有帧（设备/尺寸/缓冲数变化时）。

系统会在被捕获项周围绘制**黄色通知边框**，并且捕获需要用户通过系统 UI 明确同意；同一个 `GraphicsCaptureItem` 可关联多个 capture session。

#### 2.2.1 帧率节流：一个容易踩的坑

自 Windows 11 24H2（Build 26100+）起，WGC 的默认合成器节流间隔约为 **16.6 ms（~60 Hz）**；Chromium issue #565075148 在 4K/160 Hz 显示器上实测约 **53.3 FPS**，即使请求 60/120 FPS [S62]。Windows 11 26100 引入 `GraphicsCaptureSession.MinUpdateInterval` 以允许更低间隔（更高帧率）。

这不是「文档小细节」，而是会直接导致：

- 144 Hz 游戏被采成约 60 Hz；
- 依赖高帧率差分的追踪器误判速度；
- 环形缓冲的时间戳与真实呈现时间偏差。

**工程要求**：采集层必须记录「请求帧率 / 实际交付帧率 / 丢帧数 / 时间戳源」，不能假设 `requested == delivered`。

#### 2.2.2 帧池深度

WGC 的帧池深度是创建时指定的任意整数。实践上：

- 2 帧：最低延迟，但消费稍慢就丢帧；
- 3–4 帧：吸收编码/推理抖动；
- 超过 4–5 帧：增加端到端延迟，且对吞吐无实质帮助。

与 SCK 的 `queueDepth` 语义一致：**深度是抗抖动，不是吞吐**。

#### 2.2.3 与 RWI 现有 WGC 路径的关系

`crates/rwi-windows/src/capture_wgc.rs` 已经完成：

- WinRT 初始化与 `RPC_E_CHANGED_MODE` 处理；
- `Direct3D11CaptureFramePool` / `GraphicsCaptureSession` 生命周期守卫；
- D3D11 staging 读回、BGRA→RGB；
- 裁剪到窗口 RGB。

它的定位是「单帧 fallback」，不是流。演进时应**复用**其设备创建、错误映射、窗口裁剪逻辑，把「单帧读回」抽象成 `FrameSink`：

```rust
trait FrameSink {
    fn on_frame(&mut self, frame: FrameView<'_>, ts: FrameTimestamp) -> Result<()>;
}
```

单帧路径用 `CopyToCpuSink`；流路径用 `ProxySink` + `EncoderSink`。

### 2.3 DXGI Desktop Duplication（备选）

DXGI Desktop Duplication 是 Windows 8 起的桌面复制 API（A，[S09]）：

- `IDXGIOutputDuplication::AcquireNextFrame` 返回当前桌面图像，格式固定 `DXGI_FORMAT_B8G8R8A8_UNORM`；
- `GetFrameDirtyRects` 返回自上次处理以来被更新的**非重叠脏矩形**；
- `GetFrameMoveRects` 返回被移动的像素区域；
- 当更新累积过多时，OS 会合并区域，可能丢失细粒度变化；
- 需要显式处理旋转模式。

它对「变化区域」非常友好：脏矩形本身就是免费的 ROI。但它是**桌面级** API，不适合单窗口捕获，也不适合受保护内容；WGC 是更合适的窗口级主路径。DXGI 可作为「整屏、低开销、脏矩形」后端，用于多窗口场景或 WGC 不可用时。

### 2.4 三条采集路径对比

| 维度 | SCK `SCStream` | WGC 帧池 | DXGI Desktop Duplication |
|---|---|---|---|
| 平台 | macOS 12.3+ | Windows 10 1803+ / 11 | Windows 8+ |
| 粒度 | 窗口/应用/显示器 | 窗口/显示器 | 显示器/桌面 |
| 像素交付 | IOSurface / CVPixelBuffer | D3D11 纹理 | D3D11 纹理 |
| 变化区域 | 需自算 | 需自算 | **自带 dirty/move rects** |
| 帧率控制 | `minimumFrameInterval` | 24H2 默认 ~60 Hz；`MinUpdateInterval` 可调 | 由桌面更新驱动 |
| 缓冲深度 | 默认 3，最大 8 | 任意整数（建议 2–4） | 内部队列，`AcquireNextFrame` 超时 |
| 用户同意 | macOS 屏幕录制权限 | 系统 picker + 黄色边框 | 无 picker（仍受权限/会话约束） |
| 适用 | 窗口级主路径 | 窗口级主路径 | 整屏/脏矩形备选 |

### 2.5 权限、同意与隐私边界

- macOS 的屏幕录制是 TCC 权限；没有权限时不能静默采集。
- Windows WGC 通过系统 UI 取得同意，并持续显示黄色边框；这是**用户可见**的。
- 只读流以 `view_gate` + `window_id` + `Identity`（host/guest/session/seat/desktop）绑定；写操作才使用 `DesktopDomain:X` 租约 + fencing。窗口失去前台/销毁、`view_gate` 过期或代际失配 → 暂停/关闭。
- 默认不落盘；环形缓冲在内存或短期临时目录，TTL 到期删除。落盘/切片必须显式 `include_clip=true` 且有 artifact 预算。

> 这一节是后续所有能力的前提：**没有租约与前台校验的持续采集，不应合并**。

---

## 3. 从像素流到结构化事件

### 3.1 变更检测的谱系

不要把「视频理解」直接丢给多模态模型。端侧先用确定性算法把 99% 的像素压掉，只把「有变化、有语义、有边界」的片段交给模型。

#### 3.1.1 帧差（Frame Differencing）

最简单：`|I_t - I_{t-1}| > τ`。

- 优点：O(N) 像素、可 SIMD/GPU、无依赖。
- 缺点：对光照/压缩噪声敏感；只能说明「变了」，不能说明「变成什么」。
- 适用：第一层触发器，必须配合降采样、分块、滞回。

RWI 已有 `compare_rasters`（逐像素容差，返回 `changed_ratio`），可作为基线，但它没有分块/ROI/时间维度。

#### 3.1.2 SSIM（结构相似性）

SSIM 由 Wang、Bovik、Sheikh、Simoncelli 提出（IEEE TIP 2004）[S17]，从亮度、对比度、结构三方面比较图像，比逐像素误差更接近人眼感知。

- 优点：对压缩噪声/轻微亮度变化更稳健；`1 - SSIM` 是一个可解释的「结构变化分数」。
- 缺点：计算量高于帧差；对滚动/平移敏感（整帧 SSIM 会因为位移而低分）。
- 适用：**ROI 级复核**，不是全帧唯一指标。

Rust 生态有 `image_compare`（SSIM/RMS）与 `ssim` crate；但生产路径若要求零 C 依赖，建议在 `rwi-imaging` 内实现 8×8 窗口的灰度 SSIM-lite，并用基准测试对齐 OpenCV/scikit-image 的结果。

#### 3.1.3 背景减除（MOG2 / KNN）

OpenCV 的 `BackgroundSubtractorMOG2` 与 `BackgroundSubtractorKNN` 是经典背景建模（A，[S16]）：

- MOG2：自适应高斯混合，适合缓慢光照变化；
- KNN：K 近邻背景/前景分割，前景像素少时非常高效；
- 两者都支持阴影检测（会降低速度）。

适用：**固定机位/固定窗口**的持续监控，比如「设置面板是否被打开」「HUD 是否出现」。不适合整屏剧烈运动（游戏主画面）。

#### 3.1.4 光流（Optical Flow）

OpenCV 提供两类实用算法（A，[S15][S18][S19]）：

- **Farneback**：`calcOpticalFlowFarneback`，基于多项式展开的稠密光流（Farnebäck 2003）；参数包括金字塔缩放、层数、窗口、迭代、`poly_n`、`poly_sigma`。
- **DIS**：`DISOpticalFlow`，Dense Inverse Search（Kroeger et al. 2016），有三档 preset；OpenCV 文档称即使最慢 preset 也相对快，若需要更高质量再用 DeepFlow。

适用：

- 判断「是内容变化还是整体位移」；
- 估计滚动/拖拽/相机转动方向；
- 在 ROI 内生成运动矢量，供轻量追踪器使用；
- 给事件打 `motion: {vx, vy, coherence}` 标签。

注意：光流是**低层运动**，不是语义。不要指望它区分「弹窗出现」与「窗口关闭」；语义要靠拓扑/OCR/模板/分类器。

#### 3.1.5 场景切换检测（FFmpeg `scene`）

FFmpeg 的 `select` 滤镜支持 `scene` 变量 [S13]，取值为场景变化分数；官方示例：

```bash
ffmpeg -i video.avi -vf "select='gt(scene,0.4)',scale=160:120,tile" -frames:v 1 preview.png
```

文档明确说：**把 scene 与 0.3–0.5 之间的阈值比较通常是合理选择**（A）。

适用：

- 视频播放中的镜头切换；
- 幻灯片/页面整体切换；
- 游戏过场/菜单切换。

不适用：同一页面内的局部弹窗（分数可能不够高）。所以它只能作为「强事件」通道，不能替代 ROI 级检测。

#### 3.1.6 感知哈希（pHash）

`img_hash` crate 提供感知哈希与汉明距离。用途：

- 关键帧去重（相似帧只留一张）；
- 事件前后帧的「是否同一画面」判断；
- 低成本索引（64-bit 指纹）。

注意：pHash 对局部小变化不敏感，适合「去重」不适合「检测」。

### 3.2 推荐管线：五层过滤

```text
L0  Capture        30–60 Hz, GPU surface, monotonic timestamp
      │
L1  Proxy          480×270 luma @10 fps (or 1/4 scale RGB)
      │
L2  Tile Diff      16×9 tiles, per-tile mean abs diff, hysteresis
      │
L3  Candidate ROI  connected components → merge → min-area filter
      │
L4  Verify         SSIM(ROI) + DIS optical flow(ROI) + pHash dedup
      │
L5  Semantics      scene cut / window topology / OCR delta / template / classifier
      │
      ▼
   Event state machine → timeline JSON + keyframes + optional clip
```

#### 3.2.1 分块帧差

把代理帧切成 `16×9` 或 `32×18` 的 tile，计算每块平均绝对差：

```text
tile_score(i,j) = mean(|L_t(i,j) - L_{t-1}(i,j)|) / 255
changed_tiles   = { tile | tile_score > τ_tile }
changed_ratio   = |changed_tiles| / |tiles|
```

优点：

- 对局部变化敏感（弹窗只占几个 tile）；
- 对全局噪声不敏感（单 tile 噪声被平均）；
- 直接给出 ROI 的粗定位；
- 计算量极低（代理帧只有 480×270 = 129,600 像素）。

建议参数（D，需基准调优）：

- `τ_tile = 0.02–0.04`
- `min_changed_tiles = 2`
- `hysteresis_on = 2 帧`，`hysteresis_off = 5 帧`
- `min_roi_area = 0.3%` 画面

#### 3.2.2 ROI 合并

对 `changed_tiles` 做连通域，再按空间距离合并（膨胀 1–2 tile），得到 1–8 个候选 bbox。每个 bbox：

- 映射回原始分辨率；
- 限制最小/最大尺寸；
- 与上一帧的 bbox 做 IoU 匹配，形成 track id；
- 丢弃长期稳定但分数低的 bbox（避免把光标闪烁当事件）。

#### 3.2.3 复核分数

对每个 ROI 计算：

```text
score = w1 * changed_ratio
      + w2 * (1 - SSIM)
      + w3 * flow_coherence
      + w4 * edge_density_delta
      + w5 * histogram_distance
```

其中 `flow_coherence` 是 ROI 内光流向量的方向一致性（0–1）；`edge_density_delta` 捕捉「突然出现大量文本/边框」；`histogram_distance` 捕捉颜色分布突变。

建议初始权重（D）：`w1=0.35, w2=0.25, w3=0.15, w4=0.15, w5=0.10`。权重不是真理，必须用标注集调。

#### 3.2.4 语义分类

确定性分数只能告诉你「这里变了」，不能告诉你「这是什么」。语义层用四类信号：

1. **窗口拓扑**：前台窗口/子窗口/对话框列表变化（RWI 已有窗口枚举与绑定能力）。
2. **OCR 差分**：只对 ROI 做 OCR，比较文本增删；`"Save changes?"` 出现 → dialog；`"Loading"` 消失 → 完成。
3. **模板/图标匹配**：关闭按钮、错误图标、HUD 元素、游戏准星；可用归一化互相关或轻量检测器。
4. **场景切换**：FFmpeg `scene` 分数或整帧 SSIM 突降 → `scene.cut`。

不要把 OCR 跑在全帧 60 Hz；只在候选 ROI、且事件状态机允许时跑（例如每 ROI 最多 2 次/秒）。

### 3.3 事件模型

#### 3.3.1 事件类型（建议的最小集合）

| 类别 | 事件 | 触发 | 典型证据 |
|---|---|---|---|
| 场景 | `scene.cut` | 整帧 scene 分数 > 0.4 或 SSIM < 0.5 | 前后关键帧 |
| 窗口 | `window.appear` / `window.disappear` | 窗口拓扑差分 | 窗口 id、bbox、标题 |
| 窗口 | `window.title_changed` | 标题字符串差分 | 旧/新标题 |
| 对话框 | `dialog.appear` / `dialog.dismiss` | 新顶层窗口 + OCR 问句/按钮 | bbox、文本、按钮 |
| 覆盖层 | `overlay.toast` | 小 ROI 出现后 <3 s 消失 | 起止时间、文本 |
| 菜单 | `menu.open` / `menu.close` | 弹出层 + 选项列表 | bbox、选项 |
| 文本 | `text.changed` | OCR 差分 | 增删文本 |
| 焦点 | `focus.changed` | 前台窗口/焦点元素变化 | 前后 id |
| 运动 | `motion.start` / `motion.stop` | 光流能量阈值 | 方向、速度 |
| 加载 | `loading.start` / `loading.stop` | 动画/文本/骨架 | 持续时长 |
| 错误 | `error.banner` | 红色横幅/错误图标/关键词 | 文本、bbox |
| 游戏 | `hud.changed` | HUD 模板/数字差分 | 旧/新值 |
| 游戏 | `crosshair.moved` | 准星/中心区域位移 | dx/dy |

事件不是「越多越好」。默认每 60 秒最多 **12 个**事件，空闲时最多 **4 个**；超出时按分数裁剪，并记录 `dropped_events`。

#### 3.3.2 时间轴 JSON（`rwi.stream.timeline.v1`）

```json
{
  "schema": "rwi.stream.timeline.v1",
  "stream_id": "str_01J8Z3K4",
  "binding": {
    "identity": {
      "host": "macos-15.6-arm64",
      "guest": null,
      "session": "console",
      "seat": "seat-1",
      "desktop": "desk-1"
    },
    "window_id": "win_0x1A2B",
    "display_generation": 12,
    "window_generation": 37,
    "assurance": "derived",
    "view_gate_id": "vg_01J8Z3K4"
  },
  "clock": {
    "monotonic_ns": 12844500112233,
    "wall_time": "2026-12-10T15:04:05.120Z",
    "display_hz": 60,
    "requested_fps": 30,
    "delivered_fps": 29.4,
    "dropped_frames": 37
  },
  "window": { "t0_ms": 0, "t1_ms": 60000 },
  "events": [
    {
      "seq": 41,
      "t_ms": 42120,
      "dur_ms": 180,
      "kind": "dialog.appear",
      "roi": [812, 146, 640, 420],
      "score": 0.91,
      "semantics": {
        "text": "Save changes before closing?",
        "buttons": ["Save", "Don't Save", "Cancel"],
        "ocr_conf": 0.93
      },
      "evidence": {
        "changed_ratio": 0.087,
        "ssim": 0.42,
        "phash_hamming": 19,
        "keyframe": "kf_0007"
      },
      "track_id": "trk_dialog_1"
    },
    {
      "seq": 42,
      "t_ms": 42380,
      "kind": "window.disappear",
      "roi": [0, 0, 1600, 900],
      "score": 0.99,
      "semantics": { "window_id": "win_0x1A2B", "title": "Untitled — Editor" },
      "evidence": { "changed_ratio": 0.71, "ssim": 0.08, "keyframe": "kf_0008" }
    }
  ],
  "keyframes": [
    {
      "id": "kf_0007",
      "t_ms": 42120,
      "reason": "dialog_appear",
      "artifact": "artifact://stream/str_01J8Z3K4/kf_0007.png",
      "sha256": "9f2c…",
      "size": [640, 420],
      "source": "roi_crop"
    }
  ],
  "stats": {
    "frames_seen": 1764,
    "frames_analyzed": 1764,
    "events_total": 14,
    "events_returned": 14,
    "events_dropped": 0,
    "bytes_raw_equivalent": 14632949760,
    "bytes_returned": 184320
  }
}
```

设计要点：

- **时间统一用 `monotonic_ns` + `wall_time` 双时钟**；跨重启/跨设备只信 wall time，进程内排序信 monotonic。
- **每个事件必须有 ROI 和证据分数**；没有证据的事件不允许进入时间轴。
- **`bytes_raw_equivalent` 与 `bytes_returned`** 让调用方直观看到压缩比（本例约 79,000:1）。
- **`dropped_frames` / `delivered_fps`** 是采集健康度，不是装饰。
- **artifact 引用而非内联 base64**；避免时间轴 JSON 膨胀。

#### 3.3.3 事件状态机（防抖）

```text
IDLE
  │ tile_score > τ_on for N_on frames
  ▼
CANDIDATE ──(score < τ_off for N_off frames)──► IDLE
  │ score > τ_emit
  ▼
EMITTED ──(duration > max_duration)──► CLOSED
  │ ROI stable / disappears
  ▼
CLOSED
```

参数建议（D）：

- `N_on = 2`，`N_off = 5`（30 fps 下约 67 ms / 167 ms）
- `τ_emit = 0.55`（归一化分数）
- `max_duration = 10 s`（toast 类 3 s）
- 同一 `track_id` 的重复事件合并，更新 `t_last_ms` 而不是新增。

### 3.4 关键帧抽取

#### 3.4.1 何时保留关键帧

不是每个事件都值得一张图。保留规则（D）：

1. `score ≥ 0.8` 的强事件：保留事件帧 + 前 1 帧 + 后 1 帧（去重后 1–3 张）。
2. `score 0.55–0.8`：只保留事件帧。
3. `scene.cut`：保留切换前后各 1 张。
4. `dialog.appear`：保留对话框完整 bbox（原分辨率裁剪），不要整屏。
5. 每分钟硬上限 12 张；超出按分数排序丢弃低分，并记 `keyframes_dropped`。

#### 3.4.2 关键帧分辨率

- **整屏关键帧**：`max_edge=1280` 足够叙事；再大对 token 不划算。
- **ROI 关键帧**：按原始分辨率裁剪，但限制 `max_edge=768`；文本类 ROI 可 1:1。
- **缩略图**：128×72，用于 contact sheet 和快速索引；不送模型。

#### 3.4.3 去重

用 64-bit pHash + 汉明距离：

- `hamming ≤ 4`：视为同一画面，丢弃；
- `5–10`：轻微变化，保留但标记 `near_duplicate`；
- `> 10`：不同画面。

pHash 对局部小变化不敏感，所以**事件级去重仍要以 ROI 分数为主**，pHash 只做辅助。

### 3.5 关键帧拼图（Contact Sheet / Storyboard）

#### 3.5.1 布局

推荐 4×4 网格，单格 480×270，整图 1920×1080：

```text
┌────────┬────────┬────────┬────────┐
│ t=0.0  │ t=0.25 │ t=0.50 │ t=0.75 │
├────────┼────────┼────────┼────────┤
│ t=1.0  │ t=1.25 │ t=1.50 │ t=1.75 │
├────────┼────────┼────────┼────────┤
│ t=2.0  │ t=2.25 │ t=2.50 │ t=2.75 │
├────────┼────────┼────────┼────────┤
│ t=3.0  │ t=3.25 │ t=3.50 │ t=3.75 │
└────────┴────────┴────────┴────────┘
```

每格左上角叠加 `t=…` 与 `seq`（可选 `kf_id`）。这就是 Set-of-Mark 思路的轻量版：给模型可引用的视觉锚点（A：SoM 论文证明区域标记能显著提升视觉 grounding）。

FFmpeg 的 `tile` 滤镜可以直接生成：

```bash
ffmpeg -i clip.mp4 -vf "select='gt(scene,0.4)',scale=480:270,tile=4x4" -frames:v 1 sheet.png
```

#### 3.5.2 拼图到底省不省 token？

结论：**取决于 tokenizer 与分辨率，不要一概而论**。

- Claude 按 28×28 patch 计费，**面积决定成本**。4×4 拼图 1920×1080 在 standard tier 被降采样到约 1456×819 → **1,560 token**（A）。16 张独立 480×270 图：每张 `ceil(480/28)*ceil(270/28)=18*10=180`，共 **2,880 token**（C）。拼图省约 46%，但每格分辨率也被压到 480×270。
- 如果 16 张独立图都保持 960×540，每张 35×20=700，共 **11,200 token**；拼图仍然是 1,560。此时拼图省的是「分辨率」而不是「排布」。
- OpenAI 按 32×32 patch × 1.2 计费；拼图与单图的面积成本同样接近，优势主要在**请求数、base token、顺序语义**。

所以正确表述是：

> 拼图不是 tokenizer 的折扣券，而是**用分辨率换帧数与连续性**的编码方式。它适合「叙事/趋势/过渡」，不适合「读小字/精确点击」。

#### 3.5.3 拼图 vs 原生视频

| 维度 | 4×4 拼图（16 帧） | 原生视频 1 fps |
|---|---|---|
| 时间分辨率 | 可到 4–10 fps（每格 0.1–0.25 s） | 默认 1 fps |
| Token/60 s | 4 张 × 1,560 = **6,240**（C） | **4,500**（A，70/帧 + 时间戳） |
| 坐标 grounding | 好（每格可映射回原图） | 差（模型给的是视频时间，不是像素坐标） |
| 瞬态事件 | 仍可能漏（取决于抽帧） | 1 fps 更容易漏 |
| 适用 | 桌面操作、UI 过渡、关键帧证据 | 视频内容理解、长时段叙事 |

结论：**两者不是替代关系**。RWI 的默认输出应是「事件时间轴 + 少量关键帧/拼图」，原生视频作为可选输入（如果宿主模型支持），而不是唯一通道。

### 3.6 环形缓冲与「刚才发生了什么」

#### 3.6.1 双环设计

```text
┌─────────────────────────────────────────────────────────────┐
│ Encoded Ring (HEVC/H.264, 30–60 fps, 8–12 Mbps, 60–120 s)   │
│  - GPU 编码，关键帧间隔 1–2 s                                 │
│  - 环形覆盖，按 GOP 淘汰                                      │
├─────────────────────────────────────────────────────────────┤
│ Proxy Ring (480×270 luma, 10 fps, ~78 MB/min)               │
│  - 用于帧差/光流/快速回溯                                      │
│  - 可全部驻留内存                                             │
└─────────────────────────────────────────────────────────────┘
```

为什么不只存压缩视频？

- 解码 60 秒视频再逐帧分析，延迟高（数百 ms 到秒级）；
- 代理帧可以直接做 O(1) 帧差，事件检测在毫秒级；
- 压缩环负责「证据/切片」，代理环负责「检测/索引」。

#### 3.6.2 淘汰策略

- 按 GOP 淘汰：不能只删单帧，否则后续 P/B 帧无法解码。
- 编码器强制每 1–2 秒一个 IDR；环长度按 GOP 数取整。
- 内存上限触发时：先降帧率（30→15），再降码率（12→8 Mbps），最后缩短时长（120→60 s）；绝不无限增长。
- 掉帧/编码失败要计数并暴露 `health`，不能静默。

#### 3.6.3 切片

`ring_buffer_digest(include_clip=true, clip_ms=4000)` 返回：

- 事件前 2 s + 后 2 s 的 MP4（H.264/HEVC，`faststart`）；
- 切片大小上限（例如 8 MB）；
- `sha256` 与时长；
- 切片是 artifact，不内联。

#### 3.6.4 场景走查：窗口消失

用户问：「1 分钟前那两张截图之间窗口全消失了，中间到底发生了什么？」

1. 流会话已运行 90 s，编码环 90 s，代理环 90 s。
2. 事件检测器在 `t=42.1 s` 记录 `dialog.appear`（bbox、OCR 文本、按钮）。
3. 在 `t=42.38 s` 记录 `window.disappear`（整窗 ROI，SSIM 0.08）。
4. 调用：

```json
{
  "tool": "computer.ring_buffer_digest",
  "stream_id": "str_01J8Z3K4",
  "since_ms": -60000,
  "until_ms": 0,
  "triggers": ["window.disappear"],
  "max_keyframes": 8,
  "include_clip": true,
  "clip_ms": 4000
}
```

5. 返回：14 个事件、6 张关键帧、1 段 4 s 切片、约 **3,454 token**（C）。
6. LLM 可以精确回答：「42.1 s 弹出『Save changes before closing?』对话框，42.38 s 主窗口关闭；对话框按钮是 Save / Don't Save / Cancel。」

这条链路的关键不是「模型更聪明」，而是**端侧保留了事件边界与证据**。

### 3.7 开源生态与 Rust 选型

#### 3.7.1 一个诚实的结论

截至调研日期，**没有一个成熟的开源库**能直接完成「屏幕连续流 → 结构化事件时间轴 → 关键帧证据」的端到端工作。现有生态分成三段，必须自己组合：

1. **采集**：SCK / WGC / DXGI 的平台封装（`windows-capture`、`scap`、`xcap`）。
2. **视觉算法**：OpenCV / FFmpeg / `imageproc`（帧差、SSIM、光流、场景检测）。
3. **Agent/事件层**：Cradle、UI-TARS、OmniParser 等（但它们输出的是动作或元素，不是通用事件时间轴）。

因此 RWI 的差异化不在「调用某个库」，而在**把三段拼成可审计、有租约、有预算的事件管线**。

#### 3.7.2 Rust crate 对比

| crate | 版本 | 下载量（约） | 能做什么 | 局限 | 建议 |
|---|---:|---:|---|---|---|
| `opencv` | 0.102.0 | 5.47M | 完整 OpenCV 绑定：光流、背景减除、SSIM（contrib） | 需要 C++ OpenCV 运行时/构建；体积大；跨平台打包复杂 | **不作为生产默认**；可作为离线 oracle/基准 |
| `imageproc` | 0.27.0 | 16.35M | 纯 Rust 图像处理：缩放、卷积、边缘、绘制 | 没有 SSIM/光流/背景建模 | 可作为 P0 的辅助原语；核心算法自己实现 |
| `image_compare` | 0.5.0 | 2.53M | SSIM / RMS | 维护活跃度需评估；接口偏简单 | **dev-dependency 作对照**，不直接进生产 |
| `img_hash` | 3.2.0 | 0.27M | pHash/均值哈希/汉明距离 | 对局部小变化不敏感 | 可用于去重；事件检测仍靠帧差/SSIM |
| `windows-capture` | 2.0.1 | 3.68M | WGC 的 Rust 封装，支持帧回调 | 不包含 RWI 的租约/绑定/前台校验；API 可能随版本变 | **参考实现**；不盲目替换现有 FFI |
| `scap` | 0.1.0-beta.1 | 0.09M | 跨平台采集 | beta；帧时间戳/队列语义未必满足 | 观察，不进生产 |
| `xcap` | 0.10.0 | 3.47M | 跨平台截图/窗口采集 | 偏「截图」而非「低延迟流」；队列/时间戳能力有限 | 可用于非实时场景；不作为控制环 |
| `ffmpeg-next` | 9.1.0 | 9.84M | FFmpeg 绑定：编解码、滤镜、场景检测 | C 依赖、许可、构建复杂；延迟不可控 | **离线切片/基准**可用；实时环用 OS 编码器 |

#### 3.7.3 推荐组合

```text
采集：平台 FFI（SCK / WGC）——已有代码，保持
算法：rwi-imaging 纯 Rust（帧差/SSIM-lite/pHash/拼图）
编码：OS 硬件编码（VideoToolbox / Media Foundation）
验证：image_compare / img_hash / OpenCV 仅作 dev-dependency oracle
切片：ffmpeg-next 或平台封装，仅离线/按需
```

这样做的理由：

- **零新增 C 运行时**：生产二进制不背 OpenCV/FFmpeg 的动态库与许可包袱。
- **可测试**：纯 Rust 算法可以用固定帧序列做 golden test；OpenCV 只做对照。
- **可移植**：macOS/Windows 共享事件/时间轴/预算逻辑，平台差异收敛在 capture/encode。
- **可审计**：每个分数、阈值、ROI 都在 Rust 代码里，不藏在第三方黑箱。

#### 3.7.4 什么时候才引入 OpenCV/FFmpeg

- 需要复杂检测（特征点、模板匹配、DNN）且纯 Rust 实现成本过高；
- 需要离线批量处理视频（不是实时环）；
- 需要与现有 CV 研究代码对齐（benchmark/oracle）。

即使引入，也应放在**独立的可选 feature/子进程**，不进入默认 MCP 二进制的依赖图。

---

---

## 4. 定量测算：Token、内存、带宽、延迟

> 本节所有 token 数字都是**输入 token 的规则测算**，不是 API 账单。公式来自厂商文档（A）；表格由 `work/research/t4_cost_model.py` 生成（C）。价格、缓存折扣、批量折扣不在范围内。

### 4.1 三家 tokenizer 的规则差异

| 厂商 | 规则 | 文档示例 | 备注 |
|---|---|---|---|
| Anthropic Claude | 28×28 像素一个 visual token：`ceil(w/28)*ceil(h/28)` | 1000×1000 = **1,296**；1092×1092 = **1,521**；1920×1080 standard = **1,560**（降到 1456×819）；high-resolution tier = **2,691** | standard tier 会降采样；high-res 最多约为 standard 的 3 倍 |
| OpenAI | 32×32 patch，乘以模型 multiplier（示例 1.2），上限 30,000 patches | 1024×1024 = **1,229**；2048×2048 = **3,000**（2500 patch budget）；4096×512 = **2,458** | `detail: low` 只收 base tokens；`original` 用于 OCR/坐标 |
| Google Gemini 3/4 | 视频按帧采样，默认 **70 token/帧**，`MEDIA_RESOLUTION_HIGH` **280/帧**；每帧另加约 5 个时间戳 token | 1 fps、60 s = 60 帧 ≈ **4,500** | 默认 1 fps；可设 0–24 fps；Gemini 3 以前是 258/帧，low 66/帧 |

Claude 文档（A，[S21]）还给出：单请求最多 **600 张图**、请求体上限 **128 MB**；这意味着「把 60 秒切成 600 张图」在协议上可行，但在 token 与延迟上不可行。

OpenAI 文档（A，[S22]）明确：patch 上限 **30,000/图**，超出直接拒绝而不是自动缩放；`detail: low` 只收 base tokens。

Gemini 文档明确：标准 Gemini 3+ 上下文 **1,048,576 token**；视频默认 1 fps；自定义 fps 上限 24；低 fps 适合「讲座类低运动」，高 fps 适合「快速动作」。

### 4.2 单图成本（C，按上述公式）

| 尺寸 | Claude standard | Claude high-res（API） | OpenAI 32px×1.2 | OpenAI 实际 patch |
|---|---:|---:|---:|---:|
| 512×288 | 209 | 209 | 173 | 144 |
| 1024×576 | 777 | 777 | 692 | 576 |
| 1024×1024 | 1,369 | 1,369 | 1,229 | 1,024 |
| 1280×720 | 1,196 | 1,196 | 1,104 | 920 |
| 1920×1080 | **1,560** | **2,691** | **2,448** | 2,040 |
| 2560×1440 | 1,560* | ≈4,785* | 2,765 | 2,304 |
| 3840×2160 | 1,560* | ≈4,785* | 2,765 | 2,304 |

\* standard tier 的面积上限估算；文档只给了 1920×1080 的精确降采样结果，其他大图按同一上限推导。high-res 的 4K 值按文档「$19.14/1000 张、$4/M」反推约 4,785，不是 raw patch 数。

**直接结论**：

- RWI 默认 `max_edge=1024`（16:9 → 1024×576）在 Claude 上约 **777 token/帧**。
- 1920×1080 的原生图在 Claude standard 是 **1,560**，不是 2,691；2,691 是 high-resolution tier。不要把两个 tier 混用。
- 4K 图在 OpenAI 会被 2048 限制压到 **2,765**；在 Claude standard 被压到约 **1,560**，high-res 约 **4,785**。所以「原图越大越好」是错觉，超过模型上限的部分不会增加信息。

### 4.3 60 秒策略对比（C）

| 策略 | 帧数 | 输入 token/60 s | 相对 RWI 1 Hz |
|---|---:|---:|---:|
| **RWI 当前：60 张 @1024 edge，1 Hz** | 60 | **46,620** | 1.00× |
| 12 张 @1024 edge，5 s 间隔 | 12 | 9,324 | 0.20× |
| 4 张 4×4 拼图 @1920×1080（16 帧/张，4 fps） | 64 | 6,240 | 0.13× |
| 4 张 4×4 拼图 @1280×720 | 64 | 4,784 | 0.10× |
| 8 张关键帧 @512×288 | 8 | 1,672 | 0.036× |
| 8 张关键帧 @1024×576 | 8 | 6,216 | 0.13× |
| 事件 JSON（40 事件×55 tok）+ 6 张 ROI @512×288 | 6 | **3,454** | 0.074× |
| Gemini 原生视频 1 fps | 60 | 4,500 | 0.097× |
| Gemini 原生视频 4 fps | 240 | 18,000 | 0.39× |
| Gemini 原生视频 10 fps | 600 | 45,000 | 0.97× |
| Gemini 原生视频 24 fps | 1,440 | 108,000 | 2.32× |
| Gemini 原生视频 1 fps + high resolution | 60 | 17,100 | 0.37× |

**读法**：

1. 「60 秒 1 Hz 全屏截图」是最贵的方案之一，而且仍然漏事件。
2. 「事件时间轴 + 少量 ROI」比「8 张 1024 关键帧」更便宜，因为 ROI 面积小。
3. 原生视频 1 fps 比事件时间轴贵约 30%，但没有坐标/OCR/事件边界；它不是替代品。
4. 原生视频 24 fps 比 RWI 当前还贵 2.3 倍；高帧率只应在「短切片、强需求」时开启。

### 4.4 延迟预算

#### 4.4.1 帧间隔下限（C）

| 刷新率 | 单帧间隔 | 100 ms 内帧数 |
|---:|---:|---:|
| 30 Hz | 33.33 ms | 3 |
| 60 Hz | 16.67 ms | 6 |
| 90 Hz | 11.11 ms | 9 |
| 120 Hz | 8.33 ms | 12 |
| 144 Hz | 6.94 ms | 14.4 |
| 240 Hz | 4.17 ms | 24 |

任何「采集 → 处理 → 输入」闭环，理论上至少消耗 1–2 帧。60 Hz 下 2 帧 = **33.3 ms**；再加处理/调度，实际 p95 很难低于 50 ms。

#### 4.4.2 分层延迟目标（D，需实测）

| 层 | 频率 | 典型延迟预算 | 说明 |
|---|---:|---:|---|
| L0 采集 | 30–60 Hz | 8–16 ms | 含 GPU 拷贝；不含编码 |
| L1 代理/差分 | 10–30 Hz | 2–6 ms | 480×270 分块 |
| L2 ROI 复核（SSIM/光流） | 10–30 Hz | 3–10 ms | 仅 ROI |
| L3 相对指针注入 | 30–60 Hz | <2 ms | OS 调用 + 合成 |
| L4 小模型/策略 | 5–15 Hz | 20–70 ms | 可选 |
| L5 LLM 规划 | 0.5–2 Hz | 500–2,000 ms | 语义/意图 |

端到端「看见 → 反射」目标：**p50 ≤ 35 ms，p95 ≤ 60 ms**（D）。「看见 → LLM 决策」目标：**p50 ≤ 1.2 s，p95 ≤ 2.5 s**（D，取决于模型与网络）。

#### 4.4.3 为什么 LLM 不能进 60 Hz 环

- 一次 MCP 工具调用是请求/响应语义，包含序列化、传输、调度；即使本地 stdio，也不可能稳定 16 ms。
- LLM 推理本身是数百 ms 到数秒；把它放进高频环只会制造抖动。
- 正确做法是 π0/Helix 式的**分层**：高频环本地执行，LLM 以 0.5–2 Hz 下发目标与约束。

这不是「模型不够快」，而是**控制论上的采样率匹配**：战略层与反射层本来就该在不同时间尺度运行。

### 4.5 带宽

| 场景 | 码率 | 60 s 流量 | 备注 |
|---|---:|---:|---|
| 1080p60 HEVC | 8 Mbps | 60 MB | 本地环/切片 |
| 1080p60 HEVC | 12 Mbps | 90 MB | 文本/UI 更清晰 |
| 1440p60 HEVC | 16–20 Mbps | 120–150 MB | 4K 显示器降采样 |
| 4K60 HEVC | 35–45 Mbps | 263–338 MB | 不建议默认开启 |
| 1080p30 H.264 | 4–6 Mbps | 30–45 MB | 兼容性优先 |

如果走远程链路（跨设备/VM），还要叠加传输加密、重传、抖动缓冲；此时应发送**事件时间轴 + 关键帧**，而不是原始视频流。

### 4.6 测算的边界

- 以上是**规则测算**，不是对本机 API 的计费实测。
- 不同模型版本、tier、`detail`、`media_resolution` 会改变系数；报告中的公式可复算，系数需按版本更新。
- 图像内容（文字密度、压缩噪声）不会改变 patch 数，但会改变 OCR/检测的成功率。
- 真实延迟必须按 `docs/performance.md` 的分层口径实测：fixture、MCP 进程、离屏转换、真实 native 不能混为一谈。

---

## 5. 多模态模型处理动态视觉流的实践

### 5.1 三条技术路线

| 路线 | 输入 | 优点 | 缺点 | 适用 |
|---|---|---|---|---|
| A. 稀疏关键帧/拼图 | 1–16 张图 | 坐标可 grounding、成本可控、可审计 | 可能漏瞬态；依赖抽帧质量 | 桌面操作、UI 过渡、证据回放 |
| B. 结构化事件 + ROI | JSON + 少量图 | 极省 token、时间边界清晰、可程序化 | 语义分类器可能错；需要工程 | RWI 默认、长时段监控、游戏 HUD |
| C. 原生视频 | 视频文件/流 | 时间连续、模型原生理解、最省事 | 默认 1 fps、无坐标、贵、不可审计 | 视频内容理解、演示回放 |

**推荐组合**：B 为主，A 为证据，C 为可选补充。

### 5.2 原生视频的真实成本与限制

Gemini 文档（A，[S20]）给出的关键事实：

- 默认 **1 fps** 采样；音频 1 Kbps 单声道；每秒加时间戳。
- 默认 **70 token/帧**；high resolution **280/帧**；Gemini 3 以前是 258/帧，low 66/帧。
- 自定义 fps 范围 `(0, 24]`；低于 1 fps 适合低运动长视频；高 fps 适合快速动作。
- 1,048,576 token 上下文，标准分辨率约 25 分钟。
- 官方明确提醒：**快速动作序列可能因 1 fps 采样丢失细节**，必要时放慢视频。

这意味着：

- 60 秒 1 fps = 4,500 token，确实便宜；
- 但 300 ms 的弹窗在 1 fps 下大概率只出现在 0 或 1 帧，模型无法判断「它出现过又消失」；
- 24 fps 能捕捉，但 108,000 token/分钟，且模型仍不保证逐帧时序推理。

### 5.3 关键帧选择的研究证据

VideoAgent（A，[S45]）把 LLM 当作「检索代理」，用视觉工具迭代定位关键信息；在 EgoSchema / NExT-QA 上分别用平均 **8.4 / 8.2 帧** 达到 54.1% / 71.3% zero-shot。这个结果说明：

> 对长视频，**选对 8 帧**比「均匀塞 100 帧」更有效，也更便宜。

它不是 RWI 的直接实现，但验证了「关键帧检索」这条路线的合理性。RWI 的差异是：关键帧不是由 LLM 反复试错选出来的，而是由端侧事件检测器**在线**选出来的。

### 5.4 Set-of-Mark 与坐标 grounding

Set-of-Mark（SoM，A，[S44]）用分割模型把图像切成区域，再叠加字母/数字/框，让 GPT-4V 能引用「区域 3」而不是猜坐标。RWI 的对应做法：

- 关键帧上叠加 ROI id / 事件 seq；
- 事件 JSON 里给出 `roi` 与 `keyframe` 引用；
- 让模型输出「事件 42 的 Don't Save 按钮」，再由端侧映射到坐标。

这比让模型直接输出像素坐标更可靠，也更适合跨分辨率。

### 5.5 上下文预算分配（建议）

以 128k 上下文为例（D）：

| 部分 | 预算 | 说明 |
|---|---:|---|
| 系统提示 + 工具定义 | 8–12k | 固定 |
| 当前窗口/任务状态 | 2–4k | 结构化 |
| 事件时间轴（60 s） | 3–5k | 40 事件 |
| 关键帧/拼图 | 3–6k | 4–8 张 |
| 历史摘要 | 4–8k | 滚动 |
| 留给推理/输出 | 其余 | 不要塞满 |

目标：**一次 60 秒回看 ≤ 12k token**，其中视觉 ≤ 6k。超过时应触发「分层摘要」而不是继续堆图。

### 5.6 一个反直觉的结论

「给模型更多帧」并不线性提升理解，反而可能因为**注意力稀释**降低关键事件 recall。VideoAgent 用 8 帧、RWI 事件时间轴用 6–8 个关键帧，都是同一方向：**先选，再看**。

端侧的价值不是「替模型看」，而是「替模型决定看哪里」。

---

## 6. 游戏实时交互：为什么它比桌面难一个量级

### 6.1 五个本质差异

#### 差异 1：没有无障碍树（No AX/UIA/DOM）

桌面应用通常暴露 UI Automation（Windows）、Accessibility（macOS）或 DOM（浏览器），RWI 可以用「元素 + 角色 + 名称」定位。3D 游戏把世界渲染到 swapchain（DirectX/Metal/Vulkan），**没有一个语义层告诉你「这是敌人」「这是血条」**。

Cradle（A，[S23]）把这一点作为设计前提：

> 用截图作为输入、键盘鼠标作为输出，不依赖任何内置 API。

UI-TARS（A，[S26]）与 OmniParser（A，[S28]）同样是「纯视觉」：前者端到端截图→动作，后者把截图解析成结构化元素。它们的存在本身就是「没有可靠树」的工程证据。

**RWI 含义**：游戏路径不能假设 `resolve`/`focus_element`；必须走视觉 grounding（模板、检测、OCR、坐标）。

#### 差异 2：相对 HID 指针（Relative Raw Input）

桌面点击是绝对坐标：`(x, y)`。3D 游戏相机/瞄准通常是**相对位移**：`dx, dy`，而且来自 Raw Input / DirectInput，可能绕过系统指针加速。

微软文档（A，[S10]–[S12]）明确：

- `MOUSEINPUT.dx/dy` 在未设置 `MOUSEEVENTF_ABSOLUTE` 时表示「自上次事件以来的相对移动」；
- 相对移动会受 **鼠标速度与两个阈值** 影响（即指针加速）；
- `MOUSEEVENTF_ABSOLUTE` 使用 0–65535 归一化坐标映射到桌面。

macOS 的 `CGEventField` 也定义了 `kCGMouseEventDeltaX` / `kCGMouseEventDeltaY`（A），说明相对增量是事件模型的一等字段。

**工程后果**：

- 用绝对坐标「瞬移」到目标，在游戏里会触发相机猛转/被反作弊注意；
- 必须按帧发送小步长相对增量，并做**闭环校准**；
- OS 指针加速会破坏「1 count = 固定角度」的假设，必须测量或关闭加速；
- 游戏如果读 Raw Input，注入路径是否被同等对待需要逐游戏验证，不能假设。

#### 差异 3：高帧率状态变化

60 Hz 显示器每 16.7 ms 一帧；120 Hz 8.3 ms；144 Hz 6.9 ms；240 Hz 4.2 ms（C）。游戏状态（准星、敌人、弹道、HUD）在这些时间尺度上变化。

1 Hz 截图 = 每 60–240 帧看一次。对于「瞄准/闪避/连招」这类任务，信息论上就不可能。

#### 差异 4：延迟敏感

VPT（A，[S34]）用**原生鼠标键盘 20 Hz** 作为动作接口训练 Minecraft 行为先验；这不是随便选的数字，而是「人能操作的最低离散率」附近。

π0（A，[S39]）在机器人上做到 **50 Hz** 执行，每 **0.5 s** 重规划（50 Hz 时执行 25 步）；20 Hz 机器人每 **0.8 s** 重规划（16 步）。Helix（B，[S43]）用 **7–9 Hz 的 S2** + **200 Hz 的 S1**。

这些数字共同说明：**反射层必须是几十到几百 Hz，语义层可以是 1–10 Hz**。

#### 差异 5：反作弊与合法性红线

BattlEye 官方页面（B）宣称「没有不可检测的私服 hack」，并持续更新检测；这类反作弊通常运行在内核/游戏进程边界，主动识别注入、异常输入、调试、内存修改。

RWI 的红线（建议写入产品策略）：

- 不读游戏内存、不注入 DLL、不 hook 图形/输入 API、不伪造硬件 ID；
- 不绕过反作弊、不篡改游戏文件、不利用漏洞；
- 只使用 OS 公开输入 API（SendInput/CGEvent）与公开屏幕采集 API；
- 在线竞技游戏默认**拒绝**自动化；仅在用户明确授权、游戏 ToS 允许的模式（单机/离线/自带 bot 接口）下运行；
- 任何「游戏模式」都要有可见指示、可随时停止、默认限时。

> 这不是技术限制，而是产品与法律边界。RWI 不应成为「游戏外挂运行时」。

### 6.2 开源/公开项目对标

| 项目 | 年份 | 输入 | 动作空间 | 时间尺度 | 开放程度 | 对本课题的启示 |
|---|---|---:|---|---|---|---|
| **Cradle** | 2024 | 截图 | 键盘/鼠标（代码） | LLM 规划 + 低层执行 | 开源（BAAI-Agents/Cradle） | 证明「纯截图 + 键鼠」可跨 4 款商业游戏、5 个软件、OSWorld；模块化（信息收集、反思、任务推断、技能管理、动作规划、记忆） |
| **SIMA / SIMA 2** | 2024–2025 | 截图 + 语言 | 键鼠/手柄 | 学习策略 | 论文/博客，未开放权重 | SIMA 2 基于 Gemini，跨 3D 虚拟世界；强调「通用具身代理」而非单游戏脚本 |
| **UI-TARS** | 2025 | 截图 | 统一 GUI 动作 | 端到端 | 开源（bytedance/UI-TARS） | OSWorld 24.6（50 步）/22.7（15 步），高于 Claude 22.0/14.9；AndroidWorld 46.6 vs GPT-4o 34.5 |
| **OmniParser** | 2024 | 截图 | 元素框 + 语义 | 视觉解析 | 开源（microsoft/OmniParser） | 把截图解析成可交互元素，显著提升 GPT-4V 的 grounding；RWI 可用同类思路做 ROI 语义 |
| **OSWorld** | 2024 | 截图 | 键鼠 | 基准 | 开源（xlang-ai/OSWorld） | 369 个真实桌面任务，跨 Ubuntu/Windows/macOS；是桌面 agent 的公共标尺 |
| **Voyager** | 2023 | 游戏状态/截图 | 代码 API | LLM 技能库 | 开源（MineDojo/Voyager） | 自动课程 + 技能库 + 迭代提示；3.3× 独特物品、2.3× 距离、15.3× 科技树速度 |
| **VPT** | 2022 | 视频 | 键鼠 20 Hz | 行为克隆 | 论文/部分开放 | 用未标注视频 + 逆动力学预训练；证明 20 Hz 原生接口可学 |
| **NitroGen** | 2026 | 视频 | 视觉-动作 | 行为克隆 | 开源（MineDojo/NitroGen） | 40,000 小时、1,000+ 游戏；跨游戏迁移最高 52% 相对提升 |
| **JARVIS-1** | 2023 | 多模态 | 控制器 | LLM 计划 | 论文/代码 | 多模态记忆 + 目标条件控制器；Minecraft 长程任务 |
| **GameNGen** | 2024 | 帧 + 动作 | 生成下一帧 | 20 fps | 论文 | DOOM 实时神经模拟，PSNR 29.4；说明「生成式世界模型」可实时，但不适合作为控制底座 |
| **π0** | 2024 | 图像 + 语言 + 状态 | 连续动作 | **50 Hz**，0.5 s 重规划 | 开源（openpi） | 双速率/action chunk 的最强工程证据 |
| **GR00T N1** | 2025 | 视觉 + 语言 | 人形动作 | 双系统（System 2 VLM + System 1 DiT） | 开源（NVIDIA/Isaac-GR00T） | 双系统架构在机器人上成立；RWI 可借鉴「慢思考 + 快反射」 |
| **Helix** | 2025 | 视觉 + 语言 | 上半身动作 | **S2 7–9 Hz + S1 200 Hz** | 闭源（Figure） | 分层频率的极端案例；证明 200 Hz 反射层可与 8 Hz 语义层共存 |

#### 6.2.1 对标结论

1. **纯视觉是可行主线**：Cradle、UI-TARS、OmniParser 都不依赖 AX 树。
2. **端到端模型不是唯一解**：Cradle 用 LLM + 模块 + 代码，Voyager 用技能库，NitroGen 用行为克隆；RWI 应先做基础设施，不押注单一模型。
3. **时间尺度必须分层**：π0/Helix/GR00T 都给出「慢语义 + 快动作」的结构，而不是「一个大模型端到端 60 Hz」。
4. **基准要真实**：OSWorld 369 任务、Cradle 的 4 游戏 + 5 应用，都是比合成 fixture 更强的证据；RWI 的验收也应分层。

### 6.3 双速率分层：证据与设计

#### 6.3.1 证据链

| 系统 | 慢层 | 快层 | 关键数字 |
|---|---|---|---|
| Figure Helix | S2 VLM | S1 visuomotor | 7–9 Hz / **200 Hz** |
| π0 | VLM + flow matching | action chunk | **50 Hz** 执行；**0.5 s**（25 步）或 **0.8 s**（16 步）重规划 |
| GR00T N1 | System 2 VLM | System 1 DiT | 双系统端到端联合训练 |
| VPT | 行为先验 | 键鼠策略 | **20 Hz** 原生接口 |
| RWI 目标 | LLM 0.5–2 Hz | 本地感知/反射 30–60 Hz | 目标 p95 ≤ 60 ms |

#### 6.3.2 分层架构

```text
┌──────────────────────────────────────────────────────────────────┐
│ L5  Strategic Planner (LLM / VLM)          0.5–2 Hz              │
│  - 读事件时间轴、关键帧、任务状态                                  │
│  - 输出：goal, constraints, skill, valid_until, abort_condition   │
└───────────────────────────────┬──────────────────────────────────┘
                                │ control program (JSON, TTL)
┌───────────────────────────────▼──────────────────────────────────┐
│ L4  Tactical Policy (optional small model / behavior tree) 5–15 Hz│
│  - 选择技能、参数、目标 bbox；处理失败重试                         │
└───────────────────────────────┬──────────────────────────────────┘
                                │ intent (dx/dy, buttons, target)
┌───────────────────────────────▼──────────────────────────────────┐
│ L3  Reflex Controller (device-local)        30–60 Hz             │
│  - 相对指针 PID/追踪、准星保持、路径跟随、deadman                  │
│  - 直接调用 OS 输入；不经过 MCP 往返                               │
└───────────────────────────────┬──────────────────────────────────┘
                                │
┌───────────────────────────────▼──────────────────────────────────┐
│ L2  Perception (device-local)               30–60 Hz             │
│  - 帧差、ROI、光流、模板、OCR、HUD 数字                            │
│  - 输出 StreamState + events                                      │
└───────────────────────────────┬──────────────────────────────────┘
                                │
┌───────────────────────────────▼──────────────────────────────────┐
│ L1  Capture (SCK / WGC)                     30–60 Hz             │
│  - GPU surface, monotonic timestamp, ring buffer                  │
└──────────────────────────────────────────────────────────────────┘
```

#### 6.3.3 控制程序（control program）而不是逐帧工具调用

LLM 不应每 16 ms 调一次 MCP。它应该下发一个**有有效期、可中断、可审计**的控制程序：

```json
{
  "schema": "rwi.control.program.v1",
  "program_id": "ctl_01J8Z3K4",
  "lease_id": "lease_01J8Z3K4",
  "window_id": "win_0x1A2B",
  "created_ms": 12844500112233,
  "valid_until_ms": 12844500117233,
  "hz": 60,
  "policy": {
    "kind": "track_bbox",
    "target": { "bbox": [812, 146, 96, 96], "template_sha256": "…" },
    "controller": { "kp": 0.35, "kd": 0.08, "max_step_px": 24, "deadzone_px": 2 },
    "buttons": { "fire": false }
  },
  "safety": {
    "stop_on_focus_loss": true,
    "stop_on_lease_expiry": true,
    "stop_on_user_input": true,
    "max_duration_ms": 5000,
    "deadman": true
  }
}
```

设备代理在本地以 60 Hz 执行；LLM 通过 `control_status` 以 1–2 Hz 读取进度/失败原因，必要时 `control_stop` 或下发新程序。

这解决了三个问题：

1. **延迟**：高频环不经过网络/MCP。
2. **可中断**：TTL、focus loss、user input、deadman 都能立即停。
3. **可审计**：程序是数据，不是任意代码；每个控制周期可记录 `seq`、误差、输出。

#### 6.3.4 相对指针控制律（建议）

```text
error = target_center - crosshair_center      (像素)
cmd   = kp * error + kd * (error - prev_error)
cmd   = clamp(cmd, -max_step, +max_step)
if |error| < deadzone: cmd = 0
send_relative(dx=cmd.x, dy=cmd.y)
```

关键工程点：

- `kp/kd` 必须按游戏灵敏度校准，不能一套参数通吃；
- `max_step` 防止大跳变；
- `deadzone` 防止抖动；
- 每帧记录 `error` 与 `cmd`，用于离线调参；
- 如果连续 N 帧误差不降，触发 `track_lost`，交回上层，不要盲目积分。

#### 6.3.5 action chunk 与中断

π0 的 action chunk 是「一次推理，执行多步」；它降低推理频率，但带来一个风险：**chunk 执行期间无法响应突变**。π0 选择 open-loop 执行 chunk，每 0.5 s 重规划。

RWI 的对应设计：

- 快层持续闭环（每帧都可修正），不执行开环 chunk；
- 如果使用学习策略输出 chunk，必须允许「新观测 → 取消剩余 chunk」；
- `valid_until_ms` + `expected_state_hash`：状态偏离即取消；
- 任何取消都记录，不静默重放。

### 6.4 相对指针的跨平台语义

| 平台 | API | 语义 | 注意 |
|---|---|---|---|
| Windows | `SendInput` + `MOUSEINPUT` | `dx/dy` 相对；`MOUSEEVENTF_ABSOLUTE` 绝对 | 受鼠标速度/阈值影响；UIPI 可能阻止跨完整性级别注入 |
| Windows | Raw Input（读） | `WM_INPUT` 原始 HID | 游戏常用；RWI 只读不需要，写仍走 SendInput |
| macOS | `CGEvent` + `kCGMouseEventDeltaX/Y` | 事件字段含相对增量 | 系统指针加速；需校准；辅助功能权限 |
| 游戏内 | 引擎相机 | 通常 `delta * sensitivity` | 不同游戏灵敏度/加速曲线不同 |

**校准流程（建议）**：

1. 在目标窗口内，发送已知 `dx=+K`，等待稳定；
2. 用屏幕观测（准星/光标）测量实际位移 `Δx`；
3. 重复 `K` 与 `2K`，判断是否线性（是否开启加速）；
4. 拟合 `scale = Δx / K`；若非线性，记录分段曲线或要求用户关闭加速；
5. 保存 `calibration_id`，绑定窗口/游戏/分辨率；分辨率变化则失效。

验收标准（D）：

- 线性模式下，100 次随机 `dx∈[-20,20]` 的位移误差 **≤2% 或 ≤2 px**；
- 非线性模式下，误差 **≤5%**，且必须标记 `accelerated=true`；
- 焦点丢失后 1 帧内停止；
- 不产生反向/过冲（overshoot ≤1 步）。

### 6.5 反作弊与合法性：产品红线

建议把以下规则写进 RWI 的「游戏模式」策略，而不是留给调用方：

1. **默认拒绝在线竞技游戏**；需要用户显式选择「单机/离线/允许自动化的私服」。
2. **不提供**内存读取、DLL 注入、驱动加载、硬件伪装、反作弊绕过能力。
3. **不隐藏**自动化：游戏模式运行时显示可见指示（悬浮标/菜单栏图标）。
4. **可随时停止**：全局热键/按钮，停止后不再发送输入。
5. **限时/限额**：默认单次 ≤5 分钟，需续期；防止挂机。
6. **不采集**游戏账号、聊天、支付等敏感区域；窗口绑定 + 区域裁剪。
7. **遵守 ToS**：在文档中明确「用户负责确认游戏条款」；产品不鼓励违规。

这不是「保守」，而是避免把整个 RWI 项目变成外挂基础设施。技术上能做的，不等于产品该做。

### 6.6 游戏场景的验收难点

| 难点 | 为什么难 | 建议 |
|---|---|---|
| 无真值 | 游戏不暴露内部状态 | 用可控测试游戏/录像回放 + 人工标注 |
| 反作弊 | 不能在生产账号测试 | 离线/私服/单机；不碰在线竞技 |
| 帧率抖动 | GPU/CPU 负载变化 | 记录 `delivered_fps`，按 p95 验收 |
| 分辨率/缩放 | DPI/全屏/无边框 | 绑定窗口 + 客户区坐标 + 校准 |
| 输入加速 | OS/游戏双重曲线 | 校准 + 关闭加速 + 闭环 |
| 模型漂移 | 游戏更新/皮肤/UI | 模板可热更新；失败回退到视觉 grounding |

---

## 7. 面向 RWI 的分阶段演进 RFC

### 7.1 设计原则（不可妥协）

1. **传输与业务解耦**：流能力不能依赖某个业务任务、窗口标题、文档内容或 oracle。
2. **读写授权分离**：只读 `observe_stream` / `ring_buffer_digest` 受有界 **只读 `ViewGate`** 管控，不持有 `DesktopDomain:X` 写租约；只有 `relative_pointer` / `pointer_calibrate` / `control_start` / `control_stop` 才要求写租约与单调 fencing token。
3. **身份与代际绑定**：每个响应携带 ADR 0008 §D7 的 `Identity`、`display_generation`、`window_generation` 与 `assurance`；代际不匹配即暂停/关闭，不允许跨代际继续使用旧事件或旧坐标。
4. **有界**：帧率、分辨率、时长、事件数、内存、切片大小都有硬上限；超限降级，不无限增长。
5. **不重放**：写操作必须携带持久 `request_id`，返回服务签发 `operation_ref`；重连、超时、部分成功都不重发输入，不确定状态交回上层。
6. **输入 ≠ 达成**：`relative_pointer` 的确认只代表「事件已插入」，目标是否达成仍由独立观测验证。
7. **可审计**：每个事件、关键帧、控制周期都有 `seq / ts / score / evidence`；不产生「黑箱结论」。
8. **默认最小权限**：屏幕采集需授权；默认不落盘；游戏模式默认拒绝在线竞技。

### 7.2 能力矩阵：现状 vs 目标

| 能力 | 现状 | 目标 | 阶段 |
|---|---|---|---|
| 单帧观测 | `computer.observe` / `capture_visual` | 保留 | — |
| 持续流 | 无 | `computer.observe_stream` / `stream_poll` / `stream_close` | P1 |
| 事件时间轴 | 无（只有 `changed_ratio`） | `rwi.stream.timeline.v1` | P0/P1 |
| 关键帧拼图 | 无 | `contact_sheet` | P0 |
| 环形回溯 | 无 | `computer.ring_buffer_digest` | P2 |
| 相对指针 | 无（只有绝对点） | `computer.relative_pointer`（opt-in） | P3 |
| 指针校准 | 无 | `computer.pointer_calibrate`（opt-in） | P3 |
| 本地控制环 | 无 | `computer.control_start/status/stop` | P4 |
| 学习策略 | 无 | 可选 VLA/行为克隆 | P5 |

### 7.2.1 共享契约（ADR 0002 / 0003 / 0008 §D7）

> 契约依据：[ADR 0003 执行引用与耐久请求身份](../adr/0003-execution-reference-and-durable-request-identity.md) [S63]，以及 Track C 在 `AUDIT-20261211-002` 中引用的 ADR 0008 §D7 [S64]。

#### 只读响应绑定（所有流式观测/摘要必填）

```json
"binding": {
  "identity": {
    "host": "macos-15.6-arm64",
    "guest": null,
    "session": "console",
    "seat": "seat-1",
    "desktop": "desk-1"
  },
  "window_id": "win_0x1A2B",
  "display_generation": 12,
  "window_generation": 37,
  "assurance": "derived"
}
```

- `identity`：与 `rwi_core::Identity` 一致的五元组 `host/guest/session/seat/desktop`，不是自造路由标签。
- `display_generation`：显示拓扑/分辨率/缩放/排列变化时单调递增；流打开时记录，响应回显；变化即暂停。
- `window_generation`：绑定窗口的原生生命周期代际（创建/销毁/重绑）单调递增；不是内容版本号。
- `assurance: "derived"`：明确表示事件、ROI、关键帧、拼图均由像素**派生**，不是 AX/UIA 原生证明，也不是 `native-attested` 截图。

#### 写操作信封（所有变更类工具必填）

```json
{
  "request_id": "req_01J8Z3K9",
  "lease_id": "lease_01J8Z3K4",
  "fencing_token": 42
}
```

- `request_id`：调用方生成的**耐久逻辑副作用** id；去重命名空间是「设备 + 真实认证主体」，不得混入 agent/context epoch。同一 `request_id` 重试命中同一条耐久记录，并保留原 `operation_ref` 作为证据，但不重放输入、不复活已过期执行实例；同 id 不同参数必须 `request_id_conflict` 拒绝。
- `operation_ref`：**服务签发**的一次执行实例引用，绑定 device、认证 principal、agent instance/epoch、context generation 与不可复用 nonce；调用方不得自行拼接。写操作与只读执行都返回它；`computer.cancel` 只接受它。
- `fencing_token`：绑定 `DesktopDomain:X` 写租约的单调令牌；新租约递增，旧令牌在派发前被拒绝（`stale_fencing_token`），防止过期写者继续注入。
- 只读流不携带 `lease_id`/`fencing_token`；写工具不接受 `view_gate` 代替写租约。

### 7.3 Phase 0：`rwi-imaging` 纯 Rust 运动原语（1–2 周）

**目标**：不引入 OpenCV/C 依赖，先把「变化 → ROI → 事件」的确定性内核做出来。

#### 7.3.1 新增模块

```text
crates/rwi-imaging/src/motion/
├── mod.rs          // 公共类型与预算
├── diff.rs         // 分块帧差、ROI、连通域
├── ssim.rs         // 8×8 灰度 SSIM-lite
├── phash.rs        // 64-bit DCT pHash
├── flow.rs         // 轻量块匹配/稀疏光流（可选）
└── sheet.rs        // contact sheet / ROI crop
```

#### 7.3.2 核心类型

```rust
pub struct MotionConfig {
    pub tile: [u32; 2],          // 例如 32×18
    pub stride: u32,             // 采样步长 1/2/4
    pub tau_tile: f32,           // 0.02–0.04
    pub min_changed_tiles: u32,  // 2
    pub min_roi_ratio: f32,      // 0.003
    pub max_rois: usize,         // 8
}

pub struct FrameDelta {
    pub changed_ratio: f32,
    pub tiles: Vec<TileScore>,
    pub rois: Vec<Rect>,
    pub bbox: Option<Rect>,
}

pub fn diff_tiled(prev: &Raster, curr: &Raster, cfg: &MotionConfig) -> Result<FrameDelta>;
pub fn ssim_lite(prev: &Raster, curr: &Raster, roi: Rect) -> Result<f32>;
pub fn phash64(raster: &Raster) -> Result<u64>;
pub fn contact_sheet(frames: &[Raster], cols: u32, tile: [u32; 2]) -> Result<Raster>;
```

#### 7.3.3 验收

- 纯函数、无平台 FFI、无新 C 依赖；
- 对 1920×1080 输入，`diff_tiled(stride=4)` P95 ≤ 2 ms（M 系列/现代 x86，C/D）；
- 单元测试覆盖：尺寸不一致、空图、单 tile 变化、全屏变化、ROI 合并、pHash 去重；
- `cargo test -p rwi-imaging`、`cargo clippy -p rwi-imaging -- -D warnings` 通过。

**不做**：OCR、模型推理、平台采集。这些留给上层。

### 7.4 Phase 1：`computer.observe_stream`（2–3 周）

#### 7.4.1 工具契约

```json
// 打开只读流：ViewGate 授权，不要求写租约
{
  "tool": "computer.observe_stream",
  "window": { "id": "win_0x1A2B" },
  "view_gate": { "id": "vg_01J8Z3K4", "sequence": 1, "expires_in_ms": 60000 },
  "expected": { "display_generation": 12, "window_generation": 37 },
  "fps": 10,
  "max_edge": 1280,
  "region": null,
  "detectors": ["tile_diff", "scene_cut", "window_topology", "ocr_change"],
  "ttl_ms": 60000
}

// 响应
{
  "operation_ref": "op_01J8Z3K4A1",
  "stream_id": "str_01J8Z3K4",
  "binding": {
    "identity": {
      "host": "macos-15.6-arm64", "guest": null,
      "session": "console", "seat": "seat-1", "desktop": "desk-1"
    },
    "window_id": "win_0x1A2B",
    "display_generation": 12,
    "window_generation": 37,
    "assurance": "derived"
  },
  "effective_fps": 9.8,
  "resolution": [1280, 720],
  "keyframe": {
    "t_ms": 0,
    "artifact": "artifact://stream/str_01J8Z3K4/kf_0000.png",
    "sha256": "…"
  },
  "health": { "dropped_frames": 0, "encode": "none" }
}
```

```json
// 轮询：ViewGate 以单调 sequence 续期；过期即暂停
{
  "tool": "computer.stream_poll",
  "stream_id": "str_01J8Z3K4",
  "view_gate": { "id": "vg_01J8Z3K4", "sequence": 2, "expires_in_ms": 60000 },
  "cursor": 0,
  "max_events": 32
}

// 响应
{
  "operation_ref": "op_01J8Z3K4A2",
  "cursor": 14,
  "binding": {
    "identity": {
      "host": "macos-15.6-arm64", "guest": null,
      "session": "console", "seat": "seat-1", "desktop": "desk-1"
    },
    "window_id": "win_0x1A2B",
    "display_generation": 12,
    "window_generation": 37,
    "assurance": "derived"
  },
  "events": [ /* rwi.stream.timeline.v1 events */ ],
  "health": { "delivered_fps": 9.7, "dropped_frames": 3, "lag_ms": 42 }
}
```

```json
{ "tool": "computer.stream_close", "stream_id": "str_01J8Z3K4" }
// → { "operation_ref": "op_01J8Z3K4A3", "closed": true, "reason": "client" }
```

`view_gate` 语义：

- **adapter 绑定**：`id` 由 adapter/Host 视图绑定注入（对齐 `computer.live` 的 `host_view_id`），模型不能自造；`sequence` 单调递增，重放/回退的 sequence 被拒绝。
- **只读**：只授予「观察这个绑定窗口的像素流」的权限，不授予输入、所有权、前台切换或写租约。
- **有界**：`expires_in_ms` 最大 60 s（相对请求接收时刻）；每次 `stream_poll` 必须用递增 `sequence` 续期；过期进入 `PAUSED`，不发输入、不继续采集。`id/sequence` 语义与 `computer.live` 的 `ViewGate` 一致，但这里的 TTL 是流授权上限，不复用 1500 ms 的可视租约。
- **代际绑定**：`id` 绑定 adapter 的 view 绑定；`display_generation`/`window_generation` 任一变化即使 `view_gate` 未过期也必须暂停并重新授权。
- **与写并发**：只读流不占用 `DesktopDomain:X` 写租约；`read_admission` 以有界队列（现实现的 `LIMIT=8`、`WAIT=5s`）限制并发读，不阻塞写。

#### 7.4.2 后端实现

macOS：

- `SCShareableContent` 取窗口；
- `SCContentFilter(desktopIndependentWindow:)`；
- `SCStreamConfiguration`：`width/height`（按 `max_edge`）、`minimumFrameInterval=1/fps`、`queueDepth=4–5`、`pixelFormat=420v`（编码）或 `BGRA`（像素算法）；
- `SCStream` + `addStreamOutput(.screen)`；
- 回调中只做「复制到有界队列/代理」，不阻塞 SCK 队列。

Windows：

- 复用 `capture_wgc.rs` 的 D3D11 设备与 `GraphicsCaptureItem` 创建；
- `Direct3D11CaptureFramePool.Create(..., num_buffers=3, ...)`；
- `FrameArrived` 中 `TryGetNextFrame`，按需 `CopyResource` 到 staging 或直接送编码器；
- 记录 `MinUpdateInterval`（若可用）与实际帧率。

#### 7.4.3 反压与预算

- 队列满：**丢最旧帧**，`dropped_frames += 1`；绝不阻塞采集回调。
- 事件队列满：丢最低分事件，`events_dropped += 1`。
- 每流最多 1 个消费者；多消费者需要显式 `stream_fork`（非本期）。
- `ttl_ms` 到期、`view_gate` 过期、`display_generation`/`window_generation` 失配、窗口销毁、前台丢失 → 自动暂停/关闭并发出 `stream.paused` / `stream.closed` 事件。
- 只读流不获取 `DesktopDomain:X` 写租约；读并发由 `read_admission` 的有界许可控制（`LIMIT=8`，等待上限 `5s`），写操作继续走独立租约。

#### 7.4.4 验收

- 1080p、10 fps、单窗口，连续 10 分钟无泄漏（RSS/FD/线程）；
- `delivered_fps` 与 `requested_fps` 偏差 ≤10%（非高负载）；
- 采集 CPU ≤3%（M 系列/现代 x86，D）；
- 事件时间戳单调、与 `monotonic_ns` 偏差 ≤2 ms；
- 关闭后 1 s 内释放所有 GPU/编码资源；
- `view_gate` 过期后 1 个轮询周期内进入 `PAUSED`，零采集、零输入；
- `display_generation`/`window_generation` 失配时暂停，不把旧事件续到新窗口；
- 响应 `binding.assurance` 恒为 `"derived"`，`identity` 五元组完整。

### 7.5 Phase 2：`computer.ring_buffer_digest`（3–4 周）

#### 7.5.1 工具契约

```json
{
  "tool": "computer.ring_buffer_digest",
  "stream_id": "str_01J8Z3K4",
  "view_gate": { "id": "vg_01J8Z3K4", "sequence": 3, "expires_in_ms": 60000 },
  "expected": { "display_generation": 12, "window_generation": 37 },
  "since_ms": -60000,
  "until_ms": 0,
  "triggers": ["window.disappear", "dialog.appear", "scene.cut"],
  "max_events": 64,
  "max_keyframes": 8,
  "include_clip": true,
  "clip_ms": 4000,
  "include_contact_sheet": true
}
```

响应：

```json
{
  "operation_ref": "op_01J8Z3K4B1",
  "schema": "rwi.stream.digest.v1",
  "binding": {
    "identity": {
      "host": "macos-15.6-arm64", "guest": null,
      "session": "console", "seat": "seat-1", "desktop": "desk-1"
    },
    "window_id": "win_0x1A2B",
    "display_generation": 12,
    "window_generation": 37,
    "assurance": "derived"
  },
  "timeline": { /* rwi.stream.timeline.v1；binding 同源同值 */ },
  "contact_sheet": {
    "artifact": "artifact://stream/str_01J8Z3K4/sheet_0001.png",
    "cols": 4, "rows": 2, "tile": [480, 270]
  },
  "clip": {
    "artifact": "artifact://stream/str_01J8Z3K4/clip_0001.mp4",
    "t_ms": 40120, "dur_ms": 4000, "bytes": 1843200, "sha256": "…"
  },
  "cost": { "events": 14, "keyframes": 6, "estimated_tokens": 3454 }
}
```

`ring_buffer_digest` 是只读操作：不要求 `request_id`，但返回服务签发 `operation_ref`；`view_gate` 过期或代际失配时返回 `view_gate_expired` / `generation_mismatch`，不返回跨代际时间轴。

#### 7.5.2 实现要点

- 编码环：`VecDeque<Gop>`，按 GOP 淘汰；每 GOP 1–2 s IDR。
- 代理环：`VecDeque<ProxyFrame>`，固定容量；与编码环用同一 `monotonic_ns`。
- 切片：从编码环复制 `[t-2s, t+2s]` 的 GOP，封装 MP4；不重新编码（避免质量/延迟损失）。
- 事件索引：`BTreeMap<i64, Vec<EventId>>`，按时间范围查询。
- 预算：编码环 ≤180 MB、代理环 ≤160 MB、切片 ≤8 MB/次；超限拒绝并提示降级。

#### 7.5.3 隐私

- 默认仅内存；
- 落盘需 `RWI_STREAM_ARTIFACT_DIR` + 显式 `include_clip`；
- 文件名不含窗口标题/用户名；TTL 默认 10 分钟；
- 删除是同步的（不能只删索引）；
- `ring_buffer_digest` 只延长只读 `view_gate`，不延长任何写租约；`view_gate` 过期后不再返回新切片。

#### 7.5.4 验收

- 60 s 回看 P95 ≤200 ms（不含模型）；
- 事件召回 ≥90%、精确率 ≥85%（30 段标注集）；
- 切片可被 `ffprobe` 解析，时长误差 ≤1 帧；
- 无内存增长（30 分钟环回）；
- 窗口销毁后 `digest` 仍可返回已缓存片段（若 artifact 仍在 TTL 内），否则明确 `expired`；
- `view_gate`/代际失配时明确拒绝，不拼接跨窗口或跨显示代际的事件；
- 响应含完整 `Identity`、`display_generation`、`window_generation`、`assurance:"derived"`。

### 7.6 Phase 3：`computer.relative_pointer`（opt-in，2–3 周；不阻塞 P0–P2）

#### 7.6.1 工具契约

```json
{
  "tool": "computer.relative_pointer",
  "request_id": "req_01J8Z3K9",
  "lease_id": "lease_01J8Z3K4",
  "fencing_token": 42,
  "window": { "id": "win_0x1A2B" },
  "dx": 12,
  "dy": -3,
  "steps": 1,
  "interval_ms": 0,
  "raw": true,
  "clamp_px": 64,
  "calibration_id": "cal_01J8Z3K4"
}
```

响应：

```json
{
  "operation_ref": "op_01J8Z3K9C1",
  "accepted": true,
  "inserted": 1,
  "requested": [12, -3],
  "clamped": [12, -3],
  "observed_delta": [11.6, -2.9],
  "calibration": { "scale": 1.03, "accelerated": false },
  "fencing_token": 42,
  "verified": false
}
```

- `request_id` 是耐久逻辑副作用 id：同一 id 重试命中原耐久记录（含原 `operation_ref` 证据），不重复注入、不复活过期执行；同 id 不同参数返回 `request_id_conflict`。
- `lease_id` 必须是 `DesktopDomain:X` 写租约；`fencing_token` 必须等于该租约当前单调令牌，否则 `stale_fencing_token`，零派发。
- 本工具的 `verified` **恒为 `false`**；只有独立观测（`pointer_feedback` 或视觉差分）才能产生验证结论。工具不承诺目标达成。

#### 7.6.2 平台实现

- Windows：`SendInput` + `MOUSEINPUT{dx,dy,MOUSEEVENTF_MOVE}`；不设 `MOUSEEVENTF_ABSOLUTE`。
- macOS：构造 `CGEvent` 鼠标事件并设置 `kCGMouseEventDeltaX/Y`；若系统仍按绝对位置处理，则退化为「当前点 + delta 的绝对移动」，并用校准补偿。
- 发送前校验：窗口仍在前台、租约有效、坐标未越界、`steps ≤ max_steps`。
- 发送后：`pointer_feedback` 或屏幕观测返回 `observed_delta`；不重试。

#### 7.6.3 校准

```json
{
  "tool": "computer.pointer_calibrate",
  "request_id": "req_01J8Z3KA",
  "lease_id": "lease_01J8Z3K4",
  "fencing_token": 42,
  "window": { "id": "win_0x1A2B" },
  "samples": [4, 8, 16, 32],
  "repeats": 3
}
```

```json
{
  "operation_ref": "op_01J8Z3KAC1",
  "calibration_id": "cal_01J8Z3K4",
  "curve": [
    { "input": 4, "observed": 4.1 },
    { "input": 8, "observed": 8.3 },
    { "input": 16, "observed": 16.4 },
    { "input": 32, "observed": 33.0 }
  ],
  "linear": true,
  "accelerated": false,
  "fencing_token": 42
}
```

返回线性/分段曲线；写入 `calibration_id`，绑定 `window_id + 分辨率 + DPI + 游戏`。校准本身也是写操作（会移动指针），必须带 `request_id`/写租约/fencing。

#### 7.6.4 验收

- 100 次随机 delta，误差 ≤2% 或 ≤2 px（线性）；
- 焦点丢失 1 帧内停止；
- 无重复事件（`seq` 单调）；
- 不产生越界/反向跳变；
- 与绝对 `act` 共用写租约/前台校验；
- 同一 `request_id` 重试不重复注入；过期 `fencing_token` 零派发；
- `relative_pointer` 与 P0–P2 桌面回看 MVP 解耦，独立 opt-in feature flag。

### 7.7 Phase 4：本地控制环（4–6 周）

#### 7.7.1 工具契约

```json
// start
{
  "tool": "computer.control_start",
  "request_id": "req_01J8Z3KB",
  "program": {
    "schema": "rwi.control.program.v1",
    "program_id": "ctl_01J8Z3K4",
    "lease_id": "lease_01J8Z3K4",
    "fencing_token": 42,
    "window_id": "win_0x1A2B",
    "created_ms": 12844500112233,
    "valid_until_ms": 12844500117233,
    "hz": 60,
    "policy": { "kind": "track_bbox", "target": { "bbox": [812, 146, 96, 96] } },
    "safety": { "stop_on_focus_loss": true, "stop_on_user_input": true, "deadman": true }
  }
}

// start response
{
  "operation_ref": "op_01J8Z3KBD1",
  "program_id": "ctl_01J8Z3K4",
  "state": "RUNNING",
  "fencing_token": 42,
  "valid_until_ms": 12844500117233
}
```

```json
// status（只读）
{ "tool": "computer.control_status", "program_id": "ctl_01J8Z3K4" }

// status response
{
  "operation_ref": "op_01J8Z3KBD2",
  "program_id": "ctl_01J8Z3K4",
  "state": "RUNNING",
  "cycles": 1820,
  "last_error": null,
  "valid_until_ms": 12844500117233
}
```

```json
// stop：也是写操作
{
  "tool": "computer.control_stop",
  "request_id": "req_01J8Z3KC",
  "program_id": "ctl_01J8Z3K4",
  "lease_id": "lease_01J8Z3K4",
  "fencing_token": 42,
  "reason": "user"
}

// stop response
{ "operation_ref": "op_01J8Z3KBD3", "state": "STOPPED", "reason": "user", "zero_input_confirmed": true }
```

**契约要点**：

- `control_start` / `control_stop` 是变更类工具：必须 `request_id` + `DesktopDomain:X` 写租约 + 单调 `fencing_token`；返回服务签发 `operation_ref`。
- `control_status` 是只读工具：不要求 `request_id`，但仍返回 `operation_ref`。
- 同一 `request_id` 重试命中原耐久记录（含原 `operation_ref` 证据），不重复启动/停止；同 id 不同参数 `request_id_conflict`。
- 程序过期、fencing 失效、焦点丢失、用户输入抢占 → 停止；不自动重启、不重放。

#### 7.7.2 运行位置

- **必须在设备代理内**，与采集/输入同进程或同机低延迟 IPC；
- MCP 只负责下发程序与查询状态；
- 控制循环不调用 LLM、不访问网络、不写磁盘（除非显式审计）。

#### 7.7.3 安全

- `valid_until_ms` 到期自动停；
- `stop_on_focus_loss`、`stop_on_lease_expiry`、`stop_on_user_input`；
- `max_duration_ms` 硬上限；
- `deadman`：超过 N 帧没有新观测 → 停；
- `fencing_token` 失效或租约释放 → 停，且后续任何写请求零派发；
- 任何异常 → 停并返回 `control.stopped{reason}`；不自动重启；
- 停止后必须确认「零输入」再允许新 `program_id`；旧 `request_id` 不复用。

#### 7.7.4 验收

- 60 Hz 循环 jitter P95 ≤8 ms；
- 焦点丢失 → 停止 ≤1 帧；
- 1000 次 start/stop 无泄漏/残留输入；
- 控制程序过期后零输入；
- 断连/重连不重放。

### 7.8 Phase 5（可选）：学习策略

不作为 MVP。可行方向：

- 用事件时间轴 + 关键帧做行为克隆（NitroGen/VPT 路线）；
- 用 π0/GR00T 式 action chunk 做技能层；
- 用 Voyager 式技能库管理长程任务；
- 但必须先有 Phase 0–4 的采集/事件/控制基础设施，否则模型没有可靠输入。

### 7.9 数据模型与状态机

#### 7.9.1 流状态

```text
CREATED → OPENING → STREAMING → DEGRADED → PAUSED → CLOSING → CLOSED
                         │           │          │
                         │           │          ├─ view_gate 过期 / 代际失配 → 重新授权
                         │           │          └─ 前台丢失/窗口销毁 → CLOSING
                         │           └─ 丢帧/编码失败/队列满
                         └─ 只读 ViewGate 授权；不持有写租约
```

#### 7.9.2 控制程序状态

```text
VALID → RUNNING → (EXPIRED | STOPPED | FAILED)
```

任何终态都不可回到 RUNNING；重新开始必须是新 `program_id`。

#### 7.9.3 事件一致性

- `seq` 单调递增，跨重连不重用；
- 事件写入后不可变；修正用新事件 `kind=correction`；
- `cursor` 是事件序号，不是时间；调用方可以重放读取，但设备不重放输入。

### 7.10 工程量与依赖（D）

| 阶段 | 内容 | 人力（人日） | 主要依赖 | 风险 |
|---|---|---:|---|---|
| P0 | `rwi-imaging` motion 原语 | 5–8 | 无新依赖 | SSIM/pHash 正确性 |
| P1 | 流会话 + MCP 工具 | 10–15 | SCK / WGC | 帧率/队列/权限 |
| P2 | 环形缓冲 + digest | 12–18 | 硬件编码器、MP4 封装 | 编码兼容/内存 |
| P3 | 相对指针 + 校准 | 8–12 | SendInput / CGEvent | 加速曲线/游戏差异 |
| P4 | 本地控制环 | 15–25 | 设备代理调度 | 安全/抖动 |
| P5 | 学习策略 | 20+ | 数据/训练 | 不确定性高 |

**MVP（P0–P2，桌面动效回看）**：约 **27–41 人日**，2 人约 **3–5 周**（不含验收与跨平台打磨）。
**P3（`relative_pointer`，独立 opt-in）**：约 **8–12 人日**，不阻塞 MVP。
**完整（P0–P4）**：约 **50–78 人日**，2–3 人约 **6–10 周**。

这些是工程估算，不是承诺；实际取决于 macOS/Windows 原生调试与权限环境。

### 7.11 兼容与迁移

- 新工具默认 **feature-gated + 关闭**；不影响现有 `observe/act`。
- `computer.observe_stream` 不改变 `computer.observe` 的语义；两者可并存。
- `rwi.stream.timeline.v1` 是新增 schema，不复用 `VisualCapture`。
- 事件 artifact 使用现有 artifact 机制（`computer.artifact`）或新增 `artifact://stream/...`；不把 base64 塞进 MCP 响应。
- macOS 旧系统无 `SCScreenshotManager` 时，流路径仍可用 `SCStream`（12.3+）；Windows 旧版本 WGC 不可用时回退 DXGI（桌面级）。
- 所有新能力都要在 `tools/list` 中可发现，但不能在未授权时自动启动。
- 新工具响应统一携带 `operation_ref`；写工具统一要求 `request_id` + `fencing_token`；只读流统一使用 `view_gate` 与 `assurance:"derived"`。旧调用方不传这些字段时明确拒绝，不做静默兼容猜测。

### 7.12 安全、隐私、合规

| 风险 | 缓解 |
|---|---|
| 未经授权采集 | 只读 `ViewGate` + 前台 + 窗口绑定 + 系统权限；无 `view_gate` 不采集；写操作另用 `DesktopDomain:X` 租约 |
| 录屏泄露 | 默认内存；落盘 TTL；artifact 目录权限 0700；不写标题/用户名 |
| 游戏外挂 | 默认拒绝在线竞技；不注入/不读内存/不绕反作弊；可见指示 + 限时 |
| 输入误伤 | 焦点校验 + deadman + 用户输入抢占 + 立即停止 |
| 重放 | `request_id` 耐久去重 + `operation_ref` + `seq` + `valid_until`；不确定即停，不自动重试 |
| 供应链 | 不新增大型 C 依赖；编码用 OS 框架；Rust crate 审计 |

### 7.13 与现有架构的边界

- **MCP adapter 仍平台中立**：流工具是协议层，平台实现留在 `rwi-macos` / `rwi-windows`。
- **设备代理拥有原生执行与授权**：控制环不放进 MCP gateway。
- **业务 oracle 不进传输**：事件检测器是通用视觉原语，不知道「这是 Photoshop 还是游戏」。
- **不改变现有 lease/coordination**：写操作继续使用 `DesktopDomain:X` lease + fencing；只读流使用独立 `ViewGate`，不成为写租约的子资源，也不引入第二套输入授权。

---

## 8. 验收基准

> 依据项目约定：fixture 生命周期、真实 MCP 进程、离屏图像转换、真实原生操作是**不同测试口径**，不能互相替代。`docs/performance.md` 已明确合成 `observe` 不等于截图速度；本报告不重复这个错误。

### 8.1 分层验收矩阵

| 层 | 测什么 | 环境 | 通过标准（D） | 证据 |
|---|---|---|---|---|
| L0 单元 | 帧差/SSIM/pHash/ROI/拼图 | 纯 Rust，合成帧 | 断言正确、边界无 panic | `cargo test -p rwi-imaging` |
| L1 fixture | 事件状态机、去重、预算 | 离线 fixture，无原生 | 事件序列与标注一致 ≥95% | JSON 时间轴 + 断言 |
| L2 进程 | MCP 工具调用开销 | 真实 MCP stdio，零 native target | `stream_poll` P95 ≤5 ms | benchmark JSON |
| L3 离屏 | 编码/解码/切片 | 离线视频/合成帧 | 切片可解析、时长误差 ≤1 帧 | ffprobe + sha256 |
| L4 原生采集 | SCK/WGC 实际帧率/延迟 | **授权窗口**，不采集用户桌面 | `delivered_fps` 偏差 ≤10%；采集 CPU ≤3% | 原生日志 + 采样 |
| L5 原生控制 | 相对指针/控制环 | 授权测试窗口/单机游戏 | 误差 ≤2%；焦点丢失 ≤1 帧停止 | 轨迹 + 视频 |
| L6 端到端 | 60 s 回看问答 | 合成/录制场景 | 事件召回 ≥90%、答案正确率 ≥85% | 标注集 + 评分表 |

**禁止**：用 L2 合成数字宣称 L4 原生性能；用离线视频宣称实时游戏能力。

### 8.2 测试语料（建议 30 段）

| 类别 | 段数 | 场景 | 标注 |
|---|---:|---|---|
| 窗口生命周期 | 6 | 打开/关闭/最小化/切换/多显示器 | 事件边界、窗口 id |
| 对话框 | 5 | 保存/确认/错误/模态/非模态 | 文本、按钮、bbox |
| 瞬态覆盖 | 4 | toast/通知/加载/进度 | 起止时间、文本 |
| 视频/动效 | 5 | 镜头切换/淡入淡出/滚动/动画 | 场景边界、关键帧 |
| 游戏 HUD | 5 | 血条/弹药/准星/菜单/过场 | HUD 数值、准星位移 |
| 长时稳定 | 3 | 静态页面/空闲/光标闪烁 | 无误报 |
| 异常 | 2 | 权限拒绝/窗口销毁/编码失败 | 明确错误、无泄漏 |

每段 30–90 s，1080p/1440p 混合，60 Hz 录制；标注 JSON 与视频同目录。

### 8.3 指标与阈值

#### 8.3.1 事件质量

```text
recall    = TP / (TP + FN)
precision = TP / (TP + FP)
f1        = 2PR / (P + R)
```

- 事件级匹配：时间 IoU ≥0.5 且类别一致；
- 目标：recall ≥0.90、precision ≥0.85、F1 ≥0.87；
- 空闲误报：≤1 事件/分钟；
- 关键帧：≤12 张/分钟；重复率（pHash 汉明 ≤4）≤10%。

#### 8.3.2 性能

| 指标 | 目标 | 方法 |
|---|---:|---|
| 采集 CPU（1080p30） | ≤3% | 60 s 采样，扣除空闲 |
| 采集内存（120 s 环） | ≤340 MB | RSS 峰值 |
| `diff_tiled` P95 | ≤2 ms | 1920×1080，stride=4 |
| `stream_poll` P95 | ≤5 ms | 真实 MCP 进程 |
| 事件延迟（采集→事件） | P95 ≤80 ms | 注入已知变化，测时间差 |
| 控制环 jitter | P95 ≤8 ms | 60 Hz，10k 周期 |
| 60 s digest | P95 ≤200 ms | 不含模型 |

#### 8.3.3 成本

| 指标 | 目标 |
|---|---:|
| 60 s 事件时间轴 + 6 ROI | ≤5k token |
| 60 s 4×4 拼图 | ≤6.5k token |
| 单次切片 | ≤8 MB |
| 编码环 | ≤180 MB |
| 代理环 | ≤160 MB |

#### 8.3.4 安全

| 用例 | 期望 |
|---|---|
| `view_gate` 过期后 `stream_poll` | `view_gate_expired`，零采集；不触碰写租约 |
| 只读流运行期间并发写 | 写操作使用独立 `DesktopDomain:X` 租约；读流不阻塞写 |
| `display_generation`/`window_generation` 失配 | `generation_mismatch`，暂停/关闭，不返回跨代际事件 |
| 写工具 `fencing_token` 过期 | `stale_fencing_token`，零派发 |
| 同 `request_id` 重试 | 命中原耐久记录，返回原 `operation_ref` 证据；不重放输入、不复活过期执行 |
| 同 `request_id` 不同参数 | `request_id_conflict`，零派发 |
| 窗口失去前台 | 流暂停/关闭；控制环停止 |
| 断连重连 | 无重复输入、无重复事件；旧 `operation_ref` 不复活 |
| 用户输入抢占 | 控制环 1 帧内停止 |
| 未授权屏幕权限 | 明确 `permission_denied`，不降级偷采 |
| 在线竞技游戏 | 默认 `policy_denied`，需显式覆盖 |

### 8.4 证据产物

每次验收必须落盘：

- `evidence/stream-<id>/timeline.json`（时间轴）
- `evidence/stream-<id>/keyframes/*.png`（≤12 张）
- `evidence/stream-<id>/clip.mp4`（可选）
- `evidence/stream-<id>/metrics.json`（帧率、丢帧、延迟、CPU/RSS）
- `evidence/stream-<id>/README.md`（环境、版本、命令、结果、失败原因）

产物默认放 `work/` 或 `outputs/`，不提交原始大视频；只提交摘要与哈希。

### 8.5 回滚与 kill switch

- 每个阶段独立 feature flag：`stream_capture`、`ring_digest`、`relative_pointer`、`control_loop`。
- 默认关闭；启用需显式配置 + 用户授权。
- 运行时 kill switch：`RWI_DISABLE_STREAM=1`、`RWI_DISABLE_CONTROL=1`。
- 失败时回到单帧 `observe`，不自动重试流。
- 控制环停止后必须等待「零输入」确认，不能立即重启。

---

## 9. 风险、未知与决策请求

### 9.1 技术风险

| 风险 | 影响 | 概率 | 缓解 |
|---|---|---|---|
| SCK 权限/窗口遮挡 | 采集失败/黑屏 | 中 | 明确错误；窗口绑定；回退单帧 |
| WGC 24H2 60 Hz 节流 | 高帧率失真 | 高 | 读取 `MinUpdateInterval`；记录实际 fps |
| 编码器兼容性 | 切片不可播/CPU 飙高 | 中 | 优先 OS 硬件编码；H.264 fallback |
| 内存/带宽 | OOM/卡顿 | 中 | 硬预算 + 降级 + 丢帧 |
| 相对指针加速 | 瞄准漂移 | 高 | 校准 + 闭环 + 关闭加速 |
| 游戏反作弊 | 封号/法律 | 中 | 默认拒绝在线竞技；不注入/不读内存 |
| 事件误报 | 上下文污染 | 中 | 分数阈值 + 滞回 + 人工标注调参 |
| OCR 误差 | 语义错 | 中 | 只对 ROI；置信度；回退模板 |
| tokenizer 版本变化 | 成本模型失效 | 高 | 公式参数化；每月复核文档 |
| 跨平台差异 | macOS/Windows 行为不一致 | 高 | 分层 trait；平台验收分开 |

### 9.2 必须先做的未知验证

1. **原生采集延迟**：当前 `docs/performance.md` 的 native 延迟为 null；需在授权窗口测 SCK/WGC 的 p50/p95、CPU、GPU、丢帧。
2. **WGC 高帧率**：目标机器是否支持 `MinUpdateInterval`；144 Hz 下实际交付帧率。
3. **SCK 编码路径**：`CVPixelBuffer` → VideoToolbox 的零拷贝链路是否可行；内存峰值。
4. **相对指针注入**：Windows Raw Input 游戏是否接受 `SendInput` 相对事件；macOS `CGEvent` delta 是否被游戏读取。
5. **编码器许可**：HEVC 硬件编码的专利/平台许可；是否需要默认 H.264。
6. **事件检测调参**：在真实桌面/游戏素材上的阈值；当前参数只是起点。
7. **模型侧接受度**：宿主是否支持图片/视频/JSON 混合输入；token 预算。

### 9.3 决策请求（给 Track C 终审官）

| # | 决策 | 选项 | 建议 |
|---|---|---|---|
| D1 | 是否先做 P0+P1（流+事件），暂不做环形缓冲？ | 是/否 | **是**：先验证采集与事件质量，再投入编码环 |
| D2 | 编码默认 H.264 还是 HEVC？ | H.264/HEVC | **H.264 默认**，HEVC 可选（兼容/许可更稳） |
| D3 | 相对指针是否进入 MVP？ | 是/否 | **有条件同意**：置于独立 opt-in feature flag `relative_pointer`；不阻塞 P0–P2 桌面回看 MVP；游戏验收再启用 |
| D4 | 控制环是否放设备代理？ | 代理/网关 | **代理**：MCP 不适合 60 Hz |
| D5 | 在线竞技游戏默认策略？ | 允许/拒绝 | **拒绝**，需显式单机/离线覆盖 |
| D6 | 事件时间轴 schema 是否冻结 v1？ | 是/否 | **先冻结最小字段**，扩展用可选字段 |

### 9.4 里程碑

| 里程碑 | 交付 | 退出条件 |
|---|---|---|
| M1 | P0 原语 + 单测 | `cargo test/clippy` 通过；基准达标 |
| M2 | P1 流 + 事件 | 10 分钟稳定；事件 recall ≥0.8（初版） |
| M3 | P2 环形回看 | 60 s digest 可用；内存达标 |
| M4 | P3 相对指针 | 校准误差 ≤2%；焦点停止 |
| M5 | P4 控制环 | 60 Hz jitter ≤8 ms；安全用例全过 |
| M6 | 端到端验收 | 30 段语料；报告 + 证据 |

---

## 10. 参考来源

> 编号与 `2026-12-10-video-stream-game-sources.json` 一致。访问日期：2026-12-10。

### 10.1 采集与平台

- **[S01]** Apple, *SCStreamConfiguration*. https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration
- **[S02]** Apple, *minimumFrameInterval*. https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/minimumframeinterval
- **[S03]** Apple, *queueDepth*. https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/queuedepth
- **[S04]** Apple, *pixelFormat*. https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/pixelformat
- **[S05]** Apple WWDC22, *Meet ScreenCaptureKit*. https://developer.apple.com/videos/play/wwdc2022/10155/
- **[S06]** Microsoft, *Screen capture (Windows.Graphics.Capture)*. https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/screen-capture
- **[S07]** Microsoft, *Direct3D11CaptureFramePool.Create*. https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframepool.create
- **[S08]** Microsoft, *GraphicsCaptureSession.MinUpdateInterval*. https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.minupdateinterval
- **[S09]** Microsoft, *Desktop Duplication API*. https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api
- **[S62]** Chromium issue #565075148, *[WGC] Screen capture capped at 60fps on Win11 24H2+ due to missing MinUpdateInterval configuration*. https://issues.chromium.org/issues/565075148

### 10.2 输入与指针

- **[S10]** Microsoft, *About Raw Input*. https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input
- **[S11]** Microsoft, *MOUSEINPUT structure*. https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-mouseinput
- **[S12]** Apple, *CGEventField*. https://developer.apple.com/documentation/coregraphics/cgeventfield

### 10.3 图像/视频算法

- **[S13]** FFmpeg, *Filters documentation* (`select`, `scene`, `tile`). https://ffmpeg.org/ffmpeg-filters.html
- **[S14]** FFmpeg, *HWAccelIntro*. https://trac.ffmpeg.org/wiki/HWAccelIntro
- **[S15]** OpenCV, *video/tracking.hpp* (Farneback, DIS). https://github.com/opencv/opencv/blob/4.x/modules/video/include/opencv2/video/tracking.hpp
- **[S16]** OpenCV, *video/background_segm.hpp* (MOG2, KNN). https://github.com/opencv/opencv/blob/4.x/modules/video/include/opencv2/video/background_segm.hpp
- **[S17]** Wang, Bovik, Sheikh, Simoncelli, *Image Quality Assessment: From Error Visibility to Structural Similarity*, IEEE TIP 2004. https://doi.org/10.1109/TIP.2003.819861
- **[S18]** Farnebäck, *Two-Frame Motion Estimation Based on Polynomial Expansion*, SCIA 2003. https://doi.org/10.1007/3-540-45103-X_50
- **[S19]** Kroeger, Timofte, Dai, Van Gool, *Fast Optical Flow using Dense Inverse Search*, ECCV 2016. https://arxiv.org/abs/1603.03590

### 10.4 多模态成本

- **[S20]** Google, *Video understanding* (Gemini 3/4; 70/280 tokens per frame). https://docs.cloud.google.com/gemini/platform/models/capabilities/video-understanding
- **[S21]** Anthropic, *Vision* (28×28 visual tokens). https://platform.claude.com/docs/en/build-with-claude/vision
- **[S22]** OpenAI, *Images and vision* (32×32 patches, 30k limit). https://developers.openai.com/api/docs/guides/images-vision

### 10.5 游戏/桌面 Agent

- **[S23]** Weihao Tan et al., *Cradle: Empowering Foundation Agents Towards General Computer Control*, arXiv:2403.03186. https://arxiv.org/abs/2403.03186
- **[S24]** BAAI-Agents, *Cradle* (GitHub). https://github.com/BAAI-Agents/Cradle
- **[S25]** SIMA Team, *SIMA 2: A Generalist Embodied Agent for Virtual Worlds*, arXiv:2512.04797. https://arxiv.org/abs/2512.04797
- **[S26]** Yujia Qin et al., *UI-TARS: Pioneering Automated GUI Interaction with Native Agents*, arXiv:2501.12326. https://arxiv.org/abs/2501.12326
- **[S27]** ByteDance, *UI-TARS* (GitHub). https://github.com/bytedance/UI-TARS
- **[S28]** Yadong Lu et al., *OmniParser for Pure Vision Based GUI Agent*, arXiv:2408.00203. https://arxiv.org/abs/2408.00203
- **[S29]** Microsoft, *OmniParser* (GitHub). https://github.com/microsoft/OmniParser
- **[S30]** Tianbao Xie et al., *OSWorld: Benchmarking Multimodal Agents for Open-Ended Tasks in Real Computer Environments*, arXiv:2404.07972. https://arxiv.org/abs/2404.07972
- **[S31]** xlang-ai, *OSWorld* (GitHub). https://github.com/xlang-ai/OSWorld
- **[S32]** Guanzhi Wang et al., *Voyager: An Open-Ended Embodied Agent with Large Language Models*, arXiv:2305.16291. https://arxiv.org/abs/2305.16291
- **[S33]** MineDojo, *Voyager* (GitHub). https://github.com/MineDojo/Voyager
- **[S34]** Bowen Baker et al., *Video PreTraining (VPT): Learning to Act by Watching Unlabeled Online Videos*, arXiv:2206.11795. https://arxiv.org/abs/2206.11795
- **[S35]** Loïc Magne et al., *NitroGen: An Open Foundation Model for Generalist Gaming Agents*, arXiv:2601.02427. https://arxiv.org/abs/2601.02427
- **[S36]** MineDojo, *NitroGen* (GitHub). https://github.com/MineDojo/NitroGen
- **[S37]** Zihao Wang et al., *JARVIS-1: Open-World Multi-task Agents with Memory-Augmented Multimodal Language Models*, arXiv:2311.05997. https://arxiv.org/abs/2311.05997
- **[S38]** Dani Valevski et al., *Diffusion Models Are Real-Time Game Engines*, arXiv:2408.14837. https://arxiv.org/abs/2408.14837
- **[S61]** BattlEye, *Anti-Cheat*. https://www.battleye.com/

### 10.6 双速率/动作模型

- **[S39]** Physical Intelligence, *π0: A Vision-Language-Action Flow Model for General Robot Control*, arXiv:2410.24164. https://arxiv.org/abs/2410.24164
- **[S40]** Physical Intelligence, *openpi* (GitHub). https://github.com/Physical-Intelligence/openpi
- **[S41]** NVIDIA, *GR00T N1: An Open Foundation Model for Generalist Humanoid Robots*, arXiv:2503.14734. https://arxiv.org/abs/2503.14734
- **[S42]** NVIDIA, *Isaac-GR00T* (GitHub). https://github.com/NVIDIA/Isaac-GR00T
- **[S43]** Figure, *Helix: A Vision-Language-Action Model for Generalist Humanoid Control* (S2 7–9 Hz, S1 200 Hz). https://www.figure.ai/news/helix

### 10.7 关键帧/视觉提示

- **[S44]** Jianwei Yang et al., *Set-of-Mark Prompting Unleashes Extraordinary Visual Grounding in GPT-4V*, arXiv:2310.11441. https://arxiv.org/abs/2310.11441
- **[S45]** Xiaohan Wang et al., *VideoAgent: Long-form Video Understanding with Large Language Model as Agent*, arXiv:2403.10517. https://arxiv.org/abs/2403.10517

### 10.8 环形缓冲/编码

- **[S46]** OBS Project, *Replay Buffer Guide*. https://obsproject.com/wiki/Replay-Buffer
- **[S47]** YouTube Help, *Live encoder settings, bitrates, and resolutions*. https://support.google.com/youtube/answer/2853702

### 10.9 Rust 生态

- **[S48]** crates.io, *opencv* 0.102.0. https://crates.io/crates/opencv
- **[S49]** crates.io, *imageproc* 0.27.0. https://crates.io/crates/imageproc
- **[S50]** crates.io, *windows-capture* 2.0.1. https://crates.io/crates/windows-capture
- **[S51]** crates.io, *scap* 0.1.0-beta.1. https://crates.io/crates/scap
- **[S52]** crates.io, *xcap* 0.10.0. https://crates.io/crates/xcap
- **[S53]** crates.io, *image_compare* 0.5.0. https://crates.io/crates/image_compare
- **[S54]** crates.io, *img_hash* 3.2.0. https://crates.io/crates/img_hash
- **[S55]** crates.io, *ffmpeg-next* 9.1.0. https://crates.io/crates/ffmpeg-next

### 10.10 RWI 内部证据

- **[S56]** RWI, *docs/performance.md*（合成 observe P50/P95；native 延迟为 null）. `docs/performance.md`
- **[S57]** RWI, *crates/rwi-macos/src/capture.rs*（SCScreenshotManager / SCStreamConfiguration）. `crates/rwi-macos/src/capture.rs`
- **[S58]** RWI, *crates/rwi-windows/src/capture_wgc.rs*（WGC 单帧 + D3D11 staging）. `crates/rwi-windows/src/capture_wgc.rs`
- **[S59]** RWI, *crates/rwi-imaging/src/compare.rs*（逐像素容差比较）. `crates/rwi-imaging/src/compare.rs`
- **[S60]** RWI, *crates/rwi-core/src/visual.rs*（16M px / 4 MB / max_edge 64–2048）. `crates/rwi-core/src/visual.rs`
- **[S63]** RWI, *ADR 0003：执行引用与耐久请求身份分离*. `docs/adr/0003-execution-reference-and-durable-request-identity.md`
- **[S64]** Track C, *AUDIT-20261211-002：T4 独立终审裁决（REJECT/BLOCK）*. `work/governance/audits/AUDIT-20261211-002.md`

---

## 附录 A：成本模型输出（节选）

完整 JSON：`work/research/t4_cost_model.json`。重跑：

```bash
python3 work/research/t4_cost_model.py > work/research/t4_cost_model.json
```

关键行：

```text
RWI current: 60 full screenshots @1024 edge, 1 Hz -> 46,620
12 screenshots @1024 edge, 5 s interval -> 9,324
4 contact sheets 4x4 @1920x1080 -> 6,240
4 contact sheets 4x4 @1280x720 -> 4,784
8 keyframes @512x288 -> 1,672
8 keyframes @1024x576 -> 6,216
event JSON + 6 ROI crops -> 3,454
Gemini native 1 fps -> 4,500
Gemini native 4 fps -> 18,000
Gemini native 10 fps -> 45,000
Gemini native 24 fps -> 108,000
```

## 附录 B：事件 schema 字段说明

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `schema` | string | 是 | `rwi.stream.timeline.v1` |
| `stream_id` | string | 是 | 流会话 id |
| `binding` | object | 是 | `identity`(host/guest/session/seat/desktop) + `window_id` + `display_generation` + `window_generation` + `assurance:"derived"` |
| `clock` | object | 是 | monotonic/wall/display/requested/delivered/dropped |
| `events[].seq` | u64 | 是 | 单调递增 |
| `events[].t_ms` | i64 | 是 | 相对流起点的毫秒 |
| `events[].kind` | string | 是 | 事件类型 |
| `events[].roi` | [i32;4] | 是 | 原图坐标 `[x,y,w,h]` |
| `events[].score` | f32 | 是 | 0–1，归一化置信度 |
| `events[].semantics` | object | 否 | OCR/窗口/按钮等 |
| `events[].evidence` | object | 是 | SSIM/帧差/pHash/关键帧引用 |
| `keyframes[].artifact` | string | 是 | artifact 引用，不内联 |
| `stats.bytes_raw_equivalent` | u64 | 否 | 便于观察压缩比 |
| `stats.dropped_frames` | u64 | 是 | 采集健康度 |
| `operation_ref` | string | 是 | 服务签发的一次执行引用；只读也返回 |
| `request_id` | string | 写工具必填 | 耐久逻辑副作用 id；由调用方生成，同 id 重试不重放 |
| `fencing_token` | u64 | 写工具必填 | `DesktopDomain:X` 写租约的单调令牌 |

## 附录 C：结论对照表（研究 → 设计）

| 研究结论 | 设计落点 |
|---|---|
| SCK queueDepth 3–8 | `StreamOptions.queue_depth` 默认 4，硬上限 8 |
| WGC 24H2 60 Hz | `health.delivered_fps` + `MinUpdateInterval` 探测 |
| OpenCV MOG2/KNN/Farneback/DIS | `rwi-imaging` 纯 Rust 等价原语（不引入 C） |
| FFmpeg scene 0.3–0.5 | `scene.cut` 阈值默认 0.4，可配 |
| Claude 28px / OpenAI 32px | `max_edge` 默认按模型预算选择；ROI 优先 |
| Gemini 70/帧、1 fps | 原生视频仅作可选补充；默认事件时间轴 |
| VideoAgent 8 帧 | 关键帧上限 8–12/分钟 |
| Helix 7–9/200 Hz | 反射层 30–60 Hz（RWI 规模），语义层 0.5–2 Hz |
| π0 50 Hz / 0.5 s | action chunk 必须有 TTL + 取消 |
| Cradle 纯截图+键鼠 | 游戏路径不依赖 AX/UIA |
| 反作弊红线 | 默认拒绝在线竞技；不注入/不读内存 |

---

**报告结论**：RWI 下一阶段不应「把截图频率调高」，而应把**连续采集、事件结构化、环形回溯、相对指针、本地控制环**作为一组基础设施交付。先用确定性视觉把 token 压到 3–6k/分钟，再让 LLM 在 0.5–2 Hz 的语义层做规划；这样既能回答「刚才发生了什么」，也不会把上下文烧穿。
