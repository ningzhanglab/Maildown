// Prints a line whenever the Dock, the list of running apps or the app in front changes. Used by tests/mac.py.
import AppKit
import ApplicationServices

setvbuf(stdout, nil, _IOLBF, 0)
let bundle = CommandLine.arguments[1]
let start = Date()
let trusted = AXIsProcessTrusted()

/// Titles of the Dock's items. Needs the accessibility permission.
func tiles() -> String {
    guard trusted, let dock = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first else { return "?" }
    func children(_ element: AXUIElement) -> [AXUIElement] {
        var value: CFTypeRef?
        AXUIElementCopyAttributeValue(element, kAXChildrenAttribute as CFString, &value)
        return value as? [AXUIElement] ?? []
    }
    let items = children(AXUIElementCreateApplication(dock.processIdentifier)).flatMap(children)
    return String(items.filter { var title: CFTypeRef?; AXUIElementCopyAttributeValue($0, kAXTitleAttribute as CFString, &title); return title as? String == "Maildown" }.count)
}

var last = ""
while true {
    RunLoop.current.run(until: Date().addingTimeInterval(0.01))
    let apps = NSRunningApplication.runningApplications(withBundleIdentifier: bundle).map { "\($0.processIdentifier)/\($0.activationPolicy.rawValue)" }.joined(separator: ",")
    let line = "apps=[\(apps)] tiles=\(tiles()) front=\(NSWorkspace.shared.frontmostApplication?.localizedName ?? "-")"
    if line != last { print("\(Int(Date().timeIntervalSince(start) * 1000)) \(line)"); last = line }
}
