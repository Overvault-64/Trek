package dev.trek.mobile

import dev.trek.mobile.model.AgentIcons
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.UiState
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.IntegrationIcon
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** An agent someone added on a computer shows the icon it has there. */
class AgentIconsTest {
    private fun host(id: String, connected: Boolean = true) =
        HostUi(id, id, if (connected) ConnectionState.Connected("a") else ConnectionState.Searching("Connecting…"), Transport.Plain, "a")

    private fun thread(host: String, agent: AgentRef) = HostThread(host, ThreadSummary("t-${agent.key}", agent = agent))

    @Test fun theComputersAgentsAndThreadsSayWhichHaveIcons() {
        val ui = UiState(
            hosts = listOf(host("a"), host("b")),
            agents = mapOf(
                "a" to listOf(AgentOption("claude-code", "Claude Code"), AgentOption("acp:helper", "Helper", icon = "h1")),
                "b" to listOf(AgentOption("codex", "Codex")),
            ),
            threads = listOf(thread("b", AgentRef("acp:scout", "Scout", icon = "s1")), thread("b", AgentRef("codex", "Codex"))),
        )
        assertEquals(mapOf("acp:helper" to "h1", "acp:scout" to "s1"), AgentIcons.of(ui))
    }

    @Test fun itsIconIsAskedOfAComputerThatHasTheAgent() {
        val helper = AgentOption("acp:helper", "Helper", icon = "h1")
        // Only the second computer has it: asked there, not of the one picked.
        val ui = UiState(
            hosts = listOf(host("a"), host("b")), pickedHost = "a",
            agents = mapOf("a" to listOf(AgentOption("codex")), "b" to listOf(helper)),
        )
        assertEquals("b", AgentIcons.host(ui, "acp:helper", "h1"))
        // Both have it: the picked one; else one that's connected.
        val both = ui.copy(agents = mapOf("a" to listOf(helper), "b" to listOf(helper)))
        assertEquals("a", AgentIcons.host(both, "acp:helper", "h1"))
        assertEquals("b", AgentIcons.host(both.copy(pickedHost = null, hosts = listOf(host("a", connected = false), host("b"))), "acp:helper", "h1"))
        // Through a thread that runs it.
        val byThread = UiState(hosts = listOf(host("a"), host("b")), threads = listOf(thread("b", AgentRef("acp:scout", "Scout", icon = "s1"))))
        assertEquals("b", AgentIcons.host(byThread, "acp:scout", "s1"))
        // Another icon of it than the one listed: a computer that lists the agent at all.
        assertEquals("b", AgentIcons.host(ui, "acp:helper", "older"))
        assertNull(AgentIcons.host(ui, "acp:nobody", "n1"))
    }

    @Test fun theAskNamesTheAgentAndTheListCarriesItsIcon() {
        val o = wireJson.parseToJsonElement(IntegrationIcon(agent = "acp:helper").encode("3")).jsonObject
        assertEquals(setOf("type", "id", "agent"), o.keys)
        assertEquals("\"acp:helper\"", o["agent"].toString())
        val a = wireJson.decodeFromString<AgentOption>("""{"key":"acp:helper","name":"Helper","models":[],"icon":"h1"}""")
        assertEquals("h1", a.icon)
    }
}
