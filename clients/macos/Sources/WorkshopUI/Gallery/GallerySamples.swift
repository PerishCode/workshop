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
}
