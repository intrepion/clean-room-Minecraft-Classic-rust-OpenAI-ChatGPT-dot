package com.intrepion.ochrereach

import android.app.Activity
import android.opengl.GLSurfaceView
import android.os.Bundle

class MainActivity : Activity() {
    private lateinit var surface: GLSurfaceView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val camera = FloatArray(6)
        val vertices = IslandSession.new(20261219).use { island ->
            island.camera(camera)
            island.terrainVertices()
        }
        val vertex = resources.openRawResource(R.raw.terrain_vert).bufferedReader().use { it.readText() }
        val fragment = resources.openRawResource(R.raw.terrain_frag).bufferedReader().use { it.readText() }
        surface = GLSurfaceView(this).apply {
            setEGLContextClientVersion(3)
            setEGLConfigChooser(8, 8, 8, 0, 16, 0)
            preserveEGLContextOnPause = true
            setRenderer(TerrainRenderer(vertices, camera, vertex, fragment))
            renderMode = GLSurfaceView.RENDERMODE_WHEN_DIRTY
            contentDescription = getString(R.string.island_view)
        }
        setContentView(surface)
    }

    override fun onPause() {
        surface.onPause()
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        surface.onResume()
    }
}
