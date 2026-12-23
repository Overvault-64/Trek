package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.CatalogAccess
import dev.trek.mobile.proto.CatalogAsk
import dev.trek.mobile.proto.CatalogCategory
import dev.trek.mobile.proto.CatalogEntry
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ConnectionAccount
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ConnectionAdding
import dev.trek.mobile.proto.ConnectionApp
import dev.trek.mobile.proto.ConnectionCatalog
import dev.trek.mobile.proto.ConnectionGroup
import dev.trek.mobile.proto.ConnectionRow
import dev.trek.mobile.proto.ConnectionStep
import dev.trek.mobile.proto.ConnectionsList
import dev.trek.mobile.proto.DoConnectionAction
import dev.trek.mobile.proto.GetConnectionCatalog
import dev.trek.mobile.proto.GetConnections
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ServerState
import dev.trek.mobile.proto.SignInStep
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/**
 * The demo computer's connections: one in every state, two Google accounts, and the catalog's
 * familiar entries. Checks and sign-ins finish by themselves after a moment, and nothing typed for
 * a key is kept. `clock`: milliseconds, for tests.
 */
class DemoConnections(private val clock: () -> Long = System::currentTimeMillis) {
    private var counter = 0
    private var hasClient = false
    private val checking = mutableMapOf<String, Long>()
    private val signing = mutableMapOf<String, Long>()
    private class Adding(val since: Long, val apps: List<String>)
    private val adding = linkedMapOf<String, Adding>()

    private val servers = mutableListOf(
        ConnectionRow("github", "github", "GitHub", "Issues, pull requests and code", true, true, ServerState.connected, "Connected", next = ConnectionStep("sign_out")),
        ConnectionRow("microsoft-365", "microsoft-365", "Microsoft 365", "Outlook, Teams, OneDrive", true, true, ServerState.needs_sign_in, SIGN_IN, next = ConnectionStep("sign_in")),
        ConnectionRow("brave-search", "brave-search", "Brave Search", "Web search", on = true, state = ServerState.needs_key, words = "Needs its key", next = ConnectionStep("add_key", "brave.com")),
        ConnectionRow("notion", "notion", "Notion", "Pages and databases", true, false, ServerState.off, "Off", next = ConnectionStep("none")),
    )
    private var google = ConnectionGroup(
        "google", "Google", can_add = true,
        accounts = listOf(account("gmail", "maya@example.com"), account("gmail-2", "maya@studio.example.com", setOf("googleslides"))),
    )

    fun list() = ConnectionsList(servers.toList(), if (google.accounts.isEmpty() && google.adding.isEmpty()) emptyList() else listOf(google))

    fun catalog(): ConnectionCatalog {
        val added = servers.mapNotNull { it.entry }.toSet()
        return ConnectionCatalog(
            CATEGORIES, LISTED.map { e ->
                e.copy(added = e.id in added, access = if (e.access.kind == "own_client") e.access.copy(has_client = hasClient) else e.access)
            },
            listOf("google-workspace", "microsoft-365", "github", "notion"),
        )
    }

    fun answer(m: ClientMessage): ServerMessage? = when (m) {
        is GetConnections -> { settle(); reply("connections", list()) }
        is GetConnectionCatalog -> reply("connection_catalog", catalog())
        is DoConnectionAction -> { act(m.action); reply("connections", list()) }
        else -> null
    }

    private fun act(a: ConnectionAction) {
        when (a) {
            is ConnectionAction.Add -> {
                val e = LISTED.firstOrNull { it.id == a.entryId } ?: throw RequestFailed("That isn't in the catalog", "not_found")
                if (servers.any { it.entry == e.id }) throw RequestFailed("${e.name} is already added", "conflict")
                e.asks.orEmpty().forEachIndexed { i, ask ->
                    if (ask.optional != true && a.values.getOrNull(i).isNullOrEmpty()) throw RequestFailed("${ask.label} is needed", "bad_request")
                }
                servers += row(e)
            }
            is ConnectionAction.Remove -> servers.removeAll { it.name == a.name }
            is ConnectionAction.SetOn ->
                if (a.on) check(a.name) { it.copy(on = true) } else server(a.name) { it.copy(on = false, state = ServerState.off, words = "Off") }
            is ConnectionAction.SignIn -> {
                signing[a.name] = clock()
                server(a.name) {
                    it.copy(
                        state = ServerState.signing_in, words = "Signing in…", next = ConnectionStep("cancel"),
                        sign_in = if (it.entry == "microsoft-365") SignInStep("https://microsoft.com/devicelogin", "K7QF-2XMB") else BROWSER,
                    )
                }
            }
            is ConnectionAction.CancelSignIn -> {
                signing -= a.name
                server(a.name) { it.copy(state = ServerState.needs_sign_in, words = SIGN_IN, sign_in = null, next = ConnectionStep("sign_in")) }
            }
            is ConnectionAction.SignOut -> server(a.name) { it.copy(state = ServerState.needs_sign_in, words = "Signed out", next = ConnectionStep("sign_in")) }
            is ConnectionAction.Check -> check(a.name) { it }
            is ConnectionAction.SetClient -> {
                hasClient = true
                val e = LISTED.firstOrNull { it.id == a.entryId }
                if (e != null && servers.none { it.entry == e.id }) {
                    servers += row(e).copy(state = ServerState.signing_in, words = "Signing in…", next = ConnectionStep("cancel"), sign_in = BROWSER)
                    signing[e.id] = clock()
                }
            }
            is ConnectionAction.SetValues -> {
                if (a.values.all { it.isEmpty() }) throw RequestFailed("Type its key first", "bad_request")
                check(a.name) { it.copy(detail = null) }
            }
            is ConnectionAction.AddAccount -> {
                val key = "google+${++counter}"
                adding[key] = Adding(clock(), a.apps)
                google = google.copy(adding = google.adding + ConnectionAdding(key, WAITING, sign_in = BROWSER))
            }
            is ConnectionAction.RetryAccount -> again(a.key)
            is ConnectionAction.OtherClient -> again(a.key)
            is ConnectionAction.CancelAccount -> {
                adding -= a.key
                signing -= a.key
                google = google.copy(adding = google.adding.filter { it.key != a.key })
                account(a.key) { it.copy(state = ServerState.connected, words = null, sign_in = null, key = null) }
            }
            is ConnectionAction.AccountOn -> account(a.name) { x ->
                x.copy(on = a.on, state = if (a.on) ServerState.connected else ServerState.off, apps = x.apps?.map { it.copy(on = a.on) })
            }
            is ConnectionAction.AppOn -> account(a.name) { x ->
                val apps = x.apps?.map { if (it.entry == a.entryId) it.copy(on = a.on) else it }
                x.copy(apps = apps, on = apps?.any { it.on } ?: false)
            }
            is ConnectionAction.AccountSignIn -> {
                signing[a.name] = clock()
                account(a.name) { it.copy(state = ServerState.signing_in, words = WAITING, key = it.name, sign_in = BROWSER) }
            }
            is ConnectionAction.CheckAccount -> Unit
            is ConnectionAction.RemoveAccount -> google = google.copy(accounts = google.accounts.filter { it.name != a.name })
        }
    }

    /** Checks and sign-ins finish a few seconds after they start, as the computer's do. */
    private fun settle() {
        val now = clock()
        fun MutableMap<String, Long>.over(ms: Long) = filterValues { now - it > ms }.keys.toList().onEach { remove(it) }
        for (name in checking.over(2_000)) server(name) {
            it.copy(state = ServerState.connected, words = "Connected", next = ConnectionStep(if (it.remote == true) "sign_out" else "none"))
        }
        for (name in signing.over(12_000)) {
            server(name) { it.copy(state = ServerState.connected, words = "Connected", sign_in = null, next = ConnectionStep("sign_out")) }
            account(name) { it.copy(state = ServerState.connected, words = null, sign_in = null, key = null) }
        }
        for ((key, it) in adding.filterValues { now - it.since > 12_000 }) {
            adding -= key
            val n = ++counter
            val without = if (it.apps.isEmpty()) emptySet() else APPS.map { a -> a.first }.toSet() - it.apps.toSet()
            google = google.copy(
                adding = google.adding.filter { a -> a.key != key },
                accounts = google.accounts + account("gmail-${n + 2}", "maya.$n@example.com", without),
            )
        }
    }

    private fun again(key: String) { adding[key]?.let { adding[key] = Adding(clock(), it.apps) } }

    private fun check(name: String, change: (ConnectionRow) -> ConnectionRow) {
        checking[name] = clock()
        server(name) { change(it).copy(state = ServerState.checking, words = "Checking…") }
    }

    private fun server(name: String, change: (ConnectionRow) -> ConnectionRow) = servers.replaceAll { if (it.name == name) change(it) else it }

    private fun account(name: String, change: (ConnectionAccount) -> ConnectionAccount) {
        google = google.copy(accounts = google.accounts.map { if (it.name == name) change(it) else it })
    }

    private inline fun <reified T> reply(type: String, value: T) = ServerMessage.Reply(type, null, wireJson.encodeToJsonElement(value).jsonObject)

    private companion object {
        const val SIGN_IN = "Sign in to use it"
        const val WAITING = "Waiting for you in the browser"
        val BROWSER = SignInStep("https://accounts.google.com/")
        val APPS = listOf(
            "gmail" to "Gmail", "googledrive" to "Drive", "googledocs" to "Docs", "googlesheets" to "Sheets", "googleslides" to "Slides", "googlecalendar" to "Calendar",
        )

        fun account(name: String, address: String, without: Set<String> = emptySet()) = ConnectionAccount(
            name, address, on = true, state = ServerState.connected, next = ConnectionStep("none"),
            apps = APPS.map { (entry, title) -> ConnectionApp(entry, title, on = entry !in without) }, connections = listOf(name),
        )

        fun row(e: CatalogEntry): ConnectionRow {
            val signs = e.access.kind in setOf("sign_in", "device_code", "own_client")
            return ConnectionRow(
                e.id, e.id, e.name, e.about, signs, true, if (signs) ServerState.needs_sign_in else ServerState.connected,
                if (signs) SIGN_IN else "Connected", next = ConnectionStep(if (signs) "sign_in" else "none"),
            )
        }

        val CATEGORIES = listOf(
            CatalogCategory("work", "Work"), CatalogCategory("dev", "Developer"), CatalogCategory("search", "Search and web"), CatalogCategory("notes", "Notes and docs"),
        )

        /** Each entry with its real page, so "About" in the demo opens something. */
        fun entry(id: String, name: String, about: String, category: String, page: String, access: CatalogAccess, vararg asks: CatalogAsk) =
            CatalogEntry(id, name, about, category, page, docs = page, access = access, asks = asks.toList().ifEmpty { null })

        val LISTED = listOf(
            entry(
                "google-workspace", "Google Workspace", "Gmail, Calendar, Drive and Docs", "work", "https://workspace.google.com/",
                CatalogAccess(
                    "own_client", vendor = "google", vendor_name = "Google", console = "https://console.cloud.google.com/apis/credentials",
                    steps = listOf("Make an OAuth client of type Desktop app.", "Copy its client ID and secret here."),
                    otherwise = "Every Google connection uses the same client.",
                ),
            ),
            entry("microsoft-365", "Microsoft 365", "Outlook, Teams, OneDrive", "work", "https://www.microsoft.com/microsoft-365", CatalogAccess("device_code")),
            entry("slack", "Slack", "Channels and messages", "work", "https://slack.com/", CatalogAccess("sign_in")),
            entry("linear", "Linear", "Issues and projects", "work", "https://linear.app/", CatalogAccess("sign_in")),
            entry("github", "GitHub", "Issues, pull requests and code", "dev", "https://github.com/", CatalogAccess("sign_in")),
            entry("sentry", "Sentry", "Errors and releases", "dev", "https://sentry.io/", CatalogAccess("sign_in")),
            entry("supabase", "Supabase", "Databases and auth", "dev", "https://supabase.com/", CatalogAccess("token", from = "supabase.com"), CatalogAsk("Access token", "From Account › Access Tokens", secret = true)),
            entry("brave-search", "Brave Search", "Web search", "search", "https://brave.com/search/api/", CatalogAccess("token", from = "brave.com"), CatalogAsk("API key", "From api-dashboard.search.brave.com", secret = true)),
            entry("fetch", "Fetch", "Reads web pages for the agents", "search", "https://github.com/modelcontextprotocol/servers/tree/main/src/fetch", CatalogAccess("open")),
            entry("notion", "Notion", "Pages and databases", "notes", "https://www.notion.com/", CatalogAccess("sign_in")),
            entry("obsidian", "Obsidian", "Your vault's notes", "notes", "https://obsidian.md/", CatalogAccess("open"), CatalogAsk("Vault folder", "~/Documents/Vault")),
        )
    }
}
