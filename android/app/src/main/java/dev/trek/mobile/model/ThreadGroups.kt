package dev.trek.mobile.model

import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.Section
import dev.trek.mobile.proto.ThreadSummary

/** How the thread list is arranged: by project, as the computer's sidebar is, or by status. */
enum class ThreadGrouping(val label: String) { PROJECT("Project"), STATUS("Status") }

/**
 * One project's threads, ordered as the computer's sidebar orders them: those that want something
 * or are at work first, then the rest, unread first, newest first.
 */
data class ProjectGroup(
    /** "name:" and the project's name, or "" for threads in no project. */
    val id: String,
    val project: ProjectRef?,
    /** The rows that stay out however folded the group is: waiting on the user, working. */
    val active: List<HostThread>,
    /** The rest, unread first. */
    val quiet: List<HostThread>,
) {
    val name: String get() = project?.name ?: "No project"
    val rows: List<HostThread> get() = active + quiet
    /** The computer to ask for the project's icon: one group may hold the same project on several. */
    val iconHost: String? get() = rows.firstOrNull { it.thread.project?.id == project?.id && it.thread.project?.icon == project?.icon }?.hostId
    val needs: Int get() = active.count { it.thread.waitsOnYou }
    val unread: Int get() = quiet.count { it.thread.unseen }
    val count: Int get() = active.size + quiet.size
    val newest: Long get() = rows.maxOfOrNull { it.thread.updated_at } ?: 0
}

/** The thread list's places and their order, as Trek on iPhone has them. */
object ThreadGroups {
    /** Newest first; rows of the same moment keep the computer's order. */
    private val newest = compareByDescending<HostThread> { it.thread.updated_at }

    /** Waiting on the user first, then working, then running in the background, then the rest. */
    val activeOrder: Comparator<HostThread> = compareByDescending<HostThread> { it.thread.waitsOnYou }
        .thenByDescending { it.thread.atWork }
        .thenByDescending { it.thread.runsInBackground }
        .thenByDescending { it.thread.updated_at }

    /**
     * Every thread waiting on the user, newest first: what the hand on the "New thread" pill and
     * the tab's badge count. Pinned ones count too; snoozed ones don't.
     */
    fun waitingOnYou(all: List<HostThread>): List<HostThread> =
        all.filter { it.thread.waitsOnYou && it.thread.sectionKind != Section.SNOOZED }.sortedWith(newest)

    fun workingCount(all: List<HostThread>): Int = all.count { it.thread.atWork }

    /** The inbox and what's working, by project: something waiting first, then at work, unread, newest. */
    fun liveGroups(list: List<HostThread>): List<ProjectGroup> =
        groups(list.filter { it.live }).sortedWith(
            compareByDescending<ProjectGroup> { it.needs > 0 }
                .thenByDescending { it.active.isNotEmpty() }
                .thenByDescending { it.unread > 0 }
                .thenByDescending { it.newest }
                .thenBy(String.CASE_INSENSITIVE_ORDER) { it.name },
        )

    /** The quiet inbox by project: what waits and what's at work have places of their own above it. */
    fun quietGroups(list: List<HostThread>): List<ProjectGroup> = liveGroups(list.filter { !it.thread.isActive })

    /** At work across projects: working, waiting on what it started, running on, cut short. */
    fun active(list: List<HostThread>): List<HostThread> =
        list.filter { it.live && it.thread.isActive && !it.thread.waitsOnYou }.sortedWith(activeOrder)

    /** Settled threads by project, the project settled in most recently first. */
    fun settledGroups(list: List<HostThread>): List<ProjectGroup> =
        groups(list.filter { it.thread.sectionKind == Section.SETTLED }).sortedByDescending { it.newest }

    /**
     * The group a thread is listed under: one for a project's name whichever computers it's on, and
     * one for threads in no project.
     */
    fun groupKey(t: ThreadSummary): String {
        val p = t.project
        return if (p == null || p.isNone) "" else "name:" + p.name.lowercase()
    }

    private val HostThread.live get() = thread.sectionKind == Section.INBOX || thread.sectionKind == Section.WORKING

    private fun groups(list: List<HostThread>): List<ProjectGroup> = list.groupBy { groupKey(it.thread) }.map { (key, rows) ->
        val first = rows.firstNotNullOfOrNull { it.thread.project }
        val (active, quiet) = rows.partition { it.thread.isActive }
        ProjectGroup(
            id = key,
            // The one "No project" keeps the computer's name for it, but not one computer's id.
            project = if (key.isEmpty()) first?.copy(id = "", icon = null) else first,
            active = active.sortedWith(activeOrder),
            quiet = quiet.sortedWith(compareByDescending<HostThread> { it.thread.unseen }.then(newest)),
        )
    }
}

/** The thread list by status: Pinned, Needs you, Working, In the background, Snoozed, Recent. */
data class ThreadSections(
    val pinned: List<HostThread> = emptyList(),
    val needsYou: List<HostThread> = emptyList(),
    val working: List<HostThread> = emptyList(),
    val inBackground: List<HostThread> = emptyList(),
    val snoozed: List<HostThread> = emptyList(),
    val recent: List<HostThread> = emptyList(),
) {
    val isEmpty: Boolean
        get() = pinned.isEmpty() && needsYou.isEmpty() && working.isEmpty() && inBackground.isEmpty() && snoozed.isEmpty() && recent.isEmpty()

    companion object {
        /** What the list shows: one row per key, sub-agents' threads under their parents. */
        fun listed(threads: List<HostThread>): List<HostThread> =
            threads.filter { it.thread.parent_id == null }.distinctBy { it.key }

        fun of(threads: List<HostThread>): ThreadSections {
            val by = listed(threads).groupBy { it.thread.sectionKind }
            fun kind(s: Section) = by[s].orEmpty()
            val inbox = kind(Section.INBOX)
            val settled = kind(Section.SETTLED)
            val newest = compareByDescending<HostThread> { it.thread.updated_at }
            return ThreadSections(
                pinned = kind(Section.PINNED),
                needsYou = inbox.filter { it.thread.waitsOnYou }.sortedWith(newest),
                working = (kind(Section.WORKING) + inbox.filter { it.thread.atWork }).filter { !it.thread.waitsOnYou }
                    .sortedByDescending { it.thread.working_since ?: it.thread.updated_at },
                inBackground = (inbox + settled).filter { it.thread.onlyRunsInBackground }
                    .sortedByDescending { r -> r.thread.backgroundWork.mapNotNull { it.since }.maxOrNull() ?: r.thread.updated_at },
                snoozed = kind(Section.SNOOZED).sortedBy { it.thread.snoozed_until ?: Long.MAX_VALUE },
                recent = (inbox.filter { !it.thread.waitsOnYou && !it.thread.atWork } + settled)
                    .filter { !it.thread.onlyRunsInBackground }.sortedWith(newest),
            )
        }
    }
}

/** A colour by what it means (docs/COLOUR.md): the screens turn it into one. */
enum class Tone { MUTED, WORKING, NEEDS_YOU, FAILED, CAUTION, DONE }

/** How a thread's state shows: what to say, in which colour, and whether it broke (a ring). */
data class StatusLook(val label: String, val tone: Tone, val ring: Boolean = false, val pulses: Boolean = false) {
    companion object {
        fun of(t: ThreadSummary): StatusLook? {
            t.needs?.let { needs ->
                return when (needs.kind) {
                    "question" -> StatusLook("Question", Tone.NEEDS_YOU)
                    "plan" -> StatusLook("Plan", Tone.NEEDS_YOU)
                    "limit" -> StatusLook("Paused", Tone.CAUTION)
                    // A pull request it opened is failing (its turn didn't).
                    "failed" -> StatusLook(if (t.checks != null && t.runState != RunState.FAILED) "CI failed" else "Failed", Tone.FAILED, ring = true)
                    else -> StatusLook("Approval", Tone.NEEDS_YOU)
                }
            }
            return when (t.runState) {
                RunState.WORKING -> StatusLook("Working", Tone.WORKING, pulses = true)
                RunState.NEEDS_YOU -> StatusLook("Needs you", Tone.NEEDS_YOU)
                RunState.FAILED -> StatusLook("Failed", Tone.FAILED, ring = true)
                RunState.IDLE -> if (t.cut_short == null) null else StatusLook("Interrupted", Tone.NEEDS_YOU)
            }
        }
    }
}

/**
 * How a row's thread stands, said once: the mark in its state column and, for a thread with
 * something to say, the words its second line opens with. A quiet thread has no words: one line.
 */
data class RowState(
    val mark: Mark,
    val tone: Tone,
    /** "Approval", "Working", "Running"…; null for a quiet thread. */
    val words: String? = null,
    /** What a screen reader says for a mark with no words beside it ("Unread", "Pinned"). */
    val spoken: String? = null,
) {
    enum class Mark { BEACON, DOT, RING, PIN, SNOOZED, NONE }

    val says: Boolean get() = words != null

    companion object {
        fun of(t: ThreadSummary): RowState {
            if (t.runState == RunState.WORKING && t.needs == null) return RowState(Mark.BEACON, Tone.WORKING, "Working")
            StatusLook.of(t)?.let { return RowState(if (it.ring) Mark.RING else Mark.DOT, it.tone, it.label) }
            return when {
                // Its turn is over, but it waits on what it started.
                t.waitsInBackground -> RowState(Mark.BEACON, Tone.WORKING, "Waiting")
                t.runsInBackground -> RowState(Mark.DOT, Tone.WORKING, "Running")
                t.sectionKind == Section.SNOOZED -> RowState(Mark.SNOOZED, Tone.MUTED, spoken = "Snoozed")
                t.unseen -> RowState(Mark.DOT, Tone.DONE, spoken = "Unread")
                t.sectionKind == Section.PINNED -> RowState(Mark.PIN, Tone.MUTED, spoken = "Pinned")
                else -> RowState(Mark.NONE, Tone.MUTED)
            }
        }
    }
}

/** What a row's second line says after its state. */
object RowWords {
    /** Why it stands so: what it asks or why it failed, what it's doing or runs, when it wakes. */
    fun reason(t: ThreadSummary, now: Long = System.currentTimeMillis()): String? {
        t.needs?.let { return it.text.replace("`", "") }
        val work = t.backgroundWork
        if (RowState.of(t).words == "Running" && work.isNotEmpty()) {
            return oneLine(work.first().title) + if (work.size > 1) " +${work.size - 1}" else ""
        }
        if (t.cut_short != null && t.runState != RunState.WORKING) return "Cut short when Trek closed"
        if (t.runState == RunState.WORKING && !t.activity.isNullOrEmpty()) return t.activity.replace("`", "")
        if (t.sectionKind == Section.SNOOZED) return Clock.until(t.snoozed_until, now)
        return null
    }

    /** Since when its clock runs (ms): the turn's start, or the oldest thing it left running. */
    fun since(t: ThreadSummary): Long? = when (RowState.of(t).words) {
        "Working" -> t.working_since
        "Running" -> t.backgroundWork.mapNotNull { it.since }.minOrNull()
        else -> null
    }

    /** How long ago, or when a snoozed thread wakes ("Sat 9:00 AM"). */
    fun whenShort(t: ThreadSummary, now: Long = System.currentTimeMillis()): String =
        (if (t.sectionKind == Section.SNOOZED) Clock.until(t.snoozed_until, now)?.removePrefix("Until ") else null)
            ?: Clock.short(t.updated_at, now)

    /** A command's first line, its runs of spaces closed up. */
    fun oneLine(title: String): String =
        (title.split("\n").firstOrNull { it.isNotEmpty() } ?: title).split(" ").filter { it.isNotEmpty() }.joinToString(" ")

    /**
     * Each part's width in `available`, from their ideal widths (words, why, where): the words
     * whole, then where, then why in what's left, or none of it under `leastReason`.
     */
    fun widths(available: Int, words: Int, reason: Int, place: Int, leastReason: Int): Triple<Int, Int, Int> {
        val w = minOf(words, available)
        val p = minOf(place, maxOf(0, available - w))
        val left = maxOf(0, available - w - p)
        return Triple(w, if (reason <= left) reason else if (left >= leastReason) left else 0, p)
    }
}
