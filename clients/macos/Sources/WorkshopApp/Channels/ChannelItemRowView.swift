import SwiftUI
import WorkshopCore

struct ChannelItemRowView: View {
    @EnvironmentObject private var store: WorkbenchStore
    let entry: FoldedTimelineEntry

    private var item: ChannelTimelineItem { entry.primary }
    private var selected: Bool { store.selectedChannelItemId == item.id }
    private var mode: ChannelViewMode { store.effectiveViewMode(for: item.id) }
    private var expanded: Bool { store.expandedFoldIds.contains(entry.id) }

    private var resolvedDispatchGroupId: String? {
        if let direct = item.dispatchGroupId, !direct.isEmpty { return direct }
        return store.channelDispatches.first { $0.sourceIngressId == item.id }?.groupId
    }

    private var canExpandStages: Bool {
        entry.isFolded || !item.liveStages.isEmpty
    }

    private var stageDisclosureLabel: String? {
        let count = item.resolvedLiveStagesCount
        if count > 0 { return count == 1 ? "1 stage" : "\(count) stages" }
        return entry.foldLabel
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            headerRow
            flagRow
            contentBody
            footerRow
            if expanded && canExpandStages { stageHistory }
        }
        .padding(10)
        .background(ChannelStyle.itemBackgroundColor(item), in: RoundedRectangle(cornerRadius: 8))
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .stroke(ChannelStyle.itemBorderColor(item, selected: selected), lineWidth: selected ? 1.5 : 1)
        )
        .contentShape(RoundedRectangle(cornerRadius: 8))
        .onTapGesture { store.selectedChannelItemId = item.id }
    }

    private var headerRow: some View {
        HStack(spacing: 6) {
            Image(systemName: ChannelStyle.kindSymbol(item))
                .foregroundStyle(item.isSecurity ? Color.red : Color.secondary)
            Text(ChannelStyle.kindLabel(item))
                .font(.caption.weight(.semibold))
                .foregroundStyle(item.isSecurity ? Color.red : Color.primary)
            authorLabelText
            senderIdTag
            metaPills
            liveBadge
            Spacer(minLength: 4)
            stageCornerDisclosure
            timestampLabel
            modeSwitchButton
        }
    }

    @ViewBuilder
    private var liveBadge: some View {
        if let live = item.effectiveLiveStatus, live.isActive, let title = live.title {
            HStack(spacing: 3) {
                Circle().fill(Color.accentColor).frame(width: 5, height: 5)
                Text(liveText(title, live: live, date: live.updatedAt ?? item.createdAt))
            }
            .font(.caption2)
            .foregroundStyle(Color.accentColor)
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(Color.accentColor.opacity(0.14), in: Capsule())
            .workshopAnchor(component: "channels.liveBadge", scope: "channels", role: "status")
        }
    }

    private func liveText(_ title: String, live: ChannelLiveStatus, date: String?) -> String {
        [title, live.eta, ChannelTimelineHelper.elapsed(from: date)].compactMap { $0 }.joined(separator: " · ")
    }

    private var authorLabelText: some View {
        Text("· \(item.authorLabel)")
            .font(.caption)
            .foregroundStyle(.secondary)
            .lineLimit(1)
            .help(item.senderSecondaryId ?? item.authorLabel)
    }

    @ViewBuilder
    private var senderIdTag: some View {
        if let senderId = item.senderSecondaryId {
            Text(senderId)
                .font(.caption2.monospaced())
                .foregroundStyle(.tertiary)
                .lineLimit(1)
                .help("Sender ID: \(senderId)")
        }
    }

    @ViewBuilder
    private var metaPills: some View {
        if let msgType = item.msgType, !msgType.isEmpty { pill(msgType, color: .secondary) }
        if let disp = item.disposition, !disp.isEmpty {
            pill(disp, color: disp == "quarantined" ? .orange : .secondary)
        }
        if let live = item.activeLiveStatus, let stage = live.trimmedStage {
            pill(stage, color: .accentColor).help("Updated \(live.updatedAt)")
        }
    }

    @ViewBuilder
    private var stageCornerDisclosure: some View {
        if item.isOutbound, let label = stageDisclosureLabel {
            foldToggleButton(label)
        }
    }

    @ViewBuilder
    private var timestampLabel: some View {
        if let ts = item.createdAt, !ts.isEmpty {
            Text(ts).font(.caption2.monospaced()).foregroundStyle(.tertiary).lineLimit(1)
        }
    }

    private var modeSwitchButton: some View {
        Button(mode == .rendered ? "Raw" : "Rendered") {
            store.selectedChannelItemId = item.id
            store.toggleItemViewMode(item.id)
        }
        .buttonStyle(.bordered)
        .controlSize(.mini)
    }

    @ViewBuilder
    private var flagRow: some View {
        if item.isSecurity || !item.riskFlags.isEmpty {
            ScrollView(.horizontal, showsIndicators: false) { flagPills }
        }
    }

    private var flagPills: some View {
        HStack(spacing: 4) {
            if let severity = item.severity, !severity.isEmpty {
                pill(severity.uppercased(), color: ChannelStyle.severityColor(severity))
            }
            if let code = item.code, !code.isEmpty { pill(code, color: .red) }
            if let sourceRef = item.sourceRef, !sourceRef.isEmpty { pill(sourceRef, color: .secondary) }
            if let rule = item.securityRule { pill("rule: \(rule)", color: .red) }
            ForEach(item.riskFlags, id: \.self) { flag in
                pill(flag, color: ChannelStyle.riskFlagColor(flag))
            }
        }
    }

    @ViewBuilder
    private var contentBody: some View {
        if mode == .raw { rawBlock } else { renderedBlock }
    }

    @ViewBuilder
    private var renderedBlock: some View {
        if let markdown = try? AttributedString(
            markdown: item.displayText,
            options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        ) {
            Text(markdown).font(.body).textSelection(.enabled)
        } else {
            Text(item.displayText).font(.body).textSelection(.enabled)
        }
    }

    private var rawBlock: some View {
        ScrollView(.horizontal, showsIndicators: true) {
            Text(ChannelJSON.pretty(item.rawPayloadJson))
                .font(.caption.monospaced())
                .textSelection(.enabled)
                .padding(8)
        }
        .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 6))
    }

    @ViewBuilder
    private var footerRow: some View {
        if resolvedDispatchGroupId != nil {
            footerButtons
        }
    }

    private var footerButtons: some View {
        HStack(spacing: 8) {
            if let groupId = resolvedDispatchGroupId { dispatchButton(groupId) }
            Spacer()
        }
    }

    private func foldToggleButton(_ label: String) -> some View {
        Button {
            store.toggleFoldExpanded(entry.id)
        } label: {
            Label(label, systemImage: expanded ? "chevron.up" : "chevron.down").font(.caption)
        }
        .buttonStyle(.bordered)
        .controlSize(.mini)
    }

    private func dispatchButton(_ groupId: String) -> some View {
        Button("↗ Dispatch -> Group") {
            Task { await store.openDispatchGroup(groupId) }
        }
        .buttonStyle(.bordered)
        .controlSize(.mini)
    }

    private var stageHistory: some View {
        VStack(alignment: .leading, spacing: 4) {
            stageHistoryRows
        }
        .padding(.top, 4)
        .padding(.leading, 10)
    }

    @ViewBuilder
    private var stageHistoryRows: some View {
        if !item.liveStages.isEmpty {
            ForEach(Array(item.liveStages.enumerated()), id: \.offset) { index, stage in
                stageTextRow(index: index + 1, text: stage)
            }
        } else {
            ForEach(Array(entry.stages.enumerated()), id: \.element.id) { index, stage in
                stageRow(index: index + 1, stage: stage)
            }
        }
    }

    private func stageTextRow(index: Int, text: String) -> some View {
        HStack(alignment: .top, spacing: 6) {
            Text("#\(index)").font(.caption2.monospaced()).foregroundStyle(.tertiary)
            Text(text).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            Spacer()
        }
        .padding(6)
        .background(.quaternary.opacity(0.45), in: RoundedRectangle(cornerRadius: 4))
    }

    private func stageRow(index: Int, stage: ChannelTimelineItem) -> some View {
        HStack(alignment: .top, spacing: 6) {
            Text("#\(index)").font(.caption2.monospaced()).foregroundStyle(.tertiary)
            Text(stage.displayText).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            Spacer()
            stageTimestamp(stage.createdAt)
        }
        .padding(6)
        .background(.quaternary.opacity(0.45), in: RoundedRectangle(cornerRadius: 4))
    }

    @ViewBuilder
    private func stageTimestamp(_ value: String?) -> some View {
        if let ts = value, !ts.isEmpty {
            Text(ts).font(.caption2.monospaced()).foregroundStyle(.tertiary)
        }
    }

    private func pill(_ text: String, color: Color) -> some View {
        Text(text)
            .font(.caption2)
            .lineLimit(1)
            .foregroundStyle(color)
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(color.opacity(0.14), in: Capsule())
    }
}
