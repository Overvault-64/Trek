package dev.trek.mobile.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.SharingConsent
import dev.trek.mobile.BuildConfig
import dev.trek.mobile.R
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppearanceWords
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.UiState
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * Settings, grouped as Trek on iPhone groups them: who this phone is paired with, how to add a
 * computer, and what the app is.
 */
@Composable
fun SettingsScreen(ui: UiState, model: AppModel, onScan: () -> Unit, onType: () -> Unit, nav: Nav? = null) {
    val c = Trek.colors
    var unpairing by remember { mutableStateOf<HostUi?>(null) }
    val list = rememberLazyListState()
    val density = LocalDensity.current
    val under by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0 } }
    val smallTitle by remember {
        derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > with(density) { 36.dp.toPx() } }
    }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Box(Modifier.fillMaxSize().background(c.sidebar)) {
        LazyColumn(
            Modifier.fillMaxSize().testTag("settings-list"),
            state = list,
            contentPadding = aboveBars(top + BarHeight + 4.dp, bottom + 32.dp),
        ) {
            item("title") { LargeTitle("Settings") }
            item("header") { Header(ui) }
            model.appUpdate(ui)?.let { update ->
                item("update") { UpdateCard(model, update, ui.phoneUpdate, Modifier.padding(horizontal = 16.dp, vertical = 10.dp), offersLater = false) }
            }
            item("computers") {
                GroupSection("Computers") {
                    if (ui.computers.isEmpty()) {
                        Text("No computer paired yet.", style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(16.dp))
                    }
                    ui.computers.forEachIndexed { i, h ->
                        if (i > 0) Hairline(start = 0.dp)
                        // The old pairing stays until a new one for the same computer replaces it.
                        if (h.hostId == DemoHost.ID) DemoMachine(h, onLeave = model::endDemo)
                        else Machine(h, onUnpair = { unpairing = h }, onPairAgain = { if (nav != null) nav.push(Screen.ScanAgain(h.name)) else onScan() }, onRetry = { model.retry(h.hostId) })
                        // Its own settings, until a computer has its page here.
                        if (nav != null && (h.hostId == DemoHost.ID || h.state is ConnectionState.Connected)) {
                            Hairline()
                            IconRow(R.drawable.ic_slider_horizontal_3, "Trek settings", onClick = { nav.push(place(Places.COMPUTER, h.hostId)) }, tag = "computer-settings-${h.hostId}")
                        }
                    }
                    ui.hosts.firstOrNull { it.isPhone }?.let { h ->
                        Hairline(start = 0.dp)
                        val agents = ui.agents[h.hostId].orEmpty()
                        IconRow(
                            R.drawable.lucide_smartphone, h.name,
                            "Models that run without a computer\n" + if (agents.isEmpty()) "No model set up yet" else agents.joinToString(", ") { it.name },
                            onClick = { nav?.place(Places.PHONE_MODELS) }, tag = "this-phone",
                        )
                    }
                }
            }
            item("add") {
                GroupSection("Add a computer") {
                    IconRow(R.drawable.lucide_scan_qr_code, "Scan pairing code", "Open Trek on your computer to show one", onClick = onScan, tag = "add-scan")
                    Hairline()
                    IconRow(R.drawable.lucide_keyboard, "Enter address and code", "When the camera can't be used", onClick = onType, tag = "add-type")
                }
            }
            if (nav != null) item("integrations") {
                GroupSection(
                    "Bots and connections",
                    footer = "Bots that work for you from other apps, and the services your agents can use. They run on the machine; what you type for a key is kept only there.",
                ) {
                    for ((i, p) in listOf(PlaceKind.Bots, PlaceKind.Connections).withIndex()) {
                        if (i > 0) Hairline()
                        IconRow(p.icon, p.title, p.summary, onClick = { nav.place(p.route) }, tag = "place-${p.route}")
                    }
                }
            }
            if (nav != null) item("phone") {
                val set by model.looks.appearance.collectAsStateWithLifecycle()
                GroupSection("This phone", footer = "Kept on this phone only. Your threads and notes stay on your machines.") {
                    IconRow(
                        R.drawable.lucide_contrast, "Appearance", AppearanceWords.summary(set), onClick = { nav.place(Places.APPEARANCE) }, tag = "place-appearance",
                        trailing = { Text(Trek.drawn.look.name, style = TrekType.body, color = c.muted) },
                    )
                }
            }
            if (nav != null) item("feedback") {
                GroupSection("Privacy and feedback") {
                    IconRow(R.drawable.ic_bubble_left, "Send feedback…", "A bug, an idea or anything else, to Trek's developer", onClick = { nav.place(Places.FEEDBACK) }, tag = "place-feedback")
                    Hairline()
                    val consent by model.sharing.consent.collectAsStateWithLifecycle()
                    val stands = consent?.takeIf { it.stands }
                    IconRow(R.drawable.ic_paperplane, "Messages to AI agents", stands?.line() ?: SharingConsent.ASKS, tag = "sharing-line")
                    if (stands != null) {
                        Hairline()
                        IconRow(
                            R.drawable.ic_arrow_uturn_backward, "Withdraw permission", "Nothing more is sent until you allow it again", tint = c.failed,
                            onClick = { model.sharing.withdraw(); model.notice("Trek will ask before your next message") }, tag = "sharing-withdraw",
                        )
                    }
                }
            }
            item("about") {
                GroupSection("About") {
                    IconRow(R.drawable.lucide_smartphone, "Trek for Android", "Version ${BuildConfig.VERSION_NAME}")
                    Hairline()
                    IconRow(R.drawable.lucide_file_text, "Licences", "Inter and JetBrains Mono: SIL Open Font License. Lucide icons: ISC License.")
                }
            }
        }
        TopGround(under = under, title = "Settings", showTitle = smallTitle)
    }
    unpairing?.let { h ->
        AlertDialog(
            onDismissRequest = { unpairing = null },
            containerColor = c.raised,
            title = { Text("Unpair ${h.name}?", style = TrekType.headline, color = c.text) },
            text = { Text("This phone forgets it. To use it again, pair with a new code.", style = TrekType.subheadline, color = c.muted) },
            confirmButton = {
                TextButton(onClick = { model.unpair(h.hostId); unpairing = null }, modifier = Modifier.testTag("confirm-unpair")) {
                    Text("Unpair", style = TrekType.headline, color = c.failed)
                }
            },
            dismissButton = { TextButton(onClick = { unpairing = null }) { Text("Cancel", style = TrekType.body, color = c.text) } },
        )
    }
}

/** The app, and in a line how it's connected. */
@Composable
private fun Header(ui: UiState) {
    val c = Trek.colors
    val connected = ui.computers.count { it.state is ConnectionState.Connected }
    Row(
        Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.raised).padding(16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(
            // The app icon: the light-post mark on its dark tile, in both modes.
            Modifier.size(58.dp).clip(RoundedCornerShape(13.5.dp)).background(Color(0xFF171B24)),
            contentAlignment = Alignment.Center,
        ) { Image(painterResource(R.drawable.trek_mark_on_dark), null, Modifier.size(38.dp)) }
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("Trek", style = TrekType.title3, color = c.text)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                StatusDot(if (connected > 0) StatusKind.DoneUnseen else StatusKind.Idle)
                Text(
                    when {
                        ui.computers.isEmpty() -> "Not paired yet"
                        connected == 0 -> "Not connected"
                        connected == 1 && ui.computers.size == 1 -> "Connected to ${ui.computers[0].name}"
                        else -> "Connected to $connected of ${ui.computers.size} computers"
                    },
                    style = TrekType.subheadline, color = c.muted,
                )
            }
        }
    }
}

/** The demo's pretend computer: what it is, and the way out to pairing a real one. */
@Composable
private fun DemoMachine(h: HostUi, onLeave: () -> Unit) {
    val c = Trek.colors
    Column(Modifier.testTag("machine-demo").padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).background(c.text.copy(alpha = 0.07f)), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.lucide_laptop), null, tint = c.text, modifier = Modifier.size(16.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(h.name, style = TrekType.headline, color = c.text)
                Text("The demo: a pretend computer with made-up threads", style = TrekType.footnote, color = c.muted)
            }
        }
        InkButton("Pair with a computer", onLeave, Modifier.fillMaxWidth().testTag("leave-demo"))
    }
}

/** A paired computer: its state, how the link is secured, where it is, and Unpair. */
@Composable
private fun Machine(h: HostUi, onUnpair: () -> Unit, onPairAgain: () -> Unit, onRetry: () -> Unit) {
    val c = Trek.colors
    val connected = h.state is ConnectionState.Connected
    Column(Modifier.testTag("machine-${h.hostId}")) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).background(c.text.copy(alpha = 0.07f)), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.lucide_laptop), null, tint = c.text, modifier = Modifier.size(16.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(h.name, style = TrekType.headline, color = c.text)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (connected) StatusDot(StatusKind.DoneUnseen)
                    Text(h.stateWords(), style = TrekType.footnote, color = if (connected) c.done else c.muted)
                }
            }
        }
        Column(Modifier.padding(start = 58.dp, end = 16.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Icon(
                    painterResource(if (h.encrypted) R.drawable.lucide_lock else R.drawable.lucide_lock_open), null,
                    tint = c.muted, modifier = Modifier.size(13.dp),
                )
                Text(if (h.encrypted) "Encrypted, identity pinned" else "Not encrypted", style = TrekType.footnote, color = c.text)
            }
            h.fingerprintShort?.let { Text(it, style = TrekType.mono(12f), color = c.muted) }
            Text(h.address, style = TrekType.mono(12f), color = c.muted)
            val s = h.state
            if (s is ConnectionState.IdentityChanged) {
                Text(
                    "It answered with fingerprint ${s.presented}, not ${s.paired}. If you reinstalled Trek or reset its phone settings, pair again. Otherwise something else may be answering in its place.",
                    style = TrekType.footnote, color = c.text,
                )
            }
            if (s is ConnectionState.IdentityChanged || s is ConnectionState.Unauthorized) {
                Spacer(Modifier.height(4.dp))
                InkButton("Pair again", onPairAgain, Modifier.fillMaxWidth())
            }
            // Waking doesn't look again after "Identity changed": this does.
            if (s is ConnectionState.IdentityChanged) QuietButton("Try again", onRetry, Modifier.fillMaxWidth().testTag("retry"))
        }
        Hairline()
        Text(
            "Unpair", style = TrekType.body, color = c.failed,
            modifier = Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onUnpair)
                .padding(start = 58.dp, top = 14.dp, bottom = 14.dp).testTag("unpair-${h.hostId}"),
        )
    }
}
