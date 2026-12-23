import Foundation
import Testing

@testable import WorkshopCore

private final class StubURLProtocol: URLProtocol, @unchecked Sendable {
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

private func makeStubSession() -> URLSession {
    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [StubURLProtocol.self]
    return URLSession(configuration: config)
}

private func okResponse(_ url: URL) -> HTTPURLResponse {
    HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: nil)!
}

private func readBody(_ request: URLRequest) -> Data {
    if let body = request.httpBody { return body }
    guard let stream = request.httpBodyStream else { return Data() }
    stream.open()
    defer { stream.close() }
    var out = Data()
    var buffer = [UInt8](repeating: 0, count: 1024)
    while stream.hasBytesAvailable {
        let count = stream.read(&buffer, maxLength: buffer.count)
        if count <= 0 { break }
        out.append(buffer, count: count)
    }
    return out
}

private final class StubRecorder: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [String] = []
    private var capturedDeferBody = ""

    func record(_ req: URLRequest) {
        let url = req.url!
        let key = "\(req.httpMethod ?? "GET") \(url.path)\(url.query.map { "?\($0)" } ?? "")"
        let body = url.path.hasSuffix("/defer") ? String(decoding: readBody(req), as: UTF8.self) : ""
        lock.lock()
        entries.append(key)
        if url.path.hasSuffix("/defer") { capturedDeferBody = body }
        lock.unlock()
    }

    var seen: [String] {
        lock.lock()
        defer { lock.unlock() }
        return entries
    }

    var deferBody: String {
        lock.lock()
        defer { lock.unlock() }
        return capturedDeferBody
    }
}

private func stubReply(for url: URL) -> (HTTPURLResponse, Data) {
    if url.path.hasSuffix("/defer") {
        let json =
            #"{"interaction":{"id":"i1","status":"deferred_to_session"},"jump_target":{"group_id":"g2","agent_id":"lead2"}}"#
        return (okResponse(url), Data(json.utf8))
    }
    if url.path.hasSuffix("/groups/g2") {
        let json = #"{"group":{"id":"g2","title":"Target"},"agents":[],"posts":[],"turns":[]}"#
        return (okResponse(url), Data(json.utf8))
    }
    if url.path.hasSuffix("/materials/m1") {
        let json =
            #"{"material":{"id":"m1","group_id":"g2","name":"brief.md","version":1,"kind":"brief","content":"body"}}"#
        return (okResponse(url), Data(json.utf8))
    }
    return (HTTPURLResponse(url: url, statusCode: 404, httpVersion: nil, headerFields: nil)!, Data())
}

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

    @Test func interactionDecisionFields() throws {
        let raw =
            #"{"id":"i1","source_group_id":"g1","title":"Check","status":"pending","discuss":true,"material_id":"m1","material_summary":{"id":"m1","name":"brief.md","kind":"report","bytes":2048},"facts":["a","b","c","d"]}"#
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let item = try decoder.decode(InteractionRecord.self, from: Data(raw.utf8))
        #expect(item.discuss == true)
        #expect(item.isPending == true)
        #expect(item.resolvedMaterialId == "m1")
        #expect(item.materialSummary?.displayName == "brief.md")
        #expect(item.materialSummary?.formattedSize == "2.0 KB")
        #expect(item.materialSummary?.metadataText == "report · 2.0 KB")
        #expect(item.hasLongFacts == true)

        let minimalRaw =
            #"{"id":"i2","material_summary":{"id":"m2","title":"Fallback","group_id":"g9","preview":"Short snippet"}}"#
        let minimal = try decoder.decode(InteractionRecord.self, from: Data(minimalRaw.utf8))
        #expect(minimal.materialSummary?.displayName == "Fallback")
        #expect(minimal.materialSummary?.groupId == "g9")
        #expect(minimal.materialSummary?.preview == "Short snippet")
        #expect(minimal.materialSummary?.metadataText == nil)

        let bare = try decoder.decode(MaterialSummary.self, from: Data(#"{"id":"m3"}"#.utf8))
        #expect(bare.displayName == "m3")
        #expect(bare.formattedSize == nil)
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

        let pending = EventPayload(
            type: "interaction_changed", data: ["id": .string("i1"), "status": .string("pending")])
        let deferred = EventPayload(
            type: "interaction_changed", data: ["id": .string("i1"), "status": .string("deferred_to_session")])
        store.apply(event: EventEnvelope(seq: 4, groupId: nil, payload: pending))
        #expect(store.interactions.count == 1)
        store.apply(event: EventEnvelope(seq: 5, groupId: nil, payload: deferred))
        #expect(store.interactions.isEmpty)
    }

    @Test @MainActor func deferAndMaterialFetch() async throws {
        let recorder = StubRecorder()
        StubURLProtocol.handler = { req in
            recorder.record(req)
            return stubReply(for: req.url!)
        }
        let client = DaemonClient(endpoint: DaemonEndpoint(), session: makeStubSession())
        let store = WorkbenchStore(client: client)
        let card = InteractionRecord(id: "i1", status: "pending", discuss: true, materialId: "m1")
        store.interactions = [card]

        await store.deferInteraction(card, note: "talk")
        #expect(store.interactions.isEmpty)
        #expect(store.selectedGroupId == "g2")
        #expect(store.selectedAgentId == "lead2")
        #expect(store.composerMode == "agent")
        #expect(store.composerFocusToken == 1)
        #expect(recorder.deferBody.contains("talk"))

        await store.openMaterial(id: "m1", interactionId: "i1")
        #expect(store.showingMaterial == true)
        #expect(store.activeMaterial?.content == "body")
        #expect(store.materialError == nil)
        #expect(recorder.seen.contains("POST /api/v1/interactions/i1/defer"))
        #expect(recorder.seen.contains("GET /api/v1/materials/m1?interaction_id=i1"))
    }
}
