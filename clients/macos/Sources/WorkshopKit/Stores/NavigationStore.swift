import Foundation
import Observation

@Observable @MainActor
public final class NavigationStore {
    public var mode: WorkspaceMode = .groups
    public var isCommandPaletteOpen = false
    public var activeRoute: WorkshopRoute?

    public var onOpenGroup: ((String, String?) -> Void)?
    public var onOpenChannel: ((String?) -> Void)?
    public var onOpenTelemetry: (() -> Void)?

    public init(mode: WorkspaceMode = .groups) {
        self.mode = mode
    }

    public func selectMode(_ next: WorkspaceMode) {
        mode = next
        switch next {
        case .groups:
            activeRoute = nil
        case .channels:
            activeRoute = .channels
            onOpenChannel?(nil)
        case .telemetry:
            activeRoute = .telemetry
            onOpenTelemetry?()
        case .gallery:
            activeRoute = .gallery
        }
    }

    public func open(route: WorkshopRoute) {
        activeRoute = route
        isCommandPaletteOpen = false
        switch route.kind {
        case .gallery:
            mode = .gallery
        case .telemetry:
            mode = .telemetry
            onOpenTelemetry?()
        case .channels(let channelId):
            mode = .channels
            onOpenChannel?(channelId)
        case .groups(let groupId, let agentId):
            mode = .groups
            if let groupId {
                onOpenGroup?(groupId, agentId)
            }
        }
    }

    public func openURL(_ url: URL) {
        guard let route = WorkshopRoute.parse(url.absoluteString) else { return }
        open(route: route)
    }

    public func toggleCommandPalette() {
        isCommandPaletteOpen.toggle()
    }
}
