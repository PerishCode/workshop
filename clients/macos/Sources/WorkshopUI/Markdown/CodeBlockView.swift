import SwiftUI

public struct CodeBlockView: View {
    @Environment(\.workshopCopyAction) private var envCopyAction
    public let language: String?
    public let code: String
    public let tokens: [UISyntaxToken]?
    public let onCopy: ((String) -> Void)?
    @State private var copied = false

    public init(
        language: String? = nil,
        code: String,
        tokens: [UISyntaxToken]? = nil,
        onCopy: ((String) -> Void)? = nil
    ) {
        self.language = language
        self.code = code
        self.tokens = tokens
        self.onCopy = onCopy
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            SplitDivider(.horizontal)
            codeBody
        }
        .background(WorkshopTokens.Surface.codeBackground, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
        )
    }

    private var codeBody: some View {
        ScrollView(.horizontal, showsIndicators: true) {
            Text(attributedCode)
                .font(WorkshopTokens.Typography.monoSmall)
                .textSelection(.enabled)
                .padding(WorkshopTokens.Spacing.sm)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var header: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            CompactBadge((language ?? "text").lowercased(), tone: .neutral, monospaced: true)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            copyButton
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs + 2)
    }

    private var copyButton: some View {
        Button(action: copyCode) {
            copyLabel
        }
        .buttonStyle(.plain)
    }

    private var copyLabel: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Image(systemName: copied ? "checkmark" : "doc.on.doc").font(.caption2)
            Text(copied ? "Copied" : "Copy").font(WorkshopTokens.Typography.captionBold)
        }
        .foregroundStyle(copied ? WorkshopTokens.Surface.success : WorkshopTokens.Surface.textSecondary)
    }

    private var attributedCode: AttributedString {
        let resolved = tokens ?? UIMarkdownParser.tokenize(code: code, language: language)
        var result = AttributedString()
        for token in resolved {
            var segment = AttributedString(token.text)
            segment.foregroundColor = color(for: token.kind)
            result.append(segment)
        }
        return result
    }

    private func color(for kind: UITokenKind) -> Color {
        switch kind {
        case .plain: WorkshopTokens.Surface.textPrimary
        case .keyword: WorkshopTokens.Surface.tokenKeyword
        case .string: WorkshopTokens.Surface.tokenString
        case .number: WorkshopTokens.Surface.tokenNumber
        case .type: WorkshopTokens.Surface.tokenType
        case .comment: WorkshopTokens.Surface.tokenComment
        case .punctuation: WorkshopTokens.Surface.tokenPunctuation
        }
    }

    private func copyCode() {
        if let onCopy {
            onCopy(code)
        } else {
            envCopyAction?(code)
        }
        copied = true
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            copied = false
        }
    }
}
