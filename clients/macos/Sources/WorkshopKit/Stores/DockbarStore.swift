import Foundation
import Observation

@Observable @MainActor
public final class DockbarStore {
    public var interactions: [InteractionRecord] = []
    public var previewMaterial: MaterialPreviewState?
    public var feedbackStatus: String?
    public var activeFeedbackAnchor: FeedbackAnchor?
    public var lastError: String?

    public var onJump: ((JumpTarget) -> Void)?

    public var pendingInteractions: [InteractionRecord] {
        interactions.filter(\.isPending)
    }

    private let client: DaemonClient

    public init(client: DaemonClient) {
        self.client = client
    }

    public func loadInteractions() async {
        do {
            let next = try await client.listInteractions().filter(\.isPending)
            if interactions.map(\.id) != next.map(\.id) || interactions.map(\.status) != next.map(\.status) {
                interactions = next
            }
            if lastError != nil { lastError = nil }
        } catch {
            if error is CancellationError || (error as? URLError)?.code == .cancelled { return }
            lastError = error.localizedDescription
        }
    }

    @discardableResult
    public func deferInteraction(_ id: String, note: String? = nil) async -> JumpTarget? {
        do {
            let result = try await client.deferInteraction(id: id, note: note)
            interactions.removeAll { $0.id == id }
            lastError = nil
            onJump?(result.jumpTarget)
            return result.jumpTarget
        } catch {
            lastError = error.localizedDescription
            return nil
        }
    }

    public func resolveInteraction(
        _ id: String,
        decision: String,
        payload: [String: JSONValue] = [:],
        note: String? = nil
    ) async {
        interactions.removeAll { $0.id == id }
        var merged = payload
        if !decision.isEmpty && merged["decision"] == nil {
            merged["decision"] = .string(decision)
        }
        do {
            _ = try await client.resolveInteraction(id: id, payload: merged, note: note)
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func openMaterial(id: String, interactionId: String) async {
        previewMaterial = MaterialPreviewState(materialId: id, interactionId: interactionId, isLoading: true)
        do {
            let material = try await client.fetchMaterial(id: id, interactionId: interactionId)
            previewMaterial = MaterialPreviewState(
                materialId: id,
                interactionId: interactionId,
                material: material,
                isLoading: false
            )
        } catch {
            previewMaterial = MaterialPreviewState(
                materialId: id,
                interactionId: interactionId,
                isLoading: false,
                error: error.localizedDescription
            )
        }
    }

    public func closeMaterial() {
        previewMaterial = nil
    }

    public func sendFeedback(anchor: FeedbackAnchor, comment: String, targetAgentId: String? = nil) async {
        do {
            _ = try await client.sendFeedback(anchor: anchor, comment: comment, targetAgentId: targetAgentId)
            feedbackStatus = "Sent"
        } catch {
            feedbackStatus = error.localizedDescription
        }
    }

    public func applyInteraction(_ interaction: InteractionRecord) {
        guard let index = interactions.firstIndex(where: { $0.id == interaction.id }) else {
            if interaction.isPending { interactions.append(interaction) }
            return
        }
        if !interaction.isPending {
            interactions.remove(at: index)
            return
        }
        if interactions[index].status != interaction.status || interactions[index].title != interaction.title {
            interactions[index] = interaction
        }
    }
}
