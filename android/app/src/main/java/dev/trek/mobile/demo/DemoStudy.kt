package dev.trek.mobile.demo

import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ThreadSummary

/**
 * The demo's study sessions, as the iPhone's demo has them: two past ones, and the tutor's turns in
 * one started here. The question cards are the computer's own pages (resources/study, the same as
 * the iPhone's StudyDemo.swift).
 */
internal class DemoStudy(private val data: DemoData) {
    /** The tutor's next turn, by session. */
    private val steps = mutableMapOf<String, Int>()

    init {
        val m = 60_000L
        past("t-study-ratios", "Learn · Ratios and rates", "claude-code", "claude-opus-5-5", data.now - 5 * 60 * m,
            "Ratios and rates, for my maths exam on Friday", card("first"), 6, next = 1)
        past("t-study-verbs", "Quiz · French irregular verbs", "codex", "gpt-6-astra", data.now - 2 * 24 * 60 * m,
            "French irregular verbs: être, avoir, aller, faire",
            "Ten questions on the four verbs, present and passé composé. Answer on each card.", 4, next = 2)
    }

    private fun past(id: String, title: String, agent: String, model: String, at: Long, asked: String, answer: String, took: Int, next: Int) {
        steps[id] = next
        if (data.threads.any { it.id == id }) return
        data.threads += ThreadSummary(
            id = id, title = title, agent = data.agentRef(agent), model = model, model_label = data.modelLabel(agent, model),
            run_state = "idle", section = "settled", updated_at = at,
        )
        data.items[id] = listOf(data.user(asked, at), data.assistant(answer), data.turnEnd(took, at))
            .map { it.copy(seq = data.nextSeq()) }.toMutableList()
    }

    /** A session in no project, titled as the computer titles one ("Learn · Ratios"). */
    fun start(id: String, m: ClientMessage.NewThread, now: Long): ThreadSummary {
        val agent = data.agents.firstOrNull { it.key == m.agent } ?: data.agents[0]
        val model = m.model ?: agent.default_model
        val kind = m.study.orEmpty().replaceFirstChar { it.uppercase() }
        val topic = m.text.split(Regex("\\s+")).filter { it.isNotEmpty() }.take(5).joinToString(" ").ifEmpty { "Study" }
        steps[id] = 0
        return ThreadSummary(
            id = id, title = "$kind · $topic", agent = data.agentRef(agent.key), model = model, model_label = data.modelLabel(agent.key, model),
            run_state = "working", section = "working", activity = "Thinking", working_since = now, updated_at = now,
        )
    }

    /** What the tutor says next in `id`: the first card, the second, then a wrap-up. Null for any other thread. */
    fun reply(id: String): String? {
        val step = steps[id] ?: return null
        steps[id] = step + 1
        return when (step) {
            0 -> card("first")
            1 -> card("second")
            else -> "Good: that's the idea the next two steps build on. We'll pick up with unit rates next time."
        }
    }

    companion object {
        fun card(name: String): String =
            DemoStudy::class.java.getResourceAsStream("/study/$name.md")!!.use { it.readBytes().decodeToString() }
    }
}
