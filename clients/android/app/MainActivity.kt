package com.intrepion.ochrereach

import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Color
import android.os.Build
import android.opengl.GLSurfaceView
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Choreographer
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import java.io.IOException
import java.lang.ref.WeakReference

class MainActivity : Activity() {
    private lateinit var surface: GLSurfaceView
    private lateinit var renderer: TerrainRenderer
    private lateinit var storage: IslandStorage
    private lateinit var aimRing: View
    private lateinit var breakButton: Button
    private var displayedTarget: Boolean? = null
    private var material = BuildingMaterial.OCHRE
    private val island get() = storage.island
    private var dirty = false
    private var showSaveFailure = false
    private var pendingBackup: ByteArray? = null
    private var restoring = false
    private var readyRestoreBytes: ByteArray? = null
    private var restoreCandidate: IslandSession? = null
    private var restoreDialog: AlertDialog? = null
    private val shownCamera = FloatArray(6)
    private val nextCamera = FloatArray(6)
    private val input = TouchNavigation()
    private val clock = IslandClock()
    private var active = false
    private var pending = false
    private val frame = Choreographer.FrameCallback { tick(it) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        storage = IslandStorage.open(filesDir.toPath().resolve("island.save"), 20261219)
        pendingBackup = savedInstanceState?.getByteArray(BACKUP_BYTES)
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
                if (active && !restoring && hasWindowFocus()) {
                    navigate(event, view.width / (2f * resources.displayMetrics.density))
                }
                true
            }
        }
        installControls()
        if (!storage.canSave) Toast.makeText(this, R.string.save_preserved, Toast.LENGTH_LONG).show()
    }

    @Suppress("DEPRECATION") // The fallback runs only on API 26–29.
    private fun installControls() {
        val wrap = FrameLayout.LayoutParams.WRAP_CONTENT
        val fill = FrameLayout.LayoutParams.MATCH_PARENT
        val root = FrameLayout(this)
        root.isMotionEventSplittingEnabled = true
        root.addView(surface, FrameLayout.LayoutParams(fill, fill))
        val ringSize = (26 * resources.displayMetrics.density).toInt()
        aimRing = View(this).apply {
            setBackgroundResource(R.drawable.target_ring)
            visibility = View.INVISIBLE
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        root.addView(aimRing, FrameLayout.LayoutParams(ringSize, ringSize, Gravity.CENTER))
        val marker = TextView(this).apply {
            text = getString(R.string.crosshair)
            textSize = 22f
            setTextColor(Color.WHITE)
            setShadowLayer(3f, 0f, 1f, Color.BLACK)
            includeFontPadding = false
            gravity = Gravity.CENTER
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        root.addView(marker, FrameLayout.LayoutParams(wrap, wrap, Gravity.CENTER))

        val tray = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
        }
        val actions = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        fun button(label: Int, action: (Button) -> Unit): Button = Button(this).apply {
            setText(label)
            setOnClickListener { if (active && !restoring && hasWindowFocus()) action(this) }
        }
        fun addAction(label: Int, action: () -> Unit): Button =
            button(label) { action() }.also { actions.addView(it, LinearLayout.LayoutParams(wrap, wrap)) }
        addAction(R.string.jump) { input.jump(); scheduleFrame() }
        breakButton = addAction(R.string.break_block) { edit(IslandSession.Edit.BREAK) }
        addAction(R.string.place_block) { edit(material.edit) }
        val materialButton = button(R.string.material_ochre) {
            material = material.next()
            showMaterial(it)
        }.apply {
            minimumHeight = (48 * resources.displayMetrics.density + 0.5f).toInt()
        }
        showMaterial(materialButton)
        tray.addView(materialButton, LinearLayout.LayoutParams(wrap, wrap))
        tray.addView(actions, LinearLayout.LayoutParams(wrap, wrap))
        val files = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val backupButton = button(R.string.backup) { startBackup() }
        val restoreButton = button(R.string.restore_backup) { startRestore() }
        for (fileButton in listOf(backupButton, restoreButton)) {
            fileButton.minimumHeight = (48 * resources.displayMetrics.density + 0.5f).toInt()
            files.addView(fileButton, LinearLayout.LayoutParams(wrap, wrap))
        }
        tray.addView(files, LinearLayout.LayoutParams(wrap, wrap))
        val margin = (12 * resources.displayMetrics.density).toInt()
        val trayLayout = FrameLayout.LayoutParams(wrap, wrap, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL)
        trayLayout.bottomMargin = margin
        root.addView(tray, trayLayout)
        root.setOnApplyWindowInsetsListener { _, insets ->
            trayLayout.bottomMargin = margin + if (Build.VERSION.SDK_INT >= 30) {
                insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()).bottom
            } else {
                insets.systemWindowInsetBottom
            }
            tray.layoutParams = trayLayout
            insets
        }
        setContentView(root)
        root.requestApplyInsets()
        refreshTarget()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        pendingBackup?.let { outState.putByteArray(BACKUP_BYTES, it) }
    }

    @Suppress("DEPRECATION") // Platform Activity result API, without AndroidX.
    private fun startBackup() {
        if (pendingBackup != null) return
        val picker = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "application/octet-stream"
            putExtra(Intent.EXTRA_TITLE, "ochre-reach.ocr")
        }
        pendingBackup = island.snapshot()
        try {
            startActivityForResult(picker, CREATE_BACKUP)
        } catch (_: ActivityNotFoundException) {
            pendingBackup = null
            Toast.makeText(this, R.string.backup_picker_missing, Toast.LENGTH_LONG).show()
        } catch (_: SecurityException) {
            pendingBackup = null
            Toast.makeText(this, R.string.backup_picker_missing, Toast.LENGTH_LONG).show()
        }
    }

    @Deprecated("Receives the result from the platform document picker.")
    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == OPEN_BACKUP) {
            receiveRestore(resultCode, data)
            return
        }
        if (requestCode != CREATE_BACKUP) return
        val snapshot = pendingBackup
        pendingBackup = null
        if (resultCode != RESULT_OK) return
        val destination = data?.data
        if (snapshot == null || destination?.scheme != "content") {
            Toast.makeText(this, R.string.backup_failed, Toast.LENGTH_LONG).show()
            return
        }
        // A document provider may block. Never use the Rust session off its owning thread.
        val context = applicationContext
        Thread({
            val message = try {
                writeIslandBackup(snapshot) { context.contentResolver.openOutputStream(destination, "wt") }
                R.string.backup_saved
            } catch (_: IOException) {
                R.string.backup_failed
            } catch (_: SecurityException) {
                R.string.backup_failed
            } catch (_: IllegalArgumentException) {
                R.string.backup_failed
            }
            Handler(Looper.getMainLooper()).post {
                Toast.makeText(context, message, Toast.LENGTH_LONG).show()
            }
        }, "ochre-backup").start()
    }

    @Suppress("DEPRECATION") // Platform Activity result API, without AndroidX.
    private fun startRestore() {
        if (pendingBackup != null || restoring) return
        if (!storage.canSave) {
            showNotice(R.string.restore_save_protected)
            return
        }
        val picker = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            // Providers differ on the MIME type for .ocr and .save. Verify bytes instead.
            type = "*/*"
        }
        restoring = true
        stopNavigation()
        try {
            startActivityForResult(picker, OPEN_BACKUP)
        } catch (_: ActivityNotFoundException) {
            finishRestore()
            showNotice(R.string.backup_picker_missing)
        } catch (_: SecurityException) {
            finishRestore()
            showNotice(R.string.backup_picker_missing)
        }
    }

    private fun receiveRestore(resultCode: Int, data: Intent?) {
        if (resultCode != RESULT_OK) {
            finishRestore()
            return
        }
        val source = data?.data
        if (source?.scheme != "content") {
            finishRestore()
            showNotice(R.string.restore_invalid)
            return
        }
        // Android can recreate the Activity before delivering a picker result.
        // Once reading starts, never transfer the result to a different Activity.
        restoring = true
        stopNavigation()
        val activity = WeakReference(this)
        val resolver = applicationContext.contentResolver
        Thread({
            val bytes = try {
                readIslandBackup { resolver.openInputStream(source) }
            } catch (_: IOException) {
                null
            } catch (_: SecurityException) {
                null
            } catch (_: IllegalArgumentException) {
                null
            }
            Handler(Looper.getMainLooper()).post { activity.get()?.receiveRestoreBytes(bytes) }
        }, "ochre-restore").start()
    }

    private fun receiveRestoreBytes(bytes: ByteArray?) {
        if (!restoring || isFinishing || isDestroyed) return
        if (bytes == null) {
            finishRestore()
            showNotice(R.string.restore_invalid)
            return
        }
        readyRestoreBytes = bytes
        showRestoreConfirmation()
    }

    private fun showRestoreConfirmation() {
        if (!active || isFinishing || isDestroyed) return
        val bytes = readyRestoreBytes ?: return
        readyRestoreBytes = null
        // All native game handles, including the candidate, live on the UI thread.
        val candidate = try {
            IslandSession.restore(bytes)
        } catch (_: IllegalArgumentException) {
            finishRestore()
            showNotice(R.string.restore_invalid)
            return
        }
        restoreCandidate = candidate
        restoreDialog = AlertDialog.Builder(this)
            .setTitle(R.string.restore_confirm_title)
            .setMessage(R.string.restore_confirm_message)
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(R.string.restore_replace) { _, _ -> installRestore(candidate) }
            .setOnDismissListener { finishRestore() }
            .show()
    }

    private fun installRestore(candidate: IslandSession) {
        if (!active || candidate !== restoreCandidate || isFinishing || isDestroyed) return
        val vertices = candidate.terrainVertices()
        val camera = FloatArray(6).also(candidate::camera)
        val replacement = try {
            storage.restoreConfirmed(candidate)
        } catch (_: IOException) {
            showNotice(R.string.restore_failed)
            return
        } catch (_: SecurityException) {
            showNotice(R.string.restore_failed)
            return
        }
        if (replacement == null) {
            showNotice(R.string.restore_save_protected)
            return
        }
        val previous = storage
        storage = replacement
        restoreCandidate = null // The new storage now owns this session.
        previous.close()
        dirty = false
        showSaveFailure = false
        camera.copyInto(shownCamera)
        renderer.updateWorld(vertices, camera)
        refreshTarget()
        surface.requestRender()
        showNotice(R.string.restore_done)
    }

    private fun finishRestore() {
        restoreCandidate?.close()
        restoreCandidate = null
        readyRestoreBytes = null
        restoreDialog = null
        restoring = false
        if (hasWindowFocus()) scheduleFrame()
    }

    private fun showNotice(message: Int) {
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }

    private fun showMaterial(button: Button) {
        val title = getString(when (material) {
            BuildingMaterial.OCHRE -> R.string.material_ochre
            BuildingMaterial.CLAY -> R.string.material_clay
            BuildingMaterial.CHALK -> R.string.material_chalk
            BuildingMaterial.TIMBER -> R.string.material_timber
            BuildingMaterial.TEAL -> R.string.material_teal
        })
        button.text = title
        if (Build.VERSION.SDK_INT >= 30) {
            button.contentDescription = getString(R.string.building_material)
            button.stateDescription = title
        } else {
            button.contentDescription = getString(R.string.material_state_label, title)
        }
    }

    private fun refreshTarget() {
        val target = island.hasBreakTarget()
        if (target == displayedTarget) return
        displayedTarget = target
        aimRing.visibility = if (target) View.VISIBLE else View.INVISIBLE
        val status = getString(if (target) R.string.break_target_in_reach else R.string.break_target_missing)
        if (Build.VERSION.SDK_INT >= 30) {
            breakButton.stateDescription = status
        } else {
            breakButton.contentDescription = getString(R.string.break_state_label, getString(R.string.break_block), status)
        }
    }

    private fun edit(action: IslandSession.Edit) {
        if (!island.edit(action)) return
        refreshTarget() // An edit can change the target even if the camera did not move.
        dirty = true
        renderer.updateTerrain(island.terrainVertices())
        surface.requestRender()
        scheduleFrame() // Breaking a supporting block can start a fall.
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
        if (!pending && active && !restoring) {
            pending = true
            Choreographer.getInstance().postFrameCallback(frame)
        }
    }

    private fun tick(nanos: Long) {
        pending = false
        if (!active || restoring || !hasWindowFocus()) return
        val steps = clock.ticks(nanos)
        repeat(steps) { input.tick(island) }
        // Keep ticking if the player is falling after the thumb is released.
        if (steps == 0 || refreshCamera() || input.walking) scheduleFrame() else clock.reset()
    }

    private fun refreshCamera(): Boolean {
        island.camera(nextCamera)
        if (nextCamera.contentEquals(shownCamera)) return false
        nextCamera.copyInto(shownCamera)
        refreshTarget()
        dirty = true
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
        if (dirty && storage.canSave) {
            try {
                if (storage.save()) dirty = false
            } catch (_: IOException) {
                showSaveFailure = true
            }
        }
        surface.onPause()
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        surface.onResume()
        active = true
        if (showSaveFailure) {
            Toast.makeText(this, R.string.save_failed, Toast.LENGTH_LONG).show()
            showSaveFailure = false
        }
        showRestoreConfirmation()
        if (hasWindowFocus()) scheduleFrame()
    }

    override fun onDestroy() {
        active = false
        stopNavigation()
        restoreDialog?.dismiss()
        finishRestore()
        storage.close()
        super.onDestroy()
    }

    private companion object {
        const val CREATE_BACKUP = 1
        const val OPEN_BACKUP = 2
        const val BACKUP_BYTES = "pending-island-backup"
    }
}
