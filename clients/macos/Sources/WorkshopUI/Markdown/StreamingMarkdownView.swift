import SwiftUI

public struct StreamingMarkdownView: View {
    public let blocks: [UIBlock]

    public init(blocks: [UIBlock]) {
        self.blocks = blocks
    }

    public init(markdown: String) {
        self.blocks = UIMarkdownParser.parse(markdown)
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            ForEach(blocks) { block in
                blockView(block)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private func blockView(_ block: UIBlock) -> some View {
        switch block {
        case .heading(_, let level, let text):
            Text(inlineText(text))
                .font(headingFont(level))
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .padding(.top, level <= 2 ? WorkshopTokens.Spacing.xs : 0)
                .textSelection(.enabled)
        case .paragraph(_, let text):
            Text(inlineText(text))
                .font(WorkshopTokens.Typography.body)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        case .code(_, let language, let code, let tokens):
            CodeBlockView(language: language, code: code, tokens: tokens)
        case .quote(_, let text):
            quoteView(text: text)
        case .list(_, let items, let ordered):
            listView(items: items, ordered: ordered)
        case .divider:
            SplitDivider(.horizontal)
                .padding(.vertical, WorkshopTokens.Spacing.xxs)
        }
    }

    private func quoteView(text: String) -> some View {
        HStack(alignment: .top, spacing: WorkshopTokens.Spacing.sm) {
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
                .fill(WorkshopTokens.Surface.accent.opacity(0.6))
                .frame(width: 3)
            Text(inlineText(text))
                .font(WorkshopTokens.Typography.body)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, WorkshopTokens.Spacing.xxs)
    }

    private func listView(items: [String], ordered: Bool) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            ForEach(Array(items.enumerated()), id: \.offset) { offset, item in
                listRow(marker: ordered ? "\(offset + 1)." : "•", text: item, ordered: ordered)
            }
        }
    }

    private func listRow(marker: String, text: String, ordered: Bool) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: WorkshopTokens.Spacing.xs) {
            Text(marker)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .frame(minWidth: ordered ? 18 : 10, alignment: .trailing)
            Text(inlineText(text))
                .font(WorkshopTokens.Typography.body)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func headingFont(_ level: Int) -> Font {
        switch level {
        case 1: .title2.weight(.semibold)
        case 2: .title3.weight(.semibold)
        case 3: .headline
        default: .callout.weight(.semibold)
        }
    }

    private func inlineText(_ raw: String) -> AttributedString {
        if let parsed = try? AttributedString(
            markdown: raw,
            options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        ) {
            return parsed
        }
        return AttributedString(raw)
    }
}
