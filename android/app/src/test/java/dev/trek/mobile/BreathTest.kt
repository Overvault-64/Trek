package dev.trek.mobile

import dev.trek.mobile.ui.Breath
import org.junit.Assert.assertEquals
import org.junit.Test

/** Every working dot breathes from the one clock, as on the iPhone. */
class BreathTest {
    @Test fun dimAtTheStartAndLitHalfway() {
        assertEquals(0f, Breath.level(0), 1e-6f)
        assertEquals(1f, Breath.level(Breath.PERIOD_MS / 2), 1e-6f)
        assertEquals(0.5f, Breath.level(Breath.PERIOD_MS / 4), 1e-6f)
    }

    @Test fun twoDotsReadAtOneTimeAgree() {
        val at = 1_766_000_123_456L
        assertEquals(Breath.level(at), Breath.level(at + 10 * Breath.PERIOD_MS), 1e-6f)
    }
}
