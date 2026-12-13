---
name: real-world-interaction
description: 操作电脑桌面与 GUI 应用（点击按钮、输入文字、按快捷键、滚动、拖拽、截屏看窗口、处理弹窗/安装器/权限框、远程操控 macOS 或 Windows 实体机/虚拟机，优先使用原生 RWI MCP 工具替代 UU 远程/osascript/PowerShell/screencapture）。Control authorized macOS and Windows desktop apps, windows, dialogs, mouse, keyboard, and screenshots via Real World Interaction (RWI) native Rust MCP tools (computer.targets, discover, snapshot, click, type_text, set_text, press_key, press_hotkey, batch, wait_for); then load rwi-macos or rwi-windows.
---
# Real World Interaction (RWI)

Use the Host's loaded `computer.*` MCP tools directly (pure Rust MCP gateway + independent headless Rust device agents). Prefer RWI native tools over `osascript`, `PowerShell` GUI hacks, `screencapture`, or remote-desktop trial-and-error. Other Hosts (Claude Code, Codex, Gemini CLI, T3 Code, Antigravity, Magpie) share this exact plugin and skill set.

## 1. Quick Start & Version Lockstep Check

1. Call `computer.targets` first. If the target `device_id` is known, pass `{"device_id": "..."}` to avoid waiting on unrelated offline endpoints; omit it to inspect all paired devices. Pass `"text_projection": "structured_summary_v1"` for a compact text summary alongside full `structuredContent`.
2. **Check `version_drift_warnings` immediately:** if `computer.targets` reports `version_drift_warnings` (e.g., `agent_ahead_of_mcp`, `mcp_ahead_of_agent`, `git_sha_mismatch`, or `agent_missing_build_info`), notify the operator to run the atomic sync script (`python3 tools/sync_rwi_macos_prod.py` on macOS, or redeploy matching `rwi-agent.exe` on Windows) so MCP schemas and defaults stay aligned.
3. Select the exact authorized device from `devices`/`targets` (`platform=macos` or `platform=windows`). Never infer the controlled OS from the Host OS or from a nickname, and never redirect work from an offline device to another device.
4. Load the matching sibling skill: `../rwi-macos/SKILL.md` for `platform=macos`, or `../rwi-windows/SKILL.md` for `platform=windows`.
5. Discover windows with `computer.discover` (paged `<= 8` windows / `12 KiB`; `90s` read-only discovery catalog TTL on macOS & shared layer, keeping an independent `30s` pre-activation gate; prefer `pid`, `owner_contains`, or `title_contains`; pass `next_cursor` alone to continue). When `computer.attach_window` is advertised, **prefer `computer.attach_window`** on the original desktop target to obtain an independent window target (max 16 per context); otherwise use `computer.bind_window`. Pass **ONLY `{window, pid, native_epoch, relation}`** inside `selection` (omit `owner_name`/`title`/`bounds` from `discover` rows — both `attach_window` and `bind_window` with `relation="initial"` automatically refresh an expired catalog via read-only `selection_refresh` without replaying input). Never mix frames, points, leases, or refs across macOS and Windows.
6. **Live View companion (`RemoteOrBackground` UX default):** automatic floating native Companion Live defaults to `remote_or_background` (enabled automatically for cross-device/remote tasks or background/occluded/virtual-display local windows, without intruding over local foreground desktop work; configure via `companion_live.scope` or `RWI_COMPANION_LIVE=all|remote_only|off`). Native floating Live panels bind to the Host Harness app's activation state (auto-hiding when you switch to another app) and stream compressed JPEG live frames on a lock-free control lane. Prefer Host inline MCP Apps (`computer.show_live`) when supported, or explicitly start `computer.show_native_live` when desired; close finished workflows cleanly with `computer.live(action="complete")` (emerald completion animation).

## 2. Core High-Level Tools & Token Economy

- **Token-efficient snapshots (`computer.snapshot`):** returns compact UI controls (`limit`: `1..=128`, default `64`; `max_element_bytes`: `1024..=262144`, default `24576`) plus a bounded overview preview in one read-only call.
  - Default image encoding is **JPEG quality `70`** (`computer.snapshot` `max_edge=1280`, `computer.capture_visual` `max_edge=1024`, uncropped `computer.image` `max_edge=1200`). Do NOT request `2048` px or lossless `format="png"` overviews by habit.
  - For small text, icons, or exact pixel inspection, call `computer.image` with an original-pixel `crop=[x,y,width,height]` (defaults to lossless `png` at native resolution).
  - On repeat checks of the same window/subtree, pass **`diff_from: "last"`** (or a prior `observation_ref`) to get compact `added`/`removed`/`changed` semantic diffs, and use `computer.controls` (`limit`: `1..=128`, `query`, `offset`) or `root_element` to drill into retained trees without recapturing.
- **Isolate multi-step GUI loops in a short-lived SubAgent:** when the Host supports subagents/delegation, delegate multi-step `snapshot → act → wait_for → verify` loops to one short-lived SubAgent that owns that window's RWI calls and returns only a compact structured summary (`status` done/blocked/needs_user/failed, verified predicate, `operation_ref`/`request_id`s, artifact paths, error `code` + `diagnostic.classification`) — never raw screenshots or full element trees into the main context. Never run two GUI SubAgents against the same desktop input stream concurrently.
- **Typed actions & batching:**
  - `computer.click` (`click_count=1..=3`, optional `modifiers` or semantic `at.action`, e.g., `AXPress` / `UIAInvoke`), `computer.hover`, `computer.reveal` (`AXScrollToVisible`).
  - `computer.type_text` (checked Unicode typing into the exact focused editable control; `1..=4096` UTF-8 bytes) and `computer.set_text` (whole-value replacement on ordinary non-secure editable controls; invalidates old frame — re-snapshot before sending `press_key`/`type_text`).
  - `computer.press_key` sends a key/chord to the exact focused element of a bound/attached window (`target`/`frame`/`element`).
  - `computer.press_hotkey` sends a foreground/system shortcut on the **original desktop target** (NOT an attached child window — use `computer.press_key` for an attached window). Supports `a-z`, `0-9`, `backspace`, `enter`/`return`, `tab`, `space`, `escape`/`esc`, `delete`/`del`, `insert`/`ins` (Windows), `home`, `end`, `page_up`/`page_down`, arrows, `f1..f20` (`f21..f24` Windows), `plus` (keypad), and `cmd`/`ctrl`/`shift`/`alt`/`win` (Windows). Refuses session-disruptive shortcuts (`Win+L`, `Ctrl+Alt+Delete`, `Cmd+Opt+Esc`, `Cmd+Ctrl+Q`, `Cmd+Shift+Q`).
  - `computer.scroll` uses signed `delta_y` (positive up / negative down) and optional `delta_x` (**macOS**: negative right / positive left, pixels `±2000`; **Windows**: positive right / negative left, multiples of `120`, `±1200`).
  - `computer.drag` supports `from`/`to` or smooth `2..=128` point curves (`points`, `duration_ms` `16..=5000`); `computer.drag_between` drags between two bound macOS windows.
  - `computer.batch` executes `1..=24` sequential actions (`click`/`drag`/`hover`/`scroll`/`type_text`/`press_key`/`set_text`/`wait`) on one bound window under one lease with deterministic `{request_id}:s{i}` no-replay IDs and optional `snapshot_after: true`.
  - `computer.wait_for` polls read-only `window`, `foreground`, `control`, `visual` (`changed`/`settled`), or `unblocked` conditions cleanly without ad-hoc sleeps.
  - `computer.resize_window`, `computer.window_state`, `computer.place_window`, and `computer.bring_to_front` manage window geometry and explicit activation with independent verification.
- **Persistent JS REPL (`computer.js`):** use only when multi-call logic genuinely benefits (`rwi`/`rcu`, `state.*`, `emit`, `emitImage`, `rwi.call` for catalog tools + `computer.result`, `rwi.window(exactTarget)`). A failed JS cell is NOT a rollback — inspect `execution_summary` and receipts, never rerun mutating cells.

## 3. Read `diagnostic.classification` Before Giving Up

RWI errors include a stable `code` and, where applicable, `diagnostic.classification` with `recoverable` and `retry_after_ms`:

1. **Transient input occupancy (`transient_input_held` / `user_active`, `recoverable: true`):** codes `native_input_resources_held`, `physical_input_active`, `user_input_active`, `user_active`. On macOS RWI already runs a bounded `1.2s`/`2.5s` activity debounce; on Windows it checks point-in-time held keys/buttons. This is **NOT** a refusal: wait `retry_after_ms`, re-observe, and retry with a new `request_id` (or pause and notify the user if a human is actively typing/moving the mouse). Never inject synthetic key-up/button-up cleanup or replay uncertain actions.
2. **External modal / OS consent dialog (`external_modal_detected` / `user_consent_dialog_required`):** another app or the OS (TCC privacy prompt, SecurityAgent, UAC, installer/updater) opened a blocking dialog. Re-observe (`window_occluded` / `occluding_windows` / `system_modal_present`); act on an ordinary authorized dialog with fresh grounding, or ask the user to click an OS consent/password prompt and resume afterward. If `secure_event_input_active` blocks keyboard shortcuts like `escape`, try an explicit semantic click (`AXPress`) on a visible non-secure button if appropriate.
3. **Policy denial (`policy_denied` / unauthorized target or grant):** deliberate safety/user boundary (including strict **zero contact with WeChat / WXWork / WeWork / 企业微信**). Do not retry or route around it via pixels, shell scripts, or another channel; report honestly to the user.

Only case 3 is a refusal. Never report cases 1–2 as "RWI blocked the action as unsafe" or abandon the task.

## 4. Safety, No-Replay & Complementary Channels

- One stable `request_id` per intended mutation; after timeout/uncertainty, query `computer.operation` (`execution` or `request` selector) — **never replay uncertain input**.
- GUI and terminal (local CLI / authorized SSH) are complementary peers in one flow; neither replaces explicit GUI acceptance, and a denied GUI action is never authorization to bypass via shell.
- See [detailed workflow](references/native-workflow.md) for pagination, compact refs, execution identity, cancellation, and lease release.
