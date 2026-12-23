import Foundation

public actor PayloadEngine {
    private let decoder: JSONDecoder
    private let encoder: JSONEncoder

    public init() {
        let dec = JSONDecoder()
        dec.keyDecodingStrategy = .convertFromSnakeCase
        self.decoder = dec
        let enc = JSONEncoder()
        enc.keyEncodingStrategy = .convertToSnakeCase
        self.encoder = enc
    }

    public func decode<T: Decodable & Sendable>(_ type: T.Type, from data: Data) throws -> T {
        try decoder.decode(type, from: data)
    }

    public func encode<T: Encodable & Sendable>(_ value: T) throws -> Data {
        try encoder.encode(value)
    }

    public func decodeGroupDetail(from data: Data) throws -> GroupDetail {
        try decoder.decode(GroupDetail.self, from: data)
    }

    public func prettyJSON(_ raw: String?) -> String {
        ChannelJSON.pretty(raw)
    }

    public func diffLines(old: String, new: String) -> [DiffLine] {
        let oldLines = splitLines(old)
        let newLines = splitLines(new)
        let diff = newLines.difference(from: oldLines)
        var removedIndices = Set<Int>()
        var addedIndices = Set<Int>()
        for change in diff {
            switch change {
            case .remove(let offset, _, _):
                removedIndices.insert(offset)
            case .insert(let offset, _, _):
                addedIndices.insert(offset)
            }
        }
        return assembleDiff(
            oldLines: oldLines,
            newLines: newLines,
            removed: removedIndices,
            added: addedIndices
        )
    }

    private func splitLines(_ text: String) -> [String] {
        if text.isEmpty { return [] }
        return text.components(separatedBy: "\n")
    }

    private func assembleDiff(
        oldLines: [String],
        newLines: [String],
        removed: Set<Int>,
        added: Set<Int>
    ) -> [DiffLine] {
        var result: [DiffLine] = []
        var oldIdx = 0
        var newIdx = 0
        while oldIdx < oldLines.count || newIdx < newLines.count {
            let line = nextDiffLine(
                oldLines: oldLines,
                newLines: newLines,
                removed: removed,
                added: added,
                oldIdx: &oldIdx,
                newIdx: &newIdx
            )
            result.append(line)
        }
        return result
    }

    private func nextDiffLine(
        oldLines: [String],
        newLines: [String],
        removed: Set<Int>,
        added: Set<Int>,
        oldIdx: inout Int,
        newIdx: inout Int
    ) -> DiffLine {
        if oldIdx < oldLines.count && removed.contains(oldIdx) {
            let text = oldLines[oldIdx]
            oldIdx += 1
            return DiffLine(kind: .removed, text: text, oldLine: oldIdx, newLine: nil)
        }
        if newIdx < newLines.count && added.contains(newIdx) {
            let text = newLines[newIdx]
            newIdx += 1
            return DiffLine(kind: .added, text: text, oldLine: nil, newLine: newIdx)
        }
        if oldIdx < oldLines.count && newIdx < newLines.count {
            let text = oldLines[oldIdx]
            oldIdx += 1
            newIdx += 1
            return DiffLine(kind: .context, text: text, oldLine: oldIdx, newLine: newIdx)
        }
        if oldIdx < oldLines.count {
            let text = oldLines[oldIdx]
            oldIdx += 1
            return DiffLine(kind: .removed, text: text, oldLine: oldIdx, newLine: nil)
        }
        let text = newLines[newIdx]
        newIdx += 1
        return DiffLine(kind: .added, text: text, oldLine: nil, newLine: newIdx)
    }
}
