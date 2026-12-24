package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AddBots
import dev.trek.mobile.proto.BotAccount
import dev.trek.mobile.proto.BotAction
import dev.trek.mobile.proto.BotAgent
import dev.trek.mobile.proto.BotCheckReply
import dev.trek.mobile.proto.BotPlatform
import dev.trek.mobile.proto.BotRemote
import dev.trek.mobile.proto.BotRole
import dev.trek.mobile.proto.BotRow
import dev.trek.mobile.proto.BotState
import dev.trek.mobile.proto.BotsList
import dev.trek.mobile.proto.CheckBot
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.DoBotAction
import dev.trek.mobile.proto.DoConnectionAction
import dev.trek.mobile.proto.GetBots
import dev.trek.mobile.proto.GetConnectionCatalog
import dev.trek.mobile.proto.GetConnections
import dev.trek.mobile.proto.HireBot
import dev.trek.mobile.proto.IntegrationIcon
import dev.trek.mobile.proto.MuseNote
import dev.trek.mobile.proto.MuseProject
import dev.trek.mobile.proto.MuseRow
import dev.trek.mobile.proto.MuseState
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/**
 * The demo computer's bots: a few in every state, and answers to adding, pausing and removing, as
 * a real one gives them. Nothing typed for a key is kept: the demo only checks that something was.
 */
class DemoIntegrations(private val now: Long) {
    private var counter = 0
    private fun nextId() = ++counter
    private var allowAsks = 0
    val connections = DemoConnections()

    private val bots = mutableListOf(
        BotRow("bot-routine", "Morning brief", "grok-bot", state = BotState.connected, words = "Finished", on = true,
            answer = "Three things today. **This is plain text**, including <script> and https://example.com."),
        BotRow("bot-lead", "Lead", "trek", "Plans the week", BotState.connected, "Next run: weekdays 08:30", on = true, can_pause = true),
        BotRow("bot-tg", "Trek on Telegram", "telegram", "@trek_home_bot", BotState.needs_you, "A message waits for you", on = true, can_pause = true),
        BotRow("bot-manus", "Research", "manus", state = BotState.needs_key, words = "Needs its key again", on = true, can_pause = true),
        BotRow("bot-scout", "Scout", "trek", "Watches the issue tracker", BotState.paused, "Paused", on = false, can_pause = true),
    )

    private var muse = MuseRow(
        id = "bot-muse", name = "Muse", state = MuseState.connected, words = "Connected", may = "Ask me first",
        projects = listOf(MuseProject("trek"), MuseProject("website")),
        activity = listOf(
            MuseNote(now - 4 * 60_000, "List what needs you: allowed"),
            MuseNote(now - 3 * 3_600_000, "Start a thread “Fix the footer links”: you allowed it"),
            MuseNote(now - 26 * 3_600_000, "Start a thread “Rename the repo”: you said no"),
        ),
    )

    private val platforms = listOf(
        BotPlatform("grok-bot", "Grok Bot", "A routine with replies on."),
        BotPlatform("trek", "Trek", "A bot of Trek's own, on the agents on this Mac."),
        BotPlatform("telegram", "Telegram", "Message your agents from Telegram.", credential = "Bot token", credential_page = "https://t.me/BotFather"),
        BotPlatform("mausbot", "MausBot", "The MausBot app on this Mac.", signs_in = true),
        BotPlatform("manus", "Manus", "Your Manus agents.", credential = "API key", credential_page = "https://manus.im"),
        BotPlatform("api", "An API", "Any OpenAI-compatible API.", credential = "API key", credential_optional = true, endpoint = "Address", picks_model = true),
    )

    private val roles = listOf(
        BotRole("lead", "Lead", "Plans the work and hands it out", "Lead", 1, "Keep a plan for the week and say each morning what's next."),
        BotRole("writer", "Writer", "Drafts posts, notes and replies", "Writer", 2, "Draft in my voice: short sentences, no jargon."),
        BotRole("study", "Study partner", "Quizzes you and keeps your notes", "Study partner", 3),
        BotRole("own", "Your own", "Start from nothing", "", 4),
    )

    fun botsList() = BotsList(
        bots.toList(), platforms, roles, listOf(BotAgent("claude", "Claude Code"), BotAgent("codex", "Codex")),
        museJson = wireJson.encodeToJsonElement(muse),
    )

    /** The answer to a message about bots, or null for any other. */
    fun answer(m: ClientMessage): ServerMessage? = when (m) {
        is GetBots -> reply("bots", botsList())
        is DoBotAction -> {
            act(m.action)
            reply("bots", botsList())
        }
        is CheckBot -> reply("bot_check", check(m))
        is AddBots -> {
            val names = if (m.remoteIds.isEmpty()) listOf(m.name) else m.remoteIds.map { mapOf("maus-main" to "MausBot", "tg-1" to "Trek demo bot")[it] ?: it }
            val platform = when (m.remoteIds.firstOrNull()) { "maus-main" -> "mausbot"; "tg-1" -> "telegram"; else -> "api" }
            names.forEach { bots += BotRow("bot-${nextId()}", it, platform, state = BotState.connected, words = "Connected", on = true, can_pause = true) }
            reply("bots", botsList())
        }
        is HireBot -> {
            val h = m.hire
            bots.add(0, BotRow("bot-${nextId()}", h.name, "trek", h.role.ifEmpty { null }, BotState.connected,
                if (h.schedule.isEmpty()) "Ready" else "Next run: ${h.schedule}", on = true, can_pause = true))
            reply("bots", botsList())
        }
        is GetConnections, is GetConnectionCatalog, is DoConnectionAction -> connections.answer(m)
        is IntegrationIcon -> m.project?.let { DemoIcons.of(it)?.let { ServerMessage.Reply("icon", null, it) } } ?: throw RequestFailed("No icon for that", "not_found")
        else -> null
    }

    private fun act(a: BotAction) = when (a) {
        is BotAction.Pause -> set(a.botId) { it.copy(on = false, state = BotState.paused, words = "Paused") }
        is BotAction.Resume -> set(a.botId) { it.copy(on = true, state = BotState.connected, words = "Connected") }
        is BotAction.TakeOver -> set(a.botId) { it.copy(state = BotState.connected, words = "Connected") }
        is BotAction.Remove -> { bots.removeAll { it.id == a.botId }; Unit }
        is BotAction.TurnOff -> muse = MuseRow(muse.id, muse.name, state = MuseState.off, words = "Off", activity = muse.activity)
        is BotAction.SetKey -> {
            if (a.secret.isBlank()) throw RequestFailed("Type its key first", "bad_request")
            set(a.botId) { it.copy(state = BotState.connected, words = "Connected", detail = null) }
        }
    }

    private fun check(m: CheckBot): BotCheckReply {
        val waiting = m.checkId
        if (waiting != null && m.platform.isNullOrEmpty()) {
            // MausBot's Allow: pressed on the second ask.
            if (++allowAsks < 2) return BotCheckReply(waiting, code = "4821")
            return BotCheckReply(waiting, account = BotAccount("MausBot on this Mac", listOf(BotRemote("maus-main", "MausBot", "Local"))))
        }
        val id = "demo-check-${nextId()}"
        return when (m.platform) {
            "mausbot" -> { allowAsks = 0; BotCheckReply(id, code = "4821") }
            "telegram" -> if (m.secret?.contains(":") != true) BotCheckReply(id, error = "Telegram didn't know that token. Copy it again from BotFather.")
                else BotCheckReply(id, account = BotAccount("@trek_demo_bot", listOf(BotRemote("tg-1", "Trek demo bot", "@trek_demo_bot"))))
            else -> if (m.secret.isNullOrBlank()) BotCheckReply(id, error = "Type its key first.")
                else BotCheckReply(id, account = BotAccount("Your account", emptyList(), models = listOf("claude-sonnet-5-5", "claude-opus-5-5")))
        }
    }

    private fun set(id: String, change: (BotRow) -> BotRow) {
        val i = bots.indexOfFirst { it.id == id }
        if (i >= 0) bots[i] = change(bots[i])
    }

    private inline fun <reified T> reply(type: String, value: T) = ServerMessage.Reply(type, null, wireJson.encodeToJsonElement(value).jsonObject)
}
