public struct FoldedTimelineEntry: Identifiable, Sendable, Equatable {
    public let id: String
    public var primary: ChannelTimelineItem
    public var stages: [ChannelTimelineItem]

    public var isFolded: Bool { stages.count > 1 }
    public var stageCount: Int { stages.count }
    public var foldLabel: String? {
        isFolded ? "Edited · \(stages.count) stages" : nil
    }
}
