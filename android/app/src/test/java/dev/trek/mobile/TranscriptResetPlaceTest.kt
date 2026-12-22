package dev.trek.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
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
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.Block
import dev.trek.mobile.model.ThreadStore
import dev.trek.mobile.proto.Item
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
 * A page sent whole while someone reads: when a turn ends the computer drops its empty thoughts
 * and sends the last items again, under ids that moved. The reader stays on the row they were
 * reading, at the same place on screen; only a reader at the latest goes on to the end.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class TranscriptResetPlaceTest {
    @get:Rule val compose = createComposeRule()

    private var store by mutableStateOf(ThreadStore())
    private lateinit var list: LazyListState
    private lateinit var place: TranscriptPlace

    /** The thread's list as Thread.kt builds it: steps folded into runs, each row found again by what it says. */
    @Composable
    private fun Screen() {
        list = rememberLazyListState()
        val blocks = remember(store.items) { Block.build(store.items) }
        val rows = remember(blocks) {
            blocks.map { b ->
                when (b) {
                    is Block.One -> TranscriptRow(b.id, listOf(ThreadStore.mark(b.item)))
                    is Block.Steps -> TranscriptRow(b.id, b.items.map(ThreadStore::mark))
                }
            }
        }
        val lead = if (store.more) 1 else 0
        place = rememberTranscriptPlace("t", list, store.loaded, rows, lead) { maxOf(list.layoutInfo.totalItemsCount, rows.size + lead) - 1 }
        Box(Modifier.size(360.dp, 640.dp)) {
            if (store.loaded) LazyColumn(Modifier.fillMaxSize().testTag("list"), state = list) {
                if (lead > 0) item(key = "earlier") { Box(Modifier.fillMaxWidth().height(40.dp)) }
                items(blocks, key = { it.id }) { b -> Box(Modifier.fillMaxWidth().height(tall(b)).background(Color.Gray)) }
            }
        }
    }

    private fun tall(b: Block) = when (b) {
        is Block.Steps -> 48.dp
        is Block.One -> when (b.item.kind) {
            "user" -> 90.dp
            // The last answer is long: several screens.
            "assistant" -> if (b.item.text.orEmpty().startsWith("Answer 59")) 2400.dp else 160.dp
            else -> 24.dp
        }
    }

    /** What the phone held: the last 200 items, then one earlier page the reader went back for. */
    private fun holding(items: List<Item>): ThreadStore {
        val first = ThreadStore().transcript(reset = true, items = items.takeLast(200), seq = items.size.toLong(), more = true)
        val earlier = Transcripts.before(items, first.pageBefore!!, 100)
        return first.page(earlier, more = true)
    }

    /** The row on top, by what it says, and where on screen it stands. */
    private fun top(): Pair<String, Int> {
        val first = list.layoutInfo.visibleItemsInfo.first { it.key != "earlier" }
        val block = Block.build(store.items).first { it.id == first.key }
        val mark = when (block) {
            is Block.One -> ThreadStore.mark(block.item)
            is Block.Steps -> ThreadStore.mark(block.items.last())
        }
        return mark to first.offset
    }

    private fun rowsUp(n: Int) {
        // Not a finger: TalkBack or a keyboard moving the list counts as reading too.
        compose.runOnIdle { runBlocking { list.scrollToItem(list.layoutInfo.totalItemsCount - n, 37) } }
        compose.waitForIdle()
        assertFalse("reading, not at the latest", place.following)
    }

    private fun streamTheAnswer(working: List<Item>) {
        val answer = working.last { it.kind == "assistant" }
        for (k in 1..3) {
            store = store.transcript(reset = false, items = listOf(answer.copy(text = answer.text + " more".repeat(k * 20), seq = working.size + k.toLong())), seq = working.size + k.toLong(), more = true)
            compose.waitForIdle()
        }
    }

    @Test fun aReader150RowsUpStaysWhenTheTurnEnds() {
        val working = Transcripts.of(60)
        store = holding(working)
        compose.setContent { Screen() }
        compose.waitForIdle()
        rowsUp(150)
        val was = top()
        streamTheAnswer(working)
        assertEquals(was, top())
        // The turn ends: two empty thoughts dropped, the last 60 items sent again under moved ids.
        val ended = Transcripts.of(60, ended = true)
        store = store.transcript(reset = true, items = ended.takeLast(60), seq = 1_000, more = true)
        compose.waitForIdle()
        assertEquals(was, top())
        assertFalse(place.following)
    }

    @Test fun aReaderInTheLongAnswerStaysOnItWhenItsIdMoves() {
        val working = Transcripts.of(60)
        store = holding(working)
        compose.setContent { Screen() }
        compose.waitForIdle()
        // Reading the start of the long answer, its end still far below.
        val answer = Block.build(store.items).indexOfFirst { it.id == working.last { it.kind == "assistant" }.id }
        compose.runOnIdle { runBlocking { list.scrollToItem(answer + 1, 300) } }
        compose.waitForIdle()
        assertFalse(place.following)
        val was = top()
        val ended = Transcripts.of(60, ended = true)
        store = store.transcript(reset = true, items = ended.takeLast(60), seq = 1_000, more = true)
        compose.waitForIdle()
        // The answer is under another id now, and the reader is still on it, where they were.
        assertFalse(list.layoutInfo.visibleItemsInfo.any { it.key == working.last { it.kind == "assistant" }.id })
        assertEquals(was, top())
    }

    @Test fun aReader150RowsUpStaysWhenTheAppComesBack() {
        val restore = StateRestorationTester(compose)
        val working = Transcripts.of(60)
        store = holding(working)
        restore.setContent { Screen() }
        compose.waitForIdle()
        rowsUp(150)
        val was = top()
        // Away: the system lets the app go; meanwhile the turn ends and 40 more turns come.
        val now = Transcripts.of(100, ended = true)
        store = store.copy(loaded = false)
        restore.emulateSavedInstanceStateRestore()
        compose.waitForIdle()
        // Back: the computer sends the last 60 items whole; what was loaded stays, the hole is asked for.
        store = store.copy(loaded = true).transcript(reset = true, items = now.takeLast(60), seq = 2_000, more = true)
        compose.waitForIdle()
        assertEquals(was, top())
        val gap = store.gap!!
        store = store.fill(Transcripts.before(now, gap.before, gap.limit), store.generation)
        compose.waitForIdle()
        assertEquals(was, top())
        assertFalse(place.following)
    }

    @Test fun aReaderAtTheLatestFollowsWhenTheTurnEnds() {
        val working = Transcripts.of(60)
        store = holding(working)
        compose.setContent { Screen() }
        compose.waitForIdle()
        assertTrue(place.following)
        streamTheAnswer(working)
        assertTrue(!list.canScrollForward)
        val ended = Transcripts.of(60, ended = true)
        store = store.transcript(reset = true, items = ended.takeLast(60), seq = 1_000, more = true)
        compose.waitForIdle()
        assertTrue(place.following)
        assertTrue(!list.canScrollForward)
        assertEquals(ended.last().id, list.layoutInfo.visibleItemsInfo.last().key)
    }
}
