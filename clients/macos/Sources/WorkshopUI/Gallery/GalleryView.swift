import SwiftUI

public struct GalleryView: View {
    private enum Section: String, CaseIterable, Identifiable {
        case all = "All"
        case tokens = "Tokens"
        case controls = "Controls"
        case markdown = "Markdown"
        case cards = "Cards"
        case channels = "Channels"
        var id: String { rawValue }
    }

    @Environment(\.colorScheme) private var systemScheme
    @State private var section = Section.all
    @State private var overrideScheme: ColorScheme?
    @State private var draft = "Review @al"
    @State private var focusToken = 0
    @State private var lastAction = "Ready"

    public init() {}

    public var body: some View {
        AnchoredScrollView(autoScrollToBottom: false, showJumpToLatest: false) {
            VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.lg) {
                headerRow
                sectionPicker
                if section == .all || section == .tokens { tokensSection }
                if section == .all || section == .controls { controlsSection }
                if section == .all || section == .markdown { markdownSection }
                if section == .all || section == .cards { cardsSection }
                if section == .all || section == .channels { channelsSection }
            }
            .padding(WorkshopTokens.Spacing.xl)
            .frame(maxWidth: 960, alignment: .leading)
        }
        .background(.background)
        .preferredColorScheme(overrideScheme)
    }

    private var darkBinding: Binding<Bool> {
        Binding(
            get: { (overrideScheme ?? systemScheme) == .dark },
            set: { overrideScheme = $0 ? .dark : .light }
        )
    }

    private var headerRow: some View {
        HStack(alignment: .center, spacing: WorkshopTokens.Spacing.md) {
            headerTitle
            Spacer(minLength: WorkshopTokens.Spacing.sm)
            CompactBadge(lastAction, tone: .neutral, monospaced: true)
            Toggle("Dark", isOn: darkBinding).toggleStyle(.switch)
        }
    }

    private var headerTitle: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text("WorkshopUI Gallery")
                .font(WorkshopTokens.Typography.title)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
            Text("Semantic tokens, primitives, cards, markdown, and bridge controls")
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
        }
    }

    private var sectionPicker: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) { ForEach(Section.allCases) { sectionButton($0) } }
    }

    private func sectionButton(_ item: Section) -> some View {
        Button(item.rawValue) { section = item }
            .buttonStyle(.borderedProminent)
            .tint(section == item ? Color.accentColor : Color.secondary)
            .uiAnchor(
                id: "gallery.section.\(item.rawValue.lowercased())",
                role: "tab",
                label: item.rawValue,
                onAction: { action, _ in handleSectionAction(action, for: item) }
            )
    }

    private func handleSectionAction(_ action: String, for item: Section) -> Bool {
        guard action == "select" || action == "activate" || action == "click" else { return false }
        section = item
        return true
    }

    private var tokensSection: some View {
        galleryGroup("Tokens & States") {
            HStack(spacing: WorkshopTokens.Spacing.sm) {
                stateTile("Success", "Healthy", tone: .success)
                stateTile("Info", "Loading…", tone: .info)
                stateTile("Warning", "Truncated", tone: .warning)
                stateTile("Error", "Request failed", tone: .danger)
            }
            SplitDivider(.horizontal)
            EmptyStateView(
                icon: "tray",
                title: "Empty state preview",
                message: "No records matched the selected filter.",
                actionTitle: "Reset filter"
            ) { lastAction = "Reset" }
            Text(GallerySamples.longTruncationText)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .lineLimit(2)
        }
    }

    private var controlsSection: some View {
        galleryGroup("Primitives & Composer") {
            HStack(spacing: WorkshopTokens.Spacing.sm) {
                ActionButton("Primary", icon: "paperplane.fill", style: .primary) { lastAction = "Primary" }
                ActionButton("Secondary", style: .secondary) { lastAction = "Secondary" }
                ActionButton("Ghost", style: .ghost) { lastAction = "Ghost" }
                ActionButton("Destructive", style: .destructive) { lastAction = "Destructive" }
                ActionButton("Loading", style: .secondary, isLoading: true) {}
                Spacer(minLength: WorkshopTokens.Spacing.xs)
                StatusDot(.active)
                StatusDot(.idle)
                StatusDot(.warning)
                StatusDot(.error)
            }
            SplitDivider(.horizontal)
            composerPreview
        }
    }

    private var composerPreview: some View {
        HStack(alignment: .bottom, spacing: WorkshopTokens.Spacing.sm) {
            composerBox
            ActionButton("Focus", style: .secondary) { focusToken += 1 }
        }
    }

    private var composerBox: some View {
        composerInput
            .frame(minHeight: 36, maxHeight: 110)
            .padding(WorkshopTokens.Spacing.xs)
            .background(
                WorkshopTokens.Surface.codeBackground,
                in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
            )
            .overlay(composerBorder)
    }

    private var composerInput: some View {
        ComposerTextView(
            text: $draft,
            placeholder: "Write a message",
            mentionCandidates: GallerySamples.mentionCandidates,
            focusToken: focusToken,
            minHeight: 36,
            maxHeight: 110
        ) {
            lastAction = "Submitted"
            draft = ""
        }
    }

    private var composerBorder: some View {
        RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
            .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
    }

    private var markdownSection: some View {
        galleryGroup("Streaming Markdown & Code") {
            StreamingMarkdownView(markdown: GallerySamples.streamingMarkdown)
            CodeBlockView(language: "swift", code: GallerySamples.sampleCode) { _ in
                lastAction = "Copied"
            }
        }
    }

    private var cardsSection: some View {
        galleryGroup("Tool Call, Diff & Decision Cards") {
            ToolCallCardView(
                name: "workspace.verify",
                status: .completed,
                duration: "120ms",
                arguments: GallerySamples.sampleArgs,
                output: GallerySamples.sampleOutput,
                initiallyExpanded: false
            )
            ToolCallCardView(
                name: "build.check",
                status: .failed,
                duration: "42ms",
                output: "exit code 1",
                initiallyExpanded: false
            )
            DiffCardView(
                filePath: "Sources/WorkshopUI/Sample.swift",
                unifiedDiff: GallerySamples.sampleDiff,
                initiallyExpanded: true
            )
            telemetrySample
            decisionCardSample
        }
    }

    private var telemetrySample: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            HStack(spacing: WorkshopTokens.Spacing.sm) {
                ForEach(GallerySamples.sampleQuotaBadges) { QuotaVelocityBadgeView(item: $0) }
            }
            UsageBarCardView(item: GallerySamples.sampleUsageItem, maxValue: 1_018_000, isBillableMode: false)
        }
    }

    private var channelsSection: some View {
        galleryGroup("Channels Live Progress & Security") {
            HStack(spacing: WorkshopTokens.Spacing.sm) {
                ActorAttributionBadgeView(isUser: true, delegatedBy: "Chief Secretary")
                ActorAttributionBadgeView(isUser: false)
                LiveProgressBadgeView(label: "Syncing timeline", eta: "2m", elapsed: "14s")
                CompactBadge("Quarantined", tone: .warning)
                CompactBadge("Blocked", tone: .danger)
                Spacer(minLength: 0)
            }
            CollaboratorProfileBadgeView(role: "Reviewer", pronoun: "they/them")
            SealedSecretCapsuleView(
                key: "api_token", sha256Prefix: "8f3a9c12", expiresAt: "2026-12-23T18:30:00Z", burned: false)
            SealedSecretCapsuleView(
                key: "api_token", sha256Prefix: "8f3a9c12", expiresAt: "2026-12-23T18:30:00Z", burned: true)
            SecurityAlertCardView(
                summary: "Outbound payload flagged for policy review before delivery.",
                severity: "high",
                rule: "outbound-guard",
                code: "user_identity_write_non_delegable"
            ) { lastAction = "Raw JSON" }
        }
    }

    private var decisionCardSample: some View {
        DecisionCardView(
            title: "Approve release candidate",
            facts: GallerySamples.longFacts,
            materialTitle: "release-notes.md",
            discuss: true,
            actions: [
                DecisionAction(id: "approve", label: "Approve", style: .secondary),
                DecisionAction(id: "reject", label: "Reject", style: .destructive),
            ],
            onOpenMaterial: { lastAction = "Material" },
            onContinueInLeader: { lastAction = "Continue" },
            onAction: { lastAction = $0.label }
        )
    }

    private func galleryGroup<Content: View>(
        _ title: String,
        @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            SectionHeader(title)
            VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.md) {
                content()
            }
            .padding(WorkshopTokens.Spacing.md)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                WorkshopTokens.Surface.materialCard,
                in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.lg)
            )
            .overlay(groupBorder)
        }
    }

    private var groupBorder: some View {
        RoundedRectangle(cornerRadius: WorkshopTokens.Radius.lg)
            .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
    }

    private func stateTile(_ title: String, _ value: String, tone: CompactBadge.Tone) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            CompactBadge(title, tone: tone)
            Text(value)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .lineLimit(2)
        }
        .padding(WorkshopTokens.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.subtle, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
    }
}
