---
name: rwi-windows
description: 操作 Windows 实体机/虚拟机（Win11/x64/ARM64）桌面软件与窗口（点击、输入、滚轮、快捷键、处理安装器/保存/打开/文件资源管理器/浏览器/WinRAR 等弹窗，替代 UU 远程与 PowerShell 模拟输入）。Operate an explicitly selected Windows device (platform=windows) with Real World Interaction native HWND, UI Automation (UIAInvoke/UIAScroll/ValuePattern/TextEffect), WGC capture, PMv2 DPI mapping, and Windows Live View.
---
# Real World Interaction — Windows

Read the sibling `../real-world-interaction/SKILL.md` first and retain its selected device identity. Require `platform=windows` (the Host may itself be macOS; a local Mac terminal command is NEVER a Windows guest command). Maintain strict **zero contact with WeChat / WXWork / WeWork / 企业微信** and never wake a suspended VM without explicit user authorization.

## 1. Identity, Discovery & Owned Popup Transitions

- Check `computer.targets` for online status, `version_drift_warnings`, interactive user/session/seat/desktop identity (`Session 1` vs service session), `input_domain_fenced`, and actual implemented/authorized capabilities. VM availability and OS privilege/UIPI boundaries are separate facts.
- Discover windows with `computer.discover` (`pid`, `owner_contains`, `title_contains`; paged `<= 8` windows / `12 KiB`). Never substitute a Mac PID, AX element, Quartz point, or Mac frame for HWND/UIA evidence.
- Prefer `computer.attach_window` on the original desktop target to keep independent window handles. In both `attach_window` and `bind_window`, pass **ONLY `{window, pid, native_epoch, relation}`** in `selection` (omit `owner_name`/`title`/`bounds` from `discover` rows); `relation="initial"` automatically performs read-only `selection_refresh` on `catalog_expired`, while pre-activation freshness retains its strict `30s` gate. Windows also supports native owner-chain `computer.bind_window` transitions (`relation="owned_popup"` and `relation="return_to_owner"`) for Save/Open dialogs, installers, Explorer, and owned modals within the authorized desktop (non-`initial` relations do not auto-refresh expired catalogs). Secure desktop / UAC / session changes require fresh identity and human consent — never infer authority from ordinary popup access.
- Do not assume `ShowWindowAsync` / `computer.window_state` never affects foreground; always independently verify foreground and settled bounds afterward.

## 2. Token-Efficient Snapshots, DPI Mapping & WGC Capture

- `computer.snapshot` uses UIA `CacheRequest` (single-pass property caching) and defaults to **1280 px JPEG q70** (`limit`: `1..=128`, default `64`; `max_element_bytes`: default `24576`). Pass `diff_from: "last"` on repeat inspections, and use `computer.image` with an original-pixel `crop=[x,y,width,height]` (lossless PNG) when reading small text or exact pixels.
- **Per-Monitor v2 (PMv2) DPI coordinates:** Windows desktop physical pixels differ from resized preview pixels and from macOS logical points. Always resolve preview coordinates through the delivered `view_id` mapping (or `computer.resolve_view`), and re-snapshot after DPI, display, or window-geometry changes.
- `computer.capture_visual` (default `1024` px JPEG q70) captures the selected window's visible desktop rectangle (foreign occlusion may appear) without an AX/UIA walk or input frame — never reuse its pixels as input coordinates.

## 3. Native UIA Semantic Actions, Scrolling, Typing & Readback

- **UIA semantic patterns:** prefer exact observed elements with advertised native patterns (`UIAInvoke`, `UIAToggle`, `UIAExpandCollapse`, `UIASelectionItem`, `UIAScrollItem`, `UIAScroll`) via `computer.click` (`at.action`), `computer.set_text` (`UIA ValuePattern` on ordinary non-password controls), and `computer.scroll` (`UIAScroll` works on background/occluded scrolling containers like `UIAList`, `UIADataGrid`, `UIATree`, `UIATable`, `UIADocument`).
- **Scroll units & horizontal direction:** Windows `computer.scroll` uses wheel units in **multiples of `120` (`±1200`)**; `delta_y > 0` scrolls up / `< 0` scrolls down; `delta_x > 0` scrolls right / `< 0` scrolls left (`MOUSEEVENTF_HWHEEL` — opposite horizontal sign from macOS!).
- **Typing & `TextEffect` readback:** `computer.type_text` requires an exact focused, enabled, non-password editable UIA element. On non-password fields, Windows reports read-only `text_effect` (`value_matches_expected` / `value_differs_observed` / `unknown`) without leaking password text; independently snapshot to verify business goals, and never replay on mismatch.
- **Physical keys & hotkeys:** `computer.press_key` targets the focused element in a bound/attached window (re-snapshot first if `set_text` invalidated the frame). `computer.press_hotkey` targets the **original desktop target** (supports `insert`/`ins`, `f21..f24`, `win` modifier; refuses `Win+L` and `Ctrl+Alt+Delete` pre-dispatch as `unsupported_chord`).
- **Error classification & no-replay:** on Windows, `native_input_resources_held` / `physical_input_active` checks point-in-time held keys/buttons (no debounce loop); wait `retry_after_ms`, re-observe, and retry with a fresh `request_id`. On `external_modal_detected` / `user_consent_dialog_required` (UAC/SmartScreen/installer), re-observe and ask the user for consent prompts rather than attempting elevation or PowerShell/SendKeys bypasses. UIA failure, UIPI elevation boundaries, or `input_domain_fenced` never authorize silent fallback or replay; query `computer.operation` instead.

## 4. Windows Live View & Pointer Feedback

- Automatic floating Companion Live defaults to `remote_or_background` (remote/cross-device relay onto the macOS operator panel or background/occluded local Windows targets) and streams JPEG live frames over the lock-free control lane. When `computer.show_native_live` is advertised on Windows, you can explicitly start the non-activating rounded Win32 Live overlay (`RWI.LivePanel.v1`, `WDA_EXCLUDEFROMCAPTURE`) on the user's viewing display so the user sees virtual cursor beacons, click ripples, drag trails, and password-redacted keyboard HUD. Call `computer.live(action="hide")` or `"stop"` during long pauses, and `computer.live(action="complete")` when finishing to play the emerald completion animation and close cleanly.
- Read live `pointer_feedback` from `devices[].state.runtime_status`, not cached capability descriptors; visibility counters do not prove display latency or task completion.

One interactive Windows desktop has one input/focus stream. Separate windows do not allow concurrent input; separate physical devices may run concurrently only after independent identity and input-domain verification.
