import Foundation

public actor MarkdownEngine {
    public init() {}

    public func tokenize(code: String, language: String?) -> [SyntaxToken] {
        SyntaxTokenizer.tokenize(code: code, language: language)
    }

    public func parse(_ markdown: String) -> [MarkdownBlock] {
        let lines = markdown.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        var blocks: [MarkdownBlock] = []
        var index = 0
        while index < lines.count {
            let line = lines[index]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty {
                index += 1
                continue
            }
            if let fence = parseFenceHeader(trimmed) {
                blocks.append(consumeCodeBlock(lines: lines, index: &index, language: fence))
                continue
            }
            if isDivider(trimmed) {
                blocks.append(.divider)
                index += 1
                continue
            }
            if let heading = parseHeading(trimmed) {
                blocks.append(heading)
                index += 1
                continue
            }
            if trimmed.hasPrefix(">") {
                blocks.append(consumeQuote(lines: lines, index: &index))
                continue
            }
            if parseListItem(trimmed) != nil {
                blocks.append(consumeList(lines: lines, index: &index))
                continue
            }
            blocks.append(consumeParagraph(lines: lines, index: &index))
        }
        return blocks
    }

    private func parseFenceHeader(_ trimmed: String) -> String?? {
        guard trimmed.hasPrefix("```") else { return nil }
        let lang = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
        return .some(lang.isEmpty ? nil : lang)
    }

    private func consumeCodeBlock(lines: [String], index: inout Int, language: String?) -> MarkdownBlock {
        index += 1
        var codeLines: [String] = []
        while index < lines.count {
            let line = lines[index]
            if line.trimmingCharacters(in: .whitespaces).hasPrefix("```") {
                index += 1
                break
            }
            codeLines.append(line)
            index += 1
        }
        let code = codeLines.joined(separator: "\n")
        let tokens = SyntaxTokenizer.tokenize(code: code, language: language)
        return .code(language: language, code: code, tokens: tokens)
    }

    private func isDivider(_ trimmed: String) -> Bool {
        guard trimmed.count >= 3 else { return false }
        let stripped = trimmed.replacingOccurrences(of: " ", with: "")
        guard stripped.count >= 3 else { return false }
        let first = stripped.first!
        return (first == "-" || first == "*" || first == "_") && stripped.allSatisfy { $0 == first }
    }

    private func parseHeading(_ trimmed: String) -> MarkdownBlock? {
        var level = 0
        for ch in trimmed {
            if ch == "#" {
                level += 1
            } else {
                break
            }
        }
        guard (1...6).contains(level) else { return nil }
        let rest = trimmed.dropFirst(level)
        guard rest.first == " " || rest.isEmpty else { return nil }
        return .heading(level: level, text: rest.trimmingCharacters(in: .whitespaces))
    }

    private func consumeQuote(lines: [String], index: inout Int) -> MarkdownBlock {
        var parts: [String] = []
        while index < lines.count {
            let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
            guard trimmed.hasPrefix(">") else { break }
            let body = String(trimmed.dropFirst()).trimmingCharacters(in: .whitespaces)
            parts.append(body)
            index += 1
        }
        return .quote(text: parts.joined(separator: "\n"))
    }

    private func parseListItem(_ trimmed: String) -> String? {
        for prefix in ["- ", "* ", "+ "] where trimmed.hasPrefix(prefix) {
            return String(trimmed.dropFirst(prefix.count))
        }
        guard let dot = trimmed.firstIndex(of: "."), dot != trimmed.startIndex else { return nil }
        let digits = trimmed[..<dot]
        guard digits.allSatisfy(\.isNumber) else { return nil }
        let afterDot = trimmed.index(after: dot)
        guard afterDot < trimmed.endIndex, trimmed[afterDot] == " " else { return nil }
        return String(trimmed[trimmed.index(after: afterDot)...])
    }

    private func consumeList(lines: [String], index: inout Int) -> MarkdownBlock {
        var items: [String] = []
        while index < lines.count {
            let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
            guard let item = parseListItem(trimmed) else { break }
            items.append(item)
            index += 1
        }
        return .list(items: items)
    }

    private func consumeParagraph(lines: [String], index: inout Int) -> MarkdownBlock {
        var parts: [String] = []
        while index < lines.count {
            let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty || isBlockStart(trimmed) { break }
            parts.append(trimmed)
            index += 1
        }
        return .paragraph(text: parts.joined(separator: "\n"))
    }

    private func isBlockStart(_ trimmed: String) -> Bool {
        parseFenceHeader(trimmed) != nil || isDivider(trimmed) || parseHeading(trimmed) != nil
            || trimmed.hasPrefix(">") || parseListItem(trimmed) != nil
    }
}
