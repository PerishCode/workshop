import Foundation

public struct GroupRecord: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public var title: String
    public var goal: String?
    public var status: String?
    public var parentId: String?
    public var leaderAgentId: String?

    public init(
        id: String,
        title: String,
        goal: String? = nil,
        status: String? = nil,
        parentId: String? = nil, leaderAgentId: String? = nil
    ) {
        self.id = id
        self.title = title
        self.goal = goal
        self.status = status
        self.parentId = parentId
        self.leaderAgentId = leaderAgentId
    }
}

public typealias GroupSummary = GroupRecord

public struct AgentRecord: Codable, Sendable, Identifiable, Equatable {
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
    public var createdAt: String?
    public var updatedAt: String?
    public var completedAt: String?
    public let retiredAt: String?
    public var isRetired: Bool { retiredAt != nil }

    public init(
        id: String,
        groupId: String,
        name: String,
        tags: [String]? = nil,
        harness: String? = nil,
        tier: String? = nil,
        model: String? = nil,
        branch: String? = nil,
        repoRoot: String? = nil,
        worktreePath: String? = nil,
        cwd: String? = nil,
        turnState: String? = nil,
        retiredAt: String? = nil,
        createdAt: String? = nil,
        updatedAt: String? = nil,
        completedAt: String? = nil
    ) {
        self.id = id
        self.groupId = groupId
        self.name = name
        self.tags = tags
        self.harness = harness
        self.tier = tier
        self.model = model
        self.branch = branch
        self.repoRoot = repoRoot
        self.worktreePath = worktreePath
        self.cwd = cwd
        self.turnState = turnState
        self.retiredAt = retiredAt
        self.createdAt = createdAt
        self.updatedAt = updatedAt
        self.completedAt = completedAt
    }
}

public struct PostRecord: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public var seq: Int64?
    public var groupId: String
    public var authorLabel: String?
    public var body: String
    public var mentions: [String]?
    public var createdAt: String?

    public init(
        id: String,
        seq: Int64? = nil,
        groupId: String,
        authorLabel: String? = nil,
        body: String,
        mentions: [String]? = nil,
        createdAt: String? = nil
    ) {
        self.id = id
        self.seq = seq
        self.groupId = groupId
        self.authorLabel = authorLabel
        self.body = body
        self.mentions = mentions
        self.createdAt = createdAt
    }
}

public typealias BoardPost = PostRecord

public struct TaskRecord: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public var groupId: String
    public var agentId: String?
    public var assigneeAgentId: String?
    public var state: String?
    public var status: String?
    public var title: String?
    public var kind: String?
    public var output: String?
    public var prompt: String?
    public var createdAt: String?
    public var startedAt: String?
    public var submittedAt: String?
    public var settledAt: String?
    public var endedAt: String?
    public var updatedAt: String?

    public init(
        id: String,
        groupId: String,
        agentId: String? = nil,
        state: String? = nil,
        title: String? = nil,
        kind: String? = nil,
        output: String? = nil,
        prompt: String? = nil,
        updatedAt: String? = nil,
        assigneeAgentId: String? = nil,
        status: String? = nil,
        createdAt: String? = nil,
        startedAt: String? = nil,
        submittedAt: String? = nil,
        settledAt: String? = nil,
        endedAt: String? = nil
    ) {
        self.id = id
        self.groupId = groupId
        self.agentId = agentId
        self.assigneeAgentId = assigneeAgentId
        self.state = state
        self.status = status
        self.title = title
        self.kind = kind
        self.output = output
        self.prompt = prompt
        self.createdAt = createdAt
        self.startedAt = startedAt
        self.submittedAt = submittedAt
        self.settledAt = settledAt
        self.endedAt = endedAt
        self.updatedAt = updatedAt
    }
}

public typealias TurnRecord = TaskRecord

public struct GroupDetail: Codable, Sendable, Equatable {
    public var group: GroupRecord
    public var agents: [AgentRecord]
    public var posts: [PostRecord]
    public var turns: [TaskRecord]
    public var tasks: [TaskRecord]
    public var retiredAgentCount: Int?

    public init(
        group: GroupRecord,
        agents: [AgentRecord] = [],
        posts: [PostRecord] = [],
        turns: [TaskRecord] = [],
        tasks: [TaskRecord] = [],
        retiredAgentCount: Int? = nil
    ) {
        self.group = group
        self.agents = agents
        self.posts = posts
        self.turns = turns
        self.tasks = tasks
        self.retiredAgentCount = retiredAgentCount
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        group = try container.decode(GroupRecord.self, forKey: .group)
        agents = try container.decodeIfPresent([AgentRecord].self, forKey: .agents) ?? []
        posts = try container.decodeIfPresent([PostRecord].self, forKey: .posts) ?? []
        turns = try container.decodeIfPresent([TaskRecord].self, forKey: .turns) ?? []
        tasks = try container.decodeIfPresent([TaskRecord].self, forKey: .tasks) ?? []
        retiredAgentCount = try container.decodeIfPresent(Int.self, forKey: .retiredAgentCount)
    }
}

public struct RetiredAgentsPage: Codable, Sendable, Equatable {
    public var agents: [AgentRecord]
    public var retiredCount: Int?
    public var total: Int?
    public var hasMore: Bool?
    public var nextCursor: String?
    public var prevCursor: String?

    public init(
        agents: [AgentRecord] = [],
        retiredCount: Int? = nil,
        total: Int? = nil,
        hasMore: Bool? = nil,
        nextCursor: String? = nil,
        prevCursor: String? = nil
    ) {
        self.agents = agents
        self.retiredCount = retiredCount
        self.total = total
        self.hasMore = hasMore
        self.nextCursor = nextCursor
        self.prevCursor = prevCursor
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        agents = try container.decodeIfPresent([AgentRecord].self, forKey: .agents) ?? []
        retiredCount = try container.decodeIfPresent(Int.self, forKey: .retiredCount)
        total = try container.decodeIfPresent(Int.self, forKey: .total)
        hasMore = try container.decodeIfPresent(Bool.self, forKey: .hasMore)
        nextCursor = try container.decodeIfPresent(String.self, forKey: .nextCursor)
        prevCursor = try container.decodeIfPresent(String.self, forKey: .prevCursor)
    }
}

public struct EventPayload: Codable, Sendable {
    public let type: String
    public let data: [String: JSONValue]

    public init(type: String, data: [String: JSONValue]) {
        self.type = type
        self.data = data
    }
}

public struct EventEnvelope: Codable, Sendable {
    public let seq: Int64
    public let groupId: String?
    public let payload: EventPayload

    public init(seq: Int64, groupId: String? = nil, payload: EventPayload) {
        self.seq = seq
        self.groupId = groupId
        self.payload = payload
    }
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

public struct DaemonHealth: Codable, Sendable, Equatable {
    public var status: String?
    public var version: String?
    public var bootId: String?
    public var eventSeq: Int64?

    public init(status: String? = nil, version: String? = nil, bootId: String? = nil, eventSeq: Int64? = nil) {
        self.status = status
        self.version = version
        self.bootId = bootId
        self.eventSeq = eventSeq
    }
}
