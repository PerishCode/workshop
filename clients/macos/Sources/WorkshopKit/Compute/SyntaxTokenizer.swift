import Foundation

enum SyntaxTokenizer {
    private static let punctuationChars = Set("{}[]().,:;=+-*/<>!&|?~^%@")
    private static let hashCommentLanguages = Set(["python", "py", "sh", "bash", "zsh", "shell", "yaml", "yml", "toml"])

    private static let keywords: [String: Set<String>] = [
        "swift": [
            "import", "struct", "class", "actor", "enum", "protocol", "extension", "func", "let", "var",
            "public", "private", "internal", "fileprivate", "static", "return", "guard", "if", "else",
            "switch", "case", "default", "for", "in", "while", "repeat", "do", "try", "catch", "throw",
            "throws", "async", "await", "true", "false", "nil", "self", "Self", "some", "any", "init", "mutating",
        ],
        "rust": [
            "fn", "let", "mut", "struct", "enum", "impl", "trait", "pub", "use", "mod", "match", "if",
            "else", "for", "in", "while", "loop", "return", "async", "await", "true", "false", "self", "Self",
            "where", "type", "const", "move", "ref", "unsafe", "extern",
        ],
        "ts": [
            "import", "export", "from", "const", "let", "var", "function", "return", "if", "else",
            "switch", "case", "default", "for", "of", "in", "while", "try", "catch", "throw", "async",
            "await", "class", "interface", "type", "enum", "new", "true", "false", "null", "undefined", "this",
        ],
        "python": [
            "def", "class", "import", "from", "return", "if", "elif", "else", "for", "in", "while",
            "try", "except", "finally", "with", "as", "pass", "break", "continue", "and", "or", "not",
            "True", "False", "None", "async", "await", "yield", "lambda",
        ],
        "json": ["true", "false", "null"],
        "sh": [
            "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "case", "esac", "while",
            "export", "local", "return", "exit", "echo", "cd", "set",
        ],
    ]

    static func tokenize(code: String, language: String?) -> [SyntaxToken] {
        let normalized = normalizeLanguage(language)
        let keywordSet = keywords[normalized] ?? keywords["swift"]!
        let usesHashComment = hashCommentLanguages.contains(language?.lowercased() ?? "")
        let chars = Array(code)
        var tokens: [SyntaxToken] = []
        var index = 0
        while index < chars.count {
            let token = nextToken(
                in: chars,
                at: &index,
                keywords: keywordSet,
                usesHashComment: usesHashComment
            )
            appendMerged(token, to: &tokens)
        }
        return tokens
    }

    private static func nextToken(
        in chars: [Character],
        at index: inout Int,
        keywords: Set<String>,
        usesHashComment: Bool
    ) -> SyntaxToken {
        let ch = chars[index]
        if ch.isWhitespace {
            return consumeWhile(in: chars, at: &index, kind: .plain) { $0.isWhitespace }
        }
        if let commentToken = consumeComment(in: chars, at: &index, usesHashComment: usesHashComment) {
            return commentToken
        }
        if ch == "\"" || ch == "'" {
            return consumeString(in: chars, at: &index, quote: ch)
        }
        if ch.isNumber {
            return consumeNumber(in: chars, at: &index)
        }
        if isIdentStart(ch) {
            return consumeIdentifier(in: chars, at: &index, keywords: keywords)
        }
        index += 1
        let kind: TokenKind = punctuationChars.contains(ch) ? .punctuation : .plain
        return SyntaxToken(kind: kind, text: String(ch))
    }

    private static func consumeComment(
        in chars: [Character],
        at index: inout Int,
        usesHashComment: Bool
    ) -> SyntaxToken? {
        let ch = chars[index]
        let next = index + 1 < chars.count ? chars[index + 1] : nil
        if (ch == "/" && next == "/") || (usesHashComment && ch == "#") {
            return consumeWhile(in: chars, at: &index, kind: .comment) { $0 != "\n" }
        }
        if ch == "/" && next == "*" {
            return consumeBlockComment(in: chars, at: &index)
        }
        return nil
    }

    private static func consumeBlockComment(in chars: [Character], at index: inout Int) -> SyntaxToken {
        let start = index
        index += 2
        while index + 1 < chars.count {
            if chars[index] == "*" && chars[index + 1] == "/" {
                index += 2
                return SyntaxToken(kind: .comment, text: String(chars[start..<index]))
            }
            index += 1
        }
        index = chars.count
        return SyntaxToken(kind: .comment, text: String(chars[start..<index]))
    }

    private static func consumeString(in chars: [Character], at index: inout Int, quote: Character) -> SyntaxToken {
        let start = index
        index += 1
        while index < chars.count {
            let current = chars[index]
            if current == "\\" && index + 1 < chars.count {
                index += 2
                continue
            }
            index += 1
            if current == quote { break }
        }
        return SyntaxToken(kind: .string, text: String(chars[start..<index]))
    }

    private static func consumeNumber(in chars: [Character], at index: inout Int) -> SyntaxToken {
        let start = index
        var seenDot = false
        while index < chars.count {
            let current = chars[index]
            if current == "." && !seenDot && index + 1 < chars.count && chars[index + 1].isNumber {
                seenDot = true
                index += 1
                continue
            }
            if !current.isHexDigit && current != "_" && current != "x" && current != "X" { break }
            index += 1
        }
        return SyntaxToken(kind: .number, text: String(chars[start..<index]))
    }

    private static func consumeIdentifier(
        in chars: [Character],
        at index: inout Int,
        keywords: Set<String>
    ) -> SyntaxToken {
        let start = index
        while index < chars.count && isIdentPart(chars[index]) {
            index += 1
        }
        let word = String(chars[start..<index])
        if keywords.contains(word) { return SyntaxToken(kind: .keyword, text: word) }
        if let first = word.first, first.isUppercase, word.count > 1 || first.isLetter {
            if first.isUppercase { return SyntaxToken(kind: .type, text: word) }
        }
        return SyntaxToken(kind: .plain, text: word)
    }

    private static func consumeWhile(
        in chars: [Character],
        at index: inout Int,
        kind: TokenKind,
        predicate: (Character) -> Bool
    ) -> SyntaxToken {
        let start = index
        while index < chars.count && predicate(chars[index]) {
            index += 1
        }
        return SyntaxToken(kind: kind, text: String(chars[start..<index]))
    }

    private static func appendMerged(_ token: SyntaxToken, to tokens: inout [SyntaxToken]) {
        guard !token.text.isEmpty else { return }
        if let last = tokens.last, last.kind == token.kind, token.kind == .plain {
            tokens[tokens.count - 1] = SyntaxToken(kind: .plain, text: last.text + token.text)
            return
        }
        tokens.append(token)
    }

    private static func normalizeLanguage(_ language: String?) -> String {
        switch language?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "rs", "rust": "rust"
        case "ts", "typescript", "tsx", "js", "javascript", "jsx": "ts"
        case "py", "python": "python"
        case "json": "json"
        case "sh", "bash", "zsh", "shell": "sh"
        default: "swift"
        }
    }

    private static func isIdentStart(_ ch: Character) -> Bool {
        ch.isLetter || ch == "_"
    }

    private static func isIdentPart(_ ch: Character) -> Bool {
        ch.isLetter || ch.isNumber || ch == "_"
    }
}
