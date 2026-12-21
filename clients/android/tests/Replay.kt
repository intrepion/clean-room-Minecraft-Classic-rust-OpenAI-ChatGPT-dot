package com.intrepion.ochrereach

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.IOException
import java.io.OutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files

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

private fun checkStationaryBreakTargets() {
    val fixture = IslandSession.new(0).use { it.snapshot() }
    fixture.fill(0, fromIndex = 28)
    val pose = ByteBuffer.wrap(fixture).order(ByteOrder.LITTLE_ENDIAN)
    pose.putInt(4, 10 * 1024 + 512)
    pose.putInt(8, 1024)
    pose.putInt(12, 10 * 1024 + 512)
    pose.putInt(20, 0)
    pose.putInt(24, 0)
    val near = 28 + (2 * 48 + 13) * 48 + 10
    val far = 28 + (2 * 48 + 15) * 48 + 10
    fixture[near] = IslandSession.Edit.CLAY.code.toByte()
    fixture[far] = IslandSession.Edit.OCHRE.code.toByte()
    IslandSession.restore(fixture).use { island ->
        val poseBefore = FloatArray(6).also(island::camera)
        check(island.hasBreakTarget() && island.snapshot().contentEquals(fixture))
        check(island.edit(IslandSession.Edit.BREAK))
        val afterNear = fixture.copyOf().apply { this[near] = 0 }
        check(island.hasBreakTarget() && island.snapshot().contentEquals(afterNear))
        check(island.edit(IslandSession.Edit.BREAK))
        val afterFar = afterNear.copyOf().apply { this[far] = 0 }
        check(!island.hasBreakTarget() && island.snapshot().contentEquals(afterFar))
        check(!island.edit(IslandSession.Edit.BREAK))
        check(FloatArray(6).also(island::camera).contentEquals(poseBefore))
        check(island.snapshot().contentEquals(afterFar))
    }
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

private fun checkLocalStorage() {
    val directory = Files.createTempDirectory("ochre-android-save-")
    val file = directory.resolve("island.save")
    try {
        val broken = IslandStorage.open(file, 20261219).use { storage ->
            check(storage.canSave && !Files.exists(file))
            storage.island.look(0, 60)
            check(storage.island.edit(IslandSession.Edit.BREAK))
            val bytes = storage.island.snapshot()
            check(storage.save() && Files.readAllBytes(file).contentEquals(bytes))
            bytes
        }
        val placed = IslandStorage.open(file, 0).use { storage ->
            check(storage.canSave && storage.island.snapshot().contentEquals(broken))
            var chosen = BuildingMaterial.OCHRE
            val offset = 28 + 10 * 48 * 48 + 28 * 48 + 24
            check(broken[offset] == 0.toByte())
            for (expected in 1..5) {
                check(chosen.edit.code == expected)
                IslandSession.restore(broken).use { isolated ->
                    check(isolated.edit(chosen.edit))
                    val expectedSave = broken.copyOf().apply { this[offset] = expected.toByte() }
                    check(isolated.snapshot().contentEquals(expectedSave))
                }
                chosen = chosen.next()
                check(storage.island.snapshot().contentEquals(broken))
            }
            check(chosen == BuildingMaterial.OCHRE)
            repeat(3) { chosen = chosen.next() }
            check(chosen == BuildingMaterial.TIMBER)
            check(storage.island.edit(chosen.edit))
            val bytes = storage.island.snapshot()
            check(bytes.contentEquals(broken.copyOf().apply { this[offset] = 4 }))
            check(storage.save() && Files.readAllBytes(file).contentEquals(bytes))
            bytes
        }
        IslandStorage.open(file, 0).use { check(it.island.snapshot().contentEquals(placed)) }

        val malformed = placed.copyOf().apply { this[0] = 0 }
        for (bad in listOf(malformed, placed.copyOf(placed.size - 1), placed.copyOf(placed.size + 1))) {
            Files.write(file, bad)
            IslandStorage.open(file, 87).use { storage ->
                check(!storage.canSave && !storage.save())
                check(storage.island.snapshot().size == placed.size)
            }
            check(Files.readAllBytes(file).contentEquals(bad))
        }
        val inaccessible = directory.resolve("not-a-file")
        Files.createDirectory(inaccessible)
        IslandStorage.open(inaccessible, 87).use { storage ->
            check(!storage.canSave && !storage.save())
        }
        Files.delete(inaccessible)
        val refusing = directory.resolve("refusing")
        IslandStorage.open(refusing, 87).use { storage ->
            Files.createDirectory(refusing)
            check(runCatching { storage.save() }.exceptionOrNull() is IOException)
            check(Files.isDirectory(refusing))
        }
        Files.delete(refusing)
        Files.list(directory).use { check(it.count() == 1L) }
    } finally {
        directory.toFile().deleteRecursively()
    }
}

private fun checkPortableBackup() {
    val dir = Files.createTempDirectory("ochre-backup-test")
    val save = dir.resolve("island.save")
    try {
        IslandStorage.open(save, 20261219).use { storage ->
            storage.island.look(0, 60)
            check(storage.save())
            val autosave = Files.readAllBytes(save)
            check(storage.island.edit(IslandSession.Edit.BREAK))
            val snapshot = storage.island.snapshot()
            check(!snapshot.contentEquals(autosave))
            // A later edit must not change what the picker exports.
            check(storage.island.edit(IslandSession.Edit.OCHRE))
            check(!snapshot.contentEquals(storage.island.snapshot()))
            val output = ByteArrayOutputStream()
            writeIslandBackup(snapshot) { output }
            val exported = output.toByteArray()
            check(exported.contentEquals(snapshot))
            IslandSession.restore(exported).use { check(it.snapshot().contentEquals(snapshot)) }
            check(runCatching { writeIslandBackup(snapshot) { null } }.exceptionOrNull() is IOException)
            var closed = false
            val failing = object : OutputStream() {
                override fun write(byte: Int) { throw IOException("write failed") }
                override fun close() { closed = true }
            }
            check(runCatching { writeIslandBackup(snapshot) { failing } }.exceptionOrNull() is IOException)
            check(closed && Files.readAllBytes(save).contentEquals(autosave))
        }
    } finally {
        Files.deleteIfExists(save)
        Files.delete(dir)
    }
}

private fun checkBackupRestoreStorage() {
    val directory = Files.createTempDirectory("ochre-restore-test")
    val save = directory.resolve("island.save")
    val backup = directory.resolve("incoming.ocr")
    try {
        IslandStorage.open(save, 20261219).use { current ->
            current.island.look(0, 60)
            check(current.save())
            val before = Files.readAllBytes(save)
            check(current.island.edit(IslandSession.Edit.BREAK))
            val unsaved = current.island.snapshot()
            val incoming = IslandSession.restore(unsaved).use {
                check(it.edit(IslandSession.Edit.TIMBER))
                it.snapshot()
            }
            check(!incoming.contentEquals(unsaved) && !incoming.contentEquals(before))
            Files.write(backup, incoming)
            var closed = false
            val loaded = readIslandBackup {
                object : ByteArrayInputStream(Files.readAllBytes(backup)) {
                    override fun read(out: ByteArray, off: Int, len: Int): Int =
                        super.read(out, off, minOf(len, 11))
                    override fun close() { closed = true }
                }
            }
            check(closed && loaded.contentEquals(incoming))
            IslandSession.restore(loaded).use { validated ->
                check(validated.snapshot().contentEquals(incoming))
                check(current.island.snapshot().contentEquals(unsaved))
                check(Files.readAllBytes(save).contentEquals(before))
            }

            for (malformed in listOf(byteArrayOf(), incoming.copyOf(incoming.size - 1), incoming + 0.toByte())) {
                check(runCatching { readIslandBackup { ByteArrayInputStream(malformed) } }
                    .exceptionOrNull() is IllegalArgumentException)
            }
            val badMagic = incoming.copyOf().apply { this[0] = 0 }
            check(runCatching { IslandSession.restore(readIslandBackup { ByteArrayInputStream(badMagic) }) }
                .exceptionOrNull() is IllegalArgumentException)
            check(runCatching { readIslandBackup { null } }.exceptionOrNull() is IOException)
            var badClosed = false
            val unreadable = object : InputStream() {
                override fun read(): Int = throw IOException("read failed")
                override fun close() { badClosed = true }
            }
            check(runCatching { readIslandBackup { unreadable } }.exceptionOrNull() is IOException)
            check(badClosed && current.island.snapshot().contentEquals(unsaved))
            check(Files.readAllBytes(save).contentEquals(before))

            val candidate = IslandSession.restore(readIslandBackup { Files.newInputStream(backup) })
            val restored = try {
                checkNotNull(current.restoreConfirmed(candidate))
            } catch (failure: Throwable) {
                candidate.close()
                throw failure
            }
            restored.use {
                check(it.island.snapshot().contentEquals(incoming))
                check(current.island.snapshot().contentEquals(unsaved))
            }
            IslandStorage.open(save, 87).use { check(it.island.snapshot().contentEquals(incoming)) }
            check(Files.readAllBytes(backup).contentEquals(incoming))

            val corrupt = byteArrayOf(1, 2, 3)
            Files.write(save, corrupt)
            IslandStorage.open(save, 87).use { protected ->
                IslandSession.restore(incoming).use { check(protected.restoreConfirmed(it) == null) }
                check(Files.readAllBytes(save).contentEquals(corrupt))
            }

            val blocked = directory.resolve("blocked.save")
            IslandStorage.open(blocked, 87).use { blockedStorage ->
                val old = blockedStorage.island.snapshot()
                Files.createDirectory(blocked)
                try {
                    IslandSession.restore(incoming).use {
                        check(runCatching { blockedStorage.restoreConfirmed(it) }.exceptionOrNull() is IOException)
                    }
                    check(blockedStorage.island.snapshot().contentEquals(old))
                    check(Files.isDirectory(blocked))
                } finally {
                    Files.delete(blocked)
                }
            }
            Files.list(directory).use { check(it.count() == 2L) }
        }
    } finally {
        Files.deleteIfExists(backup)
        Files.deleteIfExists(save)
        Files.delete(directory)
    }
}

fun main() {
    checkPortableBackup()
    checkBackupRestoreStorage()
    checkLocalStorage()
    checkJumpAndEdits()
    checkTouchNavigation()
    checkStationaryBreakTargets()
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
