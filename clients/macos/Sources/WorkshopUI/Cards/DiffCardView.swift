import SwiftUI

public enum DiffLineKind: Sendable, Equatable {
    case header
    case context
    case added
    case removed
}

public struct DiffLine: Sendable, Equatable, Identifiable {
    public let id: Int
    public let kind: DiffLineKind
    public let text: String

    public init(id: Int, kind: DiffLineKind, text: String) {
        self.id = id
        self.kind = kind
        self.text = text
    }
}

public enum DiffParser {
    public static func parse(_ unifiedDiff: String) -> [DiffLine] {
        let rawLines = unifiedDiff.replacingOccurrences(of: "\r\n", with: "\n").split(
            separator: "\n", omittingEmptySubsequences: false
        )
        return rawLines.enumerated().map { index, line in
            let text = String(line)
            let kind = classify(text)
            return DiffLine(id: index, kind: kind, text: text)
        }
    }

    public static func stats(_ lines: [DiffLine]) -> (added: Int, removed: Int) {
        var added = 0
        var removed = 0
        for line in lines {
            if line.kind == .added { added += 1 }
            if line.kind == .removed { removed += 1 }
        }
        return (added, removed)
    }

    private static func classify(_ line: String) -> DiffLineKind {
        if line.hasPrefix("@@") || line.hasPrefix("+++") || line.hasPrefix("---") { return .header }
        if line.hasPrefix("+") { return .added }
        if line.hasPrefix("-") { return .removed }
        return .context
    }
}

public struct DiffCardView: View {
    public let filePath: String
    public let lines: [DiffLine]
    @State private var isExpanded: Bool

    public init(filePath: String, unifiedDiff: String, initiallyExpanded: Bool = false) {
        self.filePath = filePath
        self.lines = DiffParser.parse(unifiedDiff)
        _isExpanded = State(initialValue: initiallyExpanded)
    }

    public init(filePath: String, lines: [DiffLine], initiallyExpanded: Bool = false) {
        self.filePath = filePath
        self.lines = lines
        _isExpanded = State(initialValue: initiallyExpanded)
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerButton
            if isExpanded {
                SplitDivider(.horizontal)
                diffBody
            }
        }
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
        )
    }

    private var headerButton: some View {
        let counts = DiffParser.stats(lines)
        return Button(action: { isExpanded.toggle() }) {
            headerContent(added: counts.added, removed: counts.removed)
        }
        .buttonStyle(.plain)
    }

    private func headerContent(added: Int, removed: Int) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                .font(.caption2.weight(.semibold))
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .frame(width: 10)
            Image(systemName: "doc.text")
                .font(.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Text(filePath)
                .font(WorkshopTokens.Typography.monoSmall.weight(.semibold))
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            CompactBadge("+\(added)", tone: .success, monospaced: true)
            CompactBadge("-\(removed)", tone: .danger, monospaced: true)
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs + 3)
        .contentShape(Rectangle())
    }

    private var diffBody: some View {
        ScrollView(.horizontal, showsIndicators: true) {
            diffLinesStack
        }
        .background(WorkshopTokens.Surface.codeBackground)
    }

    private var diffLinesStack: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(lines) { line in diffLineRow(line) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func diffLineRow(_ line: DiffLine) -> some View {
        HStack(spacing: 0) {
            Rectangle()
                .fill(accentColor(for: line.kind))
                .frame(width: 3)
            Text(line.text.isEmpty ? " " : line.text)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(textColor(for: line.kind))
                .textSelection(.enabled)
                .padding(.horizontal, WorkshopTokens.Spacing.sm)
                .padding(.vertical, 1)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .background(rowBackground(for: line.kind))
    }

    private func accentColor(for kind: DiffLineKind) -> Color {
        switch kind {
        case .added: WorkshopTokens.Surface.success
        case .removed: WorkshopTokens.Surface.danger
        case .header: WorkshopTokens.Surface.info.opacity(0.6)
        case .context: .clear
        }
    }

    private func textColor(for kind: DiffLineKind) -> Color {
        switch kind {
        case .added: WorkshopTokens.Surface.success
        case .removed: WorkshopTokens.Surface.danger
        case .header: WorkshopTokens.Surface.info
        case .context: WorkshopTokens.Surface.textPrimary
        }
    }

    private func rowBackground(for kind: DiffLineKind) -> Color {
        switch kind {
        case .added: WorkshopTokens.Surface.successBackground
        case .removed: WorkshopTokens.Surface.dangerBackground
        case .header: WorkshopTokens.Surface.infoBackground
        case .context: .clear
        }
    }
}
