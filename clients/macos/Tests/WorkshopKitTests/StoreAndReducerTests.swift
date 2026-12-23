import Foundation
import Testing

@testable import WorkshopKit

private func deferStubReply(_ req: URLRequest) -> (delayMs: Int, HTTPURLResponse, Data) {
    let url = req.url!
    if url.path.hasSuffix("/defer") {
        let json =
            #"{"interaction":{"id":"i1","status":"deferred_to_session"},"jump_target":{"group_id":"g2","agent_id":"lead2"}}"#
        return stubJSON(url, json)
    }
    if url.path.hasSuffix("/groups/g2") {
        return stubJSON(url, #"{"group":{"id":"g2","title":"Target"},"agents":[],"posts":[],"turns":[]}"#)
    }
    if url.path.hasSuffix("/materials/m1") {
        let json =
            #"{"material":{"id":"m1","group_id":"g2","name":"brief.md","version":1,"kind":"brief","content":"body"}}"#
        return stubJSON(url, json)
    }
    if url.path.hasSuffix("/interactions/i2/resolve") {
        return stubJSON(url, #"{"interaction":{"id":"i2","status":"resolved"}}"#)
    }
    return stubJSON(url, #"{}"#, status: 404)
}

private func rapidSwitchReply(_ req: URLRequest) -> (delayMs: Int, HTTPURLResponse, Data) {
    let url = req.url!
    if url.path.hasSuffix("/groups/slow") {
        return stubJSON(
            url, #"{"group":{"id":"slow","title":"Slow"},"agents":[],"posts":[],"turns":[]}"#, delayMs: 250)
    }
    if url.path.hasSuffix("/groups/fast") {
        return stubJSON(
            url, #"{"group":{"id":"fast","title":"Fast"},"agents":[],"posts":[],"turns":[]}"#, delayMs: 20)
    }
    return stubJSON(url, #"{}"#, status: 404)
}

struct StoreAndReducerTests {
    @Test @MainActor func reducerHandlesDeduplicationAndEviction() {
        let container = WorkshopContainer()
        container.session.activeGroupId = "g1"
        let payload = EventPayload(type: "turn_delta", data: ["lease_id": .string("l"), "delta": .string("a")])
        container.apply(event: EventEnvelope(seq: 2, groupId: "g1", payload: payload))
        container.apply(event: EventEnvelope(seq: 2, groupId: "g1", payload: payload))
        container.apply(event: EventEnvelope(seq: 3, groupId: "g1", payload: payload))
        #expect(container.session.liveTurns["l"] == "aa")

        let pending = EventPayload(
            type: "interaction_changed", data: ["id": .string("i1"), "status": .string("pending")])
        let deferred = EventPayload(
            type: "interaction_changed", data: ["id": .string("i1"), "status": .string("deferred_to_session")])
        container.apply(event: EventEnvelope(seq: 4, groupId: nil, payload: pending))
        #expect(container.dockbar.pendingInteractions.count == 1)
        container.apply(event: EventEnvelope(seq: 5, groupId: nil, payload: deferred))
        #expect(container.dockbar.pendingInteractions.isEmpty)

        container.apply(
            decoded: .turnDelta(seq: 6, groupId: "other", leaseId: "l-other", delta: "ignored"), immediate: true)
        #expect(container.session.liveTurns["l-other"] == nil)

        let chunk = String(repeating: "x", count: 20_000)
        container.apply(decoded: .turnDelta(seq: 7, groupId: "g1", leaseId: "l1", delta: chunk), immediate: true)
        #expect((container.session.liveTurns["l1"]?.count ?? 0) <= 16_384)

        container.apply(decoded: .turnChanged(seq: 8, leaseId: "l1", state: "completed"), immediate: true)
        #expect(container.session.liveTurns["l1"] == nil)
    }

    @Test @MainActor func deferResolveAndMaterialPreview() async throws {
        let recorder = RequestRecorder()
        let client = makeStubClient { req in
            recorder.record(req)
            return deferStubReply(req)
        }
        let container = WorkshopContainer(client: client)
        let card = InteractionRecord(id: "i1", status: "pending", discuss: true, materialId: "m1")
        let cardTwo = InteractionRecord(id: "i2", status: "pending")
        container.dockbar.interactions = [card, cardTwo]
        container.navigation.mode = .channels

        let target = await container.dockbar.deferInteraction("i1", note: "talk")
        #expect(target == JumpTarget(groupId: "g2", agentId: "lead2"))
        #expect(container.navigation.mode == .groups)
        #expect(container.sidebar.selectedGroupId == "g2")
        #expect(container.session.activeGroupId == "g2")
        #expect(container.session.selectedAgentId == "lead2")
        #expect(container.session.composerMode == "agent")
        #expect(container.session.composerFocusToken == 1)
        #expect(recorder.body(for: "POST /api/v1/interactions/i1/defer").contains("talk"))

        await container.dockbar.resolveInteraction("i2", decision: "approve")
        #expect(container.dockbar.pendingInteractions.isEmpty)
        #expect(recorder.body(for: "POST /api/v1/interactions/i2/resolve").contains("approve"))

        await container.dockbar.openMaterial(id: "m1", interactionId: "i1")
        #expect(container.dockbar.previewMaterial?.material?.content == "body")
        #expect(container.dockbar.previewMaterial?.error == nil)
        #expect(recorder.seen.contains("GET /api/v1/materials/m1?interaction_id=i1"))
    }

    @Test @MainActor func crossModeSidebarSelectionAndShortcutIndex() async throws {
        let client = makeStubClient { req in
            let url = req.url!
            if url.path.hasSuffix("/groups/g2") {
                return stubJSON(url, #"{"group":{"id":"g2","title":"Beta"},"agents":[],"posts":[],"turns":[]}"#)
            }
            return stubJSON(url, #"{}"#, status: 404)
        }
        let container = WorkshopContainer(client: client)
        container.sidebar.groups = [
            GroupRecord(id: "g1", title: "Alpha"),
            GroupRecord(id: "g2", title: "Beta"),
        ]
        container.sidebar.unread["g2"] = 3
        container.navigation.mode = .channels

        container.sidebar.selectGroupByShortcutIndex(2)
        #expect(container.navigation.mode == .groups)
        #expect(container.sidebar.selectedGroupId == "g2")
        #expect(container.session.activeGroup?.title == "Beta")
        #expect(container.session.isLoadingDetail == true)
        #expect(container.sidebar.unread["g2"] == 0)

        try await Task.sleep(for: .milliseconds(120))
        #expect(container.session.isLoadingDetail == false)
        #expect(container.session.activeGroup?.id == "g2")
        #expect(container.session.lastError == nil)

        container.sidebar.selectGroupByShortcutIndex(0)
        container.sidebar.selectGroupByShortcutIndex(9)
        #expect(container.sidebar.selectedGroupId == "g2")
    }

    @Test @MainActor func rapidGroupSwitchCancelsStaleFetch() async throws {
        let container = WorkshopContainer(client: makeStubClient(handler: rapidSwitchReply))
        container.sidebar.groups = [
            GroupRecord(id: "slow", title: "Slow"),
            GroupRecord(id: "fast", title: "Fast"),
        ]

        container.sidebar.selectGroup("slow")
        try await Task.sleep(for: .milliseconds(10))
        container.sidebar.selectGroup("fast")
        try await Task.sleep(for: .milliseconds(350))

        #expect(container.sidebar.selectedGroupId == "fast")
        #expect(container.session.activeGroupId == "fast")
        #expect(container.session.activeGroup?.title == "Fast")
        #expect(container.session.isLoadingDetail == false)
        #expect(container.session.lastError == nil)
    }
}
