import Foundation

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

public struct MaterialPreviewState: Sendable, Equatable, Identifiable {
    public var id: String { "\(interactionId):\(materialId)" }
    public let materialId: String
    public let interactionId: String
    public var material: MaterialRecord?
    public var isLoading: Bool
    public var error: String?

    public init(
        materialId: String,
        interactionId: String,
        material: MaterialRecord? = nil,
        isLoading: Bool = false,
        error: String? = nil
    ) {
        self.materialId = materialId
        self.interactionId = interactionId
        self.material = material
        self.isLoading = isLoading
        self.error = error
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

    public init(anchor: FeedbackAnchor, comment: String, targetAgentId: String? = nil) {
        self.anchor = anchor
        self.comment = comment
        self.targetAgentId = targetAgentId
    }
}

public struct FeedbackResponse: Codable, Sendable {
    public var task: JSONValue?
    public var agentId: String?
    public var agentName: String?
    public var secretaryGroupId: String?
}
