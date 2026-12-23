import Foundation
import Testing

@testable import WorkshopKit

struct ComputeEngineTests {
    @Test func payloadEngineDecodesPrettyPrintsAndDiffs() async throws {
        let engine = PayloadEngine()
        let raw = Data(#"{"group":{"id":"g1","title":"Demo"}}"#.utf8)
        let detail = try await engine.decodeGroupDetail(from: raw)
        #expect(detail.group.id == "g1")

        let pretty = await engine.prettyJSON(#"{"b":1,"a":2}"#)
        #expect(pretty.contains("\n"))
        #expect(pretty.range(of: "\"a\"")!.lowerBound < pretty.range(of: "\"b\"")!.lowerBound)
        #expect(await engine.prettyJSON("not json") == "not json")
        #expect(await engine.prettyJSON(nil) == "No raw payload recorded.")

        let diff = await engine.diffLines(old: "a\nb\nc", new: "a\nx\nc")
        #expect(diff.contains { $0.kind == .removed && $0.text == "b" })
        #expect(diff.contains { $0.kind == .added && $0.text == "x" })
        #expect(diff.contains { $0.kind == .context && $0.text == "a" })
    }

    @Test func markdownEngineParsesAllBlockTypesAndUnclosedFence() async {
        let engine = MarkdownEngine()
        let md = [
            "# Title",
            "First line",
            "Second line",
            "> A quoted note",
            "- Alpha",
            "- Beta",
            "---",
            "```swift",
            "let count: Int = 42",
            "```",
        ].joined(separator: "\n")

        let blocks = await engine.parse(md)
        #expect(blocks.count == 6)
        #expect(blocks[0] == .heading(level: 1, text: "Title"))
        #expect(blocks[1] == .paragraph(text: "First line\nSecond line"))
        #expect(blocks[2] == .quote(text: "A quoted note"))
        #expect(blocks[3] == .list(items: ["Alpha", "Beta"]))
        #expect(blocks[4] == .divider)

        guard case .code(let lang, let code, let tokens) = blocks[5] else {
            Issue.record("Expected code block")
            return
        }
        #expect(lang == "swift")
        #expect(code == "let count: Int = 42")
        #expect(tokens.contains(SyntaxToken(kind: .keyword, text: "let")))
        #expect(tokens.contains(SyntaxToken(kind: .type, text: "Int")))
        #expect(tokens.contains(SyntaxToken(kind: .number, text: "42")))

        let streaming = await engine.parse("```rust\nfn main() { let s = \"hi\"; }")
        guard case .code(let rustLang, _, let rustTokens) = streaming.first else {
            Issue.record("Expected streaming code block")
            return
        }
        #expect(rustLang == "rust")
        #expect(rustTokens.contains(SyntaxToken(kind: .keyword, text: "fn")))
        #expect(rustTokens.contains(SyntaxToken(kind: .string, text: "\"hi\"")))
    }

    @Test func syntaxTokenizerRecognizesCommentsAndHashLanguages() async {
        let engine = MarkdownEngine()
        let swiftTokens = await engine.tokenize(code: "let x = 1 " + "/" + "/ note", language: "swift")
        #expect(swiftTokens.contains { $0.kind == .comment })

        let pyTokens = await engine.tokenize(code: "def run(): # demo", language: "python")
        #expect(pyTokens.contains(SyntaxToken(kind: .keyword, text: "def")))
        #expect(pyTokens.contains { $0.kind == .comment })
    }
}
