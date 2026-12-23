import SwiftUI

public struct SplitDivider: View {
    public enum Axis: Sendable, Equatable {
        case horizontal
        case vertical
    }

    public let axis: Axis

    public init(_ axis: Axis = .horizontal) {
        self.axis = axis
    }

    public var body: some View {
        switch axis {
        case .horizontal:
            Rectangle()
                .fill(WorkshopTokens.Surface.divider)
                .frame(height: 1)
                .frame(maxWidth: .infinity)
        case .vertical:
            Rectangle()
                .fill(WorkshopTokens.Surface.divider)
                .frame(width: 1)
                .frame(maxHeight: .infinity)
        }
    }
}
