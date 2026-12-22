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
    /** Counts rewrites: a page asked for before one belongs to a transcript that no longer is. */
    val generation: Int = 0,
) {
    /**
     * A `transcript` reply: `reset` replaces everything up to its `seq`; otherwise its items continue
     * what's here. Items already held that are newer than the reply (sent after it was made) stay.
     */
    fun transcript(reset: Boolean, items: List<Item>, seq: Long, more: Boolean): ThreadStore {
        var s = if (reset) ThreadStore(generation = generation + 1) else this
        for (i in items) s = s.upsert(i)
        if (reset) for (newer in this.items.filter { it.seq > seq }) s = s.upsert(newer)
        return s.copy(seq = maxOf(seq, s.seq), more = if (reset) more else this.more, loaded = true)
    }

    /**
     * An `item`: a new id is appended, a known one replaced where it stands, unless what's held is
     * newer (a higher `seq`): an older copy never undoes a later change.
     */
    fun upsert(item: Item): ThreadStore {
        val i = items.indexOfFirst { it.id == item.id }
        if (i >= 0 && items[i].seq > item.seq) return this
        val next = if (i >= 0) items.toMutableList().also { it[i] = item } else items + item
        return copy(items = next, seq = maxOf(seq, item.seq))
    }

    /** A page of earlier items: put before what's here, each id once, leaving out ids already held. */
    fun page(earlier: List<Item>, more: Boolean): ThreadStore {
        val held = items.mapTo(HashSet()) { it.id }
        return copy(items = earlier.distinctBy { it.id }.filter { it.id !in held } + items, more = more)
    }

    /**
     * Where the next page of earlier items ends: the first item that stands in order (`i…`, or a
     * turn's changes, `c…`). Requests (`r…`) sit at a page's end and don't count.
     */
    val pageBefore: String? get() = items.firstOrNull { it.id.startsWith("i") || it.id.startsWith("c") }?.id

    /** Requests still waiting for an answer, oldest first: what's pinned over the composer. */
    val pending: List<Item> get() = items.filter { it.isPendingRequest }
}
