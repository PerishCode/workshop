import AppKit
import SwiftUI
import WorkshopKit

@MainActor
final class InspectionStage {
    private var window: NSWindow?

    init() {}

    func renderOffscreen<Content: View>(
        rootView: Content,
        size: NSSize = NSSize(width: 1120, height: 740),
        appearanceName: NSAppearance.Name? = nil
    ) -> NSView {
        teardown()
        let host = NSHostingView(rootView: rootView)
        host.sizingOptions = []
        let stage = NSWindow(
            contentRect: NSRect(x: -20_000, y: -20_000, width: size.width, height: size.height),
            styleMask: [.borderless],
            backing: .buffered,
            defer: true
        )
        stage.animationBehavior = .none
        stage.hasShadow = false
        stage.isReleasedWhenClosed = false
        if let appearanceName, let appearance = NSAppearance(named: appearanceName) {
            host.appearance = appearance
            stage.appearance = appearance
        }
        host.frame = NSRect(origin: .zero, size: size)
        stage.contentView = host
        stage.orderBack(nil)
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.08))
        host.layoutSubtreeIfNeeded()
        stage.displayIfNeeded()
        window = stage
        return host
    }

    func teardown() {
        guard let window else { return }
        window.contentView = nil
        window.orderOut(nil)
        window.close()
        self.window = nil
    }
}
