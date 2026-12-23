import SwiftUI

public struct StatusDot: View {
    public enum Status: Sendable, Equatable {
        case active
        case idle
        case warning
        case error
        case offline

        public var color: Color {
            switch self {
            case .active: WorkshopTokens.Surface.success
            case .idle: WorkshopTokens.Surface.accent
            case .warning: WorkshopTokens.Surface.warning
            case .error: WorkshopTokens.Surface.danger
            case .offline: WorkshopTokens.Surface.textTertiary
            }
        }
    }

    public let status: Status
    public let size: CGFloat
    public let pulsing: Bool
    @State private var pulseActive = false

    public init(_ status: Status, size: CGFloat = 7, pulsing: Bool = false) {
        self.status = status
        self.size = size
        self.pulsing = pulsing
    }

    public var body: some View {
        ZStack {
            pulseRing
            Circle()
                .fill(status.color)
                .frame(width: size, height: size)
        }
        .frame(width: size * 2, height: size * 2)
        .onAppear {
            if pulsing { pulseActive = true }
        }
    }

    @ViewBuilder
    private var pulseRing: some View {
        if pulsing {
            Circle()
                .fill(status.color.opacity(0.32))
                .frame(width: size * 2, height: size * 2)
                .scaleEffect(pulseActive ? 1.15 : 0.72)
                .opacity(pulseActive ? 0.1 : 0.65)
                .animation(.easeInOut(duration: 1.1).repeatForever(autoreverses: false), value: pulseActive)
        }
    }
}
