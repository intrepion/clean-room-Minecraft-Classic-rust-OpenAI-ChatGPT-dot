package com.intrepion.ochrereach

import android.app.Activity
import android.os.Bundle
import android.view.Gravity
import android.widget.TextView

/** First launch probe. The rendering milestone will replace the status view. */
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val saved = IslandSession.new(87).use { island ->
            island.tick(0, 1, false)
            island.snapshot()
        }
        IslandSession.restore(saved).use { check(it.snapshot().contentEquals(saved)) }
        setContentView(TextView(this).apply {
            text = getString(R.string.engine_ready)
            gravity = Gravity.CENTER
            textSize = 22f
        })
    }
}
