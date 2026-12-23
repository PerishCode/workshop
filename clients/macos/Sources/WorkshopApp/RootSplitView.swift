import Combine
import SwiftUI
import WorkshopCore

struct RootSplitView: View {
    @EnvironmentObject private var store: WorkbenchStore
    @StateObject private var state = ViewState()

    var body: some View {
        NavigationSplitView {
            sidebarContent
        } detail: {
            detailContent
        }
        .inspector(isPresented: $state.showInspector) { inspectorContent }
        .overlay(alignment: .bottom) { DockbarView() }
        .toolbar {
            ToolbarItem(placement: .navigation) {
                modePicker
            }
            ToolbarItemGroup {
                Label(store.connectionState, systemImage: "circle.fill").foregroundStyle(.secondary)
                Button("Refresh", systemImage: "arrow.clockwise") { refreshActive() }
                Button("Inspector", systemImage: "sidebar.right") { state.showInspector.toggle() }
            }
        }
        .sheet(item: $store.activeFeedbackAnchor) { FeedbackSheet(anchor: $0) }
        .coordinateSpace(name: "workshopWindow")
    }

    @ViewBuilder
    private var sidebarContent: some View {
        if store.workspaceMode == .channels {
            ChannelThreadsView()
        } else {
            GroupSidebarView()
        }
    }

    @ViewBuilder
    private var detailContent: some View {
        if store.workspaceMode == .channels {
            ChannelTimelineView()
        } else {
            groupsDetail
        }
    }

    private var groupsDetail: some View {
        StreamWorkspaceView()
            .navigationTitle(store.detail?.group.title ?? "Groups")
            .overlay(alignment: .top) { loadingBadge }
    }

    @ViewBuilder
    private var loadingBadge: some View {
        if store.groupLoading {
            ProgressView().controlSize(.small).padding(.top, 6)
        }
    }

    @ViewBuilder
    private var inspectorContent: some View {
        if store.workspaceMode == .channels {
            ChannelInspectorView()
        } else {
            InspectorPanelView()
        }
    }

    private var modePicker: some View {
        Picker("Workspace", selection: modeBinding) {
            ForEach(WorkspaceMode.allCases) { mode in
                Text(mode.label).tag(mode)
            }
        }
        .pickerStyle(.segmented)
        .frame(width: 170)
        .workshopAnchor(
            component: "channels.mode",
            scope: "channels",
            role: "switcher",
            label: "Workspace mode",
            actions: [
                "select": { value in switchMode(value == "channels" ? .channels : .groups) },
                "toggle": { _ in switchMode(store.workspaceMode == .channels ? .groups : .channels) },
                "channels": { _ in switchMode(.channels) },
                "groups": { _ in switchMode(.groups) },
            ]
        )
    }

    private func switchMode(_ next: WorkspaceMode) {
        Task { await store.setWorkspaceMode(next) }
    }

    private var modeBinding: Binding<WorkspaceMode> {
        Binding(
            get: { store.workspaceMode },
            set: { next in Task { await store.setWorkspaceMode(next) } }
        )
    }

    private func refreshActive() {
        Task {
            if store.workspaceMode == .channels {
                await store.loadChannels()
            } else {
                await store.refresh()
            }
        }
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
