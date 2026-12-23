import AppKit
import SwiftUI
import WorkshopCore

struct WorkshopAnchorModifier: ViewModifier {
    @EnvironmentObject private var store: WorkbenchStore
    @EnvironmentObject private var anchors: AnchorRegistry
    let anchor: FeedbackAnchor
    let role: String
    let label: String?
    let actions: [String: @MainActor (String?) -> Void]
    let file: String
    let line: Int

    func body(content: Content) -> some View {
        content
            .accessibilityIdentifier(anchor.id ?? anchor.component)
            .background(probe.allowsHitTesting(false))
            .contextMenu { Button("Send Feedback…") { store.activeFeedbackAnchor = anchor } }
    }

    private var probe: some View {
        AnchorProbe(
            id: anchor.id ?? anchor.component,
            role: role,
            label: label,
            file: file,
            line: line,
            actions: actions,
            registry: anchors
        )
    }
}

private struct AnchorProbe: NSViewRepresentable {
    let id: String
    let role: String
    let label: String?
    let file: String
    let line: Int
    let actions: [String: @MainActor (String?) -> Void]
    let registry: AnchorRegistry

    func makeNSView(context: Context) -> AnchorProbeView {
        let view = AnchorProbeView()
        configure(view)
        return view
    }

    func updateNSView(_ nsView: AnchorProbeView, context: Context) {
        configure(nsView)
        nsView.reportFrame()
    }

    private func configure(_ view: AnchorProbeView) {
        view.anchorId = id
        view.role = role
        view.label = label
        view.file = file
        view.line = line
        view.actions = actions
        view.registry = registry
    }
}

@MainActor
private final class AnchorProbeView: NSView {
    private let owner = UUID()
    var anchorId = ""
    var role = "group"
    var label: String?
    var file = ""
    var line = 0
    var actions: [String: @MainActor (String?) -> Void] = [:]
    weak var registry: AnchorRegistry?
    private var registeredId: String?

    override var intrinsicContentSize: NSSize {
        NSSize(width: NSView.noIntrinsicMetric, height: NSView.noIntrinsicMetric)
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil {
            if let registeredId { registry?.unregister(id: registeredId, owner: owner) }
            registeredId = nil
            return
        }
        reportFrame()
    }

    override func layout() {
        super.layout()
        reportFrame()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        reportFrame()
    }

    override func setFrameOrigin(_ newOrigin: NSPoint) {
        super.setFrameOrigin(newOrigin)
        reportFrame()
    }

    func reportFrame() {
        guard let window, let contentView = window.contentView, bounds.width > 0, bounds.height > 0,
            let registry, !anchorId.isEmpty
        else { return }
        if let registeredId, registeredId != anchorId {
            registry.unregister(id: registeredId, owner: owner)
        }
        let inContent = isDescendant(of: contentView)
        let target = inContent ? contentView : (contentView.superview ?? contentView)
        let raw = convert(bounds, to: target)
        let flippedY = target.isFlipped ? raw.minY : target.bounds.height - raw.maxY
        let normalized = CGRect(x: raw.minX, y: flippedY, width: raw.width, height: raw.height)
        registry.register(
            id: anchorId, role: role, label: label, bounds: normalized, file: file, line: line, actions: actions,
            inToolbar: !inContent, owner: owner)
        registeredId = anchorId
    }
}

extension View {
    func workshopAnchor(
        component: String, scope: String, id: String? = nil, meta: [String: String] = [:], role: String = "group",
        label: String? = nil,
        actions: [String: @MainActor (String?) -> Void] = [:], file: String = #fileID, line: Int = #line
    ) -> some View {
        let source = meta.merging(["file": file, "line": String(line)]) { current, _ in current }
        let feedback = FeedbackAnchor(component: component, scope: scope, id: id, meta: source)
        return modifier(
            WorkshopAnchorModifier(anchor: feedback, role: role, label: label, actions: actions, file: file, line: line)
        )
    }
}
