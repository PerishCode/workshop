import Foundation

@testable import WorkshopKit

private final class HandlerBox: @unchecked Sendable {
    private let lock = NSLock()
    private var handlers: [String: @Sendable (URLRequest) -> (delayMs: Int, HTTPURLResponse, Data)] = [:]

    func set(_ id: String, handler: @escaping @Sendable (URLRequest) -> (delayMs: Int, HTTPURLResponse, Data)) {
        lock.lock()
        handlers[id] = handler
        lock.unlock()
    }

    func get(_ id: String) -> (@Sendable (URLRequest) -> (delayMs: Int, HTTPURLResponse, Data))? {
        lock.lock()
        defer { lock.unlock() }
        return handlers[id]
    }
}

private let stubRegistry = HandlerBox()

final class StubURLProtocol: URLProtocol, @unchecked Sendable {
    private var workItem: DispatchWorkItem?

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        let host = request.url?.host() ?? ""
        guard let handler = stubRegistry.get(host) else {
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

func makeStubClient(
    handler: @escaping @Sendable (URLRequest) -> (delayMs: Int, HTTPURLResponse, Data)
) -> DaemonClient {
    let host = "\(UUID().uuidString.lowercased()).stub.local"
    stubRegistry.set(host, handler: handler)
    let endpoint = DaemonEndpoint(base: URL(string: "https://\(host)/api/v1")!)
    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [StubURLProtocol.self]
    return DaemonClient(endpoint: endpoint, session: URLSession(configuration: config))
}

func makeDecoder() -> JSONDecoder {
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    return decoder
}

func stubJSON(
    _ url: URL,
    _ body: String,
    status: Int = 200,
    delayMs: Int = 0
) -> (delayMs: Int, HTTPURLResponse, Data) {
    let response = HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)!
    return (delayMs, response, Data(body.utf8))
}

func readRequestBody(_ request: URLRequest) -> String {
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

final class RequestRecorder: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [String] = []
    private var bodies: [String: String] = [:]

    func record(_ req: URLRequest) {
        let url = req.url!
        let method = req.httpMethod ?? "GET"
        let key = "\(method) \(url.path)\(url.query.map { "?\($0)" } ?? "")"
        let body = method == "POST" || method == "PUT" || method == "PATCH" ? readRequestBody(req) : ""
        lock.lock()
        entries.append(key)
        if !body.isEmpty { bodies["\(method) \(url.path)"] = body }
        lock.unlock()
    }

    var seen: [String] {
        lock.lock()
        defer { lock.unlock() }
        return entries
    }

    func body(for key: String) -> String {
        lock.lock()
        defer { lock.unlock() }
        return bodies[key] ?? ""
    }
}
