import AppKit
import SwiftUI
import WorkshopFeatures
import WorkshopKit

@main
struct WorkshopApp: App {
    @State private var container = WorkshopContainer()
    @Environment(\.openWindow) private var openWindow
    private let anchors = AnchorRegistry.shared

    var body: some Scene {
        WindowGroup("Workshop", id: "main") { mainWindow }
            .defaultSize(width: 1200, height: 760)
            .commands { WorkshopCommands(container: container) }
            .handlesExternalEvents(matching: ["workshop"])

        MenuBarExtra("Workshop", systemImage: "bolt") { menuItems }
    }

    private var mainWindow: some View {
        RootSplitView()
            .environment(container)
            .workshopAnchorSink(anchors)
            .onOpenURL { container.navigation.openURL($0) }
            .task {
                let host = AppGuiHost.makeHost(container: container, anchors: anchors)
                container.guiBridge.configure(container: container, anchors: anchors, host: host)
                await container.start()
            }
    }

    @ViewBuilder
    private var menuItems: some View {
        Text(container.connectionState)
        Text("Pending \(container.dockbar.pendingInteractions.count)")
        Button("Command Palette") {
            container.navigation.isCommandPaletteOpen = true
            focusMainWindow()
        }
        Button("Component Gallery") {
            if let url = URL(string: "workshop://gallery") {
                container.navigation.openURL(url)
            }
            focusMainWindow()
        }
        Button("Open Window") { focusMainWindow() }
        Divider()
        Button("Quit") { NSApp.terminate(nil) }
    }

    private func focusMainWindow() {
        openWindow(id: "main")
        NSApp.activate(ignoringOtherApps: true)
    }
}
