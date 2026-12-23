import SwiftUI
import WorkshopKit
import WorkshopUI

public enum AnchorSinkBridge {
    public static func forward(_ data: AnchorFrameData, into registry: AnchorRegistry = .shared) {
        let rect = data.bounds
        guard rect.origin.x.isFinite, rect.origin.y.isFinite, rect.size.width.isFinite, rect.size.height.isFinite
        else { return }
        guard rect.size.width > 0, rect.size.height > 0 else { return }
        let bounds = AnchorBounds(
            x: Double(rect.origin.x),
            y: Double(rect.origin.y),
            width: Double(rect.size.width),
            height: Double(rect.size.height)
        )
        let source = data.file.isEmpty || data.line <= 0 ? nil : GuiSource(file: data.file, line: data.line)
        let node = AnchorNode(
            id: data.id,
            role: data.role,
            label: data.label.isEmpty ? nil : data.label,
            bounds: bounds,
            source: source,
            inToolbar: data.inToolbar
        )
        registry.upsert(node)
    }

    public static func makeAnchorSink(registry: AnchorRegistry = .shared) -> AnchorSink {
        AnchorSink(
            report: { data in forward(data, into: registry) },
            remove: { id in registry.remove(id: id) },
            registerAction: { id, handler in registry.registerAction(id: id, handler: handler) }
        )
    }
}
