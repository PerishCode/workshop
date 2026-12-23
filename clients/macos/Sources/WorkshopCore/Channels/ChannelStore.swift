import Foundation

@MainActor
extension WorkbenchStore {
    public var selectedChannel: ChannelRecord? {
        channels.first { $0.id == selectedChannelId }
    }

    public var selectedThread: ChannelThreadSummary? {
        guard let key = selectedThreadKey else { return nil }
        return channelThreads.first { $0.id == key }
    }

    public var filteredChannelThreads: [ChannelThreadSummary] {
        ChannelTimelineHelper.filterThreads(channelThreads, by: channelFilter, mutedChatIds: mutedChatIds)
    }

    public var foldedChannelTimeline: [FoldedTimelineEntry] {
        let visible = ChannelTimelineHelper.filterTimeline(
            channelTimelineItems,
            showEphemeral: showEphemeralStatus
        )
        return ChannelTimelineHelper.fold(visible)
    }

    public var selectedChannelItem: ChannelTimelineItem? {
        guard let id = selectedChannelItemId else { return nil }
        return channelTimelineItems.first { $0.id == id }
    }

    public func isThreadMuted(_ thread: ChannelThreadSummary) -> Bool {
        thread.isMuted || mutedChatIds.contains(thread.chatId)
    }

    public func effectiveViewMode(for itemId: String) -> ChannelViewMode {
        itemViewOverrides[itemId] ?? channelViewMode
    }

    public func toggleItemViewMode(_ itemId: String) {
        let current = effectiveViewMode(for: itemId)
        itemViewOverrides[itemId] = current == .rendered ? .raw : .rendered
    }

    public func toggleFoldExpanded(_ entryId: String) {
        if expandedFoldIds.contains(entryId) {
            expandedFoldIds.remove(entryId)
        } else {
            expandedFoldIds.insert(entryId)
        }
    }

    public func setShowEphemeralStatus(_ show: Bool) async {
        showEphemeralStatus = show
        guard let channelId = selectedChannelId, let thread = selectedThread else { return }
        await fetchTimelinePage(channelId: channelId, thread: thread, cursor: nil, append: false)
    }

    public func toggleShowEphemeralStatus() async {
        await setShowEphemeralStatus(!showEphemeralStatus)
    }

    public func setWorkspaceMode(_ mode: WorkspaceMode) async {
        workspaceMode = mode
        if mode == .channels && channels.isEmpty {
            await loadChannels()
        }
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
        channelThreads = []
        threadsNextCursor = nil
        threadsHasMore = false
        selectedThreadKey = nil
        channelTimelineItems = []
        channelSecurityEvents = []
        channelDispatches = []
        timelineNextCursor = nil
        timelineHasMore = false
        selectedChannelItemId = nil
        itemViewOverrides = [:]
        expandedFoldIds = []
        await loadChannelRules(id)
        await fetchThreadsPage(channelId: id, cursor: nil, append: false)
        if let first = channelThreads.first {
            await selectThread(first)
        }
    }

    public func loadMoreThreads() async {
        guard let channelId = selectedChannelId, let cursor = threadsNextCursor, threadsHasMore else { return }
        await fetchThreadsPage(channelId: channelId, cursor: cursor, append: true)
    }

    public func selectThread(_ thread: ChannelThreadSummary) async {
        guard let channelId = selectedChannelId else { return }
        selectedThreadKey = thread.id
        channelTimelineItems = []
        channelSecurityEvents = []
        channelDispatches = []
        timelineNextCursor = nil
        timelineHasMore = false
        selectedChannelItemId = nil
        itemViewOverrides = [:]
        expandedFoldIds = []
        await fetchTimelinePage(channelId: channelId, thread: thread, cursor: nil, append: false)
        selectedChannelItemId = channelTimelineItems.last?.id
    }

    public func loadMoreTimeline() async {
        guard
            let channelId = selectedChannelId,
            let thread = selectedThread,
            let cursor = timelineNextCursor,
            timelineHasMore
        else { return }
        await fetchTimelinePage(channelId: channelId, thread: thread, cursor: cursor, append: true)
    }

    public func toggleMuteThread(_ thread: ChannelThreadSummary) async {
        guard let channelId = selectedChannelId else { return }
        let matching = channelRules.filter { $0.isMuteRule && $0.chatId == thread.chatId }
        do {
            try await applyMuteToggle(channelId: channelId, chatId: thread.chatId, matching: matching)
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func applyMuteToggle(channelId: String, chatId: String, matching: [ChannelRule]) async throws {
        if matching.isEmpty {
            let created = try await client.createMuteRule(channelId: channelId, chatId: chatId)
            channelRules.append(created)
            mutedChatIds.insert(chatId)
            setLocalThreadMuted(chatId: chatId, muted: true)
            return
        }
        for rule in matching {
            try await client.deleteChannelRule(channelId: channelId, ruleId: rule.id)
        }
        let removedIds = Set(matching.map(\.id))
        channelRules.removeAll { removedIds.contains($0.id) }
        mutedChatIds.remove(chatId)
        setLocalThreadMuted(chatId: chatId, muted: false)
    }

    public func toggleChannelPause(_ channel: ChannelRecord) async {
        do {
            let updated: ChannelRecord
            if channel.isPaused {
                updated = try await client.resumeChannel(id: channel.id, mode: channel.preferredResumeMode)
            } else {
                updated = try await client.pauseChannel(id: channel.id)
            }
            replaceChannel(updated)
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func openDispatchGroup(_ groupId: String) async {
        workspaceMode = .groups
        await selectGroup(groupId)
    }

    private func loadChannelRules(_ channelId: String) async {
        do {
            let rules = try await client.listChannelRules(channelId: channelId)
            channelRules = rules
            mutedChatIds = Set(rules.filter(\.isMuteRule).compactMap(\.chatId))
        } catch {
            channelRules = []
            mutedChatIds = []
        }
    }

    private func fetchThreadsPage(channelId: String, cursor: String?, append: Bool) async {
        loadingThreads = true
        defer { loadingThreads = false }
        do {
            let page = try await client.listChannelThreads(channelId: channelId, cursor: cursor)
            if append {
                let seen = Set(channelThreads.map(\.id))
                channelThreads.append(contentsOf: page.threads.filter { !seen.contains($0.id) })
            } else {
                channelThreads = page.threads
            }
            for thread in page.threads where thread.isMuted {
                mutedChatIds.insert(thread.chatId)
            }
            threadsNextCursor = page.nextCursor
            threadsHasMore = page.hasMore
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
        loadingTimeline = true
        defer { loadingTimeline = false }
        do {
            let page = try await client.getChannelThread(
                channelId: channelId,
                chatId: thread.chatId,
                threadId: thread.threadId,
                cursor: cursor,
                includeEphemeral: showEphemeralStatus
            )
            let merged = ChannelTimelineHelper.mergeTimeline(
                items: page.items,
                securityEvents: page.securityEvents
            )
            if append {
                let seen = Set(channelTimelineItems.map(\.id))
                channelTimelineItems.append(contentsOf: merged.filter { !seen.contains($0.id) })
                let seenSec = Set(channelSecurityEvents.map(\.id))
                channelSecurityEvents.append(contentsOf: page.securityEvents.filter { !seenSec.contains($0.id) })
            } else {
                channelTimelineItems = merged
                channelSecurityEvents = page.securityEvents
                channelDispatches = page.dispatches ?? []
            }
            timelineNextCursor = page.nextCursor
            timelineHasMore = page.hasMore
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func setLocalThreadMuted(chatId: String, muted: Bool) {
        for index in channelThreads.indices where channelThreads[index].chatId == chatId {
            channelThreads[index].muted = muted
        }
    }

    func replaceChannel(_ updated: ChannelRecord) {
        if let index = channels.firstIndex(where: { $0.id == updated.id }) {
            channels[index] = updated
        } else {
            channels.append(updated)
        }
    }
}
