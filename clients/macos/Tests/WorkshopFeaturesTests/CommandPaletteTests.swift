import Foundation
import Testing

@testable import WorkshopFeatures
@testable import WorkshopKit

@Suite
struct CommandPaletteTests {
    private func sampleGroups() -> [GroupRecord] {
        [
            GroupRecord(id: "g1", title: "Alpha Core", goal: "Core runtime work"),
            GroupRecord(id: "g2", title: "Beta Client", goal: "Desktop shell"),
            GroupRecord(id: "g3", title: "Gamma Docs", goal: "Reference guides"),
        ]
    }

    @Test func catalogIncludesBuiltInsAndGroupsWithShortcuts() {
        let items = CommandPaletteEngine.catalog(groups: sampleGroups())
        #expect(items.contains { $0.id == "mode.groups" })
        #expect(items.contains { $0.id == "mode.channels" })
        #expect(items.contains { $0.id == "route.gallery" })
        #expect(items.first { $0.id == "group.g1" }?.shortcut == "⌘1")
        #expect(items.first { $0.id == "group.g2" }?.shortcut == "⌘2")
        #expect(items.first { $0.id == "group.g3" }?.shortcut == "⌘3")
    }

    @Test func fuzzyFilterRanksMatchesAndDropsNonMatches() {
        let items = CommandPaletteEngine.catalog(groups: sampleGroups())
        let gallery = CommandPaletteEngine.filter(items, query: "gal")
        #expect(gallery.first?.id == "route.gallery")

        let fuzzyGroup = CommandPaletteEngine.filter(items, query: "bcl")
        #expect(fuzzyGroup.first?.id == "group.g2")

        let empty = CommandPaletteEngine.filter(items, query: "zzzz-no-hit")
        #expect(empty.isEmpty)

        let all = CommandPaletteEngine.filter(items, query: "   ")
        #expect(all.count == items.count)
    }

    @Test @MainActor func executeSwitchesModesOpensGalleryAndJumpsToGroup() {
        let container = WorkshopContainer()
        container.sidebar.groups = sampleGroups()
        let items = CommandPaletteEngine.catalog(groups: container.sidebar.groups)

        container.navigation.isCommandPaletteOpen = true
        let channels = items.first { $0.id == "mode.channels" }!
        CommandPaletteEngine.execute(channels, container: container)
        #expect(container.navigation.mode == .channels)
        #expect(container.navigation.isCommandPaletteOpen == false)

        let gallery = items.first { $0.id == "route.gallery" }!
        CommandPaletteEngine.execute(gallery, container: container)
        #expect(container.navigation.mode == .gallery)

        let beta = items.first { $0.id == "group.g2" }!
        CommandPaletteEngine.execute(beta, container: container)
        #expect(container.navigation.mode == .groups)
        #expect(container.sidebar.selectedGroupId == "g2")
        #expect(container.session.activeGroupId == "g2")
    }

    @Test @MainActor func commandNumberShortcutsRouteAndRespectBounds() {
        let container = WorkshopContainer()
        container.sidebar.groups = sampleGroups()
        container.navigation.selectMode(.channels)

        let handled = CommandPaletteEngine.triggerShortcut(index: 2, container: container)
        #expect(handled == true)
        #expect(container.navigation.mode == .groups)
        #expect(container.sidebar.selectedGroupId == "g2")

        #expect(CommandPaletteEngine.triggerShortcut(index: 0, container: container) == false)
        #expect(CommandPaletteEngine.triggerShortcut(index: 9, container: container) == false)
        #expect(CommandPaletteEngine.triggerShortcut(index: 10, container: container) == false)
    }
}
