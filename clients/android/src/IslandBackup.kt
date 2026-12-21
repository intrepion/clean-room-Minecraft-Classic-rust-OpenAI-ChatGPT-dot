package com.intrepion.ochrereach

import java.io.IOException
import java.io.InputStream
import java.io.OutputStream

/** Writes the snapshot captured before opening the file picker, not the autosave. */
internal fun writeIslandBackup(snapshot: ByteArray, destination: () -> OutputStream?) {
    val output = destination() ?: throw IOException("Backup destination could not be opened")
    output.use { it.write(snapshot) }
}

/** Takes ownership of the stream. Read no farther than the expected size plus one byte. */
internal fun readIslandBackup(source: () -> InputStream?): ByteArray {
    val input = source() ?: throw IOException("Backup source could not be opened")
    return input.use { stream ->
        val bytes = ByteArray(IslandSession.snapshotSize())
        var read = 0
        while (read < bytes.size) {
            val count = stream.read(bytes, read, bytes.size - read)
            require(count > 0) { "The island snapshot is incomplete" }
            read += count
        }
        require(stream.read() == -1) { "The island snapshot has trailing data" }
        bytes
    }
}
