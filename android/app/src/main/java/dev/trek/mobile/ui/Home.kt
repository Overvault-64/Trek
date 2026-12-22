package dev.trek.mobile.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.RowStatus
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.model.UiState
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.Section
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.launch

/** Needs you shows this many threads before "Show N more". */
private const val NEEDS_SHOWN = 4

/**
 * Threads, every paired computer's merged, as Trek on iPhone lists them: what needs you first, in
 * an ember wash with the reason in words, then Pinned, Working, Snoozed and Recent. No cards and no
 * lines between rows: a state mark, the title, and a second line only when there is something to
 * say. Pull to look for the computers again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    ui: UiState, notices: Flow<String>, onOpen: (String) -> Unit, onRefresh: () -> Unit,
    usage: @Composable () -> Unit = {},
) {
    val c = Trek.colors
    val sections = remember(ui.threads) { ThreadSections.of(ui.threads) }
    val scope = rememberCoroutineScope()
    var refreshing by remember { mutableStateOf(false) }
    val list = rememberLazyListState()
    val density = LocalDensity.current
    val under by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0 } }
    val smallTitle by remember {
        derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > with(density) { 36.dp.toPx() } }
    }
    var folded by rememberSaveable { mutableStateOf(listOf<String>()) }
    var allNeeds by rememberSaveable { mutableStateOf(false) }
    val machines = remember(ui.hosts) { if (ui.hosts.size > 1) ui.hosts.associate { it.hostId to it.name } else emptyMap() }
    // A refusal that came after its thread was left shows here.
    val toasts = remember { SnackbarHostState() }
    LaunchedEffect(notices) { notices.collect { toasts.showSnackbar(it) } }
    val pull = rememberPullToRefreshState()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.THREAD_LIST, 300.dp)
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                refreshing = true
                onRefresh()
                scope.launch { delay(800); refreshing = false }
            },
            state = pull,
            indicator = {
                PullToRefreshDefaults.Indicator(
                    pull, refreshing, Modifier.align(Alignment.TopCenter).statusBarsPadding(),
                    containerColor = c.raised, color = c.text,
                )
            },
            modifier = Modifier.fillMaxSize(),
        ) {
            LazyColumn(
                Modifier.fillMaxSize().testTag("thread-list"),
                state = list,
                contentPadding = PaddingValues(top = top + BarHeight + 4.dp, bottom = bottom + TabBarRoom + NewThreadRoom + 42.dp),
            ) {
                item(key = "title") { LargeTitle("Threads") }
                val notConnected = ui.hosts.filter { it.state !is ConnectionState.Connected }
                items(notConnected, key = { "host:" + it.hostId }) { h ->
                    Banner("${h.name}: ${h.stateWords()}", Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
                }
                if (sections.needsYou.isNotEmpty()) {
                    item(key = "needs") {
                        NeedsYou(sections.needsYou, allNeeds, { allNeeds = !allNeeds }, machines, onOpen)
                    }
                }
                fun fold(name: String) { folded = if (name in folded) folded - name else folded + name }
                section("Pinned", sections.pinned, folded, ::fold, machines, onOpen)
                section("Working", sections.working, folded, ::fold, machines, onOpen)
                section("Snoozed", sections.snoozed, folded, ::fold, machines, onOpen)
                section("Recent", sections.recent, folded, ::fold, machines, onOpen)
                if (sections.isEmpty && notConnected.isEmpty()) {
                    item(key = "empty") { Empty() }
                }
            }
        }
        TopGround(under = under, title = "Threads", showTitle = smallTitle, trailing = { usage() }, art = ArtSurface.THREAD_LIST)
        Toasts(toasts)
    }
}

@Composable
private fun Empty() {
    Column(
        Modifier.fillMaxWidth().padding(top = 120.dp, start = 32.dp, end = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(R.drawable.lucide_inbox), null, tint = Trek.colors.muted, modifier = Modifier.size(34.dp))
        Text("Inbox zero", style = TrekType.title3, color = Trek.colors.text)
        Text("Running agents and anything that needs you will show up here.", style = TrekType.subheadline, color = Trek.colors.muted)
    }
}

/**
 * What waits on the user, in one ember-washed block before everything: the header with its count,
 * four threads, then "Show N more".
 */
@Composable
private fun NeedsYou(rows: List<HostThread>, all: Boolean, onMore: () -> Unit, machines: Map<String, String>, onOpen: (String) -> Unit) {
    val c = Trek.colors
    Column(
        Modifier.padding(start = 12.dp, end = 12.dp, top = 6.dp).fillMaxWidth()
            .clip(RoundedCornerShape(Trek.corner(18f))).background(c.emberWash).testTag("section-Needs you"),
    ) {
        Row(
            Modifier.padding(start = 8.dp, end = 6.dp, top = 16.dp, bottom = 2.dp).semantics(mergeDescendants = true) { heading() },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Needs you", style = TrekType.inter(15f, FontWeight.SemiBold), color = c.emberInk)
            Text(
                "${rows.size}", style = TrekType.inter(13f, FontWeight.SemiBold).copy(fontFeatureSettings = TrekType.tabular), color = c.emberInk,
                modifier = Modifier.clip(CircleShape).background(c.ember.copy(alpha = 0.16f)).padding(horizontal = 7.dp, vertical = 1.dp),
            )
        }
        val shown = if (all) rows else rows.take(NEEDS_SHOWN)
        shown.forEach { ThreadRow(it, onClick = { onOpen(it.key) }, machine = machines[it.hostId], start = 8.dp, end = 6.dp) }
        if (rows.size > NEEDS_SHOWN) {
            Text(
                if (all) "Show less" else "Show ${rows.size - NEEDS_SHOWN} more",
                style = TrekType.inter(15f, FontWeight.Medium), color = c.muted,
                modifier = Modifier.fillMaxWidth().clickable(onClick = onMore).padding(start = 38.dp, top = 8.dp, bottom = 14.dp).testTag("needs-more"),
            )
        } else {
            Spacer(Modifier.size(6.dp))
        }
    }
}

private fun LazyListScope.section(
    name: String, rows: List<HostThread>, folded: List<String>, onFold: (String) -> Unit,
    machines: Map<String, String>, onOpen: (String) -> Unit,
) {
    if (rows.isEmpty()) return
    val shut = name in folded
    item(key = "section:$name") { SectionHeader(name, rows.size, shut) { onFold(name) } }
    if (shut) return
    items(rows, key = { it.key }) { row ->
        ThreadRow(row, onClick = { onOpen(row.key) }, machine = machines[row.hostId], modifier = Modifier.animateItem())
    }
}

/** A section's name, its count and a chevron that folds it. */
@Composable
private fun SectionHeader(title: String, count: Int, folded: Boolean, onFold: () -> Unit) {
    val c = Trek.colors
    val turn by animateFloatAsState(if (folded) -90f else 0f, label = "fold")
    Row(
        Modifier.fillMaxWidth().clickable(onClickLabel = if (folded) "Show" else "Hide", onClick = onFold)
            .padding(start = 24.dp, end = 22.dp, top = 18.dp, bottom = 4.dp)
            .semantics(mergeDescendants = true) { heading() }
            .testTag("section-$title"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        Text(title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.muted)
        Text("$count", style = TrekType.inter(15f).copy(fontFeatureSettings = TrekType.tabular), color = c.muted.copy(alpha = 0.7f))
        Spacer(Modifier.weight(1f))
        Icon(
            painterResource(R.drawable.lucide_chevron_down), null, tint = c.muted.copy(alpha = 0.8f),
            modifier = Modifier.size(13.dp).graphicsLayer { rotationZ = turn },
        )
    }
}

/** The mark in a row's state column for a thread. */
internal fun rowKind(t: ThreadSummary): StatusKind = when {
    t.needs?.kind == "limit" -> StatusKind.Paused
    t.runState == RunState.FAILED || t.needs?.kind == "failed" -> StatusKind.Failed
    // The computer can say "needs you" before it has loaded what was asked: still the ember dot.
    t.needs != null || t.runState == RunState.NEEDS_YOU -> StatusKind.NeedsYou
    t.atWork -> StatusKind.Working
    t.sectionKind == Section.SNOOZED -> StatusKind.Snoozed
    t.unseen -> StatusKind.DoneUnseen
    t.pinned -> StatusKind.Pinned
    else -> StatusKind.Idle
}

/** "12s", "3m 7s", "1h 2m": how long a turn has run (Trek on iPhone's `When.duration`). */
internal fun duration(secs: Long): String = when {
    secs < 60 -> "${secs}s"
    secs < 3600 -> "${secs / 60}m ${secs % 60}s"
    else -> "${secs / 3600}h ${(secs % 3600) / 60}m"
}

/**
 * One thread. A quiet thread is one line: its mark, its title, its project and when. One with
 * something to say gets a second line: the status in its colour, what it asks or is doing, and the
 * project; then the agent's logo ends the first line.
 */
@Composable
fun ThreadRow(
    row: HostThread,
    onClick: (() -> Unit)? = null,
    machine: String? = null,
    start: Dp = 20.dp,
    end: Dp = 18.dp,
    modifier: Modifier = Modifier,
) {
    val t = row.thread
    val c = Trek.colors
    val kind = rowKind(t)
    val label = RowStatus.label(t)
    // The timer only while nothing waits on the user: a reason ("Approval") wins, as on the iPhone.
    val words = if (label != null && t.needs == null && t.runState == RunState.WORKING && t.working_since != null) {
        val now by produceState(System.currentTimeMillis(), t.working_since) {
            while (true) { delay(1000); value = System.currentTimeMillis() }
        }
        "Working " + duration(((now - t.working_since) / 1000).coerceAtLeast(0))
    } else label
    val wordsColor = when (kind) {
        StatusKind.NeedsYou -> c.emberInk
        StatusKind.Failed -> c.failed
        StatusKind.Working, StatusKind.Background -> c.working
        else -> c.text
    }
    val project = t.project?.takeIf { !it.isNone && it.name.isNotEmpty() }
    if (Trek.compact) return Row(
        // One line for every thread: its mark, project and title, then the state's words or the time.
        modifier.fillMaxWidth().heightIn(min = 40.dp)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(start = start, end = end, top = 7.dp, bottom = 7.dp)
            .testTag("row-${t.id}").semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) { StatusDot(kind) }
        project?.let { ProjectBadge(it.hue, it.monogram, 15.dp, label = it.name) }
        Text(
            t.title.ifEmpty { "New thread" }, style = TrekType.inter(17f, if (t.unseen) FontWeight.SemiBold else FontWeight.Normal),
            color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
        )
        SubAgents(t)
        if (words != null) Text(words, style = TrekType.inter(13f, FontWeight.Medium), color = wordsColor, maxLines = 1)
        else Text(
            relativeTime(t.updated_at), style = TrekType.inter(15f).copy(fontFeatureSettings = TrekType.tabular),
            color = c.muted.copy(alpha = 0.8f), maxLines = 1,
        )
    }
    Column(
        modifier.fillMaxWidth().heightIn(min = 44.dp)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(start = start, end = end, top = if (words != null) 8.dp else 10.dp, bottom = if (words != null) 8.dp else 10.dp)
            .testTag("row-${t.id}")
            .semantics(mergeDescendants = true) {},
        verticalArrangement = Arrangement.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) { StatusDot(kind) }
            Spacer(Modifier.width(10.dp))
            Text(
                t.title.ifEmpty { "New thread" },
                style = TrekType.inter(17f, if (t.unseen) FontWeight.SemiBold else FontWeight.Normal),
                color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(4.dp))
            if (words != null) {
                SubAgents(t)
                AgentLogo(t.agent.logo ?: t.agent.key, 18.dp, Modifier.padding(start = 6.dp), label = t.agent.name.ifEmpty { null })
            } else {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    project?.let { ProjectBadge(it.hue, it.monogram, 15.dp, label = it.name) }
                    Text(
                        relativeTime(t.updated_at), style = TrekType.inter(15f).copy(fontFeatureSettings = TrekType.tabular),
                        color = c.muted.copy(alpha = 0.8f), maxLines = 1,
                    )
                }
            }
        }
        if (words != null) {
            // "Approval · Run `cargo test -p auth` · trek": what it is, why, and where.
            val reason = RowStatus.reason(t)
            val where = listOfNotNull(project?.name, machine).joinToString(" · ")
            Row(Modifier.padding(start = 30.dp, top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(words, style = TrekType.inter(15f, FontWeight.Medium), color = wordsColor, maxLines = 1)
                if (reason != null) {
                    Text(
                        " · $reason", style = TrekType.subheadline, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false).testTag("reason-${t.id}"),
                    )
                }
                if (where.isNotEmpty()) Text(" · $where", style = TrekType.subheadline, color = c.muted, maxLines = 1)
            }
        }
    }
}

/** The agents a thread has running for it: up to three logos, overlapping, and how many. */
@Composable
private fun SubAgents(t: ThreadSummary) {
    val running = t.sub_agents.orEmpty().filter { it.state == "running" || it.state == "needs_you" }
    if (running.isEmpty()) return
    val c = Trek.colors
    Row(
        Modifier.padding(start = 4.dp).clip(CircleShape).background(c.working.copy(alpha = 0.12f))
            .border(0.5.dp, c.working.copy(alpha = 0.28f), CircleShape)
            .semantics { contentDescription = "${running.size} sub-agent${if (running.size == 1) "" else "s"} at work" }
            .padding(start = 3.dp, end = 7.dp, top = 2.dp, bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        running.take(3).forEachIndexed { i, a ->
            Box(
                Modifier.offset(x = (-4.5).dp * i).clip(RoundedCornerShape(Trek.corner(4.5f))).background(c.window).padding(1.dp),
            ) { AgentLogo(a.agent?.logo ?: a.agent?.key.orEmpty(), 15.dp) }
        }
        Text(
            "${running.size}", style = TrekType.inter(12f, FontWeight.SemiBold).copy(fontFeatureSettings = TrekType.tabular),
            color = c.text.copy(alpha = 0.85f),
            modifier = Modifier.padding(start = 4.dp).offset(x = (-4.5).dp * (running.take(3).size - 1)),
        )
    }
}
