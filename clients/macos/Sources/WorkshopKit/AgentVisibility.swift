import Foundation

public enum AgentVisibility {
    private static let residentTags: Set<String> = ["system:leader", "resident", "persistent", "standing"]
    private static let activeStates: Set<String> = ["started", "streaming", "queued"]
    private static let openTaskStates: Set<String> = ["open", "in_progress"]
    private static let fracStyle = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
    private static let plainStyle = Date.ISO8601FormatStyle(includingFractionalSeconds: false)

    public static func resident(_ agent: AgentRecord, leaderId: String?) -> Bool {
        if let leaderId, agent.id == leaderId { return true }
        return (agent.tags ?? []).contains { raw in
            let tag = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            return residentTags.contains(tag) || tag.hasPrefix("secretary:")
        }
    }

    public static func visible(
        _ agent: AgentRecord,
        leaderId: String?,
        tasks: [TaskRecord],
        now: Date = .now
    ) -> Bool {
        guard !agent.isRetired else { return false }
        if resident(agent, leaderId: leaderId) { return true }
        if let state = agent.turnState?.lowercased(), activeStates.contains(state) { return true }
        let assigned = tasks.filter { $0.agentId == agent.id || $0.assigneeAgentId == agent.id }
        if assigned.contains(where: { openTaskStates.contains(($0.status ?? $0.state ?? "").lowercased()) }) {
            return true
        }
        var dates: [Date] = [agent.updatedAt, agent.completedAt, agent.createdAt].compactMap(parse)
        for item in assigned { dates.append(contentsOf: timestamps(item)) }
        guard let latest = dates.max() else { return false }
        return now.timeIntervalSince(latest) <= 120
    }

    private static func timestamps(_ item: TaskRecord) -> [Date] {
        [item.updatedAt, item.settledAt, item.submittedAt, item.endedAt, item.startedAt, item.createdAt]
            .compactMap(parse)
    }

    public static func visibleAgents(_ agents: [AgentRecord], leaderId: String?, tasks: [TaskRecord], now: Date = .now)
        -> [AgentRecord]
    {
        agents.filter { visible($0, leaderId: leaderId, tasks: tasks, now: now) }
    }

    public static func hiddenFinished(_ agents: [AgentRecord], leaderId: String?, tasks: [TaskRecord], now: Date = .now)
        -> [AgentRecord]
    {
        agents.filter {
            !$0.isRetired && !resident($0, leaderId: leaderId)
                && !visible($0, leaderId: leaderId, tasks: tasks, now: now)
        }
    }

    public static func searchable(_ agents: [AgentRecord], tasks: [TaskRecord], query: String) -> [AgentRecord] {
        let needle = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !needle.isEmpty else { return agents }
        return agents.filter { agent in
            agent.name.lowercased().contains(needle) || taskMatches(agent, tasks: tasks, needle: needle)
        }
    }

    private static func taskMatches(_ agent: AgentRecord, tasks: [TaskRecord], needle: String) -> Bool {
        tasks.contains { task in
            (task.agentId == agent.id || task.assigneeAgentId == agent.id)
                && (task.id.lowercased().contains(needle) || (task.title ?? "").lowercased().contains(needle))
        }
    }

    private static func parse(_ value: String?) -> Date? {
        guard let value, !value.isEmpty else { return nil }
        return (try? fracStyle.parse(value)) ?? (try? plainStyle.parse(value))
    }
}
