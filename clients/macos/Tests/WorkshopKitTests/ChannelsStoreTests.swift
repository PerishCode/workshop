import Foundation
import Testing

@testable import WorkshopKit

private func handleChannelRequest(_ req: URLRequest) -> (delayMs: Int, HTTPURLResponse, Data) {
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
            #"{"rule":{"id":"r1","channel_id":"ch1","priority":1,"enabled":true,"chat_id":"chat-a","action":{"type":"drop_silent"},"cooldown_secs":0}}"#,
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
                #"{"channel_id":"ch1","threads":[{"chat_id":"chat-b","sender_name":"User B","blocked_count":1}],"next_cursor":null,"prev_cursor":"t1","has_more":false}"#
            )
        }
        return stubJSON(
            url,
            #"{"channel_id":"ch1","threads":[{"chat_id":"chat-a","chat_name":"Room A","message_count":2,"risk_count":1}],"next_cursor":"t2","prev_cursor":null,"has_more":true}"#
        )
    }
    if path == "/api/v1/channels/ch1/threads/chat-a" {
        if query.contains("cursor=p2") {
            return stubJSON(
                url,
                #"{"channel_id":"ch1","chat_id":"chat-a","thread_id":null,"items":[{"id":"m3","kind":"outbound","source":"patch_card","external_id":"ext-1","rendered_text":"Done","created_at":"2026-01-01T00:02:00Z"}],"security_events":[],"next_cursor":null,"prev_cursor":"p1","has_more":false}"#
            )
        }
        return stubJSON(
            url,
            #"{"channel_id":"ch1","chat_id":"chat-a","thread_id":null,"items":[{"id":"m1","kind":"inbound","rendered_text":"Hi","raw_payload_json":"{\"text\":\"Hi\"}","dispatch_group_id":"g9","created_at":"2026-01-01T00:00:00Z"},{"id":"m2","kind":"outbound","source":"patch_card","external_id":"ext-1","rendered_text":"Working","created_at":"2026-01-01T00:01:00Z"}],"security_events":[{"id":"sec1","severity":"red","event_kind":"cage_block","code":"blocked_send","summary":"Blocked outbound","created_at":"2026-01-01T00:01:30Z"}],"next_cursor":"p2","prev_cursor":null,"has_more":true}"#
        )
    }
    if path == "/api/v1/groups/g9" {
        return stubJSON(url, #"{"group":{"id":"g9","title":"Target Group"},"agents":[],"posts":[],"turns":[]}"#)
    }
    return stubJSON(url, #"{}"#, status: 404)
}

struct ChannelsStoreTests {
    @Test func backendWireContractDisplayNamesAndLiveStatus() throws {
        let threadsJSON =
            #"{"channel_id":"ch1","threads":[{"chat_id":"chat-w1","chat_type":"p2p","display_name":"  ","chat_name":"Room One","peer_name":"Peer Alpha","peer_open_id":"user-alpha","active_live_stage":" running ","live_status":{"closed":false,"label":"Indexing","stage":"scan","eta":"2m","updated_at":"2026-01-01T00:00:00Z"},"last_at":"2026-12-23T05:00:00Z","message_count":4,"security_event_count":2,"max_risk_severity":"critical","last_preview":"latest preview"}],"next_cursor":null,"has_more":false}"#
        let page = try makeDecoder().decode(ChannelThreadsPage.self, from: Data(threadsJSON.utf8))
        let row = try #require(page.threads.first)
        #expect(row.displayTitle == "Peer Alpha")
        #expect(row.secondaryId == "user-alpha")
        #expect(row.blockedCount == 2)
        #expect(row.highestSeverity == "critical")
        #expect(row.effectiveLiveStatus?.title == "Indexing")
        #expect(row.effectiveLiveStatus?.eta == "2m")

        let now = ISO8601DateFormatter().date(from: "2026-01-01T00:03:05Z")!
        #expect(ChannelTimelineHelper.elapsed(from: "2026-01-01T00:00:00Z", now: now) == "3m")

        let detailJSON =
            #"{"channel_id":"ch1","chat_id":"chat-w1","items":[{"id":"e1","kind":"outbound","delivery_kind":"ephemeral_status","rendered_text":"Working..."},{"id":"m1","kind":"outbound","delivery_kind":"message","live_stages_count":3,"live_stages":["queued","running","done"],"rendered_text":"Final"}],"security_events":[{"id":"sec1","severity":"critical","kind":"iron_cage_block","code":"credential_leak","summary":"blocked","detail_json":"{\"rule\":\"uri_secret\"}"}],"next_cursor":null,"has_more":false}"#
        let detail = try makeDecoder().decode(ChannelTimelinePage.self, from: Data(detailJSON.utf8))
        #expect(detail.securityEvents.first?.rule == "uri_secret")
        #expect(ChannelTimelineHelper.filterTimeline(detail.items, showEphemeral: false).map(\.id) == ["m1"])
        #expect(ChannelTimelineHelper.filterTimeline(detail.items, showEphemeral: true).count == 2)
    }

    @Test func filterFoldingAndSecurityRuleFallback() throws {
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

        let fallback = try makeDecoder().decode(
            ChannelSecurityEvent.self, from: Data(#"{"id":"s2","raw_payload_json":{"rule":"jwt"}}"#.utf8))
        #expect(fallback.rule == "jwt")
        let malformed = try makeDecoder().decode(
            ChannelSecurityEvent.self, from: Data(#"{"id":"s3","detail_json":"not-json"}"#.utf8))
        #expect(malformed.rule == nil)

        let items = [
            ChannelTimelineItem(id: "in1", kind: "inbound", renderedText: "Hello", externalId: "ext-1"),
            ChannelTimelineItem(
                id: "out1", kind: "outbound", source: "patch_card", renderedText: "S1", externalId: "p1"),
            ChannelTimelineItem(
                id: "out2", kind: "outbound", source: "patch_card", renderedText: "S2", externalId: "p1"),
        ]
        let folded = ChannelTimelineHelper.fold(items)
        #expect(folded.count == 2)
        #expect(folded[1].foldLabel == "Edited · 2 stages")
    }

    @Test @MainActor func paginationMuteKillSwitchRawAndJump() async throws {
        let recorder = RequestRecorder()
        let client = makeStubClient { req in
            recorder.record(req)
            return handleChannelRequest(req)
        }
        let container = WorkshopContainer(client: client)
        let store = container.channels

        await store.loadChannels()
        #expect(store.channels.count == 1)
        #expect(store.threads.count == 1)
        #expect(store.hasMoreThreads == true)
        #expect(store.hasMoreTimeline == true)
        #expect(store.timeline.contains { $0.id == "sec1" })

        await store.loadMoreThreads()
        #expect(store.threads.count == 2)
        #expect(store.hasMoreThreads == false)

        await store.loadMoreTimeline()
        #expect(store.hasMoreTimeline == false)
        #expect(store.foldedTimeline.contains { $0.foldLabel == "Edited · 2 stages" })

        store.toggleRawMode()
        #expect(store.isRawMode == true)
        #expect(store.effectiveRawMode(for: "m1") == true)
        store.toggleItemRawMode("m1")
        #expect(store.effectiveRawMode(for: "m1") == false)

        await store.toggleMuteThread()
        #expect(store.isSelectedThreadMuted == true)
        #expect(recorder.body(for: "POST /api/v1/channels/ch1/rules").contains("drop_silent"))

        await store.toggleMuteThread()
        #expect(store.isSelectedThreadMuted == false)
        #expect(recorder.seen.contains("DELETE /api/v1/channels/ch1/rules/r1"))

        await store.toggleKillSwitch()
        #expect(store.isPaused == true)

        await store.toggleKillSwitch()
        #expect(store.isPaused == false)
        #expect(recorder.body(for: "POST /api/v1/channels/ch1/resume").contains("ingress_and_delivery"))

        store.openDispatchGroup("g9")
        #expect(container.navigation.mode == .groups)
        #expect(container.sidebar.selectedGroupId == "g9")
    }

    @Test @MainActor func toggleEphemeralStatusQueriesAndFilters() async {
        let recorder = RequestRecorder()
        let ephemeralJSON =
            #"{"channel_id":"ch1","chat_id":"chat-a","items":[{"id":"e1","kind":"outbound","delivery_kind":"ephemeral_status","rendered_text":"progress"},{"id":"m1","kind":"outbound","delivery_kind":"message","rendered_text":"done"}],"security_events":[],"next_cursor":null,"has_more":false}"#
        let client = makeStubClient { req in
            recorder.record(req)
            if req.url?.path == "/api/v1/channels/ch1/threads/chat-a" {
                return stubJSON(req.url!, ephemeralJSON)
            }
            return handleChannelRequest(req)
        }
        let store = ChannelsStore(client: client)
        await store.loadChannels()
        #expect(store.showEphemeralStatus == false)
        #expect(recorder.seen.contains { $0.contains("include_ephemeral=false") })
        #expect(store.foldedTimeline.map(\.id) == ["m1"])

        await store.toggleEphemeralStatus()
        #expect(store.showEphemeralStatus == true)
        #expect(recorder.seen.contains { $0.contains("include_ephemeral=true") })
        #expect(store.foldedTimeline.map(\.id) == ["e1", "m1"])
    }

    @Test func threadTagsDefaultSearchAndNoiseTagFiltering() throws {
        let missingTagsJSON = #"{"chat_id":"chat-no-tags","chat_type":"group","chat_name":"Ops Room"}"#
        let noTags = try makeDecoder().decode(ChannelThreadSummary.self, from: Data(missingTagsJSON.utf8))
        #expect(noTags.tags.isEmpty)
        #expect(noTags.isGroup == true)

        let taggedJSON =
            #"{"chat_id":"p2p:peer-1","chat_type":"p2p","peer_name":"Alice Example","tags":["triage","release"]}"#
        let tagged = try makeDecoder().decode(ChannelThreadSummary.self, from: Data(taggedJSON.utf8))
        #expect(tagged.tags == ["triage", "release"])
        #expect(tagged.isGroup == false)

        let threads = [
            ChannelThreadSummary(
                chatId: "chat-1",
                chatType: "group",
                chatName: "Platform Core",
                peerProfile: PersonProfileSummary(handle: "sam", name: "Sam Example", domains: ["infra"]),
                tags: ["ops", "oncall"]
            ),
            ChannelThreadSummary(
                chatId: "chat-2",
                chatType: "p2p",
                peerName: "Jordan Example",
                tags: ["design"]
            ),
        ]
        #expect(ChannelTimelineHelper.filterThreads(threads, by: .all, query: "platform").map(\.chatId) == ["chat-1"])
        #expect(ChannelTimelineHelper.filterThreads(threads, by: .all, query: "infra").map(\.chatId) == ["chat-1"])
        #expect(ChannelTimelineHelper.filterThreads(threads, by: .all, query: "#oncall").map(\.chatId) == ["chat-1"])
        #expect(ChannelTimelineHelper.filterThreads(threads, by: .all, tag: "design").map(\.chatId) == ["chat-2"])

        let noisyItem = ChannelTimelineItem(
            id: "msg-9",
            kind: "inbound",
            disposition: "delivered",
            senderId: "sender-alpha",
            riskFlags: ["inbound", "woke", "sent", "text", "post", "interactive", "yellow:credential"],
            createdAt: "2026-12-23T09:42:15Z"
        )
        #expect(ChannelTimelineHelper.highSignalFlags(for: noisyItem) == ["yellow:credential"])
        #expect(ChannelTimelineHelper.abnormalDisposition(for: noisyItem) == nil)
        #expect(ChannelTimelineHelper.shortTimestamp(noisyItem.createdAt) == "09:42")
        #expect(noisyItem.idTooltip.contains("sender-alpha"))
        #expect(noisyItem.idTooltip.contains("msg-9"))

        let quarantinedItem = ChannelTimelineItem(id: "msg-q", kind: "outbound", disposition: "quarantined")
        #expect(ChannelTimelineHelper.abnormalDisposition(for: quarantinedItem) == "quarantined")
    }

    @Test @MainActor func threadQueryEncodingAndTagsPatchRollback() async throws {
        let recorder = RequestRecorder()
        let toggle = PatchToggle()
        let taggedThreadsJSON =
            #"{"channel_id":"ch1","threads":[{"chat_id":"chat-a","chat_type":"group","chat_name":"Room A","tags":["ops"]}],"next_cursor":null,"has_more":false}"#
        let client = makeStubClient { req in
            recorder.record(req)
            let url = req.url!
            if url.path == "/api/v1/channels/ch1/threads", req.httpMethod == "GET" {
                return stubJSON(url, taggedThreadsJSON)
            }
            if url.path == "/api/v1/channels/ch1/threads/chat-a/tags", req.httpMethod == "PATCH" {
                let fail = toggle.shouldFail
                let status = fail ? 404 : 200
                let body = fail ? #"{"error":"not_found"}"# : #"{"chat_id":"chat-a","tags":["ops","priority"]}"#
                return stubJSON(url, body, status: status)
            }
            return handleChannelRequest(req)
        }
        let store = ChannelsStore(client: client)
        await store.loadChannels()

        await store.toggleTagFilter("#ops")
        #expect(store.activeTagFilter == "ops")
        #expect(recorder.seen.contains { $0.contains("tag=ops") })

        store.setSearchQuery("Room")
        try await Task.sleep(for: .milliseconds(300))
        #expect(recorder.seen.contains { $0.contains("q=Room") })

        await store.addTag("priority", to: "chat-a")
        #expect(store.threads.first?.tags == ["ops", "priority"])
        #expect(recorder.body(for: "PATCH /api/v1/channels/ch1/threads/chat-a/tags").contains("priority"))
        #expect(store.tagError == nil)

        toggle.shouldFail = true
        await store.addTag("broken", to: "chat-a")
        #expect(store.threads.first?.tags == ["ops", "priority"])
        #expect(store.tagError != nil)
    }

    @Test func timelineAdditiveFieldsDecodingAndFallback() throws {
        let legacyJSON =
            #"{"channel_id":"ch1","chat_id":"chat-a","items":[],"next_cursor":null,"prev_cursor":"old-1","has_more":false}"#
        let legacy = try makeDecoder().decode(ChannelTimelinePage.self, from: Data(legacyJSON.utf8))
        #expect(legacy.hasOlder == nil)
        #expect(legacy.effectiveHasOlder == true)
        #expect(legacy.prevCursor == "old-1")
        #expect(legacy.retentionDays == 14)

        let emptyJSON =
            #"{"channel_id":"ch1","chat_id":"chat-a","items":[],"next_cursor":null,"prev_cursor":null,"has_more":false}"#
        let empty = try makeDecoder().decode(ChannelTimelinePage.self, from: Data(emptyJSON.utf8))
        #expect(empty.effectiveHasOlder == false)
        #expect(empty.retentionDays == 14)

        let modernJSON =
            #"{"channel_id":"ch1","chat_id":"chat-a","items":[],"next_cursor":null,"prev_cursor":"old-2","has_more":false,"has_older":false,"retention_days":30}"#
        let modern = try makeDecoder().decode(ChannelTimelinePage.self, from: Data(modernJSON.utf8))
        #expect(modern.hasOlder == false)
        #expect(modern.effectiveHasOlder == false)
        #expect(modern.retentionDays == 30)
    }

    @Test @MainActor func loadOlderMessagesPrependsDeduplicatedAndWiresQueries() async throws {
        let recorder = RequestRecorder()
        let client = makeStubClient { req in
            recorder.record(req)
            return handlePaginationRequest(req)
        }
        let store = ChannelsStore(client: client)
        await store.loadChannels()
        #expect(store.hasOlderTimeline == true)
        #expect(store.timelinePrevCursor == "c-prev-1")
        #expect(store.retentionDays == 21)
        #expect(store.timeline.map(\.id) == ["m1", "m2"])
        #expect(recorder.seen.contains { $0.contains("limit=40") })

        await store.loadOlderMessages()
        #expect(recorder.seen.contains { $0.contains("before=c-prev-1") })
        #expect(store.timeline.map(\.id) == ["m0", "m1", "m2"])
        #expect(store.timeline.first(where: { $0.id == "m1" })?.renderedText == "One")
        #expect(store.hasOlderTimeline == false)
        #expect(store.timelinePrevCursor == nil)
        #expect(store.retentionDays == 7)
        #expect(store.isLoadingOlder == false)

        _ = try await client.getChannelThread(
            channelId: "ch1", chatId: "chat-a", limit: 10, before: "b1", after: "a1")
        #expect(
            recorder.seen.contains { $0.contains("before=b1") && $0.contains("after=a1") && $0.contains("limit=10") })
    }
}

struct ChannelOverviewMetricsTests {
    @Test func channelOverviewFullLegacyFallbacksAndPresentation() throws {
        let full =
            #"{"window":"24h","summary":{"total_channels":1,"connected_channels":1,"ingress_total":9,"handled_zero_token":1,"breaker_blocked":2,"quota_shed":1,"quarantined":1,"alert_folded":1,"woke_turns":4,"deliveries_applied":5,"attributed_tokens":700,"admitted":4,"filtered":3,"dropped":2,"attributed_billable_tokens":500,"attributed_turns":2},"channels":[{"id":"ch1","name":"Primary","kind":"webhook","status":"connected","connected":true,"circuit_mode":"closed","quota_floor_pct":80,"funnel":{"ingress_total":9,"handled_zero_token":1,"breaker_blocked":2,"quota_shed":1,"quarantined":1,"alert_folded":1,"woke_turns":4},"deliveries":{"applied":5,"pending":1,"failed":2,"unknown":1,"message_applied":3,"message_pending":1,"message_failed":2,"message_unknown":1,"ephemeral_applied":2,"ephemeral_failed":0},"attribution":{"turns":2,"input_tokens":400,"output_tokens":300,"total_tokens":700,"billable_tokens":500,"cached_tokens":200}}]}"#
        let record = try makeDecoder().decode(ChannelOverviewRecord.self, from: Data(full.utf8))
        let metric = try #require(record.channels.first)
        #expect(metric.funnel.resolvedAdmitted == 4)
        #expect(metric.funnel.resolvedFiltered == 3)
        #expect(metric.funnel.resolvedDropped == 3)
        #expect(ChannelMetricPresentation.inbound(metric).isWarning)
        #expect(ChannelMetricPresentation.outbound(metric).value == "3")
        #expect(ChannelMetricPresentation.outbound(metric).detail.contains("2 failed"))
        #expect(ChannelMetricPresentation.outbound(metric).detail.contains("2 live-card updates"))
        #expect(ChannelMetricPresentation.cost(metric).value == "500")
        #expect(ChannelMetricPresentation.cost(metric).detail == "2 LLM turns")

        let legacy =
            #"{"window":"24h","summary":{"total_channels":1,"woke_turns":8,"attributed_tokens":700},"channels":[{"id":"ch1","name":"Primary","funnel":{"woke_turns":8,"quarantined":2,"handled_zero_token":1,"alert_folded":1,"quota_shed":3,"breaker_blocked":2},"deliveries":{"applied":4,"pending":0,"failed":0,"unknown":0},"attribution":{"turns":3,"input_tokens":400,"output_tokens":300,"total_tokens":700}}]}"#
        let old = try makeDecoder().decode(ChannelOverviewRecord.self, from: Data(legacy.utf8))
        let oldMetric = try #require(old.channels.first)
        #expect(oldMetric.funnel.resolvedAdmitted == 8)
        #expect(oldMetric.funnel.resolvedFiltered == 4)
        #expect(oldMetric.funnel.resolvedDropped == 5)
        #expect(ChannelMetricPresentation.cost(oldMetric).detail == "3 LLM turns")
        #expect(ChannelMetricPresentation.cost(oldMetric).detail != "8 LLM turns")
    }
}

private func handlePaginationRequest(_ req: URLRequest) -> (delayMs: Int, HTTPURLResponse, Data) {
    let url = req.url!
    let query = url.query ?? ""
    guard url.path == "/api/v1/channels/ch1/threads/chat-a" else { return handleChannelRequest(req) }
    if query.contains("before=c-prev-1") {
        return stubJSON(
            url,
            #"{"channel_id":"ch1","chat_id":"chat-a","items":[{"id":"m0","kind":"inbound","rendered_text":"Zero","created_at":"2026-01-01T00:00:00Z"},{"id":"m1","kind":"inbound","rendered_text":"Dup One","created_at":"2026-01-01T00:01:00Z"}],"security_events":[],"next_cursor":null,"prev_cursor":null,"has_more":false,"has_older":false,"retention_days":7}"#
        )
    }
    return stubJSON(
        url,
        #"{"channel_id":"ch1","chat_id":"chat-a","items":[{"id":"m1","kind":"inbound","rendered_text":"One","created_at":"2026-01-01T00:01:00Z"},{"id":"m2","kind":"outbound","rendered_text":"Two","created_at":"2026-01-01T00:02:00Z"}],"security_events":[],"next_cursor":null,"prev_cursor":"c-prev-1","has_more":false,"has_older":true,"retention_days":21}"#
    )
}

private final class PatchToggle: @unchecked Sendable {
    private let lock = NSLock()
    private var flag = false

    var shouldFail: Bool {
        get { lock.withLock { flag } }
        set { lock.withLock { flag = newValue } }
    }
}
