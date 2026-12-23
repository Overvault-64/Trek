package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ConnectionOutcome
import dev.trek.mobile.model.ConnectionSaid
import dev.trek.mobile.model.connected
import dev.trek.mobile.model.signInLine
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.CatalogAccess
import dev.trek.mobile.proto.CatalogEntry
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ServerState
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.form.AfterTile
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.Pick
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.field
import dev.trek.mobile.ui.form.hairline
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.mainButton
import dev.trek.mobile.ui.form.webLink
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** The catalog: search, categories, and each listed server with whether it's added. */
@Composable
fun CatalogPage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.catalog.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var query by rememberSaveable { mutableStateOf("") }
    var category by rememberSaveable { mutableStateOf<String?>(null) }
    if (host == null) return FormPage("Catalog", nav::pop) {}
    WhileShown(hostId, host.connected) { if (host.connected) state.loadCatalog() }
    val catalog = asked.value
    FormPage("Catalog", nav::pop, below = { CatalogSearch(query) { query = it } }, belowHeight = 52.dp) {
        if (catalog == null) return@FormPage section { machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadCatalog() } } }
        free("chips") {
            Row(
                Modifier.fillMaxWidth().stripLines(Trek.colors.hairline).padding(horizontal = 12.dp).horizontalScroll(rememberScrollState()).padding(vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                CategoryChip("All", category == null) { category = null }
                catalog.categories.forEach { CategoryChip(it.name, category == it.key) { category = it.key } }
            }
        }
        fun RowsScope.entries(list: List<CatalogEntry>) = list.forEach { e ->
            row(
                "entry-${e.id}", afterLogo(e.logo, AfterTile), { nav.push(place(if (e.group != null && !e.access.needsClient) Places.CATALOG_GROUP else Places.CATALOG_ENTRY, hostId, e.id)) },
                tag = "entry-${e.id}",
            ) {
                val c = Trek.colors
                IntegrationLogo(model, hostId, e.logo, e.id, e.name)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(e.name, style = TrekType.body, color = c.text)
                    Text(e.about, style = TrekType.footnote, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                if (e.added == true) Text("Added", style = TrekType.footnote, color = c.muted, modifier = Modifier.padding(start = 6.dp))
                Chevron()
            }
        }
        val found = catalog.search(query, category)
        if (query.isEmpty() && category == null) {
            val featured = catalog.featured.mapNotNull { catalog.entry(it) }
            if (featured.isNotEmpty()) section("Featured", key = "featured") { entries(featured) }
            catalog.categories.forEach { k ->
                val inIt = found.filter { it.category == k.key }
                if (inIt.isNotEmpty()) section(k.name, key = "category-${k.key}") { entries(inIt) }
            }
        } else section(key = "found") { if (found.isEmpty()) words("Nothing in the catalog matches.") else entries(found) }
    }
}

/** Chosen, its word is only heavier. */
@Composable
private fun CategoryChip(name: String, on: Boolean, onClick: () -> Unit) =
    GlassWord(name, onClick, on = on, style = TrekType.inter(15f, if (on) FontWeight.SemiBold else FontWeight.Normal))

/** A line over the strip and one under it, from edge to edge. */
private fun Modifier.stripLines(line: Color) = drawBehind {
    val w = 1.dp.toPx()
    drawLine(line, Offset(0f, w / 2), Offset(size.width, w / 2), w)
    drawLine(line, Offset(0f, size.height - w / 2), Offset(size.width, size.height - w / 2), w)
}

/** The catalog's search, under its bar as iOS draws one: a pill with the magnifier, and a clear once there are words. */
@Composable
private fun CatalogSearch(query: String, onQuery: (String) -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp).fillMaxWidth().height(44.dp)
            .background(c.text.copy(alpha = 0.07f), CircleShape).padding(start = 12.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(R.drawable.ic_magnifyingglass), null, tint = c.muted, modifier = Modifier.size(20.dp))
        Box(Modifier.weight(1f)) {
            if (query.isEmpty()) Text("Search the catalog", style = TrekType.body, color = c.muted, maxLines = 1)
            BasicTextField(
                query, onQuery, singleLine = true, textStyle = TrekType.body.copy(color = c.text), cursorBrush = SolidColor(c.text),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Search the catalog" }.testTag("catalog-search"),
            )
        }
        if (query.isNotEmpty()) Icon(
            painterResource(R.drawable.ic_xmark_circle_fill), "Clear", tint = c.muted,
            // Nothing here clips: a finger has 48 dp.
            modifier = Modifier.size(28.dp).clickable(remember { MutableInteractionSource() }, null, role = Role.Button) { onQuery("") }.padding(4.dp),
        )
    }
}

/** Its logo, name and line, over a listed server's page. */
private fun RowsScope.entryTop(model: AppModel, hostId: String, entry: CatalogEntry) = row("who", afterLogo(entry.logo, 74.dp, 31.dp)) {
    IntegrationLogo(model, hostId, entry.logo, entry.id, entry.name, size = 44.dp)
    Spacer(Modifier.width(14.dp))
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(entry.name, style = TrekType.headline, color = Trek.colors.text)
        Text(entry.about, style = TrekType.subheadline, color = Trek.colors.muted)
    }
}

/** How a listed server lets Trek in, in a line. `here`: its sign-in is done on this phone. `client`: the user's own is saved. */
internal fun CatalogAccess.line(name: String, here: Boolean, client: Boolean): String = when (kind) {
    "sign_in" -> if (here) signInLine(name, true) else "You sign in once it's added."
    "device_code" -> "You sign in with a code once it's added: here, or on $name."
    "open" -> "Nothing to sign in to."
    "token" -> from?.let { "It needs a key from $it." } ?: "It needs a key."
    "cli" -> login?.let { "It uses the sign-in of $it on $name." } ?: "It uses a sign-in on $name."
    "own_client" ->
        if (has_client == true || client) "You sign in ${if (here) "here" else "once it's added"}, with your own ${vendor_name ?: "app"} client."
        else "It signs in with your own ${vendor_name ?: "app"} client: set one up once, then every ${vendor_name ?: "such"} connection uses it."
    else -> ""
}

/** What's said once a listed server was added, whatever became of its sign-in; null when it wasn't added. */
internal fun ConnectionOutcome.added(entry: String, said: String): ConnectionSaid? = when {
    list == null -> null
    why != null -> ConnectionSaid(why, error = true)
    signIn == ConnectionOutcome.SignIn.Done -> ConnectionSaid("Signed in to $entry")
    signIn == ConnectionOutcome.SignIn.Closed -> ConnectionSaid("Added $entry, not signed in yet")
    else -> ConnectionSaid(said)
}

/** A listed server: what it is, how it lets Trek in, what it asks for, and Add. */
@Composable
fun CatalogEntryPage(model: AppModel, nav: Nav, hostId: String, entryId: String, route: String = Places.CATALOG_ENTRY, arg: String = entryId) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.catalog.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val browser = signInTab(model)
    val page = pageId()
    val busy = doing[page]?.busy == true
    val error = doing[page]?.error
    // What's typed outlives a turn of the phone, but for what's secret.
    var typed by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var secrets by remember { mutableStateOf(emptyList<String>()) }
    var clientId by rememberSaveable { mutableStateOf("") }
    var clientSecret by remember { mutableStateOf("") }
    var clientSaved by rememberSaveable { mutableStateOf(false) }
    if (host == null) return FormPage("", nav::pop) {}
    WhileShown(hostId, host.connected) { if (host.connected && state.catalog.value.value == null) state.loadCatalog() }
    DisposableEffect(Unit) { onDispose { secrets = emptyList(); clientSecret = "" } }
    val entry = asked.value?.entry(entryId)
        ?: return FormPage("", nav::pop) { section { machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadCatalog() } } } }
    val takes = model.takesSecrets(hostId)
    val asks = entry.asks.orEmpty()
    val asksSecret = asks.any { it.secret == true }
    fun value(i: Int) = (if (asks[i].secret == true) secrets else typed).at(i)
    val needsClient = entry.access.needsClient && !clientSaved
    val ready = !needsClient && asks.indices.all { asks[it].optional == true || value(it).isNotBlank() }

    // Added, whatever became of its sign-in, which the list shows; or not at all, and why.
    fun add(action: ConnectionAction, said: String) = state.start(page) {
        val went = state.connect(action, browser)
        val words = went.added(entry.name, said) ?: throw RequestFailed(went.why.orEmpty())
        if (action is ConnectionAction.SetClient) clientSaved = true
        secrets = emptyList()
        model.say(words, wait = went.why != null || went.signIn != ConnectionOutcome.SignIn.None)
        nav.close(place(route, hostId, arg))
        runCatching { state.loadCatalog() }
    }

    FormPage(entry.name, nav::pop) {
        section(key = "about") {
            entryTop(model, hostId, entry)
            words(entry.access.line(host.name, state.signsInHere, clientSaved), "access", { Trek.colors.text }, TrekType.subheadline)
            if (!entry.note.isNullOrEmpty()) words(entry.note, "note", style = TrekType.footnote)
            webLink("About ${entry.name}", entry.docs)
        }
        if (needsClient) section(
            "Your ${entry.access.vendor_name.orEmpty()} client",
            listOfNotNull(entry.access.otherwise, secretsLine(host, takes)).joinToString(" "), key = "client",
        ) {
            entry.access.steps.orEmpty().forEachIndexed { i, step ->
                row("step-$i") {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("${i + 1}.", style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = Trek.colors.muted)
                        Text(step, style = TrekType.subheadline, color = Trek.colors.text)
                    }
                }
            }
            entry.access.console?.let { webLink("Open ${it.toHttpUrlOrNull()?.host ?: "the console"}", it) }
            field("Client ID", clientId, "client-id", plain = true, tag = "client-id") { clientId = it }
            field("Client secret", clientSecret, "client-secret", secret = true, tag = "client-secret") { clientSecret = it }
            action("Save to ${host.name}", enabled = !busy && takes && clientId.isNotBlank() && clientSecret.isNotBlank(), tag = "save-client") {
                val vendor = entry.access.vendor ?: return@action
                // The computer keeps the client, adds the server and starts its sign-in: here, or in its browser.
                val action = ConnectionAction.SetClient(vendor, entry.id, clientId.trim(), clientSecret.trim())
                clientSecret = ""
                add(action, "Added ${entry.name}: finish signing in on ${host.name}")
            }
            pairAgain(takes) { nav.push(Screen.ScanAgain(host.name)) }
        }
        if (asks.isNotEmpty()) section("It asks for", if (asksSecret) secretsLine(host, takes) else null, key = "asks") {
            asks.forEachIndexed { i, ask ->
                row("ask-$i") {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        FormField(
                            ask.label + if (ask.optional == true) " (optional)" else "", value(i), { if (ask.secret == true) secrets = secrets.with(i, it) else typed = typed.with(i, it) },
                            secret = ask.secret == true, plain = true, tag = "ask-$i",
                        )
                        if (!ask.hint.isNullOrEmpty()) Text(ask.hint, style = TrekType.caption, color = Trek.colors.muted)
                    }
                }
            }
            if (asksSecret) pairAgain(takes) { nav.push(Screen.ScanAgain(host.name)) }
        }
        section(key = "add") {
            if (entry.added == true) words("Added")
            else mainButton("Add ${entry.name}", busy = busy, enabled = ready && (!asksSecret || takes), tag = "add-entry") {
                add(ConnectionAction.Add(entry.id, asks.indices.map { value(it).trim() }), "Added ${entry.name}")
            }
            error?.let { words(it, "error", { Trek.colors.failed }, TrekType.footnote) }
        }
    }
}

/**
 * One of a group's apps in the catalog (Gmail): in the accounts that are here, its switch; and
 * another account, for the apps picked, with one sign-in for them all.
 */
@Composable
fun CatalogGroupPage(model: AppModel, nav: Nav, hostId: String, entryId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.catalog.collectAsStateWithLifecycle()
    val connections by state.connections.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val browser = signInTab(model)
    val page = pageId()
    val busy = doing[page]?.busy == true
    val error = doing[page]?.error
    // Null until one is tapped: every app of the group.
    var chosen by rememberSaveable { mutableStateOf<List<String>?>(null) }
    if (host == null) return FormPage("", nav::pop) {}
    KeepConnections(state, host.connected, connections.value?.moving == true)
    WhileShown(hostId, host.connected) { if (host.connected && state.catalog.value.value == null) state.loadCatalog() }
    val catalog = asked.value
    val entry = catalog?.entry(entryId)
        ?: return FormPage("", nav::pop) { section { machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadCatalog() } } } }
    val apps = catalog.entries.filter { it.group == entry.group }.ifEmpty { listOf(entry) }
    val picked = (chosen ?: apps.map { it.id }).toSet()
    val accounts = connections.value?.group(entry.group)?.accounts.orEmpty()

    fun act(action: ConnectionAction, said: String? = null, then: () -> Unit = {}) = state.start(page) {
        val before = state.connections.value.value
        val went = state.connect(action, browser)
        // In its own time, also when this page has closed.
        state.start("catalog") { state.loadCatalog() }
        if (went.why != null) {
            model.say(ConnectionSaid(went.why, error = true, shown = false), wait = true)
            throw RequestFailed(went.why)
        }
        model.say(went, before, said)
        // A page that was closed leaves this one as it was.
        if (went.signIn != ConnectionOutcome.SignIn.Closed) then()
    }

    FormPage(entry.name, nav::pop) {
        section(key = "about") {
            entryTop(model, hostId, entry)
            webLink("About ${entry.name}", entry.docs)
        }
        if (accounts.isNotEmpty()) section("${entry.name} in your accounts", key = "accounts") {
            accounts.forEach { a ->
                val on = a.apps.orEmpty().firstOrNull { it.entry == entry.id }?.on ?: false
                switchRow("account-${a.name}", 16.dp, on, !busy && a.state != ServerState.signing_in, "app-in-${a.name}", { act(ConnectionAction.AppOn(a.name, entry.id, it)) }) { m ->
                    Column(m, verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(a.title, style = TrekType.body, color = Trek.colors.label, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                        if (!a.words.isNullOrEmpty()) StateLine(a.words, a.state.tint(Trek.colors))
                    }
                }
            }
        }
        section(if (accounts.isEmpty()) "One sign-in for" else "Another account, for", key = "apps") {
            apps.forEach { app ->
                val on = app.id in picked
                row("app-${app.id}", afterLogo(app.logo, 56.dp), { chosen = (if (on) picked - app.id else picked + app.id).toList() }, tag = "pick-${app.id}", pick = if (on) Pick.On else Pick.Off) {
                    Row(
                        Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        IntegrationLogo(model, hostId, app.logo, app.id, app.name, 28.dp)
                        Text(app.name, style = TrekType.body, color = Trek.colors.text, modifier = Modifier.weight(1f))
                        Icon(
                            painterResource(if (on) R.drawable.ic_checkmark_circle_fill else R.drawable.ic_circle), null,
                            tint = if (on) Trek.colors.accent else Trek.colors.muted, modifier = Modifier.size(20.4.dp),
                        )
                    }
                }
            }
        }
        section(footer = signInLine(host.name, state.signsInHere), key = "sign-in") {
            mainButton("Sign in with ${entry.access.vendor_name ?: "Google"}", busy = busy, enabled = picked.isNotEmpty() && entry.group != null, tag = "sign-in") {
                act(ConnectionAction.AddAccount(entry.group.orEmpty(), apps.map { it.id }.filter { it in picked }), "Finish signing in on ${host.name}") {
                    nav.close(place(Places.CATALOG_GROUP, hostId, entryId))
                }
            }
            error?.let { words(it, "error", { Trek.colors.failed }, TrekType.footnote) }
        }
    }
}

/**
 * Add account where the computer has nothing to sign in as yet: the page of the group's first app,
 * which says what to make and takes it.
 */
@Composable
fun GroupSetUpPage(model: AppModel, nav: Nav, hostId: String, group: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.catalog.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    WhileShown(hostId, host?.connected) { if (host?.connected == true) state.loadCatalog() }
    val entry = asked.value?.entries?.firstOrNull { it.group == group }
    if (entry != null) CatalogEntryPage(model, nav, hostId, entry.id, Places.GROUP_SET_UP, group)
    else FormPage("", nav::pop) {
        if (host != null) section { machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadCatalog() } } }
    }
}
