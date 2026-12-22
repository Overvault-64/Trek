package dev.trek.mobile.model

import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.Section

/**
 * The thread list as the iPhone arranges it by status (docs/MOBILE.md, "Snapshot"): Pinned, Needs
 * you (inbox threads that need the user, or failed), Working, Snoozed, and Recent (the rest of the
 * inbox, then settled, newest first). Sub-agents' threads stay under their parents.
 */
data class ThreadSections(
    val pinned: List<HostThread> = emptyList(),
    val needsYou: List<HostThread> = emptyList(),
    val working: List<HostThread> = emptyList(),
    val snoozed: List<HostThread> = emptyList(),
    val recent: List<HostThread> = emptyList(),
) {
    val isEmpty: Boolean get() = pinned.isEmpty() && needsYou.isEmpty() && working.isEmpty() && snoozed.isEmpty() && recent.isEmpty()

    companion object {
        fun of(threads: List<HostThread>): ThreadSections {
            // One row per key: the list keys its rows by them.
            val listed = threads.filter { it.thread.parent_id == null }.distinctBy { it.key }
            val newest = compareByDescending<HostThread> { it.thread.updated_at }
            // The computer's section, as the iPhone reads it: a pinned thread that asks stays under
            // Pinned, with its ember dot and words, rather than show twice.
            val pinned = listed.filter { it.thread.sectionKind == Section.PINNED }
            val rest = listed - pinned.toSet()
            val snoozed = rest.filter { it.thread.sectionKind == Section.SNOOZED }
            val live = rest - snoozed.toSet()
            val needsYou = live.filter { it.thread.waitsOnYou && it.thread.sectionKind != Section.SETTLED }
            val working = (live - needsYou.toSet()).filter { it.thread.atWork }
            val recent = live - needsYou.toSet() - working.toSet()
            val inboxFirst = compareBy<HostThread> { if (it.thread.sectionKind == Section.SETTLED) 1 else 0 }.then(newest)
            return ThreadSections(
                pinned = pinned.sortedWith(newest),
                needsYou = needsYou.sortedWith(newest),
                working = working.sortedWith(newest),
                snoozed = snoozed.sortedBy { it.thread.snoozed_until ?: Long.MAX_VALUE },
                recent = recent.sortedWith(inboxFirst),
            )
        }
    }
}

/** What a row says about its thread: the reason it needs you in words, or what it's doing. */
object RowStatus {
    /** "Approval", "Question", "Plan", "Failed", "Paused": null for a quiet thread. */
    fun label(t: dev.trek.mobile.proto.ThreadSummary): String? {
        t.needs?.let {
            return when (it.kind) {
                "approval" -> "Approval"
                "question" -> "Question"
                "plan" -> "Plan"
                "failed" -> "Failed"
                "limit" -> "Paused"
                "secret" -> "Secret asked"
                else -> "Needs you"
            }
        }
        return when {
            t.runState == RunState.FAILED -> "Failed"
            // Asks for something the computer hasn't loaded yet (after it restarted): still yours.
            t.runState == RunState.NEEDS_YOU -> "Needs you"
            t.runState == RunState.WORKING -> "Working"
            t.waitsInBackground -> "Waiting"
            else -> null
        }
    }

    /**
     * The line under the title for a thread that needs you: the computer's one-line summary of
     * the request ("Run `cargo test -p auth`"), else what it's doing.
     */
    fun reason(t: dev.trek.mobile.proto.ThreadSummary): String? =
        t.needs?.text?.takeIf { it.isNotBlank() } ?: t.step?.takeIf { t.atWork } ?: t.activity?.takeIf { t.atWork }
}
