import Combine
import SwiftUI
import WorkshopCore

struct RootSplitView: View {
    @EnvironmentObject private var store: WorkbenchStore
    @StateObject private var state = ViewState()

    var body: some View {
        NavigationSplitView {
            GroupSidebarView()
        } detail: {
            StreamWorkspaceView()
        }
        .inspector(isPresented: $state.showInspector) { InspectorPanelView() }
        .overlay(alignment: .bottom) { DockbarView() }
        .toolbar {
            ToolbarItemGroup {
                Label(store.connectionState, systemImage: "circle.fill").foregroundStyle(.secondary)
                Button("Refresh", systemImage: "arrow.clockwise") { Task { await store.refresh() } }
                Button("Inspector", systemImage: "sidebar.right") { state.showInspector.toggle() }
            }
        }
        .sheet(item: $store.activeFeedbackAnchor) { FeedbackSheet(anchor: $0) }
        .coordinateSpace(name: "workshopWindow")
    }
}

private final class ViewState: ObservableObject {
    @Published var showInspector = true
}

private struct FeedbackSheet: View {
    @EnvironmentObject private var store: WorkbenchStore
    @StateObject private var draft = FeedbackDraft()
    let anchor: FeedbackAnchor

    var body: some View {
        VStack(alignment: .leading) {
            Text("Send Feedback").font(.headline)
            Text("\(anchor.component) · \(anchor.scope) · \(anchor.id ?? "")").foregroundStyle(.secondary)
            TextEditor(text: $draft.comment).frame(minHeight: 120)
            Picker("Target", selection: $draft.target) {
                Text("Secretary forge").tag("forge")
                Text("Selected agent").tag(store.selectedAgentId ?? "")
            }
            HStack {
                Spacer()
                Button("Send") { send() }.disabled(draft.comment.isEmpty)
            }
        }.padding().frame(width: 420)
    }

    private func send() {
        Task {
            await store.sendFeedback(
                anchor: anchor, comment: draft.comment, targetAgentId: draft.target == "forge" ? nil : draft.target)
            store.activeFeedbackAnchor = nil
        }
    }
}

private final class FeedbackDraft: ObservableObject {
    @Published var comment = ""
    @Published var target = "forge"
}
