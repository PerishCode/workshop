import SwiftUI
import WorkshopKit
import WorkshopUI

struct ChannelsThreadTagsBar: View {
    @Environment(WorkshopContainer.self) private var container
    let thread: ChannelThreadSummary
    @State private var isAdding = false
    @State private var draft = ""

    var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            tagRow
            if let error = container.channels.tagError, !error.isEmpty {
                Text(error).font(.caption2).foregroundStyle(.red).lineLimit(1)
            }
        }
    }

    private var tagRow: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: WorkshopTokens.Spacing.xs) {
                ForEach(thread.tags, id: \.self) { removableTag($0) }
                addControl
            }
        }
    }

    private func removableTag(_ tag: String) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xxs) {
            Text("#\(tag)").font(.caption2).foregroundStyle(.secondary)
            Button {
                Task { await container.channels.removeTag(tag, from: thread.chatId) }
            } label: {
                Image(systemName: "xmark").font(.caption2).foregroundStyle(.tertiary)
            }
            .buttonStyle(.plain)
            .disabled(container.channels.isSavingTags)
        }
        .padding(.horizontal, WorkshopTokens.Spacing.xs)
        .padding(.vertical, WorkshopTokens.Spacing.xxs)
        .background(WorkshopTokens.Surface.card, in: Capsule())
    }

    @ViewBuilder
    private var addControl: some View {
        if isAdding {
            TextField("tag", text: $draft)
                .textFieldStyle(.roundedBorder)
                .font(.caption2)
                .frame(width: 96)
                .onSubmit { submitDraft() }
                .uiAnchor(id: "channels.addTag", role: "input", label: "Add thread tag")
            Button("Cancel") {
                draft = ""
                isAdding = false
            }
            .buttonStyle(.plain)
            .font(.caption2)
            .foregroundStyle(.secondary)
        } else {
            Button("+ Tag") { isAdding = true }
                .buttonStyle(.bordered)
                .controlSize(.mini)
                .disabled(container.channels.isSavingTags)
                .uiAnchor(id: "channels.addTag", role: "input", label: "Add thread tag")
        }
    }

    private func submitDraft() {
        let pending = draft
        draft = ""
        isAdding = false
        guard !pending.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        Task { await container.channels.addTag(pending, to: thread.chatId) }
    }
}
