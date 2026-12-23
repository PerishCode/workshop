import SwiftUI
import WorkshopCore

struct WorkshopAnchorModifier: ViewModifier {
    @EnvironmentObject private var store: WorkbenchStore
    let anchor: FeedbackAnchor

    func body(content: Content) -> some View {
        content.contextMenu { Button("Send Feedback…") { store.activeFeedbackAnchor = anchor } }
    }
}

extension View {
    func workshopAnchor(component: String, scope: String, id: String? = nil, meta: [String: String] = [:]) -> some View
    {
        modifier(WorkshopAnchorModifier(anchor: FeedbackAnchor(component: component, scope: scope, id: id, meta: meta)))
    }
}
