import Foundation

public enum UITokenKind: String, Sendable, Equatable, Codable, CaseIterable {
    case plain
    case keyword
    case string
    case number
    case type
    case comment
    case punctuation
}

public struct UISyntaxToken: Sendable, Equatable, Codable, Identifiable {
    public let id: String
    public let kind: UITokenKind
    public let text: String

    public init(id: String = UUID().uuidString, kind: UITokenKind, text: String) {
        self.id = id
        self.kind = kind
        self.text = text
    }
}

public enum UIBlock: Sendable, Equatable, Identifiable {
    case heading(id: String, level: Int, text: String)
    case paragraph(id: String, text: String)
    case code(id: String, language: String?, code: String, tokens: [UISyntaxToken])
    case quote(id: String, text: String)
    case list(id: String, items: [String], ordered: Bool)
    case divider(id: String)

    public var id: String {
        switch self {
        case .heading(let id, _, _): id
        case .paragraph(let id, _): id
        case .code(let id, _, _, _): id
        case .quote(let id, _): id
        case .list(let id, _, _): id
        case .divider(let id): id
        }
    }
}
