import SwiftUI
import WorkshopUI

public struct GalleryFeatureView: View {
    public init() {}

    public var body: some View {
        GalleryView()
            .navigationTitle("Gallery")
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .uiAnchor(id: "gallery.root", role: "gallery", label: "Component Gallery")
    }
}
