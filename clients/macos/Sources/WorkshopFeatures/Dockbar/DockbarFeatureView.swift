import SwiftUI
import WorkshopKit
import WorkshopUI

public struct DockbarFeatureView: View {
    @Environment(WorkshopContainer.self) private var container
    @State private var note = ""

    public init() {}

    private var activeItem: InteractionRecord? {
        container.dockbar.pendingInteractions.first
    }

    public var body: some View {
        if let item = activeItem {
            dockWrapper(item)
        }
    }

    private func dockWrapper(_ item: InteractionRecord) -> some View {
        VStack(spacing: 0) {
            SplitDivider()
            dockContent(item)
                .padding(WorkshopTokens.Spacing.md)
                .frame(maxWidth: .infinity)
        }
        .background(WorkshopTokens.Surface.materialBar)
        .sheet(item: materialBinding) { MaterialPreviewSheet(material: $0) }
        .uiAnchor(id: "dockbar.root", role: "dockbar", label: item.title ?? "Decision")
    }

    private func dockContent(_ item: InteractionRecord) -> some View {
        let materialAction: (() -> Void)? = item.resolvedMaterialId.map { mid in
            { Task { await container.dockbar.openMaterial(id: mid, interactionId: item.id) } }
        }
        return VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            DecisionCardView(
                title: item.title ?? "Decision required",
                facts: (item.facts ?? []).joined(separator: "\n"),
                materialTitle: item.materialSummary?.displayName,
                discuss: item.discuss == true,
                actions: [DecisionAction(id: "approve", label: "Approve", style: .secondary)],
                onOpenMaterial: materialAction,
                onContinueInLeader: { deferItem(item) },
                onAction: { _ in resolveItem(item) }
            )
            noteRow
        }
        .frame(maxWidth: 680)
        .uiAnchor(
            id: "dockbar.continue",
            role: "button",
            label: "Continue in Leader Session",
            onAction: { action, _ in
                guard action == "press" || action == "select" else { return false }
                deferItem(item)
                return true
            }
        )
    }

    private var noteRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            TextField("Optional note", text: $note).textFieldStyle(.roundedBorder)
            CompactBadge("\(container.dockbar.pendingInteractions.count) pending", tone: .accent)
        }
        .padding(.horizontal, WorkshopTokens.Spacing.xs)
    }

    private var materialBinding: Binding<MaterialPreviewState?> {
        Binding(
            get: { container.dockbar.previewMaterial },
            set: { container.dockbar.previewMaterial = $0 }
        )
    }

    private func deferItem(_ item: InteractionRecord) {
        let currentNote = note.trimmingCharacters(in: .whitespacesAndNewlines)
        note = ""
        Task {
            _ = await container.dockbar.deferInteraction(item.id, note: currentNote.isEmpty ? nil : currentNote)
        }
    }

    private func resolveItem(_ item: InteractionRecord) {
        note = ""
        Task {
            await container.dockbar.resolveInteraction(item.id, decision: "approved")
        }
    }
}
