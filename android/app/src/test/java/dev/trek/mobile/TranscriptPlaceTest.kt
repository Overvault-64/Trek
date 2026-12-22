package dev.trek.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.TranscriptPlace
import dev.trek.mobile.ui.TranscriptRow
import dev.trek.mobile.ui.rememberTranscriptPlace
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The thread keeps the reader's place: only a reader at the latest is kept at the latest. Each test
 * is one thing that can arrive or change while a long answer streams.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class TranscriptPlaceTest {
    @get:Rule val compose = createComposeRule()

    private fun rows(range: IntRange) = range.map { TranscriptRow("r$it", listOf("i$it")) }

    // What the screen holds; each test changes these as a computer or the phone would.
    private var shown by mutableStateOf(rows(1..30))
    private var loaded by mutableStateOf(true)
    private var lead by mutableStateOf(0)
    private var foot by mutableStateOf(0.dp)
    private var tall by mutableStateOf(mapOf<String, Dp>())
    private var size by mutableStateOf(600.dp)
    private lateinit var list: LazyListState
    private lateinit var place: TranscriptPlace

    @Composable
    private fun Screen() {
        list = rememberLazyListState()
        place = rememberTranscriptPlace("t", list, loaded, shown, lead) { list.layoutInfo.totalItemsCount.coerceAtLeast(shown.size + lead) - 1 }
        Column(Modifier.size(360.dp, size)) {
            Box(Modifier.weight(1f).fillMaxWidth()) {
                if (loaded) LazyColumn(Modifier.fillMaxSize().testTag("list"), state = list) {
                    if (lead > 0) item(key = "earlier") { Box(Modifier.fillMaxWidth().height(40.dp)) }
                    items(shown, key = { it.key }) { r ->
                        Box(Modifier.fillMaxWidth().height(tall[r.key] ?: 120.dp).background(Color.Gray))
                    }
                }
            }
            // The foot: a request card, the message box, the keyboard.
            Spacer(Modifier.height(foot))
        }
    }

    private fun up() = setUp { Screen() }.also { readUp() }

    private fun setUp(content: @Composable () -> Unit) {
        compose.setContent(content)
        compose.waitForIdle()
    }

    /** The reader scrolls up a few rows with their finger. */
    private fun readUp() {
        compose.onNodeWithTag("list").performTouchInput { swipeDown(startY = top + 40f, endY = top + 700f) }
        compose.waitForIdle()
        assertFalse("scrolled up from the latest", place.following)
    }

    private fun top() = list.layoutInfo.visibleItemsInfo.first { it.key != "earlier" }.let { it.key to it.offset }
    private fun atLatest() = !list.canScrollForward

    private fun stream(row: String, to: Dp) {
        tall = tall + (row to to)
        compose.waitForIdle()
    }

    @Test fun opensAtTheLatest() {
        setUp { Screen() }
        assertTrue(atLatest())
        assertTrue(place.following)
    }

    @Test fun keptAtTheLatestWhileItStreams() {
        setUp { Screen() }
        repeat(5) { stream("r30", (200 + it * 150).dp) }
        shown = rows(1..33)
        compose.waitForIdle()
        assertTrue(atLatest())
        assertEquals("r33", list.layoutInfo.visibleItemsInfo.last().key)
    }

    @Test fun aReaderUpKeepsTheirPlaceAsLinesAndItemsArrive() {
        up()
        val was = top()
        repeat(5) { stream("r30", (200 + it * 150).dp) }
        shown = rows(1..34)
        compose.waitForIdle()
        assertEquals(was, top())
        assertFalse(place.following)
    }

    @Test fun aRequestTheKeyboardOrAGrowingMessageBoxDoesntMoveAReaderUp() {
        up()
        val was = top()
        for (h in listOf(60.dp, 180.dp, 320.dp, 90.dp)) {
            foot = h
            compose.waitForIdle()
            assertEquals(was, top())
        }
    }

    @Test fun theKeyboardOrARequestKeepsAReaderAtTheLatestThere() {
        setUp { Screen() }
        for (h in listOf(60.dp, 180.dp, 320.dp)) {
            foot = h
            compose.waitForIdle()
            assertTrue(atLatest())
        }
    }

    @Test fun aReconnectOrTheWholePageSentAgainKeepsThePlace() {
        up()
        val was = top()
        // The same transcript again, as new objects, and now with earlier messages to fetch.
        shown = rows(1..30).map { it.copy() }
        lead = 1
        compose.waitForIdle()
        assertEquals(was, top())
        assertFalse(place.following)
    }

    @Test fun aRewrittenThreadKeepsTheReaderAtTheNearestRowStillThere() {
        up()
        val (key, _) = top()
        val n = (key as String).removePrefix("r").toInt()
        // The reader's row and the two before it are gone; the one after it is nearest.
        shown = rows(1..30).filter { it.key !in setOf("r$n", "r${n - 1}", "r${n - 2}") }
        compose.waitForIdle()
        assertEquals("r${n + 1}", top().first)
        assertFalse(place.following)
    }

    @Test fun aRunOfStepsThatGainsAnEarlierItemKeepsTheReaderOnIt() {
        shown = rows(1..10) + TranscriptRow("g-s1", listOf("s1", "s2", "s3")) + rows(12..30)
        up()
        // Scrolled so the run of steps is the top row.
        compose.runOnIdle { runBlocking { list.scrollToItem(10) } }
        // The reader nudges it up a little with their finger, so it's their place.
        compose.onNodeWithTag("list").performTouchInput { swipeUp(startY = centerY, endY = centerY - 60f) }
        compose.waitForIdle()
        assertEquals("g-s1", top().first)
        val offset = top().second
        // An earlier page brings the run's first step: its key changes.
        shown = rows(1..10) + TranscriptRow("g-s0", listOf("s0", "s1", "s2", "s3")) + rows(12..30)
        compose.waitForIdle()
        assertEquals("g-s0", top().first)
        assertEquals(offset, top().second)
    }

    @Test fun theAppMadeAgainKeepsThePlace() {
        val restore = StateRestorationTester(compose)
        restore.setContent { Screen() }
        compose.waitForIdle()
        readUp()
        val was = top()
        // Back from the background after the system let the app go: the transcript comes in again.
        loaded = false
        restore.emulateSavedInstanceStateRestore()
        compose.waitForIdle()
        loaded = true
        compose.waitForIdle()
        assertEquals(was.first, top().first)
        assertFalse(place.following)
    }

    @Test fun turningThePhoneKeepsThePlace() {
        up()
        val was = top().first
        size = 360.dp
        compose.waitForIdle()
        assertEquals(was, top().first)
        size = 600.dp
        compose.waitForIdle()
        assertEquals(was, top().first)
    }

    @Test fun turningThePhoneAtTheLatestStaysThere() {
        setUp { Screen() }
        size = 360.dp
        compose.waitForIdle()
        assertTrue(atLatest())
    }

    @Test fun sendingAtTheLatestFollows() {
        setUp { Screen() }
        compose.runOnIdle { runBlocking { place.sent() } }
        shown = rows(1..31)
        compose.waitForIdle()
        assertTrue(atLatest())
        assertEquals("r31", list.layoutInfo.visibleItemsInfo.last().key)
    }

    @Test fun sendingFromUpKeepsThePlace() {
        up()
        val was = top()
        compose.runOnIdle { runBlocking { place.sent() } }
        shown = rows(1..31)
        compose.waitForIdle()
        assertEquals(was, top())
    }

    @Test fun theJumpButtonGoesToTheLatestAndFollowsAgain() {
        up()
        compose.runOnIdle { runBlocking { place.jump() } }
        compose.waitForIdle()
        assertTrue(atLatest())
        assertTrue(place.following)
        shown = rows(1..32)
        stream("r32", 500.dp)
        assertTrue(atLatest())
    }

    @Test fun scrollingBackToTheLatestFollowsAgain() {
        up()
        compose.onNodeWithTag("list").performTouchInput { swipeUp(startY = bottom - 40f, endY = top + 10f) }
        compose.onNodeWithTag("list").performTouchInput { swipeUp(startY = bottom - 40f, endY = top + 10f) }
        compose.waitForIdle()
        assertTrue(atLatest())
        assertTrue(place.following)
        shown = rows(1..31)
        compose.waitForIdle()
        assertTrue(atLatest())
    }

    @Test fun nearestPrefersTheReadersOwnRowThenTheClosest() {
        val before = listOf("a", "b", "c", "d", "e")
        val rows = listOf(TranscriptRow("A", listOf("a")), TranscriptRow("E", listOf("e")))
        assertEquals("A", TranscriptPlace.nearest("a", null, 0, before, rows)?.key)
        assertEquals("A", TranscriptPlace.nearest("b", null, 0, before, rows)?.key)
        assertEquals("E", TranscriptPlace.nearest("d", null, 0, before, rows)?.key)
        // Equally near both ways: the earlier side.
        assertEquals("B", TranscriptPlace.nearest("c", null, 0, before, listOf(TranscriptRow("B", listOf("b")), TranscriptRow("D", listOf("d"))))?.key)
        assertEquals("A", TranscriptPlace.nearest("zz", null, 0, before, rows)?.key)
    }
}
