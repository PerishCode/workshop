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
        content.accessibilityIdentifier(anchor.id ?? anchor.component).background(
            GeometryReader { proxy in
                Color.clear.onAppear { register(proxy.frame(in: .global)) }.onDisappear(perform: unregister)
            }
        ).contextMenu { Button("Send Feedback…") { store.activeFeedbackAnchor = anchor } }
    }
    private func register(_ bounds: CGRect) {
        anchors.register(
            id: anchor.id ?? anchor.component, role: role, label: label, bounds: bounds, file: file,
            line: line, actions: actions)
    }
    private func unregister() { anchors.unregister(id: anchor.id ?? anchor.component) }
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
