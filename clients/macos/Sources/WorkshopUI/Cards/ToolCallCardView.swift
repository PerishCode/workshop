import SwiftUI

public enum ToolCallStatus: String, Sendable, Equatable, CaseIterable {
    case pending
    case running
    case completed
    case failed

    public var label: String {
        switch self {
        case .pending: "Pending"
        case .running: "Running"
        case .completed: "Done"
        case .failed: "Failed"
        }
    }

    public var badgeTone: CompactBadge.Tone {
        switch self {
        case .pending: .neutral
        case .running: .info
        case .completed: .success
        case .failed: .danger
        }
    }

    public var symbol: String {
        switch self {
        case .pending: "clock"
        case .running: "arrow.triangle.2.circlepath"
        case .completed: "checkmark.circle.fill"
        case .failed: "xmark.octagon.fill"
        }
    }
}

public struct ToolCallCardView: View {
    public let name: String
    public let status: ToolCallStatus
    public let duration: String?
    public let arguments: String?
    public let output: String?
    @State private var isExpanded: Bool

    public init(
        name: String,
        status: ToolCallStatus,
        duration: String? = nil,
        arguments: String? = nil,
        output: String? = nil,
        initiallyExpanded: Bool = false
    ) {
        self.name = name
        self.status = status
        self.duration = duration
        self.arguments = arguments
        self.output = output
        _isExpanded = State(initialValue: initiallyExpanded)
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerButton
            if isExpanded {
                SplitDivider(.horizontal)
                expandedBody
            }
        }
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .strokeBorder(borderColor, lineWidth: 1)
        )
    }

    private var headerButton: some View {
        Button(action: { isExpanded.toggle() }) {
            headerContent
        }
        .buttonStyle(.plain)
    }

    private var headerContent: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                .font(.caption2.weight(.semibold))
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .frame(width: 10)
            Image(systemName: status.symbol)
                .font(.caption)
                .foregroundStyle(status.badgeTone.foreground)
            Text(name)
                .font(WorkshopTokens.Typography.monoSmall.weight(.semibold))
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .lineLimit(1)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            durationLabel
            CompactBadge(status.label, tone: status.badgeTone)
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs + 3)
        .contentShape(Rectangle())
    }

    @ViewBuilder
    private var durationLabel: some View {
        if let duration, !duration.isEmpty {
            Text(duration)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textTertiary)
        }
    }

    private var expandedBody: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            if let arguments, !arguments.isEmpty {
                detailSection(title: "Args", content: arguments)
            }
            if let output, !output.isEmpty {
                detailSection(title: "Output", content: output)
            }
        }
        .padding(WorkshopTokens.Spacing.sm)
    }

    private var borderColor: Color {
        status == .failed ? WorkshopTokens.Surface.danger.opacity(0.4) : WorkshopTokens.Surface.border
    }

    private func detailSection(title: String, content: String) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text(title)
                .font(WorkshopTokens.Typography.captionBold)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .textCase(.uppercase)
            detailScroll(content)
        }
    }

    private func detailScroll(_ content: String) -> some View {
        ScrollView(.horizontal, showsIndicators: true) {
            Text(content)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(WorkshopTokens.Spacing.xs + 2)
        .background(
            WorkshopTokens.Surface.codeBackground,
            in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
        )
    }
}
