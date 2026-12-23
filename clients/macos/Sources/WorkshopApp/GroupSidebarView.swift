import SwiftUI
import WorkshopCore

struct GroupSidebarView: View {
    @EnvironmentObject private var store: WorkbenchStore

    var body: some View {
        List(selection: groupSelection) {
            ForEach(store.groups, content: groupSection)
        }
        .navigationTitle("Groups")
        .workshopAnchor(component: "sidebar.root", scope: "sidebar", role: "sidebar")
    }

    private func groupSection(_ group: GroupSummary) -> some View {
        Section {
            groupRow(group)
            if store.selectedGroupId == group.id { agentRows }
        }
    }

    private var groupSelection: Binding<String?> {
        Binding(
            get: { store.selectedGroupId },
            set: { next in
                guard let next else { return }
                store.activateGroup(next)
            }
        )
    }

    private func groupRow(_ group: GroupSummary) -> some View {
        let count = store.unread[group.id, default: 0]
        return HStack(spacing: 6) {
            Text(group.title)
                .fontWeight(store.selectedGroupId == group.id ? .semibold : .regular)
                .lineLimit(1)
            Spacer(minLength: 4)
            unreadLabel(count)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .tag(group.id)
        .workshopAnchor(
            component: "GroupSidebarView",
            scope: "group",
            id: group.id,
            meta: ["title": group.title],
            role: "row",
            label: group.title,
            actions: ["select": { _ in store.activateGroup(group.id) }]
        )
    }

    @ViewBuilder
    private func unreadLabel(_ count: Int) -> some View {
        if count > 0 {
            Text("\(count)").font(.caption2).foregroundStyle(.secondary)
        }
    }

    private var agentRows: some View {
        ForEach(store.detail?.agents.filter { !$0.isRetired } ?? []) { agent in
            agentLabel(agent)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
                .onTapGesture { store.selectAgent(agent.id) }
        }
    }

    private func agentLabel(_ agent: AgentRecord) -> some View {
        Label(agent.name, systemImage: symbol(agent.turnState))
            .foregroundStyle(color(agent.turnState))
            .padding(.leading, 8)
    }

    private func symbol(_ state: String?) -> String {
        if state == "streaming" || state == "started" { return "waveform" }
        if state == "waiting" { return "clock" }
        return "circle"
    }

    private func color(_ state: String?) -> Color {
        if state == "streaming" || state == "started" { return .accentColor }
        if state == "waiting" { return .secondary }
        return .primary
    }
}
