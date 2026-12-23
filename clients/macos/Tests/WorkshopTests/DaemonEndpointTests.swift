import Testing

@testable import WorkshopCore

struct DaemonEndpointTests {
    @Test func defaults() {
        let endpoint = DaemonEndpoint()
        #expect(endpoint.base.absoluteString == "https://workshop.perish/api/v1")
        #expect(endpoint.ca.path.hasSuffix(".local/state/workshop/ca.pem"))
    }

    @Test func urls() {
        let endpoint = DaemonEndpoint()
        #expect(DaemonEndpoint.fallback.absoluteString == "https://127.0.0.42:9443/api/v1")
        #expect(endpoint.apiURL(path: "/groups").absoluteString == "https://workshop.perish/api/v1/groups")
        #expect(endpoint.wsEventsURL(since: 8).absoluteString == "wss://workshop.perish/api/v1/events?since_seq=8")
    }
}
