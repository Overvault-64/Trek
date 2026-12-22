package dev.trek.mobile.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.trek.mobile.BuildConfig
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.UiState
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.ui.theme.Trek

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(ui: UiState, model: AppModel, onBack: () -> Unit, onScan: () -> Unit, onType: () -> Unit) {
    var unpairing by remember { mutableStateOf<HostUi?>(null) }
    Scaffold(
        containerColor = Trek.colors.sidebar,
        topBar = {
            TopAppBar(
                title = { Text("Settings") },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = Trek.colors.sidebar),
            )
        },
    ) { pad ->
        Column(Modifier.fillMaxSize().padding(pad).padding(horizontal = 16.dp).verticalScroll(rememberScrollState())) {
            SectionLabel("Computers")
            for (h in ui.hosts) {
                // The old pairing stays until a new one for the same computer replaces it.
                MachineCard(h, onUnpair = { unpairing = h }, onPairAgain = onScan, onRetry = { model.retry(h.hostId) })
                androidx.compose.foundation.layout.Spacer(Modifier.padding(4.dp))
            }
            SectionLabel("Add a computer")
            Card {
                AccentButton("Scan the code", onScan, Modifier.fillMaxWidth())
                QuietButton("Enter address and code", onType, Modifier.fillMaxWidth())
            }
            SectionLabel("About")
            Card {
                Text("Trek for Android ${BuildConfig.VERSION_NAME}", color = Trek.colors.text)
                Text("Inter and JetBrains Mono are under the SIL Open Font License.", style = MaterialTheme.typography.bodySmall, color = Trek.colors.muted)
            }
            androidx.compose.foundation.layout.Spacer(Modifier.padding(24.dp))
        }
    }
    unpairing?.let { h ->
        AlertDialog(
            onDismissRequest = { unpairing = null },
            title = { Text("Unpair ${h.name}?") },
            text = { Text("This phone forgets it. To use it again, pair with a new code.") },
            confirmButton = {
                TextButton(onClick = { model.unpair(h.hostId); unpairing = null }, modifier = Modifier.testTag("confirm-unpair")) {
                    Text("Unpair", color = Trek.colors.failed)
                }
            },
            dismissButton = { TextButton(onClick = { unpairing = null }) { Text("Cancel") } },
        )
    }
}

@Composable
private fun MachineCard(h: HostUi, onUnpair: () -> Unit, onPairAgain: () -> Unit, onRetry: () -> Unit) {
    Card {
        Text(h.name, style = MaterialTheme.typography.titleMedium, color = Trek.colors.text)
        Text(h.stateWords(), style = MaterialTheme.typography.bodyMedium, color = if (h.state is ConnectionState.Connected) Trek.colors.done else Trek.colors.text)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(if (h.encrypted) Icons.Filled.Lock else Icons.Filled.LockOpen, null, Modifier.size(16.dp), tint = Trek.colors.muted)
            Text(if (h.encrypted) "Encrypted · pinned" else "Unencrypted", style = MaterialTheme.typography.bodyMedium, color = Trek.colors.text)
        }
        h.fingerprintShort?.let { Text(it, style = Trek.mono, color = Trek.colors.muted) }
        Text(h.address, style = Trek.mono, color = Trek.colors.muted)
        val s = h.state
        if (s is ConnectionState.IdentityChanged) {
            Text(
                "It answered with fingerprint ${s.presented}, not ${s.paired}. If you reinstalled Trek or reset its phone settings, pair again. Otherwise something else may be answering in its place.",
                color = Trek.colors.text, style = MaterialTheme.typography.bodyMedium,
            )
            AccentButton("Pair again", onPairAgain, Modifier.fillMaxWidth())
            QuietButton("Try again", onRetry, Modifier.fillMaxWidth().testTag("retry"))
        }
        if (s is ConnectionState.Unauthorized) {
            AccentButton("Pair again", onPairAgain, Modifier.fillMaxWidth())
        }
        QuietButton("Unpair", onUnpair, Modifier.fillMaxWidth().testTag("unpair-${h.hostId}"), color = Trek.colors.failed)
    }
}
