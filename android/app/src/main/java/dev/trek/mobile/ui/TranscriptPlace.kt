package dev.trek.mobile.ui

import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow

/** One row of a transcript list: its key, and the transcript items it shows, in order. */
data class TranscriptRow(val key: String, val items: List<String>)

/**
 * Where the reader is in a transcript, and keeping them there.
 *
 * Only a reader at the latest is kept at the latest: as lines stream in, items arrive, a request
 * comes up, the keyboard opens or the message box grows. Everyone else keeps their place whatever
 * arrives, a reconnect or a whole page sent again included. If the thread was rewritten and their
 * row is gone, they stay at the nearest row still there. A thread opens at the latest; the jump
 * button goes back there and follows again.
 *
 * The place is kept by transcript item, not by row: a run of steps can gain or lose items, and
 * its row key with them, and the reader stays with what they were reading.
 */
@Stable
class TranscriptPlace internal constructor(following: Boolean, item: String?, row: String?, offset: Int) {
    /** At the latest, and kept there. */
    var following by mutableStateOf(following)
        private set

    /** The list is up and placed: the jump button and following start from here. */
    var ready by mutableStateOf(false)
        internal set

    // The reader's top row when they last stopped: the item it starts with, its key, how far down it stood.
    internal var item: String? = item
    internal var row: String? = row
    internal var offset: Int = offset

    // A scroll of ours (not the reader's) is under way.
    internal var auto = false
    // The reader touched the list since it last stopped.
    internal var touched = false

    internal var rows: List<TranscriptRow> = emptyList()
    internal var lead: Int = 0
    internal var last: () -> Int = { -1 }
    internal lateinit var list: LazyListState

    /** Runs a scroll of the app's own: it never counts as the reader moving. */
    suspend fun <T> moving(block: suspend () -> T): T {
        auto = true
        try { return block() } finally { auto = false }
    }

    /** To the latest, without changing whether the reader follows. */
    internal suspend fun toLatest() {
        val n = last()
        if (n >= 0) moving { list.scrollToItem(n, 1_000_000) }
    }

    /** The jump button: to the latest, following again. */
    suspend fun jump() {
        following = true
        toLatest()
    }

    /** Called by the reader's own act (sending a message): follows only if already at the latest. */
    suspend fun sent() {
        if (following) toLatest()
    }

    /** Notes the reader's top row as their place. */
    internal fun note() {
        val byKey = rows.associateBy { it.key }
        val top = list.layoutInfo.visibleItemsInfo.firstOrNull { byKey.containsKey(it.key) } ?: return
        val r = byKey.getValue(top.key as String)
        item = r.items.firstOrNull() ?: return
        row = r.key
        offset = top.offset
    }

    /** The reader stopped scrolling: at the latest they follow; anywhere else that's their place. */
    internal fun settled() {
        following = !list.canScrollForward
        if (!following) note()
    }

    /** Puts the reader's row back where it stood: [target] is the row to show. */
    internal suspend fun restore(target: TranscriptRow) {
        val index = rows.indexOfFirst { it.key == target.key }.takeIf { it >= 0 } ?: return
        moving {
            list.scrollToItem(index + lead)
            val now = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == target.key }?.offset
            if (now != null && now != offset) list.scrollBy((now - offset).toFloat())
        }
        row = target.key
        item = target.items.firstOrNull()
    }

    companion object {
        internal val Saver = listSaver<TranscriptPlace, Any?>(
            save = { listOf(it.following, it.item, it.row, it.offset) },
            restore = { TranscriptPlace(it[0] as Boolean, it[1] as String?, it[2] as String?, it[3] as Int) },
        )

        /**
         * The row to stay at once [rows] replaced [before] (rows in order, as item ids): the row
         * holding [item] if it's still there, else the nearest row still there, the earlier side
         * first, else the first row.
         */
        fun nearest(item: String, before: List<String>, rows: List<TranscriptRow>): TranscriptRow? {
            rows.firstOrNull { item in it.items }?.let { return it }
            val i = before.indexOf(item)
            if (i >= 0) {
                val held = HashMap<String, TranscriptRow>()
                for (r in rows) for (id in r.items) held[id] = r
                for (d in 1..before.size) {
                    before.getOrNull(i - d)?.let { held[it] }?.let { return it }
                    before.getOrNull(i + d)?.let { held[it] }?.let { return it }
                }
            }
            return rows.firstOrNull()
        }
    }
}

/**
 * The reader's place in [list], kept by the rule on [TranscriptPlace]. [rows] are the list's rows in
 * order, after [lead] items of its own (the "Earlier messages" line); [last] is the list's last index
 * as it is about to be (it may count items not laid out yet). [loaded]: the transcript is in.
 */
@Composable
fun rememberTranscriptPlace(
    key: String,
    list: LazyListState,
    loaded: Boolean,
    rows: List<TranscriptRow>,
    lead: Int,
    last: () -> Int,
): TranscriptPlace {
    val place = rememberSaveable(key, saver = TranscriptPlace.Saver) { TranscriptPlace(true, null, null, 0) }
    place.list = list
    place.lead = lead
    place.last = last
    val before = place.rows
    place.rows = rows

    // The reader's own touch.
    LaunchedEffect(place, list) {
        list.interactionSource.interactions.collect { if (it is DragInteraction.Start) place.touched = true }
    }
    // Opening: at the latest, or where the reader was before the screen was made again.
    LaunchedEffect(place, loaded) {
        if (!loaded || place.ready) return@LaunchedEffect
        val item = place.item
        if (place.following || item == null) place.toLatest()
        else TranscriptPlace.nearest(item, emptyList(), place.rows)?.let { place.restore(it) }
        place.ready = true
    }
    // The rows changed under a reader who isn't following: stay with their item, or the nearest row.
    LaunchedEffect(place, rows) {
        if (!place.ready || place.following) return@LaunchedEffect
        val item = place.item ?: return@LaunchedEffect
        val target = TranscriptPlace.nearest(item, before.flatMap { it.items }, rows) ?: return@LaunchedEffect
        // Still under the same key: the list kept it in place by itself.
        if (target.key != place.row) place.restore(target)
    }
    // Following: whatever grows the list or shrinks the view, the latest stays in view. A scroll
    // of the reader's own decides, when it stops, whether they follow.
    LaunchedEffect(place, list) {
        snapshotFlow { Triple(list.isScrollInProgress, list.canScrollForward, list.layoutInfo.viewportSize) }
            .collect { (scrolling, more, _) ->
                when {
                    scrolling -> if (!place.auto) place.touched = true
                    place.touched -> { place.touched = false; if (place.ready) place.settled() }
                    place.ready && place.following && more -> place.toLatest()
                }
            }
    }
    return place
}
