import Foundation

enum CheckFailure: Error { case unexpectedResult }

@main
struct Replay {
    static func main() throws {
        let fixture = try editSaveFixture()
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--edit-save-fixture" {
            let directory = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
            try fixture.before.write(to: directory.appendingPathComponent("before.save"), options: .withoutOverwriting)
            try fixture.broken.write(to: directory.appendingPathComponent("broken.save"), options: .withoutOverwriting)
            try fixture.replaced.write(to: directory.appendingPathComponent("replaced.save"), options: .withoutOverwriting)
            return
        }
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
        try testNavigation()
        try testJumpAndEdit()
        try testStorage()
        try testPortableBackup(fixture.broken)
        try testBackupValidation(saved: fixture.before, incoming: fixture.replaced)
        try testConfirmedRestore(saved: fixture.before, incoming: fixture.replaced)
        FileHandle.standardOutput.write(bytes)
    }

    static func testNavigation() throws {
        var clock = IslandClock()
        guard clock.ticks(at: 10) == 0,
              clock.ticks(at: 10 + 1.0 / 120) == 0,
              clock.ticks(at: 10 + 1.0 / 60) == 1,
              clock.ticks(at: 10 + 3.0 / 60) == 2,
              clock.ticks(at: 100) == 5,
              clock.ticks(at: 100) == 0,
              clock.ticks(at: .infinity) == 0,
              clock.ticks(at: 99) == 0,
              clock.ticks(at: 99 + 1.0 / 60) == 1 else {
            throw CheckFailure.unexpectedResult
        }
        clock.reset()
        guard clock.ticks(at: 500) == 0,
              clock.ticks(at: 500 + 1.0 / 60) == 1 else {
            throw CheckFailure.unexpectedResult
        }

        var input = TouchNavigation()
        let game = try IslandSession(seed: 87)
        let start = game.camera()
        input.walk(x: 5, y: -5)
        guard !input.isWalking else { throw CheckFailure.unexpectedResult }
        input.walk(x: 20, y: -20)
        guard input.lateral == 1, input.forward == 1 else { throw CheckFailure.unexpectedResult }
        input.walk(x: -20, y: 20)
        guard input.lateral == -1, input.forward == -1 else { throw CheckFailure.unexpectedResult }
        input.walk(x: 0, y: -20)
        input.tick(game)
        guard game.camera().position.z > start.position.z else {
            throw CheckFailure.unexpectedResult
        }
        input.stopWalking()
        let stopped = game.camera().position
        input.tick(game)
        guard !input.isWalking, game.camera().position.z == stopped.z else {
            throw CheckFailure.unexpectedResult
        }
        guard input.look(game, x: 20, y: 0),
              !input.look(game, x: 20, y: 0),
              game.camera().direction != start.direction else {
            throw CheckFailure.unexpectedResult
        }
        input.stopLooking()
        guard input.look(game, x: 20, y: 0) else { throw CheckFailure.unexpectedResult }
    }

    static func testJumpAndEdit() throws {
        let game = try IslandSession(seed: 20261219)
        var input = TouchNavigation()
        let ground = game.camera().position.y
        input.requestJump()
        input.requestJump()
        input.tick(game)
        guard game.camera().position.y > ground else { throw CheckFailure.unexpectedResult }
        for _ in 0..<120 { input.tick(game) }
        guard game.camera().position.y == ground else { throw CheckFailure.unexpectedResult }
        input.requestJump()
        input = TouchNavigation()
        input.tick(game)
        guard game.camera().position.y == ground else { throw CheckFailure.unexpectedResult }

        game.look(dx: 0, dy: -600)
        guard !game.hasBreakTarget else { throw CheckFailure.unexpectedResult }
        game.look(dx: 0, dy: 1200)
        let aimed = try game.snapshot()
        guard game.hasBreakTarget, try game.snapshot() == aimed else {
            throw CheckFailure.unexpectedResult
        }
        let oldMesh = game.terrainVertices()
        guard game.withTerrainVertices({ Array($0) }) == oldMesh,
              game.edit(.breakBlock),
              game.terrainVertices() != oldMesh else { throw CheckFailure.unexpectedResult }
        let afterBreak = try game.snapshot()
        guard game.edit(.ochre), try game.snapshot() != afterBreak else {
            throw CheckFailure.unexpectedResult
        }
    }

    /// Produce a non-ochre target and prove that skipping any input or restoring
    /// the wrong world cannot satisfy the expected voxel bytes.
    static func editSaveFixture() throws -> (before: Data, broken: Data, replaced: Data) {
        let headerSize = 28  // OCR1 magic + six little-endian i32 fields.
        let seeded = try IslandSession(seed: 20261219)
        seeded.look(dx: 0, dy: 60) // Aim at terrain past the spawn point.
        var before = try seeded.snapshot()
        guard seeded.edit(.breakBlock) else { throw CheckFailure.unexpectedResult }
        let seedAfterBreak = try seeded.snapshot()
        let changed = (headerSize..<before.count).filter { before[$0] != seedAfterBreak[$0] }
        guard changed.count == 1, let target = changed.first, seedAfterBreak[target] == 0 else {
            throw CheckFailure.unexpectedResult
        }
        before[target] = IslandSession.Edit.clay.rawValue
        let world = try IslandSession(snapshot: before)
        guard world.hasBreakTarget, world.edit(.breakBlock) else { throw CheckFailure.unexpectedResult }
        for _ in 0..<120 { world.tick(lateral: 0, forward: 0, jump: false) }
        let broken = try world.snapshot()
        var expectedBroken = before
        expectedBroken[target] = 0
        guard broken == expectedBroken else { throw CheckFailure.unexpectedResult }

        let expectedMaterials: [(String, UInt8)] = [
            ("Ochre", 1), ("Clay", 2), ("Chalk", 3), ("Timber", 4), ("Teal", 5),
        ]
        var material = IslandSession.Material.ochre
        for (title, value) in expectedMaterials {
            let branch = try IslandSession(snapshot: broken)
            guard material.title == title, material.edit.rawValue == value,
                  branch.edit(material.edit) else { throw CheckFailure.unexpectedResult }
            var expected = broken
            expected[target] = value
            guard try branch.snapshot() == expected else { throw CheckFailure.unexpectedResult }
            material = material.next
        }
        guard material == .ochre else { throw CheckFailure.unexpectedResult }

        let restored = try IslandSession(snapshot: broken)
        guard restored.edit(.timber) else { throw CheckFailure.unexpectedResult }
        for _ in 0..<120 { restored.tick(lateral: 0, forward: 0, jump: false) }
        let replaced = try restored.snapshot()
        var expectedReplaced = before
        expectedReplaced[target] = IslandSession.Edit.timber.rawValue
        guard replaced == expectedReplaced else { throw CheckFailure.unexpectedResult }

        for stale in [before, broken] {
            guard stale != replaced else { throw CheckFailure.unexpectedResult }
        }
        let staleWorld = try IslandSession(snapshot: before)
        _ = staleWorld.edit(.timber)
        guard try staleWorld.snapshot() != replaced else { throw CheckFailure.unexpectedResult }
        return (before, broken, replaced)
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

    static func testBackupValidation(saved: Data, incoming: Data) throws {
        let files = FileManager.default
        let root = files.temporaryDirectory.appendingPathComponent(
            "ochre-import-test-\(UUID().uuidString)", isDirectory: true
        )
        try files.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? files.removeItem(at: root) }
        let save = root.appendingPathComponent("island.save")
        let selected = root.appendingPathComponent("island.ocr")
        try saved.write(to: save)
        try incoming.write(to: selected)
        let storage = try IslandStorage.open(at: save, seed: 87)
        storage.session.look(dx: 33, dy: -13)
        let live = try storage.session.snapshot()

        let candidate = try IslandStorage.readBackupCopy(at: selected)
        guard saved != incoming, saved != live, live != incoming,
              try candidate.snapshot() == incoming,
              try Data(contentsOf: selected) == incoming else {
            throw CheckFailure.unexpectedResult
        }

        // The validated candidate owns the selected world; a later picker-file
        // change cannot swap the world between validation and confirmation.
        var invalidMagic = incoming
        invalidMagic[0] ^= 1
        for invalid in [Data(), Data(incoming.dropLast()), incoming + Data([0]), invalidMagic] {
            try invalid.write(to: selected)
            do {
                _ = try IslandStorage.readBackupCopy(at: selected)
                throw CheckFailure.unexpectedResult
            } catch IslandSession.Failure.invalidSnapshot {}
            guard try Data(contentsOf: selected) == invalid else {
                throw CheckFailure.unexpectedResult
            }
        }

        let alias = root.appendingPathComponent("alias.ocr")
        try files.createSymbolicLink(at: alias, withDestinationURL: selected)
        let remote = URL(string: "https://example.invalid/island.ocr")!
        for nonFile in [root, alias, remote] {
            do {
                _ = try IslandStorage.readBackupCopy(at: nonFile)
                throw CheckFailure.unexpectedResult
            } catch IslandSession.Failure.invalidSnapshot {}
        }

        try files.removeItem(at: alias)
        try files.removeItem(at: selected)
        do {
            _ = try IslandStorage.readBackupCopy(at: selected)
            throw CheckFailure.unexpectedResult
        } catch is CocoaError {}
        guard try candidate.snapshot() == incoming,
              try storage.session.snapshot() == live,
              try Data(contentsOf: save) == saved,
              try files.contentsOfDirectory(atPath: root.path) == ["island.save"] else {
            throw CheckFailure.unexpectedResult
        }
    }

    static func testConfirmedRestore(saved: Data, incoming: Data) throws {
        let files = FileManager.default
        let root = files.temporaryDirectory.appendingPathComponent(
            "ochre-restore-test-\(UUID().uuidString)", isDirectory: true
        )
        try files.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? files.removeItem(at: root) }
        let save = root.appendingPathComponent("island.save")
        let picked = root.appendingPathComponent("backup.ocr")
        try saved.write(to: save)
        try incoming.write(to: picked)
        let current = try IslandStorage.open(at: save, seed: 0)
        let candidate = try IslandStorage.readBackupCopy(at: picked)
        guard let installed = try current.restoreConfirmed(candidate),
              try installed.session.snapshot() == incoming,
              try Data(contentsOf: save) == incoming,
              try IslandStorage.open(at: save, seed: 0).session.snapshot() == incoming,
              try current.session.snapshot() == saved,
              try Data(contentsOf: picked) == incoming else {
            throw CheckFailure.unexpectedResult
        }

        let corrupt = Data([1, 2, 3])
        try corrupt.write(to: save)
        let protected = try IslandStorage.open(at: save, seed: 87)
        let fallback = try protected.session.snapshot()
        guard try protected.restoreConfirmed(candidate) == nil,
              try protected.session.snapshot() == fallback,
              try Data(contentsOf: save) == corrupt else {
            throw CheckFailure.unexpectedResult
        }

        let blocked = root.appendingPathComponent("blocked")
        let unwritable = blocked.appendingPathComponent("island.save")
        let fresh = try IslandStorage.open(at: unwritable, seed: 0)
        try saved.write(to: blocked)
        let stillLive = try fresh.session.snapshot()
        do {
            _ = try fresh.restoreConfirmed(candidate)
            throw CheckFailure.unexpectedResult
        } catch is CocoaError {}
        guard try Data(contentsOf: blocked) == saved,
              try fresh.session.snapshot() == stillLive,
              try Data(contentsOf: picked) == incoming else {
            throw CheckFailure.unexpectedResult
        }
    }

    static func testPortableBackup(_ edited: Data) throws {
        let files = FileManager.default
        let root = files.temporaryDirectory.appendingPathComponent(
            "ochre-export-test-\(UUID().uuidString)", isDirectory: true
        )
        try files.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? files.removeItem(at: root) }
        let save = root.appendingPathComponent("island.save")
        try edited.write(to: save)
        let storage = try IslandStorage.open(at: save, seed: 87)
        storage.session.look(dx: 77, dy: -12)
        let live = try storage.session.snapshot()
        var first: IslandBackup? = try storage.stageBackup(in: root)
        guard let staged = first?.url, staged.lastPathComponent == "ochre-reach.ocr",
              try Data(contentsOf: staged) == live,
              try Data(contentsOf: save) == edited,
              try IslandSession(snapshot: Data(contentsOf: staged)).snapshot() == live
        else { throw CheckFailure.unexpectedResult }

        let second = try storage.stageBackup(in: root)
        guard staged != second.url,
              try Data(contentsOf: second.url) == live else {
            throw CheckFailure.unexpectedResult
        }
        first = nil
        guard !files.fileExists(atPath: staged.deletingLastPathComponent().path),
              files.fileExists(atPath: second.url.path) else {
            throw CheckFailure.unexpectedResult
        }

        let unreadable = Data("bad save".utf8)
        try unreadable.write(to: save)
        let fallback = try IslandStorage.open(at: save, seed: 99)
        let recovered = try fallback.stageBackup(in: root)
        guard !fallback.canSave,
              try Data(contentsOf: recovered.url) == fallback.session.snapshot(),
              try Data(contentsOf: save) == unreadable else {
            throw CheckFailure.unexpectedResult
        }

        do {
            _ = try storage.stageBackup(in: save) // Existing regular file, not a directory.
            throw CheckFailure.unexpectedResult
        } catch is CocoaError {
            guard try Data(contentsOf: save) == unreadable else { throw CheckFailure.unexpectedResult }
        }
    }
}
