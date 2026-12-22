package dev.trek.mobile.demo

import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.CommandInfo
import dev.trek.mobile.proto.PendingSwitch
import dev.trek.mobile.proto.SwitchPreview
import dev.trek.mobile.proto.ThreadSummary

/**
 * What the demo computer's composer answers besides messages, as the iPhone demo's: the `/`
 * commands, a side chat's quick answer, and a move to another agent held for the next message on
 * `t-release` while [held] is on.
 */
object DemoComposer {
    /** A switch to Claude Code waits on `t-release`'s next message (the iPhone's `-TrekDemoSwitch YES`). */
    @Volatile var held: Boolean = false

    const val SWITCH_THREAD = "t-release"

    /** The thread whose side chat is there already. */
    const val SIDE_PARENT = "t-tailscale"
    const val SIDE_THREAD = "t-tailscale-side"

    fun commands(): List<CommandInfo> {
        fun c(name: String, description: String, kind: String = "command", trek: Boolean = true) = CommandInfo(name, description, kind, trek)
        return listOf(
            c("new", "Start a new thread in this project"),
            c("usage", "Show plan usage and reset times"),
            c("context", "Show how much of the context window is used"),
            c("cost", "Show this session's estimated cost"),
            c("model", "Show the model this thread uses"),
            c("permissions", "Show or change how much the agent asks first"),
            c("permissions supervised", "Ask before every edit and command"),
            c("permissions edits", "Apply file edits; ask before commands"),
            c("permissions auto", "Work on its own; check before risky actions"),
            c("permissions full", "No prompts and no sandbox"),
            c("consult", "Ask other models first: /consult sol high, opus max: your message"),
            c("restate", "Have the agent say back what you asked before it starts"),
            c("compact", "Clear the conversation but keep a summary in context", trek = false),
            c("review", "Review a pull request", trek = false),
            c("frontend-design", "Create distinctive, production-grade frontend interfaces", "skill", trek = false),
            c("code-reviewer", "Reviews code for bugs, style and missed edge cases", "agent", trek = false),
        )
    }

    fun switch(t: ThreadSummary) = PendingSwitch(
        AgentRef("claude-code", "Claude Code", "claude-code"), "claude-opus-5-5", "Claude Opus 5.5", "high",
        to = "Claude Code", from = t.agent.name,
    )

    fun preview(t: ThreadSummary, p: PendingSwitch) = SwitchPreview(
        t.id,
        """
        You're picking up a conversation from ${p.from}. The user moved it to you: carry on from here.

        What they asked: “${t.title}”. ${p.from} read the code around it and made the first changes; ${t.additions ?: 0} lines added and ${t.deletions ?: 0} removed so far, not committed yet.

        Where it was: the last turn ended with the change in place and its tests passing. Nothing waits on an answer.

        The full transcript is on the Mac if you need what was left out: search it rather than guess.
        """.trimIndent(),
        3_100, 24_000, "Left out: 6 tool outputs and 2 long answers.",
    )

    /** A side chat's answer: short, as a quick question's is. */
    const val ASIDE = "Short answer: it only removes worktrees whose branch is merged **and** whose thread is archived, so nothing in flight is touched.\n\n" +
        "- The check is `is_stale()` in `src/worktrees.rs`\n- It runs once a day, at launch\n\n" +
        "Ask again here whenever. The thread beside this one hasn't heard any of it."
}
