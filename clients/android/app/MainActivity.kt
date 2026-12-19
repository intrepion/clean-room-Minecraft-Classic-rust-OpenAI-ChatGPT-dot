package com.intrepion.ochrereach

import android.app.Activity
import android.opengl.GLSurfaceView
import android.os.Bundle
import android.view.Choreographer
import android.view.MotionEvent

class MainActivity : Activity() {
    private lateinit var surface: GLSurfaceView
    private lateinit var renderer: TerrainRenderer
    private lateinit var island: IslandSession
    private val shownCamera = FloatArray(6)
    private val nextCamera = FloatArray(6)
    private val input = TouchNavigation()
    private val clock = IslandClock()
    private var active = false
    private var pending = false
    private val frame = Choreographer.FrameCallback { tick(it) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        island = IslandSession.new(20261219)
        island.camera(shownCamera)
        val vertex = resources.openRawResource(R.raw.terrain_vert).bufferedReader().use { it.readText() }
        val fragment = resources.openRawResource(R.raw.terrain_frag).bufferedReader().use { it.readText() }
        renderer = TerrainRenderer(island.terrainVertices(), shownCamera, vertex, fragment)
        surface = GLSurfaceView(this).apply {
            setEGLContextClientVersion(3)
            setEGLConfigChooser(8, 8, 8, 0, 16, 0)
            preserveEGLContextOnPause = true
            setRenderer(this@MainActivity.renderer)
            renderMode = GLSurfaceView.RENDERMODE_WHEN_DIRTY
            contentDescription = getString(R.string.island_view)
            setOnTouchListener { view, event ->
                if (active && hasWindowFocus()) {
                    navigate(event, view.width / (2f * resources.displayMetrics.density))
                }
                true
            }
        }
        setContentView(surface)
    }

    private fun navigate(event: MotionEvent, midpoint: Float) {
        val index = event.actionIndex
        val density = resources.displayMetrics.density
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN ->
                input.down(event.getPointerId(index), event.getX(index) / density,
                    event.getY(index) / density, midpoint)
            MotionEvent.ACTION_MOVE -> {
                var turned = false
                for (i in 0 until event.pointerCount) {
                    if (input.move(event.getPointerId(i), event.getX(i) / density,
                            event.getY(i) / density, island)) turned = true
                }
                if (turned) refreshCamera()
                if (input.walking) scheduleFrame()
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> input.up(event.getPointerId(index))
            MotionEvent.ACTION_CANCEL -> input.reset()
        }
    }

    private fun scheduleFrame() {
        if (!pending && active) {
            pending = true
            Choreographer.getInstance().postFrameCallback(frame)
        }
    }

    private fun tick(nanos: Long) {
        pending = false
        if (!active || !hasWindowFocus()) return
        val steps = clock.ticks(nanos)
        repeat(steps) { input.tick(island) }
        // Keep ticking if the player is falling after the thumb is released.
        if (steps == 0 || refreshCamera() || input.walking) scheduleFrame() else clock.reset()
    }

    private fun refreshCamera(): Boolean {
        island.camera(nextCamera)
        if (nextCamera.contentEquals(shownCamera)) return false
        nextCamera.copyInto(shownCamera)
        renderer.updateCamera(shownCamera)
        surface.requestRender()
        return true
    }

    private fun stopNavigation() {
        input.reset()
        clock.reset()
        Choreographer.getInstance().removeFrameCallback(frame)
        pending = false
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) scheduleFrame() else stopNavigation()
    }

    override fun onPause() {
        active = false
        stopNavigation()
        surface.onPause()
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        surface.onResume()
        active = true
        if (hasWindowFocus()) scheduleFrame()
    }

    override fun onDestroy() {
        active = false
        stopNavigation()
        island.close()
        super.onDestroy()
    }
}
