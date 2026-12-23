import SwiftUI

enum GallerySamples {
    static let streamingMarkdown = """
        ### Streaming response

        Workshop keeps rendering off the main actor and surfaces **structured output** as blocks arrive.

        > Keep components compact, semantic, and composable across light and dark modes.

        - Semantic surface tokens only
        - Collapsible tool call and diff cards
        - Neutral open-source fixtures

        ```swift
        func selectGroup(id: String) -> String {
            let trimmed = id.trimmingCharacters(in: .whitespaces)
            return trimmed.isEmpty ? "default" : trimmed
        }
        ```
        """

    static let sampleCode = """
        public struct SampleConfig: Sendable {
            public let maxItems = 40
            public let label = "workspace"
        }
        """

    static let sampleDiff = """
        --- a/Sources/WorkshopUI/Sample.swift
        +++ b/Sources/WorkshopUI/Sample.swift
        @@ -1,5 +1,7 @@
         struct SampleRow {
        -    let title: String
        +    let title: String
        +    let badge: String?
        +    let isMuted: Bool
         }
        """

    static let sampleArgs = """
        {"path":"Sources/WorkshopUI/Gallery/GalleryView.swift","limit":120}
        """

    static let sampleOutput = """
        status: ok
        lines_checked: 120
        issues: 0
        """

    static let longFacts =
        "Primary verification passed across all modules. Secondary check confirmed zero layout lint warnings across toolbar, sidebar, detail stream, and gallery states with both light and dark semantic appearances enabled."

    static let longTruncationText = String(repeating: "compact-semantic-content ", count: 10)
    static let mentionCandidates = ["alice", "bob", "carol", "dave"]

    static let sampleQuotaBadges: [QuotaVelocityItem] = [
        QuotaVelocityItem(
            id: "codex",
            providerLabel: "Codex",
            bucketLabel: "5h",
            remainingPct: 68.5,
            remainingLabel: "68.5%",
            burnRateLabel: "4.2 pp/h",
            runwayLabel: "16.3h"
        ),
        QuotaVelocityItem(
            id: "antigravity",
            providerLabel: "Antigravity",
            bucketLabel: "5h",
            remainingPct: 24.0,
            remainingLabel: "24.0%",
            status: "stale"
        ),
    ]

    static let sampleUsageItem = UsageBarItem(
        id: "codex:model-alpha",
        harness: "codex",
        model: "model-alpha",
        turns: 14,
        uncachedInput: 40_000,
        cached: 960_000,
        output: 18_000,
        total: 1_018_000,
        billable: 58_000,
        cacheHitPct: 96.0,
        primaryLabel: "58.0K",
        uncachedLabel: "40.0K",
        cachedLabel: "960.0K",
        outputLabel: "18.0K",
        cacheHitLabel: "96.0%"
    )
}
