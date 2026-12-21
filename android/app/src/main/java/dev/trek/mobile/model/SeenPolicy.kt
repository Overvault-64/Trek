package dev.trek.mobile.model

/**
 * When the computer is told a thread has been seen (`mark_seen`), as Trek on iPhone does it.
 *
 * The computer counts a thread unread when it changed after it was last seen, and a turn that
 * ends counts as a change unless the thread is on the computer's own screen. Telling it only when
 * a thread opens left a thread being read on the phone unread the moment its turn ended. So it's
 * told again while the thread's screen is the one showing and the app is in front: when its row
 * says unread, when its turn ends, when items come in. At most once every [GAP_MS] for a thread
 * (each one is a write on the computer), with one more at the end of the gap for what happened
 * meanwhile. Never for a thread under another screen, nor while the app is away.
 *
 * A plain value: the model asks it what to do and keeps the timer.
 */
class SeenPolicy {
    sealed interface Verdict {
        /** Tell the computer now. */
        data object Send : Verdict
        /** Told a moment ago: ask again ([due]) after this long. */
        data class Wait(val ms: Long) : Verdict
        /** Nothing to do (nobody is looking, or a wait is already out). */
        data object No : Verdict
    }

    private val sent = HashMap<String, Long>()
    private val waiting = HashSet<String>()

    /** Something happened in `thread` the computer may count as unread. */
    @Synchronized
    fun note(thread: String, showing: Boolean, active: Boolean, now: Long): Verdict {
        if (!showing || !active) return Verdict.No
        val last = sent[thread]
        if (last != null && now - last < GAP_MS) {
            if (!waiting.add(thread)) return Verdict.No
            return Verdict.Wait(GAP_MS - (now - last))
        }
        sent[thread] = now
        return Verdict.Send
    }

    /** The wait for `thread` is over: tell the computer, if it's still being read. */
    @Synchronized
    fun due(thread: String, showing: Boolean, active: Boolean, now: Long): Verdict {
        if (!waiting.remove(thread) || !showing || !active) return Verdict.No
        sent[thread] = now
        return Verdict.Send
    }

    /** The thread is gone: nothing of it is kept. */
    @Synchronized
    fun forget(thread: String) {
        sent.remove(thread)
        waiting.remove(thread)
    }

    companion object {
        const val GAP_MS = 2_000L
    }
}
