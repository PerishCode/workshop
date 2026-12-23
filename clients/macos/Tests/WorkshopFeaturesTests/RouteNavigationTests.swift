import Foundation
import Testing

@testable import WorkshopFeatures
@testable import WorkshopKit

@Suite
struct RouteNavigationTests {
    @Test func parsesWorkshopRoutes() {
        #expect(WorkshopRoute.parse("workshop://gallery")?.kind == .gallery)
        #expect(WorkshopRoute.parse("gallery")?.kind == .gallery)
        #expect(WorkshopRoute.parse("channels")?.kind == .channels(channelId: nil))
        #expect(WorkshopRoute.parse("groups/g1")?.kind == .groups(groupId: "g1", agentId: nil))
        #expect(WorkshopRoute.parse("group/g2/agent/a9")?.kind == .groups(groupId: "g2", agentId: "a9"))
        #expect(WorkshopRoute.parse("") == nil)
    }

    @Test @MainActor func openURLNavigatesToGalleryAndGroup() {
        let container = WorkshopContainer()
        let galleryURL = URL(string: "workshop://gallery")!
        container.navigation.openURL(galleryURL)
        #expect(container.navigation.mode == .gallery)

        let groupURL = URL(string: "workshop://groups/g42")!
        container.navigation.openURL(groupURL)
        #expect(container.navigation.mode == .groups)
        #expect(container.sidebar.selectedGroupId == "g42")
        #expect(container.session.activeGroupId == "g42")
    }
}
