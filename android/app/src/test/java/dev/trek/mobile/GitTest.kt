package dev.trek.mobile

import dev.trek.mobile.demo.DemoData
import dev.trek.mobile.demo.DemoGit
import dev.trek.mobile.model.Diff
import dev.trek.mobile.model.DiffComment
import dev.trek.mobile.model.DiffLine
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.GetGitBranches
import dev.trek.mobile.proto.GetGitDiff
import dev.trek.mobile.proto.GetGitStatus
import dev.trek.mobile.proto.GitBranches
import dev.trek.mobile.proto.GitCommit
import dev.trek.mobile.proto.GitDiff
import dev.trek.mobile.proto.GitPush
import dev.trek.mobile.proto.GitStatus
import dev.trek.mobile.proto.GitSwitch
import dev.trek.mobile.proto.GitTarget
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SetViewed
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.WorktreeMerge
import dev.trek.mobile.proto.WorktreeRemove
import dev.trek.mobile.proto.onlyReads
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class GitTest {
    private fun obj(s: String): JsonObject = wireJson.parseToJsonElement(s).jsonObject
    private val thread = GitTarget.Thread("t1")

    @Test fun requestsAreShapedAsTheComputerReadsThem() {
        val status = obj(GetGitStatus(thread).encode("1"))
        assertEquals("git_status", status["type"]!!.jsonPrimitive.content)
        assertEquals("t1", status["thread_id"]!!.jsonPrimitive.content)
        assertNull(status["project_id"])
        val project = obj(GetGitStatus(GitTarget.Project("p1")).encode("2"))
        assertEquals("p1", project["project_id"]!!.jsonPrimitive.content)
        assertNull(project["thread_id"])

        val diff = obj(GetGitDiff(thread, "src/a.rs").encode("3"))
        assertEquals("git_diff", diff["type"]!!.jsonPrimitive.content)
        assertEquals("src/a.rs", diff["path"]!!.jsonPrimitive.content)
        assertEquals("Fix it", obj(GitCommit(thread, "Fix it").encode("4"))["message"]!!.jsonPrimitive.content)
        assertEquals("git_push", obj(GitPush(thread).encode("5"))["type"]!!.jsonPrimitive.content)
        assertEquals("git_branches", obj(GetGitBranches(thread).encode("6"))["type"]!!.jsonPrimitive.content)
        val switch = obj(GitSwitch(thread, "main").encode("7"))
        assertEquals("git_switch", switch["type"]!!.jsonPrimitive.content)
        assertEquals("main", switch["branch"]!!.jsonPrimitive.content)
        val merge = obj(WorktreeMerge("t1").encode("8"))
        assertEquals("worktree_merge", merge["type"]!!.jsonPrimitive.content)
        assertEquals("t1", merge["thread_id"]!!.jsonPrimitive.content)
        val viewed = obj(SetViewed(thread, "a.rs", false).encode("9"))
        assertEquals("set_viewed", viewed["type"]!!.jsonPrimitive.content)
        assertEquals("false", viewed["viewed"]!!.jsonPrimitive.content)
    }

    @Test fun readsAreOnlyReads() {
        assertTrue(GetGitStatus(thread).onlyReads)
        assertTrue(GetGitDiff(thread, "a").onlyReads)
        assertTrue(GetGitBranches(thread).onlyReads)
        assertFalse(GitCommit(thread, "x").onlyReads)
        assertFalse(GitPush(thread).onlyReads)
    }

    @Test fun removingAWorktreeSaysOnlyWhatWasAgreedTo() {
        val plain = obj(WorktreeRemove("t1").encode("1"))
        assertEquals("worktree_remove", plain["type"]!!.jsonPrimitive.content)
        assertNull(plain["delete_branch"])
        assertNull(plain["force"])
        val all = obj(WorktreeRemove("t1", deleteBranch = true, force = true).encode("2"))
        assertEquals("true", all["delete_branch"]!!.jsonPrimitive.content)
        assertEquals("true", all["force"]!!.jsonPrimitive.content)
    }

    @Test fun statusReadsLenientlyAndKeepsTheFilesItCan() {
        val m = ServerMessage.decode(
            """
            {"type":"git_status","re":"4","is_repo":true,"branch":"remote/tailscale","default_branch":"main","ahead":2,"behind":0,
             "has_upstream":false,"future":{"x":1},
             "files":[{"path":"src/a.rs","status":"modified","added":3,"removed":1},
                      {"path":"src/b.rs","status":"a-status-from-the-future","later":true},
                      {"path":7}],
             "worktree":{"branch":"remote/tailscale","base":"main","uncommitted":2,"merge_blocked":"2 files aren't committed yet.","unmerged":2,"also":"new"},
             "can_switch":false,"switch_blocked":"It works in a worktree.","viewed":["src/a.rs"]}
            """.trimIndent(),
        ) as ServerMessage.Reply
        assertEquals("git_status", m.type)
        assertEquals("4", m.re)
        val s = m.read<GitStatus>()
        assertEquals("remote/tailscale", s.branch)
        assertEquals(2, s.ahead)
        assertEquals(listOf("src/a.rs", "src/b.rs"), s.files.map { it.path })
        assertEquals("a-status-from-the-future", s.files[1].status)
        assertEquals("main", s.worktree!!.base)
        assertEquals(2, s.worktree.unmerged)
        assertFalse(s.can_switch!!)
        assertTrue(s.isViewed("src/a.rs"))
        assertFalse(s.isViewed("src/b.rs"))
        assertEquals("1 of 2 viewed", GitStatus.viewedLabel(1, 2))
        assertNull(GitStatus.viewedLabel(0, 2))
    }

    @Test fun anOldComputersStatusHasItsDefaults() {
        val s = (ServerMessage.decode("""{"type":"git_status","re":"1","is_repo":false}""") as ServerMessage.Reply).read<GitStatus>()
        assertEquals(false, s.is_repo)
        assertTrue(s.files.isEmpty())
        assertNull(s.worktree)
        assertTrue(s.viewed.isEmpty())
    }

    @Test fun diffAndBranchesRead() {
        val d = (ServerMessage.decode("""{"type":"git_diff","re":"2","path":"a.rs","diff":"@@ -1 +1 @@\n-a\n+b\n","truncated":true,"x":0}""") as ServerMessage.Reply).read<GitDiff>()
        assertEquals("a.rs", d.path)
        assertTrue(d.truncated)
        val b = (ServerMessage.decode("""{"type":"git_branches","re":"3","current":"main","default_branch":"main","branches":["main","dev"],"y":[]}""") as ServerMessage.Reply).read<GitBranches>()
        assertEquals(listOf("main", "dev"), b.branches)
        assertEquals("main", b.current)
    }

    @Test fun aThreadRowCarriesItsGit() {
        val t = wireJson.decodeFromString<ThreadSummary>(
            """{"id":"t","branch":"x","worktree":true,"base":"main","git":{"changed":3,"ahead":2,"behind":0,"default_branch":"main","new":1}}""",
        )
        assertEquals("main", t.base)
        assertEquals(3, t.git!!.changed)
        assertEquals(2, t.git.ahead)
        assertNull(wireJson.decodeFromString<ThreadSummary>("""{"id":"t"}""").git)
    }

    @Test fun aDiffParsesIntoNumberedRows() {
        val lines = Diff.parse(
            """
            diff --git a/a.rs b/a.rs
            --- a/a.rs
            +++ b/a.rs
            @@ -10,3 +10,3 @@ fn main() {
                 let a = 1;
            -    let b = old_name(a);
            +    let b = new_name(a);
                 a + b
            \ No newline at end of file
            """.trimIndent() + "\n",
        )
        assertEquals(
            listOf(DiffLine.Kind.Hunk, DiffLine.Kind.Context, DiffLine.Kind.Removed, DiffLine.Kind.Added, DiffLine.Kind.Context, DiffLine.Kind.Note),
            lines.map { it.kind },
        )
        assertEquals(listOf(null, 10, 11, 11, 12, null), lines.map { it.number })
        // What changed in the line stands out: "old" against "new".
        val removed = lines[2]
        val added = lines[3]
        assertEquals("old", removed.text.substring(removed.changed!!))
        assertEquals("new", added.text.substring(added.changed!!))
        assertEquals("No newline at end of file", lines[5].text)
        assertEquals("Line 11, added:     let b = new_name(a);", added.spoken)
    }

    @Test fun linesWithLittleInCommonAreNotCompared() {
        assertNull(Diff.changedParts("abcdef", "uvwxyz"))
        assertEquals(4 to 4, Diff.indent("    x"))
        assertEquals(2 to 8, Diff.indent("\t\tx"))
        assertEquals(40 to Diff.DEEPEST_INDENT, Diff.indent(" ".repeat(40) + "x"))
    }

    @Test fun commentsGoInOneMessage() {
        val long = "x".repeat(250)
        val text = DiffComment.message(
            listOf(
                DiffComment("src/a.rs", 3, 42, false, "    let b = 1;", "Name it better"),
                DiffComment("src/a.rs", 4, 40, true, long, " Keep this "),
            ),
        )
        assertEquals(
            "Comments on the diff:\n\n`src/a.rs:42`\n> let b = 1;\nName it better\n\n`src/a.rs:40` (a line it removes)\n> ${"x".repeat(199)}…\nKeep this",
            text,
        )
    }

    @Test fun commentsWaitOnTheAgentsQuestion() {
        val asking = wireJson.decodeFromString<ThreadSummary>("""{"id":"t","agent":{"key":"c","name":"Codex"},"needs":{"kind":"question","text":"Which?"}}""")
        assertEquals("Answer what Codex asked first, then send the comments.", DiffComment.heldBack(asking))
        val approving = wireJson.decodeFromString<ThreadSummary>("""{"id":"t","needs":{"kind":"approval","text":"Run it"}}""")
        assertNull(DiffComment.heldBack(approving))
        assertNull(DiffComment.heldBack(null))
    }

    @Test fun theDemoAnswersAsTheIphonesDoes() {
        val data = DemoData(1_800_000_000_000)
        val notes = mutableListOf<String>()
        val git = DemoGit(data, { id, change -> data.threads.replaceAll { if (it.id == id) change(it) else it } }, { _, item -> notes += item.text.orEmpty() })
        val tailscale = data.threads.first { it.id == "t-tailscale" }
        assertEquals("main", tailscale.base)
        assertEquals(3, data.threads.first { it.id == "t-inbox" }.git!!.changed)

        val status = (git.answer(GetGitStatus(GitTarget.Thread("t-tailscale"))) as ServerMessage.Reply).read<GitStatus>()
        assertEquals(3, status.files.size)
        assertEquals(listOf(status.files.first().path), status.viewed)
        assertEquals("main", status.worktree!!.base)

        refused("conflict") { git.answer(WorktreeMerge("t-tailscale")) }
        refused("bad_request") { git.answer(GitCommit(GitTarget.Thread("t-tailscale"), " ")) }
        refused("conflict") { git.answer(WorktreeRemove("t-tailscale")) }
        git.answer(WorktreeRemove("t-tailscale", force = true))
        val after = data.threads.first { it.id == "t-tailscale" }
        assertFalse(after.worktree)
        assertEquals("main", after.branch)
        assertTrue(notes.single().startsWith("Its worktree was removed."))

        val unviewed = (git.answer(SetViewed(GitTarget.Thread("t-inbox"), "none", true)) as ServerMessage.Reply).read<GitStatus>()
        assertTrue(unviewed.viewed.isEmpty())
        assertNull(git.answer(dev.trek.mobile.proto.ClientMessage.MarkSeen("t")))
    }

    private fun refused(code: String, block: () -> Unit) {
        try {
            block()
            fail("expected a refusal")
        } catch (e: RequestFailed) {
            assertEquals(code, e.code)
        }
    }
}
