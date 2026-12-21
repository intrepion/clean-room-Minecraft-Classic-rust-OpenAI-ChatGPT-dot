package com.intrepion.ochrereach

import java.io.IOException
import java.io.OutputStream

/** Writes the snapshot captured before opening the file picker, not the autosave. */
internal fun writeIslandBackup(snapshot: ByteArray, destination: () -> OutputStream?) {
    val output = destination() ?: throw IOException("Backup destination could not be opened")
    output.use { it.write(snapshot) }
}
