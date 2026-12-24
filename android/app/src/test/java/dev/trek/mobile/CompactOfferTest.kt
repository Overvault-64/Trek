package dev.trek.mobile

import dev.trek.mobile.demo.DemoData
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.proto.CompactOffer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The Compact chip: up once the prompt cache has gone, until dismissed while the thread is idle. */
class CompactOfferTest {
    private val offer = CompactOffer(128_400, 200_000, last_active = 1_000, lapses_at = 5_000)

    @Test fun upOnceTheCacheHasGone() {
        assertFalse(offer.shows(4_999, null))
        assertTrue(offer.shows(5_000, null))
    }

    @Test fun aDismissalHoldsUntilTheThreadIsActiveAgain() {
        assertFalse(offer.shows(9_000, dismissed = 1_000))
        assertTrue(offer.copy(last_active = 7_000).shows(9_000, dismissed = 1_000))
    }

    @Test fun theDemoOffersItOnAnIdleThread() {
        val now = 1_766_000_000_000L
        val t = DemoData(now).threads.first { it.id == "t-worktree" }
        assertEquals(true, t.compact_offer?.shows(now, null))
        assertTrue("compact_offer" in DemoHost.FEATURES)
    }
}
