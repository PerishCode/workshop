import Foundation

public actor DaemonClient {
    public let endpoint: DaemonEndpoint
    private let session: URLSession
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
    private func request<T: Decodable>(_ path: String, method: String = "GET", body: Data? = nil) async throws -> T {
        var r = URLRequest(url: endpoint.apiURL(path: path))
        r.httpMethod = method
        r.httpBody = body
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let (data, response) = try await session.data(for: r)
        guard (response as? HTTPURLResponse)?.statusCode ?? 500 < 300 else { throw URLError(.badServerResponse) }
        return try decoder.decode(T.self, from: data)
    }
    public func health() async throws -> DaemonHealth { try await request("/health") }
    public func listGroups() async throws -> [GroupSummary] {
        let v: GroupEnvelope = try await request("/groups?status=all")
        return v.groups
    }
    public func groupDetail(id: String) async throws -> GroupDetail { try await request("/groups/\(id)?slim=true") }
    public func listInteractions() async throws -> [InteractionRecord] {
        let v: InteractionEnvelope = try await request("/interactions")
        return v.interactions
    }
    public func postBoard(groupId: String, body: String, mentions: [String] = [], wake: Bool = false) async throws
        -> BoardPost
    {
        let b = try JSONEncoder().encode(PostRequest(body: body, mentions: mentions, wake: wake))
        let v: PostEnvelope = try await request("/groups/\(groupId)/posts", method: "POST", body: b)
        return v.post
    }
    public func promptAgent(groupId: String, agentId: String, text: String, steer: Bool = false) async throws {
        let b = try JSONEncoder().encode(PromptRequest(text: text, steer: steer))
        let _: Accepted = try await request("/groups/\(groupId)/agents/\(agentId)/prompt", method: "POST", body: b)
    }
    public func resolveInteraction(id: String, payload: [String: JSONValue], note: String? = nil) async throws
        -> InteractionRecord
    {
        let b = try JSONEncoder().encode(ResolveRequest(payload: payload, note: note))
        let v: InteractionEnvelopeSingle = try await request("/interactions/\(id)/resolve", method: "POST", body: b)
        return v.interaction
    }
    public func deferInteraction(id: String, note: String? = nil) async throws -> DeferResponse {
        let b = try JSONEncoder().encode(DeferRequest(note: note))
        return try await request("/interactions/\(id)/defer", method: "POST", body: b)
    }
    public func fetchMaterial(id: String, interactionId: String? = nil) async throws -> MaterialRecord {
        let safeId = id.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? id
        let path: String
        if let interactionId,
            let encoded = interactionId.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed)
        {
            path = "/materials/\(safeId)?interaction_id=\(encoded)"
        } else {
            path = "/materials/\(safeId)"
        }
        let v: MaterialEnvelope = try await request(path)
        return v.material
    }
    public func sendFeedback(anchor: FeedbackAnchor, comment: String, targetAgentId: String? = nil) async throws
        -> FeedbackResponse
    {
        let b = try JSONEncoder().encode(
            FeedbackRequest(anchor: anchor, comment: comment, targetAgentId: targetAgentId))
        return try await request("/secretary/feedback", method: "POST", body: b)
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
