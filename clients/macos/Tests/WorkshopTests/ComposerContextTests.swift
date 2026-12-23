import Testing

@testable import WorkshopCore

struct ComposerContextTests {
    @Test func repoBasenameHandlesNestedTrailingAndWindowsPaths() {
        #expect(ComposerContext.repoBasename(from: "/Users/dev/work/atlas") == "atlas")
        #expect(ComposerContext.repoBasename(from: "/Users/dev/work/atlas///") == "atlas")
        #expect(ComposerContext.repoBasename(from: "C:\\work\\workshop\\") == "workshop")
        #expect(ComposerContext.repoBasename(from: "/") == nil)
        #expect(ComposerContext.repoBasename(from: "   ") == nil)
        #expect(ComposerContext.repoBasename(from: nil) == nil)
    }

    @Test func scopeLabelFallsBackToSecretary() {
        #expect(ComposerContext.scopeLabel(repoRoot: "/projects/atlas/", worktreePath: "/worktrees/a") == "atlas")
        #expect(ComposerContext.scopeLabel(repoRoot: nil, worktreePath: "/worktrees/cache/") == "cache")
        #expect(ComposerContext.scopeLabel(repoRoot: nil, worktreePath: nil, cwd: "/tmp/demo") == "demo")
        #expect(ComposerContext.scopeLabel(repoRoot: nil, worktreePath: nil, cwd: nil) == "Global Secretary")
        #expect(ComposerContext.scopeLabel(repoRoot: "/projects/atlas", isSecretary: true) == "Global Secretary")
    }

    @Test func placeholderFormatsTargetsAndFallbacks() {
        #expect(
            ComposerContext.placeholder(groupTitle: "Release readiness", agentName: "Ada")
                == "Message Release readiness · Ada"
        )
        #expect(
            ComposerContext.placeholder(groupTitle: "Release readiness", agentName: "Ada", isSteer: true)
                == "Steer Release readiness · Ada"
        )
        #expect(ComposerContext.placeholder(groupTitle: "  ", agentName: "Ada") == "Message Ada")
        #expect(
            ComposerContext.placeholder(groupTitle: "Release readiness", agentName: nil) == "Message Release readiness")
        #expect(ComposerContext.placeholder(groupTitle: nil, agentName: nil) == "Prompt agent")
        #expect(ComposerContext.placeholder(groupTitle: nil, agentName: nil, isSteer: true) == "Steer active turn")
        #expect(
            ComposerContext.placeholder(groupTitle: "Release readiness", agentName: "Ada", mode: "board")
                == "Message Release readiness"
        )
        #expect(ComposerContext.placeholder(groupTitle: nil, agentName: nil, mode: "board") == "Post to board")
    }
}
