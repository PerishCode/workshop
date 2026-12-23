import Foundation

public enum TokenKind: String, Codable, Sendable, Equatable {
    case plain
    case keyword
    case string
    case number
    case type
    case comment
    case punctuation
}

public struct SyntaxToken: Codable, Sendable, Equatable {
    public let kind: TokenKind
    public let text: String

    public init(kind: TokenKind, text: String) {
        self.kind = kind
        self.text = text
    }
}

public enum MarkdownBlock: Codable, Sendable, Equatable {
    case heading(level: Int, text: String)
    case paragraph(text: String)
    case code(language: String?, code: String, tokens: [SyntaxToken])
    case quote(text: String)
    case list(items: [String])
    case divider
}

public struct DiffLine: Codable, Sendable, Equatable {
    public enum Kind: String, Codable, Sendable, Equatable {
        case context
        case added
        case removed
    }

    public let kind: Kind
    public let text: String
    public let oldLine: Int?
    public let newLine: Int?

    public init(kind: Kind, text: String, oldLine: Int? = nil, newLine: Int? = nil) {
        self.kind = kind
        self.text = text
        self.oldLine = oldLine
        self.newLine = newLine
    }
}
