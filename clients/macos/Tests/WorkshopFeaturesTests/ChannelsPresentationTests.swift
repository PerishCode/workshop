import Testing
import WorkshopKit

@testable import WorkshopFeatures

struct ChannelsPresentationTests {
    @Test func plainLanguageDirectionLabels() {
        let incoming = ChannelTimelineItem(id: "in", kind: "inbound")
        let bot = ChannelTimelineItem(id: "bot", kind: "outbound")
        let delegated = ChannelTimelineItem(id: "user", kind: "outbound", actorKind: "user", delegatedBy: "Alex")
        #expect(ChannelsPresentation.directionLabel(incoming) == "Incoming")
        #expect(ChannelsPresentation.directionLabel(bot) == "Bot Reply")
        #expect(ChannelsPresentation.directionLabel(delegated) == "User-Delegated Reply · delegated by Alex")
    }

    @Test func humanSummaryOutcomeAndSelectionHint() {
        let item = ChannelTimelineItem(id: "m1", kind: "outbound", disposition: "delivered")
        #expect(ChannelsPresentation.deliveryLabel(item) == "Delivered")
        #expect(ChannelsPresentation.emptySelectionHint == "Select any message to inspect details.")
    }

    @Test func plainLanguageControlCopy() {
        #expect(ChannelsPresentation.muteSubtitle(isMuted: false) == "Bot replies normally in this chat.")
        #expect(
            ChannelsPresentation.muteSubtitle(isMuted: true) == "Muted — incoming messages in this chat are ignored.")
        #expect(ChannelsPresentation.muteAction(isMuted: false) == "Mute chat")
        #expect(ChannelsPresentation.muteAction(isMuted: true) == "Unmute chat")
        #expect(ChannelsPresentation.emergencySubtitle(isPaused: false).contains("all chats on this bot"))
        #expect(
            ChannelsPresentation.emergencySubtitle(isPaused: true) == "All outgoing replies from this bot are paused.")
        #expect(ChannelsPresentation.emergencyAction(isPaused: false) == "Stop all replies")
        #expect(ChannelsPresentation.emergencyAction(isPaused: true) == "Resume replies")
    }
}
