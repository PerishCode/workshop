import SwiftUI
import WorkshopKit
import WorkshopUI

public struct SessionMessageRow: View {
    let post: PostRecord

    public init(post: PostRecord) {
        self.post = post
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            header
            content
        }
        .padding(WorkshopTokens.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .uiAnchor(id: "board.post.\(post.id)", role: "row", label: post.authorLabel ?? "Message")
    }

    private var header: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Text(post.authorLabel ?? "Participant")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
            if let seq = post.seq {
                Text("#\(seq)").font(WorkshopTokens.Typography.monoSmall).foregroundStyle(.tertiary)
            }
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if let created = post.createdAt, !created.isEmpty {
                Text(created).font(WorkshopTokens.Typography.monoSmall).foregroundStyle(.tertiary).lineLimit(1)
            }
        }
    }

    @ViewBuilder
    private var content: some View {
        if let toolPayload = extractFencedBlock(prefix: "```tool", body: post.body) {
            ToolCallCardView(name: "Tool Call", status: .completed, output: toolPayload)
        } else if let diffPayload = extractFencedBlock(prefix: "```diff", body: post.body) {
            DiffCardView(filePath: "Patch Diff", unifiedDiff: diffPayload)
        } else {
            StreamingMarkdownView(markdown: post.body)
        }
    }

    private func extractFencedBlock(prefix: String, body: String) -> String? {
        let trimmed = body.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix(prefix), trimmed.hasSuffix("```") else { return nil }
        let inner = trimmed.dropFirst(prefix.count).dropLast(3)
        return String(inner).trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
