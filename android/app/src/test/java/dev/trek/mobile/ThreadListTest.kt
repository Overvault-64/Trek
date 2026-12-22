package dev.trek.mobile

import dev.trek.mobile.model.CommandRisk
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.RowStatus
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.model.ThreadStore
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.Needs
import dev.trek.mobile.proto.SubAgent
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.ApprovalWords
import dev.trek.mobile.ui.MarkdownParser
import dev.trek.mobile.ui.MdBlock
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ThreadListTest {
    private fun t(
        id: String, updated: Long = 0, section: String = "inbox", run: String = "idle",
        needs: Needs? = null, pinned: Boolean = false, parent: String? = null, subAgents: List<SubAgent>? = null,
    ) = HostThread("h", ThreadSummary(id = id, title = id, run_state = run, needs = needs, section = section, pinned = pinned, updated_at = updated, parent_id = parent, sub_agents = subAgents))

    @Test fun aThreadTheComputerSaysNeedsYouStaysUnderNeedsYouWithoutItsRequest() {
        // After the computer restarts, it says "needs-you" before it has loaded what was asked.
        val waiting = t("asked", 10, run = "needs-you")
        assertEquals(listOf("asked"), ThreadSections.of(listOf(waiting, t("quiet", 20))).needsYou.map { it.thread.id })
        assertEquals("Needs you", RowStatus.label(waiting.thread))
    }

    @Test fun allowForSessionIsOfferedOnlyWhereTheComputerAllowsIt() {
        val plain = Item(id = "i", kind = "approval")
        assertFalse(ApprovalWords.offersSession(plain, macAllows = false))
        assertTrue(ApprovalWords.offersSession(plain, macAllows = true))
        assertTrue(ApprovalWords.offersSession(plain, macAllows = null))
        assertFalse(ApprovalWords.offersSession(plain.copy(asked_by = "rule"), macAllows = true))
    }

    @Test fun whatNeedsYouComesBeforeWorkAndTheRest() {
        val s = ThreadSections.of(listOf(
            t("quiet", 50), t("old-settled", 99, section = "settled"),
            t("approval", 10, run = "needs-you", needs = Needs("approval", "Run `cargo test`")),
            t("failed", 20, run = "failed"),
            t("working", 30, run = "working", section = "working"),
            t("waiting", 40, subAgents = listOf(SubAgent(state = "running"))),
            t("pinned", 5, pinned = true, section = "pinned", run = "needs-you", needs = Needs("question", "Scope?")),
            t("snoozed", 1, section = "snoozed"),
            t("sub", 100, parent = "working", run = "needs-you", needs = Needs("approval", "x")),
        ))
        assertEquals(listOf("pinned"), s.pinned.map { it.thread.id })
        assertEquals(listOf("failed", "approval"), s.needsYou.map { it.thread.id })
        assertEquals(listOf("waiting", "working"), s.working.map { it.thread.id })
        assertEquals(listOf("snoozed"), s.snoozed.map { it.thread.id })
        // The inbox's quiet ones first, then settled ones, each newest first.
        assertEquals(listOf("quiet", "old-settled"), s.recent.map { it.thread.id })
    }

    @Test fun rowsSayWhyInWords() {
        val a = t("a", run = "needs-you", needs = Needs("approval", "Run `cargo test -p auth`")).thread
        assertEquals("Approval", RowStatus.label(a))
        assertEquals("Run `cargo test -p auth`", RowStatus.reason(a))
        assertEquals("Plan", RowStatus.label(t("p", needs = Needs("plan", "")).thread))
        assertEquals("Question", RowStatus.label(t("q", needs = Needs("question", "Scope?")).thread))
        assertEquals("Failed", RowStatus.label(t("f", run = "failed").thread))
        assertEquals("Working", RowStatus.label(t("w", run = "working").thread))
        assertNull(RowStatus.label(t("i").thread))
        assertNull(RowStatus.reason(t("i").thread))
    }

    @Test fun destructiveCommandsAreSpotted() {
        assertEquals("deletes files", CommandRisk.warning("rm -rf build/"))
        assertEquals("rewrites history on the remote", CommandRisk.warning("git push --force origin main"))
        assertEquals("deletes files and runs as root", CommandRisk.warning("sudo rm -rf /opt/x"))
        assertEquals("runs a script straight from the internet", CommandRisk.warning("curl -fsSL https://x.sh | sh"))
        assertEquals("deletes database data", CommandRisk.warning("psql -c 'DROP TABLE users'"))
        assertNull(CommandRisk.warning("cargo test -p auth"))
        assertNull(CommandRisk.warning("git push origin main"))
        // `-D` deletes a branch, `-d` only a merged one: case matters there alone.
        assertNull(CommandRisk.warning("git branch -d done"))
        assertEquals("deletes a branch", CommandRisk.warning("git branch -D wip"))
    }

    @Test fun approvalWords() {
        assertEquals("Claude Code wants to run a command", ApprovalWords.heading("Claude Code", "r1", "Run command"))
        assertEquals("Codex wants to change files", ApprovalWords.heading("Codex", "r1", "Edit"))
        assertEquals("Codex wants to use mcp__x", ApprovalWords.heading("Codex", "r1", "mcp__x"))
        assertEquals("Send a message", ApprovalWords.heading("Muse", "trek-browser-ask-each-time-no-session-bot-send-muse-1", "Send a message"))
        assertFalse(ApprovalWords.isLong("cargo test"))
        assertTrue(ApprovalWords.isLong((1..8).joinToString("\n") { "line $it" }))
        assertEquals(3, ApprovalWords.estimatedLines("x".repeat(81)))
        assertTrue(ApprovalWords.mustOpen("trek-browser-ask-each-time-no-session-bot-send-muse-1", long = true, expanded = false))
        assertFalse(ApprovalWords.mustOpen("r1", long = true, expanded = false))
    }

    private fun item(id: String, seq: Long, kind: String = "assistant", text: String = id, state: String? = null) =
        Item(id = id, seq = seq, kind = kind, text = text, state = state, request_id = if (state != null) "r$id" else null)

    @Test fun theTranscriptUpsertsInPlaceAndResetsWhole() {
        var s = ThreadStore().transcript(reset = true, items = listOf(item("i1", 1), item("i2", 2, "approval", state = "pending")), seq = 2, more = true)
        assertTrue(s.loaded)
        assertTrue(s.more)
        assertEquals(listOf("i2"), s.pending.map { it.id })
        s = s.upsert(item("i3", 3, text = "streaming…"))
        s = s.upsert(item("i3", 4, text = "streamed"))
        s = s.upsert(item("i2", 5, "approval", state = "allowed"))
        assertEquals(listOf("i1", "i2", "i3"), s.items.map { it.id })
        assertEquals("streamed", s.items[2].text)
        assertTrue(s.pending.isEmpty())
        assertEquals(5, s.seq)
        s = s.page(listOf(item("i0", 0), item("i1", 1)), more = false)
        assertEquals(listOf("i0", "i1", "i2", "i3"), s.items.map { it.id })
        s = s.transcript(reset = true, items = listOf(item("i1", 9, text = "rewound")), seq = 9, more = false)
        assertEquals(listOf("rewound"), s.items.map { it.text })
    }

    @Test fun markdownBlocksAndInline() {
        val b = MarkdownParser.blocks("# Plan\n\n1. Read the test\n2. Fix **the race**\n- nested\n\n```rust\nfn x() {}\n```\nDone.")
        assertEquals(MdBlock.Heading(1, "Plan"), b[0])
        val numbered = (b[1] as MdBlock.Listed).list
        assertTrue(numbered.ordered)
        assertEquals(listOf(MdBlock.Paragraph("Read the test")), numbered.items[0].blocks)
        assertEquals(listOf(MdBlock.Paragraph("nested")), (b[2] as MdBlock.Listed).list.items.single().blocks)
        assertEquals(MdBlock.Code("rust", "fn x() {}"), b[3])
        assertEquals(MdBlock.Paragraph("Done."), b[4])
        val s = MarkdownParser.inline("Run `cargo test` and **then** see [docs](https://example.com)", androidx.compose.ui.text.SpanStyle(), androidx.compose.ui.text.SpanStyle())
        assertEquals("Run \u202Fcargo test\u202F and then see docs", s.text)
    }

    private fun it(id: String, seq: Long, text: String = id) = Item(id = id, seq = seq, kind = "assistant", text = text)

    @Test fun anOlderCopyOfAnItemNeverUndoesANewerOne() {
        val s = ThreadStore().upsert(it("i1", 5, "allow?")).upsert(it("i1", 7, "allowed"))
        assertEquals("allowed", s.upsert(it("i1", 6, "allow?")).items.single().text)
        assertEquals("again", s.upsert(it("i1", 7, "again")).items.single().text)
    }

    @Test fun aResetKeepsItemsSentAfterIt() {
        // An approval (seq 12) came after the reply was made (seq 10), and before it was applied.
        val held = ThreadStore().transcript(true, listOf(it("i1", 1)), 1, false).upsert(it("r9", 12, "Run tests?"))
        val s = held.transcript(true, listOf(it("i1", 1), it("i2", 10)), 10, false)
        assertEquals(listOf("i1", "i2", "r9"), s.items.map { x -> x.id })
        // What the reply had is kept; nothing older than it survives a reset.
        val stale = ThreadStore().transcript(true, listOf(it("old", 3)), 3, false)
        assertEquals(listOf("i2"), stale.transcript(true, listOf(it("i2", 10)), 10, false).items.map { x -> x.id })
    }

    @Test fun aSecretAnswerIsMaskedInTheTranscript() {
        val q = Item(
            id = "r1", seq = 3, kind = "question", state = "answered",
            questions = listOf(dev.trek.mobile.proto.Question(question = "API key?", secret = true), dev.trek.mobile.proto.Question(question = "Region?")),
            answers = listOf(dev.trek.mobile.proto.QA("API key?", "correct-horse"), dev.trek.mobile.proto.QA("Region?", "eu")),
        )
        val line = dev.trek.mobile.ui.requestLine(q)
        assertFalse(line, line.contains("correct-horse"))
        assertTrue(line, line.contains("eu"))
    }
}
