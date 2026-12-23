package dev.trek.mobile.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.first

/** A row in view: its key, and how far down the list's view it starts. */
internal data class PlacedRow(val key: String, val offset: Int)

/** The rows in view at one time (none at the list's very top), and the one the list itself holds on to. */
private class Seen(val rows: List<PlacedRow> = emptyList(), val first: String? = null)

/**
 * Where the rows that were in view are now: the index of one of them, and where in the view it
 * was. The first whose neighbour is still the one it had: the row at the top may be the one that
 * moved (a thread that now needs the user), and following it would take the reader along.
 */
internal fun findPlace(inView: List<PlacedRow>, keys: List<String>): Pair<Int, Int>? {
    val at = HashMap<String, Int>(keys.size)
    keys.forEachIndexed { i, k -> at.putIfAbsent(k, i) }
    for ((row, next) in inView.zipWithNext()) {
        val i = at[row.key] ?: continue
        if (at[next.key] == i + 1) return i to row.offset
    }
    return inView.firstNotNullOfOrNull { row -> at[row.key]?.let { it to row.offset } }
}

/**
 * A LazyColumn that keeps what's being read where it is as its rows come, go and change places, and
 * when it comes back after another screen: by its rows, not by their number. At its very top it
 * stays there. Every item needs a key.
 */
@Composable
internal fun KeptColumn(modifier: Modifier = Modifier, state: LazyListState, contentPadding: PaddingValues = PaddingValues(0.dp), content: LazyListScope.() -> Unit) {
    KeepPlace(state, content)
    LazyColumn(modifier, state, contentPadding, content = content)
}

@Composable
private fun KeepPlace(list: LazyListState, content: LazyListScope.() -> Unit) {
    val keys = Keys().apply(content).keys
    // Without the rows behind a bar over the list (in its padding): nobody reads those.
    fun inView() = if (list.canScrollBackward) {
        list.layoutInfo.visibleItemsInfo.filter { it.index >= list.firstVisibleItemIndex }.map { PlacedRow(it.key.toString(), it.offset) }
    } else emptyList()
    /** What's laid out is these rows, not yet (or no longer) others. */
    fun shows(keys: List<String>) = list.layoutInfo.visibleItemsInfo.all { keys.getOrNull(it.index) == it.key.toString() }
    // What was in view as the list was left, until its rows are back.
    val left = rememberSaveable(
        list,
        saver = Saver(
            save = { held: Array<List<PlacedRow>> -> held[0].ifEmpty { inView() }.flatMap { listOf(it.key, it.offset.toString()) }.let { ArrayList(it) } },
            restore = { s -> arrayOf(s.chunked(2).map { (k, o) -> PlacedRow(k, o.toInt()) }) },
        ),
    ) { arrayOf(emptyList<PlacedRow>()) }
    val before = remember(list) { arrayOfNulls<List<String>>(1) }
    // The last look at those rows: new ones can be laid out before this hears of them.
    val seen = remember(list) { arrayOf(Seen()) }
    fun look() = Seen(inView(), before[0]?.getOrNull(list.firstVisibleItemIndex))
    LaunchedEffect(list) {
        snapshotFlow { list.layoutInfo }.collect { if (before[0]?.let(::shows) == true) seen[0] = look() }
    }
    // Once the reader scrolls, where the list was left is over. An instant jump (TalkBack, a
    // keyboard) can start and end unseen: a move while the rows and the room stay is one.
    LaunchedEffect(list) {
        fun place() = list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset
        fun holds() = Triple(before[0], list.layoutInfo.totalItemsCount, list.layoutInfo.viewportSize)
        var was = place() to holds()
        snapshotFlow { Triple(list.isScrollInProgress, place(), list.layoutInfo.viewportSize) }.first { (scrolling) ->
            val now = place() to holds()
            val jumped = now.first != was.first && now.second == was.second
            was = now
            scrolling || jumped
        }
        left[0] = emptyList()
    }
    SideEffect {
        val had = before[0]
        if (had == keys) return@SideEffect
        val was = if (had != null && shows(had)) look() else seen[0]
        before[0] = keys
        val scrolling = list.isScrollInProgress
        if (scrolling) left[0] = emptyList()
        val rows = left[0].ifEmpty { if (had != null) was.rows else emptyList() }
        val (index, offset) = findPlace(rows, keys) ?: return@SideEffect
        // Under a finger the list follows its first row by itself, and scrolls on. Only when that
        // row is the one that moved is it set right, though it stops a fling.
        if (scrolling && keys[index] == was.first) return@SideEffect
        // Some of them may still be on their way: then where it was left holds until they're here, or the reader moves.
        if (left[0].all { it.key in keys }) left[0] = emptyList()
        list.requestScrollToItem(index, -offset)
    }
}

/** Reads the keys of a list's items, in order. */
private class Keys : LazyListScope {
    val keys = mutableListOf<String>()

    override fun item(key: Any?, contentType: Any?, content: @Composable LazyItemScope.() -> Unit) {
        keys.add(key?.toString() ?: "#${keys.size}")
    }

    override fun items(count: Int, key: ((index: Int) -> Any)?, contentType: (index: Int) -> Any?, itemContent: @Composable LazyItemScope.(index: Int) -> Unit) {
        repeat(count) { keys.add(key?.invoke(it)?.toString() ?: "#${keys.size}") }
    }
}
