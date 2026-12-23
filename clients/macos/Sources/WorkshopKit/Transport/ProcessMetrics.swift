import Darwin
import Foundation

public enum ProcessMetrics {
    public static func physFootprintBytes() -> UInt64 {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let status = withUnsafeMutablePointer(to: &info) { pointer in
            pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { rebound in
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), rebound, &count)
            }
        }
        return status == KERN_SUCCESS ? info.phys_footprint : 0
    }

    public static func physicalFootprintBytes() -> UInt64 {
        physFootprintBytes()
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
