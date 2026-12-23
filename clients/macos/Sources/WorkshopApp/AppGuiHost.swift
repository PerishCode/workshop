import AppKit
import SwiftUI
import WorkshopFeatures
import WorkshopKit

@MainActor
enum AppGuiHost {
    static func makeHost(container: WorkshopContainer, anchors: AnchorRegistry) -> GuiBridgeHost {
        GuiBridgeHost(
            windows: { windows() },
            inspectViews: { inspectWindow(id: $0) },
            captureScreenshot: { command in
                try captureScreenshot(command: command, container: container, anchors: anchors)
            },
            relaunch: { scheduleRelaunch() }
        )
    }

    private static func windows() -> [GuiWindow] {
        NSApp.windows.map { window in
            let rect = window.frame
            let bounds = AnchorBounds(x: rect.minX, y: rect.minY, width: rect.width, height: rect.height)
            return GuiWindow(
                id: String(window.windowNumber),
                title: window.title,
                kind: "live",
                route: nil,
                bounds: bounds,
                scaleFactor: window.backingScaleFactor,
                theme: nil,
                focused: window.isMainWindow,
                visible: window.isVisible
            )
        }
    }

    private static func liveWindow(id: String?) -> NSWindow? {
        let candidates = NSApp.windows.filter { $0.isVisible && $0.contentView != nil }
        if let id, let match = candidates.first(where: { String($0.windowNumber) == id }) { return match }
        if let usable = candidates.first(where: { $0.frame.width > 100 && $0.frame.height > 100 }) { return usable }
        return NSApp.mainWindow ?? NSApp.keyWindow
    }

    private static func inspectWindow(id: String?) -> GuiTreeSnapshot? {
        guard let root = liveWindow(id: id)?.contentView else { return nil }
        let frame = root.superview?.bounds ?? root.bounds
        return inspect(root, in: frame)
    }

    private static func inspect(_ view: NSView?, in bounds: NSRect) -> GuiTreeSnapshot {
        let frame = view?.frame ?? bounds
        return GuiTreeSnapshot(
            anchorId: view?.identifier?.rawValue,
            role: String(describing: type(of: view)),
            label: view?.accessibilityLabel(),
            value: nil,
            bounds: AnchorBounds(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height),
            visible: !(view?.isHidden ?? false),
            enabled: true,
            focused: view?.window?.firstResponder === view,
            source: nil,
            lint: [],
            children: view?.subviews.map { inspect($0, in: frame) } ?? []
        )
    }

    private static func captureScreenshot(
        command: GuiCommand,
        container: WorkshopContainer,
        anchors: AnchorRegistry
    ) throws -> GuiScreenshot {
        let live = liveWindow(id: command.windowId)
        let offscreen =
            command.route != nil || command.theme != nil || command.width != nil || command.height != nil || live == nil
        let stage = offscreen ? InspectionStage() : nil
        defer { stage?.teardown() }
        let view = try resolveCaptureView(
            command: command, live: live, stage: stage, container: container, anchors: anchors
        )
        let target = resolveTargetRect(command: command, view: view, anchors: anchors)
        guard target.width > 0, target.height > 0, let rep = view.bitmapImageRepForCachingDisplay(in: target) else {
            throw NSError(domain: "GuiBridge", code: 8, userInfo: [NSLocalizedDescriptionKey: "empty capture rect"])
        }
        fillBackground(of: rep, for: view)
        view.cacheDisplay(in: target, to: rep)
        let data = rep.representation(using: .png, properties: [:])?.base64EncodedString() ?? ""
        return GuiScreenshot(
            pngBase64: data,
            width: rep.pixelsWide,
            height: rep.pixelsHigh,
            scaleFactor: Double(live?.backingScaleFactor ?? 1),
            lintCount: 0
        )
    }

    private static func fillBackground(of rep: NSBitmapImageRep, for view: NSView) {
        guard let context = NSGraphicsContext(bitmapImageRep: rep) else { return }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = context
        view.effectiveAppearance.performAsCurrentDrawingAppearance {
            NSColor.windowBackgroundColor.setFill()
            NSRect(origin: .zero, size: rep.size).fill()
        }
        NSGraphicsContext.restoreGraphicsState()
    }

    private static func resolveCaptureView(
        command: GuiCommand,
        live: NSWindow?,
        stage: InspectionStage?,
        container: WorkshopContainer,
        anchors: AnchorRegistry
    ) throws -> NSView {
        if let stage {
            let size = NSSize(width: command.width ?? 1120, height: command.height ?? 740)
            if let raw = command.route, let route = WorkshopRoute.parse(raw) {
                container.navigation.open(route: route)
            }
            let appearance: NSAppearance.Name? = command.theme.map { $0 == "light" ? .aqua : .darkAqua }
            let offscreenAnchors = AnchorRegistry()
            let root = RootSplitView().environment(container).workshopAnchorSink(offscreenAnchors)
            return stage.renderOffscreen(rootView: root, size: size, appearanceName: appearance)
        }
        guard let contentView = live?.contentView else {
            throw NSError(domain: "GuiBridge", code: 7, userInfo: [NSLocalizedDescriptionKey: "window unavailable"])
        }
        return contentView
    }

    private static func resolveTargetRect(
        command: GuiCommand,
        view: NSView,
        anchors: AnchorRegistry
    ) -> NSRect {
        guard let anchorId = command.anchor,
            let node = anchors.snapshot().first(where: { $0.id == anchorId })
        else {
            return view.bounds
        }
        let rect = NSRect(x: node.bounds.x, y: node.bounds.y, width: node.bounds.width, height: node.bounds.height)
        return rect.intersection(view.bounds)
    }

    private static func scheduleRelaunch() {
        Task {
            try? await Task.sleep(for: .milliseconds(150))
            let path =
                Bundle.main.bundlePath.hasSuffix(".app")
                ? Bundle.main.bundlePath
                : FileManager.default.homeDirectoryForCurrentUser.appending(path: "Applications/Workshop.app").path
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/usr/bin/open")
            process.arguments = ["-n", path]
            try? process.run()
            NSApp.terminate(nil)
        }
    }
}
