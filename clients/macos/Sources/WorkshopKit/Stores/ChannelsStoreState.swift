import Foundation

extension ChannelsStore {
    func resetChannelState() {
        threads = []
        threadsNextCursor = nil
        hasMoreThreads = false
        selectedChatId = nil
        tagError = nil
        resetTimelineState()
    }
    func resetTimelineState() {
        timeline = []
        securityEvents = []
        dispatches = []
        timelineNextCursor = nil
        timelinePrevCursor = nil
        hasMoreTimeline = false
        hasOlderTimeline = false
        retentionDays = 14
        isLoadingOlder = false
        selectedItemId = nil
        itemRawOverrides = [:]
        expandedFoldIds = []
    }

    public func loadOlderMessages() async {
        guard
            let channelId = selectedChannelId,
            let thread = selectedThread,
            let cursor = timelinePrevCursor,
            hasOlderTimeline,
            !isLoadingOlder,
            !isLoadingTimeline
        else { return }
        isLoadingOlder = true
        defer { isLoadingOlder = false }
        let targetThreadId = thread.id
        do {
            let page = try await client.getChannelThread(
                channelId: channelId,
                chatId: thread.chatId,
                threadId: thread.threadId,
                limit: 40,
                before: cursor,
                includeEphemeral: showEphemeralStatus
            )
            guard selectedChannelId == channelId, selectedChatId == targetThreadId else { return }
            let merged = ChannelTimelineHelper.mergeTimeline(items: page.items, securityEvents: page.securityEvents)
            let existingIds = Set(timeline.map(\.id))
            let olderItems = merged.filter { !existingIds.contains($0.id) }
            if !olderItems.isEmpty {
                timeline = olderItems + timeline
            }
            let existingSecIds = Set(securityEvents.map(\.id))
            let olderSec = page.securityEvents.filter { !existingSecIds.contains($0.id) }
            if !olderSec.isEmpty {
                securityEvents = olderSec + securityEvents
            }
            timelinePrevCursor = page.prevCursor
            hasOlderTimeline = page.effectiveHasOlder
            retentionDays = page.retentionDays
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func savePersonProfile(_ payload: PersonUpsertPayload) async {
        guard let index = selectedThreadIndex else { return }
        let previous = threads[index].peerProfile
        let prevName = threads[index].peerName
        let nextNick = payload.clearNickname == true ? nil : payload.nickname
        isSavingProfile = true
        threads[index].peerProfile = PersonProfileSummary(
            handle: payload.handle ?? previous?.handle ?? payload.name, name: payload.name, nickname: nextNick,
            pronoun: payload.pronoun, role: payload.role, domains: payload.domains,
            collaborationScope: payload.collaborationScope, trust: .verified)
        threads[index].peerName = payload.name
        do {
            let profile = try await client.upsertPerson(payload: payload)
            threads[index].peerProfile = profile
            threads[index].peerName = profile.name
            profileError = nil
        } catch {
            threads[index].peerProfile = previous
            threads[index].peerName = prevName
            profileError = error.localizedDescription
            lastError = profileError
        }
        isSavingProfile = false
    }

    public func saveChatProfile(_ payload: ChatProfileUpdatePayload) async {
        guard let channelId = selectedChannelId, let index = selectedThreadIndex else { return }
        let previous = threads[index].chatProfile
        let prevTags = threads[index].tags
        isSavingProfile = true
        threads[index].chatProfile = ChatProfileSummary(
            kind: payload.kind, purpose: payload.purpose, tags: payload.tags, linkedGroupId: payload.linkedGroupId,
            trust: .verified)
        threads[index].tags = payload.tags
        do {
            let saved = try await client.updateThreadProfile(
                channelId: channelId, chatId: threads[index].chatId, payload: payload)
            threads[index].chatProfile = saved
            threads[index].tags = saved.tags
            profileError = nil
        } catch {
            threads[index].chatProfile = previous
            threads[index].tags = prevTags
            profileError = error.localizedDescription
            lastError = profileError
        }
        isSavingProfile = false
    }
}
