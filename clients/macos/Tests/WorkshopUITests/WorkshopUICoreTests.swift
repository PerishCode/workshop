import SwiftUI
import Testing

@testable import WorkshopUI

@Suite("WorkshopUI Core")
struct WorkshopUICoreTests {
    @Test("Tokens expose ordered spacing and radius scales")
    func tokensOrdering() {
        #expect(WorkshopTokens.Spacing.xxs < WorkshopTokens.Spacing.xs)
        #expect(WorkshopTokens.Spacing.xs < WorkshopTokens.Spacing.sm)
        #expect(WorkshopTokens.Spacing.sm < WorkshopTokens.Spacing.md)
        #expect(WorkshopTokens.Spacing.md < WorkshopTokens.Spacing.lg)
        #expect(WorkshopTokens.Radius.sm < WorkshopTokens.Radius.md)
        #expect(WorkshopTokens.Radius.md < WorkshopTokens.Radius.lg)
        #expect(WorkshopTokens.Radius.lg < WorkshopTokens.Radius.pill)
    }

    @Test("Markdown parser handles headings, quotes, lists, dividers, paragraphs, and code")
    func markdownParsing() {
        let sample = """
            # Release Notes

            First line of paragraph.
            Second line of paragraph.

            > A quoted note.

            - Alpha
            - Beta

            1. Step one
            2. Step two

            ---

            ```swift
            let count = 42
            ```
            """
        let blocks = UIMarkdownParser.parse(sample)
        #expect(blocks.count == 7)
        if case .heading(_, let level, let text) = blocks[0] {
            #expect(level == 1)
            #expect(text == "Release Notes")
        } else {
            Issue.record("Expected heading block at index 0")
        }
        if case .paragraph(_, let text) = blocks[1] {
            #expect(text.contains("First line"))
            #expect(text.contains("Second line"))
        } else {
            Issue.record("Expected paragraph block at index 1")
        }
        if case .quote(_, let text) = blocks[2] {
            #expect(text == "A quoted note.")
        } else {
            Issue.record("Expected quote block at index 2")
        }
        if case .list(_, let items, let ordered) = blocks[3] {
            #expect(!ordered)
            #expect(items == ["Alpha", "Beta"])
        } else {
            Issue.record("Expected unordered list block at index 3")
        }
        if case .list(_, let items, let ordered) = blocks[4] {
            #expect(ordered)
            #expect(items == ["Step one", "Step two"])
        } else {
            Issue.record("Expected ordered list block at index 4")
        }
        if case .divider = blocks[5] {
        } else {
            Issue.record("Expected divider block at index 5")
        }
        if case .code(_, let language, let code, let tokens) = blocks[6] {
            #expect(language == "swift")
            #expect(code == "let count = 42")
            #expect(tokens.contains(where: { $0.kind == .keyword && $0.text == "let" }))
            #expect(tokens.contains(where: { $0.kind == .number && $0.text == "42" }))
        } else {
            Issue.record("Expected code block at index 6")
        }
    }

    @Test("Markdown parser tolerates unclosed streaming code fences")
    func markdownStreamingFence() {
        let partial = "```python\n# note\nvalue = \"hello\""
        let blocks = UIMarkdownParser.parse(partial)
        #expect(blocks.count == 1)
        if case .code(_, let language, _, let tokens) = blocks[0] {
            #expect(language == "python")
            #expect(tokens.contains(where: { $0.kind == .comment }))
            #expect(tokens.contains(where: { $0.kind == .string }))
        } else {
            Issue.record("Expected code block")
        }
    }

    @Test("Diff parser classifies lines and counts stats")
    func diffParsing() {
        let diff = """
            @@ -1,2 +1,3 @@
             let a = 1
            -let b = 2
            +let b = 3
            +let c = 4
            """
        let lines = DiffParser.parse(diff)
        let stats = DiffParser.stats(lines)
        #expect(lines.first?.kind == .header)
        #expect(stats.added == 2)
        #expect(stats.removed == 1)
    }

    @Test("Decision and security card helpers match contract rules")
    @MainActor
    func cardHelpers() {
        #expect(DecisionCardView.continueButtonStyle(discuss: true) == .primary)
        #expect(DecisionCardView.continueButtonStyle(discuss: false) == .secondary)
        #expect(!DecisionCardView.needsExpandToggle(facts: "Short summary."))
        #expect(DecisionCardView.needsExpandToggle(facts: "Line one\nLine two"))
        #expect(SecurityAlertCardView.formattedRuleBadge("Prompt_Injection") == "rule: prompt_injection")
        #expect(SecurityAlertCardView.severityTone("critical") == .danger)
        #expect(SecurityAlertCardView.severityTone("warn") == .warning)
        #expect(SecurityAlertCardView.severityTone("info") == .info)
        #expect(ToolCallStatus.failed.badgeTone == .danger)
        #expect(ToolCallStatus.completed.badgeTone == .success)
    }

    @Test("Anchor sink reports frame data and invokes registered action")
    func anchorSinkInvocation() async {
        final class Box: @unchecked Sendable {
            var reported: [AnchorFrameData] = []
            var removed: [String] = []
            var handler: (@MainActor (String, String?) async -> Bool)?
        }
        let box = Box()
        let sink = AnchorSink(
            report: { box.reported.append($0) },
            remove: { box.removed.append($0) },
            registerAction: { _, action in box.handler = action }
        )
        let frame = AnchorFrameData(
            id: "gallery.button",
            role: "button",
            label: "Run",
            bounds: CGRect(x: 10, y: 20, width: 80, height: 28)
        )
        sink.report(frame)
        sink.registerAction("gallery.button") { action, value in
            action == "click" && value == "ok"
        }
        sink.remove("gallery.button")
        #expect(box.reported == [frame])
        #expect(box.removed == ["gallery.button"])
        let invoked = await box.handler?("click", "ok")
        #expect(invoked == true)
    }
}
