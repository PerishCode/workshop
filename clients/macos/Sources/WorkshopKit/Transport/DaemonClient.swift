import Foundation

public actor DaemonClient {
    public nonisolated let endpoint: DaemonEndpoint
    private let session: URLSession
    private let encoder: JSONEncoder = {
        let e = JSONEncoder()
        e.keyEncodingStrategy = .convertToSnakeCase
        return e
    }()
    private let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()

    public init(endpoint: DaemonEndpoint = DaemonEndpoint(), session: URLSession? = nil) {
        self.endpoint = endpoint
        self.session =
            session
            ?? URLSession(
                configuration: .ephemeral, delegate: DaemonTrustDelegate(caURL: endpoint.caURL), delegateQueue: nil)
    }

    private func requestData(
        _ path: String,
        query: [URLQueryItem] = [],
        method: String = "GET",
        body: Data? = nil
    ) async throws -> Data {
        let targetURL: URL
        if query.isEmpty {
            targetURL = endpoint.apiURL(path: path)
        } else {
            var components = URLComponents(url: endpoint.apiURL(path: path), resolvingAgainstBaseURL: false)
            components?.queryItems = query
            targetURL = components?.url ?? endpoint.apiURL(path: path)
        }
        var req = URLRequest(url: targetURL)
        req.httpMethod = method
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        let (data, response) = try await session.data(for: req)
        try Task.checkCancellation()
        guard (response as? HTTPURLResponse)?.statusCode ?? 500 < 300 else {
            throw URLError(.badServerResponse)
        }
        return data
    }

    private func request<T: Decodable>(
        _ path: String,
        query: [URLQueryItem] = [],
        method: String = "GET",
        body: Data? = nil
    ) async throws -> T {
        let data = try await requestData(path, query: query, method: method, body: body)
        let decoded = try decoder.decode(T.self, from: data)
        try Task.checkCancellation()
        return decoded
    }

    public func health() async throws -> DaemonHealth {
        try await request("/health")
    }

    public func listGroups() async throws -> [GroupRecord] {
        let v: GroupEnvelope = try await request("/groups", query: [URLQueryItem(name: "status", value: "all")])
        return v.groups
    }

    public func groupDetailData(id: String, full: Bool = false) async throws -> Data {
        var query = [
            URLQueryItem(name: "posts_limit", value: "50"),
            URLQueryItem(name: "turns_limit", value: "20"),
        ]
        query.append(URLQueryItem(name: full ? "full" : "slim", value: "true"))
        return try await requestData("/groups/\(encodeSegment(id))", query: query)
    }

    public func groupDetail(id: String, full: Bool = false) async throws -> GroupDetail {
        let data = try await groupDetailData(id: id, full: full)
        let decoded = try decoder.decode(GroupDetail.self, from: data)
        try Task.checkCancellation()
        return decoded
    }

    public func listGroupAgents(groupId: String, query: String = "", limit: Int = 20, before: String? = nil)
        async throws -> RetiredAgentsPage
    {
        var items = [
            URLQueryItem(name: "status", value: "retired"),
            URLQueryItem(name: "limit", value: String(limit)),
        ]
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty { items.append(URLQueryItem(name: "q", value: trimmed)) }
        if let before, !before.isEmpty { items.append(URLQueryItem(name: "before", value: before)) }
        return try await request("/groups/\(encodeSegment(groupId))/agents", query: items)
    }

    public func listInteractions() async throws -> [InteractionRecord] {
        let v: InteractionEnvelope = try await request("/interactions")
        return v.interactions
    }

    public func postBoard(groupId: String, body: String, mentions: [String] = [], wake: Bool = false) async throws
        -> PostRecord
    {
        let payload = try encoder.encode(PostRequest(body: body, mentions: mentions, wake: wake))
        let v: PostEnvelope = try await request(
            "/groups/\(encodeSegment(groupId))/posts", method: "POST", body: payload)
        return v.post
    }

    public func promptAgent(groupId: String, agentId: String, text: String, steer: Bool = false) async throws {
        let payload = try encoder.encode(PromptRequest(text: text, steer: steer))
        let path = "/groups/\(encodeSegment(groupId))/agents/\(encodeSegment(agentId))/prompt"
        let _: Accepted = try await request(path, method: "POST", body: payload)
    }

    public func resolveInteraction(
        id: String,
        payload: [String: JSONValue],
        note: String? = nil
    ) async throws -> InteractionRecord {
        let body = try encoder.encode(ResolveRequest(payload: payload, note: note))
        let v: InteractionEnvelopeSingle = try await request(
            "/interactions/\(encodeSegment(id))/resolve", method: "POST", body: body)
        return v.interaction
    }

    public func deferInteraction(id: String, note: String? = nil) async throws -> DeferResponse {
        let body = try encoder.encode(DeferRequest(note: note))
        return try await request("/interactions/\(encodeSegment(id))/defer", method: "POST", body: body)
    }

    public func fetchMaterial(id: String, interactionId: String? = nil) async throws -> MaterialRecord {
        let safeId = encodeSegment(id)
        let query = interactionId.map { [URLQueryItem(name: "interaction_id", value: $0)] } ?? []
        let v: MaterialEnvelope = try await request("/materials/\(safeId)", query: query)
        return v.material
    }

    public func sendFeedback(
        anchor: FeedbackAnchor,
        comment: String,
        targetAgentId: String? = nil
    ) async throws -> FeedbackResponse {
        let body = try encoder.encode(
            FeedbackRequest(anchor: anchor, comment: comment, targetAgentId: targetAgentId))
        return try await request("/secretary/feedback", method: "POST", body: body)
    }

    public func listChannels() async throws -> [ChannelRecord] {
        let v: ChannelListEnvelope = try await request("/channels")
        return v.channels
    }

    public func fetchChannelOverview(window: String = "24h") async throws -> ChannelOverviewRecord {
        try await request("/channels/overview", query: [URLQueryItem(name: "window", value: window)])
    }

    public func listChannelThreads(
        channelId: String,
        chatId: String? = nil,
        q: String? = nil,
        tag: String? = nil,
        chatType: String? = nil,
        limit: Int = 50,
        cursor: String? = nil
    ) async throws -> ChannelThreadsPage {
        var items = [URLQueryItem(name: "limit", value: String(limit))]
        if let chatId, !chatId.isEmpty { items.append(URLQueryItem(name: "chat_id", value: chatId)) }
        if let chatType, !chatType.isEmpty { items.append(URLQueryItem(name: "chat_type", value: chatType)) }
        if let cleanQ = ChannelTimelineHelper.trimmed(q) { items.append(URLQueryItem(name: "q", value: cleanQ)) }
        if let rawTag = tag {
            let cleanTag = ChannelTimelineHelper.normalizeTag(rawTag)
            if !cleanTag.isEmpty { items.append(URLQueryItem(name: "tag", value: cleanTag)) }
        }
        if let cursor, !cursor.isEmpty { items.append(URLQueryItem(name: "cursor", value: cursor)) }
        return try await request("/channels/\(encodeSegment(channelId))/threads", query: items)
    }

    public func setThreadTags(
        channelId: String,
        chatId: String,
        tags: [String]
    ) async throws -> ChannelThreadTagsResponse {
        let body = try encoder.encode(ThreadTagsRequest(tags: tags))
        let path = "/channels/\(encodeSegment(channelId))/threads/\(encodeSegment(chatId))/tags"
        return try await request(path, method: "PATCH", body: body)
    }

    public func updateThreadProfile(
        channelId: String,
        chatId: String,
        payload: ChatProfileUpdatePayload
    ) async throws -> ChatProfileSummary {
        let path = "/channels/\(encodeSegment(channelId))/threads/\(encodeSegment(chatId))/profile"
        let response: ChatProfileResponse = try await request(path, method: "PATCH", body: try encoder.encode(payload))
        return response.chatProfile
    }

    public func upsertPerson(payload: PersonUpsertPayload) async throws -> PersonProfileSummary {
        let raw =
            [payload.handle, payload.feishuOpenId, payload.feishuP2pChatId, payload.name]
            .compactMap { ChannelTimelineHelper.trimmed($0) }
            .first ?? "contact"
        let path = "/people/\(encodeSegment(raw))"
        return try await request(path, method: "PUT", body: try encoder.encode(payload))
    }

    public func getChannelThread(
        channelId: String,
        chatId: String,
        threadId: String? = nil,
        limit: Int = 40,
        cursor: String? = nil,
        before: String? = nil,
        after: String? = nil,
        order: String? = "asc",
        includeEphemeral: Bool = false
    ) async throws -> ChannelTimelinePage {
        var items = [
            URLQueryItem(name: "limit", value: String(limit)),
            URLQueryItem(name: "include_ephemeral", value: includeEphemeral ? "true" : "false"),
        ]
        if let threadId, !threadId.isEmpty { items.append(URLQueryItem(name: "thread_id", value: threadId)) }
        if let cursor, !cursor.isEmpty { items.append(URLQueryItem(name: "cursor", value: cursor)) }
        if let before, !before.isEmpty { items.append(URLQueryItem(name: "before", value: before)) }
        if let after, !after.isEmpty { items.append(URLQueryItem(name: "after", value: after)) }
        if let order, !order.isEmpty { items.append(URLQueryItem(name: "order", value: order)) }
        let path = "/channels/\(encodeSegment(channelId))/threads/\(encodeSegment(chatId))"
        return try await request(path, query: items)
    }

    public func listChannelRules(channelId: String) async throws -> [ChannelRuleRecord] {
        let v: ChannelRulesEnvelope = try await request("/channels/\(encodeSegment(channelId))/rules")
        return v.rules
    }

    public func createMuteRule(channelId: String, chatId: String) async throws -> ChannelRuleRecord {
        let body = MuteRuleRequest(
            priority: 1,
            enabled: true,
            chatId: chatId,
            action: ChannelRuleAction(type: "drop_silent"),
            cooldownSecs: 0
        )
        let v: ChannelRuleEnvelope = try await request(
            "/channels/\(encodeSegment(channelId))/rules",
            method: "POST",
            body: try encoder.encode(body)
        )
        return v.rule
    }

    public func deleteChannelRule(channelId: String, ruleId: String) async throws {
        let _: DeleteRuleResponse = try await request(
            "/channels/\(encodeSegment(channelId))/rules/\(encodeSegment(ruleId))",
            method: "DELETE"
        )
    }

    public func pauseChannel(id: String) async throws -> ChannelRecord {
        let v: ChannelEnvelope = try await request("/channels/\(encodeSegment(id))/pause", method: "POST")
        return v.channel
    }

    public func resumeChannel(id: String, mode: String? = nil) async throws -> ChannelRecord {
        let body = try mode.map { try encoder.encode(ResumeChannelRequest(mode: $0)) }
        let v: ChannelEnvelope = try await request(
            "/channels/\(encodeSegment(id))/resume",
            method: "POST",
            body: body
        )
        return v.channel
    }

    public func fetchDashboard(window: TelemetryWindow = .hours6, groupId: String? = nil) async throws
        -> DashboardRecord
    {
        var items = [URLQueryItem(name: "window", value: window.rawValue)]
        if let groupId, !groupId.isEmpty { items.append(URLQueryItem(name: "group_id", value: groupId)) }
        let v: DashboardEnvelope = try await request("/dashboard", query: items)
        return v.dashboard
    }

    public func fetchQuota() async throws -> QuotaResponseRecord {
        try await request("/quota")
    }

    public func fetchQuotaSnapshots(limit: Int = 12, since: String? = nil) async throws -> QuotaHistoryResponseRecord {
        var items = [URLQueryItem(name: "limit", value: String(limit))]
        if let since, !since.isEmpty { items.append(URLQueryItem(name: "since", value: since)) }
        return try await request("/quota/snapshots", query: items)
    }

    private func encodeSegment(_ raw: String) -> String {
        var allowed = CharacterSet.urlPathAllowed
        allowed.remove(charactersIn: "/?#")
        return raw.addingPercentEncoding(withAllowedCharacters: allowed) ?? raw
    }
}

private struct GroupEnvelope: Codable { let groups: [GroupRecord] }
private struct InteractionEnvelope: Codable { let interactions: [InteractionRecord] }
private struct InteractionEnvelopeSingle: Codable { let interaction: InteractionRecord }
private struct PostEnvelope: Codable { let post: PostRecord }
private struct PostRequest: Codable {
    let body: String
    let mentions: [String]
    let wake: Bool
}
private struct PromptRequest: Codable {
    let text: String
    let steer: Bool
}
private struct ResolveRequest: Codable {
    let payload: [String: JSONValue]
    let note: String?
}
private struct DeferRequest: Codable { let note: String? }
private struct MaterialEnvelope: Codable { let material: MaterialRecord }
private struct Accepted: Codable { let accepted: Bool }
private struct ChannelListEnvelope: Codable { let channels: [ChannelRecord] }
private struct ChannelEnvelope: Codable { let channel: ChannelRecord }
private struct ChannelRulesEnvelope: Codable { let rules: [ChannelRuleRecord] }
private struct ChannelRuleEnvelope: Codable { let rule: ChannelRuleRecord }
private struct DeleteRuleResponse: Codable { let deleted: Bool }
private struct ResumeChannelRequest: Codable { let mode: String }
private struct MuteRuleRequest: Codable {
    let priority: Int
    let enabled: Bool
    let chatId: String
    let action: ChannelRuleAction
    let cooldownSecs: Int
}
private struct ThreadTagsRequest: Codable {
    let tags: [String]
}

public struct ChatProfileUpdatePayload: Codable, Sendable, Equatable {
    public var kind: ChatKind?
    public var purpose: String?
    public var tags: [String]
    public var linkedGroupId: String?
    public var trust: ProfileTrust
    public init(
        kind: ChatKind? = nil, purpose: String? = nil, tags: [String] = [], linkedGroupId: String? = nil,
        trust: ProfileTrust = .verified
    ) {
        self.kind = kind
        self.purpose = purpose
        self.tags = tags
        self.linkedGroupId = linkedGroupId
        self.trust = trust
    }
}

public struct PersonUpsertPayload: Codable, Sendable, Equatable {
    public var handle: String?
    public var name: String
    public var nickname: String?
    public var clearNickname: Bool?
    public var pronoun: String?
    public var role: String?
    public var domains: [String]
    public var collaborationScope: String?
    public var feishuOpenId: String?
    public var feishuP2pChatId: String?
    public var trust: ProfileTrust
    public init(
        handle: String? = nil, name: String, nickname: String? = nil, clearNickname: Bool? = nil,
        pronoun: String? = nil, role: String? = nil, domains: [String] = [], collaborationScope: String? = nil,
        feishuOpenId: String? = nil, feishuP2pChatId: String? = nil, trust: ProfileTrust = .verified
    ) {
        self.handle = handle
        self.name = name
        self.nickname = nickname
        self.clearNickname = clearNickname
        self.pronoun = pronoun
        self.role = role
        self.domains = domains
        self.collaborationScope = collaborationScope
        self.feishuOpenId = feishuOpenId
        self.feishuP2pChatId = feishuP2pChatId
        self.trust = trust
    }
}

private struct ChatProfileResponse: Codable { let chatProfile: ChatProfileSummary }
private struct DashboardEnvelope: Codable { let dashboard: DashboardRecord }
