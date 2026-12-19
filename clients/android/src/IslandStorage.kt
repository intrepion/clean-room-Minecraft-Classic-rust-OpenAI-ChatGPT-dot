package com.intrepion.ochrereach

import java.io.Closeable
import java.io.FileOutputStream
import java.io.IOException
import java.nio.file.Files
import java.nio.file.NoSuchFileException
import java.nio.file.Path
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING

/** An invalid or unreadable existing world is never replaced by a fresh one. */
internal class IslandStorage private constructor(
    private val file: Path,
    val island: IslandSession,
    val canSave: Boolean,
) : Closeable {
    fun save(): Boolean {
        if (!canSave) return false
        val temp = Files.createTempFile(file.parent, ".ochre-", ".tmp")
        try {
            FileOutputStream(temp.toFile()).use {
                it.write(island.snapshot())
                it.fd.sync()
            }
            Files.move(temp, file, ATOMIC_MOVE, REPLACE_EXISTING)
        } finally {
            Files.deleteIfExists(temp)
        }
        return true
    }

    override fun close() = island.close()

    companion object {
        fun open(path: Path, seed: Int): IslandStorage {
            val file = path.toAbsolutePath()
            val input = try {
                Files.newInputStream(file)
            } catch (_: NoSuchFileException) {
                return IslandStorage(file, IslandSession.new(seed), true)
            } catch (_: IOException) {
                return IslandStorage(file, IslandSession.new(seed), false)
            }
            val restored = try {
                input.use { stream ->
                    val bytes = ByteArray(IslandSession.snapshotSize())
                    var read = 0
                    while (read < bytes.size) {
                        val count = stream.read(bytes, read, bytes.size - read)
                        if (count <= 0) return@use null
                        read += count
                    }
                    if (stream.read() != -1) null else IslandSession.restore(bytes)
                }
            } catch (_: IllegalArgumentException) {
                null
            } catch (_: IOException) {
                null
            }
            return if (restored == null) {
                IslandStorage(file, IslandSession.new(seed), false)
            } else {
                IslandStorage(file, restored, true)
            }
        }
    }
}
