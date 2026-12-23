import SwiftUI
import WorkshopCore

struct MaterialPreviewSheet: View {
    @EnvironmentObject private var store: WorkbenchStore

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            header
            Divider()
            content
            HStack {
                Spacer()
                Button("Close") { store.closeMaterial() }
            }
        }.padding().frame(minWidth: 520, minHeight: 360)
    }

    private var header: some View {
        HStack {
            Text(store.activeMaterial?.name ?? "Material").font(.headline)
            if let kind = store.activeMaterial?.kind {
                Text(kind).font(.caption).foregroundStyle(.secondary)
            }
            if let version = store.activeMaterial?.version {
                Text("v\(version)").font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
        }
    }

    @ViewBuilder
    private var content: some View {
        if store.materialLoading {
            ProgressView("Loading material...")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let error = store.materialError {
            Text(error).foregroundStyle(.red)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        } else if let material = store.activeMaterial {
            materialBody(material)
        } else {
            Text("Material unavailable").foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private func materialBody(_ material: MaterialRecord) -> some View {
        let mono = material.kind == "diff" || material.kind == "log"
        return ScrollView {
            Text(material.content)
                .font(mono ? .system(.body, design: .monospaced) : .body)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}
