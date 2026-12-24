import SwiftUI

public enum WorkstreamViewMode: String, CaseIterable, Identifiable, Sendable {
    case active
    case byDomain
    case decisions
    case queuedTimers

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .active: "Active"
        case .byDomain: "By domain"
        case .decisions: "Decisions"
        case .queuedTimers: "Queued / timers"
        }
    }
}

public struct WorkstreamCardItem: Sendable, Equatable, Identifiable {
    public let id: String
    public let title: String
    public let status: String
    public let focus: String
    public let seats: String
    public let tasks: String
    public let activity: String
    public let timer: String
    public let domain: String
    public let isIdle: Bool
    public let isDecision: Bool
    public let isQueued: Bool

    public init(
        id: String,
        title: String,
        status: String,
        focus: String,
        seats: String,
        tasks: String,
        activity: String,
        timer: String,
        domain: String,
        isIdle: Bool,
        isDecision: Bool,
        isQueued: Bool
    ) {
        self.id = id
        self.title = title
        self.status = status
        self.focus = focus
        self.seats = seats
        self.tasks = tasks
        self.activity = activity
        self.timer = timer
        self.domain = domain
        self.isIdle = isIdle
        self.isDecision = isDecision
        self.isQueued = isQueued
    }
}

public struct WorkstreamsBaseCardView: View {
    public let items: [WorkstreamCardItem]
    @State private var mode: WorkstreamViewMode = .active
    @State private var showIdle = false
    @State private var isCollapsed = false

    public init(items: [WorkstreamCardItem]) {
        self.items = items
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            header
            if !isCollapsed {
                tabs
                table
            }
        }
        .padding(WorkshopTokens.Spacing.md)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md).strokeBorder(
                WorkshopTokens.Surface.border, lineWidth: 1))
    }

    private var header: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Text("Workstreams")
                .font(WorkshopTokens.Typography.bodyMedium)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if idleCount > 0 {
                Button("+\(idleCount) idle") { showIdle.toggle() }.buttonStyle(.bordered).controlSize(.small)
            }
            Button(isCollapsed ? "Expand" : "Collapse") { isCollapsed.toggle() }
                .buttonStyle(.borderless)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
        }
    }

    private var tabs: some View {
        Picker("Workstream view", selection: $mode) {
            ForEach(WorkstreamViewMode.allCases) { item in Text(item.label).tag(item) }
        }
        .pickerStyle(.segmented)
        .controlSize(.small)
    }

    private var table: some View {
        VStack(spacing: 0) {
            columnRow(isHeader: true, item: headerItem)
            ForEach(filteredItems) { item in columnRow(isHeader: false, item: item) }
            if filteredItems.isEmpty { emptyText }
        }
    }

    private func columnRow(isHeader: Bool, item: WorkstreamCardItem) -> some View {
        Grid(
            alignment: .leading, horizontalSpacing: WorkshopTokens.Spacing.sm,
            verticalSpacing: WorkshopTokens.Spacing.xxs
        ) {
            GridRow {
                cell(item.title, width: 150)
                cell(item.status, width: 72)
                cell(item.focus, width: 170)
                cell(item.seats, width: 72)
                cell(item.tasks, width: 72)
                cell(item.activity, width: 72)
                cell(item.timer, width: 82)
            }
        }
        .font(isHeader ? WorkshopTokens.Typography.captionBold : WorkshopTokens.Typography.caption)
        .foregroundStyle(isHeader ? WorkshopTokens.Surface.textSecondary : WorkshopTokens.Surface.textPrimary)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .overlay(alignment: .bottom) { Rectangle().fill(WorkshopTokens.Surface.border).frame(height: 1) }
    }

    private var headerItem: WorkstreamCardItem {
        WorkstreamCardItem(
            id: "header", title: "Workstream", status: "Status", focus: "Current focus",
            seats: "Seats", tasks: "Tasks", activity: "Activity", timer: "Next timer",
            domain: "", isIdle: false, isDecision: false, isQueued: false)
    }

    private var emptyText: some View {
        Text("No workstreams")
            .foregroundStyle(WorkshopTokens.Surface.textTertiary)
            .padding(.vertical, WorkshopTokens.Spacing.md)
    }

    private func cell(_ value: String, width: CGFloat) -> some View {
        Text(value)
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(width: width, alignment: .leading)
    }

    private var idleCount: Int { items.filter(\.isIdle).count }

    private var filteredItems: [WorkstreamCardItem] {
        let visible = showIdle ? items : items.filter { !$0.isIdle }
        switch mode {
        case .active: return visible.filter { !$0.isIdle }
        case .byDomain: return visible.sorted { ($0.domain, $0.title) < ($1.domain, $1.title) }
        case .decisions: return visible.filter(\.isDecision)
        case .queuedTimers: return visible.filter(\.isQueued)
        }
    }
}
