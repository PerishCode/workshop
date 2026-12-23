import SwiftUI

public struct AnchorFrameData: Sendable, Equatable {
    public let id: String
    public let role: String
    public let label: String
    public let bounds: CGRect
    public let file: String
    public let line: Int
    public let inToolbar: Bool

    public init(
        id: String,
        role: String,
        label: String,
        bounds: CGRect,
        file: String = "",
        line: Int = 0,
        inToolbar: Bool = false
    ) {
        self.id = id
        self.role = role
        self.label = label
        self.bounds = bounds
        self.file = file
        self.line = line
        self.inToolbar = inToolbar
    }
}

public struct AnchorSink: Sendable {
    public let report: @Sendable (AnchorFrameData) -> Void
    public let remove: @Sendable (String) -> Void
    public let registerAction: @Sendable (String, @escaping @MainActor (String, String?) async -> Bool) -> Void

    public init(
        report: @escaping @Sendable (AnchorFrameData) -> Void,
        remove: @escaping @Sendable (String) -> Void = { _ in },
        registerAction: @escaping @Sendable (String, @escaping @MainActor (String, String?) async -> Bool) -> Void = {
            _, _ in
        }
    ) {
        self.report = report
        self.remove = remove
        self.registerAction = registerAction
    }

    public static let noop = AnchorSink(report: { _ in }, remove: { _ in }, registerAction: { _, _ in })
}

private struct AnchorSinkKey: EnvironmentKey {
    static let defaultValue = AnchorSink.noop
}

private struct CopyActionKey: EnvironmentKey {
    static let defaultValue: (@Sendable (String) -> Void)? = nil
}

extension EnvironmentValues {
    public var workshopAnchorSink: AnchorSink {
        get { self[AnchorSinkKey.self] }
        set { self[AnchorSinkKey.self] = newValue }
    }

    public var workshopCopyAction: (@Sendable (String) -> Void)? {
        get { self[CopyActionKey.self] }
        set { self[CopyActionKey.self] = newValue }
    }
}

private final class AnchorFrameCache: @unchecked Sendable {
    private let lock = NSLock()
    private var lastFrame: CGRect?

    func shouldEmit(_ frame: CGRect) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if lastFrame == frame { return false }
        lastFrame = frame
        return true
    }

    func reset() {
        lock.lock()
        lastFrame = nil
        lock.unlock()
    }
}

public struct UIAnchorModifier: ViewModifier {
    @Environment(\.workshopAnchorSink) private var sink
    let id: String
    let role: String
    let label: String
    let onReport: (@Sendable (AnchorFrameData) -> Void)?
    let onAction: (@MainActor (String, String?) async -> Bool)?
    let file: String
    let line: Int
    let inToolbar: Bool
    @State private var cache = AnchorFrameCache()

    public func body(content: Content) -> some View {
        content
            .accessibilityIdentifier(id)
            .background(anchorProbe.allowsHitTesting(false))
    }

    private var anchorProbe: some View {
        GeometryReader { proxy in
            probeView(frame: proxy.frame(in: .global))
        }
    }

    private func probeView(frame: CGRect) -> some View {
        Color.clear
            .onAppear {
                registerHandlerIfNeeded()
                emit(frame: frame)
            }
            .onChange(of: frame) { _, newFrame in emit(frame: newFrame) }
            .onDisappear {
                cache.reset()
                sink.remove(id)
            }
    }

    private func registerHandlerIfNeeded() {
        guard let onAction else { return }
        sink.registerAction(id, onAction)
    }

    private func emit(frame: CGRect) {
        guard !id.isEmpty, frame.width > 0, frame.height > 0, cache.shouldEmit(frame) else { return }
        let data = AnchorFrameData(
            id: id,
            role: role,
            label: label,
            bounds: frame,
            file: file,
            line: line,
            inToolbar: inToolbar
        )
        sink.report(data)
        onReport?(data)
    }
}

extension View {
    public func workshopAnchorSink(_ sink: AnchorSink) -> some View {
        environment(\.workshopAnchorSink, sink)
    }

    public func workshopCopyAction(_ action: @escaping @Sendable (String) -> Void) -> some View {
        environment(\.workshopCopyAction, action)
    }

    public func uiAnchor(
        id: String,
        role: String = "group",
        label: String = "",
        inToolbar: Bool = false,
        onReport: (@Sendable (AnchorFrameData) -> Void)? = nil,
        onAction: (@MainActor (String, String?) async -> Bool)? = nil,
        file: String = #fileID,
        line: Int = #line
    ) -> some View {
        modifier(
            UIAnchorModifier(
                id: id,
                role: role,
                label: label,
                onReport: onReport,
                onAction: onAction,
                file: file,
                line: line,
                inToolbar: inToolbar
            )
        )
    }
}
