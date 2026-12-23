import SwiftUI
import WorkshopKit
import WorkshopUI

public struct SessionFeatureView: View {
    @Environment(WorkshopContainer.self) private var container
    @State private var streamMode = "board"
    @State private var draft = ""

    public init() {}

    public var body: some View {
        VStack(spacing: WorkshopTokens.Spacing.sm) {
            headerBar
            SplitDivider()
            streamArea
            SplitDivider()
            composerArea
        }
        .padding(WorkshopTokens.Spacing.md)
        .navigationTitle(container.session.activeGroup?.title ?? "Groups")
        .overlay(alignment: .top) {
            if container.session.isLoadingDetail {
                ProgressView().controlSize(.small).padding(.top, WorkshopTokens.Spacing.xs)
            }
        }
        .uiAnchor(id: "board.root", role: "board", label: "Session stream")
    }

    private var headerBar: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Picker("Stream", selection: $streamMode) {
                Text("Board").tag("board")
                Text("Agent").tag("agent")
            }
            .pickerStyle(.segmented)
            .frame(maxWidth: 200)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if let agent = activeAgent {
                CompactBadge(agent.name, tone: .accent)
            }
        }
    }

    private var streamArea: some View {
        AnchoredScrollView { streamRows }
            .layoutPriority(1)
    }

    private var streamRows: some View {
        LazyVStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            if container.session.posts.isEmpty {
                EmptyStateView(title: "No messages yet. Start a conversation below.").frame(minHeight: 180)
            } else {
                ForEach(container.session.posts) { SessionMessageRow(post: $0) }
            }
        }
        .padding(.vertical, WorkshopTokens.Spacing.xs)
    }

    private var composerArea: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            if let label = scopeLabel {
                scopePill(label)
            }
            composerRow
        }
    }

    private var composerRow: some View {
        HStack(alignment: .bottom, spacing: WorkshopTokens.Spacing.sm) {
            composerBox
            ActionButton("Send", style: .primary, action: submit)
                .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
    }

    private var composerBox: some View {
        ComposerTextView(
            text: $draft,
            placeholder: inputPlaceholder,
            mentionCandidates: mentionCandidates,
            focusToken: container.session.composerFocusToken,
            minHeight: 36,
            maxHeight: 140,
            onSubmit: submit
        )
        .frame(minHeight: 36, maxHeight: 140)
        .padding(.horizontal, WorkshopTokens.Spacing.xs)
        .background(
            WorkshopTokens.Surface.codeBackground,
            in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
        )
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
                .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
        )
        .uiAnchor(id: "composer.input", role: "input", label: inputPlaceholder)
    }

    private func scopePill(_ label: String) -> some View {
        Text(label)
            .font(WorkshopTokens.Typography.monoSmall)
            .foregroundStyle(.secondary)
            .padding(.horizontal, WorkshopTokens.Spacing.sm)
            .padding(.vertical, WorkshopTokens.Spacing.xxs)
            .background(WorkshopTokens.Surface.card, in: Capsule())
            .overlay(Capsule().stroke(WorkshopTokens.Surface.border, lineWidth: 1))
            .uiAnchor(id: "composer.scope", role: "badge", label: label)
    }

    private var activeAgent: AgentRecord? {
        if let id = container.session.selectedAgentId {
            return container.session.agents.first { $0.id == id }
        }
        return container.session.agents.first { !$0.isRetired && $0.repoRoot != nil }
            ?? container.session.agents.first { !$0.isRetired }
    }

    private var mentionCandidates: [String] {
        container.session.agents.filter { !$0.isRetired }.map(\.name)
    }

    private var scopeLabel: String? {
        ComposerContext.scopeLabel(
            repoRoot: activeAgent?.repoRoot,
            worktreePath: activeAgent?.worktreePath,
            cwd: activeAgent?.cwd
        )
    }

    private var inputPlaceholder: String {
        ComposerContext.placeholder(
            groupTitle: container.session.activeGroup?.title,
            agentName: activeAgent?.name,
            mode: streamMode
        )
    }

    private func submit() {
        let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        draft = ""
        Task { await container.session.sendPost(trimmed) }
    }
}
