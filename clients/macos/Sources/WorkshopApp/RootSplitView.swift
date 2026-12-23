import SwiftUI
import WorkshopFeatures
import WorkshopKit
import WorkshopUI

struct RootSplitView: View {
    @Environment(WorkshopContainer.self) private var container
    @State private var showInspector = true

    var body: some View {
        NavigationSplitView {
            sidebarContent
                .navigationSplitViewColumnWidth(min: 200, ideal: 240, max: 320)
        } detail: {
            detailColumn
        }
        .inspector(isPresented: inspectorBinding) {
            inspectorContent
                .inspectorColumnWidth(min: 240, ideal: 270, max: 340)
        }
        .overlay {
            if container.navigation.isCommandPaletteOpen {
                paletteBackdrop
            }
        }
        .toolbar {
            ToolbarItem(placement: .navigation) { modePicker }
            ToolbarItemGroup { toolbarButtons }
        }
    }

    private var detailColumn: some View {
        detailContent
            .frame(minWidth: 520, maxWidth: .infinity, maxHeight: .infinity)
            .background(.background)
            .safeAreaInset(edge: .bottom, spacing: 0) { dockbarInset }
    }

    @ViewBuilder
    private var dockbarInset: some View {
        if container.navigation.mode != .gallery && container.navigation.mode != .telemetry {
            DockbarFeatureView()
        }
    }

    @ViewBuilder
    private var toolbarButtons: some View {
        Button("Search", systemImage: "magnifyingglass") {
            container.navigation.isCommandPaletteOpen.toggle()
        }
        Button("Refresh", systemImage: "arrow.clockwise") {
            Task { await container.refresh() }
        }
        if container.navigation.mode != .gallery && container.navigation.mode != .telemetry {
            Button("Inspector", systemImage: "sidebar.right", action: toggleInspector)
        }
    }

    private func toggleInspector() {
        if container.navigation.mode == .channels {
            container.channels.toggleDrawer()
        } else {
            showInspector.toggle()
        }
    }

    private var isInspectorVisible: Bool {
        switch container.navigation.mode {
        case .gallery, .telemetry: false
        case .channels: container.channels.isDrawerOpen
        case .groups: showInspector
        }
    }

    private var inspectorBinding: Binding<Bool> {
        Binding(get: { isInspectorVisible }, set: setInspectorVisible)
    }

    private func setInspectorVisible(_ next: Bool) {
        if container.navigation.mode == .channels {
            container.channels.isDrawerOpen = next
        } else {
            showInspector = next
        }
    }

    @ViewBuilder
    private var sidebarContent: some View {
        if container.navigation.mode == .channels {
            ChannelsThreadsFeatureView()
        } else {
            SidebarFeatureView()
        }
    }

    @ViewBuilder
    private var detailContent: some View {
        switch container.navigation.mode {
        case .groups:
            SessionFeatureView()
        case .channels:
            ChannelsTimelineFeatureView()
        case .telemetry:
            TelemetryFeatureView()
        case .gallery:
            GalleryFeatureView()
        }
    }

    @ViewBuilder
    private var inspectorContent: some View {
        if container.navigation.mode == .channels {
            ChannelsInspectorFeatureView()
        } else {
            SessionInspectorView()
        }
    }

    private var modePicker: some View {
        Picker("Workspace", selection: modeBinding) {
            ForEach(WorkspaceMode.allCases) { mode in
                Text(mode.label).tag(mode)
            }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize(horizontal: true, vertical: false)
        .frame(minWidth: 312)
        .padding(.horizontal, WorkshopTokens.Spacing.xs)
        .uiAnchor(
            id: "channels.mode",
            role: "switcher",
            label: "Workspace mode",
            inToolbar: true,
            onAction: { action, value in handleModeAction(action: action, value: value) }
        )
        .uiAnchor(
            id: "telemetry.mode",
            role: "switcher",
            label: "Telemetry mode switcher",
            inToolbar: true,
            onAction: { action, value in handleModeAction(action: action, value: value) }
        )
    }

    private func handleModeAction(action: String, value: String?) -> Bool {
        switch action {
        case "select":
            guard let value, let mode = WorkspaceMode(rawValue: value) else { return false }
            container.navigation.selectMode(mode)
            return true
        case "toggle":
            let next: WorkspaceMode = container.navigation.mode == .channels ? .groups : .channels
            container.navigation.selectMode(next)
            return true
        case "groups", "channels", "telemetry", "gallery":
            guard let mode = WorkspaceMode(rawValue: action) else { return false }
            container.navigation.selectMode(mode)
            return true
        default:
            return false
        }
    }

    private var modeBinding: Binding<WorkspaceMode> {
        Binding(
            get: { container.navigation.mode },
            set: { container.navigation.selectMode($0) }
        )
    }

    private var paletteBackdrop: some View {
        ZStack {
            Color.black.opacity(0.22)
                .ignoresSafeArea()
                .onTapGesture { container.navigation.isCommandPaletteOpen = false }
            CommandPaletteView()
        }
    }
}
