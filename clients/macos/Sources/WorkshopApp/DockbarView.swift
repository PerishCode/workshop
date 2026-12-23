import Combine
import SwiftUI
import WorkshopCore

struct DockbarView: View {
    @EnvironmentObject private var store: WorkbenchStore
    @StateObject private var draft = InteractionDraft()

    var body: some View {
        if let item = store.interactions.first {
            VStack(alignment: .leading) {
                header(item)
                propertyRows(item)
                TextField("Note", text: $draft.note)
                Button("Resolve") { resolve(item) }
            }.padding().background(.regularMaterial).clipShape(.rect(cornerRadius: 12)).padding().workshopAnchor(
                component: "dockbar.root", scope: "dockbar", role: "dockbar")
        }
    }

    private func propertyRows(_ item: InteractionRecord) -> some View {
        ForEach((item.schema?.properties ?? [:]).sorted { $0.key < $1.key }, id: \.key) { key, property in
            field(key: key, property: property)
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
}
