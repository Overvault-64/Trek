package dev.trek.mobile.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.UiState
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.ui.theme.Trek

/** Threads: every paired computer's, merged, newest first. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(ui: UiState, onSettings: () -> Unit) {
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    Scaffold(
        modifier = Modifier.nestedScroll(scroll.nestedScrollConnection),
        containerColor = Trek.colors.window,
        topBar = {
            LargeTopAppBar(
                title = { Text("Threads") },
                actions = { IconButton(onClick = onSettings) { Icon(Icons.Outlined.Settings, "Settings") } },
                colors = TopAppBarDefaults.largeTopAppBarColors(containerColor = Trek.colors.window, scrolledContainerColor = Trek.colors.sidebar),
                scrollBehavior = scroll,
            )
        },
    ) { pad ->
        LazyColumn(Modifier.fillMaxSize().padding(pad), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)) {
            val notConnected = ui.hosts.filter { it.state !is ConnectionState.Connected }
            items(notConnected, key = { "host:" + it.hostId }) { h ->
                Banner("${h.name}: ${h.stateWords()}", Modifier.padding(bottom = 8.dp))
            }
            val rows = ui.threads.filter { it.thread.parent_id == null }.distinctBy { it.key }.sortedByDescending { it.thread.updated_at }
            if (rows.isEmpty() && notConnected.isEmpty()) {
                item { Text("No threads yet.", color = Trek.colors.muted, modifier = Modifier.padding(16.dp)) }
            }
            items(rows, key = { it.key }) { ThreadRow(it) }
        }
    }
}

@Composable
fun ThreadRow(row: HostThread, onClick: (() -> Unit)? = null) {
    val t = row.thread
    Row(
        Modifier.fillMaxWidth().padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(t.title.ifEmpty { "New thread" }, style = MaterialTheme.typography.titleSmall, color = Trek.colors.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                t.project?.let { ProjectBadge(it.hue, it.monogram, 16.dp); Text(it.name, style = MaterialTheme.typography.bodySmall, color = Trek.colors.muted) }
                Text(t.agent.name, style = MaterialTheme.typography.bodySmall, color = Trek.colors.muted)
            }
        }
        Text(relativeTime(t.updated_at), style = MaterialTheme.typography.bodySmall, color = Trek.colors.muted)
    }
}
