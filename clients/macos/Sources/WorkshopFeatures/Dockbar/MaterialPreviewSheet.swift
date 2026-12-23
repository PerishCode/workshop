import SwiftUI
import WorkshopKit
import WorkshopUI

public struct MaterialPreviewSheet: View {
    @Environment(WorkshopContainer.self) private var container
    let preview: MaterialPreviewState

    public init(material: MaterialPreviewState) {
        self.preview = material
    }

    private var title: String {
        preview.material?.name ?? preview.materialId
    }

    private var kind: String {
        preview.material?.kind ?? "markdown"
    }

    private var contentText: String {
        preview.material?.content ?? ""
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.md) {
            header
            SplitDivider()
            content
            HStack {
                Spacer()
                ActionButton("Close", style: .secondary) { container.dockbar.closeMaterial() }
            }
        }
        .padding(WorkshopTokens.Spacing.lg)
        .frame(minWidth: 520, minHeight: 360)
        .uiAnchor(id: "dockbar.materialSheet", role: "sheet", label: title)
    }

    private var header: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Text(title).font(WorkshopTokens.Typography.headline)
            CompactBadge(kind, tone: .neutral)
            if let version = preview.material?.version {
                CompactBadge("v\(version)", tone: .neutral)
            }
            Spacer()
        }
    }

    @ViewBuilder
    private var content: some View {
        if preview.isLoading {
            ProgressView("Loading material...")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let error = preview.error {
            Text(error)
                .foregroundStyle(.red)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        } else if kind == "diff" || kind == "log" {
            ScrollView {
                CodeBlockView(language: kind, code: contentText)
            }
        } else {
            ScrollView { markdownBody }
        }
    }

    private var markdownBody: some View {
        StreamingMarkdownView(markdown: contentText)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}
