import AppKit
import Combine
import SwiftUI
import WorkshopCore

struct StreamWorkspaceView: View {
    @EnvironmentObject private var store: WorkbenchStore
    @StateObject private var draft = ComposerDraft()
    @FocusState private var composerFocused: Bool

    var body: some View {
        VStack {
            Picker("Stream", selection: $draft.mode) {
                Text("Board").tag("board")
                Text("Agent").tag("agent")
            }.pickerStyle(.segmented)
            streamScroll
            composerBar
        }
        .padding()
        .onAppear { draft.mode = store.composerMode }
        .onChange(of: store.composerMode) { _, mode in draft.mode = mode }
        .onChange(of: draft.mode) { _, mode in store.composerMode = mode }
        .onChange(of: store.composerFocusToken) { _, _ in
            draft.mode = store.composerMode
            composerFocused = true
        }
        .workshopAnchor(component: "board.root", scope: "board", role: "board")
    }

    private var composerBar: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(scopeBadge)
                .font(.caption2.monospaced())
                .foregroundStyle(.secondary)
                .padding(.horizontal, 7)
                .padding(.vertical, 2)
                .background(Color.secondary.opacity(0.12), in: Capsule())
                .overlay(Capsule().stroke(Color.secondary.opacity(0.24), lineWidth: 1))
                .workshopAnchor(component: "composer.scope", scope: "composer", role: "badge", label: scopeBadge)
            HStack {
                composerInput
                Toggle(draft.mode == "board" ? "Wake" : "Steer", isOn: $draft.option).labelsHidden()
                Button("Send") { send() }.disabled(draft.text.isEmpty)
            }
        }.padding(.top)
    }

    private var composerInput: some View {
        TextField(inputPlaceholder, text: $draft.text)
            .focused($composerFocused)
            .workshopAnchor(component: "composer.input", scope: "composer", role: "input", label: inputPlaceholder)
    }

    private var activeAgent: AgentRecord? {
        if let id = store.selectedAgentId {
            return store.detail?.agents.first(where: { $0.id == id })
        }
        return store.detail?.agents.first(where: { !$0.isRetired && $0.repoRoot != nil })
            ?? store.detail?.agents.first(where: { !$0.isRetired })
    }

    private var scopeBadge: String {
        ComposerContext.scopeLabel(
            repoRoot: activeAgent?.repoRoot,
            worktreePath: activeAgent?.worktreePath,
            cwd: activeAgent?.cwd
        )
    }

    private var inputPlaceholder: String {
        ComposerContext.placeholder(
            groupTitle: store.detail?.group.title,
            agentName: activeAgent?.name,
            mode: draft.mode,
            isSteer: draft.option
        )
    }

    private var streamScroll: some View {
        ScrollViewReader { proxy in
            ScrollView { streamRows }.onChange(of: store.liveTurns.count) { _, _ in scroll(proxy)(store.liveTurns.count)
            }
        }
    }

    private func scroll(_ proxy: ScrollViewProxy) -> (Int) -> Void {
        { _ in proxy.scrollTo(store.liveTurns.keys.sorted().last) }
    }

    private var streamRows: some View {
        LazyVStack(alignment: .leading) {
            if draft.mode == "board" {
                ForEach(store.detail?.posts ?? [], content: postView)
            } else {
                ForEach(store.detail?.turns ?? [], content: turnView)
            }
            ForEach(store.liveTurns.sorted { $0.key < $1.key }, id: \.key, content: liveView)
        }
    }

    private func postView(_ post: BoardPost) -> some View {
        VStack(alignment: .leading) {
            Text("\(post.authorLabel ?? "Unknown") #\(post.seq ?? 0)").font(.caption).foregroundStyle(.secondary)
            if let markdown = try? AttributedString(
                markdown: post.body, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))
            {
                Text(markdown)
            } else {
                Text(post.body)
            }
        }.textSelection(.enabled).workshopAnchor(component: "BoardPostRow", scope: "board_post", id: post.id)
            .environment(\.openURL, OpenURLAction(handler: openURL))
    }

    private func openURL(_ url: URL) -> OpenURLAction.Result {
        NSWorkspace.shared.open(url)
        return .handled
    }

    private func turnView(_ turn: TurnRecord) -> some View {
        Text(turn.output ?? turn.prompt ?? "").textSelection(.enabled)
    }
    private func liveView(_ turn: (key: String, value: String)) -> some View {
        Text(turn.value).textSelection(.enabled).id(turn.key)
    }

    private func send() {
        let text = draft.text
        draft.text = ""
        Task {
            if draft.mode == "board" {
                await store.sendBoardPost(text, wake: draft.option)
            } else {
                await store.sendAgentPrompt(text, steer: draft.option)
            }
        }
    }
}

private final class ComposerDraft: ObservableObject {
    @Published var mode = "board"
    @Published var text = ""
    @Published var option = false
}
