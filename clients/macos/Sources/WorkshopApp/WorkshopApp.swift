import SwiftUI
import WorkshopCore

@main
struct WorkshopApp: App {
    @StateObject private var store = WorkbenchStore()
    @StateObject private var anchors = AnchorRegistry()
    private let bridge = GuiBridgeClient()
    @Environment(\.openWindow) private var openWindow

    var body: some Scene {
        WindowGroup("Workshop", id: "main") {
            RootSplitView()
                .environmentObject(store)
                .environmentObject(anchors)
                .task { await store.start() }
                .task { configureBridge() }
        }
        MenuBarExtra("Workshop", systemImage: "bolt") {
            Text(store.connectionState)
            Text("Streaming \(store.streamingAgentCount)")
            Text("Pending \(store.interactions.count)")
            Button("Open Window") {
                openWindow(id: "main")
                NSApp.activate(ignoringOtherApps: true)
            }
            Button("Reconnect") { Task { await store.reconnect() } }
            Button("Quit") { NSApp.terminate(nil) }
        }
    }

    private func configureBridge() {
        bridge.configure(store: store, anchors: anchors, stageFactory: Self.snapshotView)
        bridge.start()
    }

    private static func snapshotView(_ snapshot: WorkbenchStore) -> NSView {
        NSHostingView(rootView: RootSplitView().environmentObject(snapshot).environmentObject(AnchorRegistry()))
    }
}
