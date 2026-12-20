import AppKit

// Only for a disposable, authorized, unlocked guest. No network or file I/O.
final class Lab: NSObject, NSApplicationDelegate {
    var windows: [NSWindow] = []

    func applicationDidFinishLaunching(_ notification: Notification) {
        for name in ["Other", "Settings"] {
            let window = NSWindow(contentRect: NSRect(x: 100 + windows.count * 340,
                                y: 300, width: 320, height: 160),
                                styleMask: [.titled, .closable, .resizable],
                                backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.title = "Octo Fixture " + name
            window.setAccessibilityIdentifier("octo." + name)
            let toggle = NSButton(checkboxWithTitle: "Notifications", target: self,
                                  action: #selector(changed(_:)))
            toggle.setAccessibilityIdentifier("notifications")
            toggle.frame = NSRect(x: 50, y: 50, width: 200, height: 32)
            window.contentView?.addSubview(toggle)
            windows.append(window)
            window.makeKeyAndOrderFront(nil)
        }
    }

    @objc func changed(_ sender: NSButton) {
        guard let index = windows.firstIndex(where: { $0 === sender.window }) else { return }
        print(index == 1 ? "settings" : "other", sender.state == .on ? "on" : "off")
        fflush(stdout)
    }
}

let app = NSApplication.shared
let lab = Lab()
app.delegate = lab
app.setActivationPolicy(.regular)
app.run()
