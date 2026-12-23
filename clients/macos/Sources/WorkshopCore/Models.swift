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
    public var repoRoot: String?
    public var worktreePath: String?
    public var cwd: String?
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

public struct MaterialSummary: Codable, Sendable, Equatable {
    public let id: String
    public var name: String?
    public var title: String?
    public var kind: String?
    public var bytes: Int?
    public var groupId: String?
    public var preview: String?

    public init(
        id: String,
        name: String? = nil,
        title: String? = nil,
        kind: String? = nil,
        bytes: Int? = nil,
        groupId: String? = nil,
        preview: String? = nil
    ) {
        self.id = id
        self.name = name
        self.title = title
        self.kind = kind
        self.bytes = bytes
        self.groupId = groupId
        self.preview = preview
    }

    public var displayName: String {
        if let name, !name.isEmpty { return name }
        if let title, !title.isEmpty { return title }
        return id
    }

    public var formattedSize: String? {
        guard let bytes else { return nil }
        if bytes < 1024 { return "\(max(0, bytes)) B" }
        if bytes < 1024 * 1024 {
            let value = Double(bytes) / 1024.0
            return bytes < 10240 ? String(format: "%.1f KB", value) : String(format: "%.0f KB", value)
        }
        return String(format: "%.1f MB", Double(bytes) / (1024.0 * 1024.0))
    }

    public var metadataText: String? {
        let parts = [kind, formattedSize].compactMap { $0 }.filter { !$0.isEmpty }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

public struct MaterialRecord: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public var groupId: String?
    public var name: String
    public var version: Int?
    public var kind: String
    public var content: String
    public var authorAgentId: String?
    public var createdAt: String?

    public init(
        id: String,
        groupId: String? = nil,
        name: String,
        version: Int? = nil,
        kind: String,
        content: String,
        authorAgentId: String? = nil,
        createdAt: String? = nil
    ) {
        self.id = id
        self.groupId = groupId
        self.name = name
        self.version = version
        self.kind = kind
        self.content = content
        self.authorAgentId = authorAgentId
        self.createdAt = createdAt
    }
}

public struct JumpTarget: Codable, Sendable, Equatable {
    public let groupId: String
    public let agentId: String

    public init(groupId: String, agentId: String) {
        self.groupId = groupId
        self.agentId = agentId
    }
}

public struct DeferResponse: Codable, Sendable {
    public let interaction: InteractionRecord
    public let jumpTarget: JumpTarget

    public init(interaction: InteractionRecord, jumpTarget: JumpTarget) {
        self.interaction = interaction
        self.jumpTarget = jumpTarget
    }
}

public struct InteractionRecord: Codable, Sendable, Identifiable {
    public let id: String
    public var groupId: String?
    public var sourceGroupId: String?
    public var title: String?
    public var status: String?
    public var facts: [String]?
    public var discuss: Bool?
    public var materialId: String?
    public var materialSummary: MaterialSummary?
    public var note: String?
    public var schema: InteractionSchema?
    public var payload: [String: JSONValue]?

    public init(
        id: String,
        groupId: String? = nil,
        sourceGroupId: String? = nil,
        title: String? = nil,
        status: String? = nil,
        facts: [String]? = nil,
        discuss: Bool? = nil,
        materialId: String? = nil,
        materialSummary: MaterialSummary? = nil,
        note: String? = nil,
        schema: InteractionSchema? = nil,
        payload: [String: JSONValue]? = nil
    ) {
        self.id = id
        self.groupId = groupId
        self.sourceGroupId = sourceGroupId
        self.title = title
        self.status = status
        self.facts = facts
        self.discuss = discuss
        self.materialId = materialId
        self.materialSummary = materialSummary
        self.note = note
        self.schema = schema
        self.payload = payload
    }

    public var isPending: Bool {
        status != "resolved" && status != "cancelled" && status != "deferred_to_session"
    }

    public var resolvedMaterialId: String? {
        materialId ?? materialSummary?.id
    }

    public var hasLongFacts: Bool {
        guard let facts else { return false }
        return facts.count > 3 || facts.contains { $0.count > 140 || $0.contains("\n") }
    }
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

public enum ComposerContext {
    public static func repoBasename(from raw: String?) -> String? {
        guard let raw else { return nil }
        let parts =
            raw
            .split(whereSeparator: { $0 == "/" || $0 == "\\" })
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        return parts.last
    }

    public static func scopeLabel(
        repoRoot: String? = nil,
        worktreePath: String? = nil,
        cwd: String? = nil,
        isSecretary: Bool = false
    ) -> String {
        if isSecretary {
            return "Global Secretary"
        }
        for candidate in [repoRoot, worktreePath, cwd] {
            if let name = repoBasename(from: candidate) {
                return name
            }
        }
        return "Global Secretary"
    }

    public static func placeholder(
        groupTitle: String?,
        agentName: String?,
        mode: String = "agent",
        isSteer: Bool = false
    ) -> String {
        let group = trimmed(groupTitle)
        let agent = trimmed(agentName)
        if mode == "board" {
            if let group { return "Message \(group)" }
            return "Post to board"
        }
        let target: String? =
            switch (group, agent) {
            case (let g?, let a?): "\(g) · \(a)"
            case (nil, let a?): a
            case (let g?, nil): g
            case (nil, nil): nil
            }
        if let target {
            return isSteer ? "Steer \(target)" : "Message \(target)"
        }
        return isSteer ? "Steer active turn" : "Prompt agent"
    }

    private static func trimmed(_ value: String?) -> String? {
        guard let value else { return nil }
        let clean = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return clean.isEmpty ? nil : clean
    }
}
