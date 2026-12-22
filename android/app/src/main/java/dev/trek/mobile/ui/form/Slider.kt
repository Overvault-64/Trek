package dev.trek.mobile.ui.form

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.Haptics
import dev.trek.mobile.ui.theme.Trek
import kotlin.math.roundToInt

private val Knob = 38.dp

/**
 * The iPhone's slider: a thin track filled in the ink up to a long white knob, dragged from
 * anywhere on it. With [steps] places it stops at each, with a tick; without, it's smooth.
 */
@Composable
fun TrekSlider(
    value: Float, onValue: (Float) -> Unit, label: String, said: String, modifier: Modifier = Modifier,
    range: ClosedFloatingPointRange<Float> = 0f..1f, steps: Int = 0,
) {
    val c = Trek.colors
    val view = LocalView.current
    val now by rememberUpdatedState(value)
    val change by rememberUpdatedState(onValue)
    val span = range.endInclusive - range.start
    fun snap(at: Float): Float {
        val v = at.coerceIn(0f, 1f)
        val on = if (steps > 1) (v * (steps - 1)).roundToInt() / (steps - 1).toFloat() else v
        return range.start + on * span
    }
    fun move(to: Float) {
        if (to == now) return
        if (steps > 1) Haptics.tick(view)
        change(to)
    }
    val at = ((value - range.start) / span).coerceIn(0f, 1f)
    BoxWithConstraints(
        modifier.fillMaxWidth().height(28.dp)
            .semantics(mergeDescendants = true) {
                contentDescription = label
                stateDescription = said
                progressBarRangeInfo = ProgressBarRangeInfo(value, range, maxOf(0, steps - 2))
                setProgress { move(snap((it - range.start) / span)); true }
            }
            .pointerInput(range, steps) {
                val half = Knob.toPx() / 2
                fun of(x: Float) = snap((x - half) / (size.width - half * 2))
                awaitEachGesture {
                    val down = awaitFirstDown()
                    // Up or down is the page's to scroll: only a sideways move is the knob's.
                    val drag = awaitHorizontalTouchSlopOrCancellation(down.id) { change, _ -> change.consume() } ?: return@awaitEachGesture
                    move(of(drag.position.x))
                    horizontalDrag(drag.id) { it.consume(); move(of(it.position.x)) }
                }
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        val room = maxWidth - Knob
        val off = if (c.dark) Color(0xFF5A5A5E) else Color(0xFFE3E3E5)
        Box(Modifier.fillMaxWidth().height(6.dp).clip(CircleShape).background(off))
        Box(Modifier.width(room * at + Knob / 2).height(6.dp).clip(CircleShape).background(c.text))
        Box(Modifier.offset(x = room * at).shadow(3.dp, CircleShape).size(width = Knob, height = 24.dp).background(Color.White, CircleShape))
    }
}
