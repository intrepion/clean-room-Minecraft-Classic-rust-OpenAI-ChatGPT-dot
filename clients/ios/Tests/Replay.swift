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
        FileHandle.standardOutput.write(bytes)
    }
}
