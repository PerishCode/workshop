import Foundation
import Observation

@Observable @MainActor
public final class ChannelsStore {
    public var channels: [ChannelRecord] = []
    public var selectedChannelId: String?
    public var threads: [ChannelThreadSummary] = []
    public var selectedChatId: String?
    public var timeline: [ChannelTimelineItem] = []
    public var securityEvents: [ChannelSecurityEvent] = []
    public var dispatches: [ChannelDispatchLink] = []
    public var rules: [ChannelRuleRecord] = []
    public var mutedChatIds: Set<String> = []
    public var filter: ChannelThreadFilter = .all
    public var isRawMode = false
    public var showEphemeralStatus = false
    public var selectedItemId: String?
    public var itemRawOverrides: [String: Bool] = [:]
    public var expandedFoldIds: Set<String> = []
    public var threadsNextCursor: String?
    public var timelineNextCursor: String?
    public var hasMoreThreads = false
    public var hasMoreTimeline = false
    public var isLoadingThreads = false
    public var isLoadingTimeline = false
    public var lastError: String?

    public var onOpenDispatchGroup: ((String) -> Void)?

    public var selectedChannel: ChannelRecord? {
        channels.first { $0.id == selectedChannelId }
    }

    public var selectedThread: ChannelThreadSummary? {
        guard let key = selectedChatId else { return nil }
        return threads.first { $0.id == key || $0.chatId == key }
    }

    public var isPaused: Bool {
        selectedChannel?.isPaused ?? false
    }

    public var isSelectedThreadMuted: Bool {
        guard let thread = selectedThread else { return false }
        return isThreadMuted(thread)
    }

    public var filteredThreads: [ChannelThreadSummary] {
        ChannelTimelineHelper.filterThreads(threads, by: filter, mutedChatIds: mutedChatIds, timeline: timeline)
    }

    public var foldedTimeline: [FoldedTimelineEntry] {
        let visible = ChannelTimelineHelper.filterTimeline(timeline, showEphemeral: showEphemeralStatus)
        return ChannelTimelineHelper.fold(visible)
    }

    public var selectedItem: ChannelTimelineItem? {
        guard let id = selectedItemId else { return nil }
        return timeline.first { $0.id == id }
    }

    private let client: DaemonClient

    public init(client: DaemonClient) {
        self.client = client
    }

    public func isThreadMuted(_ thread: ChannelThreadSummary) -> Bool {
        thread.isMuted || mutedChatIds.contains(thread.chatId)
    }

    public func effectiveRawMode(for itemId: String) -> Bool {
        itemRawOverrides[itemId] ?? isRawMode
    }

    public func toggleRawMode() {
        isRawMode.toggle()
    }

    public func toggleItemRawMode(_ itemId: String) {
        itemRawOverrides[itemId] = !effectiveRawMode(for: itemId)
    }

    public func toggleFoldExpanded(_ entryId: String) {
        if expandedFoldIds.contains(entryId) {
            expandedFoldIds.remove(entryId)
        } else {
            expandedFoldIds.insert(entryId)
        }
    }

    public func toggleEphemeralStatus() async {
        await setShowEphemeralStatus(!showEphemeralStatus)
    }

    public func setShowEphemeralStatus(_ show: Bool) async {
        showEphemeralStatus = show
        guard let channelId = selectedChannelId, let thread = selectedThread else { return }
        await fetchTimelinePage(channelId: channelId, thread: thread, cursor: nil, append: false)
    }

    public func loadChannels() async {
        do {
            channels = try await client.listChannels().filter { !$0.isRetired }
            lastError = nil
            if let current = selectedChannelId, channels.contains(where: { $0.id == current }) {
                await selectChannel(current)
            } else if let first = channels.first {
                await selectChannel(first.id)
            }
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func selectChannel(_ id: String) async {
        selectedChannelId = id
        resetChannelState()
        await loadRules(id)
        await fetchThreadsPage(channelId: id, cursor: nil, append: false)
        if let first = threads.first {
            await selectThread(first)
        }
    }

    public func selectThread(_ chatId: String) async {
        if let match = threads.first(where: { $0.id == chatId || $0.chatId == chatId }) {
            await selectThread(match)
            return
        }
        await selectThread(ChannelThreadSummary(chatId: chatId))
    }

    public func selectThread(_ thread: ChannelThreadSummary) async {
        guard let channelId = selectedChannelId else { return }
        selectedChatId = thread.id
        resetTimelineState()
        await fetchTimelinePage(channelId: channelId, thread: thread, cursor: nil, append: false)
        selectedItemId = timeline.last?.id
    }

    public func loadMoreThreads() async {
        guard let channelId = selectedChannelId, let cursor = threadsNextCursor, hasMoreThreads else { return }
        await fetchThreadsPage(channelId: channelId, cursor: cursor, append: true)
    }

    public func loadMoreTimeline() async {
        guard
            let channelId = selectedChannelId,
            let thread = selectedThread,
            let cursor = timelineNextCursor,
            hasMoreTimeline
        else { return }
        await fetchTimelinePage(channelId: channelId, thread: thread, cursor: cursor, append: true)
    }

    public func toggleMuteThread() async {
        guard let thread = selectedThread else { return }
        await toggleMuteThread(thread)
    }

    public func toggleMuteThread(_ thread: ChannelThreadSummary) async {
        guard let channelId = selectedChannelId else { return }
        let matching = rules.filter { $0.isMuteRule && $0.chatId == thread.chatId }
        do {
            try await applyMuteToggle(channelId: channelId, chatId: thread.chatId, matching: matching)
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func toggleKillSwitch() async {
        guard let channel = selectedChannel else { return }
        do {
            let updated =
                channel.isPaused
                ? try await client.resumeChannel(id: channel.id, mode: channel.preferredResumeMode)
                : try await client.pauseChannel(id: channel.id)
            replaceChannel(updated)
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func openDispatchGroup(_ groupId: String) {
        onOpenDispatchGroup?(groupId)
    }

    public func replaceChannel(_ updated: ChannelRecord) {
        if let index = channels.firstIndex(where: { $0.id == updated.id }) {
            channels[index] = updated
        } else {
            channels.append(updated)
        }
    }

    private func resetChannelState() {
        threads = []
        threadsNextCursor = nil
        hasMoreThreads = false
        selectedChatId = nil
        resetTimelineState()
    }

    private func resetTimelineState() {
        timeline = []
        securityEvents = []
        dispatches = []
        timelineNextCursor = nil
        hasMoreTimeline = false
        selectedItemId = nil
        itemRawOverrides = [:]
        expandedFoldIds = []
    }

    private func loadRules(_ channelId: String) async {
        do {
            let loaded = try await client.listChannelRules(channelId: channelId)
            rules = loaded
            mutedChatIds = Set(loaded.filter(\.isMuteRule).compactMap(\.chatId))
        } catch {
            rules = []
            mutedChatIds = []
        }
    }

    private func applyMuteToggle(channelId: String, chatId: String, matching: [ChannelRuleRecord]) async throws {
        if matching.isEmpty {
            let created = try await client.createMuteRule(channelId: channelId, chatId: chatId)
            rules.append(created)
            mutedChatIds.insert(chatId)
            setLocalThreadMuted(chatId: chatId, muted: true)
            return
        }
        for rule in matching {
            try await client.deleteChannelRule(channelId: channelId, ruleId: rule.id)
        }
        let removedIds = Set(matching.map(\.id))
        rules.removeAll { removedIds.contains($0.id) }
        mutedChatIds.remove(chatId)
        setLocalThreadMuted(chatId: chatId, muted: false)
    }

    private func fetchThreadsPage(channelId: String, cursor: String?, append: Bool) async {
        isLoadingThreads = true
        defer { isLoadingThreads = false }
        do {
            let page = try await client.listChannelThreads(channelId: channelId, cursor: cursor)
            if append {
                let seen = Set(threads.map(\.id))
                threads.append(contentsOf: page.threads.filter { !seen.contains($0.id) })
            } else {
                threads = page.threads
            }
            for thread in page.threads where thread.isMuted {
                mutedChatIds.insert(thread.chatId)
            }
            threadsNextCursor = page.nextCursor
            hasMoreThreads = page.hasMore
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func fetchTimelinePage(
        channelId: String,
        thread: ChannelThreadSummary,
        cursor: String?,
        append: Bool
    ) async {
        isLoadingTimeline = true
        defer { isLoadingTimeline = false }
        do {
            let page = try await client.getChannelThread(
                channelId: channelId,
                chatId: thread.chatId,
                threadId: thread.threadId,
                cursor: cursor,
                includeEphemeral: showEphemeralStatus
            )
            let merged = ChannelTimelineHelper.mergeTimeline(items: page.items, securityEvents: page.securityEvents)
            if append {
                let seen = Set(timeline.map(\.id))
                timeline.append(contentsOf: merged.filter { !seen.contains($0.id) })
                let seenSec = Set(securityEvents.map(\.id))
                securityEvents.append(contentsOf: page.securityEvents.filter { !seenSec.contains($0.id) })
            } else {
                timeline = merged
                securityEvents = page.securityEvents
                dispatches = page.dispatches ?? []
            }
            timelineNextCursor = page.nextCursor
            hasMoreTimeline = page.hasMore
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func setLocalThreadMuted(chatId: String, muted: Bool) {
        for index in threads.indices where threads[index].chatId == chatId {
            threads[index].muted = muted
        }
    }
}
