package com.intrepion.ochrereach

private fun checkTerrainInput() {
    val camera = FloatArray(6)
    val retained = IslandSession.new(20261219).use { island ->
        island.camera(camera)
        check(camera.all(Float::isFinite) && camera[1] > 0f)
        val previous = camera.copyOf()
        island.look(0, 60)
        island.camera(camera)
        check(camera.sliceArray(0..2).contentEquals(previous.sliceArray(0..2)))
        check(camera[4] != previous[4])
        check(runCatching { island.camera(FloatArray(5)) }.exceptionOrNull() is IllegalArgumentException)
        val mesh = island.terrainVertices()
        check(mesh.isDirect && mesh.isReadOnly && mesh.remaining() > 0 && mesh.remaining() % 18 == 0)
        val original = FloatArray(mesh.remaining()).also { mesh.duplicate().get(it) }
        check(original.all(Float::isFinite) && original[0] in 0f..48f)
        check(island.edit(IslandSession.Edit.BREAK))
        val edited = island.terrainVertices()
        val after = FloatArray(edited.remaining()).also { edited.get(it) }
        check(!after.contentEquals(original))
        check(mesh[0] == original[0] && mesh[mesh.limit() - 1] == original.last())
        mesh
    }
    // The renderer's buffer owns its bytes even after the Rust session ends.
    check(retained[0].isFinite())
}

private fun checkTouchNavigation() {
    val clock = IslandClock()
    check(clock.ticks(1_000_000_000) == 0)
    check(clock.ticks(1_008_333_333) == 0)
    check(clock.ticks(1_016_666_667) == 1)
    check(clock.ticks(1_050_000_001) == 2)
    check(clock.ticks(8_000_000_000) == 5)
    check(clock.ticks(7_000_000_000) == 0)
    clock.reset()
    check(clock.ticks(90_000_000_000) == 0)

    IslandSession.new(20261219).use { island ->
        val camera = FloatArray(6)
        val input = TouchNavigation()
        island.camera(camera)
        val start = camera.copyOf()
        input.down(9, 40f, 80f, 100f)
        input.down(3, 150f, 80f, 100f)
        check(!input.move(9, 45f, 73f, island) && !input.walking)
        input.move(9, 40f, 63f, island)
        check(input.walking)
        input.tick(island)
        island.camera(camera)
        check(camera[2] > start[2])
        check(input.move(3, 170f, 80f, island))
        check(!input.move(3, 170f, 80f, island))
        island.camera(camera)
        check(camera[3] != start[3])
        input.up(3)
        check(input.walking && !input.move(3, 185f, 80f, island))
        input.up(9)
        val stopped = camera.copyOf()
        input.tick(island)
        island.camera(camera)
        check(!input.walking && camera[0] == stopped[0] && camera[2] == stopped[2])
        input.down(3, 150f, 80f, 100f)
        check(input.move(3, 170f, 80f, island))
        input.reset()
        check(!input.move(3, 190f, 80f, island))
    }
}

private fun checkJumpAndEdits() {
    IslandSession.new(20261219).use { island ->
        val camera = FloatArray(6)
        val input = TouchNavigation()
        island.camera(camera)
        val ground = camera[1]
        input.jump()
        input.jump()
        input.tick(island)
        island.camera(camera)
        check(camera[1] > ground)
        repeat(120) { input.tick(island) }
        island.camera(camera)
        check(camera[1] == ground)
        input.jump()
        input.reset()
        input.tick(island)
        island.camera(camera)
        check(camera[1] == ground)

        island.look(0, 60)
        val before = island.snapshot()
        check(island.edit(IslandSession.Edit.BREAK))
        val broken = island.snapshot()
        check(island.edit(IslandSession.Edit.OCHRE))
        val replaced = island.snapshot()
        val offset = 28 + 10 * 48 * 48 + 28 * 48 + 24
        check(before[offset] != 0.toByte() && broken[offset] == 0.toByte() && replaced[offset] == 1.toByte())
        check(before.indices.count { before[it] != broken[it] } == 1)
        check(broken.indices.count { broken[it] != replaced[it] } == 1)
    }
}

fun main() {
    checkJumpAndEdits()
    checkTouchNavigation()
    checkTerrainInput()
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
