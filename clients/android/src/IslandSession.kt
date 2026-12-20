package com.intrepion.ochrereach

import java.io.Closeable
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer

/** Owns one Rust game. Create, use, and close it on the same thread. */
internal class IslandSession private constructor(private var handle: Long) : Closeable {
    enum class Edit(internal val code: Int) {
        BREAK(0), OCHRE(1), CLAY(2), CHALK(3), TIMBER(4), TEAL(5),
    }

    fun tick(lateral: Int, forward: Int, jump: Boolean) =
        Native.tick(liveHandle(), lateral, forward, jump)

    fun look(dx: Int, dy: Int) = Native.look(liveHandle(), dx, dy)

    fun edit(edit: Edit): Boolean = Native.edit(liveHandle(), edit.code)

    fun hasBreakTarget(): Boolean = Native.hasBreakTarget(liveHandle())

    /** Writes position xyz then view direction xyz into a reusable array. */
    fun camera(out: FloatArray) {
        require(out.size == 6) { "The camera needs six floats" }
        Native.camera(liveHandle(), out)
    }

    /** A renderer-owned copy of the XYZ/RGB triangle stream. Refresh only on a world edit. */
    fun terrainVertices(): FloatBuffer {
        val game = liveHandle()
        val count = Native.meshFloatCount(game)
        check(count >= 0 && count % 18 == 0 && count <= Int.MAX_VALUE / Float.SIZE_BYTES)
        val bytes = ByteBuffer.allocateDirect(count * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        if (count != 0) check(Native.copyMesh(game, bytes)) { "Could not copy terrain vertices" }
        return bytes.asFloatBuffer().asReadOnlyBuffer()
    }

    fun snapshot(): ByteArray {
        val game = liveHandle()
        val bytes = ByteArray(Native.saveSize())
        check(Native.save(game, bytes)) { "Could not save the island" }
        return bytes
    }

    override fun close() {
        if (handle == 0L) return
        val game = handle
        handle = 0
        Native.destroy(game)
    }

    private fun liveHandle(): Long {
        check(handle != 0L) { "The island session is closed" }
        return handle
    }

    companion object {
        fun snapshotSize(): Int = Native.saveSize()

        fun new(seed: Int): IslandSession {
            val handle = Native.create(seed)
            check(handle != 0L) { "Could not create the island" }
            return IslandSession(handle)
        }

        fun restore(snapshot: ByteArray): IslandSession {
            require(snapshot.size == Native.saveSize()) { "Invalid island size" }
            val handle = Native.load(snapshot)
            require(handle != 0L) { "Invalid island snapshot" }
            return IslandSession(handle)
        }
    }
}

private object Native {
    init {
        System.loadLibrary("ochre_android")
    }

    external fun create(seed: Int): Long
    external fun load(bytes: ByteArray): Long
    external fun destroy(handle: Long)
    external fun tick(handle: Long, lateral: Int, forward: Int, jump: Boolean)
    external fun look(handle: Long, dx: Int, dy: Int)
    external fun edit(handle: Long, code: Int): Boolean
    external fun hasBreakTarget(handle: Long): Boolean
    external fun camera(handle: Long, out: FloatArray)
    external fun meshFloatCount(handle: Long): Int
    external fun copyMesh(handle: Long, out: ByteBuffer): Boolean
    external fun saveSize(): Int
    external fun save(handle: Long, bytes: ByteArray): Boolean
}
