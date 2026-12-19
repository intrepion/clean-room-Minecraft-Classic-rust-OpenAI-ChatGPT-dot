/// Display time feeds the same 60 Hz simulation used by desktop and web.
struct IslandClock {
    private var previous: Double?
    private var phase = 0.0
    private static let maxTicks = 5

    mutating func reset() { self = Self() }

    mutating func ticks(at now: Double) -> Int {
        guard now.isFinite else { return 0 }
        defer { previous = now }
        guard let previous else { return 0 }
        if now < previous { phase = 0; return 0 }
        phase += min((now - previous) * 60, Double(Self.maxTicks))
        // Round tiny floating-point errors at exact tick boundaries.
        let count = min(Int(phase + 1e-8), Self.maxTicks)
        phase = max(0, phase - Double(count))
        return count
    }
}

/// Translates cumulative UIKit pan offsets, in points, into engine input.
struct TouchNavigation {
    private(set) var lateral: Int32 = 0
    private(set) var forward: Int32 = 0
    private var jumpQueued = false
    private var lookX: Int32 = 0
    private var lookY: Int32 = 0

    var isWalking: Bool { lateral != 0 || forward != 0 }

    mutating func walk(x: Double, y: Double) {
        lateral = Self.axis(x)
        forward = Self.axis(-y)
    }

    mutating func stopWalking() { walk(x: 0, y: 0) }

    mutating func stopLooking() {
        lookX = 0
        lookY = 0
    }

    mutating func requestJump() { jumpQueued = true }

    mutating func tick(_ game: IslandSession) {
        game.tick(lateral: lateral, forward: forward, jump: jumpQueued)
        jumpQueued = false
    }

    mutating func look(_ game: IslandSession, x: Double, y: Double) -> Bool {
        guard x.isFinite, y.isFinite else { return false }
        let nextX = Self.lookOffset(x)
        let nextY = Self.lookOffset(y)
        let dx = nextX - lookX
        let dy = nextY - lookY
        lookX = nextX
        lookY = nextY
        guard dx != 0 || dy != 0 else { return false }
        game.look(dx: dx, dy: dy)
        return true
    }

    private static func axis(_ points: Double) -> Int32 {
        if points >= 12 { return 1 }
        if points <= -12 { return -1 }
        return 0
    }

    private static func lookOffset(_ points: Double) -> Int32 {
        Int32(min(32_768, max(-32_768, points * 2)).rounded())
    }
}
