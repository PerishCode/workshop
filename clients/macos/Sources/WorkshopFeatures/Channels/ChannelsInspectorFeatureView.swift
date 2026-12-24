import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsInspectorFeatureView: View {
    @Environment(WorkshopContainer.self) private var container
    @Environment(\.workshopCopyAction) private var copyToClipboard
    @State private var name = ""
    @State private var nickname = ""
    @State private var pronoun = ""
    @State private var role = ""
    @State private var domains = ""
    @State private var scope = ""
    @State private var purpose = ""
    @State private var tags = ""
    @State private var linkedGroup = ""
    @State private var kind: ChatKind = .project

    public init() {}

    public var body: some View {
        drawerBody
            .onAppear { loadFields() }
            .onChange(of: container.channels.selectedChatId) { _, _ in loadFields() }
            .onChange(of: container.channels.isDrawerOpen) { _, open in
                if open { loadFields() }
            }
    }

    @ViewBuilder private var drawerBody: some View {
        if container.channels.isDrawerOpen {
            ScrollView { content }
                .inspectorColumnWidth(min: 280, ideal: 320, max: 380)
                .uiAnchor(id: "channels.inspector", role: "inspector", label: "Channel inspector")
        } else {
            EmptyView()
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.md) {
            if let thread = container.channels.selectedThread {
                if thread.isGroup { groupProfile(thread) } else { personProfile(thread) }
            }
            if let metrics = container.channels.selectedChannelMetrics { channelMetrics(metrics) }
            safety
            if let itemId = container.channels.rawInspectItemId,
                let item = container.channels.timeline.first(where: { $0.id == itemId })
            {
                rawPane(item)
            }
            if let error = container.channels.profileError { Text(error).font(.caption).foregroundStyle(.red) }
        }.padding(WorkshopTokens.Spacing.md)
    }

    private func badge(_ trust: ProfileTrust?) -> some View {
        Text(trust == .verified ? "已校准" : "自动推断").font(.caption2).foregroundStyle(.secondary)
    }

    private func personProfile(_ thread: ChannelThreadSummary) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            HStack {
                Text("账号档案").font(WorkshopTokens.Typography.headline)
                Spacer()
                badge(thread.peerProfile?.trust)
            }
            field("姓名", text: $name)
            field("昵称", text: $nickname)
            field("代词", text: $pronoun)
            field("主责", text: $role)
            field("近期活跃领域", text: $domains)
            field("协作备注", text: $scope)
            Button("保存") { Task { await savePerson(thread) } }.buttonStyle(.bordered)
        }
    }

    private func splitCSV(_ raw: String) -> [String] {
        raw.split { $0 == "," || $0 == "，" }
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
    }

    private func savePerson(_ thread: ChannelThreadSummary) async {
        let nick = nickname.trimmingCharacters(in: .whitespacesAndNewlines)
        let payload = PersonUpsertPayload(
            handle: thread.peerProfile?.handle ?? thread.peerOpenId,
            name: name.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty ?? thread.displayTitle,
            nickname: nick.nilIfEmpty,
            clearNickname: nick.isEmpty && thread.peerProfile?.nickname != nil,
            pronoun: pronoun.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty,
            role: role.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty,
            domains: splitCSV(domains),
            collaborationScope: scope.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty,
            feishuOpenId: thread.peerOpenId,
            feishuP2pChatId: thread.isGroup ? nil : thread.chatId
        )
        await container.channels.savePersonProfile(payload)
    }

    private func groupProfile(_ thread: ChannelThreadSummary) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            HStack {
                Text("群聊档案").font(WorkshopTokens.Typography.headline)
                Spacer()
                badge(thread.chatProfile?.trust)
            }
            Picker("群类型", selection: $kind) { ForEach(ChatKind.allCases, id: \.self) { Text(kindLabel($0)).tag($0) } }
            field("群用途", text: $purpose)
            field("后台标签", text: $tags)
            field("关联组", text: $linkedGroup)
            Button("保存") { Task { await saveChat() } }.buttonStyle(.bordered)
        }
    }

    private func saveChat() async {
        let payload = ChatProfileUpdatePayload(
            kind: kind,
            purpose: purpose.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty,
            tags: splitCSV(tags),
            linkedGroupId: linkedGroup.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty
        )
        await container.channels.saveChatProfile(payload)
    }

    private func field(_ title: String, text: Binding<String>) -> some View {
        TextField(title, text: text).textFieldStyle(.roundedBorder).font(.callout)
    }

    private var muteBinding: Binding<Bool> {
        Binding(
            get: { container.channels.isSelectedThreadMuted },
            set: { _ in Task { await container.channels.toggleMuteThread() } })
    }

    private var killSwitchBinding: Binding<Bool> {
        Binding(
            get: { container.channels.isPaused }, set: { _ in Task { await container.channels.toggleKillSwitch() } })
    }

    private var safety: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            Toggle("暂停此会话自动回复", isOn: muteBinding).uiAnchor(id: "channels.mute", role: "toggle", label: "暂停此会话自动回复")
            Toggle("暂停通道外发", isOn: killSwitchBinding).uiAnchor(
                id: "channels.killswitch", role: "toggle", label: "暂停通道外发")
        }
    }

    private func channelMetrics(_ metrics: ChannelMetricRecord) -> some View {
        let summaries = [
            ChannelMetricPresentation.inbound(metrics), ChannelMetricPresentation.outbound(metrics),
            ChannelMetricPresentation.cost(metrics),
        ]
        return VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            Text("Channel metrics").font(WorkshopTokens.Typography.headline)
            ForEach(summaries, id: \.label, content: metricRow)
        }
    }

    private func metricRow(_ summary: ChannelMetricSummary) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(summary.label)
                Spacer()
                Text(summary.value).fontWeight(.semibold)
            }
            Text(summary.detail).font(.caption).foregroundStyle(summary.isWarning ? .orange : .secondary)
        }
    }

    private func rawPane(_ item: ChannelTimelineItem) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            HStack {
                Text("原始报文").font(WorkshopTokens.Typography.headline)
                Spacer()
                copyButton(item)
            }
            ScrollView {
                rawText(item)
            }.frame(maxHeight: 280)
        }
    }

    private func rawText(_ item: ChannelTimelineItem) -> some View {
        Text(ChannelsPresentation.prettyJSON(item.rawPayloadJson)).font(WorkshopTokens.Typography.monoSmall)
            .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
    }

    private func copyButton(_ item: ChannelTimelineItem) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Button("复制") { copyToClipboard?(ChannelsPresentation.prettyJSON(item.rawPayloadJson)) }.buttonStyle(
                .bordered
            ).controlSize(.mini)
            Button("关闭") { container.channels.closeRaw() }.buttonStyle(.bordered).controlSize(.mini)
        }
    }

    private func loadFields() {
        guard let thread = container.channels.selectedThread else {
            name = ""
            nickname = ""
            pronoun = ""
            role = ""
            domains = ""
            scope = ""
            purpose = ""
            tags = ""
            linkedGroup = ""
            kind = .project
            return
        }
        name = thread.peerProfile?.name ?? thread.displayTitle
        nickname = thread.peerProfile?.nickname ?? ""
        pronoun = thread.peerProfile?.pronoun ?? ""
        role = thread.peerProfile?.role ?? ""
        domains = thread.peerProfile?.normalizedDomains.joined(separator: ", ") ?? ""
        scope = thread.peerProfile?.collaborationScope ?? ""
        kind = thread.chatProfile?.kind ?? .project
        purpose = thread.chatProfile?.purpose ?? ""
        tags = (thread.chatProfile?.tags ?? thread.tags).joined(separator: ", ")
        linkedGroup = thread.chatProfile?.linkedGroupId ?? ""
    }

    private func kindLabel(_ kind: ChatKind) -> String {
        [ChatKind.project: "专项群", .review: "评审群", .alert: "告警群", .team: "团队群"][kind] ?? kind.rawValue
    }
}

extension String { fileprivate var nilIfEmpty: String? { isEmpty ? nil : self } }
