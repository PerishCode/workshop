import Foundation
import Security

public final class DaemonTrustDelegate: NSObject, URLSessionDelegate, @unchecked Sendable {
    private let caURL: URL

    public init(caURL: URL) {
        self.caURL = caURL
    }

    public func urlSession(
        _ session: URLSession,
        didReceive challenge: URLAuthenticationChallenge,
        completionHandler: @escaping @Sendable (URLSession.AuthChallengeDisposition, URLCredential?) -> Void
    ) {
        guard let data = try? Data(contentsOf: caURL),
            let certificate = SecCertificateCreateWithData(nil, data as CFData),
            let trust = challenge.protectionSpace.serverTrust
        else {
            completionHandler(.performDefaultHandling, nil)
            return
        }
        SecTrustSetAnchorCertificates(trust, [certificate] as CFArray)
        SecTrustSetAnchorCertificatesOnly(trust, false)
        completionHandler(.useCredential, URLCredential(trust: trust))
    }
}
