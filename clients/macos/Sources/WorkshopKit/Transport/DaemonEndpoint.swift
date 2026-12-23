import Foundation

public struct DaemonEndpoint: Sendable {
    public let base: URL
    public let ca: URL

    public init(base: URL? = nil, ca: URL? = nil) {
        self.base = base ?? URL(string: "https://workshop.perish/api/v1")!
        self.ca = ca ?? FileManager.default.homeDirectoryForCurrentUser.appending(path: ".local/state/workshop/ca.pem")
    }

    public static let fallback = URL(string: "https://127.0.0.42:9443/api/v1")!

    public func apiURL(path: String) -> URL {
        base.appending(path: path.trimmingCharacters(in: CharacterSet(charactersIn: "/")))
    }

    public func wsEventsURL(since: Int64) -> URL {
        var components = URLComponents(url: base, resolvingAgainstBaseURL: false)!
        components.scheme = base.scheme == "https" ? "wss" : "ws"
        components.path += "/events"
        components.queryItems = [URLQueryItem(name: "since_seq", value: String(since))]
        return components.url!
    }

    public var caURL: URL { ca }
}
