import Foundation

/// Opens a local world without overwriting a snapshot we couldn't read.
struct IslandStorage {
    let session: IslandSession
    let canSave: Bool
    private let destination: URL

    static func open(at destination: URL, seed: UInt32) throws -> Self {
        do {
            let file = try FileHandle(forReadingFrom: destination)
            defer { try? file.close() }
            let bytes = try readSnapshot(file)
            return Self(session: try IslandSession(snapshot: bytes), canSave: true,
                        destination: destination)
        } catch let error as CocoaError
            where error.code == .fileReadNoSuchFile || error.code == .fileNoSuchFile {
            return Self(session: try IslandSession(seed: seed), canSave: true,
                        destination: destination)
        } catch {
            return Self(session: try IslandSession(seed: seed), canSave: false,
                        destination: destination)
        }
    }

    private static func readSnapshot(_ file: FileHandle) throws -> Data {
        // One byte beyond the format length lets the Rust bridge reject trailing data.
        let limit = IslandSession.snapshotSize + 1
        var bytes = Data()
        bytes.reserveCapacity(limit)
        while bytes.count < limit {
            guard let chunk = try file.read(upToCount: limit - bytes.count), !chunk.isEmpty else {
                break
            }
            bytes.append(chunk)
        }
        return bytes
    }

    @discardableResult
    func save() throws -> Bool {
        guard canSave else { return false }
        try FileManager.default.createDirectory(
            at: destination.deletingLastPathComponent(), withIntermediateDirectories: true
        )
        try session.snapshot().write(to: destination, options: .atomic)
        return true
    }

    // The live world may have changes not yet autosaved. Export never writes the save slot.
    func stageBackup(in parent: URL) throws -> IslandBackup {
        try IslandBackup.stage(session.snapshot(), in: parent)
    }
}

/// Keeps a private export source alive until the Files picker finishes or cancels.
final class IslandBackup {
    let url: URL
    private let directory: URL

    private init(url: URL, directory: URL) {
        self.url = url
        self.directory = directory
    }

    fileprivate static func stage(_ bytes: Data, in parent: URL) throws -> IslandBackup {
        let files = FileManager.default
        let directory = parent.appendingPathComponent(
            "ochre-backup-\(UUID().uuidString)", isDirectory: true
        )
        try files.createDirectory(at: directory, withIntermediateDirectories: false)
        let url = directory.appendingPathComponent("ochre-reach.ocr")
        do {
            try bytes.write(to: url, options: .atomic)
        } catch {
            try? files.removeItem(at: directory)
            throw error
        }
        return IslandBackup(url: url, directory: directory)
    }

    deinit {
        try? FileManager.default.removeItem(at: directory)
    }
}
