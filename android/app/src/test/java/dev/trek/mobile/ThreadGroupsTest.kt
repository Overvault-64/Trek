package dev.trek.mobile

import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.MachineKind
import dev.trek.mobile.model.MachineNames
import dev.trek.mobile.model.RowState
import dev.trek.mobile.model.RowState.Mark
import dev.trek.mobile.model.RowWords
import dev.trek.mobile.model.StatusLook
import dev.trek.mobile.model.ThreadGroups
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.model.Tone
import dev.trek.mobile.proto.BackgroundTask
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.wireJson
import java.time.ZoneId
import java.time.ZonedDateTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The thread list's logic, with the iPhone's own tests (ThreadRowTests, ThreadsHomeTests). */
class ThreadGroupsTest {
    /** A row as the computer sends it, with `extra` fields. */
    private fun row(extra: String = ""): ThreadSummary = wireJson.decodeFromString(
        """{"id":"t","title":"Audit the dependencies","project":{"id":"p","name":"trek","hue":24,"monogram":"TR"},
           "agent":{"key":"claude-code","name":"Claude Code"},"unseen":false,"pinned":false,"worktree":false,
           "additions":0,"deletions":0${if (extra.isEmpty()) "" else ",$extra"}}""",
    )

    private val running = """{"agent":{"key":"codex","name":"Codex"},"title":"Review","state":"running"}"""
    private val done = """{"agent":{"key":"codex","name":"Codex"},"title":"Review","state":"done"}"""
    private val devServer =
        """{"id":"b1","kind":"shell","title":"npm run dev","line":"ready on :5173","since":1791020000000,"readable":true,"stoppable":true}"""

    private fun thread(
        id: String, on: String = "demo", project: Pair<String, String>? = null, extra: String = "",
    ): HostThread {
        val t = row(extra).copy(id = id, title = id, updated_at = 1_800_000_000_000)
        return HostThread(on, t.copy(project = project?.let { ProjectRef(it.first, it.second, 24, "TR") }))
    }

    // Busy in the background

    @Test fun theComputerSaysWhetherItWaits() {
        // Its sub-agents are done, but a report is on its way: only the computer knows.
        val waiting = row(""""busy_in_background":true,"sub_agents":[$done]""")
        assertTrue(waiting.waitsInBackground && waiting.atWork && waiting.isActive)
        val not = row(""""busy_in_background":false,"sub_agents":[$running]""")
        assertFalse(not.waitsInBackground || not.atWork)
    }

    @Test fun anOlderComputersRowIsWorkedOut() {
        assertTrue(row(""""sub_agents":[$running]""").waitsInBackground)
        assertFalse(row(""""sub_agents":[$done]""").waitsInBackground)
        assertFalse(row(""""sub_agents":[$running],"needs":{"kind":"approval","text":"x"}""").waitsInBackground)
    }

    @Test fun aCommandStillRunningAfterTheTurnShows() {
        val t = row(""""busy_in_background":false,"background":["npm run dev"],"background_tasks":[$devServer]""")
        assertTrue(t.runsInBackground && t.onlyRunsInBackground)
        assertFalse("not \"Waiting\"", t.atWork)
        assertTrue("kept out under its project", t.isActive)
        assertEquals(listOf("b1"), t.backgroundWork.map { it.id })
        assertEquals(1791020000000, RowWords.since(t))
    }

    @Test fun anOlderComputersTitlesStillShow() {
        val t = row(""""background":["pnpm dev","cargo watch"]""")
        assertEquals(listOf("pnpm dev", "cargo watch"), t.backgroundWork.map { it.title })
        assertTrue(t.backgroundWork.all { it.id.startsWith(BackgroundTask.TITLE_ONLY) && !it.stoppable })
        assertEquals("pnpm dev +1", RowWords.reason(t))
    }

    @Test fun itSortsAfterWorkAndBeforeTheQuiet() {
        val rows = listOf(
            HostThread("h", row(""""updated_at":3""").copy(id = "q")),
            HostThread("h", row(""""updated_at":2,"background_tasks":[$devServer]""").copy(id = "r")),
            HostThread("h", row(""""updated_at":1,"run_state":"working"""").copy(id = "w")),
        )
        assertEquals(listOf("w", "r", "q"), rows.sortedWith(ThreadGroups.activeOrder).map { it.thread.id })
    }

    @Test fun oneLineOfACommand() {
        assertEquals("npm run dev", RowWords.oneLine("npm   run dev\n# second line"))
    }

    // The projects

    @Test fun noProjectIsOneSectionWhateverTheComputer() {
        val groups = ThreadGroups.quietGroups(listOf(
            thread("a", "demo", "" to "No project"), thread("b", "demo-pc", "" to "No project"), thread("c", "demo"),
        ))
        assertEquals(1, groups.size)
        assertEquals("", groups[0].id)
        assertEquals("No project", groups[0].name)
        assertEquals(3, groups[0].count)
        assertEquals("", groups[0].project?.id)
    }

    @Test fun aProjectOnTwoComputersIsOneSection() {
        val groups = ThreadGroups.quietGroups(listOf(
            thread("a", "demo", "p-trek" to "trek"), thread("b", "demo-pc", "p-trek" to "Trek"), thread("c", "demo", "p-atlas" to "atlas-web"),
        ))
        assertEquals(listOf("atlas-web", "trek"), groups.map { it.name }.sorted())
        assertEquals(2, groups.first { it.name == "trek" }.count)
    }

    @Test fun settledHistoryIsGroupedTheSameWay() {
        assertEquals(1, ThreadGroups.settledGroups(listOf(
            thread("a", "demo", "" to "No project", """"section":"settled""""), thread("b", "demo-pc", "" to "No project", """"section":"settled""""),
        )).size)
    }

    @Test fun projectsWithUnreadThreadsComeFirstThenTheNewest() {
        fun at(id: String, project: String, ms: Long, unseen: Boolean = false) =
            thread(id, project = project to project).let { it.copy(thread = it.thread.copy(updated_at = ms, unseen = unseen)) }
        val groups = ThreadGroups.quietGroups(listOf(at("1", "old", 1), at("2", "new", 9), at("3", "unread", 2, unseen = true), at("4", "new", 3, unseen = false)))
        assertEquals(listOf("unread", "new", "old"), groups.map { it.name })
        assertEquals(1, groups[0].unread)
    }

    @Test fun whatWaitsAndWhatWorksLeaveTheProjects() {
        val p = "p-trek" to "trek"
        val list = listOf(
            thread("asks", "demo", p, """"run_state":"needs-you","needs":{"kind":"approval","text":"Run cargo test"}"""),
            thread("works", "demo-pc", p, """"run_state":"working","section":"working""""),
            thread("quiet", "demo", p),
            thread("pinned", "demo", p, """"run_state":"working","section":"pinned""""),
        )
        assertEquals(listOf("demo-pc:works"), ThreadGroups.active(list).map { it.key })
        assertEquals(listOf("demo:quiet"), ThreadGroups.quietGroups(list).flatMap { it.rows }.map { it.key })
        assertEquals(2, ThreadGroups.workingCount(list))
    }

    // By status, and what counts as waiting

    @Test fun eachThreadHasOnePlaceByStatus() {
        val needs = """"needs":{"kind":"approval","text":"x"},"run_state":"needs-you""""
        val s = ThreadSections.of(listOf(
            thread("quiet"), thread("settled", extra = """"section":"settled""""),
            thread("approval", extra = needs), thread("failed", extra = """"run_state":"failed""""),
            thread("asked", extra = """"run_state":"needs-you""""),
            thread("working", extra = """"run_state":"working","section":"working""""),
            thread("waiting", extra = """"sub_agents":[$running]"""),
            thread("server", extra = """"background_tasks":[$devServer]"""),
            thread("pinned", extra = """"section":"pinned",$needs"""),
            thread("snoozed", extra = """"section":"snoozed""""),
            thread("sub", extra = """"parent_id":"working",$needs"""),
        ))
        fun List<HostThread>.ids() = map { it.thread.id }.toSet()
        assertEquals(setOf("pinned"), s.pinned.ids())
        assertEquals(setOf("approval", "failed", "asked"), s.needsYou.ids())
        assertEquals(setOf("working", "waiting"), s.working.ids())
        assertEquals(setOf("server"), s.inBackground.ids())
        assertEquals(setOf("snoozed"), s.snoozed.ids())
        assertEquals(setOf("quiet", "settled"), s.recent.ids())
    }

    @Test fun theBadgeCountsWhatWaitsPinnedTooButNotSettledOrSnoozed() {
        val failed = """"run_state":"failed","needs":{"kind":"failed","text":"Build failed"}"""
        val all = listOf(
            thread("inbox", extra = failed), thread("pinned", extra = """"section":"pinned",$failed"""),
            thread("settled", extra = """"section":"settled",$failed"""), thread("snoozed", extra = """"section":"snoozed",$failed"""),
        )
        assertEquals(setOf("inbox", "pinned"), ThreadGroups.waitingOnYou(all).map { it.thread.id }.toSet())
    }

    // The row

    @Test fun eachRowSaysWhereItStandsOnce() {
        val quiet = RowState.of(row())
        assertTrue(!quiet.says && quiet.mark == Mark.NONE)
        val unread = RowState.of(row().copy(unseen = true))
        assertTrue(!unread.says && unread.mark == Mark.DOT && unread.spoken == "Unread" && unread.tone == Tone.DONE)
        val working = RowState.of(row(""""run_state":"working""""))
        assertTrue(working.words == "Working" && working.mark == Mark.BEACON)
        val asks = RowState.of(row(""""run_state":"needs-you","needs":{"kind":"approval","text":"Run it"}"""))
        assertTrue(asks.words == "Approval" && asks.mark == Mark.DOT)
        val failed = RowState.of(row(""""run_state":"failed","needs":{"kind":"failed","text":"Build failed"}"""))
        assertTrue("what broke is a ring", failed.words == "Failed" && failed.mark == Mark.RING)
        assertEquals("Waiting", RowState.of(row(""""busy_in_background":true""")).words)
        val runs = RowState.of(row(""""busy_in_background":false,"background":["pnpm dev"]"""))
        assertTrue(runs.words == "Running" && runs.mark == Mark.DOT)
        assertEquals(Mark.SNOOZED, RowState.of(row(""""section":"snoozed"""")).mark)
        assertEquals(Mark.PIN, RowState.of(row(""""section":"pinned"""")).mark)
        assertEquals("Paused", RowState.of(row(""""needs":{"kind":"limit","text":"Until 3 PM"}""")).words)
    }

    @Test fun aFailingPullRequestIsNotAFailedTurn() {
        val ci = row(""""needs":{"kind":"failed","text":"CI failed on #12"},"checks":{"url":"u","number":12,"failing":["test"]}""")
        assertEquals("CI failed", StatusLook.of(ci)?.label)
        assertEquals("Failed", StatusLook.of(ci.copy(run_state = "failed"))?.label)
    }

    @Test fun aTurnCutOffIsKeptInView() {
        val t = row(""""cut_short":{"state":"offered","how":"Reopens its Codex session"}""")
        assertTrue(t.isActive)
        assertEquals("Interrupted", StatusLook.of(t)?.label)
        assertEquals("Cut short when Trek closed", RowWords.reason(t))
    }

    @Test fun theReasonDropsItsBackticks() {
        assertEquals("Run cargo test", RowWords.reason(row(""""needs":{"kind":"approval","text":"Run `cargo test`"}""")))
        assertEquals("Reading store.rs", RowWords.reason(row(""""run_state":"working","activity":"Reading `store.rs`"""")))
        assertNull(RowWords.reason(row()))
    }

    @Test fun theReasonGivesWayFirstAndGoesWhenItWouldSayNothing() {
        assertEquals(Triple(100, 80, 60), RowWords.widths(300, 100, 80, 60, 56))
        assertEquals(Triple(100, 60, 60), RowWords.widths(220, 100, 80, 60, 56))
        assertEquals(Triple(100, 0, 60), RowWords.widths(200, 100, 80, 60, 56))
        assertEquals(Triple(100, 0, 50), RowWords.widths(150, 100, 80, 120, 56))
    }

    // Words

    @Test fun timesInWords() {
        val now = 1_800_000_000_000
        assertEquals(listOf("now", "5m", "3h", "1d", "2w"),
            listOf(20L, 300, 3 * 3600, 30 * 3600, 15 * 86_400).map { Clock.short(now - it * 1000, now) })
        assertEquals("now", Clock.short(now + 5000, now))
        assertEquals(listOf("12s", "3m 5s", "1h 2m"), listOf(12L, 185, 3725).map(Clock::duration))
        val zone = ZoneId.of("UTC")
        val today = ZonedDateTime.of(2026, 10, 5, 8, 0, 0, 0, zone)
        val at = { d: ZonedDateTime -> Clock.until(d.toInstant().toEpochMilli(), today.toInstant().toEpochMilli(), zone) }
        val was = java.util.Locale.getDefault()
        try {
            java.util.Locale.setDefault(java.util.Locale.US)
            assertEquals("Until 5:00 PM", at(today.withHour(17)))
            assertEquals("Until Tue 9:00 AM", at(today.plusDays(1).withHour(9)))
        } finally {
            java.util.Locale.setDefault(was)
        }
        assertNull(Clock.until(null))
        assertEquals(9, Clock.tomorrowMorning(today).hour)
        assertEquals(6, Clock.tomorrowMorning(today).dayOfMonth)
    }

    @Test fun computersByName() {
        assertEquals("MacBook Pro", MachineNames.short("Sam's MacBook Pro"))
        assertEquals("Studio", MachineNames.short("Sam’s Studio"))
        assertEquals("Studio", MachineNames.short("Studio"))
        assertEquals("Codex isn't set up on Studio", MachineNames.naming("Studio", "Codex isn't set up on this Mac"))
        assertEquals("\$1's disk is full. Restart \$1.", MachineNames.naming("\$1", "This PC's disk is full. Restart this computer."))
        assertEquals("Charge this MacBook", MachineNames.naming("Studio", "Charge this MacBook"))
        assertEquals(MachineKind.MAC, MachineKind.of("macos"))
        assertEquals(MachineKind.WINDOWS, MachineKind.of("Windows"))
        assertEquals(MachineKind.UNKNOWN, MachineKind.of(null))
    }
}
