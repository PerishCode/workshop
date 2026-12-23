import AppKit

@MainActor final class InspectionStage {
    let window: NSWindow
    var view: NSView?
    init(view: NSView, size: NSSize = NSSize(width: 1000, height: 700)) {
        self.view = view
        window = NSWindow(
            contentRect: NSRect(x: -20_000, y: -20_000, width: size.width, height: size.height),
            styleMask: [.borderless], backing: .buffered, defer: true)
        window.animationBehavior = .none
        window.hasShadow = false
        window.isReleasedWhenClosed = false
        window.contentView = view
        window.orderBack(nil)
    }

    func teardown() {
        window.contentView = nil
        window.orderOut(nil)
        window.close()
        view = nil
    }
}
