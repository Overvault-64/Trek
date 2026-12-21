package dev.trek.mobile.model

import dev.trek.mobile.proto.Item

/**
 * One thread's transcript as the phone holds it: items in the order the computer sent them, each
 * replaced in place when it changes (text streaming, a tool finishing, a request answered).
 */
data class ThreadStore(
    val items: List<Item> = emptyList(),
    /** The newest seq seen, for `subscribe` with `after_seq`. */
    val seq: Long = 0,
    /** Earlier items exist that weren't sent (`transcript_before` pages them in). */
    val more: Boolean = false,
    val loaded: Boolean = false,
) {
    /** A `transcript` reply: `reset` replaces everything; otherwise its items continue what's here. */
    fun transcript(reset: Boolean, items: List<Item>, seq: Long, more: Boolean): ThreadStore {
        val base = if (reset) ThreadStore() else this
        var s = base
        for (i in items) s = s.upsert(i)
        return s.copy(seq = maxOf(seq, s.seq), more = if (reset) more else this.more, loaded = true)
    }

    /** An `item`: a new id is appended, a known one replaced where it stands. */
    fun upsert(item: Item): ThreadStore {
        val i = items.indexOfFirst { it.id == item.id }
        val next = if (i >= 0) items.toMutableList().also { it[i] = item } else items + item
        return copy(items = next, seq = maxOf(seq, item.seq))
    }

    /** A page of earlier items: put before what's here, leaving out ids already held. */
    fun page(earlier: List<Item>, more: Boolean): ThreadStore {
        val held = items.mapTo(HashSet()) { it.id }
        return copy(items = earlier.filter { it.id !in held } + items, more = more)
    }

    /** Requests still waiting for an answer, oldest first: what's pinned over the composer. */
    val pending: List<Item> get() = items.filter { it.isPendingRequest }
}
