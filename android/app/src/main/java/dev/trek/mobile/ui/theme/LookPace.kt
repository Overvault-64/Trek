package dev.trek.mobile.ui.theme

import android.content.Context
import android.provider.Settings
import androidx.compose.ui.MotionDurationScale
import dev.trek.mobile.model.Look

/**
 * How long animations take: the phone's own setting times the look's pace (the iPhone's
 * `MotionPace`). Everything Compose animates in the window asks it as it starts. A look that holds
 * still isn't a pace: those animations are left out ([LocalCalm]).
 */
class LookPace(private val phone: () -> Float, private val motion: () -> Look.Motion) : MotionDurationScale {
    constructor(context: Context, motion: () -> Look.Motion) : this(
        { Settings.Global.getFloat(context.applicationContext.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) }, motion,
    )

    override val scaleFactor: Float
        get() = phone() * motion().scale.toFloat().let { if (it > 0f) it else 1f }
}
