import Foundation

public actor DaemonClient {
    public let endpoint: DaemonEndpoint
    private let session: URLSession
    private let encoder = JSONEncoder()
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
    private func request<T: Decodable>(
        _ path: String,
        query: [URLQueryItem] = [],
        method: String = "GET",
        body: Data? = nil
    ) async throws -> T {
        let targetURL: URL
        if query.isEmpty {
            targetURL = endpoint.apiURL(path: path)
        } else {
            var components = URLComponents(url: endpoint.apiURL(path: path), resolvingAgainstBaseURL: false)
            components?.queryItems = query
            targetURL = components?.url ?? endpoint.apiURL(path: path)
        }
        var r = URLRequest(url: targetURL)
        r.httpMethod = method
        if let body {
            r.httpBody = body
            r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        let (data, response) = try await session.data(for: r)
        try Task.checkCancellation()
        guard (response as? HTTPURLResponse)?.statusCode ?? 500 < 300 else { throw URLError(.badServerResponse) }
        let decoded = try decoder.decode(T.self, from: data)
        try Task.checkCancellation()
        return decoded
    }
    public func health() async throws -> DaemonHealth { try await request("/health") }
    public func listGroups() async throws -> [GroupSummary] {
        let v: GroupEnvelope = try await request("/groups", query: [URLQueryItem(name: "status", value: "all")])
        return v.groups
    }
    public func groupDetail(id: String, full: Bool = false) async throws -> GroupDetail {
        var query = [
            URLQueryItem(name: "posts_limit", value: "50"),
            URLQueryItem(name: "turns_limit", value: "20"),
        ]
        if full {
            query.append(URLQueryItem(name: "full", value: "true"))
        } else {
            query.append(URLQueryItem(name: "slim", value: "true"))
        }
        return try await request("/groups/\(encodeSegment(id))", query: query)
    }
    public func listInteractions() async throws -> [InteractionRecord] {
        let v: InteractionEnvelope = try await request("/interactions")
        return v.interactions
    }
    public func postBoard(groupId: String, body: String, mentions: [String] = [], wake: Bool = false) async throws
        -> BoardPost
    {
        let b = try encoder.encode(PostRequest(body: body, mentions: mentions, wake: wake))
        let v: PostEnvelope = try await request("/groups/\(groupId)/posts", method: "POST", body: b)
        return v.post
    }
    public func promptAgent(groupId: String, agentId: String, text: String, steer: Bool = false) async throws {
        let b = try encoder.encode(PromptRequest(text: text, steer: steer))
        let _: Accepted = try await request("/groups/\(groupId)/agents/\(agentId)/prompt", method: "POST", body: b)
    }
    public func resolveInteraction(id: String, payload: [String: JSONValue], note: String? = nil) async throws
        -> InteractionRecord
    {
        let b = try encoder.encode(ResolveRequest(payload: payload, note: note))
        let v: InteractionEnvelopeSingle = try await request("/interactions/\(id)/resolve", method: "POST", body: b)
        return v.interaction
    }
    public func deferInteraction(id: String, note: String? = nil) async throws -> DeferResponse {
        let b = try encoder.encode(DeferRequest(note: note))
        return try await request("/interactions/\(id)/defer", method: "POST", body: b)
    }
    public func fetchMaterial(id: String, interactionId: String? = nil) async throws -> MaterialRecord {
        let safeId = encodeSegment(id)
        let query = interactionId.map { [URLQueryItem(name: "interaction_id", value: $0)] } ?? []
        let v: MaterialEnvelope = try await request("/materials/\(safeId)", query: query)
        return v.material
    }
    public func sendFeedback(anchor: FeedbackAnchor, comment: String, targetAgentId: String? = nil) async throws
        -> FeedbackResponse
    {
        let b = try encoder.encode(
            FeedbackRequest(anchor: anchor, comment: comment, targetAgentId: targetAgentId))
        return try await request("/secretary/feedback", method: "POST", body: b)
    }
    public func listChannels() async throws -> [ChannelRecord] {
        let v: ChannelListEnvelope = try await request("/channels")
        return v.channels
    }
    public func listChannelThreads(
        channelId: String,
        chatId: String? = nil,
        limit: Int = 50,
        cursor: String? = nil
    ) async throws -> ChannelThreadsResponse {
        var items = [URLQueryItem(name: "limit", value: String(limit))]
        if let chatId, !chatId.isEmpty { items.append(URLQueryItem(name: "chat_id", value: chatId)) }
        if let cursor, !cursor.isEmpty { items.append(URLQueryItem(name: "cursor", value: cursor)) }
        return try await request("/channels/\(encodeSegment(channelId))/threads", query: items)
    }
    public func getChannelThread(
        channelId: String,
        chatId: String,
        threadId: String? = nil,
        limit: Int = 100,
        cursor: String? = nil,
        order: String? = "asc",
        includeEphemeral: Bool = false
    ) async throws -> ChannelThreadDetailResponse {
        var items = [
            URLQueryItem(name: "limit", value: String(limit)),
            URLQueryItem(name: "include_ephemeral", value: includeEphemeral ? "true" : "false"),
        ]
        if let threadId, !threadId.isEmpty { items.append(URLQueryItem(name: "thread_id", value: threadId)) }
        if let cursor, !cursor.isEmpty { items.append(URLQueryItem(name: "cursor", value: cursor)) }
        if let order, !order.isEmpty { items.append(URLQueryItem(name: "order", value: order)) }
        let path = "/channels/\(encodeSegment(channelId))/threads/\(encodeSegment(chatId))"
        return try await request(path, query: items)
    }
    public func listChannelRules(channelId: String) async throws -> [ChannelRule] {
        let v: ChannelRulesEnvelope = try await request("/channels/\(encodeSegment(channelId))/rules")
        return v.rules
    }
    public func createMuteRule(channelId: String, chatId: String) async throws -> ChannelRule {
        let body = MuteRuleRequest(
            priority: 1,
            enabled: true,
            chatId: chatId,
            action: ChannelRuleAction(type: "drop_silent"),
            cooldownSecs: 0
        )
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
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
    private func encodeSegment(_ raw: String) -> String {
        var allowed = CharacterSet.urlPathAllowed
        allowed.remove(charactersIn: "/?#")
        return raw.addingPercentEncoding(withAllowedCharacters: allowed) ?? raw
    }
}
private struct GroupEnvelope: Codable { let groups: [GroupSummary] }
private struct InteractionEnvelope: Codable { let interactions: [InteractionRecord] }
private struct InteractionEnvelopeSingle: Codable { let interaction: InteractionRecord }
private struct PostEnvelope: Codable { let post: BoardPost }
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
private struct ChannelRulesEnvelope: Codable { let rules: [ChannelRule] }
private struct ChannelRuleEnvelope: Codable { let rule: ChannelRule }
private struct DeleteRuleResponse: Codable { let deleted: Bool }
private struct ResumeChannelRequest: Codable { let mode: String }
private struct MuteRuleRequest: Codable {
    let priority: Int
    let enabled: Bool
    let chatId: String
    let action: ChannelRuleAction
    let cooldownSecs: Int
}
