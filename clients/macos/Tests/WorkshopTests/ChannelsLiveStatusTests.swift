import Foundation
import Testing

@testable import WorkshopCore

private func channelDecoder() -> JSONDecoder {
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    return decoder
}

@Suite struct ChannelsLiveStatusTests {
    @Test func liveStatusDecodingAndElapsed() throws {
        let json =
            #"{"chat_id":"c1","live_status":{"closed":false,"label":"Indexing","stage":"scan","eta":"2m","updated_at":"2026-01-01T00:00:00Z"}}"#
        let thread = try channelDecoder().decode(ChannelThreadSummary.self, from: Data(json.utf8))
        #expect(thread.effectiveLiveStatus?.title == "Indexing")
        #expect(thread.effectiveLiveStatus?.eta == "2m")
        let now = ISO8601DateFormatter().date(from: "2026-01-01T00:03:05Z")!
        #expect(ChannelTimelineHelper.elapsed(from: "2026-01-01T00:00:00Z", now: now) == "3m")
        let closed = try channelDecoder().decode(
            ChannelThreadSummary.self,
            from: Data(#"{"chat_id":"c1","live_status":{"closed":true,"label":"Done"}}"#.utf8))
        #expect(closed.effectiveLiveStatus?.isActive == false)
        let legacyJSON =
            #"{"id":"i1","kind":"inbound","active_live_status":{"stage":"sync","updated_at":"2026-01-01T00:00:00Z"}}"#
        let legacy = try channelDecoder().decode(ChannelTimelineItem.self, from: Data(legacyJSON.utf8))
        #expect(legacy.effectiveLiveStatus?.title == "sync")
    }

    @Test func securityRuleAttributionFallbacks() throws {
        let detail = try channelDecoder().decode(
            ChannelSecurityEvent.self, from: Data(#"{"id":"s1","detail_json":"{\"rule\":\"uri_secret\"}"}"#.utf8))
        #expect(detail.rule == "uri_secret")
        let fallback = try channelDecoder().decode(
            ChannelSecurityEvent.self, from: Data(#"{"id":"s2","raw_payload_json":{"rule":"jwt"}}"#.utf8))
        #expect(fallback.rule == "jwt")
        let malformed = try channelDecoder().decode(
            ChannelSecurityEvent.self, from: Data(#"{"id":"s3","detail_json":"not-json"}"#.utf8))
        #expect(malformed.rule == nil)
        let legacy = try channelDecoder().decode(
            ChannelSecurityEvent.self, from: Data(#"{"id":"s4","summary":"legacy"}"#.utf8))
        #expect(legacy.rule == nil)
    }
}
