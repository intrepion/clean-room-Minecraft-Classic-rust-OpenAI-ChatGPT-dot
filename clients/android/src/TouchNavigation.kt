package com.intrepion.ochrereach

import kotlin.math.roundToInt

/** Convert elapsed display time into at most five Rust simulation ticks. */
internal class IslandClock {
    private var previous = -1L
    private var phase = 0L

    fun reset() {
        previous = -1L
        phase = 0
    }

    fun ticks(now: Long): Int {
        val before = previous
        previous = now
        if (before < 0 || now < before) {
            phase = 0
            return 0
        }
        // Time is in nanoseconds; accumulate in units of 1/60 ns.
        phase += ((now - before).coerceAtMost(83_333_334L) * 60).coerceAtMost(5_000_000_000L)
        val ticks = (phase / 1_000_000_000L).toInt().coerceAtMost(5)
        phase -= ticks * 1_000_000_000L
        return ticks
    }
}

/** Track one pointer per half of the surface, using density-independent points. */
internal class TouchNavigation {
    private var walkId = -1
    private var lookId = -1
    private var walkX = 0f
    private var walkY = 0f
    private var lookX = 0f
    private var lookY = 0f
    private var lookDx = 0
    private var lookDy = 0
    private var lateral = 0
    private var forward = 0
    private var jumpQueued = false

    val walking: Boolean get() = lateral != 0 || forward != 0

    fun down(id: Int, x: Float, y: Float, midpoint: Float) {
        if (!x.isFinite() || !y.isFinite() || !midpoint.isFinite() || midpoint <= 0f) return
        if (x < midpoint && walkId == -1) {
            walkId = id
            walkX = x
            walkY = y
        } else if (x >= midpoint && lookId == -1) {
            lookId = id
            lookX = x
            lookY = y
        }
    }

    fun move(id: Int, x: Float, y: Float, island: IslandSession): Boolean {
        if (!x.isFinite() || !y.isFinite()) return false
        if (id == walkId) {
            lateral = axis(x - walkX)
            forward = axis(walkY - y)
        } else if (id == lookId) {
            val nextX = offset(x - lookX)
            val nextY = offset(y - lookY)
            val dx = nextX - lookDx
            val dy = nextY - lookDy
            lookDx = nextX
            lookDy = nextY
            if (dx != 0 || dy != 0) {
                island.look(dx, dy)
                return true
            }
        }
        return false
    }

    fun up(id: Int) {
        if (id == walkId) {
            walkId = -1
            lateral = 0
            forward = 0
        }
        if (id == lookId) {
            lookId = -1
            lookDx = 0
            lookDy = 0
        }
    }

    fun reset() {
        jumpQueued = false
        if (walkId != -1) up(walkId)
        if (lookId != -1) up(lookId)
    }

    fun jump() { jumpQueued = true }

    fun tick(island: IslandSession) {
        island.tick(lateral, forward, jumpQueued)
        jumpQueued = false
    }

    private fun axis(points: Float): Int = when {
        points >= 12f -> 1
        points <= -12f -> -1
        else -> 0
    }

    private fun offset(points: Float): Int = (points * 2f).coerceIn(-32768f, 32768f).roundToInt()
}
