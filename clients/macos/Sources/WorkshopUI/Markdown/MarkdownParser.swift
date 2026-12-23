import Foundation

public enum UIMarkdownParser {
    private static let keywords: Set<String> = [
        "actor", "async", "await", "case", "class", "const", "def", "else", "enum", "export",
        "extension", "false", "fn", "for", "func", "guard", "if", "impl", "import", "in",
        "init", "let", "match", "mut", "nil", "null", "override", "private", "pub", "public",
        "return", "self", "Self", "static", "struct", "switch", "throw", "throws", "true",
        "try", "type", "var", "where", "while",
    ]

    public static func parse(_ markdown: String) -> [UIBlock] {
        let lines = markdown.replacingOccurrences(of: "\r\n", with: "\n").split(
            separator: "\n", omittingEmptySubsequences: false
        ).map(String.init)
        var blocks: [UIBlock] = []
        var index = 0
        var counter = 0

        func nextId(_ prefix: String) -> String {
            counter += 1
            return "\(prefix)-\(counter)"
        }

        while index < lines.count {
            let line = lines[index]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty {
                index += 1
                continue
            }
            if trimmed.hasPrefix("```") {
                let block = consumeCodeBlock(lines: lines, index: &index, id: nextId("code"))
                blocks.append(block)
                continue
            }
            if isDivider(trimmed) {
                blocks.append(.divider(id: nextId("div")))
                index += 1
                continue
            }
            if let heading = parseHeading(trimmed) {
                blocks.append(.heading(id: nextId("h"), level: heading.level, text: heading.text))
                index += 1
                continue
            }
            if trimmed.hasPrefix(">") {
                blocks.append(consumeQuote(lines: lines, index: &index, id: nextId("q")))
                continue
            }
            if let item = parseListItem(trimmed) {
                blocks.append(consumeList(lines: lines, index: &index, first: item, id: nextId("list")))
                continue
            }
            blocks.append(consumeParagraph(lines: lines, index: &index, id: nextId("p")))
        }
        return blocks
    }

    private static func consumeQuote(lines: [String], index: inout Int, id: String) -> UIBlock {
        var quoteLines: [String] = []
        while index < lines.count && lines[index].trimmingCharacters(in: .whitespaces).hasPrefix(">") {
            let raw = lines[index].trimmingCharacters(in: .whitespaces).dropFirst()
            quoteLines.append(raw.trimmingCharacters(in: .whitespaces))
            index += 1
        }
        return .quote(id: id, text: quoteLines.joined(separator: "\n"))
    }

    private static func consumeList(
        lines: [String],
        index: inout Int,
        first: (ordered: Bool, text: String),
        id: String
    ) -> UIBlock {
        var items: [String] = [first.text]
        let ordered = first.ordered
        index += 1
        while index < lines.count {
            let nextTrimmed = lines[index].trimmingCharacters(in: .whitespaces)
            guard let nextItem = parseListItem(nextTrimmed), nextItem.ordered == ordered else { break }
            items.append(nextItem.text)
            index += 1
        }
        return .list(id: id, items: items, ordered: ordered)
    }

    private static func consumeParagraph(lines: [String], index: inout Int, id: String) -> UIBlock {
        var paragraphLines: [String] = [lines[index]]
        index += 1
        while index < lines.count {
            let candidate = lines[index].trimmingCharacters(in: .whitespaces)
            if candidate.isEmpty || isBlockStart(candidate) { break }
            paragraphLines.append(lines[index])
            index += 1
        }
        return .paragraph(id: id, text: paragraphLines.joined(separator: "\n"))
    }

    public static func tokenize(code: String, language: String?) -> [UISyntaxToken] {
        let lang = (language ?? "").lowercased()
        let hashComments = ["python", "py", "sh", "bash", "zsh", "yaml", "yml", "toml", "ruby"].contains(lang)
        let chars = Array(code)
        var tokens: [UISyntaxToken] = []
        var index = 0
        var counter = 0

        func emit(_ kind: UITokenKind, _ start: Int, _ end: Int) {
            guard end > start else { return }
            counter += 1
            tokens.append(UISyntaxToken(id: "t-\(counter)", kind: kind, text: String(chars[start..<end])))
        }

        while index < chars.count {
            let ch = chars[index]
            if isLineCommentStart(chars, at: index, hashComments: hashComments) {
                let start = index
                while index < chars.count && chars[index] != "\n" { index += 1 }
                emit(.comment, start, index)
                continue
            }
            if ch == "\"" || ch == "'" {
                let start = index
                index = advanceString(chars, from: index)
                emit(.string, start, index)
                continue
            }
            if ch.isNumber {
                let start = index
                while index < chars.count && isNumberChar(chars[index]) { index += 1 }
                emit(.number, start, index)
                continue
            }
            if ch.isLetter || ch == "_" || ch == "@" {
                let start = index
                index += 1
                while index < chars.count && isIdentChar(chars[index]) { index += 1 }
                let word = String(chars[start..<index])
                emit(classifyWord(word), start, index)
                continue
            }
            if ch.isWhitespace {
                let start = index
                while index < chars.count && chars[index].isWhitespace { index += 1 }
                emit(.plain, start, index)
                continue
            }
            emit(.punctuation, index, index + 1)
            index += 1
        }
        return tokens
    }

    private static func isNumberChar(_ ch: Character) -> Bool {
        ch.isNumber || ch == "." || ch == "_"
    }

    private static func isIdentChar(_ ch: Character) -> Bool {
        ch.isLetter || ch.isNumber || ch == "_"
    }

    private static func advanceString(_ chars: [Character], from start: Int) -> Int {
        let quote = chars[start]
        var index = start + 1
        while index < chars.count {
            if chars[index] == "\\" && index + 1 < chars.count {
                index += 2
                continue
            }
            let current = chars[index]
            index += 1
            if current == quote { break }
        }
        return index
    }

    private static func consumeCodeBlock(lines: [String], index: inout Int, id: String) -> UIBlock {
        let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
        let lang = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
        var codeLines: [String] = []
        index += 1
        while index < lines.count && !lines[index].trimmingCharacters(in: .whitespaces).hasPrefix("```") {
            codeLines.append(lines[index])
            index += 1
        }
        if index < lines.count { index += 1 }
        let code = codeLines.joined(separator: "\n")
        let language = lang.isEmpty ? nil : lang
        return .code(id: id, language: language, code: code, tokens: tokenize(code: code, language: language))
    }

    private static func isLineCommentStart(_ chars: [Character], at index: Int, hashComments: Bool) -> Bool {
        if hashComments && chars[index] == "#" { return true }
        return chars[index] == "/" && index + 1 < chars.count && chars[index + 1] == "/"
    }

    private static func classifyWord(_ word: String) -> UITokenKind {
        if keywords.contains(word) || word.hasPrefix("@") { return .keyword }
        if let first = word.first, first.isUppercase { return .type }
        return .plain
    }

    private static func isDivider(_ line: String) -> Bool {
        line == "---" || line == "***" || line == "___"
    }

    private static func parseHeading(_ line: String) -> (level: Int, text: String)? {
        var level = 0
        for ch in line {
            if ch == "#" {
                level += 1
            } else {
                break
            }
        }
        guard (1...6).contains(level) else { return nil }
        let remainder = line.dropFirst(level)
        guard remainder.first == " " else { return nil }
        return (level, remainder.trimmingCharacters(in: .whitespaces))
    }

    private static func parseListItem(_ line: String) -> (ordered: Bool, text: String)? {
        if line.hasPrefix("- ") || line.hasPrefix("* ") {
            return (false, String(line.dropFirst(2)))
        }
        var digits = 0
        for ch in line {
            if ch.isNumber {
                digits += 1
            } else {
                break
            }
        }
        guard digits > 0 else { return nil }
        let rest = line.dropFirst(digits)
        guard rest.hasPrefix(". ") else { return nil }
        return (true, String(rest.dropFirst(2)))
    }

    private static func isBlockStart(_ line: String) -> Bool {
        line.hasPrefix("```") || line.hasPrefix(">") || isDivider(line) || parseHeading(line) != nil
            || parseListItem(line) != nil
    }
}
