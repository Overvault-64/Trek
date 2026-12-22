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
import dev.trek.mobile.BuildConfig
import dev.trek.mobile.R
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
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
fun SettingsScreen(ui: UiState, model: AppModel, onScan: () -> Unit, onType: () -> Unit) {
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
            contentPadding = PaddingValues(top = top + BarHeight + 4.dp, bottom = bottom + TabBarRoom + NewThreadRoom + 32.dp),
        ) {
            item("title") { LargeTitle("Settings") }
            item("header") { Header(ui) }
            item("computers") {
                Group("Computers") {
                    if (ui.hosts.isEmpty()) {
                        Text("No computer paired yet.", style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(16.dp))
                    }
                    ui.hosts.forEachIndexed { i, h ->
                        if (i > 0) Hairline(start = 0.dp)
                        // The old pairing stays until a new one for the same computer replaces it.
                        if (h.hostId == DemoHost.ID) DemoMachine(h, onLeave = model::endDemo)
                        else Machine(h, onUnpair = { unpairing = h }, onPairAgain = onScan, onRetry = { model.retry(h.hostId) })
                    }
                }
            }
            item("add") {
                Group("Add a computer") {
                    SettingsRow(R.drawable.lucide_scan_qr_code, "Scan pairing code", "Open Trek on your computer to show one", onClick = onScan, tag = "add-scan")
                    Hairline()
                    SettingsRow(R.drawable.lucide_keyboard, "Enter address and code", "When the camera can't be used", onClick = onType, tag = "add-type")
                }
            }
            item("about") {
                Group("About") {
                    SettingsRow(R.drawable.lucide_smartphone, "Trek for Android", "Version ${BuildConfig.VERSION_NAME}")
                    Hairline()
                    SettingsRow(R.drawable.lucide_file_text, "Licences", "Inter and JetBrains Mono: SIL Open Font License. Lucide icons: ISC License.")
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
    val connected = ui.hosts.count { it.state is ConnectionState.Connected }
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
                        ui.hosts.isEmpty() -> "Not paired yet"
                        connected == 0 -> "Not connected"
                        connected == 1 && ui.hosts.size == 1 -> "Connected to ${ui.hosts[0].name}"
                        else -> "Connected to $connected of ${ui.hosts.size} computers"
                    },
                    style = TrekType.subheadline, color = c.muted,
                )
            }
        }
    }
}

/** A titled group of rows on one card, as an iPhone settings section. */
@Composable
private fun Group(title: String, content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    Column(Modifier.padding(horizontal = 16.dp)) {
        Text(
            title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.muted,
            modifier = Modifier.padding(start = 16.dp, top = 22.dp, bottom = 7.dp).semantics { heading() },
        )
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.raised), content = content)
    }
}

/** A hairline between rows, starting at the text. */
@Composable
private fun Hairline(start: androidx.compose.ui.unit.Dp = 58.dp) {
    HorizontalDivider(Modifier.padding(start = start), thickness = 0.5.dp, color = Trek.colors.border)
}

/** A settings row: its symbol on a soft tile, a title, a line under it, a chevron if it goes somewhere. */
@Composable
private fun SettingsRow(
    icon: Int, title: String, subtitle: String? = null, tint: Color? = null,
    onClick: (() -> Unit)? = null, tag: String? = null,
) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 10.dp)
            .then(if (tag != null) Modifier.testTag(tag) else Modifier),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).background((tint ?: c.text).copy(alpha = 0.07f)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, tint = tint ?: c.text, modifier = Modifier.size(16.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = TrekType.body, color = tint ?: c.text)
            subtitle?.let { Text(it, style = TrekType.footnote, color = c.muted) }
        }
        if (onClick != null) Icon(painterResource(R.drawable.lucide_chevron_right), null, tint = c.muted.copy(alpha = 0.6f), modifier = Modifier.size(15.dp))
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
