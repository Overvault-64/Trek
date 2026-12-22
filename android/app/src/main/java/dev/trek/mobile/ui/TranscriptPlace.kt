package dev.trek.mobile.ui

import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.lazy.LazyListLayoutInfo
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
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/**
 * One row of a transcript list: its key, and what its transcript items say, in order
 * (`ThreadStore.mark`: a key that stays when the computer's ids, which are positions, move).
 */
data class TranscriptRow(val key: String, val items: List<String>)

/**
 * Where the reader is in a transcript, and keeping them there.
 *
 * Only a reader at the latest is kept at the latest: as lines stream in, items arrive, a request
 * comes up, the keyboard opens or the message box grows. Everyone else keeps the row they're
 * reading, in the same place on screen, whatever arrives: a page sent whole (a turn ending, a
 * reconnect, coming back from the background), new rows, cards coming and going. The row is found
 * again by what it says, not by its id; if it's gone, the nearest row still there. A thread opens
 * at the latest; the jump button goes back there and follows again. Any scroll that isn't the
 * app's own is the reader's: a finger, TalkBack, a keyboard.
 */
@Stable
class TranscriptPlace internal constructor(following: Boolean, item: String?, row: String?, index: Int, offset: Int) {
    /** At the latest, and kept there. */
    var following by mutableStateOf(following)
        private set

    /** The list is up and placed: the jump button and following start from here. */
    var ready by mutableStateOf(false)
        internal set

    // The reader's top row when they last moved: what its first item says, its key, its index
    // among the rows, and how far down the screen it stood.
    internal var item: String? = item
    internal var row: String? = row
    internal var index: Int = index
    internal var offset: Int = offset

    // A scroll of the app's own is under way.
    internal var auto = false
    // The reader's finger is on the list, or a scroll of theirs is under way.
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

    /** The reader sent a message: it takes them to it only if they were at the latest. */
    suspend fun sent() {
        if (following) toLatest()
    }

    /** Notes the reader's top row as their place. */
    internal fun note(info: LazyListLayoutInfo = list.layoutInfo) {
        val at = rows.withIndex().associateBy { it.value.key }
        val top = info.visibleItemsInfo.firstOrNull { at.containsKey(it.key) } ?: return
        val r = at.getValue(top.key as String)
        item = r.value.items.firstOrNull() ?: return
        row = r.value.key
        index = r.index
        offset = top.offset
    }

    /** The reader moved: at the latest they follow; anywhere else that's their place. */
    internal fun moved() {
        following = !list.canScrollForward
        if (!following) note()
    }

    /** Puts [target] back where the reader's row stood on screen. */
    internal suspend fun restore(target: TranscriptRow) {
        val i = rows.indexOfFirst { it.key == target.key }.takeIf { it >= 0 } ?: return
        moving {
            list.scrollToItem(i + lead)
            // The list lays out again on the next frame: its offset is read from that layout.
            val now = withTimeoutOrNull(1_000) {
                snapshotFlow { list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == target.key }?.offset }
                    .first { it != null }
            }
            if (now != null && now != offset) list.scrollBy((now - offset).toFloat())
        }
        row = target.key
        index = i
        item = target.items.firstOrNull()
    }

    companion object {
        internal val Saver = listSaver<TranscriptPlace, Any?>(
            save = { listOf(it.following, it.item, it.row, it.index, it.offset) },
            restore = { TranscriptPlace(it[0] as Boolean, it[1] as String?, it[2] as String?, it[3] as Int, it[4] as Int) },
        )

        /**
         * The row to stay at, the rows now being [rows]: the one saying [item] (the closest to
         * where it was, [index], if more than one says it); else the row still under the same
         * key [row] (an answer that grew past what was noted); else, by [before] (what the rows
         * said before, in order), the nearest row still there, the earlier side first; else the
         * first row.
         */
        fun nearest(item: String, row: String?, index: Int, before: List<String>, rows: List<TranscriptRow>): TranscriptRow? {
            rows.withIndex().filter { item in it.value.items }.minByOrNull { kotlin.math.abs(it.index - index) }?.let { return it.value }
            row?.let { k -> rows.firstOrNull { it.key == k } }?.let { return it }
            val i = before.indexOf(item)
            if (i >= 0) {
                val held = HashMap<String, TranscriptRow>()
                for (r in rows) for (m in r.items) held.putIfAbsent(m, r)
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
    val place = rememberSaveable(key, saver = TranscriptPlace.Saver) { TranscriptPlace(true, null, null, 0, 0) }
    place.list = list
    place.lead = lead
    place.last = last
    val before = place.rows
    place.rows = rows

    // The reader's finger.
    LaunchedEffect(place, list) {
        list.interactionSource.interactions.collect { if (it is DragInteraction.Start) place.touched = true }
    }
    // Opening: at the latest, or where the reader was before the screen was made again.
    LaunchedEffect(place, loaded) {
        if (!loaded || place.ready) return@LaunchedEffect
        val item = place.item
        if (place.following || item == null) place.toLatest()
        else TranscriptPlace.nearest(item, place.row, place.index, emptyList(), place.rows)?.let { place.restore(it) }
        place.ready = true
    }
    // The rows changed under a reader who isn't following (a page sent whole, rows joining or
    // going): stay with their row, found by what it says.
    LaunchedEffect(place, rows) {
        if (!place.ready || place.following) return@LaunchedEffect
        val item = place.item ?: return@LaunchedEffect
        val target = TranscriptPlace.nearest(item, place.row, place.index, before.flatMap { it.items }, rows) ?: return@LaunchedEffect
        val top = list.layoutInfo.visibleItemsInfo.firstOrNull { v -> rows.any { it.key == v.key } }
        // Already the top row, where it stood: the list kept it in place by itself.
        if (top?.key == target.key && top.offset == place.offset) {
            place.row = target.key
            place.index = rows.indexOf(target)
            return@LaunchedEffect
        }
        place.restore(target)
    }
    // Following: whatever grows the list or shrinks the view, the latest stays in view. A move that
    // isn't the app's own and isn't the list changing under the reader is the reader's: when it
    // stops, it decides whether they follow.
    LaunchedEffect(place, list) {
        var was: Moment? = null
        snapshotFlow {
            val info = list.layoutInfo
            Moment(
                list.isScrollInProgress, list.canScrollForward, info.viewportSize.height, info.totalItemsCount,
                list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset, place.rows,
            )
        }.collect { now ->
            val prior = was
            was = now
            when {
                now.scrolling -> if (!place.auto) place.touched = true
                place.touched -> {
                    place.touched = false
                    if (place.ready) place.moved()
                }
                // Moved with no finger and no scroll seen (an instant scroll: TalkBack, a key),
                // while nothing else changed: the reader's too.
                prior != null && place.ready && !place.auto && now.movedAlone(prior) -> place.moved()
                place.ready && place.following && now.more -> place.toLatest()
            }
        }
    }
    return place
}

/** The list at one moment, for telling the reader's moves from changes under them. */
private data class Moment(
    val scrolling: Boolean,
    val more: Boolean,
    val viewport: Int,
    val count: Int,
    val first: Int,
    val firstOffset: Int,
    val rows: List<TranscriptRow>,
) {
    fun movedAlone(prior: Moment) =
        (first != prior.first || firstOffset != prior.firstOffset) &&
            viewport == prior.viewport && count == prior.count && rows === prior.rows
}
