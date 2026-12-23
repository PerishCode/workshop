import Foundation
import Testing

@testable import WorkshopKit

struct ModelsAndNavigationTests {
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
        #expect(ComposerContext.repoBasename(from: "/Users/dev/work/atlas///") == "atlas")
        #expect(ComposerContext.repoBasename(from: "C:\\work\\workshop\\") == "workshop")
        #expect(ComposerContext.scopeLabel(repoRoot: "/projects/atlas/", worktreePath: "/worktrees/a") == "atlas")
        #expect(ComposerContext.scopeLabel(repoRoot: "/projects/atlas", isSecretary: true) == "Global Secretary")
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
