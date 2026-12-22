package dev.trek.mobile

import dev.trek.mobile.model.Basecamps
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.ElevationProfile
import dev.trek.mobile.proto.ProfileBucket
import dev.trek.mobile.proto.RecapSpan
import dev.trek.mobile.ui.barAt
import dev.trek.mobile.ui.grownBar
import dev.trek.mobile.ui.narrativeGroups
import dev.trek.mobile.ui.nowFraction
import dev.trek.mobile.ui.stepped
import java.time.ZoneOffset
import java.time.ZonedDateTime
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Basecamp's own sums: which bar a finger is on, where now is, how the recap's words wrap, what is kept. */
class BasecampTest {
    @Test fun aFingerFindsItsBar() {
        assertEquals(0, barAt(0f, 240f, 24))
        assertEquals(9, barAt(95f, 240f, 24))
        assertEquals(23, barAt(240f, 240f, 24))
        assertEquals(23, barAt(999f, 240f, 24))
        assertEquals(0, barAt(-5f, 240f, 24))
        assertEquals(0, barAt(10f, 0f, 0))
    }

    @Test fun barsGrowOneAfterAnother() {
        assertEquals(0f, grownBar(0f, 0, 24), 0f)
        assertTrue(grownBar(0.3f, 0, 24) > grownBar(0.3f, 23, 24))
        assertEquals(1f, grownBar(1f, 0, 24), 0f)
        assertEquals(1f, grownBar(1f, 23, 24), 0f)
    }

    @Test fun nowOnTheTrail() {
        assertEquals(0.5f, nowFraction(null), 0f)
        val four = List(4) { ProfileBucket(value = 1.0) }
        assertEquals(0.25f, nowFraction(ElevationProfile(buckets = four, now_at = 0.25)), 0.001f)
        assertEquals(1f, nowFraction(ElevationProfile(buckets = four, now_at = 3.0)), 0.001f)
        assertEquals(0.625f, nowFraction(ElevationProfile(buckets = four, now = 2)), 0.001f)
        assertEquals(1f, nowFraction(ElevationProfile(buckets = four)), 0f)
    }

    @Test fun punctuationStaysWithItsWord() {
        val groups = narrativeGroups(
            listOf(RecapSpan("text", "You ran "), RecapSpan("strong", "12"), RecapSpan("text", " turns in "), RecapSpan("project", "trek"), RecapSpan("text", ", mostly on it.")),
        ).map { g -> g.joinToString("") { it.text } }
        assertEquals(listOf("You", "ran", "12", "turns", "in", "trek,", "mostly", "on", "it."), groups)
        assertEquals(emptyList<Any>(), narrativeGroups(emptyList()))
    }

    @Test fun whenItWasUpdated() {
        val now = ZonedDateTime.of(2026, 10, 5, 18, 0, 0, 0, ZoneOffset.UTC)
        val today = dev.trek.mobile.ui.recapClock(now.minusHours(4).toInstant().toEpochMilli(), now.toInstant().toEpochMilli(), ZoneOffset.UTC)
        val before = dev.trek.mobile.ui.recapClock(now.minusDays(3).toInstant().toEpochMilli(), now.toInstant().toEpochMilli(), ZoneOffset.UTC)
        assertTrue(today, !today.contains(","))
        assertTrue(before, before.startsWith("Oct 2, "))
    }

    @Test fun whatAComputerSaidLastStays() {
        val said = mutableListOf<String>()
        var refuse = false
        val kept = Basecamps(
            { _, range -> if (refuse) throw RequestFailed("The computer is busy.") else BasecampReply(range = range) },
            { work -> runBlocking { work() } }, { said += it },
        )
        kept.load("a", "week")
        assertEquals("week", kept.held.value["a" to "week"]?.reply?.range)
        refuse = true
        kept.load("a", "week")
        assertEquals("week", kept.held.value["a" to "week"]?.reply?.range)
        assertEquals(listOf("The computer is busy."), said)
        // With nothing to show yet, the page says why itself.
        kept.load("b", "week")
        assertNull(kept.held.value["b" to "week"]?.reply)
        assertEquals("The computer is busy.", kept.held.value["b" to "week"]?.failed)
        assertEquals(1, said.size)
    }

    @Test fun aStepReadsTheNextBar() {
        assertEquals(0, stepped(-1, 0f, 24))
        assertEquals(1, stepped(0, 1f, 2))
        // A screen reader's step may be a sliver of the way.
        assertEquals(1, stepped(0, 0.05f, 2))
        assertEquals(4, stepped(5, 4.9f, 24))
        assertEquals(null, stepped(23, 24f, 24))
        assertEquals(null, stepped(0, -1f, 24))
        assertEquals(0, stepped(-1, 0f, 1))
    }
}
