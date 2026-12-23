import AppKit

@MainActor final class InspectionStage {
    let window: NSWindow
    var view: NSView
    init(view: NSView) {
        self.view = view
        window = NSWindow(
            contentRect: NSRect(x: -20_000, y: -20_000, width: 1000, height: 700), styleMask: [.borderless],
            backing: .buffered, defer: true)
        window.contentView = view
        window.isReleasedWhenClosed = false
        window.orderBack(nil)
    }
}
