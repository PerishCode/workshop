import Foundation

enum GuiTreeLint {
    static func build(
        nodes: [AnchorNode],
        hostRoot: GuiTreeSnapshot?,
        anchorFilter: String?,
        lintOnly: Bool
    ) -> GuiTreeSnapshot {
        let filtered = nodes.filter { anchorFilter == nil || $0.id.hasPrefix(anchorFilter!) }
        let toolbarIds = Set(filtered.filter(\.inToolbar).map(\.id))
        let contentBounds = hostRoot?.bounds ?? AnchorBounds(x: 0, y: 0, width: 0, height: 0)
        var children = filtered.map(makeNode)
        if let hostRoot { children.append(hostRoot) }
        let root = GuiTreeSnapshot(
            anchorId: nil,
            role: "window",
            label: nil,
            value: nil,
            bounds: contentBounds,
            visible: true,
            enabled: true,
            focused: false,
            source: nil,
            lint: [],
            children: children
        )
        let checked = lint(root, parent: nil, chrome: contentBounds, toolbarIds: toolbarIds)
        return lintOnly ? onlyLinted(checked) : checked
    }

    private static func makeNode(_ node: AnchorNode) -> GuiTreeSnapshot {
        GuiTreeSnapshot(
            anchorId: node.id,
            role: node.role,
            label: node.label,
            value: nil,
            bounds: node.bounds,
            visible: true,
            enabled: true,
            focused: false,
            source: node.source,
            lint: [],
            children: []
        )
    }

    private static func lint(
        _ node: GuiTreeSnapshot,
        parent: AnchorBounds?,
        chrome: AnchorBounds,
        toolbarIds: Set<String>
    ) -> GuiTreeSnapshot {
        var issues = node.lint
        if node.visible && (node.bounds.width <= 0 || node.bounds.height <= 0) {
            issues.append("zero_size")
        }
        let container = node.anchorId.map { toolbarIds.contains($0) } == true ? chrome : parent
        if let container, !contains(container, node.bounds, tolerance: 2) {
            issues.append("clipped")
        }
        let anchoredSiblings = node.children.filter { $0.anchorId != nil }
        if hasOverlap(anchoredSiblings) {
            issues.append("overlap")
        }
        let children = node.children.map {
            lint($0, parent: node.bounds, chrome: chrome, toolbarIds: toolbarIds)
        }
        return GuiTreeSnapshot(
            anchorId: node.anchorId,
            role: node.role,
            label: node.label,
            value: node.value,
            bounds: node.bounds,
            visible: node.visible,
            enabled: node.enabled,
            focused: node.focused,
            source: node.source,
            lint: Array(Set(issues)).sorted(),
            children: children
        )
    }

    private static func onlyLinted(_ node: GuiTreeSnapshot) -> GuiTreeSnapshot {
        GuiTreeSnapshot(
            anchorId: node.anchorId,
            role: node.role,
            label: node.label,
            value: node.value,
            bounds: node.bounds,
            visible: node.visible,
            enabled: node.enabled,
            focused: node.focused,
            source: node.source,
            lint: node.lint,
            children: node.children.filter { !$0.lint.isEmpty }.map(onlyLinted)
        )
    }

    private static func contains(_ outer: AnchorBounds, _ inner: AnchorBounds, tolerance: Double) -> Bool {
        inner.x >= outer.x - tolerance && inner.y >= outer.y - tolerance
            && inner.x + inner.width <= outer.x + outer.width + tolerance
            && inner.y + inner.height <= outer.y + outer.height + tolerance
    }

    private static func intersectionArea(_ a: AnchorBounds, _ b: AnchorBounds) -> Double {
        let x = max(a.x, b.x)
        let y = max(a.y, b.y)
        let width = max(0, min(a.x + a.width, b.x + b.width) - x)
        let height = max(0, min(a.y + a.height, b.y + b.height) - y)
        return width * height
    }

    private static func hasOverlap(_ nodes: [GuiTreeSnapshot]) -> Bool {
        nodes.enumerated().contains { first in
            nodes.dropFirst(first.offset + 1).contains {
                intersectionArea(first.element.bounds, $0.bounds) > 4
            }
        }
    }
}
