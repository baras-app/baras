// Stands in for the game in macos-gui.yml: an ordinary app with a window over the whole screen, shown the way one of
// the Wine builds shows SWTOR. Writes what happens to it (focus, clicks, keys) to a file, one JSON object per line.
//   standin <level0|level26|space|captured> <events file>
// gui_check.py packs it as an app whose program is called swtor.exe, so BARAS's game detection finds it.
import AppKit

enum Mode: String {
    /// SWTOR on Mac: normal level, menu bar and Dock hidden
    case level0
    /// Stock Wine: one above the menu bar's status level while active, normal level while not
    case level26
    /// A native fullscreen Space of its own
    case space
    /// Stock Wine in exclusive Fullscreen at another resolution: display captured, window on the shielding level
    case captured
}

/// What happened to the window, for gui_check.py to read
final class Events {
    private let file: FileHandle

    init(path: String) throws {
        try Data().write(to: URL(fileURLWithPath: path))
        file = try FileHandle(forWritingTo: URL(fileURLWithPath: path))
    }

    func report(_ event: String, _ details: [String: Any] = [:]) {
        var line = details
        line["event"] = event
        line["at"] = Date().timeIntervalSince1970
        guard var data = try? JSONSerialization.data(withJSONObject: line, options: [.sortedKeys]) else { return }
        data.append(0x0A)
        try? file.write(contentsOf: data)
    }
}

final class GameView: NSView {
    var label = ""
    var events: Events?

    override var acceptsFirstResponder: Bool { true }

    // One flat color: gui_check.py tells an overlay from the game by it
    override func draw(_ dirtyRect: NSRect) {
        NSColor(srgbRed: 0.10, green: 0.35, blue: 0.60, alpha: 1).setFill()
        bounds.fill()
        let label = NSString(string: label)
        let attributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 18), .foregroundColor: NSColor.white,
        ]
        let size = label.size(withAttributes: attributes)
        label.draw(at: NSPoint(x: (bounds.width - size.width) / 2, y: 12), withAttributes: attributes)
    }

    override func mouseDown(with event: NSEvent) {
        // From the top left of the main display, like CGEvent and CGWindowList
        let point = event.cgEvent?.location ?? .zero
        events?.report("mouseDown", ["x": Double(point.x), "y": Double(point.y)])
    }

    override func keyDown(with event: NSEvent) {
        events?.report("keyDown", ["code": Int(event.keyCode)])
    }
}

/// A borderless window takes no keys unless it says so
final class GameWindow: NSWindow {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
}

final class Game: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let mode: Mode
    private let events: Events
    private var window: GameWindow?

    init(mode: Mode, events: Events) {
        self.mode = mode
        self.events = events
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard let screen = NSScreen.screens.first else {
            events.report("failed", ["reason": "no screen"])
            exit(1)
        }
        let style: NSWindow.StyleMask = mode == .space ? [.titled, .closable, .resizable] : [.borderless]
        let window = GameWindow(contentRect: screen.frame, styleMask: style, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.title = "Stand-in"
        window.delegate = self
        let view = GameView(frame: screen.frame)
        view.label = "Stand-in for the game: \(mode.rawValue)"
        view.events = events
        window.contentView = view
        self.window = window

        switch mode {
        case .level0:
            NSApp.presentationOptions = [.hideDock, .hideMenuBar]
        case .level26:
            setWineLevel(active: NSApp.isActive)
        case .space:
            window.collectionBehavior = [.fullScreenPrimary]
        case .captured:
            let result = CGDisplayCapture(CGMainDisplayID())
            events.report("captured", ["ok": result == .success])
            window.level = NSWindow.Level(rawValue: Int(CGShieldingWindowLevel()) + 1)
        }

        // Keys go to the window itself otherwise
        window.makeFirstResponder(view)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        events.report("started", ["mode": mode.rawValue, "window": window.windowNumber, "pid": Int(getpid())])

        if mode == .space {
            // Wine too enters it once the window has been up for a moment
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { window.toggleFullScreen(nil) }
        }
    }

    func applicationDidBecomeActive(_ notification: Notification) {
        setWineLevel(active: true)
        events.report("active")
    }

    func applicationWillResignActive(_ notification: Notification) {
        setWineLevel(active: false)
        events.report("inactive")
    }

    private func setWineLevel(active: Bool) {
        guard mode == .level26, let window else { return }
        window.level = active ? NSWindow.Level(rawValue: NSWindow.Level.statusBar.rawValue + 1) : .normal
    }

    func windowDidEnterFullScreen(_ notification: Notification) {
        let isFullscreen = window?.styleMask.contains(.fullScreen) ?? false
        events.report("fullscreen", ["ok": isFullscreen, "active_space": window?.isOnActiveSpace ?? false])
    }

    func windowDidFailToEnterFullScreen(_ window: NSWindow) {
        events.report("fullscreen", ["ok": false])
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

@main
enum Standin {
    @MainActor static func main() throws {
        let arguments = CommandLine.arguments
        guard arguments.count == 3, let mode = Mode(rawValue: arguments[1]) else {
            FileHandle.standardError.write(Data("usage: standin <level0|level26|space|captured> <events file>\n".utf8))
            exit(2)
        }
        let game = Game(mode: mode, events: try Events(path: arguments[2]))
        let app = NSApplication.shared
        app.delegate = game
        app.setActivationPolicy(.regular)
        // The app holds its delegate weakly
        withExtendedLifetime(game) { app.run() }
    }
}
