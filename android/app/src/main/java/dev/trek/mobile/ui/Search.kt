package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.ui.semantics.Role
import androidx.lifecycle.compose.collectAsStateWithLifecycle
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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.SearchHit
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

/** What a search shows: the computer's finds first, then the list's own matches it didn't send. */
object SearchMerge {
    /** Threads whose title, project, agent or branch holds the words, newest first. */
    fun local(threads: List<HostThread>, query: String): List<HostThread> {
        val q = query.trim().lowercase()
        return threads.filter { r ->
            val t = r.thread
            q.isEmpty() || listOfNotNull(t.title, t.project?.takeIf { !it.isNone }?.name, t.agent.name, t.branch)
                .any { it.lowercase().contains(q) }
        }.sortedByDescending { it.thread.updated_at }
    }

    /**
     * The computer's results while they still fit what's typed (one a prefix of the other), then
     * the local matches not among them.
     */
    fun merge(hostId: String?, found: SearchReply?, typed: String, local: List<HostThread>): List<Pair<HostThread, SearchHit?>> {
        val fits = found != null && hostId != null && found.query.isNotEmpty() &&
            (typed.trim().startsWith(found.query.trim(), true) || found.query.trim().startsWith(typed.trim(), true))
        val remote = if (fits) found!!.results.map { HostThread(hostId!!, it.thread) to it } else emptyList()
        val seen = remote.map { it.first.key }.toSet()
        return remote + local.filter { it.key !in seen }.map { it to null }
    }

    /** The snippet with its matched words in bold. Ranges count characters (code points). */
    fun snippet(text: String, ranges: List<List<Int>>, strong: SpanStyle): AnnotatedString = buildAnnotatedString {
        val points = text.codePoints().toArray()
        var at = 0
        for (r in ranges.mapNotNull { if (it.size == 2 && it[0] < it[1]) it[0] to it[1] else null }.sortedBy { it.first }) {
            val s = r.first.coerceIn(at, points.size)
            val e = r.second.coerceIn(s, points.size)
            append(String(points, at, s - at))
            withStyle(strong) { append(String(points, s, e - s)) }
            at = e
        }
        append(String(points, at, points.size - at))
    }
}

/**
 * Search, as on the iPhone: the field up top, and threads that match by title, project, agent or
 * branch; with a computer that searches, its messages too, 300 ms after typing stops.
 */
@Composable
fun SearchScreen(model: AppModel, onOpen: (String) -> Unit) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    var typed by rememberSaveable { mutableStateOf("") }
    val hostId = ui.hosts.firstOrNull { it.features.contains("search") }?.hostId
    var found by remember { mutableStateOf<SearchReply?>(null) }
    var asking by remember { mutableStateOf(false) }
    LaunchedEffect(typed, hostId) {
        val q = typed.trim()
        if (hostId == null || q.length < 2) { found = null; asking = false; return@LaunchedEffect }
        delay(300)
        asking = true
        found = try {
            model.ask(hostId, ClientMessage.Search(q)).read<SearchReply>()
        } catch (e: RequestFailed) {
            null
        }
        asking = false
    }
    val local = remember(ui.threads, typed) { SearchMerge.local(ui.threads.filter { it.thread.parent_id == null }, typed) }
    val rows = SearchMerge.merge(hostId, found, typed, local)
    val machines = if (ui.hosts.size > 1) ui.hosts.associate { it.hostId to it.name } else emptyMap()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Box(Modifier.fillMaxSize().background(c.window)) {
        LazyColumn(
            Modifier.fillMaxSize().testTag("search-list"),
            contentPadding = PaddingValues(top = top + 8.dp, bottom = bottom + TabBarRoom + NewThreadRoom + 32.dp),
        ) {
            item(key = "title") { LargeTitle("Search") }
            item(key = "field") {
                Row(
                    Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().height(44.dp)
                        .clip(RoundedCornerShape(14.dp)).background(c.text.copy(alpha = 0.07f)).padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(painterResource(R.drawable.lucide_search), null, tint = c.muted, modifier = Modifier.size(17.dp))
                    val prompt = if (hostId != null) "Threads and messages" else "Threads, projects, agents, branches"
                    Box(Modifier.weight(1f)) {
                        if (typed.isEmpty()) Text(prompt, style = TrekType.body, color = c.muted, maxLines = 1)
                        BasicTextField(
                            typed, { typed = it }, singleLine = true,
                            textStyle = TrekType.body.copy(color = c.text), cursorBrush = SolidColor(c.text),
                            modifier = Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = prompt }.testTag("search-field"),
                        )
                    }
                    if (typed.isNotEmpty()) Icon(
                        painterResource(R.drawable.lucide_x), "Clear", tint = c.muted,
                        modifier = Modifier.size(28.dp).clip(RoundedCornerShape(14.dp))
                            .clickable(role = Role.Button) { typed = "" }.padding(6.dp),
                    )
                }
            }
            if (asking && hostId != null) item(key = "asking") {
                Row(Modifier.padding(horizontal = 24.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    CircularProgressIndicator(Modifier.size(12.dp), color = c.muted, strokeWidth = 1.5.dp)
                    Text("Searching messages on ${ui.hosts.firstOrNull { it.hostId == hostId }?.name ?: "your computer"}…", style = TrekType.footnote, color = c.muted)
                }
            }
            items(rows, key = { it.first.key }) { (row, hit) ->
                Column {
                    val host = ui.hosts.firstOrNull { it.hostId == row.hostId }
                    ThreadRow(row, Modifier.clickable {
                        model.keepRow(row.hostId, row.thread)
                        onOpen(row.key)
                    }, machine = machines[row.hostId], kind = host?.kind ?: dev.trek.mobile.model.MachineKind.UNKNOWN)
                    HitLine(row, hit, ui.threads)
                }
            }
            if (rows.isEmpty() && typed.isNotBlank() && !asking) item(key = "none") {
                Column(Modifier.fillMaxWidth().padding(top = 80.dp, start = 32.dp, end = 32.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Icon(painterResource(R.drawable.lucide_search), null, tint = c.muted, modifier = Modifier.size(30.dp))
                    Text("No results for “${typed.trim()}”", style = TrekType.title3, color = c.text)
                    Text("Check the spelling or try a new search.", style = TrekType.subheadline, color = c.muted)
                }
            }
        }
    }
}

/** Under a result: whose sub-agent it is, and the message that matched. */
@Composable
private fun HitLine(row: HostThread, hit: SearchHit?, all: List<HostThread>) {
    val c = Trek.colors
    val parent = row.thread.parent_id
    if (parent == null && hit?.snippet == null) return
    Column(Modifier.padding(start = 50.dp, end = 18.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        if (parent != null) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            Icon(painterResource(R.drawable.lucide_users), null, tint = c.muted, modifier = Modifier.size(12.dp))
            val of = all.firstOrNull { it.hostId == row.hostId && it.thread.id == parent }?.thread?.title
            Text(if (of != null) "Sub-agent of $of" else "Sub-agent", style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        hit?.snippet?.let {
            Text(
                SearchMerge.snippet(it, hit.ranges, SpanStyle(color = c.text, fontWeight = FontWeight.SemiBold)),
                style = TrekType.footnote, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
    }
    Spacer(Modifier.height(2.dp))
}
