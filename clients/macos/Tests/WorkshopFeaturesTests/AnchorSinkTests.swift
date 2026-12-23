import CoreGraphics
import Foundation
import Testing

@testable import WorkshopFeatures
@testable import WorkshopKit
@testable import WorkshopUI

@Suite
struct AnchorSinkTests {
    @Test func forwardPersistsValidFramesAndSkipsInvalidGeometry() {
        let registry = AnchorRegistry()
        let sink = AnchorSinkBridge.makeAnchorSink(registry: registry)

        sink.report(
            AnchorFrameData(
                id: "gallery.root",
                role: "gallery",
                label: "Component Gallery",
                bounds: CGRect(x: 12, y: 24, width: 900, height: 600),
                inToolbar: false
            ))
        sink.report(
            AnchorFrameData(
                id: "zero.node",
                role: "box",
                label: "",
                bounds: CGRect(x: 0, y: 0, width: 0, height: 20)
            ))
        sink.report(
            AnchorFrameData(
                id: "nan.node",
                role: "box",
                label: "",
                bounds: CGRect(x: Double.nan, y: 0, width: 100, height: 20)
            ))

        let nodes = registry.snapshot()
        #expect(nodes.count == 1)
        #expect(nodes.first?.id == "gallery.root")
        #expect(nodes.first?.bounds.width == 900)
        #expect(nodes.first?.bounds.height == 600)
    }

    @Test func forwardPreservesToolbarFlag() {
        let registry = AnchorRegistry()
        AnchorSinkBridge.forward(
            AnchorFrameData(
                id: "channels.mode",
                role: "switcher",
                label: "Workspace mode",
                bounds: CGRect(x: 80, y: 8, width: 240, height: 28),
                inToolbar: true
            ),
            into: registry
        )

        let node = registry.snapshot().first { $0.id == "channels.mode" }
        #expect(node?.inToolbar == true)
        #expect(node?.role == "switcher")
    }

    @Test @MainActor func actionRegistrarForwardsAndInvokesHandler() async {
        let registry = AnchorRegistry()
        let sink = AnchorSinkBridge.makeAnchorSink(registry: registry)
        var captured: String?

        sink.registerAction("sidebar.group.g1") { action, value in
            captured = "\(action):\(value ?? "none")"
            return action == "select"
        }

        let ok = await registry.invoke(id: "sidebar.group.g1", action: "select", value: "g1")
        #expect(ok == true)
        #expect(captured == "select:g1")

        let rejected = await registry.invoke(id: "sidebar.group.g1", action: "delete", value: nil)
        #expect(rejected == false)
    }
}
