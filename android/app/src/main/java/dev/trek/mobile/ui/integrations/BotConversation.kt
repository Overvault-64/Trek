package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.*
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.*
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.*
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
internal fun LinkedThread(model: AppModel, nav: Nav, screen: Screen.Thread) {
    val id = screen.key.substringBefore(':')
    val tid = screen.key.substringAfter(':')
    val host = hostOf(model, id)
    val state = remember(id) { model.integrations(id) }
    val list by state.bots.collectAsStateWithLifecycle()
    val enabled = !screen.plain && "bot_chats" in host?.features.orEmpty()
    LaunchedEffect(id, tid, enabled, host?.connected) {
        if (enabled && host?.connected == true) state.loadBots()
    }
    val bot = list.value?.bots?.firstOrNull { it.thread_id == tid || it.about_thread_id == tid }
    if (enabled && host != null && bot != null) {
        BotThreadScreen(model, nav, host, bot, screen.key, false, false)
    } else ThreadScreen(model, screen.key, nav::pop, nav::openThread)
}

@Composable
internal fun BotConversationPage(model: AppModel, nav: Nav, id: String, botId: String, mode: String?) {
    val host = hostOf(model, id) ?: return
    val state = remember(id) { model.integrations(id) }
    val asked by state.bots.collectAsStateWithLifecycle()
    val bot = asked.value?.bots?.firstOrNull { it.id == botId }
    WhileShown(id, host.connected) {
        if (host.connected) while (true) {
            state.loadBots()
            delay(5000)
        }
    }
    if (bot == null || "bot_chats" !in host.features) {
        Column(Modifier.fillMaxSize().statusBarsPadding().padding(16.dp)) {
            GlassCircle(R.drawable.ic_chevron_left, "Back", nav::pop)
            Text(asked.failure ?: if (asked.value == null) "Asking ${host.name}…" else "This bot isn't on ${host.name} any more.", color = Trek.colors.text)
        }
        return
    }
    val started by state.started.collectAsStateWithLifecycle()
    val tid = bot.thread_id ?: started[botId]
    LaunchedEffect(botId, bot.thread_id) { if (bot.thread_id != null) state.forgetThread(botId) }
    if (bot.platform == "trek" && tid != null) {
        BotThreadScreen(model, nav, host, bot, "$id:$tid", mode == "only", mode == "page")
    } else BotTalk(model, nav, host, bot, mode)
}

@Composable
private fun BotThreadScreen(model: AppModel, nav: Nav, host: HostUi, bot: BotRow, key: String, only: Boolean, show: Boolean) {
    var page by rememberSaveable(key) { mutableStateOf(show) }
    LaunchedEffect(key, bot.unread, host.connected) {
        if (host.connected && bot.unread > 0) try {
            model.tell(host.hostId, BotSeen(bot.id, null))
            model.integrations(host.hostId).loadBots()
        } catch (_: RequestFailed) { /* The next refresh can mark it seen. */ }
    }
    ThreadScreen(model, key, nav::pop, nav::openThread, chatBot = bot, botHeader = {
        BotHeader(model, nav, host, bot, only, { page = true })
    })
    if (page) BotSheet(model, nav, host, bot, { page = false }, nav::pop)
}

@Composable
private fun BotHeader(model: AppModel, nav: Nav, host: HostUi, bot: BotRow, only: Boolean, show: () -> Unit) {
    val c = Trek.colors
    Column(Modifier.fillMaxWidth().background(c.window).statusBarsPadding().padding(horizontal = 14.dp, vertical = 5.dp)) {
        Box(Modifier.fillMaxWidth()) {
            GlassCircle(R.drawable.ic_chevron_left, "Back", nav::pop)
            Column(Modifier.align(Alignment.TopCenter).padding(horizontal = if (only) 98.dp else 56.dp).clickable(onClick = show),
                horizontalAlignment = Alignment.CenterHorizontally) {
                Character(model, host.hostId, bot, 52, true)
                Row(Modifier.toolbarGlass().heightIn(min = 28.dp).padding(start = 12.dp, end = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(bot.name, Modifier.weight(1f, fill = false), style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text,
                        maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.padding(start = 4.dp).size(11.dp), tint = c.muted)
                }
            }
            if (only) Box(Modifier.align(Alignment.TopEnd)) { NewBotButton(nav, host.hostId) }
        }
        BotOffline(model, host)
    }
}

@Composable
private fun BotTalk(model: AppModel, nav: Nav, host: HostUi, bot: BotRow, mode: String?) {
    val id = host.hostId
    val state = model.integrations(id)
    val own = bot.platform == "trek"
    val c = Trek.colors
    var page by rememberSaveable { mutableStateOf(mode == "page") }
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    var chat by remember { mutableStateOf<BotChat?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var refresh by remember { mutableIntStateOf(0) }
    var older by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val list = rememberLazyListState()
    val now = System.currentTimeMillis()
    val platform = state.bots.value.value?.platform(bot.platform)?.name ?: bot.platform
    val conversation = chat?.conversation
    val person = chat?.conversations?.firstOrNull { it.id == conversation }?.title
    val draftKey = BotTarget(bot.id, conversation)
    val drafts by state.talk.collectAsStateWithLifecycle()
    val draft = drafts[draftKey] ?: TalkDraft()
    fun change(value: TalkDraft) = state.keep(draftKey, value)
    suspend fun seen(taken: List<String> = emptyList()) {
        model.tell(id, BotSeen(bot.id, conversation, taken))
    }
    fun send(text: String, retry: String? = null) {
        if (state.talk.value[draftKey]?.busy == true || text.isBlank() || !host.connected || !bot.on ||
            (!own && chat == null) || chat?.cant_send != null || (bot.platform == "telegram" && conversation == null)) return
        val target = draftKey
        val sending = draft.copy(text = if (retry == null && draft.failed == null) "" else draft.text, sending = text)
        change(sending)
        state.startOrSay(model, "send-${bot.id.length}:${bot.id}:${target.conversation?.let { "chat-$it" } ?: "default"}") {
            try {
                val thread = model.sendToBot(id, BotSend(bot.id, target.conversation, text))
                state.keep(target, sending.copy(sending = null, failed = null))
                if (retry != null) try { model.tell(id, BotSeen(bot.id, target.conversation, listOf(retry))) }
                    catch (e: RequestFailed) { model.notice(e.message.orEmpty()) }
                if (own && thread != null) {
                    state.rememberThread(bot.id, thread)
                    state.loadBots()
                }
                refresh++
            } catch (e: RequestFailed) {
                state.keep(target, sending.copy(sending = null,
                    failed = if (retry == null) BotUnsent("local", text, e.message.orEmpty(), now) else draft.failed))
                if (retry != null) model.notice(e.message.orEmpty())
            }
        }
    }
    WhileShown(id, bot.id, chosen, host.connected, refresh) {
        if (!own && host.connected) while (true) {
            try {
                val fresh = model.ask(id, ReadBotChat(bot.id, chosen)).read<BotChat>()
                if (fresh.bot_id != bot.id || (chosen != null && fresh.conversation != chosen))
                    throw RequestFailed("That chat is no longer open.")
                val previous = chat?.takeIf { it.conversation == fresh.conversation }
                val before = previous?.messages.orEmpty().takeWhile { it.id != fresh.messages.firstOrNull()?.id }
                chat = if (before.isNotEmpty() && fresh.more) fresh.copy(messages = (before + fresh.messages).distinctBy { it.id },
                    more = previous?.more == true) else fresh
                error = null
                if (state.bots.value.value?.bots?.any { it.id == bot.id && it.unread > 0 } == true) {
                    model.tell(id, BotSeen(bot.id, fresh.conversation))
                    state.loadBots()
                }
            } catch (e: RequestFailed) {
                if (e.code == "not_found" && chosen != null) { chosen = null; chat = null }
                error = e.message
            }
            delay(3000)
        }
    }
    val messages = chat?.messages.orEmpty()
    val bottom = messages.lastOrNull()?.id
    LaunchedEffect(bottom, draft.sending, chat?.unsent) {
        if (list.layoutInfo.totalItemsCount > 0) list.scrollToItem(list.layoutInfo.totalItemsCount - 1)
    }
    Column(Modifier.fillMaxSize().background(c.window).navigationBarsPadding().imePadding()) {
        BotHeader(model, nav, host, bot, mode == "only", { page = true })
        if (person != null || !chat?.conversations.isNullOrEmpty()) Box(Modifier.align(Alignment.CenterHorizontally)) {
            Text(person?.let { "with $it" } ?: "Choose a conversation", Modifier.clickable { menu = true }.padding(6.dp),
                style = TrekType.caption, color = c.muted)
            DropdownMenu(menu, { menu = false }) {
                chat?.conversations?.forEach { conv ->
                    DropdownMenuItem({ Text(conv.title ?: "Conversation") }, {
                        menu = false
                        if (chosen != conv.id) { chat = null; chosen = conv.id }
                    })
                }
            }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp), state = list,
            verticalArrangement = Arrangement.spacedBy(14.dp, if (messages.isEmpty()) Alignment.Top else Alignment.Bottom), contentPadding = PaddingValues(vertical = 14.dp)) {
            if ((own || chat != null) && messages.isEmpty() && draft.failed == null && draft.sending == null && chat?.unsent.isNullOrEmpty()) item {
                Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 76.dp), horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("Nothing said yet", style = TrekType.headline, color = c.text)
                    Text(listOfNotNull(bot.name, bot.detail).joinToString(": "), style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center)
                }
            }
            if (chat?.more == true) item {
                GlassWord(if (older) "Loading…" else "Earlier messages", {
                    val before = messages.firstOrNull()?.id ?: return@GlassWord
                    older = true
                    scope.launch {
                        try {
                            val prior = model.ask(id, ReadBotChat(bot.id, conversation, before)).read<BotChat>()
                            val current = chat
                            if (current != null && prior.bot_id == bot.id && prior.conversation == current.conversation)
                                chat = current.copy(messages = (prior.messages + current.messages).distinctBy { it.id }, more = prior.more)
                        } catch (e: RequestFailed) { error = e.message } finally { older = false }
                    }
                }, enabled = !older)
            }
            itemsIndexed(messages, key = { _, m -> m.id }) { i, m ->
                Column(Modifier.fillMaxWidth()) {
                    val date = botTime(m.at, now, true)
                    if (i == 0 || date != botTime(messages[i - 1].at, now, true))
                        Text(date, Modifier.align(Alignment.CenterHorizontally).padding(top = 10.dp, bottom = 16.dp), color = c.muted, style = TrekType.caption)
                    val mine = m.from == "you"
                    val who = if (mine) Alignment.End else Alignment.Start
                    val person = m.from == "person"
                    if (person && !m.name.isNullOrEmpty()) Text(m.name, Modifier.padding(start = 15.dp, bottom = 4.dp),
                        color = c.muted, style = TrekType.inter(12f, FontWeight.Medium))
                    val bubble = RoundedCornerShape(18.dp)
                    val frame = if (mine || person) Modifier.padding(start = if (mine) 48.dp else 0.dp, end = if (person) 48.dp else 0.dp)
                        .background(c.surface, bubble).border(.5.dp, c.border, bubble).padding(horizontal = 15.dp, vertical = 11.dp)
                    else Modifier.padding(horizontal = 4.dp)
                    Column(Modifier.align(who).then(frame), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (m.text.isNotEmpty() || m.cut) Text(m.text + if (m.cut) "…" else "", style = TrekType.message, color = c.text)
                        for (file in m.files) Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(painterResource(R.drawable.ic_paperclip), null, Modifier.size(14.dp), tint = c.muted)
                            Text(" $file", style = TrekType.footnote, color = c.muted)
                        }
                    }
                    if (mine || i == messages.lastIndex) Text((if (mine) "You, as ${bot.name} · " else "") + botClock(m.at),
                        Modifier.align(who).padding(top = if (person) 4.dp else 6.dp, start = if (person) 15.dp else 0.dp, end = 6.dp),
                        color = c.muted, style = TrekType.caption)
                }
            }
            if (chat?.working == true) item {
                Row(Modifier.padding(start = 8.dp, top = 4.dp), horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Breathing(c.working, Modifier.size(8.dp))
                    Text("Answering on $platform", style = TrekType.inter(15f, FontWeight.SemiBold), color = c.working)
                }
            }
            draft.sending?.let { item { Text("$it\nSending…", color = c.muted, style = TrekType.body) } }
            items(chat?.unsent.orEmpty() + listOfNotNull(draft.failed)) { failed ->
                val local = failed === draft.failed
                Column(Modifier.fillMaxWidth().background(c.surface, RoundedCornerShape(16.dp)).padding(12.dp)) {
                    Text(failed.text, style = TrekType.body, color = c.text)
                    Text("Didn’t go · ${failed.why}", color = c.failed, style = TrekType.footnote)
                    Row {
                        TextButton(enabled = !draft.busy && draft.text.isEmpty(), onClick = {
                            change(draft.copy(text = failed.text, failed = if (local) null else draft.failed))
                            if (!local) scope.launch {
                                try { seen(listOf(failed.id)); refresh++ } catch (e: RequestFailed) { error = e.message }
                            }
                        }) { Text("Edit") }
                        TextButton(enabled = !draft.busy && host.connected && bot.on && chat?.cant_send == null && (local || draft.failed == null), onClick = { send(failed.text, failed.id.takeUnless { local }) }) { Text("Send again") }
                    }
                }
            }
            error?.let { item { Text(it, color = c.failed); GlassWord("Try again", { refresh++ }) } }
        }
        val reason = chat?.cant_send ?: when {
            !bot.on -> "This bot is paused: resume it to send."
            !own && chat == null -> "Waiting for ${host.name}…"
            bot.platform == "telegram" && conversation == null -> "Choose a conversation."
            else -> null
        }
        if (reason != null) Text(reason, Modifier.padding(16.dp), color = c.muted)
        else Row(Modifier.padding(14.dp).glass().padding(start = 16.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically) {
            BasicTextField(draft.text, { change(draft.copy(text = it)) }, Modifier.weight(1f), enabled = !draft.busy,
                textStyle = TrekType.body.copy(color = c.text), cursorBrush = SolidColor(c.text), maxLines = 6, decorationBox = { field ->
                    if (draft.text.isEmpty()) Text(if (own) "Ask ${bot.name}" else "Reply to ${person ?: bot.name}", color = c.muted, style = TrekType.body)
                    field()
                })
            val ready = draft.text.isNotBlank() && !draft.busy && host.connected && draft.failed == null
            IconButton(onClick = { send(draft.text) }, enabled = ready,
                modifier = Modifier.size(36.dp).background(if (ready) c.ember else c.border, CircleShape)) {
                Icon(painterResource(R.drawable.ic_arrow_up), "Send", Modifier.size(18.dp), tint = if (ready) c.onEmber else c.text)
            }
        }
    }
    if (page) BotSheet(model, nav, host, bot, { page = false }, nav::pop)
}
