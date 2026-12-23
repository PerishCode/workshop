import AppKit
import Foundation
import Testing

@testable import WorkshopCore

private final class PerfStubProtocol: URLProtocol, @unchecked Sendable {
    nonisolated(unsafe) static var handler: (@Sendable (URLRequest) -> (delayMs: Int, HTTPURLResponse, Data))?
    private var workItem: DispatchWorkItem?

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        guard let handler = Self.handler else {
            client?.urlProtocol(self, didFailWithError: URLError(.badURL))
            return
        }
        let (delayMs, response, data) = handler(request)
        if delayMs <= 0 {
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: data)
            client?.urlProtocolDidFinishLoading(self)
            return
        }
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            self.client?.urlProtocol(self, didLoad: data)
            self.client?.urlProtocolDidFinishLoading(self)
        }
        workItem = item
        DispatchQueue.global().asyncAfter(deadline: .now() + .milliseconds(delayMs), execute: item)
    }

    override func stopLoading() {
        workItem?.cancel()
        workItem = nil
    }
}

private func makePerfStubSession() -> URLSession {
    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [PerfStubProtocol.self]
    return URLSession(configuration: config)
}

private func jsonReply(_ url: URL, _ body: String, delayMs: Int = 0) -> (delayMs: Int, HTTPURLResponse, Data) {
    let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: nil)!
    return (delayMs, response, Data(body.utf8))
}

private func rapidSwitchReply(_ req: URLRequest) -> (delayMs: Int, HTTPURLResponse, Data) {
    let url = req.url!
    if url.path.hasSuffix("/groups/slow") {
        return jsonReply(
            url, #"{"group":{"id":"slow","title":"Slow"},"agents":[],"posts":[],"turns":[]}"#, delayMs: 250)
    }
    if url.path.hasSuffix("/groups/fast") {
        return jsonReply(url, #"{"group":{"id":"fast","title":"Fast"},"agents":[],"posts":[],"turns":[]}"#, delayMs: 20)
    }
    return (0, HTTPURLResponse(url: url, statusCode: 404, httpVersion: nil, headerFields: nil)!, Data())
}

@Suite(.serialized)
struct SidebarPerfTests {
    @Test func realProcessFootprintAndLatency() async {
        let footprint = ProcessMetrics.physicalFootprintBytes()
        #expect(footprint > 0)
        #expect(footprint < ProcessInfo.processInfo.physicalMemory)

        let latency = await ProcessMetrics.measureMainThreadLatencyMs()
        #expect(latency >= 0)
        #expect(latency.isFinite)
    }

    @Test func guiPerfEncodesSnakeCase() throws {
        let perf = GuiPerf(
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
        #expect(json.contains("\"uptime_secs\":42"))
    }

    @Test func slimGroupDetailDefaultsMissingArrays() throws {
        let data = Data(#"{"group":{"id":"g1","title":"Alpha"}}"#.utf8)
        let detail = try EventCodec.makeDecoder().decode(GroupDetail.self, from: data)
        #expect(detail.group.id == "g1")
        #expect(detail.agents.isEmpty)
        #expect(detail.posts.isEmpty)
        #expect(detail.turns.isEmpty)
    }

    @Test @MainActor func crossModeSelectSwitchesToGroupsAndOptimisticHeader() async throws {
        PerfStubProtocol.handler = { req in
            let url = req.url!
            if url.path.hasSuffix("/groups/g2") {
                return jsonReply(url, #"{"group":{"id":"g2","title":"Beta"},"agents":[],"posts":[],"turns":[]}"#)
            }
            return (0, HTTPURLResponse(url: url, statusCode: 404, httpVersion: nil, headerFields: nil)!, Data())
        }
        let store = WorkbenchStore(client: DaemonClient(session: makePerfStubSession()))
        store.groups = [
            GroupSummary(id: "g1", title: "Alpha"),
            GroupSummary(id: "g2", title: "Beta"),
        ]
        store.unread["g2"] = 3
        store.workspaceMode = .channels

        store.activateGroup("g2")
        #expect(store.workspaceMode == .groups)
        #expect(store.selectedGroupId == "g2")
        #expect(store.detail?.group.title == "Beta")
        #expect(store.groupLoading == true)
        #expect(store.unread["g2"] == 0)

        try await Task.sleep(for: .milliseconds(120))
        #expect(store.groupLoading == false)
        #expect(store.detail?.group.id == "g2")
        #expect(store.lastError == nil)
    }

    @Test @MainActor func rapidGroupSwitchCancelsStaleFetch() async throws {
        PerfStubProtocol.handler = rapidSwitchReply
        let store = WorkbenchStore(client: DaemonClient(session: makePerfStubSession()))
        store.groups = [
            GroupSummary(id: "slow", title: "Slow"),
            GroupSummary(id: "fast", title: "Fast"),
        ]

        store.activateGroup("slow")
        try await Task.sleep(for: .milliseconds(10))
        store.activateGroup("fast")
        try await Task.sleep(for: .milliseconds(350))

        #expect(store.selectedGroupId == "fast")
        #expect(store.detail?.group.id == "fast")
        #expect(store.detail?.group.title == "Fast")
        #expect(store.groupLoading == false)
        #expect(store.lastError == nil)
    }

    @Test @MainActor func anchorRegistryDeduplicatesOwnersAndDispatchesActions() throws {
        let registry = AnchorRegistry()
        let liveOwner = UUID()
        let otherOwner = UUID()
        var selected: [String] = []
        var mode = "groups"

        registry.register(
            id: "channels.mode", role: "switcher", label: "Mode",
            bounds: CGRect(x: 10, y: 10, width: 170, height: 28),
            file: "RootSplitView.swift", line: 1,
            actions: [
                "select": { value in mode = value ?? "groups" },
                "toggle": { _ in mode = mode == "groups" ? "channels" : "groups" },
            ],
            inToolbar: true,
            owner: liveOwner
        )
        registry.register(
            id: "g1", role: "row", label: "Alpha",
            bounds: CGRect(x: 0, y: 0, width: 200, height: 32),
            file: "GroupSidebarView.swift", line: 1,
            actions: ["select": { _ in selected.append("g1") }],
            owner: liveOwner
        )
        registry.register(
            id: "g1", role: "row", label: "Alpha",
            bounds: CGRect(x: 0.2, y: 0.2, width: 200.1, height: 32.1),
            file: "GroupSidebarView.swift", line: 1,
            actions: ["select": { _ in selected.append("g1-updated") }],
            owner: liveOwner
        )
        #expect(registry.records["g1"]?.bounds.x == 0)

        registry.unregister(id: "g1", owner: otherOwner)
        #expect(registry.records["g1"] != nil)

        try registry.invoke(id: "channels.mode", action: "select", value: "channels")
        #expect(mode == "channels")
        try registry.invoke(id: "channels.mode", action: "toggle", value: nil)
        #expect(mode == "groups")
        try registry.invoke(id: "g1", action: "select", value: nil)
        #expect(selected == ["g1-updated"])

        registry.unregister(id: "g1", owner: liveOwner)
        #expect(registry.records["g1"] == nil)
    }

    @Test @MainActor func turnDeltaFiltersCapsAndEvictsCompletedTurns() {
        let store = WorkbenchStore()
        store.selectedGroupId = "g1"

        store.apply(
            decoded: .turnDelta(seq: 1, groupId: "other", leaseId: "l-other", delta: "ignored"), immediate: true)
        #expect(store.liveTurns["l-other"] == nil)

        let chunk = String(repeating: "x", count: 20_000)
        store.apply(decoded: .turnDelta(seq: 2, groupId: "g1", leaseId: "l1", delta: chunk), immediate: true)
        #expect((store.liveTurns["l1"]?.count ?? 0) <= 16_384)

        store.apply(decoded: .turnChanged(seq: 3, leaseId: "l1", state: "completed"), immediate: true)
        #expect(store.liveTurns["l1"] == nil)
    }

    @Test func eventCodecDecodesPayloadOffMainActor() {
        let envelope = EventEnvelope(
            seq: 9,
            groupId: "g1",
            payload: EventPayload(
                type: "post_created",
                data: ["id": .string("p1"), "group_id": .string("g1"), "body": .string("hello")]
            )
        )
        let decoded = EventCodec.decodePayload(envelope)
        guard case .post(let seq, let groupId, let post) = decoded else {
            Issue.record("Expected post event")
            return
        }
        #expect(seq == 9)
        #expect(groupId == "g1")
        #expect(post.id == "p1")
        #expect(post.body == "hello")
    }

    @Test @MainActor func syncCursorUsesHealthEventSeqAndHandlesReboot() throws {
        let json = #"{"status":"ready","version":"0.1.0","boot_id":"b1","event_seq":532269}"#
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let health = try decoder.decode(DaemonHealth.self, from: Data(json.utf8))
        let store = WorkbenchStore()
        store.syncCursor(from: health)
        #expect(store.eventCursor == 532269)
        store.syncCursor(from: DaemonHealth(bootId: "b1", eventSeq: 100))
        #expect(store.eventCursor == 532269)
        store.syncCursor(from: DaemonHealth(bootId: "b2", eventSeq: 42))
        #expect(store.eventCursor == 42)
    }
}
