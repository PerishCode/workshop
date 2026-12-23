import Foundation

public enum DecodedEvent: Sendable {
    case post(seq: Int64, groupId: String?, PostRecord)
    case turnDelta(seq: Int64, groupId: String?, leaseId: String, delta: String)
    case turnChanged(seq: Int64, leaseId: String?, state: String?)
    case interaction(seq: Int64, InteractionRecord)
    case group(seq: Int64, GroupRecord)
    case channel(seq: Int64, ChannelRecord)
    case ignored(seq: Int64)

    public var seq: Int64 {
        switch self {
        case .post(let seq, _, _), .turnDelta(let seq, _, _, _), .turnChanged(let seq, _, _),
            .interaction(let seq, _), .group(let seq, _), .channel(let seq, _), .ignored(let seq):
            return seq
        }
    }

    public var isIgnored: Bool {
        if case .ignored = self { return true }
        return false
    }
}

public enum EventCodec {
    public static func makeDecoder() -> JSONDecoder {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }

    public static func decodePayload(
        _ event: EventEnvelope,
        decoder: JSONDecoder = makeDecoder(),
        encoder: JSONEncoder = JSONEncoder()
    ) -> DecodedEvent {
        let data = event.payload.data
        switch event.payload.type {
        case "post_created":
            guard let post: PostRecord = decodeValue(PostRecord.self, data, decoder, encoder) else {
                return .ignored(seq: event.seq)
            }
            return .post(seq: event.seq, groupId: event.groupId, post)
        case "turn_delta":
            guard case .string(let leaseId) = data["lease_id"], case .string(let delta) = data["delta"] else {
                return .ignored(seq: event.seq)
            }
            return .turnDelta(seq: event.seq, groupId: event.groupId, leaseId: leaseId, delta: delta)
        case "turn_changed":
            let leaseId = stringField(data["lease_id"]) ?? stringField(data["id"])
            let state = stringField(data["state"]) ?? stringField(data["status"])
            return .turnChanged(seq: event.seq, leaseId: leaseId, state: state)
        case "interaction_changed":
            guard let item: InteractionRecord = decodeValue(InteractionRecord.self, data, decoder, encoder) else {
                return .ignored(seq: event.seq)
            }
            return .interaction(seq: event.seq, item)
        case "group_changed":
            guard let group: GroupRecord = decodeValue(GroupRecord.self, data, decoder, encoder) else {
                return .ignored(seq: event.seq)
            }
            return .group(seq: event.seq, group)
        case "channel_changed":
            guard let channel: ChannelRecord = decodeValue(ChannelRecord.self, data, decoder, encoder) else {
                return .ignored(seq: event.seq)
            }
            return .channel(seq: event.seq, channel)
        default:
            return .ignored(seq: event.seq)
        }
    }

    public static func filterIgnored(
        _ event: EventEnvelope,
        decoder: JSONDecoder = makeDecoder(),
        encoder: JSONEncoder = JSONEncoder()
    ) -> DecodedEvent? {
        let decoded = decodePayload(event, decoder: decoder, encoder: encoder)
        return decoded.isIgnored ? nil : decoded
    }

    private static func stringField(_ value: JSONValue?) -> String? {
        guard case .string(let raw) = value else { return nil }
        return raw
    }

    private static func decodeValue<T: Decodable>(
        _ type: T.Type,
        _ value: [String: JSONValue],
        _ decoder: JSONDecoder,
        _ encoder: JSONEncoder
    ) -> T? {
        guard let bytes = try? encoder.encode(JSONValue.object(value)) else { return nil }
        return try? decoder.decode(type, from: bytes)
    }
}

public struct EventCursor: Sendable, Equatable {
    public var seq: Int64
    public var bootId: String?

    public init(seq: Int64 = 0, bootId: String? = nil) {
        self.seq = Swift.max(0, seq)
        self.bootId = bootId
    }

    public mutating func apply(health: DaemonHealth) {
        let nextSeq = Swift.max(0, health.eventSeq ?? 0)
        let rebooted = bootId != nil && health.bootId != nil && bootId != health.bootId
        if let id = health.bootId { bootId = id }
        if rebooted && nextSeq < seq {
            seq = nextSeq
        } else {
            seq = Swift.max(seq, nextSeq)
        }
    }
}

public struct EventStream: AsyncSequence, Sendable {
    public typealias Element = EventEnvelope
    private let endpoint: DaemonEndpoint
    private let initialSeq: Int64
    private let initialBootId: String?
    private let injectedSession: URLSession?

    public init(
        endpoint: DaemonEndpoint = DaemonEndpoint(),
        initialSeq: Int64 = 0,
        bootId: String? = nil,
        session: URLSession? = nil
    ) {
        self.endpoint = endpoint
        self.initialSeq = Swift.max(0, initialSeq)
        self.initialBootId = bootId
        self.injectedSession = session
    }

    public func bootstrapCursor(using client: DaemonClient) async -> EventCursor {
        var cursor = EventCursor(seq: initialSeq, bootId: initialBootId)
        if let health = try? await client.health() {
            cursor.apply(health: health)
        }
        return cursor
    }

    public func makeAsyncIterator() -> AsyncStream<EventEnvelope>.Iterator {
        AsyncStream { continuation in
            Task { await run(continuation: continuation) }
        }.makeAsyncIterator()
    }

    public func decodedStream(bootstrapFrom client: DaemonClient? = nil) -> AsyncStream<DecodedEvent> {
        AsyncStream { continuation in
            Task.detached(priority: .utility) {
                await runDecoded(continuation: continuation, client: client)
            }
        }
    }

    private func runDecoded(
        continuation: AsyncStream<DecodedEvent>.Continuation,
        client: DaemonClient?
    ) async {
        let decoder = EventCodec.makeDecoder()
        let encoder = JSONEncoder()
        let cursor = await resolveStartCursor(using: client)
        await run(startSeq: cursor.seq, decoder: decoder, continuation: continuation) { event in
            EventCodec.filterIgnored(event, decoder: decoder, encoder: encoder)
        }
    }

    private func run(continuation: AsyncStream<EventEnvelope>.Continuation) async {
        let decoder = EventCodec.makeDecoder()
        await run(startSeq: initialSeq, decoder: decoder, continuation: continuation) { $0 }
    }

    private func resolveStartCursor(using client: DaemonClient?) async -> EventCursor {
        guard let client else { return EventCursor(seq: initialSeq, bootId: initialBootId) }
        return await bootstrapCursor(using: client)
    }

    private func run<T: Sendable>(
        startSeq: Int64,
        decoder: JSONDecoder,
        continuation: AsyncStream<T>.Continuation,
        transform: (EventEnvelope) -> T?
    ) async {
        let ownsSession = injectedSession == nil
        let session =
            injectedSession
            ?? URLSession(
                configuration: .ephemeral,
                delegate: DaemonTrustDelegate(caURL: endpoint.caURL),
                delegateQueue: nil
            )
        defer {
            if ownsSession { session.invalidateAndCancel() }
            continuation.finish()
        }
        var last = startSeq
        var attempt = 0
        while !Task.isCancelled {
            do {
                let task = session.webSocketTask(with: endpoint.wsEventsURL(since: last))
                task.resume()
                attempt = 0
                try await receive(task: task, decoder: decoder, last: &last, continuation: continuation, transform)
                task.cancel(with: .goingAway, reason: nil)
            } catch {
                let delay = Swift.min(30.0, 0.5 * pow(2.0, Double(attempt)))
                attempt += 1
                try? await Task.sleep(for: .milliseconds(Int(delay * 1000)))
            }
        }
    }

    private func receive<T: Sendable>(
        task: URLSessionWebSocketTask,
        decoder: JSONDecoder,
        last: inout Int64,
        continuation: AsyncStream<T>.Continuation,
        _ transform: (EventEnvelope) -> T?
    ) async throws {
        while !Task.isCancelled {
            let message = try await task.receive()
            guard case .string(let text) = message, let data = text.data(using: .utf8) else { continue }
            let event = try decoder.decode(EventEnvelope.self, from: data)
            guard event.seq > last else { continue }
            last = event.seq
            if let value = transform(event) { continuation.yield(value) }
        }
    }
}
