import Foundation
import Testing

@testable import WorkshopCore

private final class ChannelStubProtocol: URLProtocol, @unchecked Sendable {
    nonisolated(unsafe) static var handler: ((URLRequest) throws -> (HTTPURLResponse, Data))?

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        guard let handler = Self.handler else {
            client?.urlProtocol(self, didFailWithError: URLError(.badURL))
            return
        }
        do {
            let (response, data) = try handler(request)
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: data)
            client?.urlProtocolDidFinishLoading(self)
        } catch {
            client?.urlProtocol(self, didFailWithError: error)
        }
    }

    override func stopLoading() {}
}

private func makeDecoder() -> JSONDecoder {
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    return decoder
}

private func makeSession() -> URLSession {
    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [ChannelStubProtocol.self]
    return URLSession(configuration: config)
}

private func ok(_ url: URL, status: Int = 200) -> HTTPURLResponse {
    HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)!
}

private func readBody(_ request: URLRequest) -> String {
    if let body = request.httpBody {
        return String(decoding: body, as: UTF8.self)
    }
    guard let stream = request.httpBodyStream else { return "" }
    stream.open()
    defer { stream.close() }
    var out = Data()
    var buffer = [UInt8](repeating: 0, count: 1024)
    while stream.hasBytesAvailable {
        let count = stream.read(&buffer, maxLength: buffer.count)
        if count <= 0 { break }
        out.append(buffer, count: count)
    }
    return String(decoding: out, as: UTF8.self)
}

private func stubJSON(_ url: URL, _ body: String, status: Int = 200) -> (HTTPURLResponse, Data) {
    (ok(url, status: status), Data(body.utf8))
}

private final class RequestRecorder: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [String] = []
    private var capturedRuleBody = ""
    private var capturedResumeBody = ""

    func record(_ req: URLRequest) {
        let url = req.url!
        let key = "\(req.httpMethod ?? "GET") \(url.path)\(url.query.map { "?\($0)" } ?? "")"
        let body =
            (url.path == "/api/v1/channels/ch1/rules" && req.httpMethod == "POST")
                || url.path == "/api/v1/channels/ch1/resume" ? readBody(req) : ""
        lock.lock()
        entries.append(key)
        if url.path == "/api/v1/channels/ch1/rules", req.httpMethod == "POST" { capturedRuleBody = body }
        if url.path == "/api/v1/channels/ch1/resume" { capturedResumeBody = body }
        lock.unlock()
    }

    var seen: [String] {
        lock.lock()
        defer { lock.unlock() }
        return entries
    }

    var ruleBody: String {
        lock.lock()
        defer { lock.unlock() }
        return capturedRuleBody
    }

    var resumeBody: String {
        lock.lock()
        defer { lock.unlock() }
        return capturedResumeBody
    }
}

private func handleChannelRequest(_ req: URLRequest) -> (HTTPURLResponse, Data) {
    let url = req.url!
    let path = url.path
    let query = url.query ?? ""
    if path == "/api/v1/channels" {
        return stubJSON(
            url,
            #"{"channels":[{"id":"ch1","name":"Primary","mode":"ingress_and_delivery","status":"connected","delivery_policy":"secretary_only"}]}"#
        )
    }
    if path == "/api/v1/channels/ch1/rules", req.httpMethod == "GET" {
        return stubJSON(url, #"{"rules":[]}"#)
    }
    if path == "/api/v1/channels/ch1/rules", req.httpMethod == "POST" {
        return stubJSON(
            url,
            #"{"rule":{"id":"r1","channel_id":"ch1","priority":1,"enabled":true,"chat_id":"chat_a","action":{"type":"drop_silent"},"cooldown_secs":0}}"#,
            status: 201
        )
    }
    if path == "/api/v1/channels/ch1/rules/r1", req.httpMethod == "DELETE" {
        return stubJSON(url, #"{"deleted":true,"rule_id":"r1"}"#)
    }
    if path == "/api/v1/channels/ch1/pause" {
        return stubJSON(
            url,
            #"{"channel":{"id":"ch1","name":"Primary","mode":"paused","status":"paused","delivery_policy":"secretary_only"}}"#
        )
    }
    if path == "/api/v1/channels/ch1/resume" {
        return stubJSON(
            url,
            #"{"channel":{"id":"ch1","name":"Primary","mode":"ingress_and_delivery","status":"connecting","delivery_policy":"secretary_only"}}"#
        )
    }
    if path == "/api/v1/channels/ch1/threads" {
        if query.contains("cursor=t2") {
            return stubJSON(
                url,
                #"{"channel_id":"ch1","threads":[{"chat_id":"chat_b","sender_name":"User B","blocked_count":1}],"next_cursor":null,"prev_cursor":"t1","has_more":false}"#
            )
        }
        return stubJSON(
            url,
            #"{"channel_id":"ch1","threads":[{"chat_id":"chat_a","chat_name":"Room A","message_count":2,"risk_count":1}],"next_cursor":"t2","prev_cursor":null,"has_more":true}"#
        )
    }
    if path == "/api/v1/channels/ch1/threads/chat_a" {
        if query.contains("cursor=p2") {
            return stubJSON(
                url,
                #"{"channel_id":"ch1","chat_id":"chat_a","thread_id":null,"items":[{"id":"m3","kind":"outbound","source":"patch_card","external_id":"ext_1","rendered_text":"Done","created_at":"2026-01-01T00:02:00Z"}],"security_events":[],"next_cursor":null,"prev_cursor":"p1","has_more":false}"#
            )
        }
        return stubJSON(
            url,
            #"{"channel_id":"ch1","chat_id":"chat_a","thread_id":null,"items":[{"id":"m1","kind":"inbound","rendered_text":"Hi","raw_payload_json":"{\"text\":\"Hi\"}","dispatch_group_id":"g9","created_at":"2026-01-01T00:00:00Z"},{"id":"m2","kind":"outbound","source":"patch_card","external_id":"ext_1","rendered_text":"Working","created_at":"2026-01-01T00:01:00Z"}],"security_events":[{"id":"sec1","severity":"red","event_kind":"cage_block","code":"blocked_send","summary":"Blocked outbound","created_at":"2026-01-01T00:01:30Z"}],"next_cursor":"p2","prev_cursor":null,"has_more":true}"#
        )
    }
    if path == "/api/v1/groups/g9" {
        return stubJSON(url, #"{"group":{"id":"g9","title":"Target Group"},"agents":[],"posts":[],"turns":[]}"#)
    }
    return stubJSON(url, #"{}"#, status: 404)
}

@Suite(.serialized)
struct ChannelsGlassBoxTests {
    @Test func threadsResponseDecoding() throws {
        let json = """
            {"channel_id":"ch1","threads":[{"chat_id":"c1","chat_name":"Ops","sender_name":"User A","message_count":4,"risk_count":1,"muted":true,"quarantined":false},{"chat_id":"c2"}],"next_cursor":"cur_2","prev_cursor":"cur_0","has_more":true}
            """
        let decoded = try makeDecoder().decode(ChannelThreadsResponse.self, from: Data(json.utf8))
        #expect(decoded.channelId == "ch1")
        #expect(decoded.nextCursor == "cur_2")
        #expect(decoded.prevCursor == "cur_0")
        #expect(decoded.hasMore == true)
        #expect(decoded.threads.count == 2)
        #expect(decoded.threads[0].displayTitle == "Ops")
        #expect(decoded.threads[0].isMuted == true)
        #expect(decoded.threads[0].hasRisk == true)
        #expect(decoded.threads[1].displayTitle == "c2")
        #expect(decoded.threads[1].hasRisk == false)
    }

    @Test func timelineItemDecodingAndRawObject() throws {
        let json = """
            {"channel_id":"ch1","chat_id":"c1","thread_id":"th1","items":[{"id":"i1","kind":"inbound","msg_type":"post","raw_payload_json":{"text":"hello"},"rendered_text":"hello","risk_flags":["red:oversight_suppression"],"external_id":"ext_a","dispatch_group_id":"g1"},{"id":"i2","kind":"outbound","source":"live_status","rendered_text":"Working","external_id":"ext_b"},{"id":"i3","kind":"security","severity":"red","event_kind":"cage_block","code":"deny_write","summary":"Denied","source_ref":"rule_7"}],"security_events":[],"dispatches":[{"id":"d1","group_id":"g1","source_ingress_id":"i1","external_origin":true,"read_only_mandate":true}],"next_cursor":"n1","prev_cursor":null,"has_more":true}
            """
        let decoded = try makeDecoder().decode(ChannelThreadDetailResponse.self, from: Data(json.utf8))
        #expect(decoded.threadId == "th1")
        #expect(decoded.hasMore == true)
        #expect(decoded.items.count == 3)
        #expect(decoded.items[0].isInbound == true)
        #expect(decoded.items[0].riskFlags == ["red:oversight_suppression"])
        #expect(decoded.items[0].dispatchGroupId == "g1")
        #expect(decoded.items[0].rawPayloadJson?.contains("\"hello\"") == true)
        #expect(decoded.items[1].isOutbound == true)
        #expect(decoded.items[1].isPatchLike == true)
        #expect(decoded.items[2].isSecurity == true)
        #expect(decoded.items[2].code == "deny_write")
        #expect(decoded.items[2].sourceRef == "rule_7")
        #expect(decoded.dispatches?.first?.readOnlyMandate == true)
    }

    @Test func filterAndFoldingAndPrettyJSON() {
        let threads = [
            ChannelThreadSummary(chatId: "a", messageCount: 2),
            ChannelThreadSummary(chatId: "b", riskCount: 1, highestSeverity: "yellow"),
            ChannelThreadSummary(chatId: "c", quarantined: true),
            ChannelThreadSummary(chatId: "d", blockedCount: 2),
        ]
        #expect(ChannelTimelineHelper.filterThreads(threads, by: .all).count == 4)
        #expect(ChannelTimelineHelper.filterThreads(threads, by: .risk).map(\.chatId) == ["b", "d"])
        #expect(
            ChannelTimelineHelper.filterThreads(threads, by: .quarantined, mutedChatIds: ["a"]).map(\.chatId) == [
                "a", "c",
            ])
        #expect(ChannelTimelineHelper.filterThreads(threads, by: .blocked).map(\.chatId) == ["d"])

        let items = [
            ChannelTimelineItem(id: "in1", kind: "inbound", renderedText: "Hello", externalId: "ext1"),
            ChannelTimelineItem(
                id: "out1", kind: "outbound", source: "patch_card", renderedText: "S1", externalId: "p1"),
            ChannelTimelineItem(
                id: "out2", kind: "outbound", source: "patch_card", renderedText: "S2", externalId: "p1"),
            ChannelTimelineItem(id: "sec1", kind: "security", severity: "red", summary: "Blocked"),
        ]
        let folded = ChannelTimelineHelper.fold(items)
        #expect(folded.count == 3)
        #expect(folded[1].isFolded == true)
        #expect(folded[1].primary.renderedText == "S2")
        #expect(folded[1].foldLabel == "Edited · 2 stages")
        #expect(folded[2].primary.isSecurity == true)

        let sec = [
            ChannelSecurityEvent(id: "sec1", severity: "red", summary: "dup"),
            ChannelSecurityEvent(id: "sec2", severity: "yellow", summary: "new"),
        ]
        let merged = ChannelTimelineHelper.mergeTimeline(items: items, securityEvents: sec)
        #expect(merged.filter { $0.id == "sec1" }.count == 1)
        #expect(merged.contains { $0.id == "sec2" })

        let pretty = ChannelJSON.pretty(#"{"b":1,"a":2}"#)
        #expect(pretty.contains("\n"))
        #expect(pretty.range(of: "\"a\"")!.lowerBound < pretty.range(of: "\"b\"")!.lowerBound)
        #expect(ChannelJSON.pretty("not json") == "not json")
        #expect(ChannelJSON.pretty(nil) == "No raw payload recorded.")
    }

    @Test @MainActor func storePaginationMuteKillSwitchAndJump() async throws {
        let recorder = RequestRecorder()
        ChannelStubProtocol.handler = { req in
            recorder.record(req)
            return handleChannelRequest(req)
        }
        let client = DaemonClient(endpoint: DaemonEndpoint(), session: makeSession())
        let store = WorkbenchStore(client: client)

        await store.setWorkspaceMode(.channels)
        #expect(store.workspaceMode == .channels)
        #expect(store.channels.count == 1)
        #expect(store.channelThreads.count == 1)
        #expect(store.threadsHasMore == true)
        #expect(store.timelineHasMore == true)
        #expect(store.channelTimelineItems.contains { $0.id == "sec1" })

        await store.loadMoreThreads()
        #expect(store.channelThreads.count == 2)
        #expect(store.threadsHasMore == false)

        await store.loadMoreTimeline()
        #expect(store.timelineHasMore == false)
        #expect(store.foldedChannelTimeline.contains { $0.foldLabel == "Edited · 2 stages" })

        store.toggleItemViewMode("m1")
        #expect(store.effectiveViewMode(for: "m1") == .raw)
        #expect(store.effectiveViewMode(for: "m2") == .rendered)

        let thread = try #require(store.selectedThread)
        await store.toggleMuteThread(thread)
        #expect(store.isThreadMuted(thread) == true)
        #expect(recorder.ruleBody.contains("drop_silent"))
        #expect(recorder.ruleBody.contains("chat_a"))

        await store.toggleMuteThread(thread)
        #expect(store.isThreadMuted(thread) == false)
        #expect(recorder.seen.contains("DELETE /api/v1/channels/ch1/rules/r1"))

        let channel = try #require(store.selectedChannel)
        await store.toggleChannelPause(channel)
        #expect(store.selectedChannel?.isPaused == true)

        let pausedChannel = try #require(store.selectedChannel)
        await store.toggleChannelPause(pausedChannel)
        #expect(store.selectedChannel?.isPaused == false)
        #expect(recorder.resumeBody.contains("ingress_and_delivery"))

        await store.openDispatchGroup("g9")
        #expect(store.workspaceMode == .groups)
        #expect(store.selectedGroupId == "g9")
    }

    @Test func backendWireContractDecoding() throws {
        let threadsJSON = """
            {"channel_id":"ch1","threads":[{"chat_id":"oc_w1","anchor_key":"p2p:oc_w1","last_at":"2026-12-23T05:00:00Z","message_count":4,"inbound_count":3,"outbound_count":1,"risk_count":1,"security_event_count":2,"max_risk_severity":"critical","last_preview":"latest preview","last_msg_type":"post","last_direction":"inbound"}],"next_cursor":null,"has_more":false}
            """
        let threads = try makeDecoder().decode(ChannelThreadsResponse.self, from: Data(threadsJSON.utf8))
        let row = try #require(threads.threads.first)
        #expect(row.lastMessageAt == "2026-12-23T05:00:00Z")
        #expect(row.lastText == "latest preview")
        #expect(row.messageCount == 4)
        #expect(row.blockedCount == 2)
        #expect(row.isBlocked == true)
        #expect(row.highestSeverity == "critical")

        let detailJSON = """
            {"channel_id":"ch1","chat_id":"oc_w1","thread_id":null,"items":[{"id":"in1","kind":"inbound","at":"2026-12-23T05:00:00Z","chat_id":"oc_w1","thread_id":null,"external_id":"om1","sender":"User","sender_id":"ou1","sender_type":"user","msg_type":"post","rendered_text":"hello","raw_payload_json":"{\\"text\\":\\"hello\\"}","status":"quarantined","risk_flags":["yellow:hint"],"mentioned_bot":false}],"security_events":[{"id":"sec1","channel_id":"ch1","chat_id":"oc_w1","direction":"outbound","severity":"critical","kind":"iron_cage_block","code":"credential_leak","summary":"blocked","detail_json":"{\\"code\\":\\"credential_leak\\"}","risk_flags":["credential_leak"],"created_at":"2026-12-23T05:01:00Z"}],"next_cursor":null,"has_more":false}
            """
        let detail = try makeDecoder().decode(ChannelThreadDetailResponse.self, from: Data(detailJSON.utf8))
        #expect(detail.items.first?.createdAt == "2026-12-23T05:00:00Z")
        #expect(detail.items.first?.disposition == "quarantined")
        #expect(detail.securityEvents.first?.eventKind == "iron_cage_block")
        #expect(detail.securityEvents.first?.rawPayloadJson == #"{"code":"credential_leak"}"#)
        let merged = ChannelTimelineHelper.mergeTimeline(items: detail.items, securityEvents: detail.securityEvents)
        #expect(merged.map(\.id) == ["in1", "sec1"])
    }

    @Test func displayNamesLiveStatusAndEphemeralFiltering() throws {
        let threadsJSON = """
            {"channel_id":"ch1","threads":[{"chat_id":"chat-alpha","chat_type":"p2p","display_name":"  ","chat_name":"Room Alpha","peer_name":"Peer Alice","peer_open_id":"user-alice","active_live_stage":" running "},{"chat_id":"chat-beta","chat_type":"group","display_name":"Team Sync","chat_name":"Old Name","peer_name":"Peer Bob"},{"chat_id":"chat-gamma","chat_type":"group","chat_name":"Ops Room"}],"next_cursor":null,"has_more":false}
            """
        let threads = try makeDecoder().decode(ChannelThreadsResponse.self, from: Data(threadsJSON.utf8)).threads
        #expect(threads[0].displayTitle == "Peer Alice")
        #expect(threads[0].secondaryId == "user-alice")
        #expect(threads[0].idTooltip == "Peer: user-alice · Chat: chat-alpha")
        #expect(threads[0].trimmedActiveLiveStage == "running")
        #expect(threads[0].hasOpenLive == true)
        #expect(threads[1].displayTitle == "Team Sync")
        #expect(threads[1].secondaryId == "chat-beta")
        #expect(threads[2].displayTitle == "Ops Room")

        let detailJSON = """
            {"channel_id":"ch1","chat_id":"chat-alpha","items":[{"id":"in1","kind":"inbound","sender_name":"Alice","sender":"Fallback","sender_id":"user-alice","rendered_text":"hi","active_live_status":{"stage":"thinking","updated_at":"2026-12-23T06:00:00Z"}},{"id":"in2","kind":"inbound","sender":"Legacy Bob","sender_id":"user-bob"},{"id":"in3","kind":"inbound","sender_id":"user-carol"},{"id":"out1","kind":"outbound","delivery_kind":"ephemeral_status","rendered_text":"Working..."},{"id":"out2","kind":"outbound","delivery_kind":"message","live_stages_count":3,"live_stages":["queued","running","done"],"rendered_text":"Final"}],"security_events":[],"next_cursor":null,"has_more":false}
            """
        let items = try makeDecoder().decode(ChannelThreadDetailResponse.self, from: Data(detailJSON.utf8)).items
        #expect(items[0].authorLabel == "Alice")
        #expect(items[0].senderSecondaryId == "user-alice")
        #expect(items[0].activeLiveStatus?.trimmedStage == "thinking")
        #expect(items[1].authorLabel == "Legacy Bob")
        #expect(items[2].authorLabel == "user-carol")
        #expect(items[2].senderSecondaryId == nil)
        #expect(items[3].isEphemeralStatus == true)
        #expect(items[4].isEphemeralStatus == false)
        #expect(items[4].resolvedLiveStagesCount == 3)
        #expect(items[4].liveStages == ["queued", "running", "done"])
        #expect(
            ChannelTimelineHelper.filterTimeline(items, showEphemeral: false).map(\.id) == [
                "in1", "in2", "in3", "out2",
            ])
        #expect(ChannelTimelineHelper.filterTimeline(items, showEphemeral: true).count == 5)
    }

    @Test @MainActor func showEphemeralTogglePassesQueryAndFilters() async throws {
        let recorder = RequestRecorder()
        let ephemeralJSON =
            #"{"channel_id":"ch1","chat_id":"chat_a","items":[{"id":"e1","kind":"outbound","delivery_kind":"ephemeral_status","rendered_text":"progress"},{"id":"m1","kind":"outbound","delivery_kind":"message","rendered_text":"done"}],"security_events":[],"next_cursor":null,"has_more":false}"#
        ChannelStubProtocol.handler = { req in
            recorder.record(req)
            if req.url?.path == "/api/v1/channels/ch1/threads/chat_a" {
                return stubJSON(req.url!, ephemeralJSON)
            }
            return handleChannelRequest(req)
        }
        let store = WorkbenchStore(client: DaemonClient(endpoint: DaemonEndpoint(), session: makeSession()))
        await store.setWorkspaceMode(.channels)
        #expect(store.showEphemeralStatus == false)
        #expect(recorder.seen.contains { $0.contains("include_ephemeral=false") })
        #expect(store.foldedChannelTimeline.map(\.id) == ["m1"])

        await store.setShowEphemeralStatus(true)
        #expect(store.showEphemeralStatus == true)
        #expect(recorder.seen.contains { $0.contains("include_ephemeral=true") })
        #expect(store.foldedChannelTimeline.map(\.id) == ["e1", "m1"])
    }
}
