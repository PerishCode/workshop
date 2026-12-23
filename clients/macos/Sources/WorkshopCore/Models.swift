import Foundation

public struct GroupSummary: Codable, Sendable, Identifiable {
    public let id: String
    public var title: String
    public var goal: String?
    public var status: String?
    public var parentId: String?
}

public struct AgentRecord: Codable, Sendable, Identifiable {
    public let id: String
    public var groupId: String
    public var name: String
    public var tags: [String]?
    public var harness: String?
    public var tier: String?
    public var model: String?
    public var branch: String?
    public var worktreePath: String?
    public var turnState: String?
    public let retiredAt: String?
    public var isRetired: Bool { retiredAt != nil }
}

public struct BoardPost: Codable, Sendable, Identifiable {
    public let id: String
    public var seq: Int64?
    public var groupId: String
    public var authorLabel: String?
    public var body: String
    public var mentions: [String]?
    public var createdAt: String?
}

public struct TurnRecord: Codable, Sendable, Identifiable {
    public let id: String
    public var groupId: String
    public var agentId: String?
    public var state: String?
    public var output: String?
    public var prompt: String?
}

public struct SchemaProperty: Codable, Sendable {
    public var type: String?
    public var title: String?
    public var enumValues: [String]?
    public var writeOnly: Bool?
    public var format: String?
    public var isSecret: Bool {
        writeOnly == true || format == "secret"
    }

    enum CodingKeys: String, CodingKey {
        case type
        case title
        case enumValues = "enum"
        case writeOnly
        case format
    }
}

public struct InteractionSchema: Codable, Sendable {
    public var type: String?
    public var properties: [String: SchemaProperty]?
    public var required: [String]?
}

public struct InteractionRecord: Codable, Sendable, Identifiable {
    public let id: String
    public var groupId: String?
    public var title: String?
    public var status: String?
    public var schema: InteractionSchema?
    public var payload: [String: JSONValue]?
}

public struct GroupDetail: Codable, Sendable {
    public var group: GroupSummary
    public var agents: [AgentRecord]
    public var posts: [BoardPost]
    public var turns: [TurnRecord]
}

public struct EventPayload: Codable, Sendable {
    public let type: String
    public let data: [String: JSONValue]
}

public struct EventEnvelope: Codable, Sendable {
    public let seq: Int64
    public let groupId: String?
    public let payload: EventPayload
}

public enum JSONValue: Codable, Sendable, Equatable {
    case string(String)
    case number(Double)
    case bool(Bool)
    case object([String: JSONValue])
    case array([JSONValue])
    case null

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() {
            self = .null
        } else if let value = try? container.decode(Bool.self) {
            self = .bool(value)
        } else if let value = try? container.decode(Double.self) {
            self = .number(value)
        } else if let value = try? container.decode(String.self) {
            self = .string(value)
        } else if let value = try? container.decode([String: JSONValue].self) {
            self = .object(value)
        } else {
            self = .array(try container.decode([JSONValue].self))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .string(let value):
            try container.encode(value)
        case .number(let value):
            try container.encode(value)
        case .bool(let value):
            try container.encode(value)
        case .object(let value):
            try container.encode(value)
        case .array(let value):
            try container.encode(value)
        case .null:
            try container.encodeNil()
        }
    }
}

public struct FeedbackAnchor: Codable, Sendable, Equatable, Identifiable {
    public var component: String
    public var scope: String
    public var id: String?
    public var meta: [String: String]
    public init(component: String, scope: String, id: String? = nil, meta: [String: String] = [:]) {
        self.component = component
        self.scope = scope
        self.id = id
        self.meta = meta
    }
}

public struct FeedbackRequest: Codable, Sendable {
    public var anchor: FeedbackAnchor
    public var comment: String
    public var targetAgentId: String?
}

public struct FeedbackResponse: Codable, Sendable {
    public var task: JSONValue?
    public var agentId: String?
    public var agentName: String?
    public var secretaryGroupId: String?
}

public struct DaemonHealth: Codable, Sendable {
    public var status: String?
    public var version: String?
}
