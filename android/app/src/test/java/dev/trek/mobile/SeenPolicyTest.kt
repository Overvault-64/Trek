package dev.trek.mobile

import dev.trek.mobile.model.SeenPolicy
import dev.trek.mobile.model.SeenPolicy.Verdict
import org.junit.Assert.assertEquals
import org.junit.Test

class SeenPolicyTest {
    @Test fun onlyAThreadInViewWithTheAppInFrontIsMarked() {
        val p = SeenPolicy()
        assertEquals(Verdict.No, p.note("t", showing = false, active = true, now = 0))
        assertEquals(Verdict.No, p.note("t", showing = true, active = false, now = 0))
        assertEquals(Verdict.Send, p.note("t", showing = true, active = true, now = 0))
    }

    @Test fun atMostOnceEveryTwoSecondsWithOneMoreAtTheEnd() {
        val p = SeenPolicy()
        assertEquals(Verdict.Send, p.note("t", true, true, now = 1_000))
        assertEquals(Verdict.Wait(1_500), p.note("t", true, true, now = 1_500))
        // A wait is already out: nothing more until it's due.
        assertEquals(Verdict.No, p.note("t", true, true, now = 1_800))
        assertEquals(Verdict.Send, p.due("t", true, true, now = 3_000))
        assertEquals(Verdict.Send, p.note("t", true, true, now = 5_500))
    }

    @Test fun aWaitForAThreadNoLongerReadSendsNothing() {
        val p = SeenPolicy()
        p.note("t", true, true, now = 0)
        p.note("t", true, true, now = 100)
        assertEquals(Verdict.No, p.due("t", showing = false, active = true, now = 2_000))
        p.forget("t")
        assertEquals(Verdict.Send, p.note("t", true, true, now = 2_100))
    }
}
