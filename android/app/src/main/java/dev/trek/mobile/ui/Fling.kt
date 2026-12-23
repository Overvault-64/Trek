package dev.trek.mobile.ui

import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import kotlin.math.PI
import kotlin.math.abs

/** How something under a finger moves, and goes on once it's let go: the iPhone's own sums (`Fling`). */
object Fling {
    /** Past an edge, the further it's pulled the less it follows: [over] past it, on something [size] long, moves this far. */
    fun rubberBand(over: Float, size: Float, constant: Float = 0.55f): Float {
        if (size <= 0f) return 0f
        val a = abs(over)
        return a * size * constant / (size + constant * a) * if (over < 0) -1 else 1
    }

    /** How much further a flick at [velocity] a second carries before it rests, as a list slows. */
    fun carry(velocity: Float, rate: Float = 0.998f): Float = velocity / 1000 * rate / (1 - rate)

    /** A spring's starting speed for each unit of the way it has to go, capped, so a flick over the last few points doesn't throw it far past. */
    fun relative(velocity: Float, over: Float, cap: Float = 10f): Float = if (abs(over) < 1) 0f else (velocity / over).coerceIn(-cap, cap)

    /** SwiftUI's spring of [seconds] and [bounce], in Compose's terms. */
    fun <T> spring(seconds: Double, bounce: Double = 0.0, threshold: T? = null): SpringSpec<T> {
        val turn = 2 * PI / seconds
        return spring((1 - bounce).toFloat(), (turn * turn).toFloat(), threshold)
    }

    /** SwiftUI's `.snappy`. */
    fun <T> snappy(seconds: Double = 0.5, threshold: T? = null): SpringSpec<T> = spring(seconds, 0.15, threshold)
}
