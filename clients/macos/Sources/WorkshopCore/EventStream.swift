import Foundation

public struct EventStream: AsyncSequence, Sendable {
    public typealias Element = EventEnvelope
    private let endpoint: DaemonEndpoint

    public init(endpoint: DaemonEndpoint = DaemonEndpoint()) {
        self.endpoint = endpoint
    }

    public func makeAsyncIterator() -> AsyncStream<EventEnvelope>.Iterator {
        AsyncStream { continuation in
            Task {
                await run(continuation: continuation)
            }
        }.makeAsyncIterator()
    }

    private func run(continuation: AsyncStream<EventEnvelope>.Continuation) async {
        var last: Int64 = 0
        var attempt = 0
        while !Task.isCancelled {
            do {
                let task = URLSession.shared.webSocketTask(with: endpoint.wsEventsURL(since: last))
                task.resume()
                attempt = 0
                try await receive(task: task, last: &last, continuation: continuation)
                task.cancel(with: .goingAway, reason: nil)
            } catch {
                let delay = Swift.min(30.0, 0.5 * pow(2.0, Double(attempt)))
                attempt += 1
                try? await Task.sleep(for: .milliseconds(Int(delay * 1000)))
            }
        }
        continuation.finish()
    }

    private func receive(
        task: URLSessionWebSocketTask, last: inout Int64, continuation: AsyncStream<EventEnvelope>.Continuation
    ) async throws {
        while !Task.isCancelled {
            let message = try await task.receive()
            guard case .string(let text) = message, let data = text.data(using: .utf8) else { continue }
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            let event = try decoder.decode(EventEnvelope.self, from: data)
            guard event.seq > last else { continue }
            last = event.seq
            continuation.yield(event)
        }
    }
}
