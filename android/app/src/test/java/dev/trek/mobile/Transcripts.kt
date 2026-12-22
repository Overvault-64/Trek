package dev.trek.mobile

import dev.trek.mobile.proto.Item

/**
 * Made-up transcripts as a computer holds them: ids are positions (`i<n>`), as Trek's are, so a
 * transcript that loses rows hands their ids to the rows after them.
 */
object Transcripts {
    /**
     * [turns] finished turns (a question, a thought, a command, an answer, the turn's end). The
     * last turn is still at work with [emptyThoughts] empty thoughts, unless [ended]: then it has
     * ended and the computer dropped all but one, as it does at a turn's end. The last turn runs
     * [lastTools] commands after its thoughts.
     */
    fun of(turns: Int, emptyThoughts: Int = 3, ended: Boolean = false, lastTools: Int = 1): List<Item> {
        val out = mutableListOf<Item>()
        fun add(kind: String, at: Long, text: String? = null, call: String? = null, streaming: Boolean? = null) =
            out.add(Item(id = "", kind = kind, at = at, text = text, call_id = call, streaming = streaming, tool = if (kind == "tool") "command" else null, status = if (kind == "tool") "done" else null))
        for (t in 0 until turns) {
            val at = 1_000_000L + t * 100
            val last = t == turns - 1
            add("user", at, "Question $t: what does part $t of the store do?")
            if (last && !ended) repeat(emptyThoughts) { add("reasoning", at + 1 + it, "") }
            else if (last) add("reasoning", at + 1, "")
            else add("reasoning", at + 1, "Thinking about part $t")
            repeat(if (last) lastTools else 1) { add("tool", at + 10, call = "call-$t-$it") }
            add("assistant", at + 20, "Answer $t: part $t keeps the items in order and replaces one in place.", streaming = if (last && !ended) true else null)
            if (!last || ended) add("turn_end", at + 30)
        }
        return out.mapIndexed { i, item -> item.copy(id = "i$i", seq = i + 1L) }
    }

    /** The last [n] items, as a page sent whole holds them. */
    fun last(items: List<Item>, n: Int) = items.takeLast(n)

    /** The items before [id], at most [limit], as `transcript_before` answers. */
    fun before(items: List<Item>, id: String, limit: Int): List<Item> {
        val at = items.indexOfFirst { it.id == id }
        return items.subList(maxOf(0, at - limit), at)
    }
}
