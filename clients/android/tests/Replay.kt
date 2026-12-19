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

fun main() {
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
