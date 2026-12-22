package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Integrations
import dev.trek.mobile.model.connected
import dev.trek.mobile.model.signInLine
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.CatalogAsk
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ConnectionRow
import dev.trek.mobile.proto.ServerState
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.form.AfterTile
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.RowBody
import dev.trek.mobile.ui.form.RowInsets
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.field
import dev.trek.mobile.ui.form.link
import dev.trek.mobile.ui.form.mainButton
import dev.trek.mobile.ui.form.toggle
import dev.trek.mobile.ui.form.webLink
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Does `action` under `page`'s name, with its sign-in here if it leads to one, and says how it went. */
internal fun Integrations.connect(
    model: AppModel, page: String, action: ConnectionAction, browser: SignInBrowser, said: String? = null, then: () -> Unit = {},
) = start(page, action) {
    val before = connections.value.value
    val went = connect(action, browser)
    model.say(went, before, said)
    if (went.why == null) then()
}

/** Asked for now, and again every two seconds while one is being checked or signed in to. */
@Composable
internal fun KeepConnections(state: Integrations, connected: Boolean, moving: Boolean) {
    WhileShown(state, connected) { if (connected) state.loadConnections() }
    WhileShown(state, moving) {
        while (moving) {
            delay(2_000)
            state.loadConnections()
        }
    }
}

/**
 * The computer's Settings › Connections: every server Trek's agents can reach with how it stands,
 * the accounts of those that take several, each one's page, and Add from the catalog.
 */
@Composable
fun ConnectionsPage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.connections.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val browser = signInTab(model)
    var removing by remember { mutableStateOf<ConnectionRow?>(null) }
    if (host == null) return FormPage("Connections", nav::pop) {}
    val list = asked.value
    val underWay = doing[LIST]?.takeIf { it.busy }?.action
    KeepConnections(state, host.connected, list?.moving == true)

    // An account goes on or off by its own name: also while another is being added.
    fun act(action: ConnectionAction) =
        state.connect(model, if (action is ConnectionAction.AccountOn) "$LIST-on-${action.name}" else LIST, action, browser)

    FormPage("Connections", nav::pop, subtitle = host.name, large = true) {
        list?.groups?.forEach { g -> connectionGroup(model, nav, host, state.signsInHere, g, underWay) { act(it) } }
        // With only accounts connected there's nothing else to list.
        if (list == null || list.single.isNotEmpty() || list.groups.isEmpty()) section(
            if (list?.groups?.isEmpty() == false) "Other apps" else "Connections",
            "Apps and services the agents on ${host.name} can use. Sign-ins and keys stay on ${host.name}.", key = "servers",
        ) {
            if (list == null) machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadConnections() } }
            else {
                if (list.servers.isEmpty()) words("Nothing connected on ${host.name} yet.")
                list.single.forEach { r ->
                    raw("server-${r.name}", AfterTile, closesAtText = true) {
                        Swipeable(
                            listOf(
                                SwipeAction("Remove", Trek.colors.danger) { removing = r },
                                SwipeAction(if (r.on) "Turn off" else "Turn on", Trek.colors.muted) { state.connect(model, "$LIST-on-${r.name}", ConnectionAction.SetOn(r.name, !r.on), browser) },
                            ),
                        ) {
                            RowBody({ nav.push(place(Places.CONNECTION, hostId, r.name)) }, true, "server-${r.name}", RowInsets) {
                                IntegrationLogo(model, hostId, r.logo, r.entry, r.title, modifier = Modifier.alpha(if (r.on) 1f else 0.5f))
                                Spacer(Modifier.width(12.dp))
                                Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                    val c = Trek.colors
                                    Text(r.title, style = TrekType.body, color = c.text)
                                    // Where it is, for one added by its address: the catalog's own go by their name.
                                    if (r.entry == null && !r.summary.isNullOrEmpty()) {
                                        Text(r.summary, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                    StateLine(r.words, r.state.tint(c))
                                }
                                Chevron()
                            }
                        }
                    }
                }
            }
        }
        if (list != null) section(key = "add") {
            link("Add from the catalog…", "Google Workspace, Microsoft 365, GitHub, Notion and more", R.drawable.ic_plus, tag = "add-connection") {
                nav.push(place(Places.CATALOG, hostId))
            }
        }
    }
    removing?.let { r ->
        Confirm("Remove ${r.title}?", "Trek forgets it, and its sign-in and keys on ${host.name}.", "Remove", { removing = null }) {
            // By its own name, so it goes also while an account is being added.
            state.connect(model, "$LIST-remove-${r.name}", ConnectionAction.Remove(r.name), browser, "Removed ${r.title}")
        }
    }
}

/** What the list of connections does, by name. */
private const val LIST = "connections"

/**
 * One server's page: how it stands, its sign-in (here, with a code, or in the computer's browser),
 * its keys again, on and off, check again, remove.
 */
@Composable
fun ConnectionPage(model: AppModel, nav: Nav, hostId: String, name: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.connections.collectAsStateWithLifecycle()
    val catalog by state.catalog.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val browser = signInTab(model)
    val page = "connection-$name"
    val busy = doing[page]?.busy == true
    var values by remember { mutableStateOf(emptyList<String>()) }
    var removing by remember { mutableStateOf(false) }
    if (host == null) return FormPage(name, nav::pop) {}
    val list = asked.value
    val row = list?.servers?.firstOrNull { it.name == name }
    val entry = catalog.value?.entry(row?.entry)
    KeepConnections(state, host.connected, row?.state?.moving == true)
    LaunchedEffect(host.connected) { if (host.connected) state.loadCatalog() }
    DisposableEffect(Unit) { onDispose { values = emptyList() } }

    fun act(action: ConnectionAction, said: String? = null, then: () -> Unit = {}) = state.connect(model, page, action, browser, said, then)

    FormPage(row?.title ?: name, nav::pop) {
        if (row == null) {
            if (list != null) section { words("$name is no longer on ${host.name}.") }
            return@FormPage
        }
        section(footer = row.summary, key = "state") {
            row("who", 74.dp) {
                IntegrationLogo(model, hostId, row.logo, row.entry, row.title, size = 44.dp)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(row.title, style = TrekType.headline, color = Trek.colors.text)
                    StateLine(row.words, row.state.tint(Trek.colors), whole = true)
                }
            }
            if (!row.detail.isNullOrEmpty()) row("detail") {
                SelectionContainer {
                    Text(row.detail, style = TrekType.subheadline, color = if (row.state == ServerState.error) Trek.colors.failed else Trek.colors.muted)
                }
            }
            toggle("On", row.on, enabled = !busy, key = "on", tag = "connection-on") { act(ConnectionAction.SetOn(row.name, it)) }
        }
        if (row.state == ServerState.signing_in && !busy) signInStep(host.name, row.sign_in) { act(ConnectionAction.CancelSignIn(row.name)) }
        // While it's being signed in to here, its button stays and spins.
        when (if (busy && doing[page]?.action is ConnectionAction.SignIn) "sign_in" else row.next.kind) {
            "sign_in" -> section(
                footer = if (entry?.access?.kind == "device_code") "You get a code to enter on its page, from here." else signInLine(host.name, state.signsInHere),
                key = "sign-in",
            ) {
                mainButton("Sign in", busy = busy, tag = "sign-in") { act(ConnectionAction.SignIn(row.name)) }
            }
            "add_key" -> {
                val takes = model.takesSecrets(hostId)
                // What a new key is asked as: the catalog's secret asks, or one key.
                val asks = entry?.asks.orEmpty().filter { it.secret == true }.ifEmpty { listOf(CatalogAsk("Key", secret = true)) }
                section(row.next.from?.let { "Key from $it" } ?: "Key", secretsLine(host, takes), key = "key") {
                    asks.forEachIndexed { i, ask ->
                        field(ask.label, values.at(i), "key-$i", secret = true, tag = "key-$i") { values = values.with(i, it) }
                    }
                    action("Save to ${host.name}", enabled = !busy && takes && values.any { it.isNotBlank() }, tag = "save-key") {
                        val typed = asks.indices.map { values.at(it).trim() }
                        values = emptyList()
                        act(ConnectionAction.SetValues(row.name, typed), "Saved")
                    }
                    pairAgain(takes) { nav.push(Screen.ScanAgain(host.name)) }
                }
            }
            "sign_out" -> section(key = "sign-out") {
                action("Sign out", destructive = true, enabled = !busy) { act(ConnectionAction.SignOut(row.name), "Signed out of ${row.title}") }
            }
        }
        section(key = "more") {
            row.another?.let { group ->
                action("Add account", enabled = !busy, label = "Add another ${row.title} account") { act(ConnectionAction.AddAccount(group)) }
            }
            action("Check again", enabled = !busy && !row.state.moving) { act(ConnectionAction.Check(row.name)) }
            entry?.docs?.let { webLink("About ${row.title}", it) }
            action("Remove", destructive = true, enabled = !busy, tag = "remove-connection") { removing = true }
        }
    }
    if (removing) Confirm("Remove ${row?.title ?: name}?", "Trek forgets it, and its sign-in and keys on ${host.name}.", "Remove", { removing = false }) {
        act(ConnectionAction.Remove(name), "Removed ${row?.title ?: name}") { nav.close(place(Places.CONNECTION, hostId, name)) }
    }
}

/** What's typed in the fields of a page, by place. */
internal fun List<String>.at(i: Int): String = getOrNull(i).orEmpty()
internal fun List<String>.with(i: Int, value: String): List<String> = List(maxOf(size, i + 1)) { if (it == i) value else at(it) }
