---
name: rwi-macos
description: 操作 macOS / Mac 桌面应用与窗口（AppKit、Mac Catalyst、Safari/WKWebView、Electron/Chrome、系统弹窗/Sheet/权限框、BetterDisplay 虚拟屏、截屏、点击、输入、快捷键与拖拽）。Operate an explicitly selected macOS device (platform=macos) with Real World Interaction native AX, ScreenCaptureKit, Quartz/CGEventPostToPid, WebKit set_text guards, and macOS Live View.
---
# Real World Interaction — macOS

Read the sibling `../real-world-interaction/SKILL.md` first and retain its selected device identity. Require `platform=macos`; never select a Windows target to work around a Mac failure, and keep strict **zero contact with WeChat / WXWork / WeWork / 企业微信**.

## 1. Discovery, Displays & Multi-Window Binding

- Check live `computer.targets` capabilities, **4/4 TCC permissions** (`accessibility`, `listen_event`, `post_event`, `screen_capture`), `lock_state`, and any `version_drift_warnings`. Tool discovery alone does not prove an action is authorized or unlocked.
- A discovery page (`<= 8` windows / `12 KiB`) is an inventory, not a main-window selector. Never blindly take `windows[0]` by PID alone (Colors/Fonts/utility panels may come first); match exact native window ID, `owner_name`, `bundle_id`, title, and bounds.
- Prefer `computer.attach_window` on the original desktop target to bind independent windows/panels (each keeps its fixed target handle without replacing other bindings or Live sources; release its lease before `computer.detach_window`). In both `attach_window` and `bind_window`, pass **ONLY `{window, pid, native_epoch, relation}`** in `selection` (omit `owner_name`/`title`/`bounds` from `discover` rows); macOS discovery catalogs carry a **`90s` (`90000 ms`)** read-only TTL and `relation="initial"` automatically performs identity-preserving `selection_refresh` on `catalog_expired`. On macOS, `owned_popup`/`return_to_owner` transitions are not implemented — discover and bind popups/sheets with a fresh explicit `relation="initial"` selection. See [multi-window recovery](references/multi-window-recovery.md).
- `discover` reports active displays and each window's containing display. Prefer stable ColorSync `uuid` (e.g., for BetterDisplay virtual screens) over transient numeric IDs/coordinates; re-discover after display layout changes.
- `computer.place_window`, `computer.resize_window`, and `computer.window_state` handle observation, reference, and short lease internally; verify `placement_confirmed` / `settled` via fresh readback because apps (e.g. Save Sheets) may ignore `AXPosition`.

## 2. Batched AX Snapshots, Visual-Only & Occlusion Awareness

- `computer.snapshot` uses single-IPC batched `AXUIElementCopyMultipleAttributeValues` for non-sensitive scalar/geometry attributes while strictly keeping `AXValue` lazy and plain-text-only (zero password pre-read). Default preview is **1280 px JPEG q70** (`limit`: `1..=128`, default `64`, `max_element_bytes`: default `24576`); use `diff_from: "last"` on repeat checks and `computer.image` with an original-pixel `crop=[x,y,width,height]` (lossless PNG) for fine text.
- `computer.capture_visual` is a response-only exact-window ScreenCaptureKit read (default `1024` px JPEG q70, no AX walk, no input frame/authority). Do not derive input coordinates from `capture_visual` pixels.
- **Occlusion & system modals:** single-window `SCScreenshotManager` capture hides floating system alerts (`NotificationCenter`, `UserNotificationCenter`, `SecurityAgent`) and overlapping windows. Always check `window_occluded`, `occluding_windows`, and `system_modal_present` on `computer.snapshot` (and `diagnostic.top_on_screen_windows` on `foreground_identity_unavailable` errors) before assuming an app ignored input.
- **Nonstandard / visual-only / semantic-only windows:**
  - CrossOver/GameHub/Wine or AX-incompatible windows may return `visual_only=true` (image only; no `binding`, controls, or resolvable `view_id` — observation only, never guess coordinates).
  - Dialogs exposing a logical AX window distinct from a rendered CG window may appear as `semantic_only` (`visual_available=false`): use advertised AX actions only (`AXPress`), never borrow pixels from another window.
  - `window_missing` means absent from on-screen lookup, not necessarily destroyed (`diagnostic.native_record_present=true` indicates an exact-ID record still exists); refresh discovery rather than retrying input.

## 3. Input Semantics, WebKit Guard, Catalyst Chords & Readback

- **Semantic click (`AXPress`):** for an exact observed control advertising `AXPress`, pass `at: {kind: "element", frame, element, action: "AXPress"}` to `computer.click`; covered sibling buttons can execute semantically without pointer hit visibility, while pointer clicks retain visibility checks. Never downgrade a refused route silently.
- **WebKit / Safari / `WKWebView` `set_text` guard:** unfocused `AXValue` writes on WebKit text fields can silently corrupt a focused sibling field; RWI fails closed with `webkit_set_text_requires_focus`. Explicitly focus the field first (`computer.focus_element` or `computer.click`), re-snapshot to confirm focus, then call `computer.set_text` (and re-snapshot again before any subsequent `press_key`/`type_text`, because `set_text` invalidates the old frame).
- **PID-routed shortcuts & Mac Catalyst (`press_key` vs `press_hotkey`):**
  - Use `computer.press_key` on a bound/attached window (`target`/`frame`/`element`). On PID-routed `Command` chords (`CGEventPostToPid`), RWI automatically strips `CGEventFlagCommand` on `key-up` to prevent duplicate `UIKeyCommand` firing in Mac Catalyst apps (e.g. `Maps.app`).
  - Use `computer.press_hotkey` only on the **original desktop target** for foreground/system shortcuts (omitting `expected_foreground` fetches a fresh foreground tuple automatically). High-risk session chords (`Cmd+Opt+Esc`, `Cmd+Ctrl+Q`, `Cmd+Shift+Q`, `Cmd+Opt+Shift+Q`) are refused pre-dispatch (`unsupported_chord`).
  - If `secure_event_input_active` blocks keyboard delivery (e.g. `escape`), check for a visible semantic button (`AXPress`) or notify the user instead of retrying keys.
- **Background Unicode `type_text` & `text_effect` readback:** `dispatch: "returned"` is not proof of text insertion. Inspect `text_effect.state` (`value_matches_expected` / `value_differs_observed` / `unknown`) and independently snapshot the target field (inline `value`, `value_truncated`, `display_truncated`, or `computer.result` on `details_ref` at `/elements/<index>/value`). Never split UTF-16 surrogate pairs, and never replay on mismatch.
- **Horizontal scroll & smooth curves:** macOS `computer.scroll` uses pixels (`±2000`); `delta_y > 0` scrolls up, `delta_x < 0` scrolls right / `delta_x > 0` scrolls left (`CGEvent wheel2`). Use `computer.drag(points: [[x0,y0], ...])` (`2..=128` points) and `computer.batch` (`1..=24` actions) for smooth curves and multi-step flows without focus steals.
- **Background `CGEventPostToPid` drag/input:** an unfocused app may ignore background pointer drags even when `returned`, and Chromium/Electron `postToPid` drags do not update global `NSEvent.pressedMouseButtons`. Always independently verify canvas/UI pixels or state after each stroke.
- **Foreground activation & activity debounce:** use `computer.bring_to_front` when foreground activation is explicitly required, then verify with `computer.wait_for(foreground)`. macOS applies a bounded `1.2s`/`2.5s` read-only activity debounce before returning `user_active` (`recoverable: true`); wait `retry_after_ms` and re-observe rather than fighting physical user input.

## 4. macOS Live View Lifecycle

- Automatic floating Companion Live defaults to `remote_or_background` (remote devices or background/occluded/virtual-display local windows; silent during local foreground work unless `RWI_COMPANION_LIVE=all` or explicitly started). The non-activating macOS `NSPanel` binds to the Host Harness app's activation state (auto-hiding when switching to another app) and streams JPEG q68 live frames on a lock-free control lane. When explicitly starting `computer.show_native_live`, place it on the user's viewing display (`options.display`, separate from any virtual source display) and verify `presenter_readback.on_requested_display=true`. Omit `display` on `computer.show_live` when using inline conversation MCP Apps without a floating panel.
- Call `computer.live(action="hide")` or `"stop"` during long thinking pauses, and `computer.live(action="complete")` when finishing a GUI task so the emerald completion animation plays and closes cleanly.

Use only current advertised schemas. Historical observations live in [native-workflow.md](../real-world-interaction/references/native-workflow.md).
