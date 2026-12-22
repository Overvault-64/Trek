package dev.trek.mobile

import androidx.compose.foundation.MutatePriority
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.KeptColumn
import dev.trek.mobile.ui.PlacedRow
import dev.trek.mobile.ui.findPlace
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A list that's being read keeps its rows where they are. */
@RunWith(RobolectricTestRunner::class)
// One pixel to the dp, so offsets read as written.
@Config(sdk = [35], qualifiers = "mdpi")
class KeepPlaceTest {
    @get:Rule val compose = createComposeRule()

    private var rows by mutableStateOf((1..60).map { "r$it" })
    private var shown by mutableStateOf(true)
    private lateinit var list: LazyListState
    private lateinit var scope: CoroutineScope

    /** [bar]: how much of the list's top a bar covers. */
    private fun start(bar: Int = 0) = compose.setContent {
        val states = rememberSaveableStateHolder()
        scope = rememberCoroutineScope()
        if (shown) states.SaveableStateProvider("list") {
            list = rememberLazyListState()
            KeptColumn(state = list, contentPadding = PaddingValues(top = bar.dp)) {
                item(key = "title") { Box(Modifier.fillMaxWidth().height(50.dp)) }
                items(rows, key = { it }) { Box(Modifier.fillMaxWidth().height(50.dp)) }
            }
        }
    }

    private fun scroll(to: Int, by: Int = 10) {
        compose.runOnIdle { runBlocking { list.scrollToItem(to, by) } }
        compose.waitForIdle()
    }

    private fun places() = compose.runOnIdle { list.layoutInfo.visibleItemsInfo.associate { it.key.toString() to it.offset } }

    @Test fun theTopRowMovingAwayDoesNotTakeTheReaderAlong() {
        start()
        scroll(20)
        val before = places()
        // The row at the top of the view now comes first in the list.
        compose.runOnIdle { rows = listOf("r20") + (rows - "r20") }
        val after = places()
        assertEquals(before.getValue("r21"), after.getValue("r21"))
        assertEquals(before.getValue("r24"), after.getValue("r24"))
    }

    @Test fun theTopRowMovingAwayDuringAScrollDoesNotTakeTheReaderAlong() {
        start()
        scroll(20)
        val before = places()
        val lifted = CompletableDeferred<Unit>()
        compose.runOnIdle { scope.launch { list.scroll(MutatePriority.UserInput) { lifted.await() } } }
        compose.runOnIdle {
            assertTrue(list.isScrollInProgress)
            rows = listOf("r20") + (rows - "r20")
        }
        val after = places()
        lifted.complete(Unit)
        assertEquals(before.getValue("r21"), after.getValue("r21"))
        assertEquals(before.getValue("r24"), after.getValue("r24"))
    }

    @Test fun rowsArrivingAboveLeaveTheRestInPlace() {
        start()
        scroll(20)
        val before = places()
        compose.runOnIdle { rows = (1..7).map { "new$it" } + rows }
        assertEquals(before, places())
    }

    @Test fun backFromAnotherScreenItIsWhereItWasThoughRowsCameMeanwhile() {
        start()
        scroll(30)
        val before = places()
        compose.runOnIdle { shown = false }
        compose.waitForIdle()
        compose.runOnIdle { rows = (1..5).map { "new$it" } + (rows - "r30") }
        compose.runOnIdle { shown = true }
        compose.waitForIdle()
        assertEquals(before.getValue("r33"), places().getValue("r33"))
    }

    @Test fun aJumpWhileTheOldRowsAreAwayIsWhereTheReaderIs() {
        start()
        scroll(30)
        compose.runOnIdle { shown = false }
        compose.waitForIdle()
        val old = rows
        // Back before its rows are: others stand there, and the reader jumps among them.
        compose.runOnIdle { rows = (1..60).map { "x$it" } }
        compose.runOnIdle { shown = true }
        scroll(12)
        val before = places()
        compose.runOnIdle { rows = old + rows }
        assertEquals(before, places())
    }

    @Test fun aRowComingInBehindTheBarMovesNothing() {
        start(bar = 100)
        scroll(3)
        val before = places()
        // Between two rows the bar covers.
        compose.runOnIdle { rows = listOf("r1", "new") + (rows - "r1") }
        val after = places()
        assertEquals(before.getValue("r3"), after.getValue("r3"))
        assertEquals(before.getValue("r6"), after.getValue("r6"))
    }

    @Test fun rowsThatComeALittleLaterStillFindTheirPlace() {
        start()
        scroll(0, 20)
        val before = places()
        compose.runOnIdle { shown = false }
        compose.waitForIdle()
        val old = rows
        compose.runOnIdle { rows = emptyList() }
        compose.runOnIdle { shown = true }
        compose.waitForIdle()
        compose.runOnIdle { rows = old }
        assertEquals(before, places())
    }

    @Test fun atTheTopItStaysAtTheTop() {
        start()
        compose.waitForIdle()
        compose.runOnIdle { rows = listOf("new") + rows }
        assertEquals(0, places().getValue("title"))
        assertEquals(50, places().getValue("new"))
    }

    @Test fun findsARowWhoseNeighbourStayed() {
        val inView = listOf(PlacedRow("a", -10), PlacedRow("b", 40), PlacedRow("c", 90))
        assertEquals(3 to 40, findPlace(inView, listOf("a", "x", "y", "b", "c")))
        assertEquals(1 to 90, findPlace(inView, listOf("x", "c")))
        assertNull(findPlace(inView, listOf("x")))
        assertNull(findPlace(emptyList(), listOf("a")))
    }
}
