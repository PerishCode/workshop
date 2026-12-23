import SwiftUI
import WorkshopCore

@main
struct WorkshopApp: App {
    @StateObject private var store = WorkbenchStore()
    @Environment(\.openWindow) private var openWindow

    var body: some Scene {
        WindowGroup("Workshop", id: "main") {
            RootSplitView()
                .environmentObject(store)
                .task { await store.start() }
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
}
