package dev.trek.mobile.model

import dev.trek.mobile.proto.ThreadSummary

/**
 * A study session's kind, as the computer's Study screen offers them (`trek_core::study::Kind`):
 * the ones whose tutor asks on question cards the phone can answer. Sent as `new_thread.study`.
 */
enum class StudyKind(val key: String, val label: String, val blurb: String, val placeholder: String) {
    Learn("learn", "Learn", "Finds what you already know and teaches the rest step by step", "What do you want to learn?"),
    Practice("practice", "Practice", "Problems that adapt to your working, with hints when you're stuck", "What do you want to practise?"),
    Quiz("quiz", "Quiz", "A set of questions on a topic, or like a past paper you attach", "What should the quiz cover?"),
    Solve("solve", "Solve", "Work through a problem with checked steps and sources", "What problem do you want to work through?");

    companion object {
        fun of(key: String?): StudyKind? = entries.firstOrNull { it.key == key }
    }
}

/**
 * Study sessions among the threads: a session is a thread in no project titled as the computer
 * titles one ("Learn · Ratios"), for every kind it has, not only the four started here.
 */
object StudySessions {
    const val ABOUT = "A tutor teaches, quizzes and checks your working on cards you answer here."

    private val kinds = listOf("Learn", "Practice", "Quiz", "Solve", "Research", "Read", "Book", "Lesson")

    data class Session(val kind: String, val topic: String)

    /** The session `t` is, or null for any other thread (one in a project, a sub-agent's). */
    fun session(t: ThreadSummary): Session? {
        val project = t.project?.id
        if (t.parent_id != null || !(project.isNullOrEmpty() || project.endsWith(":"))) return null
        val kind = kinds.firstOrNull { t.title.startsWith("$it · ") } ?: return null
        return Session(kind, t.title.drop(kind.length + 3).trim().ifEmpty { kind })
    }

    /** The sessions among `threads`, the latest first. */
    fun of(threads: List<HostThread>): List<HostThread> =
        threads.filter { session(it.thread) != null }.sortedByDescending { it.thread.updated_at }
}
