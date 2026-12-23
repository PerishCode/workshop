import Foundation
import Testing

@testable import WorkshopKit

struct AgentVisibilityTests {
    private let now = ISO8601DateFormatter().date(from: "2026-12-23T10:00:00Z")!

    private func agent(
        _ id: String, state: String? = nil, tags: [String]? = nil, retired: String? = nil, updated: String? = nil
    ) -> AgentRecord {
        AgentRecord(
            id: id, groupId: "g", name: id, tags: tags, turnState: state, retiredAt: retired, updatedAt: updated)
    }

    @Test func residentAndActivityRules() {
        let resident = agent("leader", tags: ["system:leader"])
        let active = agent("active", state: "streaming")
        let grace = agent("grace", state: "completed", updated: "2026-12-23T09:59:00Z")
        let quiet = agent("quiet", state: "completed", updated: "2026-12-23T09:56:00Z")
        let retired = agent("retired", retired: "2026-12-22T00:00:00Z")
        let result = AgentVisibility.visibleAgents(
            [resident, active, grace, quiet, retired], leaderId: "leader", tasks: [], now: now)
        #expect(result.map(\.id) == ["leader", "active", "grace"])
        #expect(
            AgentVisibility.hiddenFinished(
                [resident, active, grace, quiet, retired], leaderId: "leader", tasks: [], now: now
            ).map(\.id) == ["quiet"])
    }

    @Test func taskSearchMatchesNameAndTaskID() {
        let worker = agent("worker", state: "completed", updated: "2026-12-23T09:59:00Z")
        let task = TaskRecord(id: "task-42", groupId: "g", agentId: "worker", title: "Compile")
        #expect(AgentVisibility.searchable([worker], tasks: [task], query: "task-42") == [worker])
        #expect(AgentVisibility.searchable([worker], tasks: [task], query: "worker") == [worker])
    }

    @Test func handlesFractionalTimestampsAndOpenAssigneeTasks() {
        let openWorker = agent("open", state: "completed", updated: "2026-12-23T09:50:00.123456Z")
        let recentWorker = AgentRecord(
            id: "spawned", groupId: "g", name: "spawned", turnState: "idle", createdAt: "2026-12-23T09:59:10.500Z")
        let openTask = TaskRecord(id: "t1", groupId: "g", assigneeAgentId: "open", status: "in_progress")
        let result = AgentVisibility.visibleAgents(
            [openWorker, recentWorker], leaderId: nil, tasks: [openTask], now: now)
        #expect(result.map(\.id) == ["open", "spawned"])
    }

    @Test func decodesCurrentAndLegacyRetiredPages() throws {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let currentJSON = Data(
            """
            {"agents":[],"total":12,"has_more":true,"next_cursor":"c1","prev_cursor":null}
            """.utf8)
        let current = try decoder.decode(RetiredAgentsPage.self, from: currentJSON)
        #expect(current.total == 12)
        #expect(current.retiredCount == nil)
        #expect(current.hasMore == true)

        let p108JSON = Data(
            """
            {"agents":[],"retired_count":9,"has_more":false}
            """.utf8)
        let p108 = try decoder.decode(RetiredAgentsPage.self, from: p108JSON)
        #expect(p108.retiredCount == 9)
        #expect(p108.hasMore == false)

        let legacyJSON = Data("{\"agents\":[]}".utf8)
        let legacy = try decoder.decode(RetiredAgentsPage.self, from: legacyJSON)
        #expect(legacy.agents.isEmpty)
        #expect(legacy.total == nil)
    }

    @MainActor @Test func focusSafeAutoCollapseHidesHistoricalAgents() {
        let endpoint = DaemonEndpoint(base: URL(string: "http://127.0.0.1:1/api/v1")!)
        let store = SessionStreamStore(client: DaemonClient(endpoint: endpoint))
        let leader = agent("leader", tags: ["system:leader"])
        let quiet = agent("quiet", state: "completed", updated: "2020-01-01T00:00:00Z")
        let retired = agent("retired", retired: "2020-01-01T00:00:00Z")
        store.activeGroupId = "g"
        store.activeGroup = GroupRecord(id: "g", title: "Demo", leaderAgentId: "leader")
        store.agents = [leader, quiet, retired]
        #expect(store.visibleAgents.map(\.id) == ["leader"])
        store.selectAgent("retired")
        #expect(store.visibleAgents.map(\.id) == ["leader", "retired"])
        store.selectAgent("quiet")
        #expect(store.visibleAgents.map(\.id) == ["leader", "quiet"])
        store.selectAgent("leader")
        #expect(store.visibleAgents.map(\.id) == ["leader"])
    }
}
