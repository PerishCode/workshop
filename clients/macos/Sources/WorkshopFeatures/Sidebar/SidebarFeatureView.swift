import SwiftUI
import WorkshopKit
import WorkshopUI

public struct SidebarFeatureView: View {
    @Environment(WorkshopContainer.self) private var container

    public init() {}

    public var body: some View {
        List(selection: groupSelection) {
            ForEach(Array(container.sidebar.groups.enumerated()), id: \.element.id) { index, group in
                groupSection(group, shortcut: index < 9 ? index + 1 : nil)
            }
        }
        .listStyle(.sidebar)
        .navigationTitle("Groups")
        .overlay {
            if container.sidebar.groups.isEmpty {
                EmptyStateView(title: container.sidebar.isLoading ? "Loading groups..." : "No groups available")
            }
        }
        .uiAnchor(id: "sidebar.root", role: "sidebar", label: "Groups")
    }

    private var groupSelection: Binding<String?> {
        Binding(
            get: { container.sidebar.selectedGroupId },
            set: { next in
                guard let next else { return }
                selectOptimistically(next)
            }
        )
    }

    private func selectOptimistically(_ groupId: String) {
        if container.navigation.mode != .groups {
            container.navigation.selectMode(.groups)
        }
        container.sidebar.selectGroup(groupId)
    }

    private func groupSection(_ group: GroupRecord, shortcut: Int?) -> some View {
        Section {
            groupRow(group, shortcut: shortcut)
            if container.sidebar.selectedGroupId == group.id {
                agentRows
            }
        }
    }

    private func groupRow(_ group: GroupRecord, shortcut: Int?) -> some View {
        let isSelected = container.sidebar.selectedGroupId == group.id
        return HStack(spacing: WorkshopTokens.Spacing.xs) {
            Text(group.title)
                .fontWeight(isSelected ? .semibold : .regular)
                .lineLimit(1)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            let unread = container.sidebar.unread[group.id] ?? 0
            if unread > 0 {
                CompactBadge("\(unread)", tone: .accent)
            }
            if let shortcut {
                Text("⌘\(shortcut)").font(.caption2.monospacedDigit()).foregroundStyle(.tertiary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .onTapGesture { selectOptimistically(group.id) }
        .tag(group.id)
        .uiAnchor(
            id: "sidebar.group.\(group.id)",
            role: "row",
            label: group.title,
            onAction: { action, _ in
                guard action == "select" || action == "press" else { return false }
                selectOptimistically(group.id)
                return true
            }
        )
    }

    private var agentRows: some View {
        ForEach(container.session.agents.filter { !$0.isRetired }) { agent in
            agentRow(agent)
        }
    }

    private func agentRow(_ agent: AgentRecord) -> some View {
        let isSelected = container.session.selectedAgentId == agent.id
        return HStack(spacing: WorkshopTokens.Spacing.xs) {
            StatusDot(agentStatus(agent.turnState))
            Text(agent.name)
                .fontWeight(isSelected ? .medium : .regular)
                .lineLimit(1)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if let tier = agent.tier, !tier.isEmpty {
                CompactBadge(tier, tone: .neutral)
            }
        }
        .padding(.leading, WorkshopTokens.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .onTapGesture {
            container.session.focusSession(groupId: agent.groupId, agentId: agent.id)
        }
        .uiAnchor(
            id: "sidebar.agent.\(agent.id)",
            role: "row",
            label: agent.name,
            onAction: { action, _ in
                guard action == "select" || action == "press" else { return false }
                container.session.focusSession(groupId: agent.groupId, agentId: agent.id)
                return true
            }
        )
    }

    private func agentStatus(_ state: String?) -> StatusDot.Status {
        switch state {
        case "streaming", "started": .active
        case "waiting": .warning
        default: .offline
        }
    }
}
