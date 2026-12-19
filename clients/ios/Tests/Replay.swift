import Foundation

enum CheckFailure: Error { case unexpectedResult }

@main
struct Replay {
    static func main() throws {
        let engine = try IslandSession(seed: 87)
        let initialMesh = engine.terrainVertices()
        guard !initialMesh.isEmpty,
              initialMesh.count.isMultiple(of: 18),
              initialMesh.allSatisfy({ $0.isFinite }),
              engine.camera().position.y > 0 else {
            throw CheckFailure.unexpectedResult
        }
        for i: Int32 in 0..<600 {
            engine.tick(lateral: i % 3 - 1, forward: i % 5 - 2, jump: i % 23 == 0)
            if i % 9 == 0 { engine.look(dx: i % 40 - 20, dy: 1) }
            if i % 13 == 0 { _ = engine.edit(.breakBlock) }
        }
        let bytes = try engine.snapshot()
        let restored = try IslandSession(snapshot: bytes)
        guard try restored.snapshot() == bytes,
              restored.camera().position == engine.camera().position,
              restored.camera().direction == engine.camera().direction else {
            throw CheckFailure.unexpectedResult
        }
        do {
            _ = try IslandSession(snapshot: bytes.dropLast())
            throw CheckFailure.unexpectedResult
        } catch IslandSession.Failure.invalidSnapshot {}
        try testStorage()
        FileHandle.standardOutput.write(bytes)
    }

    static func testStorage() throws {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("ochre-storage-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("saves", isDirectory: true)
            .appendingPathComponent("island.save")
        let new = try IslandStorage.open(at: url, seed: 87)
        guard new.canSave, !FileManager.default.fileExists(atPath: url.path) else {
            throw CheckFailure.unexpectedResult
        }
        new.session.look(dx: 77, dy: -12)
        guard try new.save() else { throw CheckFailure.unexpectedResult }
        let first = try new.session.snapshot()
        let restored = try IslandStorage.open(at: url, seed: 0)
        guard try restored.canSave && restored.session.snapshot() == first else {
            throw CheckFailure.unexpectedResult
        }
        restored.session.tick(lateral: 1, forward: 1, jump: true)
        guard try restored.save(),
              try Data(contentsOf: url) == restored.session.snapshot() else {
            throw CheckFailure.unexpectedResult
        }
        for invalid in [Data("bad".utf8), first + Data([0])] {
            try invalid.write(to: url)
            let fallback = try IslandStorage.open(at: url, seed: 99)
            guard !fallback.canSave, try !fallback.save(),
                  try Data(contentsOf: url) == invalid else {
                throw CheckFailure.unexpectedResult
            }
        }
    }
}
