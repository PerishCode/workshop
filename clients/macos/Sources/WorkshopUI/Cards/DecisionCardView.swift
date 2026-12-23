import SwiftUI

public struct DecisionAction: Sendable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let style: ActionButton.Style

    public init(id: String, label: String, style: ActionButton.Style = .secondary) {
        self.id = id
        self.label = label
        self.style = style
    }
}

public struct DecisionCardView: View {
    public let title: String
    public let facts: String
    public let materialTitle: String?
    public let discuss: Bool
    public let actions: [DecisionAction]
    public let onOpenMaterial: (() -> Void)?
    public let onContinueInLeader: (() -> Void)?
    public let onAction: ((DecisionAction) -> Void)?
    @State private var factsExpanded = false

    public init(
        title: String,
        facts: String,
        materialTitle: String? = nil,
        discuss: Bool = false,
        actions: [DecisionAction] = [],
        onOpenMaterial: (() -> Void)? = nil,
        onContinueInLeader: (() -> Void)? = nil,
        onAction: ((DecisionAction) -> Void)? = nil
    ) {
        self.title = title
        self.facts = facts
        self.materialTitle = materialTitle
        self.discuss = discuss
        self.actions = actions
        self.onOpenMaterial = onOpenMaterial
        self.onContinueInLeader = onContinueInLeader
        self.onAction = onAction
    }

    public static func continueButtonStyle(discuss: Bool) -> ActionButton.Style {
        discuss ? .primary : .secondary
    }

    public static func needsExpandToggle(facts: String) -> Bool {
        facts.count > 120 || facts.contains("\n")
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            headerRow
            factsSection
            if let materialTitle, !materialTitle.isEmpty {
                materialPill(materialTitle)
            }
            actionRow
        }
        .padding(WorkshopTokens.Spacing.md)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(cardBorder)
    }

    private var headerRow: some View {
        HStack(alignment: .top, spacing: WorkshopTokens.Spacing.sm) {
            Text(title)
                .font(WorkshopTokens.Typography.bodyMedium.weight(.semibold))
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if discuss {
                CompactBadge("Discuss", tone: .accent, icon: "bubble.left.and.bubble.right")
            }
        }
    }

    private var factsSection: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            Text(facts)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .lineLimit(factsExpanded ? nil : 2)
                .fixedSize(horizontal: false, vertical: true)
            factsToggle
        }
    }

    @ViewBuilder
    private var factsToggle: some View {
        if Self.needsExpandToggle(facts: facts) {
            Button(factsExpanded ? "Show less" : "Show more") { factsExpanded.toggle() }
                .font(WorkshopTokens.Typography.captionBold)
                .foregroundStyle(WorkshopTokens.Surface.accent)
                .buttonStyle(.plain)
        }
    }

    private var cardBorder: some View {
        RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
            .strokeBorder(
                discuss ? WorkshopTokens.Surface.accent.opacity(0.45) : WorkshopTokens.Surface.border,
                lineWidth: 1
            )
    }

    private func materialPill(_ title: String) -> some View {
        Button(action: { onOpenMaterial?() }) {
            materialPillLabel(title)
        }
        .buttonStyle(.plain)
        .disabled(onOpenMaterial == nil)
    }

    private func materialPillLabel(_ title: String) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Image(systemName: "paperclip").font(.caption2)
            Text(title)
                .font(WorkshopTokens.Typography.captionBold)
                .lineLimit(1)
                .truncationMode(.middle)
        }
        .foregroundStyle(WorkshopTokens.Surface.accent)
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xxs + 1)
        .background(WorkshopTokens.Surface.accentBackground, in: Capsule())
    }

    private var actionRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            continueButton
            ForEach(actions) { item in
                ActionButton(item.label, style: item.style) { onAction?(item) }
            }
            Spacer(minLength: 0)
        }
    }

    @ViewBuilder
    private var continueButton: some View {
        if let onContinueInLeader {
            ActionButton(
                "↗ Continue in Leader Session",
                style: Self.continueButtonStyle(discuss: discuss),
                action: onContinueInLeader
            )
        }
    }
}
