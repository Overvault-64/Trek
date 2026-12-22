package dev.trek.mobile.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.foundation.layout.BoxWithConstraints
import android.view.WindowManager
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import dev.trek.mobile.R
import dev.trek.mobile.ui.theme.TrekType
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import kotlinx.coroutines.flow.MutableStateFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ThreadUi
import dev.trek.mobile.proto.Item
import dev.trek.mobile.ui.theme.Trek

/**
 * A thread: its transcript, and what it asks of you pinned at the bottom (approval, question,
 * plan) until the computer says it's answered, from here or from the computer.
 */
@Composable
fun ThreadScreen(model: AppModel, key: String, onBack: () -> Unit) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val state by model.thread(key).collectAsStateWithLifecycle()
    val row = ui.threads.firstOrNull { it.key == key } ?: ui.unlisted[key]
    val snack = remember { SnackbarHostState() }
    DisposableEffect(key) {
        model.openThread(key)
        model.showing(key)
        onDispose {
            // A screen sliding out mustn't undo the one that came in over it.
            model.stopShowing(key)
            model.closeThread(key)
        }
    }
    LaunchedEffect(Unit) { model.notices.collect { snack.showSnackbar(it) } }
    val agent = row?.thread?.agent?.name?.ifEmpty { null } ?: "The agent"
    // A sub-agent's request is read from its own transcript and answered here, as on the computer.
    val host = ui.hosts.firstOrNull { it.hostId == row?.hostId }
    val kidKey = row?.thread?.needs_thread
        ?.takeIf { host?.features?.contains("sub_agents") == true }
        ?.let { "${row.hostId}:$it" }
    DisposableEffect(kidKey) {
        kidKey?.let(model::openThread)
        onDispose { kidKey?.let(model::closeThread) }
    }
    val kidFlow = remember(kidKey) { kidKey?.let(model::thread) ?: MutableStateFlow(ThreadUi()) }
    val kidState by kidFlow.collectAsStateWithLifecycle()
    val kidAgent = kidKey?.let { model.row(it)?.thread?.agent?.name?.ifEmpty { null } } ?: "A sub-agent"
    val pending = state.store.pending.map { Triple(it, key, agent) } +
        (if (kidKey != null) kidState.store.pending.map { Triple(it, kidKey, kidAgent) } else emptyList())
    // A secret is being asked for: no screenshots, and a blank preview in Recents, while any such
    // card is up (one flag for the screen, so answering one doesn't lift it from another).
    val secret = pending.any { (p, _, _) -> p.kind == "question" && p.questions.orEmpty().any { it.secret } }
    if (secret) {
        val activity = LocalContext.current as? android.app.Activity
        DisposableEffect(activity) {
            activity?.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            onDispose { activity?.window?.clearFlags(WindowManager.LayoutParams.FLAG_SECURE) }
        }
    }
    val armKey = pending.map { (p, owner, _) -> owner to p.id }
    val list = rememberLazyListState()
    LaunchedEffect(state.store.items.size) {
        if (state.store.items.isNotEmpty()) list.scrollToItem(state.store.items.size - 1)
    }

    val c = Trek.colors
    val under by remember { derivedStateOf { list.canScrollBackward } }
    BoxWithConstraints(Modifier.fillMaxSize().background(c.window).imePadding()) {
        // The requests may take all the room under the bar but a strip of transcript, as on the
        // iPhone; past that they scroll.
        val cardsMax = (maxHeight - WindowInsets.statusBars.asPaddingValues().calculateTopPadding() - BarHeight - 64.dp)
            .coerceAtLeast(140.dp)
        val cardsScroll = rememberScrollState()
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when {
                    state.error != null && !state.store.loaded -> Text(
                        "Couldn't load this thread. ${state.error}", color = c.text, style = TrekType.subheadline,
                        modifier = Modifier.align(Alignment.Center).padding(24.dp),
                    )
                    !state.store.loaded -> CircularProgressIndicator(Modifier.align(Alignment.Center).size(28.dp), color = c.muted, strokeWidth = 2.5.dp)
                    else -> LazyColumn(
                        Modifier.fillMaxSize().testTag("transcript"), state = list,
                        contentPadding = PaddingValues(
                            start = 20.dp, end = 20.dp, bottom = 16.dp,
                            top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + BarHeight + 12.dp,
                        ),
                        verticalArrangement = Arrangement.spacedBy(18.dp),
                    ) {
                        items(state.store.items.filter { !it.isPendingRequest }, key = { it.id }) { TranscriptItem(it) }
                    }
                }
            }
            if (pending.isNotEmpty()) {
                Column(
                    Modifier.fillMaxWidth().heightIn(max = cardsMax)
                        .background(Brush.verticalGradient(0f to c.window.copy(alpha = 0f), 0.06f to c.window))
                        // The inset sits outside the scroll: a tall card scrolls above the gesture
                        // bar, never under it.
                        .navigationBarsPadding()
                        // A cut edge fades while there's more that way, so it reads as "scroll".
                        .fadeEdges(cardsScroll.canScrollBackward, cardsScroll.canScrollForward)
                        .verticalScroll(cardsScroll)
                        .padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    for ((p, owner, who) in pending) {
                        // Keyed by request: a card's state (busy, a tap under way) never passes to the next one.
                        key(owner, p.id) {
                            RequestCard(
                                p, who, host?.sessionApprovals,
                                answer = { r, done -> model.answerLater(owner, p.request_id.orEmpty(), r, done) },
                                onNotice = model::notice,
                                arm = armKey,
                            )
                        }
                    }
                }
            } else {
                Spacer(Modifier.navigationBarsPadding())
            }
        }
        val t = row?.thread
        TopGround(under = under, title = null, showTitle = false, leading = {
            GlassCircle(R.drawable.lucide_chevron_left, "Back", onBack, Modifier.testTag("back"))
            Column(Modifier.padding(start = 4.dp, end = 64.dp)) {
                Text(
                    t?.title?.ifEmpty { "New thread" } ?: "Thread", style = TrekType.headline, color = c.text,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() },
                )
                val sub = listOfNotNull(t?.project?.takeIf { !it.isNone }?.name?.ifEmpty { null }, t?.branch, t?.model_label).joinToString(" · ")
                if (sub.isNotEmpty()) Text(sub, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        })
        Toasts(snack)
    }
}

/** One transcript item, as Trek on iPhone draws it. */
@Composable
fun TranscriptItem(item: Item) {
    val c = Trek.colors
    when (item.kind) {
        "user" -> Row(Modifier.fillMaxWidth().padding(start = 48.dp), horizontalArrangement = Arrangement.End) {
            val shape = RoundedCornerShape(18.dp)
            Text(
                item.text.orEmpty(), color = c.text, style = TrekType.inter(16f, extraLine = 2f),
                modifier = Modifier.clip(shape).background(c.surface).border(0.5.dp, c.border, shape).padding(horizontal = 15.dp, vertical = 11.dp),
            )
        }
        "assistant" -> Markdown(item.text.orEmpty())
        "tool" -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Icon(painterResource(R.drawable.lucide_square_terminal), null, tint = c.muted, modifier = Modifier.size(14.dp))
            Text(
                listOfNotNull(item.title, item.detail?.ifEmpty { null }).joinToString(" "),
                style = TrekType.mono(13f), color = c.text.copy(alpha = 0.85f), maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
        "approval", "question", "plan" -> Line(R.drawable.lucide_shield_check, requestLine(item), c.muted)
        "notice", "handoff" -> Line(R.drawable.lucide_info, item.text ?: "${item.from} → ${item.to}", c.muted)
        "limit" -> Line(R.drawable.lucide_clock, item.text.orEmpty(), c.text)
        "error" -> Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(c.failed.copy(alpha = 0.08f)).padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(painterResource(R.drawable.lucide_triangle_alert), null, tint = c.failed, modifier = Modifier.padding(top = 2.dp).size(15.dp))
            Text(item.text.orEmpty(), style = TrekType.subheadline, color = c.failed)
        }
        "turn_end", "reasoning", "changes", "card", "thread_link" -> Unit
        else -> Line(R.drawable.lucide_info, "Update Trek on this phone to see this", c.muted)
    }
}

/** A quiet line in the transcript: a mark and words. */
@Composable
private fun Line(icon: Int, text: String, color: androidx.compose.ui.graphics.Color) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Icon(painterResource(icon), null, tint = color, modifier = Modifier.padding(top = 2.dp).size(15.dp))
        Text(text, style = TrekType.subheadline, color = color)
    }
}

internal fun requestLine(item: Item): String = when (item.kind) {
    "approval" -> "${item.title ?: "Request"}: ${when (item.state) {
        "allowed" -> "allowed"
        "allowed_for_session" -> "allowed for the session"
        "denied" -> "denied"
        else -> "resolved"
    }}"
    "question" -> {
        // A secret answer (a password, a key) is never shown again.
        val secret = item.questions.orEmpty().filter { it.secret }.map { it.question }.toSet()
        "Question: " + (item.answers?.joinToString("; ") { if (it.question in secret) "••••••" else it.answer } ?: "resolved")
    }
    else -> "Plan: " + when (item.state) {
        "approved" -> "approved"
        "rejected" -> "sent back"
        else -> "resolved"
    }
}

/** Fades the content's top and bottom edges out, each only while it's on. */
private fun Modifier.fadeEdges(top: Boolean, bottom: Boolean, fade: Dp = 24.dp): Modifier =
    if (!top && !bottom) this else this
        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
        .drawWithContent {
            drawContent()
            val h = fade.toPx().coerceAtMost(size.height / 2)
            if (top) drawRect(
                Brush.verticalGradient(listOf(Color.Transparent, Color.Black), startY = 0f, endY = h),
                blendMode = BlendMode.DstIn,
            )
            if (bottom) drawRect(
                Brush.verticalGradient(listOf(Color.Black, Color.Transparent), startY = size.height - h, endY = size.height),
                blendMode = BlendMode.DstIn,
            )
        }
