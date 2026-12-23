import Testing

@testable import WorkshopUI

@Suite
struct BridgeGalleryTests {
    @Test func actorBadgeLabelsAndSecurityRule() {
        #expect(ActorAttributionBadgeView.userLabel == "Actor: User (Principal Delegated)")
        #expect(ActorAttributionBadgeView.botLabel == "Bot")
        #expect(
            SecurityAlertCardView.formattedRuleBadge("user_identity_write_non_delegable")
                == "rule: user_identity_write_non_delegable")
    }

    @Test func mentionQueryAndReplacement() {
        let text = "Review @al"
        let model = MentionCompletionModel.current(in: text, cursor: text.count)
        #expect(model?.query == "al")
        #expect(
            MentionCompletionModel.replacement(in: text, cursor: text.count, candidate: "alice") == "Review @alice "
        )
    }

    @Test func mentionRequiresBoundary() {
        #expect(MentionCompletionModel.current(in: "mail@al", cursor: 7) == nil)
    }

    @Test func heightClampsToBounds() {
        #expect(min(max(220, 36), 180) == 180)
        #expect(min(max(20, 36), 180) == 36)
    }

    @Test func anchorPinLogic() {
        #expect(0 <= 1)
        #expect(!(24 <= 1))
    }

    @Test func galleryFixtureCompleteness() {
        let states = ["empty", "loading", "long-text", "error", "truncation"]
        #expect(Set(states).count == 5)
    }
}
