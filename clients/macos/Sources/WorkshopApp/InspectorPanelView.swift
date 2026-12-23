import SwiftUI
import WorkshopCore

struct InspectorPanelView: View {
    @EnvironmentObject private var store: WorkbenchStore

    var body: some View {
        Form {
            if let group = store.detail?.group {
                LabeledContent("Title", value: group.title)
                LabeledContent("Status", value: group.status ?? "unknown")
                LabeledContent("Goal", value: group.goal ?? "")
                Button("Send Feedback", action: { feedback(group) })
            }
            if let agent = store.detail?.agents.first(where: { $0.id == store.selectedAgentId }) { agentFields(agent) }
            if let error = store.lastError { Text(error).foregroundStyle(.red) }
            if let status = store.feedbackStatus { Text(status).foregroundStyle(.secondary) }
        }.padding().workshopAnchor(component: "inspector.root", scope: "inspector", role: "inspector")
    }

    private func feedback(_ group: GroupSummary) {
        store.activeFeedbackAnchor = FeedbackAnchor(
            component: "Group", scope: "group", id: group.id, meta: ["title": group.title])
    }

    private func agentFields(_ agent: AgentRecord) -> some View {
        Group {
            LabeledContent("Name", value: agent.name)
            LabeledContent("Harness", value: agent.harness ?? "unknown")
            LabeledContent("Model", value: agent.model ?? "unknown")
            LabeledContent("Tier", value: agent.tier ?? "unknown")
            LabeledContent("Branch", value: agent.branch ?? "unknown")
            LabeledContent("Worktree", value: agent.worktreePath ?? "unknown")
            LabeledContent("State", value: agent.turnState ?? "unknown")
            Button("Send Agent Feedback", action: { agentFeedback(agent) })
        }
    }

    private func agentFeedback(_ agent: AgentRecord) {
        store.activeFeedbackAnchor = FeedbackAnchor(
            component: "Agent", scope: "session", id: agent.id, meta: ["name": agent.name])
    }
}
