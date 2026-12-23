import Darwin
import Foundation

public struct GuiRect: Codable, Sendable, Equatable {
    public let x: Double
    public let y: Double
    public let width: Double
    public let height: Double

    public func isClose(to other: GuiRect, tolerance: Double = 0.5) -> Bool {
        abs(x - other.x) <= tolerance && abs(y - other.y) <= tolerance && abs(width - other.width) <= tolerance
            && abs(height - other.height) <= tolerance
    }
}
public struct GuiSource: Codable, Sendable, Equatable {
    public let file: String
    public let line: Int
}
public struct GuiPerf: Codable, Sendable, Equatable {
    public let uptimeSecs: Int
    public let reconnects: Int
    public let windowCount: Int
    public let anchorCount: Int
    public let memoryBytes: UInt64
    public let mainThreadLatencyMs: Double
}
public enum ProcessMetrics {
    public static func physicalFootprintBytes() -> UInt64 {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let status = withUnsafeMutablePointer(to: &info) { pointer in
            pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { rebound in
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), rebound, &count)
            }
        }
        return status == KERN_SUCCESS ? info.phys_footprint : 0
    }

    public static func measureMainThreadLatencyMs() async -> Double {
        let clock = ContinuousClock()
        let start = clock.now
        return await withCheckedContinuation { continuation in
            DispatchQueue.main.async {
                let elapsed = start.duration(to: clock.now)
                let seconds = Double(elapsed.components.seconds)
                let attoseconds = Double(elapsed.components.attoseconds)
                let ms = max(0, (seconds * 1_000.0) + (attoseconds / 1_000_000_000_000_000.0))
                continuation.resume(returning: (ms * 100.0).rounded() / 100.0)
            }
        }
    }
}
public struct GuiWindow: Codable, Sendable {
    public let id: String
    public let title: String
    public let kind: String
    public let route: String?
    public let bounds: GuiRect
    public let scaleFactor: Double
    public let theme: String?
    public let focused: Bool
    public let visible: Bool
}
public struct GuiNode: Codable, Sendable {
    public let anchorId: String?
    public let role: String
    public let label: String?
    public let value: String?
    public let bounds: GuiRect
    public let visible: Bool
    public let enabled: Bool
    public let focused: Bool
    public let source: GuiSource?
    public let lint: [String]
    public let children: [GuiNode]
}
public struct GuiHello: Codable, Sendable {
    public let type: String
    public let sessionId: String
    public let platform: String
    public let pid: Int
    public let appVersion: String
    public let buildSha: String?
    public let capabilities: [String]
    public let activeRoute: String?
    public let windows: [GuiWindow]
}
public struct GuiCommand: Codable, Sendable {
    public let id: String
    public let op: String
    public let windowId: String?
    public let anchor: String?
    public let lintOnly: Bool?
    public let route: String?
    public let theme: String?
    public let width: Int?
    public let height: Int?
    public let action: String?
    public let value: String?
    public let limit: Int?
    public let timeoutMs: Int?
}
public struct GuiResponse: Codable, Sendable {
    public let id: String
    public let ok: Bool
    public let data: JSONValue?
    public let error: String?
}
public struct GuiScreenshot: Codable, Sendable {
    public let pngBase64: String
    public let width: Int
    public let height: Int
    public let scaleFactor: Double
    public let lintCount: Int
}
