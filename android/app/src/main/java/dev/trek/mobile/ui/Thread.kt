package dev.trek.mobile.ui

import android.view.WindowManager
import androidx.compose.foundation.background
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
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
@OptIn(ExperimentalMaterial3Api::class)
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
            model.showing(null)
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

    Scaffold(
        containerColor = Trek.colors.window,
        snackbarHost = { SnackbarHost(snack) },
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(row?.thread?.title?.ifEmpty { "New thread" } ?: "Thread", maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                        row?.thread?.let { t ->
                            Text(
                                listOfNotNull(t.agent.name, t.model_label, t.project?.name?.ifEmpty { null }).joinToString(" · "),
                                style = MaterialTheme.typography.bodySmall, color = Trek.colors.muted, maxLines = 1,
                            )
                        }
                    }
                },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = Trek.colors.window),
            )
        },
    ) { pad ->
        Column(Modifier.fillMaxSize().padding(pad).imePadding()) {
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when {
                    state.error != null && !state.store.loaded -> Text(
                        "Couldn't load this thread. ${state.error}", color = Trek.colors.text,
                        modifier = Modifier.align(Alignment.Center).padding(24.dp),
                    )
                    !state.store.loaded -> CircularProgressIndicator(Modifier.align(Alignment.Center), color = Trek.colors.working)
                    else -> LazyColumn(Modifier.fillMaxSize().testTag("transcript"), state = list, contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        items(state.store.items.filter { !it.isPendingRequest }, key = { it.id }) { TranscriptItem(it) }
                    }
                }
            }
            if (pending.isNotEmpty()) {
                Column(
                    Modifier.fillMaxWidth().heightIn(max = 520.dp).verticalScroll(rememberScrollState())
                        .background(Trek.colors.sidebar).padding(12.dp).navigationBarsPadding(),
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
            }
        }
    }
}

/** One transcript item, plainly. */
@Composable
fun TranscriptItem(item: Item) {
    val c = Trek.colors
    when (item.kind) {
        "user" -> Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            Text(
                item.text.orEmpty(), color = c.text, style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier.clip(RoundedCornerShape(16.dp)).background(c.surface).padding(horizontal = 14.dp, vertical = 10.dp),
            )
        }
        "assistant" -> Markdown(item.text.orEmpty())
        "tool" -> Text(
            listOfNotNull(item.title, item.detail?.ifEmpty { null }).joinToString(" "),
            style = Trek.mono, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
        "approval", "question", "plan" -> Text(requestLine(item), style = MaterialTheme.typography.bodyMedium, color = c.muted)
        "notice", "limit", "handoff" -> Text(item.text ?: "${item.from} → ${item.to}", style = MaterialTheme.typography.bodySmall, color = c.muted)
        "error" -> Text(item.text.orEmpty(), style = MaterialTheme.typography.bodyMedium, color = c.failed)
        "turn_end", "reasoning", "changes", "card", "thread_link" -> Unit
        else -> Text("Update Trek on this phone to see this", style = MaterialTheme.typography.bodySmall, color = c.muted)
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
