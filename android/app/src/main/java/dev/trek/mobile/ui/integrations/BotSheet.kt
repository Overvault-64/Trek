package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.*
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.*
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun BotSheet(model: AppModel, nav: Nav, host: HostUi, bot: BotRow, close: () -> Unit, removed: () -> Unit = {}) {
    val id = host.hostId
    val state = model.integrations(id)
    val c = Trek.colors
    var details by remember(id, bot.id) { mutableStateOf<BotDetails?>(null) }
    var failure by remember { mutableStateOf<String?>(null) }
    var retry by remember { mutableIntStateOf(0) }
    var more by rememberSaveable { mutableStateOf(false) }
    var memory by rememberSaveable { mutableStateOf(false) }
    var told by rememberSaveable { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    val list by state.bots.collectAsStateWithLifecycle()
    val platform = list.value?.platform(bot.platform)
    val now = System.currentTimeMillis()
    LaunchedEffect(id, bot.id, host.connected, bot.state, retry) {
        failure = null
        try {
            val reply = model.ask(id, ReadBotPage(bot.id)).read<BotDetails>()
            if (reply.bot_id != bot.id) throw RequestFailed("The computer answered for another bot.")
            details = reply
        } catch (e: RequestFailed) { failure = e.message }
    }
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = c.window, contentColor = c.text, dragHandle = null) {
        Column(Modifier.fillMaxWidth().fillMaxHeight(.94f).verticalScroll(rememberScrollState()).padding(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.fillMaxWidth()) {
                GlassCircle(R.drawable.ic_xmark, "Close", close)
                Box(Modifier.align(Alignment.TopCenter)) { Character(model, id, bot, 116, true) }
            }
            Text(bot.name, style = TrekType.title, textAlign = TextAlign.Center)
            BotLine(bot, now, center = true, standing = true)
            Text(listOfNotNull(if (bot.platform == "trek") bot.detail else "On ${platform?.name ?: bot.platform}",
                if (bot.platform == "trek") "one of Trek’s own" else bot.detail).joinToString(" · "),
                style = TrekType.footnote, color = c.muted, textAlign = TextAlign.Center)
            Spacer(Modifier.height(22.dp))
            failure?.let {
                Text(it, color = c.danger)
                GlassWord("Try again", { retry++ })
            }
            val page = details
            if (page == null && failure == null) Text("Asking ${host.name}…", color = c.muted)
            if (bot.state == BotState.needs_key && platform != null) {
                var secret by remember(bot.id) { mutableStateOf("") }
                val takes = model.takesSecrets(id)
                val doing by state.doing.collectAsStateWithLifecycle()
                val context = androidx.compose.ui.platform.LocalContext.current
                Column(Modifier.fillMaxWidth().background(c.surface, RoundedCornerShape(16.dp)).padding(14.dp)) {
                    val label = platform.credential ?: "Key"
                    Text(label, style = TrekType.headline)
                    dev.trek.mobile.ui.form.FormField(label, secret, { secret = it },
                        Modifier.padding(top = 8.dp).background(c.border, RoundedCornerShape(12.dp)).padding(12.dp),
                        secret = true, tag = "bot-key")
                    Row {
                        TextButton({
                            val value = secret.trim()
                            secret = ""
                            state.startOrSay(model, "bot-${bot.id}") {
                                state.act(BotAction.SetKey(bot.id, value))
                                model.show("Saved on ${host.name}")
                            }
                        }, enabled = takes && secret.isNotBlank() && doing["bot-${bot.id}"]?.busy != true) {
                            Text("Save to ${host.name}")
                        }
                        platform.credential_page?.let { url ->
                            TextButton({ dev.trek.mobile.ui.form.openUrl(context, url) }) { Text("Get one", color = c.text) }
                        }
                    }
                    Text(secretsLine(host, takes), color = c.muted, style = TrekType.footnote)
                    if (!takes) TextButton({ close(); nav.push(Screen.ScanAgain(host.name)) }) { Text("Pair again") }
                }
                Spacer(Modifier.height(20.dp))
            }
            if (page != null) {
                if (page.threads.isNotEmpty() || page.did.isNotEmpty()) {
                    Text("What it did", Modifier.fillMaxWidth(), style = TrekType.inter(14f, FontWeight.SemiBold), color = c.muted)
                    for (t in page.threads.take(if (more) Int.MAX_VALUE else 3)) {
                        val working = bot.state == BotState.working && t.thread_id == (bot.about_thread_id ?: bot.thread_id)
                        Row(Modifier.fillMaxWidth().clickable {
                            close()
                            nav.push(Screen.Thread("$id:${t.thread_id}", plain = true))
                        }.padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(t.title, style = TrekType.inter(16f, FontWeight.Medium))
                                val word = if (working) "Working" else if (t.failed) "Stopped" else "Finished"
                                Text(buildAnnotatedString {
                                    withStyle(SpanStyle(color = if (working) c.working else if (t.failed) c.failed else c.muted)) { append(word) }
                                    (if (working) bot.doing else t.words)?.let { append(" · $it") }
                                }, style = TrekType.footnote, color = c.muted)
                            }
                            Text(botTime(t.at, now), style = TrekType.footnote, color = c.muted)
                            Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.padding(start = 8.dp).size(14.dp), tint = c.muted)
                        }
                        HorizontalDivider(color = c.border)
                    }
                    if (page.threads.isEmpty()) for (did in page.did.take(if (more) Int.MAX_VALUE else 3)) {
                        Row(Modifier.fillMaxWidth().padding(vertical = 14.dp)) {
                            Text(did.text, Modifier.weight(1f), style = TrekType.body, color = if (did.failed) c.failed else c.text)
                            Text(botTime(did.at, now), style = TrekType.footnote, color = c.muted)
                        }
                        HorizontalDivider(color = c.border)
                    }
                    val count = maxOf(page.threads.size, page.did.size)
                    if (!more && count > 3) Text("See all $count", Modifier.align(Alignment.Start).clickable { more = true }.padding(vertical = 14.dp), style = TrekType.headline)
                }
                if (bot.platform == "trek") Column(Modifier.fillMaxWidth().padding(top = 14.dp).background(c.surface, RoundedCornerShape(16.dp)).padding(14.dp)) {
                    @Composable fun info(label: String, value: String) {
                        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
                            Text(label, Modifier.weight(.32f), style = TrekType.inter(15f), color = c.muted)
                            Text(value, Modifier.weight(.68f), style = TrekType.inter(15f))
                        }
                    }
                    val schedule = page.schedule?.ifBlank { null } ?: bot.schedule
                    info("Runs", schedule?.replaceFirstChar { it.uppercase() }?.plus(
                        if (!bot.on) " · not while paused" else (page.next_run ?: bot.next_run)?.let {
                            val date = java.time.Instant.ofEpochMilli(it).atZone(java.time.ZoneId.systemDefault())
                            val pattern = if (schedule.startsWith(date.dayOfWeek.name.take(3), true)) "MMM d" else "EEE h:mm a"
                            " · next " + date.format(java.time.format.DateTimeFormatter.ofPattern(pattern, java.util.Locale.US))
                        }.orEmpty()) ?: "When you ask")
                    page.may?.let { may ->
                        if (may.starts.isNotEmpty()) info("Starts on", may.starts.joinToString(", "))
                        info("Asks", may.words)
                        info("Uses", may.uses.joinToString(" and ").ifBlank { "Nothing but the computer" })
                    }
                    if (page.memory.isNotEmpty()) Column(Modifier.clickable { memory = !memory }) {
                        info("Remembers", "${page.memory.size} ${if (page.memory.size == 1) "thing" else "things"}  ›")
                        if (memory) for (note in page.memory.sortedByDescending { it.pinned })
                            Text(note.text, Modifier.padding(vertical = 6.dp), style = TrekType.body)
                    }
                }
                if (bot.platform == "trek") Text("Changed on ${host.name}.", Modifier.fillMaxWidth().padding(top = 10.dp), style = TrekType.footnote, color = c.muted)
                if (page.routine.isNotBlank() || page.instructions.isNotBlank()) {
                    Text("What it was told  ›", Modifier.fillMaxWidth().clickable { told = !told }.padding(vertical = 8.dp), style = TrekType.inter(14f, FontWeight.SemiBold))
                    if (told) Text(listOf(page.routine, page.instructions).filter(String::isNotBlank).joinToString("\n\n"), style = TrekType.body)
                }
            }
            if (bot.state == BotState.signed_out || bot.can_take_over == true) {
                QuietButton(when (bot.state) {
                    BotState.signed_out -> "Sign in"
                    else -> "Take over"
                }, {
                    close()
                    if (bot.state == BotState.signed_out) nav.push(place(Places.CONNECT_BOT, id, bot.platform))
                    else state.startOrSay(model, "bot-${bot.id}") { state.act(BotAction.TakeOver(bot.id)) }
                })
            }
            if (bot.can_pause == true) Row(Modifier.fillMaxWidth().clip(CircleShape).background(c.surface).clickable {
                state.startOrSay(model, "bot-${bot.id}") { state.act(if (bot.on) BotAction.Pause(bot.id) else BotAction.Resume(bot.id)) }
            }.padding(14.dp), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                if (bot.on) Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                    repeat(2) { Box(Modifier.size(5.dp, 15.dp).background(c.text, RoundedCornerShape(1.dp))) }
                } else Icon(painterResource(R.drawable.ic_play_fill), null, Modifier.size(15.dp), tint = c.text)
                Text(if (bot.on) "  Pause" else "  Resume", style = TrekType.headline, color = c.text)
            }
            TextButton({ removing = true }, Modifier.testTag("remove-bot")) {
                Text("Remove bot", style = TrekType.body, color = c.danger)
            }
            if (list.value?.bots?.size == 1 && list.value?.muse == null) TextButton({ close(); nav.push(place(Places.BOT_NEW, id)) }) {
                Text("+ New bot", color = c.text)
            }
            if (removing) Confirm("Remove ${bot.name}?", "Its threads stay, as any thread.", "Remove", { removing = false }) {
                removing = false
                state.startOrSay(model, "remove-${bot.id}") { state.act(BotAction.Remove(bot.id)); close(); removed() }
            }
        }
    }
}
