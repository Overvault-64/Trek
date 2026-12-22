package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put

// A folder's git, as the computer's Git panel has it (`crates/trek-remote/src/protocol.rs`, "Git",
// and `protocol/viewed.rs`): its status and branches, one file's diff, and Commit, Push, switching
// branch, and merging or removing a thread's worktree. Read as leniently as the rest: a field this
// app doesn't know is ignored, one that's missing takes its default.

/** Whose folder a request is about: a thread's (its worktree, for one in a worktree), or a project's. */
sealed interface GitTarget {
    val id: String

    data class Thread(override val id: String) : GitTarget
    data class Project(override val id: String) : GitTarget
}

private fun JsonObjectBuilder.target(t: GitTarget) = when (t) {
    is GitTarget.Thread -> put("thread_id", t.id)
    is GitTarget.Project -> put("project_id", t.id)
}

/** A thread row's git, as last read: files with changes not committed, and how far it is from its upstream. */
@Serializable
data class GitSummary(
    val changed: Int = 0,
    val ahead: Int = 0,
    val behind: Int = 0,
    val default_branch: String? = null,
)

/** For a worktree thread: what merging and removing it would do. */
@Serializable
data class WorktreeStatus(
    val branch: String = "",
    val base: String = "",
    /** Files with changes not committed. */
    val uncommitted: Int = 0,
    val unpushed: Int? = null,
    /** Why it can't be merged into its base now; null: it can. */
    val merge_blocked: String? = null,
    /** Commits its base doesn't have (lost with the branch, if it's deleted). */
    val unmerged: Int = 0,
    val missing: Boolean = false,
)

/** `git_status`: a folder's status. For a worktree thread, its changes against its base. */
@Serializable
data class GitStatus(
    val is_repo: Boolean? = null,
    val branch: String? = null,
    val default_branch: String? = null,
    /** Against the upstream, or for a worktree, against its base. */
    val ahead: Int? = null,
    val behind: Int? = null,
    val has_upstream: Boolean? = null,
    @Serializable(with = LossyList::class) val files: List<ChangedFile> = emptyList(),
    val worktree: WorktreeStatus? = null,
    /** Another branch can be checked out now; else [switch_blocked] says why. */
    val can_switch: Boolean? = null,
    val switch_blocked: String? = null,
    /** Of [files], the paths marked viewed that haven't changed since (feature `diff_viewed`). */
    val viewed: List<String> = emptyList(),
) {
    fun isViewed(path: String): Boolean = path in viewed

    companion object {
        /** "1 of 3 viewed", as the computer's file list heads it; null with none viewed. */
        fun viewedLabel(viewed: Int, total: Int): String? = if (viewed == 0) null else "$viewed of $total viewed"
    }
}

/** `git_diff`: one changed file's unified diff (an untracked file: all its lines, `+`). */
@Serializable
data class GitDiff(val path: String = "", val diff: String = "", val truncated: Boolean = false)

/** `git_branches`: the local branches, most recently committed first. */
@Serializable
data class GitBranches(
    val current: String? = null,
    val default_branch: String? = null,
    val branches: List<String> = emptyList(),
)

/** A file's name, without its folder. */
val ChangedFile.name: String get() = path.substringAfterLast('/')

// Phone → computer

data class GetGitStatus(val target: GitTarget) : ClientMessage {
    override fun encode(id: String?) = obj("git_status", id) { target(target) }
}

data class GetGitDiff(val target: GitTarget, val path: String) : ClientMessage {
    override fun encode(id: String?) = obj("git_diff", id) {
        target(target)
        put("path", path)
    }
}

/** Commits every change (in a worktree thread, the worktree's). */
data class GitCommit(val target: GitTarget, val message: String) : ClientMessage {
    override fun encode(id: String?) = obj("git_commit", id) {
        target(target)
        put("message", message)
    }
}

data class GitPush(val target: GitTarget) : ClientMessage {
    override fun encode(id: String?) = obj("git_push", id) { target(target) }
}

data class GetGitBranches(val target: GitTarget) : ClientMessage {
    override fun encode(id: String?) = obj("git_branches", id) { target(target) }
}

/** Checks out another branch (refused in a worktree thread, or while a thread works there). */
data class GitSwitch(val target: GitTarget, val branch: String) : ClientMessage {
    override fun encode(id: String?) = obj("git_switch", id) {
        target(target)
        put("branch", branch)
    }
}

/** Merges a worktree thread's branch into its base. */
data class WorktreeMerge(val threadId: String) : ClientMessage {
    override fun encode(id: String?) = obj("worktree_merge", id) { put("thread_id", threadId) }
}

/**
 * Removes a worktree thread's worktree. Without [force] the computer refuses (`conflict`) when
 * something would be lost, and says what; sent again with [force], the user agreed to it.
 */
data class WorktreeRemove(val threadId: String, val deleteBranch: Boolean = false, val force: Boolean = false) : ClientMessage {
    override fun encode(id: String?) = obj("worktree_remove", id) {
        put("thread_id", threadId)
        if (deleteBranch) put("delete_branch", true)
        if (force) put("force", true)
    }
}

/** Marks [path] viewed at its diff now, or not (feature `diff_viewed`); answered with `git_status`. */
data class SetViewed(val target: GitTarget, val path: String, val viewed: Boolean) : ClientMessage {
    override fun encode(id: String?) = obj("set_viewed", id) {
        target(target)
        put("path", path)
        put("viewed", viewed)
    }
}
