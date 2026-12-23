import Observation
import SwiftUI

public struct AnchoredScrollView<Content: View>: View {
    private let content: Content
    private let bottomInset: CGFloat
    private let autoScrollToBottom: Bool
    private let showJumpToLatest: Bool
    private let state: AnchorState

    public init(
        bottomInset: CGFloat = 12,
        autoScrollToBottom: Bool = true,
        showJumpToLatest: Bool = true,
        @ViewBuilder content: () -> Content
    ) {
        self.bottomInset = bottomInset
        self.autoScrollToBottom = autoScrollToBottom
        self.showJumpToLatest = showJumpToLatest
        self.content = content()
        state = AnchorState()
    }

    public var body: some View {
        GeometryReader { viewport in
            scrollBody(viewportHeight: viewport.size.height)
        }
    }

    private func scrollBody(viewportHeight: CGFloat) -> some View {
        ScrollViewReader { proxy in
            ScrollView { scrollInner(viewportHeight: viewportHeight) }
                .coordinateSpace(name: "anchoredScroll")
                .safeAreaInset(edge: .bottom) { latestButton(proxy) }
                .onAppear { scrollIfNeeded(proxy) }
        }
    }

    private func scrollIfNeeded(_ proxy: ScrollViewProxy) {
        if autoScrollToBottom { proxy.scrollTo("tail", anchor: .bottom) }
    }

    private func scrollInner(viewportHeight: CGFloat) -> some View {
        content
            .background(alignment: .bottom) { Color.clear.frame(height: 1).id("tail") }
            .background(tail(viewportHeight: viewportHeight))
    }

    @ViewBuilder private func latestButton(_ proxy: ScrollViewProxy) -> some View {
        if showJumpToLatest && state.isDetached {
            Button("Jump to latest") {
                withAnimation(.easeOut(duration: 0.2)) { proxy.scrollTo("tail", anchor: .bottom) }
                state.isDetached = false
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.small)
            .padding(.bottom, bottomInset)
        }
    }

    private func tail(viewportHeight: CGFloat) -> some View {
        TailReader { state.isDetached = $0 > viewportHeight + 24 }
    }
}

@Observable private final class AnchorState { var isDetached = false }

private struct TailReader: View {
    let onChange: (CGFloat) -> Void

    var body: some View {
        GeometryReader { geometry in
            Color.clear.preference(
                key: TailPreference.self,
                value: geometry.frame(in: .named("anchoredScroll")).maxY
            )
        }
        .frame(height: 0)
        .onPreferenceChange(TailPreference.self) { position in
            onChange(position)
        }
    }
}

private struct TailPreference: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}
