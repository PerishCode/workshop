import SwiftUI
import WorkshopCore

struct GroupSidebarView: View {
    @EnvironmentObject private var store: WorkbenchStore

    var body: some View {
        List {
            ForEach(store.groups) { group in
                groupRow(group)
            }
        }.navigationTitle("Groups").workshopAnchor(component: "sidebar.root", scope: "sidebar", role: "sidebar")
    }

    private func groupRow(_ group: GroupSummary) -> some View {
        Section {
            Button {
                Task { await store.selectGroup(group.id) }
            } label: {
                groupLabel(group)

            }.buttonStyle(.plain).workshopAnchor(
                component: "GroupSidebarView", scope: "group", id: group.id, meta: ["title": group.title])
            if store.selectedGroupId == group.id { agentRows }
        }.workshopAnchor(component: "sidebar.groups", scope: "sidebar", role: "groups")
    }

    private func groupLabel(_ group: GroupSummary) -> some View {
        HStack {
            Text(group.title)
            Spacer()
            Text("\(store.unread[group.id, default: 0])").badge(store.unread[group.id, default: 0])
        }.workshopAnchor(component: "sidebar.agents", scope: "sidebar", role: "agents")
    }

    private var agentRows: some View {
        ForEach(store.detail?.agents.filter { !$0.isRetired } ?? []) { agent in
            Button {
                store.selectAgent(agent.id)
            } label: {
                agentLabel(agent)
            }.buttonStyle(.plain)
        }
    }

    private func agentLabel(_ agent: AgentRecord) -> some View {
        Label(agent.name, systemImage: symbol(agent.turnState)).foregroundStyle(color(agent.turnState))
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
