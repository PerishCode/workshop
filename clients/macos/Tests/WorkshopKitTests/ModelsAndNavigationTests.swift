import Foundation
import Testing

@testable import WorkshopKit

struct ModelsAndNavigationTests {
    @Test func channelActorFieldsDecodeAndFallback() throws {
        let user = try makeDecoder().decode(
            ChannelTimelineItem.self,
            from: Data(#"{"id":"i","kind":"outbound","actor_kind":"user","delegated_by":"Synthetic Principal"}"#.utf8))
        #expect(user.effectiveActorKind == "user")
        #expect(user.delegatedBy == "Synthetic Principal")
        let bot = try makeDecoder().decode(ChannelTimelineItem.self, from: Data(#"{"id":"b","kind":"outbound"}"#.utf8))
        #expect(bot.effectiveActorKind == "bot")
    }

    @Test func userThreadFilterMatchesActorSummary() throws {
        let summary = try makeDecoder().decode(
            ChannelThreadSummary.self, from: Data(#"{"chat_id":"chat","has_user_actor":true}"#.utf8))
        #expect(ChannelTimelineHelper.filterThreads([summary], by: .user).count == 1)
    }

    @Test func daemonEndpointDefaultsAndUrls() {
        let endpoint = DaemonEndpoint()
        #expect(endpoint.base.absoluteString == "https://workshop.perish/api/v1")
        #expect(endpoint.ca.path.hasSuffix(".local/state/workshop/ca.pem"))
        #expect(DaemonEndpoint.fallback.absoluteString == "https://127.0.0.42:9443/api/v1")
        #expect(endpoint.apiURL(path: "/groups").absoluteString == "https://workshop.perish/api/v1/groups")
        #expect(endpoint.wsEventsURL(since: 8).absoluteString == "wss://workshop.perish/api/v1/events?since_seq=8")
    }

    @Test func slimGroupDetailDefaultsMissingArrays() throws {
        let data = Data(#"{"group":{"id":"g1","title":"Alpha"}}"#.utf8)
        let detail = try makeDecoder().decode(GroupDetail.self, from: data)
        #expect(detail.group.id == "g1")
        #expect(detail.agents.isEmpty)
        #expect(detail.posts.isEmpty)
        #expect(detail.turns.isEmpty)
    }

    @Test func interactionSchemaAndDecisionFields() throws {
        let schemaJSON =
            #"{"id":"i","schema":{"type":"object","properties":{"kind":{"type":"string","enum":["one","two"]},"secret":{"type":"string","writeOnly":true},"token":{"type":"string","format":"secret"}}}}"#
        let schemaItem = try makeDecoder().decode(InteractionRecord.self, from: Data(schemaJSON.utf8))
        #expect(schemaItem.schema?.properties?["kind"]?.enumValues == ["one", "two"])
        #expect(schemaItem.schema?.properties?["secret"]?.isSecret == true)
        #expect(schemaItem.schema?.properties?["token"]?.isSecret == true)

        let raw =
            #"{"id":"i1","source_group_id":"g1","title":"Check","status":"pending","discuss":true,"material_id":"m1","material_summary":{"id":"m1","name":"brief.md","kind":"report","bytes":2048},"facts":["a","b","c","d"]}"#
        let item = try makeDecoder().decode(InteractionRecord.self, from: Data(raw.utf8))
        #expect(item.discuss == true)
        #expect(item.isPending == true)
        #expect(item.resolvedMaterialId == "m1")
        #expect(item.materialSummary?.displayName == "brief.md")
        #expect(item.materialSummary?.formattedSize == "2.0 KB")
        #expect(item.materialSummary?.metadataText == "report · 2.0 KB")
        #expect(item.hasLongFacts == true)

        let bare = try makeDecoder().decode(MaterialSummary.self, from: Data(#"{"id":"m3"}"#.utf8))
        #expect(bare.displayName == "m3")
        #expect(bare.formattedSize == nil)
    }

    @Test func routeParsingSupportsGalleryChannelsAndGroups() {
        #expect(WorkshopRoute.parse("workshop://gallery") == .gallery)
        #expect(WorkshopRoute.parse("workshop://gallery/") == .gallery)
        #expect(WorkshopRoute.parse("gallery") == .gallery)
        #expect(WorkshopRoute.parse("channels") == .channels)
        #expect(WorkshopRoute.parse("workshop://channels/ch-alpha") == .channel("ch-alpha"))
        #expect(WorkshopRoute.parse("groups/g-1") == .group("g-1"))
        #expect(WorkshopRoute.parse("group/g-2") == .group("g-2"))
        #expect(WorkshopRoute.parse("workshop://groups/g-3/agent/a-1") == .group("g-3", agentId: "a-1"))
        #expect(WorkshopRoute.parse("") == nil)
        #expect(WorkshopRoute.parse("https://example.com/gallery") == nil)
        #expect(WorkshopRoute.parse("unknown/path") == nil)
    }

    @Test @MainActor func navigationStoreOpensRoutesAndURLs() {
        let nav = NavigationStore()
        var openedGroup: (String, String?)?
        var openedChannel: String?
        nav.onOpenGroup = { groupId, agentId in openedGroup = (groupId, agentId) }
        nav.onOpenChannel = { channelId in openedChannel = channelId }

        nav.isCommandPaletteOpen = true
        nav.openURL(URL(string: "workshop://gallery")!)
        #expect(nav.mode == .gallery)
        #expect(nav.activeRoute == .gallery)
        #expect(nav.isCommandPaletteOpen == false)

        nav.open(route: .channel("ch-main"))
        #expect(nav.mode == .channels)
        #expect(openedChannel == "ch-main")

        nav.open(route: .group("g-9", agentId: "lead"))
        #expect(nav.mode == .groups)
        #expect(openedGroup?.0 == "g-9")
        #expect(openedGroup?.1 == "lead")
    }

    @Test func composerContextFormatting() {
        let id = "11111111-2222-3333-4444-555555555555"
        let statedir = "/Users/dev/.local/state/workshop/groups/\(id)"
        #expect(ComposerContext.repoBasename(from: "/Users/dev/work/atlas///") == "atlas")
        #expect(ComposerContext.repoBasename(from: "C:\\work\\workshop\\") == "workshop")
        #expect(ComposerContext.scopeLabel(repoRoot: "/projects/atlas/", worktreePath: "/worktrees/a") == "atlas")
        #expect(ComposerContext.scopeLabel(repoRoot: nil, worktreePath: "/worktrees/cache/") == "cache")
        #expect(ComposerContext.scopeLabel(repoRoot: nil, worktreePath: nil, cwd: nil) == nil)
        #expect(ComposerContext.scopeLabel(repoRoot: nil, worktreePath: nil, cwd: statedir) == nil)
        #expect(
            ComposerContext.scopeLabel(repoRoot: nil, worktreePath: nil, cwd: "/state/workshop/groups/\(id)") == nil)
        #expect(
            ComposerContext.scopeLabel(repoRoot: nil, worktreePath: nil, cwd: "/Users/dev/tmp/\(id.uppercased())")
                == nil
        )
        #expect(
            ComposerContext.scopeLabel(
                repoRoot: nil,
                worktreePath: "\(statedir)/scratch",
                cwd: "/projects/atlas"
            ) == "atlas"
        )
        #expect(ComposerContext.scopeLabel(repoRoot: "/projects/atlas", cwd: statedir) == "atlas")
        #expect(
            ComposerContext.placeholder(groupTitle: "Release readiness", agentName: "Helper")
                == "Message Release readiness · Helper"
        )
        #expect(
            ComposerContext.placeholder(groupTitle: "Release readiness", agentName: "Helper", isSteer: true)
                == "Steer Release readiness · Helper"
        )
        #expect(ComposerContext.placeholder(groupTitle: nil, agentName: nil, mode: "board") == "Post to board")
    }

    @Test func anchorEncoding() throws {
        let anchor = FeedbackAnchor(component: "board", scope: "group", id: "g")
        let data = try JSONEncoder().encode(anchor)
        #expect(String(decoding: data, as: UTF8.self).contains("board"))
    }
}

@Test func collaboratorProfilesAndSealedSecretsDecode() throws {
    let data = Data(
        #"{"chat_id":"alice","peer_profile":{"handle":"alice","name":"Alice","pronoun":"they/them","role":"Reviewer","domains":["api"],"collaboration_scope":"workspace"}}"#
            .utf8)
    let thread = try makeDecoder().decode(ChannelThreadSummary.self, from: data)
    #expect(thread.peerProfile?.handle == "alice")
    let itemData = Data(
        #"{"id":"item","kind":"inbound","sender_profile":{"handle":"bob","name":"Bob"},"sealed_secrets":[{"key":"api_token","sha256_prefix":"8f3a9c12","expires_at":"2026-12-23T18:30:00Z","burned":false}]}"#
            .utf8)
    let item = try makeDecoder().decode(ChannelTimelineItem.self, from: itemData)
    #expect(item.senderProfile?.handle == "bob")
    #expect(item.sealedSecrets?.first?.expiryLabel == "expires 18:30")
}

@Test func burnedSecretFormatting() {
    let active = SealedSecretBadge(
        key: "api_token", sha256Prefix: "8f3a9c12", expiresAt: "2026-12-23T18:30:00Z", burned: false)
    let burned = SealedSecretBadge(
        key: "api_token", sha256Prefix: "8f3a9c12", expiresAt: "2026-12-23T18:30:00Z", burned: true)
    let nonIso = SealedSecretBadge(
        key: "api_token", sha256Prefix: "abcd1234", expiresAt: "soon in next cycle", burned: false)
    #expect(burned.expiryLabel == "burned")
    #expect(active.id != burned.id)
    #expect(nonIso.expiryLabel == "expires soon in next cycle")
    let sparse = PersonProfileSummary(handle: "alice", name: "Alice", domains: [], collaborationScope: "  ")
    #expect(sparse.normalizedDomains.isEmpty)
    #expect(sparse.normalizedScope == nil)
    #expect(sparse.tooltipSummary == "alice")
}
