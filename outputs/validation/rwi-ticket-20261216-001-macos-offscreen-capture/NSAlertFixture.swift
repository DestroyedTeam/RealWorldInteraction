import AppKit
import ScreenCaptureKit

let evidenceDir = CommandLine.arguments.count > 1
    ? CommandLine.arguments[1]
    : "/tmp/rwi-nsalert-fixture/evidence"

func writeRecord(_ name: String, _ record: [String: Any]) {
    let data = try! JSONSerialization.data(withJSONObject: record, options: [.sortedKeys])
    let url = URL(fileURLWithPath: "\(evidenceDir)/\(name).json")
    try! data.write(to: url, options: .atomic)
    print(String(data: data, encoding: .utf8)!)
    fflush(stdout)
}

func rectArray(_ r: NSRect) -> [Double] {
    [r.origin.x, r.origin.y, r.size.width, r.size.height]
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)

let base = NSWindow(
    contentRect: NSRect(x: 180, y: 180, width: 520, height: 320),
    styleMask: [.titled, .closable, .miniaturizable],
    backing: .buffered,
    defer: false
)
base.title = "RWI Offscreen NSAlert Fixture Base"
let label = NSTextField(labelWithString: "Isolated RWI Issue #75 NSAlert fixture")
label.frame = NSRect(x: 40, y: 140, width: 440, height: 28)
base.contentView?.addSubview(label)
base.makeKeyAndOrderFront(nil)

let alert = NSAlert()
alert.messageText = "RWI offscreen NSAlert fixture"
alert.informativeText = "Read-only observation fixture. No RWI input is sent. Auto closes."
let confirm = alert.addButton(withTitle: "Confirm")
let panel = alert.window
panel.title = "RWI Fixture Alert"
let startedAt = Date()

var didAfter = false
var didClick = false
var monitor: Any?

func targetAtButton(_ stage: String, extra: [String: Any] = [:]) {
    let rect = panel.convertToScreen(confirm.convert(confirm.bounds, to: nil))
    let point = NSPoint(x: rect.midX, y: rect.midY)
    let hitNumber = NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0)
    let hitClass = app.windows.first(where: { $0.windowNumber == hitNumber })
        .map { String(describing: type(of: $0)) } ?? "other"
    var record: [String: Any] = [
        "stage": stage,
        "pid": getpid(),
        "base_window": base.windowNumber,
        "base_title": base.title,
        "alert_panel_window": panel.windowNumber,
        "alert_panel_class": String(describing: type(of: panel)),
        "button_center": [Double(point.x), Double(point.y)],
        "button_rect": rectArray(rect),
        "click_target_window": hitNumber,
        "click_target_class": hitClass,
        "alert_is_key": panel.isKeyWindow,
        "alert_is_visible": panel.isVisible,
        "button_enabled": confirm.isEnabled,
        "rwi_sent_input": false,
        "windows": app.windows.map { w in
            [
                "number": w.windowNumber,
                "class": String(describing: type(of: w)),
                "visible": w.isVisible,
                "key": w.isKeyWindow,
                "frame": rectArray(w.frame),
                "ignores_mouse": w.ignoresMouseEvents,
            ] as [String: Any]
        },
    ]
    for (k, v) in extra { record[k] = v }
    writeRecord(stage, record)
}

func sckRecord(_ stage: String, extra: [String: Any] = [:], then: @escaping ([String: Any]) -> Void) {
    let panelNumber = UInt32(panel.windowNumber)
    let baseNumber = UInt32(base.windowNumber)
    SCShareableContent.getCurrentProcessShareableContent { content, error in
        var rows: [[String: Any]] = []
        var panelOnScreen = false
        var baseOnScreen = false
        if let windows = content?.windows {
            for window in windows {
                let isPanel = window.windowID == panelNumber
                let isBase = window.windowID == baseNumber
                if isPanel { panelOnScreen = window.isOnScreen }
                if isBase { baseOnScreen = window.isOnScreen }
                rows.append([
                    "id": Int(window.windowID),
                    "is_on_screen": window.isOnScreen,
                    "frame": rectArray(window.frame),
                    "is_alert_panel": isPanel,
                    "is_base": isBase,
                ])
            }
        }
        var record: [String: Any] = [
            "stage": stage,
            "pid": getpid(),
            "alert_panel_window": panel.windowNumber,
            "base_window": base.windowNumber,
            "alert_scwindow_is_on_screen": panelOnScreen,
            "base_scwindow_is_on_screen": baseOnScreen,
            "sc_error": (error as NSError?)?.code ?? 0,
            "windows": rows,
            "capture_attempted_by_fixture": false,
        ]
        for (k, v) in extra { record[k] = v }
        DispatchQueue.main.async {
            writeRecord(stage, record)
            then(record)
        }
    }
}

func later(_ seconds: TimeInterval, _ action: @escaping () -> Void) {
    let timer = Timer(fire: Date().addingTimeInterval(seconds), interval: 0, repeats: false) { _ in
        action()
    }
    for mode in [RunLoop.Mode.default, .modalPanel, .common] {
        RunLoop.main.add(timer, forMode: mode)
    }
}

monitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseUp]) { event in
    let record: [String: Any] = [
        "stage": "local_event",
        "type": event.type == .leftMouseDown ? "leftMouseDown" : "leftMouseUp",
        "window_number": event.windowNumber,
        "window_class": app.windows.first(where: { $0.windowNumber == event.windowNumber })
            .map { String(describing: type(of: $0)) } ?? "other",
        "location_in_window": [Double(event.locationInWindow.x), Double(event.locationInWindow.y)],
        "timestamp": event.timestamp,
    ]
    writeRecord("local_events_\(Int(Date().timeIntervalSince1970 * 1000))", record)
    return event
}

later(0.2) {
    app.activate(ignoringOtherApps: true)
}
later(1.0) {
    guard panel.windowNumber > 0 else {
        writeRecord("fixture_error", ["error": "panel has no window number"])
        return
    }
    sckRecord("before_sck") { _ in
        targetAtButton("before")
    }
}
let pollTimer = Timer(fire: Date().addingTimeInterval(1.5), interval: 0.25, repeats: true) { _ in
        let fm = FileManager.default
        if !didAfter && fm.fileExists(atPath: "\(evidenceDir)/after_request") {
            didAfter = true
            sckRecord("after_sck") { _ in
                targetAtButton("after")
                writeRecord("after_done", ["done": true, "pid": getpid()])
                DispatchQueue.main.asyncAfter(deadline: .now() + 2.0) {
                    writeRecord("fixture_exit", ["reason": "after_done", "pid": getpid()])
                    NSApp.abortModal()
                    panel.close()
                    base.close()
                    exit(0)
                }
            }
        }
        if !didClick && fm.fileExists(atPath: "\(evidenceDir)/click_request") {
            didClick = true
            targetAtButton("before_synthetic_click")
            let rect = panel.convertToScreen(confirm.convert(confirm.bounds, to: nil))
            let p = CGPoint(x: rect.midX, y: rect.midY)
            let down = CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: p, mouseButton: .left)!
            let up = CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: p, mouseButton: .left)!
            down.post(tap: .cghidEventTap)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) {
                up.post(tap: .cghidEventTap)
            }
        }
        if Date().timeIntervalSince(startedAt) > 32 {
            targetAtButton("fixture_timeout")
            writeRecord("fixture_exit", ["reason": "timeout", "pid": getpid()])
            NSApp.abortModal()
            panel.close()
            base.close()
            exit(0)
        }
}
for mode in [RunLoop.Mode.default, .modalPanel, .common] {
    RunLoop.main.add(pollTimer, forMode: mode)
}

targetAtButton("launch")
_ = alert.runModal()
targetAtButton("after_modal_return")
panel.close()
base.close()
writeRecord("fixture_exit", ["reason": "modal_returned", "pid": getpid()])
