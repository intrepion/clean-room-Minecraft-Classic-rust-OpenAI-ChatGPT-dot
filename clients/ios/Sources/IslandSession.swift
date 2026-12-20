import Foundation
import OchreMobile

/// Owns one Rust simulation. Keep each session on one thread.
final class IslandSession {
    enum Failure: Error {
        case createFailed, invalidSnapshot, snapshotFailed
    }

    enum Edit: UInt8 {
        case breakBlock = 0, ochre = 1, clay = 2, chalk = 3, timber = 4, teal = 5
    }

    enum Material: Int, CaseIterable {
        case ochre, clay, chalk, timber, teal

        private var choice: (title: String, edit: Edit) {
            switch self {
            case .ochre: ("Ochre", .ochre)
            case .clay: ("Clay", .clay)
            case .chalk: ("Chalk", .chalk)
            case .timber: ("Timber", .timber)
            case .teal: ("Teal", .teal)
            }
        }

        var title: String { choice.title }
        var edit: Edit { choice.edit }
        var next: Self {
            let materials = Self.allCases
            return materials[(rawValue + 1) % materials.count]
        }
    }

    struct Camera {
        let position: SIMD3<Float>
        let direction: SIMD3<Float>
    }

    private let game: OpaquePointer
    static var snapshotSize: Int { ochre_game_save_size() }

    init(seed: UInt32) throws {
        guard let game = ochre_game_create(seed) else { throw Failure.createFailed }
        self.game = game
    }

    init(snapshot: Data) throws {
        guard snapshot.count == Self.snapshotSize,
              let game = snapshot.withUnsafeBytes({ bytes in
                  ochre_game_load(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
              }) else { throw Failure.invalidSnapshot }
        self.game = game
    }

    deinit { ochre_game_destroy(game) }

    /// One simulation tick. The platform decides when to advance and renders independently.
    func tick(lateral: Int32, forward: Int32, jump: Bool) {
        ochre_game_tick(game, lateral, forward, jump)
    }

    func look(dx: Int32, dy: Int32) {
        ochre_game_look(game, dx, dy)
    }

    @discardableResult
    func edit(_ action: Edit) -> Bool {
        ochre_game_edit(game, action.rawValue)
    }

    var hasBreakTarget: Bool { ochre_game_has_break_target(game) }

    func camera() -> Camera {
        let view = ochre_game_camera(game)
        return Camera(
            position: SIMD3(view.x, view.y, view.z),
            direction: SIMD3(view.direction_x, view.direction_y, view.direction_z)
        )
    }

    /// Borrows XYZ/RGB vertices only for the duration of the callback.
    /// Do not keep the pointer or call back into this session from the callback.
    func withTerrainVertices<T>(_ body: (UnsafeBufferPointer<Float>) -> T) -> T {
        let mesh = ochre_game_mesh(game)
        return body(UnsafeBufferPointer(start: mesh.data, count: mesh.len))
    }

    /// Returns owned XYZ/RGB vertices for host tools that need to retain them.
    func terrainVertices() -> [Float] {
        withTerrainVertices { Array($0) }
    }

    func snapshot() throws -> Data {
        var bytes = Data(count: Self.snapshotSize)
        let saved = bytes.withUnsafeMutableBytes { output in
            ochre_game_save(game, output.bindMemory(to: UInt8.self).baseAddress, output.count)
        }
        guard saved else { throw Failure.snapshotFailed }
        return bytes
    }
}
