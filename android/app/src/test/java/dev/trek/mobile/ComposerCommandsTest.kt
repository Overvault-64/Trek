package dev.trek.mobile

import dev.trek.mobile.model.CommandRules
import dev.trek.mobile.model.SideChatPhase
import dev.trek.mobile.model.SideCommand
import dev.trek.mobile.model.SwitchWords
import dev.trek.mobile.proto.AskSwitchPreview
import dev.trek.mobile.proto.CommandInfo
import dev.trek.mobile.proto.CommandsReply
import dev.trek.mobile.proto.ListCommands
import dev.trek.mobile.proto.OpenSideChat
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SideChatReply
import dev.trek.mobile.proto.StayOnAgent
import dev.trek.mobile.proto.SwitchPreview
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ComposerCommandsTest {
    private fun obj(s: String): JsonObject = wireJson.parseToJsonElement(s).jsonObject

    private val listed = listOf(
        CommandInfo("new", "Start a new thread in this project", trek = true),
        CommandInfo("permissions", "Show or change how much the agent asks first", trek = true),
        CommandInfo("permissions full", "No prompts and no sandbox", trek = true),
        CommandInfo("compact", "Clear the conversation but keep a summary in context"),
        CommandInfo("code-reviewer", "Reviews code for bugs", "agent"),
    )

    @Test fun theQueryIsWhatFollowsALeadingSlashOnOneLine() {
        assertEquals("", CommandRules.query("/"))
        assertEquals("perm", CommandRules.query("/perm"))
        assertNull(CommandRules.query("perm"))
        assertNull(CommandRules.query("/perm\nmore"))
    }

    @Test fun namesStartingWithItComeFirstThenNamesThenDescriptions() {
        assertEquals(listed, CommandRules.matches(listed, ""))
        assertEquals(listOf("compact", "code-reviewer"), CommandRules.matches(listed, "co").map { it.name })
        // In a name, after the ones that start with it.
        assertEquals(listOf("permissions full"), CommandRules.matches(listed, "full").map { it.name })
        // A description only from two letters on.
        assertEquals(listOf("compact"), CommandRules.matches(listed, "summary").map { it.name })
        assertEquals(emptyList<String>(), CommandRules.matches(listed, "y").map { it.name }.filter { it == "compact" })
        // Typed out with its arguments: only longer names that start the same are left.
        assertEquals(listOf("permissions full"), CommandRules.matches(listed, "permissions ").map { it.name })
        assertEquals(emptyList<String>(), CommandRules.matches(listed, "permissions full").map { it.name })
    }

    @Test fun sideIsReadOnlyAsTheCommand() {
        assertEquals("", SideCommand.question("/side"))
        assertEquals("Where is it drawn?", SideCommand.question("  /side  Where is it drawn? "))
        assertEquals("x", SideCommand.question("/SIDE x"))
        assertNull(SideCommand.question("/sidebar"))
        assertNull(SideCommand.question("use /side"))
    }

    @Test fun sideJoinsTreksOwnAfterTheLastOfThem() {
        assertEquals(listOf("new", "permissions", "permissions full", "side", "compact", "code-reviewer"), SideCommand.adding(listed).map { it.name })
        // Not before the computer's list is in, and not twice.
        assertEquals(emptyList<CommandInfo>(), SideCommand.adding(emptyList()))
        val own = listOf(CommandInfo("side", "The computer's own"))
        assertEquals(own, SideCommand.adding(own))
    }

    @Test fun theSheetGoesWhereTheComputerSays() {
        assertEquals(SideChatPhase.Chat("h:s"), SideChatPhase.found(SideChatPhase.Finding, "h:s", fresh = false))
        assertEquals(SideChatPhase.Draft, SideChatPhase.found(SideChatPhase.Finding, null, fresh = false))
        // A new one asked for stays a draft.
        assertEquals(SideChatPhase.Draft, SideChatPhase.found(SideChatPhase.Draft, "h:s", fresh = true))
        assertEquals(SideChatPhase.Unavailable("No"), SideChatPhase.failed(SideChatPhase.Finding, "No"))
        assertEquals(SideChatPhase.Chat("h:s"), SideChatPhase.failed(SideChatPhase.Chat("h:s"), "No"))
    }

    @Test fun theSwitchBarSaysWhatTheNextMessageDoes() {
        assertEquals("Your next message switches to Codex." to "The conversation so far goes with it.", SwitchWords.sentence("Codex", running = false))
        assertEquals("It stops this turn, and the conversation so far goes with it.", SwitchWords.sentence("Codex", running = true).second)
    }

    @Test fun requestsAreShapedAsTheComputerReadsThem() {
        assertEquals("""{"type":"commands","id":"1","thread_id":"t"}""", ListCommands("t").encode("1"))
        assertEquals("""{"type":"side_chat","id":"2","thread_id":"t"}""", OpenSideChat("t").encode("2"))
        assertEquals("""{"type":"side_chat","id":"3","thread_id":"t","text":"Why?"}""", OpenSideChat("t", "Why?").encode("3"))
        assertEquals("""{"type":"switch_preview","id":"4","thread_id":"t"}""", AskSwitchPreview("t").encode("4"))
        val stay = obj(StayOnAgent("t").encode("5"))
        assertEquals("""{"kind":"stay_on_agent"}""", stay["action"].toString())
    }

    @Test fun repliesAndTheRowsSwitchAreRead() {
        val commands = ServerMessage.decode(
            """{"type":"commands","re":"1","thread_id":"t","commands":[{"name":"review","kind":"skill"},{"name":"new","description":"Start","kind":"command","trek":true}]}""",
        ) as ServerMessage.Reply
        val list = commands.read<CommandsReply>().commands
        assertEquals(listOf("review", "new"), list.map { it.name })
        assertTrue(list[1].trek)
        val side = (ServerMessage.decode("""{"type":"side_chat","re":"2","thread_id":"t","side":{"id":"s","title":"Why?"}}""") as ServerMessage.Reply)
            .read<SideChatReply>()
        assertEquals("s", side.side?.id)
        assertNull((ServerMessage.decode("""{"type":"side_chat","re":"3","thread_id":"t"}""") as ServerMessage.Reply).read<SideChatReply>().side)
        val preview = (ServerMessage.decode(
            """{"type":"switch_preview","re":"4","thread_id":"t","text":"a\n\nb","tokens":3100,"budget":24000,"left_out":"Left out: 2"}""",
        ) as ServerMessage.Reply).read<SwitchPreview>()
        assertEquals(3100L, preview.tokens)
        assertEquals("Left out: 2", preview.left_out)
        val row = ServerMessage.decode(
            """{"type":"thread","thread":{"id":"t","pending_switch":{"agent":{"key":"codex","name":"Codex"},"to":"Codex","from":"Claude Code"}}}""",
        ) as ServerMessage.Thread
        assertEquals("Claude Code", row.thread.pending_switch?.from)
    }
}
