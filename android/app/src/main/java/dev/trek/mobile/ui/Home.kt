package dev.trek.mobile.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.RowStatus
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.model.UiState
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.ui.theme.Trek
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.launch

/**
 * Threads, every paired computer's merged: Pinned, Needs you (what waits on you, with the reason in
 * words), Working, Snoozed, Recent. Pull to look for the computers again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(ui: UiState, notices: Flow<String>, onSettings: () -> Unit, onOpen: (String) -> Unit, onRefresh: () -> Unit) {
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    val sections = remember(ui.threads) { ThreadSections.of(ui.threads) }
    val scope = rememberCoroutineScope()
    var refreshing by remember { mutableStateOf(false) }
    // A refusal that came after its thread was left shows here.
    val snack = remember { SnackbarHostState() }
    LaunchedEffect(notices) { notices.collect { snack.showSnackbar(it) } }
    Scaffold(
        modifier = Modifier.nestedScroll(scroll.nestedScrollConnection),
        containerColor = Trek.colors.window,
        snackbarHost = { SnackbarHost(snack) },
        topBar = {
            LargeTopAppBar(
                title = { Text("Threads") },
                actions = { IconButton(onClick = onSettings, modifier = Modifier.testTag("settings")) { Icon(Icons.Outlined.Settings, "Settings") } },
                colors = TopAppBarDefaults.largeTopAppBarColors(containerColor = Trek.colors.window, scrolledContainerColor = Trek.colors.sidebar),
                scrollBehavior = scroll,
            )
        },
    ) { pad ->
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                refreshing = true
                onRefresh()
                scope.launch { delay(800); refreshing = false }
            },
            modifier = Modifier.fillMaxSize().padding(pad),
        ) {
            LazyColumn(Modifier.fillMaxSize().testTag("thread-list"), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp)) {
                val notConnected = ui.hosts.filter { it.state !is ConnectionState.Connected }
                items(notConnected, key = { "host:" + it.hostId }) { h ->
                    Banner("${h.name}: ${h.stateWords()}", Modifier.padding(bottom = 8.dp))
                }
                section("Pinned", sections.pinned, onOpen)
                section("Needs you", sections.needsYou, onOpen, ember = true)
                section("Working", sections.working, onOpen)
                section("Snoozed", sections.snoozed, onOpen)
                section("Recent", sections.recent, onOpen)
                if (sections.isEmpty && notConnected.isEmpty()) {
                    item { Text("No threads yet. Start one on your computer.", color = Trek.colors.muted, modifier = Modifier.padding(16.dp)) }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
private fun LazyListScope.section(title: String, rows: List<HostThread>, onOpen: (String) -> Unit, ember: Boolean = false) {
    if (rows.isEmpty()) return
    item(key = "section:$title") {
        SectionLabel(
            if (ember) "$title · ${rows.size}" else title,
            color = if (ember) Trek.colors.emberInk else null,
            modifier = Modifier.testTag("section-$title"),
        )
    }
    items(rows, key = { it.key }) { row ->
        ThreadRow(row, onClick = { onOpen(row.key) })
        HorizontalDivider(color = Trek.colors.border.copy(alpha = 0.6f))
    }
}

@Composable
fun ThreadRow(row: HostThread, onClick: (() -> Unit)? = null) {
    val t = row.thread
    val c = Trek.colors
    val status = RowStatus.label(t)
    val reason = RowStatus.reason(t)
    val kind = when {
        // The computer can say "needs you" before it has loaded what was asked: still the ember dot.
        t.needs?.kind != "failed" && (t.needs != null || t.runState == RunState.NEEDS_YOU) -> StatusKind.NeedsYou
        t.runState == RunState.FAILED || t.needs?.kind == "failed" -> StatusKind.Failed
        t.atWork -> StatusKind.Working
        t.unseen -> StatusKind.DoneUnseen
        else -> StatusKind.Idle
    }
    val statusColor = when (kind) {
        StatusKind.NeedsYou -> c.emberInk
        StatusKind.Failed -> c.failed
        StatusKind.Working -> c.working
        else -> c.muted
    }
    Row(
        Modifier.fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(vertical = 12.dp)
            .testTag("row-${t.id}")
            .semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Column(Modifier.padding(top = 6.dp).width(10.dp)) { StatusDot(kind) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    t.title.ifEmpty { "New thread" },
                    style = MaterialTheme.typography.titleSmall.copy(fontWeight = if (t.unseen) FontWeight.Bold else FontWeight.SemiBold),
                    color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    status ?: relativeTime(t.updated_at),
                    style = MaterialTheme.typography.labelMedium.copy(fontWeight = if (status != null) FontWeight.SemiBold else FontWeight.Normal),
                    color = if (status != null) statusColor else c.muted,
                )
            }
            // What it waits on, in words: "Run `cargo test -p auth`".
            if (reason != null) {
                Text(
                    reason, style = MaterialTheme.typography.bodyMedium,
                    color = if (kind == StatusKind.NeedsYou) c.text else c.muted,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.testTag("reason-${t.id}"),
                )
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(t.agent.name, style = MaterialTheme.typography.bodySmall, color = c.muted, maxLines = 1)
                t.project?.takeIf { it.name.isNotEmpty() }?.let {
                    ProjectBadge(it.hue, it.monogram, 16.dp)
                    Text(it.name, style = MaterialTheme.typography.bodySmall, color = c.muted, maxLines = 1)
                }
                t.branch?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false)) }
                val add = t.additions ?: 0
                val del = t.deletions ?: 0
                if (add + del > 0) {
                    Text("+$add", style = MaterialTheme.typography.bodySmall, color = c.additions)
                    Text("−$del", style = MaterialTheme.typography.bodySmall, color = c.deletions)
                }
            }
        }
    }
}

