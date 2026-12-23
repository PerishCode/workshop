import Foundation

public enum WorkspaceMode: String, Codable, Sendable, CaseIterable, Identifiable {
    case groups
    case channels
    case telemetry
    case gallery

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .groups: "Groups"
        case .channels: "Channels"
        case .telemetry: "Telemetry"
        case .gallery: "Gallery"
        }
    }
}

public struct WorkshopRoute: Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
        case groups(groupId: String?, agentId: String?)
        case channels(channelId: String?)
        case telemetry
        case gallery
    }

    public let kind: Kind
    public let rawValue: String

    public init(kind: Kind, rawValue: String? = nil) {
        self.kind = kind
        self.rawValue = rawValue ?? Self.format(kind)
    }

    public static let gallery = WorkshopRoute(kind: .gallery, rawValue: "gallery")
    public static let telemetry = WorkshopRoute(kind: .telemetry, rawValue: "telemetry")
    public static let channels = WorkshopRoute(kind: .channels(channelId: nil), rawValue: "channels")

    public static func group(_ id: String, agentId: String? = nil) -> WorkshopRoute {
        WorkshopRoute(kind: .groups(groupId: id, agentId: agentId))
    }

    public static func channel(_ id: String) -> WorkshopRoute {
        WorkshopRoute(kind: .channels(channelId: id))
    }

    public static func parse(_ raw: String) -> WorkshopRoute? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let path = extractPath(from: trimmed)
        guard let path else { return nil }
        let parts = path.split(separator: "/").map { decodeSegment(String($0)) }.filter { !$0.isEmpty }
        guard let head = parts.first else { return nil }
        return route(from: head, tail: Array(parts.dropFirst()))
    }

    private static func extractPath(from raw: String) -> String? {
        guard raw.contains("://") else { return raw }
        guard let url = URL(string: raw), url.scheme?.lowercased() == "workshop" else { return nil }
        let host = url.host() ?? ""
        let path = url.path()
        if host.isEmpty { return path }
        return path.isEmpty ? host : "\(host)\(path)"
    }

    private static func route(from head: String, tail: [String]) -> WorkshopRoute? {
        switch head.lowercased() {
        case "gallery":
            guard tail.isEmpty else { return nil }
            return .gallery
        case "telemetry", "dashboard":
            guard tail.isEmpty else { return nil }
            return .telemetry
        case "channels", "channel":
            if tail.isEmpty { return .channels }
            guard tail.count == 1 else { return nil }
            return .channel(tail[0])
        case "groups":
            return parseGroupRoute(tail)
        case "group":
            guard !tail.isEmpty else { return nil }
            return parseGroupRoute(tail)
        default:
            return nil
        }
    }

    private static func parseGroupRoute(_ tail: [String]) -> WorkshopRoute? {
        if tail.isEmpty { return WorkshopRoute(kind: .groups(groupId: nil, agentId: nil)) }
        let groupId = tail[0]
        if tail.count == 1 { return .group(groupId) }
        if tail.count == 3 && tail[1].lowercased() == "agent" {
            return .group(groupId, agentId: tail[2])
        }
        return nil
    }

    private static func decodeSegment(_ value: String) -> String {
        (value.removingPercentEncoding ?? value).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func format(_ kind: Kind) -> String {
        switch kind {
        case .gallery:
            return "gallery"
        case .telemetry:
            return "telemetry"
        case .channels(let channelId):
            return channelId.map { "channels/\($0)" } ?? "channels"
        case .groups(let groupId, let agentId):
            guard let groupId else { return "groups" }
            if let agentId { return "groups/\(groupId)/agent/\(agentId)" }
            return "groups/\(groupId)"
        }
    }
}
