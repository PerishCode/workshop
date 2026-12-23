import Foundation

public struct ChannelLiveStatus: Codable, Sendable, Equatable {
    public let closed: Bool?
    public let stage: String?
    public let label: String?
    public let eta: String?
    public let updatedAt: String?

    public init(
        closed: Bool? = nil, stage: String? = nil, label: String? = nil, eta: String? = nil, updatedAt: String? = nil
    ) {
        self.closed = closed
        self.stage = stage
        self.label = label
        self.eta = eta
        self.updatedAt = updatedAt
    }

    public var isActive: Bool {
        closed != true && (ChannelTimelineHelper.trimmed(label) != nil || ChannelTimelineHelper.trimmed(stage) != nil)
    }

    public var title: String? {
        ChannelTimelineHelper.trimmed(label) ?? ChannelTimelineHelper.trimmed(stage)
    }
}
