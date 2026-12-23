import SwiftUI
import WorkshopFeatures
import WorkshopKit

struct WorkshopCommands: Commands {
    @Bindable var container: WorkshopContainer

    var body: some Commands {
        CommandMenu("Navigate") {
            Button("Command Palette...") { container.navigation.isCommandPaletteOpen.toggle() }
                .keyboardShortcut("k", modifiers: .command)
            Divider()
            Button("Groups") { container.navigation.selectMode(.groups) }
            Button("Channels") { container.navigation.selectMode(.channels) }
                .keyboardShortcut("c", modifiers: [.command, .shift])
            Button("Component Gallery", action: openGallery)
                .keyboardShortcut("g", modifiers: [.command, .shift])
            Divider()
            groupShortcuts
        }
    }

    private var groupShortcuts: some View {
        ForEach(1...9, id: \.self) { index in
            Button(shortcutTitle(index)) {
                _ = CommandPaletteEngine.triggerShortcut(index: index, container: container)
            }
            .keyboardShortcut(KeyEquivalent(Character("\(index)")), modifiers: .command)
            .disabled(index > container.sidebar.groups.count)
        }
    }

    private func openGallery() {
        if let url = URL(string: "workshop://gallery") {
            container.navigation.openURL(url)
        }
    }

    private func shortcutTitle(_ index: Int) -> String {
        if index <= container.sidebar.groups.count {
            return container.sidebar.groups[index - 1].title
        }
        return "Group \(index)"
    }
}
