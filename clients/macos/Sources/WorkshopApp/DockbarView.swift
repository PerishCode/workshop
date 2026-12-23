import Combine
import SwiftUI
import WorkshopCore

struct DockbarView: View {
    @EnvironmentObject private var store: WorkbenchStore
    @StateObject private var draft = InteractionDraft()

    var body: some View {
        if let item = store.interactions.first {
            VStack(alignment: .leading, spacing: 8) {
                header(item)
                materialPill(item)
                factsSection(item)
                propertyRows(item)
                TextField("Note", text: $draft.note)
                actions(item)
            }
            .padding()
            .background(.regularMaterial)
            .clipShape(.rect(cornerRadius: 12))
            .padding()
            .sheet(isPresented: $store.showingMaterial) { MaterialPreviewSheet() }
            .workshopAnchor(component: "dockbar.root", scope: "dockbar", role: "dockbar")
        }
    }

    private func header(_ item: InteractionRecord) -> some View {
        HStack {
            Text(item.title ?? "Interaction").font(.headline)
            Spacer()
            Text("\(store.interactions.count)").badge(store.interactions.count)
        }
    }

    @ViewBuilder
    private func materialPill(_ item: InteractionRecord) -> some View {
        if let summary = item.materialSummary, let materialId = item.resolvedMaterialId {
            Button {
                Task { await store.openMaterial(id: materialId, interactionId: item.id) }
            } label: {
                materialLabel(summary)
            }
            .buttonStyle(.plain)
            .workshopAnchor(component: "dockbar.material", scope: "dockbar", role: "button", label: summary.displayName)
        }
    }

    private func materialLabel(_ summary: MaterialSummary) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "paperclip")
            Text(summary.displayName).lineLimit(1)
            if let meta = summary.metadataText {
                Text(meta).font(.caption).foregroundStyle(.secondary)
            }
            if let preview = summary.preview, !preview.isEmpty {
                Text(preview).font(.caption).foregroundStyle(.tertiary).lineLimit(1)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 4)
        .background(.quaternary, in: Capsule())
    }

    @ViewBuilder
    private func factsSection(_ item: InteractionRecord) -> some View {
        if let facts = item.facts, !facts.isEmpty {
            factList(item, facts: facts, expanded: draft.expanded.contains(item.id))
        }
    }

    private func factList(_ item: InteractionRecord, facts: [String], expanded: Bool) -> some View {
        let visible = expanded ? facts : Array(facts.prefix(3))
        return VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(visible.enumerated()), id: \.offset) { _, line in
                Text(line).font(.callout).foregroundStyle(.secondary).lineLimit(expanded ? nil : 2)
            }
            if item.hasLongFacts { factToggle(item, count: facts.count, expanded: expanded) }
        }
    }

    private func factToggle(_ item: InteractionRecord, count: Int, expanded: Bool) -> some View {
        Button(toggleLabel(count, expanded: expanded)) { toggleFacts(item.id) }
            .buttonStyle(.plain)
            .font(.caption)
            .foregroundStyle(Color.accentColor)
    }

    private func toggleLabel(_ total: Int, expanded: Bool) -> String {
        if expanded { return "Show less" }
        return total > 3 ? "Show \(total - 3) more" : "Show more"
    }

    private func toggleFacts(_ id: String) {
        if draft.expanded.contains(id) {
            draft.expanded.remove(id)
        } else {
            draft.expanded.insert(id)
        }
    }

    private func propertyRows(_ item: InteractionRecord) -> some View {
        ForEach((item.schema?.properties ?? [:]).sorted { $0.key < $1.key }, id: \.key) { key, property in
            field(key: key, property: property)
        }
    }

    private func actions(_ item: InteractionRecord) -> some View {
        HStack {
            Spacer()
            actionButtons(item)
        }
    }

    @ViewBuilder
    private func actionButtons(_ item: InteractionRecord) -> some View {
        if item.discuss == true {
            Button("Resolve") { resolve(item) }.buttonStyle(.bordered)
            continueButton(item, prominent: true)
        } else {
            continueButton(item, prominent: false)
            Button("Resolve") { resolve(item) }.buttonStyle(.borderedProminent)
        }
    }

    private func continueButton(_ item: InteractionRecord, prominent: Bool) -> some View {
        styledContinue(item, prominent: prominent).workshopAnchor(
            component: "dockbar.continue", scope: "dockbar", role: "button",
            label: "Continue in Leader Session")
    }

    @ViewBuilder
    private func styledContinue(_ item: InteractionRecord, prominent: Bool) -> some View {
        if prominent {
            Button("↗ Continue in Leader Session") { proceed(item) }.buttonStyle(.borderedProminent)
        } else {
            Button("↗ Continue in Leader Session") { proceed(item) }.buttonStyle(.bordered)
        }
    }

    @ViewBuilder
    private func field(key: String, property: SchemaProperty) -> some View {
        if let choices = property.enumValues, !choices.isEmpty {
            HStack {
                Text(key)
                ForEach(choices, id: \.self) { choice in Button(choice) { draft.strings[key] = choice } }
            }
        } else if property.type == "boolean" {
            boolField(key)
        } else if property.isSecret {
            HStack {
                Image(systemName: "lock.fill")
                SecureField(key, text: stringBinding(key))
            }
        } else {
            TextField(key, text: stringBinding(key))
        }
    }

    private func boolField(_ key: String) -> some View { Toggle(key, isOn: boolBinding(key)) }

    private func stringBinding(_ key: String) -> Binding<String> {
        Binding(get: { draft.strings[key, default: ""] }, set: { draft.strings[key] = $0 })
    }

    private func boolBinding(_ key: String) -> Binding<Bool> {
        Binding(get: { draft.bools[key, default: false] }, set: { draft.bools[key] = $0 })
    }

    private func proceed(_ item: InteractionRecord) {
        let note = draft.note.isEmpty ? nil : draft.note
        draft.note = ""
        Task { await store.deferInteraction(item, note: note) }
    }

    private func resolve(_ item: InteractionRecord) {
        var payload = draft.strings.mapValues(JSONValue.string)
        for (key, value) in draft.bools { payload[key] = .bool(value) }
        let note = draft.note.isEmpty ? nil : draft.note
        draft.strings.removeAll()
        draft.bools.removeAll()
        draft.note = ""
        Task { await store.resolveInteraction(item, payload: payload, note: note) }
    }
}

private final class InteractionDraft: ObservableObject {
    @Published var strings: [String: String] = [:]
    @Published var bools: [String: Bool] = [:]
    @Published var note = ""
    @Published var expanded: Set<String> = []
}
