package dev.trek.mobile.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.Chart
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ReviewRow
import dev.trek.mobile.proto.Totals
import dev.trek.mobile.proto.UseRow
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

private val RANGES = listOf("today" to "Today", "week" to "This week", "all" to "All time")

/** "Needs review" rows shown before "Show more", as on the computer. */
private const val REVIEW_SHOWN = 8

/**
 * Basecamp, as the computer draws it: what needs you, what's ready for review, then the range in
 * numbers (totals, turns over time, and by project and by model).
 */
@Composable
fun BasecampScreen(model: AppModel, onOpen: (String) -> Unit, onNewThread: () -> Unit, nav: Nav? = null) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    val hostId = model.mainComputer()
    var range by rememberSaveable { mutableStateOf("today") }
    var reply by remember(hostId) { mutableStateOf<BasecampReply?>(null) }
    var failed by remember(hostId) { mutableStateOf<String?>(null) }
    var asked by remember { mutableIntStateOf(0) }
    LaunchedEffect(hostId, range, asked) {
        if (hostId == null) return@LaunchedEffect
        failed = null
        try {
            reply = model.ask(hostId, ClientMessage.Basecamp(range)).read()
        } catch (e: RequestFailed) {
            failed = e.message
        }
    }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val name = ui.hosts.firstOrNull { it.hostId == hostId }?.name ?: "your computer"
    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.PANE, 300.dp)
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .padding(top = top + 8.dp, bottom = bottom + TabBarRoom + NewThreadRoom + 32.dp).testTag("basecamp"),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            LargeTitle("Basecamp")
            Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
                // On a phone the tab bar has no room for them: Bots and Study open from here.
                if (nav != null) BasecampPlaceRows(onOpen = { nav.place(it) })
                Segmented(RANGES, range) { range = it }
                val r = reply?.takeIf { it.range == range }
                when {
                    failed != null && r == null -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("$name isn't answering.", style = TrekType.headline, color = c.text)
                        Text(failed.orEmpty(), style = TrekType.subheadline, color = c.muted)
                        QuietButton("Try again", { asked++ })
                    }
                    r == null -> Row(Modifier.fillMaxWidth().padding(vertical = 40.dp), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(Modifier.size(16.dp), color = c.muted, strokeWidth = 2.dp)
                        Spacer(Modifier.width(10.dp))
                        Text("Reading the trail…", style = TrekType.subheadline, color = c.muted)
                    }
                    else -> Sections(r, onOpen = { id -> hostId?.let { onOpen("$it:$id") } }, onNewThread)
                }
            }
        }
    }
}

@Composable
private fun Sections(r: BasecampReply, onOpen: (String) -> Unit, onNewThread: () -> Unit) {
    val c = Trek.colors
    val needs = r.review.filter { it.needs_you || it.status == "needs_you" }
    val review = r.review - needs.toSet()
    var all by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title("Needs you", needs.size)
        if (needs.isEmpty()) Text("Nothing is waiting on you.", style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(horizontal = 4.dp))
        else Panel { needs.forEachIndexed { i, row -> if (i > 0) Hairline(); ReviewLine(row) { onOpen(row.thread_id) } } }
    }
    if (review.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title("Needs review", review.size)
        val shown = if (all) review else review.take(REVIEW_SHOWN)
        Panel { shown.forEachIndexed { i, row -> if (i > 0) Hairline(); ReviewLine(row) { onOpen(row.thread_id) } } }
        if (review.size > REVIEW_SHOWN) Text(
            if (all) "Show less" else "Show ${review.size - REVIEW_SHOWN} more", style = TrekType.footnote, color = c.muted,
            modifier = Modifier.padding(horizontal = 4.dp).clickable(role = Role.Button) { all = !all },
        )
    }
    if (r.empty) {
        Panel {
            Text(
                when (r.range) { "week" -> "No activity this week."; "all" -> "No activity yet."; else -> "No activity today." },
                style = TrekType.headline, color = c.text,
            )
            r.invitation?.let { Text(it, style = TrekType.subheadline, color = c.muted) }
            Spacer(Modifier.height(4.dp))
            InkButton("New thread", onNewThread, icon = R.drawable.lucide_square_pen)
        }
        return
    }
    r.totals?.let { TotalsGrid(it) }
    r.chart?.takeIf { it.bars.isNotEmpty() }?.let { TurnsCard(it) }
    if (r.projects.isNotEmpty()) UseTable("Projects", r.projects)
    if (r.models.isNotEmpty()) UseTable("Models", r.models)
    // A computer from before the newer Basecamp: its tiles.
    if (r.totals == null && r.tiles.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (t in r.tiles) Panel {
            Text(t.label, style = TrekType.footnote, color = c.muted)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                t.agent?.let { AgentLogo(it.logo ?: it.key, 18.dp) }
                Text(t.figure, style = TrekType.title3, color = c.text)
            }
            t.note?.let { Text(it, style = TrekType.footnote, color = c.muted) }
        }
    }
}

@Composable
private fun Title(text: String, count: Int? = null) {
    val c = Trek.colors
    Row(
        Modifier.padding(horizontal = 4.dp).semantics(mergeDescendants = true) { heading() },
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(text, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
        if (count != null && count > 0) Text("$count", style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
    }
}

@Composable
private fun Panel(content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(18.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(if (c.dark) c.surface else c.raised).border(0.5.dp, c.border, shape)
            .padding(horizontal = 14.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp), content = content,
    )
}

@Composable
private fun Hairline() = HorizontalDivider(thickness = 0.5.dp, color = Trek.colors.text.copy(alpha = 0.06f))

/** A segmented control: one choice of a few. */
@Composable
fun Segmented(options: List<Pair<String, String>>, chosen: String, onPick: (String) -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(c.text.copy(alpha = 0.06f)).padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        for ((wire, label) in options) {
            val on = wire == chosen
            Box(
                Modifier.weight(1f).height(32.dp).clip(RoundedCornerShape(9.dp))
                    .background(if (on) (if (c.dark) c.raised else c.window) else androidx.compose.ui.graphics.Color.Transparent)
                    .then(if (on) Modifier.border(0.5.dp, c.border, RoundedCornerShape(9.dp)) else Modifier)
                    .clickable(role = Role.Tab) { onPick(wire) }
                    .semantics { selected = on }.testTag("range-$wire"),
                contentAlignment = Alignment.Center,
            ) { Text(label, style = TrekType.inter(14f, if (on) FontWeight.SemiBold else FontWeight.Medium), color = if (on) c.text else c.muted) }
        }
    }
}

/** A thread for review: its state mark, title, project and diff, and what it waits on. */
@Composable
private fun ReviewLine(row: ReviewRow, onClick: () -> Unit) {
    val c = Trek.colors
    val (icon, tint) = when {
        row.needs_you || row.status == "needs_you" -> when (row.label) {
            "Question" -> R.drawable.lucide_message_circle_question
            "Plan to review" -> R.drawable.lucide_clipboard_list
            "Approval", "Sub-agent needs you" -> R.drawable.lucide_shield_check
            else -> R.drawable.lucide_circle_alert
        } to c.ember
        row.status == "failed" -> R.drawable.lucide_circle_x to c.failed
        row.status == "paused" -> R.drawable.lucide_clock to c.caution
        else -> R.drawable.lucide_circle_check to c.done
    }
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).padding(vertical = 9.dp).testTag("review-${row.thread_id}"),
        horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        Icon(painterResource(icon), null, tint = tint, modifier = Modifier.padding(top = 2.dp).size(17.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                row.title, style = TrekType.inter(17f, if (row.unseen) FontWeight.SemiBold else FontWeight.Normal), color = c.text,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            val project = row.project?.takeIf { !it.isNone }
            val diff = (row.additions ?: 0) + (row.deletions ?: 0) > 0
            if (project != null || diff) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                project?.let {
                    ProjectBadge(it.hue, it.monogram.ifEmpty { it.name }, 14.dp)
                    Text(it.name, style = TrekType.footnote, color = c.muted, maxLines = 1)
                }
                if (diff) Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(color = c.additions)) { append("+${row.additions ?: 0}") }
                        append(" ")
                        withStyle(SpanStyle(color = c.deletions)) { append("−${row.deletions ?: 0}") }
                    },
                    style = TrekType.mono(12f),
                )
            }
        }
        Text(
            row.label ?: relativeTime(row.updated_at), style = TrekType.footnote,
            color = if (row.needs_you || row.status == "needs_you") c.emberInk else c.muted, maxLines = 1,
            modifier = Modifier.padding(top = 3.dp),
        )
    }
}

/** The range's totals, three to a row. */
@Composable
private fun TotalsGrid(t: Totals) {
    val c = Trek.colors
    val figures = listOf(
        Triple("Threads", "${t.threads}", false), Triple("Turns", "${t.turns}", false), Triple("Tokens", t.tokens_label, false),
        Triple("Cost", t.cost, false), Triple("Failures", "${t.failed}", t.failed > 0), Triple("Agent time", t.agent_time, false),
    )
    Panel {
        for (line in figures.chunked(3)) Row(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
            for ((label, value, alert) in line) Column(
                Modifier.weight(1f).semantics(mergeDescendants = true) {},
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(label, style = TrekType.footnote, color = c.muted)
                Text(value, style = TrekType.inter(20f, FontWeight.SemiBold).copy(fontFeatureSettings = TrekType.tabular), color = if (alert) c.failed else c.text)
            }
        }
    }
}

/** Turns over the range, a bar a stretch, with the computer's axis labels under them. */
@Composable
private fun TurnsCard(chart: Chart) {
    val c = Trek.colors
    Panel {
        Row(Modifier.fillMaxWidth().padding(top = 8.dp)) {
            Text("Turns per ${chart.step}", style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text, modifier = Modifier.weight(1f))
            Text(chart.total, style = TrekType.subheadline, color = c.muted)
        }
        val most = chart.bars.maxOf { it.turns }.coerceAtLeast(1)
        Canvas(
            Modifier.fillMaxWidth().height(96.dp).padding(top = 8.dp)
                .semantics { contentDescription = "Turns per ${chart.step}: ${chart.total}" },
        ) {
            val n = chart.bars.size
            val gap = 2.dp.toPx()
            val w = ((size.width - gap * (n - 1)) / n).coerceAtLeast(1f)
            chart.bars.forEachIndexed { i, b ->
                val h = if (b.turns == 0) 2.dp.toPx() else (size.height * b.turns / most).coerceAtLeast(3.dp.toPx())
                drawRoundRect(
                    if (b.turns == 0) c.text.copy(alpha = 0.08f) else c.working.copy(alpha = 0.85f),
                    Offset(i * (w + gap), size.height - h), Size(w, h), CornerRadius(w.coerceAtMost(3.dp.toPx()) / 2),
                )
            }
        }
        // Each label under its bar, kept inside the card; one that would overlap the last is left out.
        val n = chart.bars.size.coerceAtLeast(1)
        Layout(
            content = { for (t in chart.ticks) Text(t.label, style = TrekType.caption, color = c.muted, maxLines = 1) },
            modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 6.dp),
        ) { parts, constraints ->
            val width = constraints.maxWidth
            val placed = parts.map { it.measure(Constraints()) }
            val height = placed.maxOfOrNull { it.height } ?: 0
            layout(width, height) {
                var taken = Int.MIN_VALUE
                placed.forEachIndexed { i, p ->
                    val centre = ((chart.ticks[i].bar + 0.5f) / n * width).toInt()
                    val x = (centre - p.width / 2).coerceIn(0, (width - p.width).coerceAtLeast(0))
                    if (x >= taken + 6) {
                        p.place(x, 0)
                        taken = x + p.width
                    }
                }
            }
        }
    }
}

/** A table by project or by model: name and tokens, then threads, turns and failures with the cost. */
@Composable
private fun UseTable(title: String, rows: List<UseRow>) {
    val c = Trek.colors
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title(title)
        Panel {
            rows.forEachIndexed { i, row ->
                if (i > 0) Hairline()
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(Modifier.width(22.dp).padding(top = 2.dp), contentAlignment = Alignment.Center) {
                        when {
                            row.agent != null -> AgentLogo(row.agent.logo ?: row.agent.key, 18.dp)
                            row.project != null && !row.project.isNone -> ProjectBadge(row.project.hue, row.project.monogram.ifEmpty { row.project.name }, 18.dp)
                            else -> Icon(painterResource(R.drawable.lucide_inbox), null, tint = c.muted, modifier = Modifier.size(15.dp))
                        }
                    }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Row {
                            Text(row.label, style = TrekType.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                            Text("${row.tokens_label} tokens", style = TrekType.inter(15f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular), color = c.text)
                        }
                        Row {
                            Text(
                                buildAnnotatedString {
                                    append("${row.threads} ${if (row.threads == 1) "thread" else "threads"} · ${row.turns} ${if (row.turns == 1) "turn" else "turns"}")
                                    if (row.failed > 0) {
                                        append(" · ")
                                        withStyle(SpanStyle(color = c.failed)) { append("${row.failed} failed") }
                                    }
                                },
                                style = TrekType.footnote, color = c.muted, modifier = Modifier.weight(1f),
                            )
                            Text(row.cost, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
                        }
                    }
                }
            }
        }
    }
}
