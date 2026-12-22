import Foundation
import Testing

@testable import WorkshopCore

struct ModelsAndReducerTests {
    @Test func modelDecoding() throws {
        let data = Data(#"{"group":{"id":"g","title":"Group"},"agents":[],"posts":[],"turns":[]}"#.utf8)
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let detail = try decoder.decode(GroupDetail.self, from: data)
        #expect(detail.group.id == "g")
    }

    @Test func interactionSchema() throws {
        let data = Data(
            #"{"id":"i","schema":{"type":"object","properties":{"kind":{"type":"string","enum":["one","two"]},"secret":{"type":"string","writeOnly":true},"token":{"type":"string","format":"secret"}}}}"#
                .utf8)
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let item = try decoder.decode(InteractionRecord.self, from: data)
        #expect(item.schema?.properties?["kind"]?.enumValues == ["one", "two"])
        #expect(item.schema?.properties?["secret"]?.isSecret == true)
        #expect(item.schema?.properties?["token"]?.isSecret == true)
    }

    @Test func eventDecoding() throws {
        let data = Data(#"{"seq":4,"group_id":"g","payload":{"type":"turn_delta","data":{"delta":"x"}}}"#.utf8)
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let event = try decoder.decode(EventEnvelope.self, from: data)
        #expect(event.seq == 4)
        #expect(event.payload.type == "turn_delta")
    }

    @Test func anchorEncoding() throws {
        let anchor = FeedbackAnchor(component: "board", scope: "group", id: "g")
        let data = try JSONEncoder().encode(anchor)
        #expect(String(decoding: data, as: UTF8.self).contains("board"))
    }

    @Test @MainActor func reducer() throws {
        let store = WorkbenchStore()
        let payload = EventPayload(type: "turn_delta", data: ["lease_id": .string("l"), "delta": .string("a")])
        store.apply(event: EventEnvelope(seq: 2, groupId: nil, payload: payload))
        store.apply(event: EventEnvelope(seq: 2, groupId: nil, payload: payload))
        store.apply(event: EventEnvelope(seq: 3, groupId: nil, payload: payload))
        #expect(store.liveTurns["l"] == "aa")
    }
}
