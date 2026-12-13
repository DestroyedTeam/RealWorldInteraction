---
name: real-world-interaction
description: 操作电脑桌面与 GUI 应用（点击按钮、输入文字、按快捷键、滚动、拖拽、截屏看窗口、处理弹窗/安装器/权限框、远程操控 macOS 或 Windows 实体机/虚拟机，优先使用原生 RWI MCP 工具替代 UU 远程/osascript/PowerShell/screencapture）。Control authorized macOS and Windows desktop apps, windows, dialogs, mouse, keyboard, and screenshots via Real World Interaction (RWI) native Rust MCP tools without shell automation bridges.
---

# Real World Interaction

Use the available `computer.*` MCP tools directly. Prefer RWI native tools over `osascript`, PowerShell GUI scripts, `screencapture`, or remote-desktop trial-and-error. The MCP adapter has a stable tool catalog; each paired device runs its own headless Rust agent. Neither service requires a business task, a controller stage, a test application, or a prior business result. A window closing does not invalidate the installation.

## Check version lockstep on `computer.targets`

- Start with `computer.targets` (pass `{"device_id": "..."}` when the target device is known; pass `"text_projection": "structured_summary_v1"` for a compact text summary).
- Inspect `version_drift_warnings` if present: if `rwi-mcp` and `rwi-agent` report mismatched versions, git SHAs, or protocol features (`agent_ahead_of_mcp`, `mcp_ahead_of_agent`, `agent_missing_build_info`, `git_sha_mismatch`), notify the operator to run the atomic sync/deploy workflow (`python3 tools/sync_rwi_macos_prod.py` on macOS, or matching `rwi-agent.exe` deployment on Windows) rather than working around missing schema fields.
- When selecting a window from `computer.discover` (`90s` read-only discovery catalog TTL on macOS & shared layer; independent `30s` pre-activation gate), **prefer `computer.attach_window`** for independent windows and pass **ONLY `{window, pid, native_epoch, relation}`** in `selection` (omit `owner_name`/`title`/`bounds`); both `attach_window` and `bind_window` (`relation="initial"`) auto-refresh an expired catalog without replaying input.

## Preserve the requested Host entry

For native MCP/plugin/skill acceptance, GUI actions must originate from the
Host's currently loaded RWI tools. Do not substitute a shell-launched Python,
Node, stdio or HTTP test client, even when it talks to the real Rust MCP server.
Such clients can test transport/integration when requested, but cannot prove the
Host's native entry works. If the loaded entry cannot carry an advertised action,
report that adapter/catalog mismatch and fix the entry rather than silently
changing the GUI execution path. Complementary terminal work does not waive this
boundary. Keep GUI drawing, screenshot capture, application storage, downloaded
file export and file reopening as separate acceptance nodes.

## Coordinate complementary channels

- GUI and terminal are parallel, complementary peers, not replacements or a
  preferred/fallback hierarchy. Within one authorized flow, either may execute,
  verify the other's effect, supply evidence or inform the next iteration.
  Combine native GUI and existing terminal/API tools when useful. Use local terminal tools on the local
  machine; use an already authorized SSH/remote connector for another device.
  A local command is not a guest command. Confirm the remote host identity and
  effective user; GUI and SSH may belong to different OS sessions.
- RWI does not currently provide an SSH tool. Do not invent one, install a remote
  shell service, or expand network access just because this skill is loaded.
- Respect explicitly requested GUI-only tasks and native MCP acceptance tests.
  Terminal work is not evidence that native input/capture works. A rejected GUI
  authorization is not permission to perform the same denied action via SSH.
  After terminal changes affect a GUI resource, refresh its native binding/state.

## Isolate multi-step GUI loops in a short-lived SubAgent

Long observe → click → re-observe loops quickly fill a model context with
screenshots, element trees and trial-and-error noise. When the Host supports
subagents/delegation:

- Delegate a bounded GUI goal ("open Settings and enable X; report the final
  toggle state") to a short-lived SubAgent that owns the RWI calls for that loop.
  Give it the exact device/window selection, the success predicate and the
  stop conditions (unexpected dialog, permission prompt, ambiguous target).
- The SubAgent returns only a compact structured result: `status`
  (`done`/`blocked`/`needs_user`/`failed`), the verified predicate, the final
  `operation_ref`s/`request_id`s, relevant artifact or file paths and any error
  `code` + `classification`. It does not paste raw images or full element trees
  back into the main session.
- The main session keeps planning, user communication and cross-channel
  (terminal/API) work. Do not run two SubAgents against the same desktop input
  stream at once: one desktop has one input/focus stream.
- Keep a single-step action (one click plus one verify) in the main session when
  delegation overhead would exceed the context it saves.

## Keep images small by default

- Overview screenshots/snapshot previews default to a compressed JPEG preview
  (`quality: 70`) with bounded long edges (`computer.snapshot`: `1280` px,
  `limit`: `1..=128` default `64`, `max_element_bytes`: default `24576`;
  `computer.capture_visual`: `1024` px; uncropped `computer.image`: `1200` px).
  Use that for layout reasoning and target selection; do not ask for 2048 px or
  lossless PNG overviews by habit.
- Only when small text, icons or exact pixels matter, request a region crop in
  ORIGINAL coordinates through `computer.image` (`crop=[x,y,width,height]`), which
  stays native-resolution and lossless (`format: "png"`). Crop the smallest region
  that answers the question.
- Prefer element/text projections (compact snapshot, `summary` paging,
  `max_element_bytes`, and `diff_from: "last"` delta summaries) over images
  whenever the answer is in the AX/UIA tree. Emit each image once; never re-emit
  old screenshots into new turns.

## Select the intended resource

- Read `computer.targets` for paired device availability, actual native identity,
  capabilities and authorized client targets. Respect the user's device/window
  allocation. Tool presence, `implemented`, `available`, and `authorized` are
  different facts; action-specific binding/focus/lease checks still apply.
- Discover and bind a fresh exact window when needed. Binding does not focus it.
  A returned device/context/window generation belongs only to that context.
  Pass `device_id` when cached artifact identifiers collide across devices.
- Discovery is paged (8 windows / 12 KiB). Prefer the known PID/owner/title filter;
  `next_cursor` alone continues the cached catalog. An exact requested native
  tuple already present can be bound without reading unrelated pages. Incomplete
  pages cannot prove absence or uniqueness of a name-based search. Preserve
  `complete`/`next_cursor` when summarizing discovery, rather than hiding them.
- Observe before grounded input. `inline_image: false` omits the inline image;
  it does not guarantee that the current backend avoids capture internally.
  Obtain images/tiles through `computer.image`; view coordinates need
  `computer.resolve_view`, not original-image pixel interpretation.
- **Accompany GUI tasks with Live View (`RemoteOrBackground` default):** Automatic floating native Companion Live defaults to `remote_or_background` (active for remote/cross-device tasks or background/occluded/virtual-display local windows; quiet on local foreground work unless `RWI_COMPANION_LIVE=all` or explicitly started), binds floating panels to the Host Harness app's activation state, and streams JPEG live frames on a lock-free control lane. Prefer inline MCP Apps (`computer.show_live`) when supported, or explicitly start `computer.show_native_live`; call `computer.live(action="hide")`/`"stop"` during long pauses and `computer.live(action="complete")` when finished so the emerald completion animation plays and closes cleanly.
- In compact-v1 responses, inspect `presentation.elements.next_offset` and
  native coverage separately. Use `computer.result` with the returned result_ref
  and `/scene/elements` array offset to read omitted elements without recapture.
  Other JSON pointers retrieve retained diagnostics. This adapter-local metadata
  reference can expire; it is never an execution identity or permission to replay.
- **High-level shortcut & text ergonomics:** `computer.press_hotkey` requires the
  **original desktop target** (use `computer.press_key` on an attached child window);
  `computer.set_text` invalidates the prior frame (re-snapshot before calling
  `press_key`/`type_text`, and on macOS WebKit/Safari/`WKWebView` focus the field
  first when `webkit_set_text_requires_focus` is returned); if `secure_event_input_active`
  blocks keyboard shortcuts like `escape`, use a semantic `computer.click` (`AXPress`)
  on an authorized visible button instead.

## Persistent JS entry when advertised

Prefer `computer.js` for already-determined related calls. It provides `rwi`
(alias `rcu`), `state`, `emit(data)` and `emitImage(reply.media[i])` in an async cell body.
For example: `state.inventory = await rwi.targets(); emit(state.inventory.targets)`.
Persist selected windows with `state.win = rwi.window(exactReturnedTarget)`;
cell-local `let`/`const` do not persist. Use `rwi.call(tool, args)` for catalog
tools and `computer.result` (call high-level convenience MCP tools directly).

`state.win` supports `bind(selection)`, `observe(options)`, `elementsPage(offset)`
and `withInput(async ({act, observe}) => { ... })`. Await every operation.
`act({element, intent, value, requestId})` requires an observed exact element and
stable mutation ID; it invalidates old observations. Observe again before another
action. The helper releases its lease; the Rust supervisor also cleans up leases
created by the cell. No lease survives intentionally across model turns.

Call this wrapper's `snapshot()` or `observe()` **before** `withInput`; its initial
readiness check needs an SDK-owned observation. Use that fresh frame for the first
action, then callback `input.snapshot()`/`input.observe()` before each next action.
Raw `rwi.call('computer.observe', ...)` does not populate a window wrapper's cache,
and raw input does not invalidate that cache. Either use the raw calls consistently
or refresh the wrapper before returning to SDK actions; do not mix stale state.

For model-facing observations prefer `const s = await state.win.snapshot()` and
`emit(s.data)`. This returns concise controls with frame-scoped refs such as `e3`,
roles and meaningful flags, not repeated native IDs and diagnostic trees.
Use `act({ref: 'e3', frame: s.data.frame, intent, requestId})`; both ref and exact
frame are required, and stale aliases are rejected. Native bindings remain intact.
`summary({offset,limit})` pages already-loaded controls without native calls;
`elementsPage` retrieves omitted original elements before summarizing them.
Coverage, blocked state and detail references remain visible; incomplete is not
evidence of absence. For pixels, use `snapshot({preview:true})`, which defaults
to a mapped 1024px long-edge preview. Emit `s.media` as images separately. Request
an original-coordinate crop or higher maxEdge only for detail that needs it.
Never change the user's display resolution or treat preview pixels as originals.

Window foreground/presentation is separate from keyboard-control focus.
`mutation_ready=true` is not proof that a keyboard target exists. If no exact
focused element is available, an explicit click on a grounded, non-sensitive
control followed by a fresh observation can establish it; never invent a focus
ref, repeat activation as a focus trick, or send keys through a rejected target.

Native drag support does not attest visual Pointer feedback. A static cursor or
halo in one screenshot is not proof of continuous following or its latency.
Report missing feedback capabilities and unmeasured motion honestly; do not add
a marker to a screenshot and present it as device-side live feedback.
When Windows reports `pointer_feedback`, read current state from
`devices[].state.runtime_status`, not cached target capability descriptors.
The service-owned idle marker persists without a task; activity expiry returns
to idle rather than hiding. It never moves the system cursor while idle.
Distinguish device-screen feedback from grounding images: the presenter is temporarily hidden
during grounding capture so its expiry cannot invalidate application pixels.
`visible` and `render_submissions` are native status/counters, not proof of display
latency or a complete drawing. Keyboard feedback and feedback-inclusive visual
capture are separate capabilities; do not infer them from pointer support.

If the target advertises `pointer_drag.implemented`, `act` may take a typed
`intent: {drag:{waypoints:[{at_ms:0,offset:[0,0]}, ...]}}` instead of a string.
This is one device-paced left-button drag, not one MCP call per point. Select
the original ref/frame normally. Offsets are device physical desktop pixels
from the grounded reference, never preview/controller pixels. Times increase
strictly, 2..128 points, total 16..5000ms; stay in the same fixed-geometry native
window and selected element ancestry. Observe the effect afterward. Cancellation
or failure may leave a partial stroke; query the original operation, never replay
the whole drag. The advertised sampling interval is not proof of rendering FPS or latency.

The cell has a 30s default / 60s maximum execution deadline and a 64-call limit;
it is not a background task. Emit only the needed data, since calls are not
automatically echoed. Parent-owned `calls` retain operation references and detail
`result_ref`s. Check `state_retained`: an unhandled cell error, cancellation or reset
discards JS state, not native history; a caught native-tool error need not discard
state. Query uncertain operations instead of repeating the cell. A returned `generation`
can guard subsequent calls against a reset, but is not a native identity.

`computer.js_reset` stops only this adapter's JS worker. Direct native MCP tools
remain independent. If JS is absent, use the existing native tools—not a fake JS
bridge. The worker has no Node/shell/network API; existing terminal tools remain
a separate complementary channel in the same task flow.

## Execution identity (device wire v2)

Native work returns a service-issued `operation_ref`. Pass it unchanged:
- Query execution: `computer.operation` with
  `{"selector":{"kind":"execution","operation_ref":<returned reference>}}`.
- Query a durable mutation, including after a lost response/restart:
  `{"selector":{"kind":"request","device_id":"paired device","request_id":"original request"}}`.
- Cancel: `computer.cancel` with `{"operation_ref":<returned reference>}`.

These are mutually exclusive selectors, not an auto lookup. Bare `operation_id`,
`monitor_id`, and `request_id` cannot cancel execution. Optional `correlation_id`
is a caller label only; it cannot query, cancel or route work. The legacy input
alias `operation_id` is also only a label, never an execution identity.

A fresh Host may query an exact still-live reference without first opening a
context. Agent restart, actual context closure or bounded terminal-history
retirement expires it. Never reconstruct a reference or replace an expired ref
with a similar label. Expiry is not evidence that native work stopped or that no
effect occurred; use the explicit durable request query where applicable.

Acceptance and cancellation are internal adapter/agent mechanics, not extra
model preparation tools or business stages. Host Stop before acceptance prevents
Execute; later Stop addresses the exact accepted instance. Cached artifact/resolve
reads are not native executions and do not receive execution references.
Adapter and agent must both support device wire v2; a version mismatch must not
be worked around by enabling the obsolete task-bound entry.

## Act and verify

Select the next action before claiming a short cooperative desktop input lease.
Do not hold a short lease across a model deliberation turn: prepare the action,
then claim and dispatch in the same bounded tool execution, leaving time for
native checks. Release before further planning; never renew by replaying input.
Prefer `computer.act_checked` with an exact observed element. Native-element
policy checks the selected window and element; document text is not a universal
precondition for every button. Keyboard input requires the exact focused,
enabled, non-sensitive native element and fresh state; text entry additionally
requires a writable element. Do not downgrade a rejected checked action to
unchecked/pixel input to bypass its failed preconditions.

Use a stable `request_id` per intended mutation. Keep its returned `operation_ref`
for execution status/cancellation. Dispatch once; independently read the expected native
predicate with `computer.verify`; release promptly. A dispatch acknowledgement or
a matched single predicate is not proof of the entire business task.

One desktop has one input/focus stream. Multiple windows do not create independent
mouse/keyboards. Independent devices and read-only reasoning can be concurrent.

For concise execution, inspect only needed tool metadata rather than printing
the complete tool directory. Emit one result representation (`structuredContent`
when present, otherwise text content), not the whole duplicated MCP wrapper;
emit image blocks separately. Keep errors, execution references and uncertainty
visible. Group already-determined calls and their resulting observation when
possible, but stop on changed state or failure before choosing further actions.

## Read error classification before giving up

RWI errors carry a stable `code` and, where applicable, a structured
`diagnostic.classification` with `recoverable` and `retry_after_ms`. Three very
different situations must not be confused:

1. **Transient input occupancy** — `native_input_resources_held`,
   `physical_input_active`, `user_input_active`, `user_active` (classification
   `transient_input_held` / `user_active`, `recoverable: true`). A key, mouse
   button or modifier is momentarily down, or someone used the mouse/keyboard a
   moment ago. On macOS, RWI already runs a bounded 1.2s / 2.5s read-only
   activity debounce before yielding `user_active`; on Windows, RWI currently
   performs point-in-time held key/button occupancy classification without a
   debounce loop. This is **not** a ban: wait `retry_after_ms`, re-observe and
   retry the same intent with a new `request_id`. Never inject key-up/button-up
   "cleanup" yourself and never replay an uncertain action. If it keeps
   recurring, a human is actively using the machine: pause and tell the user
   rather than fighting for control.
2. **External modal / OS consent dialog & cross-display `desktop_system_modals` radar** — classification
   `external_modal_detected` or `user_consent_dialog_required`. Another app or
   the OS (Gatekeeper `CoreServicesUIAgent`, TCC privacy prompt, SecurityAgent
   password sheet, UAC/SmartScreen, an installer or updater) opened a blocking
   dialog — potentially on another display or under a system process excluded by
   `owner_contains`. This is **not** an RWI safety refusal. Launch apps
   non-blocking during startup checks and inspect `desktop_system_modals`
   (strictly omitted when empty; surfaced on `computer.targets` under
   `devices[*].state.live_desktop_facts.values`, on `computer.discover` Page-0
   before query filters, and on `computer.snapshot`, raising
   `system_modal_present: true` only when `requires_human_action: true` or
   overlapping the target):
   - `dismissible_os_dialog` (`requires_human_action: false`, e.g., Gatekeeper
     `"Open"`): if the task authorizes handling it, bind its exact window and
     dismiss via semantic `computer.click` (`AXPress` / `UIAInvoke`).
   - `protected_security_modal` / `elevated_uipi_modal` (`requires_human_action: true`,
     e.g., `SecurityAgent`, TCC, UAC, SmartScreen): report to the user exactly
     which dialog needs a human click, then continue once it is resolved. Do not
     try to bypass or auto-approve security prompts.
3. **Policy denial** — classification `policy_denied` (and authorization codes
   such as an unauthorized target/grant, including strict zero contact with
   WeChat / WXWork / WeWork / 企业微信). This is a deliberate RWI/user policy
   boundary: do not retry the same action, do not route around it via pixels,
   another tool or the terminal; report it and ask the user.

Only case 3 is a refusal. Never summarize cases 1 or 2 as "RWI blocked the
operation as unsafe" and never abandon the whole task because of them.

## Errors, reconnection and cancellation

- An unavailable device does not disable other devices or tool discovery.
  Reconnection and fresh observation are allowed. Reconnecting must **never
  replay an uncertain input**; query the original operation instead.
- Old context/window/frame references require fresh discovery after restart or
  replacement. Do not reuse handles from a previous client instance.
- An accepted action followed by `native_scene_changed` needs a new read, not a
  replay of the action or whole JS cell. If `state_retained=false`, rebuild the
  needed wrappers/bindings from current facts, while retaining native receipts.
- `computer.cancel` and Host Stop request cooperative cancellation. Inspect
  `terminal`, `native_call_pending` and `resources_released`; acknowledgement
  does not prove a native provider stopped. Do not poll already terminal success.
- `input_domain_fenced` affects that native resource domain, not the service.
  `computer.recover_input`, when authorized, performs explicit independent idle
  input-resource checks. It retains uncertain action history, does not replay an
  action and does not establish its business effect. If it reports
  `native_input_resources_held`, follow the transient-occupancy steps above
  (wait `retry_after_ms`, then call it again); it is not a permanent fence.
- If tools are absent, report native-entry discovery failure. If descriptions say
  `DIAGNOSTIC ONLY`, report that the Host loaded the obsolete task-bound entry,
  not that a business task must be prepared to unlock the new service. Do not
  disable the MCP entry, fabricate success, or substitute old CrossMacro,
  Python/PowerShell/AppleScript input, or another screenshot tool as acceptance.

Report installation, discovery, authenticated transport, native execution,
independent effect verification and business completion separately. Unsupported
platform capabilities remain unsupported until actually implemented and tested.
