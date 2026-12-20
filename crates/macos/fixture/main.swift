import AppKit

// Draw a small bitmap without an AX text value. The two windows
// deliberately differ, so a frame from Other cannot satisfy the oracle.
final class Counter: NSView {
    override var isFlipped: Bool { true }
    override func draw(_ rect: NSRect) {
        NSColor.white.setFill()
        bounds.fill()
        guard window?.title == "Octo Fixture Settings" else { return }
        NSColor.black.setFill()
        let rows = ["#.#.###.", "#.#...#.", "###.###.", "..#.#...", "..#.###."]
        for (y, row) in rows.enumerated() {
            for (x, cell) in row.enumerated() where cell == "#" {
                NSRect(x: x, y: y, width: 1, height: 1).fill()
            }
        }
    }
}

// Private pipes to the guest runner. No command can click a control.
final class Lab: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private var generation = 1

    func windowDidMove(_ notification: Notification) { generation += 1 }
    func windowDidResize(_ notification: Notification) { generation += 1 }
    func windowDidResignKey(_ notification: Notification) { generation += 1 }
    func windowWillClose(_ notification: Notification) { generation += 1 }

    private var counts = [0, 0]
    private var windows: [NSWindow] = []
    private var toggles: [NSButton] = []

    private func addWindow(_ name: String) {
        let window = NSWindow(contentRect: NSRect(x: 100 + windows.count * 340,
                              y: 300, width: 320, height: 160),
                              styleMask: [.titled, .closable, .resizable],
                              backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        if name == "Settings" { window.delegate = self }
        window.title = "Octo Fixture " + name
        window.setAccessibilityIdentifier("octo." + name)
        let toggle = NSButton(checkboxWithTitle: "Notifications", target: self,
                              action: #selector(changed(_:)))
        toggle.setAccessibilityIdentifier("notifications")
        toggle.frame = NSRect(x: 50, y: 50, width: 200, height: 32)
        window.contentView?.addSubview(toggle)
        let counter = Counter(frame: NSRect(x: 120, y: 24, width: 8, height: 5))
        counter.setAccessibilityElement(false)
        window.contentView?.addSubview(counter)
        windows.append(window)
        toggles.append(toggle)
        window.makeKeyAndOrderFront(nil)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        addWindow("Other")
        addWindow("Settings")
        // Only the explicit guest launcher requests foreground at startup.
        // Neither the fixture nor the adapter restores focus after a loss.
        DispatchQueue.main.async { NSApp.activate(ignoringOtherApps: true) }
        DispatchQueue.global().async {
            while let command = readLine() {
                DispatchQueue.main.async { self.handle(command) }
            }
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
    }

    private func handle(_ command: String) {
        switch command {
        case "other":
            windows[0].makeKeyAndOrderFront(nil)
        case "replace":
            windows.removeLast().close()
            toggles.removeLast()
            addWindow("Settings")
        case "ambiguous":
            windows[0].setAccessibilityIdentifier("octo.Settings")
        case "move":
            let origin = windows[1].frame.origin
            windows[1].setFrameOrigin(NSPoint(x: origin.x + 20, y: origin.y))
        case "disabled":
            toggles[1].isEnabled = false
        case "resize":
            windows[1].setContentSize(NSSize(width: 400, height: 200))
        case "stall":
            print("stalling")
            fflush(stdout)
            Thread.sleep(forTimeInterval: 3)
        case let hit where hit.hasPrefix("hit "):
            let fields = hit.split(separator: " ")
            guard fields.count == 3, let x = Int(fields[1]), let y = Int(fields[2]) else { return }
            let point = NSPoint(x: CGFloat(x), y: windows[1].frame.height - CGFloat(y))
            let control = windows[1].contentView?.hitTest(point)
            print(control === toggles[1] ? "notifications" : "miss")
            fflush(stdout)
        case "report":
            let settings = windows[1]
            let frame = settings.frame
            print(counts[1], counts[0], toggles[1].state.rawValue, toggles[0].state.rawValue,
                  NSApp.isActive && settings.isKeyWindow ? 1 : 0,
                  settings.windowNumber, windows[0].windowNumber,
                  Int(frame.width), Int(frame.height), Int(settings.backingScaleFactor),
                  generation)
            fflush(stdout)
        default:
            NSApp.terminate(nil)
        }
    }

    @objc private func changed(_ sender: NSButton) {
        guard let index = toggles.firstIndex(where: { $0 === sender }) else { return }
        counts[index] += 1
    }
}

guard CommandLine.arguments.dropFirst() == ["--foreground"] else { exit(2) }
let app = NSApplication.shared
let lab = Lab()
app.delegate = lab
app.setActivationPolicy(.regular)
app.run()
