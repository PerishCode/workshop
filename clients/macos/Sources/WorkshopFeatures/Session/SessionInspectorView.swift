import SwiftUI
import WorkshopKit
import WorkshopUI

public struct SessionInspectorView: View {
    @Environment(WorkshopContainer.self) private var container

    public init() {}

    public var body: some View {
        Form {
            groupSection
            if let agent = selectedAgent {
                agentSection(agent)
            }
            if !container.session.tasks.isEmpty {
                tasksSection
            }
            if let error = container.session.lastError {
                Text(error).font(.caption).foregroundStyle(.red)
            }
        }
        .padding(WorkshopTokens.Spacing.sm)
        .uiAnchor(id: "inspector.root", role: "inspector", label: "Inspector")
    }

    private var selectedAgent: AgentRecord? {
        guard let id = container.session.selectedAgentId else { return nil }
        return container.session.agents.first { $0.id == id }
    }

    @ViewBuilder
    private var groupSection: some View {
        if let group = container.session.activeGroup {
            Section("Group") {
                LabeledContent("Title", value: group.title)
                LabeledContent("Status", value: group.status ?? "active")
                if let goal = group.goal, !goal.isEmpty { LabeledContent("Goal", value: goal) }
            }
        } else {
            Section("Group") {
                Text("No group selected").foregroundStyle(.secondary)
            }
        }
    }

    private func agentSection(_ agent: AgentRecord) -> some View {
        Section("Agent") {
            LabeledContent("Name", value: agent.name)
            LabeledContent("Harness", value: agent.harness ?? "unknown")
            LabeledContent("Model", value: agent.model ?? "unknown")
            LabeledContent("Tier", value: agent.tier ?? "standard")
            LabeledContent("Branch", value: agent.branch ?? "none")
            LabeledContent("State", value: agent.turnState ?? "idle")
        }
    }

    private var tasksSection: some View {
        Section("Tasks") {
            ForEach(container.session.tasks) { taskRow($0) }
        }
    }

    private func taskRow(_ task: TaskRecord) -> some View {
        HStack {
            Text(task.title ?? task.id).lineLimit(1)
            Spacer()
            CompactBadge(task.state ?? "open", tone: .neutral)
        }
    }
}
