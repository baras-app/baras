// Looks at the desktop and plays the player's hand for gui_check.py. Prints JSON.
//   desktop windows                     every window, those on screen first and front to back; who is active
//   desktop display                     the main display's mode and the ones it offers, Retina ones included
//   desktop click <x> <y>
//   desktop drag <x> <y> <x2> <y2> [window id]    with the window's frame after every step
//   desktop key <key code> [cmd,ctrl,alt,shift]
// Points are in global display coordinates from the top left, as CGWindowList gives them.
import AppKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("desktop: \(message)\n".utf8))
    exit(1)
}

func output(_ value: Any) {
    guard let data = try? JSONSerialization.data(withJSONObject: value, options: [.prettyPrinted, .sortedKeys]) else {
        fail("no JSON for the answer")
    }
    FileHandle.standardOutput.write(data)
    FileHandle.standardOutput.write(Data("\n".utf8))
}

// ─── Windows ───

func windowInfo(_ options: CGWindowListOption, _ window: CGWindowID = kCGNullWindowID) -> [[String: Any]] {
    CGWindowListCopyWindowInfo(options, window) as? [[String: Any]] ?? []
}

func frame(_ info: [String: Any]) -> [String: Double] {
    guard let bounds = info[kCGWindowBounds as String] as? NSDictionary,
        let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary)
    else { return ["x": 0, "y": 0, "width": 0, "height": 0] }
    return [
        "x": Double(rect.origin.x), "y": Double(rect.origin.y),
        "width": Double(rect.size.width), "height": Double(rect.size.height),
    ]
}

func number(_ info: [String: Any], _ key: CFString) -> NSNumber {
    info[key as String] as? NSNumber ?? 0
}

func listWindows() -> [[String: Any]] {
    // Only the on-screen list is documented as front to back
    let shown = windowInfo([.optionOnScreenOnly])
    let shownIDs = Set(shown.map { number($0, kCGWindowNumber).intValue })
    let hidden = windowInfo([.optionAll]).filter { !shownIDs.contains(number($0, kCGWindowNumber).intValue) }
    func describe(_ info: [String: Any], order: Int?) -> [String: Any] {
        [
            "id": number(info, kCGWindowNumber), "pid": number(info, kCGWindowOwnerPID),
            "owner": info[kCGWindowOwnerName as String] as? String ?? "",
            "layer": number(info, kCGWindowLayer), "alpha": number(info, kCGWindowAlpha),
            "frame": frame(info), "on_screen": order != nil, "order": order.map { $0 as Any } ?? NSNull(),
        ]
    }
    return shown.enumerated().map { describe($0.element, order: $0.offset) } + hidden.map { describe($0, order: nil) }
}

func listApps() -> [[String: Any]] {
    NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular }.map {
        [
            "pid": Int($0.processIdentifier), "bundle": $0.bundleIdentifier ?? "", "name": $0.localizedName ?? "",
            "hidden": $0.isHidden,
        ]
    }
}

// ─── Display ───

func describe(_ mode: CGDisplayMode) -> [String: Int] {
    ["width": mode.width, "height": mode.height, "pixel_width": mode.pixelWidth, "pixel_height": mode.pixelHeight]
}

func displayModes() -> [String: Any] {
    let display = CGMainDisplayID()
    let options = [kCGDisplayShowDuplicateLowResolutionModes: true] as CFDictionary
    let modes = CGDisplayCopyAllDisplayModes(display, options) as? [CGDisplayMode] ?? []
    return [
        "now": CGDisplayCopyDisplayMode(display).map { describe($0) as Any } ?? NSNull(),
        "offered": modes.filter { $0.isUsableForDesktopGUI() }.map { describe($0) },
    ]
}

// ─── Input ───

let source = CGEventSource(stateID: .hidSystemState)

func pause(_ milliseconds: UInt32) { usleep(milliseconds * 1000) }

func mouse(_ type: CGEventType, _ point: CGPoint) {
    guard let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point, mouseButton: .left)
    else { fail("no mouse event") }
    event.setIntegerValueField(.mouseEventClickState, value: type == .mouseMoved ? 0 : 1)
    event.post(tap: .cghidEventTap)
}

func click(_ point: CGPoint) {
    mouse(.mouseMoved, point)
    pause(200)
    mouse(.leftMouseDown, point)
    pause(80)
    mouse(.leftMouseUp, point)
    pause(100)
}

/// The pause after each step is longer than BARAS needs to read the pointer and move the window
func drag(from start: CGPoint, to end: CGPoint, watching window: CGWindowID?) -> [[String: Any]] {
    let steps = 15
    mouse(.mouseMoved, start)
    pause(200)
    mouse(.leftMouseDown, start)
    pause(200)
    var samples: [[String: Any]] = []
    for step in 1...steps {
        let share = CGFloat(step) / CGFloat(steps)
        let point = CGPoint(x: start.x + (end.x - start.x) * share, y: start.y + (end.y - start.y) * share)
        mouse(.leftMouseDragged, point)
        pause(120)
        var sample: [String: Any] = ["x": Double(point.x), "y": Double(point.y)]
        if let window, let info = windowInfo([.optionIncludingWindow], window).first { sample["frame"] = frame(info) }
        samples.append(sample)
    }
    mouse(.leftMouseUp, end)
    pause(100)
    return samples
}

func key(_ code: CGKeyCode, _ modifiers: String) {
    let known: [String: CGEventFlags] = [
        "cmd": .maskCommand, "ctrl": .maskControl, "alt": .maskAlternate, "shift": .maskShift,
    ]
    var flags: CGEventFlags = []
    for name in modifiers.split(separator: ",") {
        guard let flag = known[String(name)] else { fail("unknown modifier \(name)") }
        flags.insert(flag)
    }
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else {
            fail("no key event")
        }
        event.flags = flags
        event.post(tap: .cghidEventTap)
        pause(60)
    }
}

// ─── Command line ───

@main
enum Desktop {
    static func main() {
        let arguments = Array(CommandLine.arguments.dropFirst())
        let numbers = arguments.dropFirst().compactMap { Double($0) }

        switch arguments.first {
        case "windows":
            output([
                "active_pid": Int(NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0),
                "may_send_input": CGPreflightPostEventAccess(),
                "apps": listApps(),
                "windows": listWindows(),
            ])
        case "display":
            output(displayModes())
        case "click" where numbers.count == 2:
            click(CGPoint(x: numbers[0], y: numbers[1]))
        case "drag" where numbers.count >= 4:
            let window = numbers.count > 4 ? CGWindowID(numbers[4]) : nil
            let start = CGPoint(x: numbers[0], y: numbers[1])
            output(drag(from: start, to: CGPoint(x: numbers[2], y: numbers[3]), watching: window))
        case "key" where !numbers.isEmpty:
            key(CGKeyCode(numbers[0]), arguments.count > 2 ? arguments[2] : "")
        default:
            fail("usage: see the top of desktop.swift")
        }
    }
}
