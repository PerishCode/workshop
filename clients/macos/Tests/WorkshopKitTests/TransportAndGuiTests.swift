import Foundation
import Testing

@testable import WorkshopKit

struct TransportAndGuiTests {
    @Test func eventStreamCursorBootstrapsFromHealthAndDetectsReboot() async throws {
        let client = makeStubClient { req in
            let url = req.url!
            if url.path.hasSuffix("/health") {
                return stubJSON(url, #"{"status":"ready","version":"0.1.0","boot_id":"b1","event_seq":532269}"#)
            }
            return stubJSON(url, #"{}"#, status: 404)
        }
        let stream = EventStream(endpoint: client.endpoint, initialSeq: 0)
        var cursor = await stream.bootstrapCursor(using: client)
        #expect(cursor.seq == 532269)
        #expect(cursor.bootId == "b1")

        cursor.apply(health: DaemonHealth(bootId: "b1", eventSeq: 100))
        #expect(cursor.seq == 532269)

        cursor.apply(health: DaemonHealth(bootId: "b2", eventSeq: 42))
        #expect(cursor.seq == 42)
        #expect(cursor.bootId == "b2")
    }

    @Test func eventCodecDropsIgnoredEventsOffMainActor() {
        let ignored = EventEnvelope(seq: 1, groupId: nil, payload: EventPayload(type: "heartbeat", data: [:]))
        #expect(EventCodec.filterIgnored(ignored) == nil)

        let post = EventEnvelope(
            seq: 9,
            groupId: "g1",
            payload: EventPayload(
                type: "post_created",
                data: ["id": .string("p1"), "group_id": .string("g1"), "body": .string("hello")]
            )
        )
        guard case .post(let seq, let groupId, let record) = EventCodec.filterIgnored(post) else {
            Issue.record("Expected post event")
            return
        }
        #expect(seq == 9)
        #expect(groupId == "g1")
        #expect(record.id == "p1")
    }

    @Test func processMetricsAndPerfSnapshotEncoding() async throws {
        let footprint = ProcessMetrics.physFootprintBytes()
        #expect(footprint > 0)
        #expect(footprint < ProcessInfo.processInfo.physicalMemory)

        let latency = await ProcessMetrics.measureMainThreadLatencyMs()
        #expect(latency >= 0)
        #expect(latency.isFinite)

        let perf = GuiPerfSnapshot(
            uptimeSecs: 42,
            reconnects: 1,
            windowCount: 2,
            anchorCount: 5,
            memoryBytes: 12_345_678,
            mainThreadLatencyMs: 1.25
        )
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        let json = String(decoding: try encoder.encode(perf), as: UTF8.self)
        #expect(json.contains("\"memory_bytes\":12345678"))
        #expect(json.contains("\"main_thread_latency_ms\":1.25"))
    }

    @Test @MainActor func anchorRegistryIsNonObservableAndDispatchesActions() async {
        let registry = AnchorRegistry()
        let owner = UUID()
        let other = UUID()
        var lastAction = ""

        registry.upsert(
            AnchorNode(
                id: "mode.switcher",
                role: "switcher",
                label: "Mode",
                bounds: AnchorBounds(x: 10, y: 10, width: 120, height: 28),
                inToolbar: true,
                owner: owner
            ))
        registry.upsert(
            AnchorNode(
                id: "mode.switcher",
                role: "switcher",
                label: "Mode",
                bounds: AnchorBounds(x: 10.2, y: 10.2, width: 120.1, height: 28.1),
                inToolbar: true,
                owner: owner
            ))
        #expect(registry.node(id: "mode.switcher")?.bounds.x == 10)
        #expect(registry.snapshot().count == 1)

        registry.remove(id: "mode.switcher", owner: other)
        #expect(registry.snapshot().count == 1)

        registry.registerAction(id: "mode.switcher") { action, value in
            lastAction = "\(action):\(value ?? "")"
            return true
        }
        let ok = await registry.invoke(id: "mode.switcher", action: "select", value: "gallery")
        #expect(ok == true)
        #expect(lastAction == "select:gallery")

        let missing = await registry.invoke(id: "missing", action: "tap", value: nil)
        #expect(missing == false)

        registry.remove(id: "mode.switcher")
        #expect(registry.snapshot().isEmpty)
    }

    @Test @MainActor func guiBridgeNavigateSupportsGalleryChannelsAndGroups() async {
        let client = makeStubClient { req in stubJSON(req.url!, #"{"channels":[]}"#) }
        let anchors = AnchorRegistry()
        anchors.upsert(
            AnchorNode(
                id: "bad.zero",
                role: "button",
                bounds: AnchorBounds(x: 0, y: 0, width: 0, height: 20)
            ))
        let container = WorkshopContainer(client: client, anchors: anchors)

        let galleryResp = await container.guiBridge.handle(GuiCommand(id: "1", op: "navigate", route: "gallery"))
        #expect(galleryResp.ok == true)
        #expect(container.navigation.mode == .gallery)

        let channelsResp = await container.guiBridge.handle(GuiCommand(id: "2", op: "navigate", route: "channels"))
        #expect(channelsResp.ok == true)
        #expect(container.navigation.mode == .channels)

        let groupResp = await container.guiBridge.handle(GuiCommand(id: "3", op: "navigate", route: "groups/g42"))
        #expect(groupResp.ok == true)
        #expect(container.navigation.mode == .groups)
        #expect(container.sidebar.selectedGroupId == "g42")

        let uriResp = await container.guiBridge.handle(GuiCommand(id: "4", op: "navigate", route: "workshop://gallery"))
        #expect(uriResp.ok == true)
        #expect(container.navigation.mode == .gallery)

        let treeResp = await container.guiBridge.handle(GuiCommand(id: "5", op: "tree", lintOnly: true))
        #expect(treeResp.ok == true)
        if case .object(let obj) = treeResp.data, case .array(let children) = obj["children"] {
            #expect(children.count == 1)
        } else {
            Issue.record("Expected linted tree payload")
        }

        let perfResp = await container.guiBridge.handle(GuiCommand(id: "6", op: "perf"))
        #expect(perfResp.ok == true)
    }
}
