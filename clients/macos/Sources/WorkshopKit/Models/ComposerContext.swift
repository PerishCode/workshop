import Foundation

public enum ComposerContext {
    public static func repoBasename(from raw: String?) -> String? {
        guard let raw else { return nil }
        let parts =
            raw
            .split(whereSeparator: { $0 == "/" || $0 == "\\" })
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        return parts.last
    }

    public static func scopeLabel(
        repoRoot: String? = nil,
        worktreePath: String? = nil,
        cwd: String? = nil,
        isSecretary: Bool = false
    ) -> String {
        if isSecretary {
            return "Global Secretary"
        }
        for candidate in [repoRoot, worktreePath, cwd] {
            if let name = repoBasename(from: candidate) {
                return name
            }
        }
        return "Global Secretary"
    }

    public static func placeholder(
        groupTitle: String?,
        agentName: String?,
        mode: String = "agent",
        isSteer: Bool = false
    ) -> String {
        let group = trimmed(groupTitle)
        let agent = trimmed(agentName)
        if mode == "board" {
            if let group { return "Message \(group)" }
            return "Post to board"
        }
        let target: String? =
            switch (group, agent) {
            case (let g?, let a?): "\(g) · \(a)"
            case (nil, let a?): a
            case (let g?, nil): g
            case (nil, nil): nil
            }
        if let target {
            return isSteer ? "Steer \(target)" : "Message \(target)"
        }
        return isSteer ? "Steer active turn" : "Prompt agent"
    }

    private static func trimmed(_ value: String?) -> String? {
        guard let value else { return nil }
        let clean = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return clean.isEmpty ? nil : clean
    }
}
