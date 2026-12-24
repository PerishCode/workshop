import Foundation
import Observation

@Observable @MainActor
public final class ChannelsStore {
    public var channels: [ChannelRecord] = []
    public var channelOverview: ChannelOverviewRecord?
    public var selectedChannelId: String?
    public var threads: [ChannelThreadSummary] = []
    public var selectedChatId: String?
    public var timeline: [ChannelTimelineItem] = []
    public var securityEvents: [ChannelSecurityEvent] = []
    public var dispatches: [ChannelDispatchLink] = []
    public var rules: [ChannelRuleRecord] = []
    public var mutedChatIds: Set<String> = []
    public var filter: ChannelThreadFilter = .all
    public var selectedPanel: ChannelPanel = .direct
    public var isDrawerOpen = false
    public var rawInspectItemId: String?
    public var isSavingProfile = false
    public var profileError: String?
    public var searchQuery = ""
    public var activeTagFilter: String?
    public var tagError: String?
    public var isSavingTags = false
    public var isRawMode = false
    public var showEphemeralStatus = false
    public var selectedItemId: String?
    public var itemRawOverrides: [String: Bool] = [:]
    public var expandedFoldIds: Set<String> = []
    public var threadsNextCursor: String?
    public var timelineNextCursor: String?
    public var timelinePrevCursor: String?
    public var hasMoreThreads = false
    public var hasMoreTimeline = false
    public var hasOlderTimeline = false
    public var retentionDays = 14
    public var isLoadingThreads = false
    public var isLoadingTimeline = false
    public var isLoadingOlder = false
    public var lastError: String?
    public var onOpenDispatchGroup: ((String) -> Void)?
    public var selectedChannel: ChannelRecord? {
        channels.first { $0.id == selectedChannelId }
    }
    public var selectedChannelMetrics: ChannelMetricRecord? {
        guard let selectedChannelId else { return nil }
        return channelOverview?.channels.first { $0.id == selectedChannelId }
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
        ChannelTimelineHelper.filterThreads(
            threads.filter { (selectedPanel == .group) == $0.isGroup },
            by: filter,
            query: searchQuery,
            tag: activeTagFilter,
            mutedChatIds: mutedChatIds,
            timeline: timeline
        )
    }
    public var foldedTimeline: [FoldedTimelineEntry] {
        let visible = ChannelTimelineHelper.filterTimeline(timeline, showEphemeral: showEphemeralStatus)
        return ChannelTimelineHelper.fold(visible)
    }
    public var selectedItem: ChannelTimelineItem? {
        guard let id = selectedItemId else { return nil }
        return timeline.first { $0.id == id }
    }
    var selectedThreadIndex: Int? {
        guard let selectedChatId else { return nil }
        return threads.firstIndex { $0.id == selectedChatId || $0.chatId == selectedChatId }
    }
    let client: DaemonClient
    fileprivate var searchTask: Task<Void, Never>?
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
    public func setSearchQuery(_ query: String) {
        searchQuery = query
        searchTask?.cancel()
        guard let channelId = selectedChannelId else { return }
        searchTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(200))
            guard !Task.isCancelled, let self else { return }
            await self.fetchThreadsPage(channelId: channelId, cursor: nil, append: false)
        }
    }
    public func toggleTagFilter(_ rawTag: String) async {
        let clean = ChannelTimelineHelper.normalizeTag(rawTag)
        guard !clean.isEmpty else { return }
        if activeTagFilter?.lowercased() == clean.lowercased() {
            activeTagFilter = nil
        } else {
            activeTagFilter = clean
        }
        searchTask?.cancel()
        guard let channelId = selectedChannelId else { return }
        await fetchThreadsPage(channelId: channelId, cursor: nil, append: false)
    }
    public func clearTagFilter() async {
        activeTagFilter = nil
        searchTask?.cancel()
        guard let channelId = selectedChannelId else { return }
        await fetchThreadsPage(channelId: channelId, cursor: nil, append: false)
    }
    public func addTag(_ rawTag: String, to chatId: String) async {
        let clean = ChannelTimelineHelper.normalizeTag(rawTag)
        guard !clean.isEmpty else { return }
        let current = threads.first { $0.chatId == chatId }?.tags ?? []
        await setThreadTags(chatId: chatId, tags: current + [clean])
    }
    public func removeTag(_ rawTag: String, from chatId: String) async {
        let target = ChannelTimelineHelper.normalizeTag(rawTag).lowercased()
        let current = threads.first { $0.chatId == chatId }?.tags ?? []
        let next = current.filter { ChannelTimelineHelper.normalizeTag($0).lowercased() != target }
        await setThreadTags(chatId: chatId, tags: next)
    }
    public func setThreadTags(chatId: String, tags: [String]) async {
        guard let channelId = selectedChannelId else { return }
        let normalized = ChannelTimelineHelper.normalizeTags(tags)
        let previous = threads.first { $0.chatId == chatId }?.tags ?? []
        setLocalThreadTags(chatId: chatId, tags: normalized)
        isSavingTags = true
        defer { isSavingTags = false }
        do {
            let response = try await client.setThreadTags(
                channelId: channelId, chatId: chatId, tags: normalized
            )
            setLocalThreadTags(chatId: chatId, tags: ChannelTimelineHelper.normalizeTags(response.tags))
            tagError = nil
            lastError = nil
        } catch {
            setLocalThreadTags(chatId: chatId, tags: previous)
            tagError = "Tags unavailable: \(error.localizedDescription)"
            lastError = tagError
        }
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
    public func selectPanel(_ panel: ChannelPanel) async {
        guard selectedPanel != panel else { return }
        selectedPanel = panel
        selectedChatId = nil
        rawInspectItemId = nil
        profileError = nil
        resetTimelineState()
        if let first = filteredThreads.first {
            await selectThread(first)
            return
        }
        guard let channelId = selectedChannelId, !searchQuery.isEmpty || activeTagFilter != nil else { return }
        await fetchThreadsPage(channelId: channelId, cursor: nil, append: false)
        if let first = filteredThreads.first { await selectThread(first) }
    }
    public func toggleDrawer() { isDrawerOpen.toggle() }
    public func closeRaw() { rawInspectItemId = nil }
    public func inspectRaw(_ itemId: String) {
        rawInspectItemId = itemId
        selectedItemId = itemId
        isDrawerOpen = true
    }
    public func loadChannels() async {
        do {
            channels = try await client.listChannels().filter { !$0.isRetired }
            lastError = nil
            if let current = selectedChannelId, channels.contains(where: { $0.id == current }) {
                await selectChannel(current)
                return
            }
            for channel in channels {
                await selectChannel(channel.id)
                if !threads.isEmpty { return }
            }
        } catch {
            lastError = error.localizedDescription
        }
    }
    public func selectChannel(_ id: String) async {
        selectedChannelId = id
        resetChannelState()
        await loadChannelOverview()
        await loadRules(id)
        await fetchThreadsPage(channelId: id, cursor: nil, append: false)
        if filteredThreads.isEmpty, let fallback = threads.first {
            selectedPanel = fallback.isGroup ? .group : .direct
        }
        if let first = filteredThreads.first {
            await selectThread(first)
        }
    }
    public func loadChannelOverview() async {
        do { channelOverview = try await client.fetchChannelOverview() } catch { channelOverview = nil }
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
        let hasFilter = ChannelTimelineHelper.trimmed(searchQuery) != nil || activeTagFilter != nil
        let chatType: String? = hasFilter ? selectedPanel.chatType : nil
        do {
            let page = try await client.listChannelThreads(
                channelId: channelId,
                q: searchQuery,
                tag: activeTagFilter,
                chatType: chatType,
                cursor: cursor
            )
            if append || hasFilter {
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
                timelinePrevCursor = page.prevCursor
                hasOlderTimeline = page.effectiveHasOlder
                retentionDays = page.retentionDays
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
    private func setLocalThreadTags(chatId: String, tags: [String]) {
        for index in threads.indices where threads[index].chatId == chatId {
            threads[index].tags = tags
        }
    }
}
