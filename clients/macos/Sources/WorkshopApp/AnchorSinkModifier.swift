import AppKit
import SwiftUI
import WorkshopFeatures
import WorkshopKit
import WorkshopUI

struct AnchorSinkModifier: ViewModifier {
    let registry: AnchorRegistry

    func body(content: Content) -> some View {
        content
            .workshopAnchorSink(AnchorSinkBridge.makeAnchorSink(registry: registry))
            .workshopCopyAction { text in
                DispatchQueue.main.async { Self.copyText(text) }
            }
            .coordinateSpace(name: "workshopWindow")
    }

    @MainActor
    private static func copyText(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}

extension View {
    func workshopAnchorSink(_ registry: AnchorRegistry = .shared) -> some View {
        modifier(AnchorSinkModifier(registry: registry))
    }
}
