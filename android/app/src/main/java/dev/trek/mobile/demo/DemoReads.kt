package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Bar
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.Chart
import dev.trek.mobile.proto.Limit
import dev.trek.mobile.proto.Note
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NoteSummary
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.proto.ReviewRow
import dev.trek.mobile.proto.SearchHit
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.Tick
import dev.trek.mobile.proto.Totals
import dev.trek.mobile.proto.UsageReply
import dev.trek.mobile.proto.UseRow
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/** The demo computer's Usage card, Basecamp, notes and search: made up, and kept on the phone. */
internal class DemoReads(private val data: DemoData) {
    private val notes = mutableListOf(
        Note("n-1", "Release checklist", "Release checklist\n- Bump the version\n- Run the full check\n- Write the notes for users", data.now - 40 * 60_000),
        Note("n-2", "Ideas for onboarding", "Ideas for onboarding\nShow the demo first, then pairing. Fewer words on the welcome screen.", data.now - 5 * 3_600_000),
        Note("n-3", "Rate limiter", "Rate limiter\nToken bucket per key. 429 with Retry-After.", data.now - 2 * 86_400_000),
    )
    private var made = 0

    inline fun <reified T> reply(type: String, value: T): ServerMessage.Reply {
        val o = wireJson.encodeToJsonElement(value).jsonObject
        return ServerMessage.Reply(type, null, JsonObject(o + ("type" to JsonPrimitive(type))))
    }

    fun usage(): ServerMessage.Reply = reply(
        "usage",
        UsageReply(
            listOf(
                Provider(
                    AgentRef("claude-code", "Claude Code", "claude-code"), "Claude Max",
                    listOf(
                        Limit("5-hour limit", 42.0, data.now + 2 * 3_600_000, "5h"),
                        Limit("Weekly · Opus", 64.0, data.now + 4 * 86_400_000, "7d"),
                    ),
                ),
                Provider(
                    AgentRef("codex", "Codex", "codex"), "ChatGPT Pro",
                    listOf(
                        Limit("5-hour limit", 18.0, data.now + 3 * 3_600_000, "5h"),
                        Limit("Weekly", 37.0, data.now + 6 * 86_400_000, "7d"),
                    ),
                ),
            ),
            picked = false,
        ),
    )

    /** Titles first, then what the user and the agent wrote, a few words either side of the match. */
    fun search(query: String): ServerMessage.Reply {
        val q = query.trim()
        val (titled, rest) = data.threads.partition { it.title.contains(q, true) }
        val said = rest.mapNotNull { t ->
            val text = data.items[t.id].orEmpty()
                .firstNotNullOfOrNull { i -> i.text?.takeIf { (i.kind == "user" || i.kind == "assistant") && it.contains(q, true) } } ?: return@mapNotNull null
            val at = text.indexOf(q, ignoreCase = true)
            val from = (at - 40).coerceAtLeast(0)
            val to = (at + q.length + 60).coerceAtMost(text.length)
            val lead = (if (from > 0) "…" else "") + text.substring(from, at)
            val snippet = (lead + text.substring(at, to) + if (to < text.length) "…" else "").replace('\n', ' ')
            // Ranges count characters, not UTF-16 units.
            val start = lead.codePointCount(0, lead.length)
            SearchHit(t, snippet, listOf(listOf(start, start + q.codePointCount(0, q.length))))
        }
        return reply("search_results", SearchReply(q, (titled.map { SearchHit(it) } + said).take(50)))
    }

    fun basecamp(range: String): ServerMessage.Reply {
        val scale = when (range) { "week" -> 5; "all" -> 31; else -> 1 }
        val review = data.threads.filter { it.parent_id == null && (it.needs != null || it.unseen) }.map { t ->
            val label = when (t.needs?.kind) {
                "approval" -> "Approval"
                "question" -> "Question"
                "plan" -> "Plan to review"
                "failed" -> "Failed"
                null -> null
                else -> "Needs you"
            }
            ReviewRow(
                t.id, t.title, if (t.needs?.kind == "failed") "failed" else if (t.needs != null) "needs_you" else "done", label,
                t.agent, t.project, t.additions, t.deletions, t.updated_at, t.unseen, needs_you = t.needs != null,
            )
        }
        val bars = when (range) {
            "week" -> listOf("Mon" to 14, "Tue" to 22, "Wed" to 9, "Thu" to 31, "Fri" to 18, "Sat" to 3, "Sun" to 7).map { (l, n) -> Bar(l, n, "$l · $n turns") }
            "all" -> (1..12).map { w -> Bar("Week $w", 20 + (w * 37 % 60), "Week $w") }
            else -> (0 until 24).map { h -> val n = listOf(0, 0, 0, 0, 0, 0, 0, 1, 3, 5, 4, 2, 1, 4, 6, 3, 2, 1, 0, 2, 3, 0, 0, 0)[h]; Bar("$h:00", n, "$h:00 · $n turns") }
        }
        val ticks = when (range) {
            "week" -> bars.indices.map { Tick(it, bars[it].label) }
            "all" -> listOf(Tick(0, "Oct"), Tick(4, "Nov"), Tick(8, "Dec"))
            else -> listOf(Tick(0, "12 AM"), Tick(6, "6 AM"), Tick(12, "Noon"), Tick(18, "6 PM"))
        }
        val step = when (range) { "week" -> "day"; "all" -> "week"; else -> "hour" }
        val turns = bars.sumOf { it.turns }
        fun p(id: String) = data.ref(id)
        val claude = AgentRef("claude-code", "Claude Code", "claude-code")
        val codex = AgentRef("codex", "Codex", "codex")
        return reply(
            "basecamp",
            BasecampReply(
                range = range, greeting = "Good evening", title = "Today's trek", review = review,
                totals = Totals(6 * scale, turns, "${182 * scale}K", "$${"%.2f".format(1.28 * scale)}", 1, if (scale == 1) "1h 2m" else "${scale}h 40m"),
                chart = Chart(step, bars, ticks, "$turns turns"),
                projects = listOf(
                    UseRow("trek", p("p-trek"), null, 3 * scale, 16 * scale, "${150 * scale}K", "$${"%.2f".format(1.02 * scale)}", 1),
                    UseRow("trek-api", p("p-api"), null, 2 * scale, 7 * scale, "${24 * scale}K", "$${"%.2f".format(0.18 * scale)}", 0),
                    UseRow("No project", null, null, 1 * scale, 4 * scale, "${8 * scale}K", "—", 0),
                ),
                models = listOf(
                    UseRow("Opus 5.5", null, claude, 4 * scale, 20 * scale, "${140 * scale}K", "$${"%.2f".format(1.0 * scale)}", 1),
                    UseRow("GPT-6 Astra", null, codex, 2 * scale, 7 * scale, "${42 * scale}K", "$${"%.2f".format(0.28 * scale)}", 0),
                ),
            ),
        )
    }

    fun notes(): ServerMessage.Reply =
        reply("notes", NotesReply(notes.sortedByDescending { it.modified }.map { NoteSummary(it.id, it.title, preview(it.body), it.modified) }))

    fun note(id: String): ServerMessage.Reply = reply("note", NoteReply(find(id)))

    fun create(body: String): ServerMessage.Reply {
        val n = Note("n-new-${++made}", titleOf(body), body, System.currentTimeMillis())
        notes.add(n)
        return reply("note", NoteReply(n))
    }

    fun save(id: String, body: String, modified: Long?): ServerMessage.Reply {
        val n = find(id)
        if (modified != null && modified != n.modified) {
            throw RequestFailed("This note changed on ${DemoHost.NAME} since you opened it. Open it again to see the change.", "conflict")
        }
        val saved = n.copy(title = titleOf(body), body = body, modified = if (body == n.body) n.modified else System.currentTimeMillis())
        notes[notes.indexOf(n)] = saved
        return reply("note", NoteReply(saved))
    }

    fun delete(id: String) {
        notes.remove(find(id))
    }

    private fun find(id: String) = notes.firstOrNull { it.id == id } ?: throw RequestFailed("No such note", "not_found")

    private fun titleOf(body: String) = body.lineSequence().map { it.trim().trimStart('#', ' ') }.firstOrNull { it.isNotEmpty() }.orEmpty()

    private fun preview(body: String) = body.lineSequence().drop(1).joinToString(" ") { it.trim().trimStart('-', ' ') }.trim().take(120)
}
