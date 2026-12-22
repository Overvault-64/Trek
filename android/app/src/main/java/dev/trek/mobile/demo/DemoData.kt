package dev.trek.mobile.demo

import dev.trek.mobile.model.Clock
import dev.trek.mobile.proto.BackgroundTask
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.proto.ContextUse
import dev.trek.mobile.proto.Cost
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.Needs
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.proto.Question
import dev.trek.mobile.proto.QuestionOption
import dev.trek.mobile.proto.Queued
import dev.trek.mobile.proto.SubAgent
import dev.trek.mobile.proto.SubAgentLink
import dev.trek.mobile.proto.ThreadSummary

/**
 * The demo's pretend computer: the same projects, agents, threads and transcripts the iPhone's demo
 * shows, all invented. Times are relative to `now`.
 */
internal class DemoData(val now: Long) {
    val host = "Sam’s MacBook Pro"

    val projects = listOf(
        project("p-trek", "trek", 272, "main"),
        project("p-api", "trek-api", 175, "main"),
        project("p-atlas", "atlas-web", 145, "develop"),
        project("p-field", "fieldnotes-ios", 300, "main"),
        project("p-mobile", "mobile", 335, "main"),
    )

    private val efforts = listOf("low", "medium", "high", "xhigh", "max")

    val agents = listOf(
        agent("claude-code", "Claude Code", "claude-opus-5-5", "claude-code",
            "claude-opus-5-5" to "Opus 5.5", "claude-sonnet-5-5" to "Sonnet 5.5", "claude-haiku-4-5" to "Haiku 4.5"),
        agent("codex", "Codex", "gpt-6-astra", "codex",
            "gpt-6-astra" to "GPT-6 Astra", "gpt-5.6-sol" to "GPT-5.6 Sol", "gpt-5.6-luna" to "GPT-5.6 Luna"),
        agent("opencode", "OpenCode", "kimi-k3", "opencode", "kimi-k3" to "Kimi K3", "glm-5" to "GLM 5"),
        agent("acp:cursor", "Cursor", "composer-2", "cursor", "composer-2" to "Composer 2"),
    )

    val threads = mutableListOf<ThreadSummary>()
    val items = mutableMapOf<String, MutableList<Item>>()
    private var seq = 0L
    private var ids = 0

    fun nextSeq(): Long = ++seq
    fun nextId(prefix: String = "i"): String = "$prefix${++ids}"

    private fun project(id: String, name: String, hue: Int, branch: String) =
        ProjectSummary(id, name, hue, monogram(name), branch, is_repo = true)

    private fun agent(key: String, name: String, default: String, logo: String, vararg models: Pair<String, String>) =
        AgentOption(key, name, default, models.map { ModelOption(it.first, it.second, efforts) }, logo)

    fun ref(pid: String): ProjectRef? = projects.firstOrNull { it.id == pid }?.let { ProjectRef(it.id, it.name, it.hue, it.monogram) }

    fun agentRef(key: String): AgentRef = agents.first { it.key == key }.let { AgentRef(it.key, it.name, it.logo) }

    fun modelLabel(agent: String, model: String?): String? =
        agents.firstOrNull { it.key == agent }?.models?.firstOrNull { it.id == model }?.label

    private val m = 60_000L
    private val claude = AgentRef("claude-code", "Claude Code", "claude-code")
    private val codex = AgentRef("codex", "Codex", "codex")
    private val plan = Cost("≈ $1.84 at API prices", "plan", "Claude Max", "Included in your Claude Max plan", "92% cached",
        "157K of 171K prompt tokens came from the prompt cache, cheaper and faster than sending them again.")
    private val metered = Cost("$0.41", "metered", detail = "Billed per token by your API provider")

    private fun t(
        id: String, title: String, pid: String, agent: String, model: String, state: String,
        needs: Needs? = null, section: String, unseen: Boolean = false, pinned: Boolean = false, branch: String?,
        worktree: Boolean = false, activity: String? = null, since: Long? = null, ago: Long, add: Int = 0, del: Int = 0,
    ): ThreadSummary = ThreadSummary(
        id = id, title = title, project = ref(pid), agent = agentRef(agent), model = model,
        model_label = modelLabel(agent, model), run_state = state, needs = needs, section = section, unseen = unseen,
        pinned = pinned, branch = branch, worktree = worktree, activity = activity,
        working_since = since?.let { now - it * m }, updated_at = now - ago * m, additions = add, deletions = del,
        effort = "high", effort_label = "High", access = "auto-accept-edits",
    )

    private fun add(tid: String, item: Item) {
        items.getOrPut(tid) { mutableListOf() }.add(item.copy(seq = nextSeq()))
    }

    fun user(text: String, at: Long?) = Item(nextId(), kind = "user", text = text, images = 0, at = at)
    fun assistant(text: String) = Item(nextId(), kind = "assistant", text = text, streaming = false)
    fun reasoning(text: String) = Item(nextId(), kind = "reasoning", text = text)
    fun tool(kind: String, title: String, detail: String, status: String = "done", out: String = "", added: Int? = null, removed: Int? = null) =
        Item(nextId(), kind = "tool", call_id = nextId("call-"), tool = kind, title = title, detail = detail, status = status,
            output = out, added = added, removed = removed)
    fun turnEnd(secs: Int, at: Long? = null) = Item(nextId(), kind = "turn_end", took_secs = secs, at = at)
    fun notice(text: String) = Item(nextId(), kind = "notice", text = text)
    fun error(text: String) = Item(nextId(), kind = "error", text = text)
    private fun changes(vararg files: ChangedFile) = Item(nextId("c"), kind = "changes", files = files.toList())
    private fun file(path: String, status: String, added: Int, removed: Int, from: String? = null, binary: Boolean = false) =
        ChangedFile(path, status, from, added, removed, binary)

    private fun subAgentRow(agent: AgentRef, label: String, detail: String, state: String, thread: String? = null) =
        Item(nextId(), kind = "tool", call_id = nextId("call-"), tool = "agent", title = "Agent", detail = label,
            status = if (state == "running") "running" else "done",
            sub_agent = SubAgentLink(agent, label, detail, state, thread))

    init {
        seed()
    }

    private fun seed() {
        threads += listOf(
            t("t-inbox", "Snoozed threads raise their hand", "p-trek", "claude-code", "claude-opus-5-5", "working",
                section = "pinned", pinned = true, branch = "inbox/raise-hand", worktree = true,
                activity = "Running cargo test -p trek-core", since = 6, ago = 0, add = 86, del = 21).copy(
                context = ContextUse(171_000, 200_000, 86), cost = plan,
                sub_agents = listOf(
                    SubAgent(codex, "Sol", "Review the inbox section rules", "running", now - 95_000, "t-inbox-review"),
                    SubAgent(claude, null, "Find every place that reads snoozed_until", "running", now - 40_000),
                    SubAgent(AgentRef("acp:devin", "Devin", "devin"), "SWE-2", "Write the migration for settled_at", "running", now - 25_000),
                    SubAgent(claude, null, "Check the sidebar's empty state copy", "done", now - 300_000),
                ),
                queued = listOf(Queued("Once the tests pass, write a short note in CHANGELOG.md under Unreleased.")),
            ),
            t("t-release", "Release notes for 0.3.3", "p-trek", "codex", "gpt-6-astra", "idle", section = "pinned", pinned = true,
                branch = "main", ago = 60 * 26, add = 48, del = 2),
            t("t-flaky", "Migrate the schema", "p-mobile", "claude-code", "claude-opus-5-5", "needs-you",
                needs = Needs("approval", "Run ./migrate"), section = "inbox", unseen = true,
                branch = "add-streaks", worktree = true, ago = 2, add = 38, del = 2).copy(context = ContextUse(61_200, 200_000, 31), cost = plan),
            t("t-ratelimit", "Rate limit the /login endpoint", "p-api", "codex", "gpt-6-astra", "needs-you",
                needs = Needs("question", "Where should the counters live?"), section = "inbox", unseen = true,
                branch = "feat/login-rate-limit", worktree = true, ago = 9, add = 12).copy(context = ContextUse(22_400, 272_000, 8), cost = metered),
            t("t-settings", "Migrate settings to the v2 schema", "p-atlas", "claude-code", "claude-sonnet-5-5", "needs-you",
                needs = Needs("plan", "Plan ready: 5 steps"), section = "inbox", unseen = true, branch = "develop", ago = 14),
            t("t-quiz", "Set up the release pipeline", "p-api", "claude-code", "claude-opus-5-5", "needs-you",
                needs = Needs("question", "Which CI should run the release?"), section = "inbox", unseen = true,
                branch = "ci/release", ago = 1),
            t("t-vite", "Upgrade to Vite 7", "p-atlas", "opencode", "kimi-k3", "failed",
                needs = Needs("failed", "Build failed: 3 type errors"), section = "inbox", branch = "chore/vite-7",
                worktree = true, ago = 31, add = 120, del = 96),
            t("t-offline", "Offline banner and queued sends", "p-field", "claude-code", "claude-sonnet-5-5", "working",
                section = "working", branch = "feat/offline", worktree = true, activity = "Editing OfflineBanner.swift", since = 3,
                ago = 0, add = 64, del = 8).copy(context = ContextUse(88_000, 200_000, 44), cost = plan),
            // Its sub-agent waits on the user, so the parent says so in the inbox.
            t("t-profile", "Profile the transcript renderer", "p-trek", "codex", "gpt-5.6-sol", "working",
                needs = Needs("approval", "Sub-agent needs you"), section = "inbox",
                branch = "perf/transcript", worktree = true, activity = "Reading thread_view.rs", since = 12, ago = 1).copy(
                needs_thread = "t-profile-bench",
                sub_agents = listOf(
                    SubAgent(claude, "Sonnet 5.5", "Benchmark the scroll path", "needs_you", now - 240_000, "t-profile-bench"),
                    SubAgent(codex, null, "layout timer", "running", now - 70_000),
                ),
            ),
            t("t-profile-bench", "Benchmark the scroll path", "p-trek", "claude-code", "claude-sonnet-5-5", "needs-you",
                needs = Needs("approval", "Run cargo bench -p trek-app --bench transcript_scroll"), section = "inbox",
                branch = "perf/transcript", ago = 4).copy(parent_id = "t-profile"),
            t("t-docs", "Dark mode for the docs site", "p-atlas", "acp:cursor", "composer-2", "working", section = "working",
                branch = "docs/dark", activity = "Running pnpm build", since = 1, ago = 0, add = 31, del = 14),
            t("t-tailscale", "Put the Tailscale address in the pairing QR", "p-trek", "claude-code", "claude-opus-5-5", "idle",
                section = "inbox", unseen = true, branch = "remote/tailscale", worktree = true, ago = 22, add = 54, del = 3).copy(
                context = ContextUse(104_000, 200_000, 52),
                cost = Cost("≈ $3.10 at API prices", "plan", "Claude Max", "Included in your Claude Max plan"),
            ),
            t("t-markdown", "Keep the session cache across restarts", "p-trek", "claude-code", "claude-opus-5-5", "idle",
                section = "inbox", branch = "perf/session-cache", worktree = true, ago = 6, add = 92, del = 14).copy(
                context = ContextUse(132_000, 200_000, 66), cost = plan,
            ),
            t("t-wrap", "Merge onboarding and check the release", "p-trek", "claude-code", "claude-opus-5-5", "idle",
                section = "inbox", branch = "main", ago = 2),
            t("t-chat", "What's a good name for the cat?", "", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = null, ago = 5),
            t("t-waiting", "Audit the dependencies", "p-trek", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = "main", ago = 2).copy(
                sub_agents = listOf(
                    SubAgent(claude, "Sonnet 5.5", "Audit tokio and hyper", "done", now - 300_000),
                    SubAgent(codex, "Sol", "Audit serde and its derive crates", "done", now - 200_000),
                ),
                busy_in_background = true,
            ),
            // Done with its turn an hour ago; the dev server it started still runs.
            t("t-background", "Start the web app and check the proxy", "p-field", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = "main", ago = 60, add = 24, del = 2).copy(
                background = listOf(DEV_COMMAND),
                background_tasks = listOf(
                    BackgroundTask("bg-dev", "shell", DEV_COMMAND, "GET /api/health 200 in 4ms", now - 61 * m + 38_000, readable = true, stoppable = true),
                ),
            ),
            t("t-worktree", "Explain the worktree cleanup job", "p-api", "codex", "gpt-6-astra", "idle", section = "inbox",
                branch = "main", ago = 60 * 3),
            t("t-tokio", "Bump tokio and fix deprecations", "p-trek", "opencode", "kimi-k3", "idle", section = "settled",
                branch = "main", ago = 60 * 30, add = 18, del = 22),
            t("t-onboarding", "Onboarding copy pass", "p-field", "acp:cursor", "composer-2", "idle", section = "settled",
                branch = "main", ago = 60 * 24 * 4, add = 40, del = 37),
            // Failed, then settled: history, not something waiting on the user.
            t("t-crash", "A crash report too long to send", "p-trek", "codex", "gpt-6-astra", "failed",
                needs = Needs("failed", "Client error: Protocol error (invalid_argument)"), section = "settled", branch = "main", ago = 60 * 20),
            t("t-study-ratios", "Learn · Ratios and rates", "", "claude-code", "claude-opus-5-5", "idle", section = "settled", branch = null, ago = 60 * 5),
            t("t-study-verbs", "Quiz · French irregular verbs", "", "codex", "gpt-6-astra", "idle", section = "settled", branch = null, ago = 60 * 24 * 2),
            t("t-glass", "Try the Liquid Glass tab bar", "p-field", "claude-code", "claude-sonnet-5-5", "idle", section = "snoozed",
                branch = "main", ago = 50, add = 12, del = 4).copy(
                snoozed_until = Clock.tomorrowMorning(java.time.Instant.ofEpochMilli(now).atZone(java.time.ZoneId.systemDefault())).toInstant().toEpochMilli(),
            ),
        )

        // Needs approval
        var id = "t-flaky"
        add(id, user("Add a `streak_days` column to users and backfill it from the activity log.", now - 9 * m))
        add(id, reasoning("A new column needs a migration and a backfill. Let me read the schema and the last migration."))
        add(id, tool("read", "Read", "db/schema.sql"))
        add(id, tool("read", "Read", "db/migrations/0041_add_last_active.sql"))
        add(id, tool("search", "Search", "\"activity_log\" in src/"))
        add(id, reasoning("The activity log has one row per user per day."))
        add(id, tool("command", "Run", "./migrate --status", out = "41 applied\n0 pending"))
        add(id, assistant("The schema has no streak yet. The activity log keeps one row per user per day, so the count can be backfilled in the same migration that adds the column:\n\n```sql\nALTER TABLE users ADD streak_days INT;\n```\n\nI'll write migration 0042 with the backfill, then read the new column in the user model."))
        add(id, reasoning("Write the migration, then the model."))
        add(id, tool("edit", "Write", "db/migrations/0042_add_streak_days.sql", added = 24, removed = 0))
        add(id, tool("edit", "Edit", "src/models/user.rs", added = 14, removed = 2))
        add(id, assistant("Both edits are in. Migration 0042 is written but not applied, so I'd like to run `./migrate` on the development database. It applies 0042 and nothing else."))
        add(id, Item("rr-flaky", kind = "approval", request_id = "r-flaky", title = "Run command", detail = "./migrate", state = "pending"))

        // Question
        id = "t-ratelimit"
        add(id, user("Rate limit /login: 5 attempts per minute per IP and per account. Return 429 with Retry-After.", now - 16 * m))
        add(id, tool("read", "Read", "src/routes/login.rs"))
        add(id, tool("read", "Read", "src/state.rs"))
        add(id, reasoning("Nothing limits /login yet. See what state the replicas already share before picking a store."))
        add(id, tool("search", "Search", "\"redis\" in Cargo.toml"))
        add(id, subAgentRow(codex, "counter scout", "Done · 3 steps", "done"))
        add(id, assistant("The handler is easy to wrap with a middleware. One decision first: the service runs **3 replicas** behind the load balancer, so an in-memory counter would let an attacker get 15 tries a minute."))
        add(id, Item("rr-rate", kind = "question", request_id = "r-rate", state = "pending", questions = listOf(
            Question("Store", "Where should the counters live?", listOf(
                QuestionOption("Redis", "Shared by all replicas; adds a dependency on the existing cache"),
                QuestionOption("Postgres", "No new infra; one UPSERT per attempt"),
                QuestionOption("In memory", "Per replica; simplest, but limits multiply"),
            )),
        )))

        // Plan
        id = "t-settings"
        add(id, user("What's wrong with the v1 settings format?", now - 27 * m))
        add(id, tool("read", "Read", "src/settings/defaults.ts"))
        add(id, assistant("Three things hold it back:\n\n- **It's flat.** 23 keys at one level, so `theme`, `accent` and `fontSize` sit beside `emailDigest` and `pushQuiet`.\n- **No version.** Nothing in the stored blob says which format it is, so every change so far has been a guess at load time.\n- **Defaults live in two places**, `defaults.ts` and the settings screen, and they already disagree on `fontSize`.\n\nGrouping them into `appearance` and `notifications` with a version field fixes all three.").copy(at = now - 26 * m))
        add(id, user("Plan the migration of user settings to the v2 schema. Don't change anything yet.", now - 20 * m))
        add(id, tool("read", "Read", "src/settings/schema.ts"))
        add(id, tool("read", "Read", "src/settings/migrate.ts"))
        add(id, tool("search", "Search", "\"settings.v1\" in src/"))
        add(id, assistant("`settings.v1` is read in 11 places, 9 of them only for the theme. The stored settings carry no version, so the migration tells the two shapes apart by their keys, and nothing is lost if it runs twice. Here is the plan; nothing changes until you approve it."))
        add(id, Item("rr-plan", kind = "plan", request_id = "r-plan", state = "pending",
            markdown = "## Migrate settings to v2\n\n1. Add `SettingsV2` with the nested `appearance` and `notifications` groups\n2. Write `migrateV1toV2()` with defaults for the 4 new keys\n3. Run it on load, keep a `settings.v1.bak` copy for one release\n4. Update the 11 call sites that read `settings.theme` directly\n5. Tests: round-trip every v1 fixture through the migration"))

        // Several questions at once
        id = "t-quiz"
        add(id, user("Set up a release pipeline for the API: build, test, tag and publish.", now - 3 * m))
        add(id, assistant("A few choices before I write it."))
        add(id, Item("rr-quiz", kind = "question", request_id = "r-quiz", state = "pending", questions = quiz))

        // Failed
        id = "t-vite"
        add(id, user("Upgrade to Vite 7 and fix whatever breaks.", now - 40 * m))
        add(id, tool("edit", "Edit", "package.json", added = 6, removed = 6))
        add(id, tool("command", "Run", "pnpm install"))
        add(id, tool("edit", "Edit", "vite.config.ts", added = 14, removed = 9))
        add(id, tool("command", "Run", "pnpm build", "failed", out = "src/env.d.ts:3:1 - error TS2304: Cannot find name 'ImportMetaEnv'.\nsrc/main.ts:12:7 - error TS2339\nsrc/router.ts:40:3 - error TS2345\n\nFound 3 errors."))
        add(id, error("Build failed: 3 type errors in src/env.d.ts, src/main.ts and src/router.ts"))
        add(id, turnEnd(188, now - 40 * m + 188_000))
        add(id, changes(file("package.json", "modified", 6, 6), file("pnpm-lock.yaml", "modified", 412, 389),
            file("vite.config.ts", "modified", 14, 9), file("src/legacy/polyfills.ts", "deleted", 0, 48),
            file("public/og.png", "modified", 0, 0, binary = true)))

        // Working (pinned)
        id = "t-inbox"
        add(id, user("Snoozed threads should come back to the inbox early when they need the user: an approval, a question, a failure or a finished turn. Make it work and test it.", now - 6 * m))
        add(id, reasoning("Section is computed in Thread::own_section. Snoozed wins over needs_you today."))
        add(id, tool("read", "Read", "crates/trek-core/src/store.rs"))
        add(id, tool("search", "Search", "\"Section::Snoozed\" in crates/"))
        add(id, tool("read", "Read", "crates/trek-app/src/sidebar.rs"))
        add(id, assistant("`own_section` returns **Snoozed** before it checks `needs_you()`, so a snoozed thread with a pending approval stays hidden. I'll check needs-you first and add a `raised_hand` flag so the sidebar can flash the row when it wakes."))
        add(id, subAgentRow(codex, "GPT-5.6 Sol: Review the inbox section rules", "Running · Read crates/trek-app/src/sidebar.rs", "running", "t-inbox-review"))
        add(id, subAgentRow(claude, "Find every place that reads snoozed_until", "Searching for snoozed_until · 4 steps", "running"))
        add(id, subAgentRow(claude, "Check the sidebar's empty state copy", "Done · 6 steps", "done"))
        add(id, tool("edit", "Edit", "crates/trek-core/src/store.rs", added = 18, removed = 4))
        add(id, tool("edit", "Edit", "crates/trek-app/src/sidebar.rs", added = 22, removed = 6))
        add(id, tool("command", "Run", "cargo test -p trek-core inbox", "running"))

        // Other working threads
        id = "t-offline"
        add(id, user("Show a banner when the Mac is unreachable and queue sends until it's back.", now - 3 * m))
        add(id, tool("read", "Read", "Fieldnotes/Sync/Connection.swift"))
        add(id, tool("edit", "Write", "Fieldnotes/Views/OfflineBanner.swift", added = 64, removed = 0))
        add(id, tool("edit", "Edit", "Fieldnotes/Views/RootView.swift", "running", added = 8, removed = 2))
        id = "t-profile"
        add(id, user("Scrolling a 3,000-item transcript drops frames. Profile it and tell me where the time goes before changing anything.", now - 12 * m))
        add(id, tool("command", "Run", "cargo build --release -p trek-app"))
        add(id, tool("read", "Read", "crates/trek-app/src/thread_view.rs"))
        add(id, subAgentRow(claude, "Sonnet 5.5: Benchmark the scroll path", "Needs you · Run cargo bench", "needs_you", "t-profile-bench"))
        add(id, subAgentRow(codex, "layout timer", "Running cargo bench -p trek-app · 3 steps", "running"))
        id = "t-profile-bench"
        add(id, user("Benchmark scrolling a 3,000-item transcript and report the frame times.", now - 4 * m))
        add(id, reasoning("There's a criterion bench for the transcript. Running it gives the frame times."))
        add(id, tool("read", "Read", "crates/trek-app/benches/transcript_scroll.rs"))
        add(id, Item("rr-bench", kind = "approval", request_id = "r-bench", title = "Run command",
            detail = "cargo bench -p trek-app --bench transcript_scroll", state = "pending"))
        id = "t-background"
        add(id, user("Start the web app with the API proxy on and check /api/health answers through it.", now - 61 * m))
        add(id, tool("edit", "Edit", "web/vite.config.ts", added = 24, removed = 2))
        add(id, tool("command", "Run", DEV_COMMAND, out = "Command running in background with ID: bash_1. Output is being written to: /tmp/bash_1.log"))
        add(id, tool("command", "Run", "curl -s localhost:5173/api/health", out = "{\"ok\":true}"))
        add(id, assistant("The dev server is up on http://localhost:5173 with the proxy on: `/api/health` answers `{\"ok\":true}` through it. It keeps running in the background while you try the app."))
        add(id, turnEnd(52))
        id = "t-docs"
        add(id, user("Add a dark theme to the docs site that follows the system setting.", now - 1 * m))
        add(id, tool("edit", "Edit", "docs/.vitepress/theme/style.css", added = 31, removed = 14))
        add(id, tool("command", "Run", "pnpm build", "running"))

        // Finished
        id = "t-tailscale"
        add(id, user("When Tailscale is up, put the tailnet address in the pairing QR instead of the LAN one.", now - 30 * m))
        add(id, tool("command", "Run", "tailscale ip -4"))
        add(id, tool("edit", "Edit", "crates/trek-remote/src/pairing.rs", added = 41, removed = 3))
        add(id, tool("edit", "Write", "crates/trek-remote/tests/pairing.rs", added = 13, removed = 0))
        add(id, tool("command", "Run", "cargo test -p trek-remote", out = "test result: ok. 37 passed; 0 failed"))
        add(id, assistant("Done. The QR now prefers the **tailnet address** (`100.x` or the MagicDNS name) when `tailscale status` reports the Mac online, and falls back to the LAN address otherwise.\n\n- `advertise_address()` picks the address\n- The QR text shows which network it uses\n- 3 new tests cover both paths and a stopped Tailscale"))
        add(id, turnEnd(412, now - 30 * m + 412_000))
        add(id, changes(file("crates/trek-remote/src/pairing.rs", "modified", 41, 3), file("crates/trek-remote/tests/pairing.rs", "added", 13, 0),
            file("crates/trek-remote/src/address.rs", "renamed", 6, 2, from = "crates/trek-remote/src/lan.rs")))

        id = "t-release"
        add(id, user("Draft release notes for 0.3.3 from the commits since 0.3.2.", now - 27 * 60 * m))
        add(id, tool("command", "Run", "git log v0.3.2..HEAD --oneline"))
        add(id, assistant("## Trek 0.3.3\n\n- **Reports parked by a quit stay parked** through later launches\n- Agent updates wait for background work to finish\n- Notes are told on delivery\n\nWant me to add the commit links?"))
        add(id, turnEnd(41, now - 27 * 60 * m + 41_000))
        add(id, changes(file("CHANGELOG.md", "modified", 48, 2)))

        id = "t-worktree"
        add(id, user("What does the worktree cleanup job actually delete?", now - 3 * 60 * m))
        add(id, tool("read", "Read", "src/jobs/worktree_gc.rs"))
        add(id, assistant("It removes worktrees whose branch was **merged** into the default branch more than 7 days ago, and never touches one with uncommitted changes."))
        add(id, turnEnd(18, now - 3 * 60 * m + 18_000))

        for (tid in listOf("t-tokio", "t-onboarding")) {
            add(tid, user(threads.first { it.id == tid }.title, now - 30 * 60 * m))
            add(tid, tool("command", "Run", "cargo update -p tokio"))
            add(tid, assistant("Done, and the build is clean."))
            add(tid, turnEnd(64, now - 30 * 60 * m + 64_000))
        }

        id = "t-chat"
        add(id, user("Our new cat is grey with one white paw. Suggest a few names.", now - 6 * m))
        add(id, assistant("A few that suit a grey cat with one white paw: **Sock**, **Pewter**, **Mitt**, **Smoke** and **Earl Grey**."))
        add(id, turnEnd(6, now - 6 * m + 6_000))

        id = "t-waiting"
        add(id, user("Audit our dependencies for known advisories; use sub-agents for the big crates.", now - 8 * m))
        add(id, assistant("I've started two sub-agents on the largest crates and will report when they're done."))
        add(id, turnEnd(40, now - 8 * m + 40_000))

        id = "t-markdown"
        add(id, user("Finish the session cache: make it survive a restart, then tell me what's left.", now - 12 * m))
        add(id, notice("Compacted the conversation so far: 96K tokens freed."))
        add(id, reasoning("Write the cache on shutdown, read it on boot, and drop entries whose rotation moved."))
        add(id, tool("read", "Read", "src/session/cache.rs"))
        add(id, tool("edit", "Edit", "src/session/cache.rs", added = 64, removed = 9))
        add(id, tool("edit", "Edit", "src/main.rs", added = 12, removed = 2))
        add(id, tool("command", "Run", "cargo test -p session", out = "test result: ok. 18 passed; 0 failed"))
        add(id, assistant(MARKDOWN_ANSWER))
        add(id, turnEnd(318, now - 6 * m))

        id = "t-wrap"
        add(id, user("Merge onboarding, then tell me where the release stands.", now - 9 * m))
        add(id, assistant(WRAP_ANSWER))
        add(id, turnEnd(1_412, now - 2 * m))
    }

    companion object {
        /** The command `t-background` left running: a dev server, started from its folder. */
        private const val DEV_COMMAND = "cd \"/Users/sam/Developer/Fieldnotes/web\" && npm run dev -- --port 5173"

        fun monogram(name: String): String {
            val words = name.split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
            return when (words.size) {
                0 -> "·"
                1 -> words[0].take(2).uppercase()
                else -> "${words[0].take(1)}${words[1].take(1)}".uppercase()
            }
        }

        val quiz = listOf(
            Question("CI", "Which CI should run the release?", listOf(
                QuestionOption("GitHub Actions", "Where the tests already run"),
                QuestionOption("Buildkite", "The self-hosted agents, faster for Rust"),
                QuestionOption("Both", "Build on Buildkite, publish from Actions"))),
            Question("Trigger", "What starts a release?", listOf(
                QuestionOption("A tag", "Push v1.2.3 and it goes"),
                QuestionOption("A button", "Run the workflow by hand"),
                QuestionOption("Every merge to main", "Continuous delivery"))),
            Question("Targets", "Which targets should it build?", listOf(
                QuestionOption("Linux x86-64", "The servers"),
                QuestionOption("Linux arm64", "The Graviton fleet"),
                QuestionOption("macOS", "For local runs"),
                QuestionOption("Windows", "Nobody asked yet")), multi = true),
            Question("Publish", "Where should the artefacts go?", listOf(
                QuestionOption("GitHub Releases", "Next to the tag"),
                QuestionOption("S3", "The internal bucket"),
                QuestionOption("A container registry", "As an image")), multi = true),
        )

        const val MARKDOWN_ANSWER = """**Done**
The session cache survives a restart: it's written to `cache/sessions.bin` on shutdown and read back on boot.

**Still to do**
Nothing.

## What changed

1. Write the cache on shutdown, only entries read in the last hour, at most `10_000` of them.
2. Read it back on boot, before the first request:

```rust
let cache = SessionCache::load(&path).unwrap_or_default();
```

3. Drop an entry whose rotation counter moved.

| Cold start | Before | After |
|---|---:|---:|
| First request | 412 ms | 38 ms |
| p99, first minute | 2.1 s | 61 ms |
| Postgres queries | 9,400 | 210 |

> A cold cache after a deploy sent every request to Postgres at once. Now the first requests after a boot are served from the file."""

        const val WRAP_ANSWER = """**Done**
- **Onboarding is merged** (PR #117). It passed CI and the live checks on macOS, Windows and Linux. Measured on the same script before and after:

| From first launch | Before | After |
|---|---|---|
| Screens to a ready composer | 10 | 2 |
| Clicks to a ready composer | 9 | 1 |
| Actions to a first answer | 11 | 3 |
| Permission prompts on the way | one step listing 7 | 0 |

- **Get started opens a thread** with the composer ready, on the best agent already signed in.
- **Each permission is asked for when a feature first needs it,** with a one-line reason.

**Still to do**
- **Release 0.4.72:** CI and the live checks are running on main now. When they pass, I'll start the release workflow."""
    }
}
