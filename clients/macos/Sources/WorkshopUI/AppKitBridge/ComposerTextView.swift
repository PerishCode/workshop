import AppKit
import SwiftUI

public struct MentionCompletionModel: Equatable, Sendable {
    public let query: String
    public let range: Range<String.Index>

    public init(query: String, range: Range<String.Index>) {
        self.query = query
        self.range = range
    }

    public static func current(in text: String, cursor: Int) -> MentionCompletionModel? {
        let end = text.index(text.startIndex, offsetBy: min(max(cursor, 0), text.count))
        let prefix = text[..<end]
        guard let at = prefix.lastIndex(of: "@") else { return nil }
        let before = at == prefix.startIndex ? nil : prefix[prefix.index(before: at)]
        guard before == nil || before == " " || before == "\n" || before == "\t" else { return nil }
        let query = String(prefix[prefix.index(after: at)...])
        guard !query.contains(where: { $0.isWhitespace }) else { return nil }
        return MentionCompletionModel(query: query, range: at..<end)
    }

    public static func replacement(in text: String, cursor: Int, candidate: String) -> String? {
        guard let model = current(in: text, cursor: cursor) else { return nil }
        return text.replacingCharacters(in: model.range, with: "@\(candidate) ")
    }
}

public struct ComposerTextView: NSViewRepresentable {
    @Binding public var text: String
    public var placeholder: String
    public var mentionCandidates: [String]
    public var focusToken: Int
    public var minHeight: CGFloat
    public var maxHeight: CGFloat
    public var onSubmit: () -> Void

    public init(
        text: Binding<String>, placeholder: String = "Write a message", mentionCandidates: [String] = [],
        focusToken: Int = 0, minHeight: CGFloat = 36, maxHeight: CGFloat = 180, onSubmit: @escaping () -> Void = {}
    ) {
        _text = text
        self.placeholder = placeholder
        self.mentionCandidates = mentionCandidates
        self.focusToken = focusToken
        self.minHeight = minHeight
        self.maxHeight = maxHeight
        self.onSubmit = onSubmit
    }

    public func makeCoordinator() -> Coordinator { Coordinator(self) }

    public func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = false
        scroll.drawsBackground = false
        let view = ComposerNativeTextView()
        view.delegate = context.coordinator
        view.onSubmit = onSubmit
        view.onNewline = { [weak view] in view?.insertNewline(nil) }
        view.string = text
        view.font = .systemFont(ofSize: 14)
        view.textColor = .labelColor
        view.backgroundColor = .clear
        view.drawsBackground = false
        view.isRichText = false
        view.isVerticallyResizable = true
        view.isHorizontallyResizable = false
        view.autoresizingMask = [.width]
        scroll.documentView = view
        context.coordinator.install(view, scroll: scroll)
        return scroll
    }

    public func updateNSView(_ scroll: NSScrollView, context: Context) {
        guard let view = scroll.documentView as? ComposerNativeTextView else { return }
        context.coordinator.parent = self
        view.onSubmit = onSubmit
        if view.string != text { view.string = text }
        context.coordinator.updateHeight()
        if context.coordinator.focusToken != focusToken {
            context.coordinator.focusToken = focusToken
            scroll.window?.makeFirstResponder(view)
        }
    }

    public final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: ComposerTextView
        fileprivate weak var view: ComposerNativeTextView?
        weak var scroll: NSScrollView?
        var focusToken = 0

        init(_ parent: ComposerTextView) { self.parent = parent }

        fileprivate func install(_ view: ComposerNativeTextView, scroll: NSScrollView) {
            self.view = view
            self.scroll = scroll
            updateHeight()
        }

        func updateHeight() {
            guard let view, let scroll else { return }
            let width = max(scroll.contentView.bounds.width, 1)
            let size = view.layoutManager?.usedRect(for: view.textContainer!).height ?? parent.minHeight
            let height = min(max(size + 14, parent.minHeight), parent.maxHeight)
            scroll.frame.size.height = height
            view.frame.size = CGSize(width: width, height: max(size + 14, height))
        }

        public func textDidChange(_ notification: Notification) {
            guard let view else { return }
            parent.text = view.string
            updateHeight()
        }
    }
}

private final class ComposerNativeTextView: NSTextView {
    var onSubmit: () -> Void = {}
    var onNewline: () -> Void = {}

    override func keyDown(with event: NSEvent) {
        if event.keyCode == 36 || event.keyCode == 76, !hasMarkedText() {
            if event.modifierFlags.contains(.shift) { onNewline() } else { onSubmit() }
            return
        }
        super.keyDown(with: event)
    }
}
