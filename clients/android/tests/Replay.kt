package com.intrepion.ochrereach

fun main() {
    val snapshot = IslandSession.new(87).use { island ->
        repeat(600) { tick ->
            island.tick(tick % 3 - 1, tick % 5 - 2, tick % 23 == 0)
            if (tick % 9 == 0) island.look(tick % 40 - 20, 1)
            if (tick % 13 == 0) island.edit(IslandSession.Edit.BREAK)
        }
        island.snapshot()
    }
    IslandSession.restore(snapshot).use { check(it.snapshot().contentEquals(snapshot)) }
    check(runCatching { IslandSession.restore(snapshot.copyOf(snapshot.size - 1)) }
        .exceptionOrNull() is IllegalArgumentException)
    val invalid = snapshot.copyOf().apply { this[0] = 0 }
    check(runCatching { IslandSession.restore(invalid) }
        .exceptionOrNull() is IllegalArgumentException)
    val closed = IslandSession.new(87)
    closed.close()
    closed.close()
    check(runCatching { closed.tick(0, 0, false) }.exceptionOrNull() is IllegalStateException)
    IslandSession.new(20261219).use { island ->
        island.look(0, 60)
        val before = island.snapshot()
        check(island.edit(IslandSession.Edit.BREAK))
        check(!island.snapshot().contentEquals(before))
        check(island.edit(IslandSession.Edit.OCHRE))
    }
    System.out.write(snapshot)
}
