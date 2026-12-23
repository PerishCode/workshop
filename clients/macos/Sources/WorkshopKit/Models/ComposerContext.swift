import Foundation

public enum ComposerContext {
    public static func repoBasename(from raw: String?) -> String? {
        guard let raw else { return nil }
        return pathSegments(raw).last
    }

    public static func scopeLabel(
        repoRoot: String? = nil,
        worktreePath: String? = nil,
        cwd: String? = nil
    ) -> String? {
        for candidate in [repoRoot, worktreePath, cwd] {
            guard let candidate, !isInternalPath(candidate) else { continue }
            guard let name = repoBasename(from: candidate), !isUUID(name) else { continue }
            return name
        }
        return nil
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

    private static func pathSegments(_ raw: String) -> [String] {
        raw
            .split(whereSeparator: { $0 == "/" || $0 == "\\" })
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
    }

    private static func isInternalPath(_ raw: String) -> Bool {
        let parts = pathSegments(raw).map { $0.lowercased() }
        guard parts.count >= 3 else { return false }
        for index in 0...(parts.count - 3) {
            if parts[index] == "state" && parts[index + 1] == "workshop" && parts[index + 2] == "groups" {
                return true
            }
        }
        return false
    }

    private static func isUUID(_ value: String) -> Bool {
        UUID(uuidString: value) != nil
    }

    private static func trimmed(_ value: String?) -> String? {
        guard let value else { return nil }
        let clean = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return clean.isEmpty ? nil : clean
    }
}
