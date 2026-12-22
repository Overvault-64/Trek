package dev.trek.mobile.ui

import androidx.compose.ui.draw.drawBehind
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R
import dev.trek.mobile.model.Block
import dev.trek.mobile.model.StepWords
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.proto.ContextUse
import dev.trek.mobile.proto.Cost
import dev.trek.mobile.proto.Item
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** How many of a run's newest steps show when it opens; "Show earlier" adds 200 at a time. */
private const val SHOWN_AT_FIRST = 40

/**
 * A run of the agent's steps, folded to one line ("Thought once · edited 2 files") that opens to
 * the steps themselves, as on the iPhone. `open` is the reader's choice, or null for the default.
 */
@Composable
fun StepsRow(block: Block.Steps, open: Boolean, onToggle: () -> Unit) {
    val c = Trek.colors
    val turn by animateFloatAsState(if (open) 90f else 0f, tween(220), label = "chevron")
    Column(Modifier.fillMaxWidth().testTag("steps")) {
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button, onClick = onToggle)
                .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }.padding(vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(
                painterResource(R.drawable.ic_chevron_right), null, tint = c.muted,
                modifier = Modifier.size(sym(11f)).rotate(turn),
            )
            val words = buildAnnotatedString {
                append(block.summary)
                if (block.failed > 0) {
                    append(" · ")
                    withStyle(SpanStyle(color = c.failed)) { append("${block.failed} failed") }
                }
            }
            val shimmer = if (block.running && !reduceMotion()) {
                val t = rememberInfiniteTransition(label = "shimmer")
                t.animateFloat(1f, 0.45f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Reverse), label = "a").value
            } else 1f
            Text(words, style = TrekType.subheadline, color = c.muted, modifier = Modifier.graphicsLayer { alpha = shimmer })
        }
        if (open) {
            var shown by remember(block.id) { mutableStateOf(SHOWN_AT_FIRST) }
            val hidden = (block.items.size - shown).coerceAtLeast(0)
            // The line down the side is drawn, not measured: a chart in a step can't say its height ahead.
            Box(Modifier.padding(start = 6.dp, top = 8.dp)) {
                Column(
                    Modifier.drawBehind {
                        val inset = 6.dp.toPx()
                        drawRect(c.border, Offset(0f, inset), Size(1.dp.toPx(), (size.height - 2 * inset).coerceAtLeast(0f)))
                    },
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    if (hidden > 0) {
                        Text(
                            if (hidden > 200) "Show 200 earlier · $hidden in all" else "Show $hidden earlier",
                            style = TrekType.footnote, color = c.emberInk,
                            modifier = Modifier.padding(start = 19.dp).clickable(role = Role.Button) { shown += 200 }.padding(vertical = 5.dp),
                        )
                    }
                    for (item in block.items.takeLast(shown)) StepRow(item)
                }
            }
        }
    }
}

/** One step in an open run: its mark, what it did, and how it went; a tap opens its detail. */
@Composable
internal fun StepRow(item: Item) {
    val c = Trek.colors
    val more = StepWords.hasMore(item)
    var open by remember(item.id) { mutableStateOf(false) }
    val failed = item.status == "failed" || item.status == "denied"
    val running = item.kind == "tool" && item.status == "running"
    val tint = when {
        failed -> c.failed
        running -> c.working
        else -> c.muted
    }
    Column {
        Row(
            Modifier.fillMaxWidth().then(if (more) Modifier.clickable(role = Role.Button) { open = !open } else Modifier).padding(vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.width(10.dp).height(1.dp).background(c.border))
            Spacer(Modifier.width(9.dp))
            Box(Modifier.size(22.dp), contentAlignment = Alignment.Center) {
                Icon(painterResource(stepIcon(item)), null, tint = tint, modifier = Modifier.requiredSize(sym(13f, stepFactor(item))))
            }
            Spacer(Modifier.width(6.dp))
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (item.kind == "reasoning") {
                    Text("Thought process", style = TrekType.subheadline, color = c.muted)
                } else {
                    Text(StepWords.verb(item), style = TrekType.subheadline, color = c.muted)
                    val detail = item.detail.orEmpty()
                    if (StepWords.isFile(item)) FileChip(detail, item.added ?: 0, item.removed ?: 0)
                    else if (detail.isNotEmpty()) Text(
                        detail, style = TrekType.mono(13.5f), color = c.text.copy(alpha = 0.85f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) {
                when {
                    running -> Spinner(c.working, Modifier.size(15.dp))
                    failed -> Icon(painterResource(R.drawable.ic_xmark_circle), "Failed", tint = c.failed, modifier = Modifier.size(sym(11f)))
                    item.kind == "tool" -> Icon(painterResource(R.drawable.ic_checkmark), "Done", tint = c.muted.copy(alpha = 0.7f), modifier = Modifier.size(sym(11f)))
                }
            }
        }
        if (open) Column(Modifier.padding(start = 41.dp, bottom = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (item.kind == "reasoning") {
                Markdown(item.text.orEmpty(), color = c.muted, size = 15f, live = item.streaming == true)
            } else {
                val detail = item.detail.orEmpty()
                if (detail.length > 38 || item.tool == "command") Text(detail, style = TrekType.mono(12f), color = c.text.copy(alpha = 0.85f))
                item.output?.takeIf { it.isNotEmpty() }?.let { out ->
                    val shape = RoundedCornerShape(Trek.corner(10f))
                    Box(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape)) {
                        Text(
                            out, style = TrekType.mono(11.5f), color = if (failed) c.failed else c.muted, softWrap = false,
                            modifier = Modifier.horizontalScroll(rememberScrollState()).padding(10.dp),
                        )
                    }
                }
            }
        }
    }
}

/** A step's symbol, as the iPhone's `StepRow.symbol` picks it. */
private fun stepIcon(item: Item): Int = if (item.kind == "reasoning") R.drawable.ic_text_bubble else when (item.tool) {
    "command" -> R.drawable.ic_apple_terminal
    "read" -> R.drawable.ic_doc_text
    "edit" -> R.drawable.ic_square_and_pencil
    "search" -> R.drawable.ic_magnifyingglass
    "web" -> R.drawable.ic_globe
    "agent" -> R.drawable.ic_person_2
    else -> R.drawable.ic_wrench_adjustable
}

private fun stepFactor(item: Item): Float = if (item.kind != "reasoning" && item.tool == "agent") 1.37f else 1.2f

/**
 * A sub-agent the agent sent out (the iPhone's `SubAgentCallRow`): its agent's logo with a state
 * dot on its corner, what it was asked, the computer's words for where it stands, and how long it
 * has worked. With [onOpen], a tap opens it: its thread, or what it's doing.
 */
@Composable
fun SubAgentRow(item: Item, onOpen: (() -> Unit)? = null) {
    val c = Trek.colors
    val link = item.sub_agent ?: return
    val live = link.state == "running" || link.state == "needs_you"
    val now = if (live && link.since != null) rememberNow() else 0L
    val time = when {
        live && link.since != null -> duration(((now - link.since) / 1000).coerceAtLeast(0))
        else -> link.took_secs?.let { duration(it.toLong()) }
    }
    val detail = link.detail?.trim()?.ifEmpty { null } ?: subAgentLabel(link.state)
    val label = link.label.ifEmpty { "Sub-agent" }
    val opens = onOpen != null
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(c.text.copy(alpha = 0.04f)).border(0.75.dp, c.border, shape)
            .then(
                if (opens) Modifier.clickable(role = Role.Button, onClickLabel = if (link.thread_id != null) "Open its thread" else "Show what it's doing") { onOpen?.invoke() }
                else Modifier,
            )
            .clearAndSetSemantics {
                contentDescription = "Sub-agent $label. $detail"
                if (opens) role = Role.Button
            }
            .padding(horizontal = 12.dp, vertical = 10.dp)
            .testTag("subagent-row"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        Box {
            AgentLogo(link.agent?.logo ?: link.agent?.key.orEmpty(), 26.dp)
            Box(
                Modifier.align(Alignment.BottomEnd).offset(4.dp, 4.dp).clip(CircleShape).background(c.window).padding(2.dp),
                contentAlignment = Alignment.Center,
            ) {
                val tint = subAgentColor(link.state)
                if (link.state == "running") Breathing(tint, Modifier.size(9.dp))
                else Box(Modifier.size(9.dp).clip(CircleShape).background(tint))
            }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(label, style = TrekType.subheadline.copy(fontWeight = FontWeight.Medium), color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                detail, style = TrekType.footnote, color = if (link.state == "failed") c.failed else c.muted,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (time != null) Text(time, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1)
        if (opens) Icon(painterResource(R.drawable.ic_chevron_right), null, tint = c.muted, modifier = Modifier.size(sym(12f)))
    }
}

/** A file as a chip: its name in mono, and the lines it added and removed. */
@Composable
fun FileChip(path: String, added: Int, removed: Int, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val name = path.trimEnd('/').substringAfterLast('/') + if (path.endsWith("/")) "/" else ""
    val shape = RoundedCornerShape(6.dp)
    Row(
        modifier.heightIn(min = 23.dp).clip(shape).background(c.text.copy(alpha = 0.06f)).border(0.75.dp, c.text.copy(alpha = 0.14f), shape)
            .padding(start = 5.dp, end = 7.5.dp, top = 2.dp, bottom = 2.dp)
            .semantics(mergeDescendants = true) { contentDescription = "$path, $added added, $removed removed" },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Icon(painterResource(R.drawable.ic_doc_text), null, tint = c.muted, modifier = Modifier.size(sym(11f)))
        Text(
            name, style = TrekType.mono(12.5f, FontWeight.Medium), color = c.text.copy(alpha = 0.9f),
            maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f, fill = false),
        )
        if (added + removed > 0) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("+$added", style = TrekType.mono(11f, FontWeight.Medium), color = c.additions)
            Text("−$removed", style = TrekType.mono(11f, FontWeight.Medium), color = c.deletions)
        }
    }
}

/**
 * The files a finished turn changed, by folder, with what each gained and lost. With [onOpen], a
 * file's row opens its diff, and "View diff" the list of them (null).
 */
@Composable
fun ChangesCard(files: List<ChangedFile>, project: String? = null, onOpen: ((String?) -> Unit)? = null) {
    if (files.isEmpty()) return
    val c = Trek.colors
    val shape = RoundedCornerShape(14.dp)
    val added = files.sumOf { it.added }
    val removed = files.sumOf { it.removed }
    Column(
        Modifier.fillMaxWidth().clip(shape).background(c.text.copy(alpha = 0.025f)).border(0.75.dp, c.text.copy(alpha = 0.10f), shape).testTag("changes"),
    ) {
        Row(Modifier.fillMaxWidth().heightIn(min = 40.dp).padding(start = 14.dp, end = if (onOpen != null) 6.dp else 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                "CHANGED FILES (${files.size})", style = TrekType.inter(12f, FontWeight.Medium).copy(letterSpacing = 0.3.sp), color = c.muted,
            )
            if (added + removed > 0) {
                Text(" · ", style = TrekType.caption, color = c.muted)
                DiffStat(added, removed, 12f)
            }
            if (onOpen != null) {
                Spacer(Modifier.weight(1f))
                Row(
                    Modifier.heightIn(min = 34.dp).clickable(role = Role.Button) { onOpen(null) }.padding(horizontal = 8.dp).testTag("view-diff"),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Icon(painterResource(R.drawable.ic_doc_text_magnifyingglass), null, tint = c.text.copy(alpha = 0.85f), modifier = Modifier.size(sym(11f)))
                    Text("View diff", style = TrekType.inter(12f, FontWeight.SemiBold), color = c.text.copy(alpha = 0.85f))
                }
            }
        }
        HorizontalDivider(thickness = 0.5.dp, color = c.text.copy(alpha = 0.07f))
        // By folder: the project's own first, under its name, then the rest by path.
        val byFolder = files.groupBy { it.path.substringBeforeLast('/', "") }.toSortedMap()
        var folded by remember { mutableStateOf(setOf<String>()) }
        Column(Modifier.padding(vertical = 6.dp)) {
            for ((folder, list) in byFolder) {
                val shut = folder in folded
                val label = folder.ifEmpty { project ?: "" }
                if (label.isNotEmpty()) Row(
                    Modifier.fillMaxWidth().heightIn(min = 32.dp)
                        .clickable(role = Role.Button) { folded = if (shut) folded - folder else folded + folder }
                        .semantics { stateDescription = if (shut) "Collapsed" else "Expanded" }
                        .padding(horizontal = 14.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    Icon(
                        painterResource(R.drawable.ic_chevron_right), null, tint = c.muted,
                        modifier = Modifier.size(sym(9f)).rotate(if (shut) 0f else 90f),
                    )
                    Icon(painterResource(R.drawable.ic_folder), null, tint = c.muted, modifier = Modifier.size(sym(13f)))
                    Text(
                        label, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (shut) Text("${list.size}", style = TrekType.footnote, color = c.muted.copy(alpha = 0.7f))
                }
                if (!shut) for (f in list) ChangedRow(f, indent = label.isNotEmpty(), onOpen)
            }
        }
    }
}

@Composable
private fun ChangedRow(f: ChangedFile, indent: Boolean, onOpen: ((String?) -> Unit)? = null) {
    val c = Trek.colors
    val gone = f.status == "deleted"
    Row(
        Modifier.fillMaxWidth().heightIn(min = 34.dp)
            .then(if (onOpen != null) Modifier.clickable(onClickLabel = "View diff") { onOpen(f.path) }.testTag("changed-${f.path}") else Modifier)
            .padding(start = if (indent) 30.dp else 14.dp, end = 14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(R.drawable.ic_doc_text), null, tint = c.muted, modifier = Modifier.size(sym(13f)))
        // The name and its tag take what's left, so the counts line up at the right edge.
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                f.path.substringAfterLast('/'), style = TrekType.subheadline.copy(
                    textDecoration = if (gone) androidx.compose.ui.text.style.TextDecoration.LineThrough else null,
                ),
                color = if (gone) c.muted else c.text.copy(alpha = 0.92f), maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            val tag: Pair<String, Color>? = when {
                f.status == "added" || f.status == "untracked" -> "new" to c.additions
                gone -> "deleted" to c.deletions
                f.from != null -> "from ${f.from.substringAfterLast('/')}" to c.muted
                else -> null
            }
            tag?.let { (words, color) ->
                Text(
                    words, style = TrekType.inter(11f, FontWeight.Medium), color = color,
                    modifier = Modifier.clip(RoundedCornerShape(4.dp)).background(color.copy(alpha = 0.12f)).padding(horizontal = 5.dp, vertical = 1.dp),
                )
            }
        }
        if (f.binary) Text("binary", style = TrekType.caption, color = c.muted) else DiffStat(f.added, f.removed, 12f)
    }
}

/** How full the context is, as a ring: ink, then caution past 75%, red past 90%. */
@Composable
fun ContextRing(percent: Int, size: androidx.compose.ui.unit.Dp, line: androidx.compose.ui.unit.Dp) {
    val c = Trek.colors
    val color = when {
        percent >= 90 -> c.failed
        percent >= 75 -> c.caution
        else -> c.text.copy(alpha = 0.75f)
    }
    Canvas(Modifier.size(size)) {
        val w = line.toPx()
        val inset = w / 2
        val arc = Size(this.size.width - w, this.size.height - w)
        drawArc(c.text.copy(alpha = 0.14f), 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(w))
        drawArc(color, -90f, 360f * percent.coerceIn(0, 100) / 100f, false, Offset(inset, inset), arc, style = Stroke(w, cap = StrokeCap.Round))
    }
}

/** Under the thread's title: how full its context is and what it costs; a tap says more. */
@Composable
fun ContextPill(context: ContextUse?, cost: Cost?, onClick: () -> Unit, modifier: Modifier = Modifier) {
    if (context == null && cost == null) return
    val c = Trek.colors
    Row(
        modifier.height(30.dp).glass(RoundedCornerShape(50)).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 11.dp)
            .testTag("context-pill")
            .clearAndSetSemantics {
                contentDescription = listOfNotNull(
                    context?.let { "Context ${it.percent}% used" }, cost?.label?.ifEmpty { null }, cost?.cached,
                ).joinToString(", ")
                role = Role.Button
            },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (context != null) {
            ContextRing(context.percent, 14.dp, 2.dp)
            Text(
                "${context.percent}%", style = TrekType.inter(13f, FontWeight.Medium),
                color = if (context.percent >= 90) c.failed else c.text,
            )
        }
        cost?.label?.takeIf { it.isNotEmpty() }?.let {
            if (context != null) Text("·", style = TrekType.inter(13f, FontWeight.Medium), color = c.muted.copy(alpha = 0.7f))
            Text(it, style = TrekType.inter(13f, FontWeight.Medium), color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        cost?.cached?.let {
            Text("·", style = TrekType.inter(13f, FontWeight.Medium), color = c.muted.copy(alpha = 0.7f))
            Text(it, style = TrekType.inter(13f, FontWeight.Medium), color = c.muted, maxLines = 1)
        }
    }
}

/** What the context pill opens: the tokens used of the window, then what the thread costs. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ContextSheet(context: ContextUse?, cost: Cost?, onDismiss: () -> Unit) {
    val c = Trek.colors
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.raised) {
        Column(Modifier.padding(start = 22.dp, end = 22.dp, bottom = 28.dp).testTag("context-sheet"), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            if (context != null) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                ContextRing(context.percent, 34.dp, 3.dp)
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text("${context.percent}% context used", style = TrekType.headline, color = c.text)
                    Text(
                        "${StepWords.tokens(context.used)} of ${StepWords.tokens(context.window)} tokens",
                        style = TrekType.subheadline, color = c.muted,
                    )
                }
            }
            if (context != null && cost != null) HorizontalDivider(thickness = 0.5.dp, color = c.border)
            if (cost != null) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(cost.label, style = TrekType.headline, color = c.text)
                val billing = when (cost.billing) {
                    "plan" -> "Covered by a plan" to R.drawable.ic_checkmark_seal
                    "metered" -> "Billed per token" to R.drawable.ic_creditcard
                    "local" -> "Runs on the computer: not billed" to R.drawable.ic_desktopcomputer
                    else -> null
                }
                billing?.let { (words, icon) ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(painterResource(icon), null, tint = c.muted, modifier = Modifier.size(sym(15f)))
                        Text(words + (cost.plan?.let { " · $it" } ?: ""), style = TrekType.subheadline, color = c.text)
                    }
                }
                cost.detail?.let { Text(it, style = TrekType.footnote, color = c.muted) }
                cost.cached?.let { Text(it, style = TrekType.subheadline, color = c.text) }
                cost.cached_detail?.let { Text(it, style = TrekType.footnote, color = c.muted) }
            }
        }
    }
}
