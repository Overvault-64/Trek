package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Note
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NoteSummary
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The computer's notes, newest first: a search field, a New note button, and a swipe to delete
 * (the computer keeps deleted notes in its Deleted folder). A note opens to read or write.
 */
@Composable
fun NotesScreen(model: AppModel, onOpen: (hostId: String, noteId: String) -> Unit) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    val hostId = model.mainHost()
    val name = ui.hosts.firstOrNull { it.hostId == hostId }?.name ?: "your computer"
    var notes by remember(hostId) { mutableStateOf<List<NoteSummary>?>(null) }
    var failed by remember(hostId) { mutableStateOf<String?>(null) }
    var asked by remember { mutableIntStateOf(0) }
    var query by rememberSaveable { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    val toasts = remember { SnackbarHostState() }
    LaunchedEffect(Unit) { model.notices.collect { toasts.showSnackbar(it) } }
    LaunchedEffect(hostId, asked) {
        if (hostId == null) return@LaunchedEffect
        try {
            notes = model.ask(hostId, ClientMessage.Notes).read<NotesReply>().notes.sortedByDescending { it.modified }
            failed = null
        } catch (e: RequestFailed) {
            failed = e.message
        }
    }
    val list = rememberLazyListState()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val shown = notes.orEmpty().filter { query.isBlank() || it.title.contains(query, true) || it.preview.contains(query, true) }
    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.PANE, 300.dp)
        LazyColumn(
            Modifier.fillMaxSize().testTag("notes"), state = list,
            contentPadding = PaddingValues(top = top + BarHeight + 4.dp, bottom = bottom + TabBarRoom + NewThreadRoom + 32.dp),
        ) {
            item(key = "title") { LargeTitle("Notes") }
            item(key = "search") {
                Row(
                    Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().height(40.dp)
                        .clip(RoundedCornerShape(12.dp)).background(c.text.copy(alpha = 0.07f)).padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(painterResource(R.drawable.lucide_search), null, tint = c.muted, modifier = Modifier.size(16.dp))
                    Box(Modifier.weight(1f)) {
                        if (query.isEmpty()) Text("Search", style = TrekType.body, color = c.muted)
                        BasicTextField(
                            query, { query = it }, singleLine = true, textStyle = TrekType.body.copy(color = c.text), cursorBrush = SolidColor(c.text),
                            modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Search notes" },
                        )
                    }
                }
            }
            when {
                notes == null && failed != null -> item(key = "failed") {
                    Column(Modifier.padding(24.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("$name isn't answering. Your notes are on it.", style = TrekType.subheadline, color = c.muted)
                        QuietButton("Try again", { asked++ })
                    }
                }
                notes == null -> item(key = "asking") {
                    Box(Modifier.fillMaxWidth().padding(top = 60.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(Modifier.size(20.dp), color = c.muted, strokeWidth = 2.dp)
                    }
                }
                notes.orEmpty().isEmpty() -> item(key = "empty") {
                    Column(
                        Modifier.fillMaxWidth().padding(top = 80.dp, start = 32.dp, end = 32.dp),
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(painterResource(R.drawable.lucide_notebook_text), null, tint = c.muted, modifier = Modifier.size(32.dp))
                        Text("No notes", style = TrekType.title3, color = c.text)
                        Text("Jot something down here or in Notes on $name.", style = TrekType.subheadline, color = c.muted)
                    }
                }
            }
            items(shown, key = { it.id }) { n ->
                NoteRow(n, onClick = { hostId?.let { onOpen(it, n.id) } }, onDelete = {
                    val h = hostId ?: return@NoteRow
                    notes = notes?.filterNot { it.id == n.id }
                    scope.launch {
                        try {
                            model.tell(h, ClientMessage.DeleteNote(n.id))
                        } catch (e: RequestFailed) {
                            toasts.showSnackbar(e.message ?: "Couldn't delete the note.")
                            asked++
                        }
                    }
                })
            }
        }
        TopGround(under = list.canScrollBackward, title = "Notes", showTitle = list.firstVisibleItemIndex > 0, art = ArtSurface.PANE, trailing = {
            if (hostId != null) GlassCircle(R.drawable.lucide_square_pen, "New note", onClick = {
                scope.launch {
                    try {
                        val note = model.ask(hostId, ClientMessage.CreateNote("")).read<NoteReply>().note
                        onOpen(hostId, note.id)
                    } catch (e: RequestFailed) {
                        toasts.showSnackbar(e.message ?: "Couldn't start a note.")
                    }
                }
            }, Modifier.testTag("new-note"))
        })
        Toasts(toasts)
    }
}

@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun NoteRow(n: NoteSummary, onClick: () -> Unit, onDelete: () -> Unit) {
    val c = Trek.colors
    val gone by rememberUpdatedState(onDelete)
    val swipe = rememberSwipeToDismissBoxState(confirmValueChange = {
        if (it == SwipeToDismissBoxValue.EndToStart) { gone(); true } else false
    })
    SwipeToDismissBox(
        swipe, enableDismissFromStartToEnd = false,
        backgroundContent = {
            Box(Modifier.fillMaxSize().background(c.failed).padding(end = 24.dp), contentAlignment = Alignment.CenterEnd) {
                Icon(painterResource(R.drawable.lucide_trash_2), "Delete", tint = androidx.compose.ui.graphics.Color.White, modifier = Modifier.size(20.dp))
            }
        },
    ) {
        Column(
            Modifier.fillMaxWidth().background(c.window).clickable(role = Role.Button, onClick = onClick)
                .semantics { customActions = listOf(CustomAccessibilityAction("Delete") { gone(); true }) }
                .padding(horizontal = 20.dp, vertical = 11.dp).testTag("note-${n.id}"),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    n.title.ifBlank { "Empty note. Tap to write." }, style = TrekType.inter(17f, FontWeight.SemiBold),
                    color = if (n.title.isBlank()) c.muted else c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                )
                Text(relativeTime(n.modified), style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = c.muted.copy(alpha = 0.8f))
            }
            if (n.preview.isNotBlank()) Text(n.preview, style = TrekType.subheadline, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

/**
 * One note, to read and write. It saves itself a moment after typing stops and when it's left. If
 * it changed on the computer meanwhile, a card asks which to keep.
 */
@Composable
fun NoteScreen(model: AppModel, hostId: String, noteId: String, onBack: () -> Unit) {
    val c = Trek.colors
    val name = model.ui.value.hosts.firstOrNull { it.hostId == hostId }?.name ?: "your computer"
    var note by remember(noteId) { mutableStateOf<Note?>(null) }
    // What's on screen, and what the computer has: both kept through a rotation.
    var body by rememberSaveable(noteId) { mutableStateOf<String?>(null) }
    var saved by rememberSaveable(noteId) { mutableStateOf<String?>(null) }
    var base by rememberSaveable(noteId) { mutableStateOf<Long?>(null) }
    var failed by remember(noteId) { mutableStateOf<String?>(null) }
    var unsaved by remember(noteId) { mutableStateOf(false) }
    var conflict by remember(noteId) { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }
    var asked by remember { mutableIntStateOf(0) }
    // Saves run here, so typing while one is out doesn't cancel it.
    val scope = rememberCoroutineScope()
    LaunchedEffect(noteId, asked) {
        try {
            val n = model.ask(hostId, ClientMessage.GetNote(noteId)).read<NoteReply>().note
            note = n
            val fresh = body == null || conflict != null
            if (fresh) {
                body = n.body
                saved = n.body
                base = n.modified
                model.noteOpened(hostId, n, fresh = true)
            } else {
                // Back after a rotation: saves still go from the version the words were made on.
                model.noteOpened(hostId, n.copy(modified = base ?: n.modified), fresh = false)
            }
            conflict = null
            failed = null
        } catch (e: RequestFailed) {
            failed = e.message
        }
    }
    fun save(force: Boolean = false) {
        val text = body ?: return
        if (note == null || saving || (text == saved && !force)) return
        saving = true
        scope.launch {
            try {
                val n = model.saveNote(hostId, noteId, text, force)
                note = n
                saved = text
                base = n.modified
                conflict = null
                unsaved = false
            } catch (e: RequestFailed) {
                if (e.code == "conflict") conflict = e.message else unsaved = true
            } finally {
                saving = false
            }
            // Typed on while it was out: that goes next.
            if (conflict == null && !unsaved && body != saved) save()
        }
    }
    // A moment after typing stops. Only the wait is cancelled by more typing, never a save.
    LaunchedEffect(body) {
        if (note == null || conflict != null || body == saved) return@LaunchedEffect
        delay(900)
        save()
    }
    // Left with words unsaved: they go anyway, from the app's own scope, after any save still out.
    // While the card asks which version to keep, nothing goes (as on the iPhone), and a toast says so.
    val latest by rememberUpdatedState(body)
    DisposableEffect(noteId) {
        onDispose {
            val text = latest
            if (note == null || text == null || text == saved) return@onDispose
            if (conflict == null) model.saveNoteLater(hostId, noteId, text)
            else model.notice("That note changed on $name, so your last changes to it weren't saved.")
        }
    }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    Box(Modifier.fillMaxSize().background(c.window).imePadding()) {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .padding(top = top + BarHeight + 8.dp, start = 20.dp, end = 20.dp, bottom = 40.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            conflict?.let { words ->
                Column(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(c.emberWash).padding(14.dp).testTag("note-conflict"),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(words, style = TrekType.subheadline, color = c.text)
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        InkButton("Keep mine", { save(force = true) })
                        QuietButton("Use the computer’s version", { asked++ })
                    }
                }
            }
            when {
                body == null && failed != null -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("$name isn't answering. Your notes are on it.", style = TrekType.subheadline, color = c.muted)
                    QuietButton("Try again", { asked++ })
                }
                body == null -> Box(Modifier.fillMaxWidth().padding(top = 60.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(Modifier.size(20.dp), color = c.muted, strokeWidth = 2.dp)
                }
                else -> Box {
                    if (body.isNullOrEmpty()) Text("Write here. It saves to $name.", style = TrekType.body, color = c.muted)
                    BasicTextField(
                        body.orEmpty(), { body = it },
                        textStyle = TrekType.inter(17f, extraLine = 4f).copy(color = c.text), cursorBrush = SolidColor(c.text),
                        modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Note" }.testTag("note-body"),
                    )
                }
            }
        }
        TopGround(under = true, title = note?.title?.ifBlank { null } ?: "Note", showTitle = true, leading = {
            GlassCircle(R.drawable.lucide_chevron_left, "Back", onBack, Modifier.testTag("back"))
        }, trailing = {
            when {
                saving -> Text("Saving…", style = TrekType.footnote, color = c.muted)
                unsaved -> Text("Not saved", style = TrekType.footnote, color = c.failed, modifier = Modifier.clickable(role = Role.Button) { save() })
            }
        })
    }
}
