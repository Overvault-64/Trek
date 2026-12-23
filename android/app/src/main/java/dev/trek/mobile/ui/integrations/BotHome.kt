package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.*
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.*
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import android.graphics.BitmapFactory
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable

internal val cast = listOf("kitten", "bunny", "axolotl", "yeti", "frog", "bear", "dragon", "fox")
private val pictures = object : android.util.LruCache<String, android.graphics.Bitmap>(12 * 1024 * 1024) {
    override fun sizeOf(key: String, value: android.graphics.Bitmap) = value.byteCount
}

@Composable
internal fun Character(model: AppModel, host: String, bot: BotRow, size: Int, large: Boolean = false) {
    val look = bot.look
    if (look == null || look.character !in cast) {
        BotAvatar(model, host, bot.avatar, bot = bot.id, name = bot.name, size = size.dp)
        return
    }
    val still = reduceMotion()
    val pose = when (look.mood) {
        "working" -> "busy"
        "alert" -> "needs-you"
        "resting" -> "asleep"
        "thinking", "happy", "sad" -> look.mood
        else -> if (bot.unread > 0) "delivering" else "open"
    }
    var eyes by remember(bot.id, pose) { mutableStateOf("open") }
    if (pose == "open" && !still) WhileShown(bot.id) {
        delay(2400L + (bot.id.hashCode() and 1023))
        while (true) {
            eyes = "blink"; delay(125); eyes = "open"; delay(3500)
            eyes = "left"; delay(650); eyes = "open"; delay(3400)
            eyes = "right"; delay(650); eyes = "open"; delay(2400)
        }
    }
    val frame = if (pose == "open" && !still) eyes else pose
    val path = "bots/${look.character}-${if (look.dressed) "dressed" else "plain"}-$frame.webp"
    val assets = LocalContext.current.assets
    val image = remember(path) {
        (pictures.get(path) ?: assets.open(path).use { BitmapFactory.decodeStream(it) }.also { pictures.put(path, it) }).asImageBitmap()
    }
    val breath = remember { mutableFloatStateOf(0f) }
    val wave = remember { androidx.compose.animation.core.Animatable(0f) }
    if (large && !still) {
        LaunchedEffect(bot.id) {
            while (true) androidx.compose.animation.core.withInfiniteAnimationFrameMillis {
                breath.floatValue = Breath.level(Breath.now() / 2)
            }
        }
        LaunchedEffect(pose) {
            wave.snapTo(0f)
            if (pose == "needs-you") for (turn in listOf(-6f, 5f, -3f, 0f))
                wave.animateTo(turn, androidx.compose.animation.core.tween(150))
        }
    }
    Image(image, null, Modifier.size(size.dp).graphicsLayer {
        transformOrigin = TransformOrigin(.5f, .984375f)
        val fit = when (look.character) { "fox" -> 1.1f; "yeti" -> 1.03f; "axolotl" -> .93f; else -> 1f }
        scaleX = fit
        scaleY = fit
        if (!still && large) {
            scaleY *= 1f + breath.floatValue * .015f
            scaleX *= 1f - breath.floatValue * .006f
            rotationZ = wave.value
        }
    })
}

@Composable
internal fun BotLine(bot: BotRow, now: Long, center: Boolean = false, standing: Boolean = false) {
    val c = Trek.colors
    val (state, detail) = bot.line(now, standing)
    Text(buildAnnotatedString {
        if (state != null) withStyle(SpanStyle(color = if (bot.state == BotState.connected) c.text else bot.state.tint(c),
                fontWeight = FontWeight.SemiBold)) { append(state) }
        if (!detail.isNullOrEmpty()) {
            if (state != null) append(" · ")
            append(detail)
        }
    }, color = if (bot.unread > 0) c.text else c.muted, style = TrekType.inter(15f),
        maxLines = if (standing) Int.MAX_VALUE else 2, overflow = TextOverflow.Ellipsis,
        textAlign = if (center) TextAlign.Center else TextAlign.Start)
}

@Composable
internal fun NewBotButton(nav: Nav, host: String) {
    Row(Modifier.glass().clickable { nav.push(place(Places.BOT_NEW, host)) }.padding(horizontal = 13.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(R.drawable.ic_plus), null, tint = Trek.colors.text, modifier = Modifier.size(16.dp))
        Text(" New bot", style = TrekType.inter(15f, FontWeight.SemiBold), color = Trek.colors.text)
    }
}

@Composable
internal fun BotOffline(model: AppModel, host: HostUi) {
    if (!host.connected) Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("${host.name} is offline", Modifier.weight(1f), color = Trek.colors.muted, style = TrekType.body)
        GlassWord("Try now", { model.retry(host.hostId) })
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun BotHome(model: AppModel, nav: Nav, host: HostUi, list: BotsList) {
    val id = host.hostId
    val state = model.integrations(id)
    val bots = remember(list) { list.bots.chatOrder() }
    val c = Trek.colors
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    var removing by remember { mutableStateOf<BotRow?>(null) }
    var page by rememberSaveable { mutableStateOf<String?>(null) }
    val big = TrekType.scale >= 1.35f
    WhileShown(id, host.connected) {
        while (true) {
            delay(5000)
            now = System.currentTimeMillis()
            if (host.connected && state.bots.value.value?.moving != true) state.loadBots()
        }
    }
    fun open(b: BotRow) = nav.push(place(Places.BOT_CHAT, id, b.id))
    fun toggle(b: BotRow) = state.startOrSay(model, "bot-${b.id}") {
        state.act(if (b.on) BotAction.Pause(b.id) else BotAction.Resume(b.id))
    }
    if (bots.size == 1 && list.muse == null) {
        LaunchedEffect(id, bots.single().id) {
            nav.pop()
            nav.push(place(Places.BOT_CHAT, id, bots.single().id, "only"))
        }
        return
    }
    Column(Modifier.fillMaxSize().background(c.window).statusBarsPadding()) {
        Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
            GlassCircle(R.drawable.ic_chevron_left, "Back", nav::pop, Modifier.align(Alignment.CenterStart))
            Column(Modifier.align(Alignment.Center).fillMaxWidth(.39f), horizontalAlignment = Alignment.CenterHorizontally) {
                Text("Bots", style = TrekType.headline, color = c.text)
                Text(host.name, style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (bots.isNotEmpty() && !big) Box(Modifier.align(Alignment.CenterEnd)) { NewBotButton(nav, id) }
        }
        BotOffline(model, host)
        LazyColumn(Modifier.fillMaxSize().testTag("bot-list"), contentPadding = PaddingValues(
            start = 16.dp, end = 16.dp, bottom = LocalBottomBars.current.openRoom + 48.dp)) {
            if (big && bots.isNotEmpty()) item { NewBotButton(nav, id) }
            if (bots.isEmpty()) item {
                Column(Modifier.fillMaxWidth().padding(top = 80.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Column(verticalArrangement = Arrangement.spacedBy((-52).dp)) {
                        listOf("yeti", "kitten", "dragon", "bunny", "frog", "bear", "fox", "axolotl").chunked(4).forEach { group ->
                            Row(horizontalArrangement = Arrangement.spacedBy((-17).dp)) {
                                for (animal in group) Character(model, id, BotRow(animal, "", "trek", on = true, look = BotLook(animal, true)), 86)
                            }
                        }
                    }
                    Text("No bots yet", Modifier.padding(top = 26.dp), style = TrekType.title, color = c.text)
                    Text("Give one a job. It works on ${host.name}, on a schedule or when you ask, and comes here when it needs you.",
                        Modifier.padding(16.dp), textAlign = TextAlign.Center, style = TrekType.body, color = c.muted)
                    EmberButton("New bot", { nav.push(place(Places.BOT_NEW, id)) }, Modifier.width(210.dp), icon = R.drawable.ic_plus)
                    TextButton({ nav.push(place(Places.ADD_BOT, id)) }) { Text("Add one you already have", color = c.text) }
                }
            }
            itemsIndexed(bots, key = { _, b -> "bot-" + b.id }) { index, b ->
                var menu by remember { mutableStateOf(false) }
                val lead = index == 0 && !big
                val time = b.last?.at?.let { botTime(it, now) }
                val pause = if (b.on) "Pause" else "Resume"
                val actions = buildList {
                    if (b.can_pause == true) add(SwipeAction(pause, c.working) { toggle(b) })
                    add(SwipeAction("Remove", c.danger) { removing = b })
                }
                Box {
                    Swipeable(actions, fullSwipe = false) {
                        val modifier = Modifier.fillMaxWidth().background(c.window).testTag("bot-${b.id}")
                            .combinedClickable(onClick = { open(b) }, onLongClick = { menu = true })
                            .padding(vertical = 12.dp)
                        val name = if (b.on) c.text else c.muted
                        if (lead || big) Column(modifier, horizontalAlignment = if (lead) Alignment.CenterHorizontally else Alignment.Start) {
                            Box(Modifier.alpha(if (b.on) 1f else .5f)) { Character(model, id, b, if (lead) 124 else 56, lead) }
                            Box(Modifier.fillMaxWidth()) {
                                Text(b.name, Modifier.align(if (lead) Alignment.Center else Alignment.CenterStart)
                                    .padding(horizontal = if (lead) 76.dp else 0.dp), color = name, style = if (lead) TrekType.title3 else TrekType.headline,
                                    textAlign = if (lead) TextAlign.Center else TextAlign.Start)
                                if (time != null && lead) Text(time, Modifier.align(Alignment.CenterEnd), style = TrekType.footnote, color = c.muted)
                            }
                            if (big && time != null) Text(time, style = TrekType.footnote, color = c.muted)
                            Box(Modifier.padding(horizontal = if (lead) 24.dp else 0.dp)) { BotLine(b, now, lead) }
                        } else Row(modifier, verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.alpha(if (b.on) 1f else .5f)) { Character(model, id, b, 56) }
                            Column(Modifier.weight(1f).padding(start = 12.dp)) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(b.name, Modifier.weight(1f), color = name, style = TrekType.headline, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    if (time != null) Text(time, style = TrekType.footnote, color = c.muted)
                                }
                                BotLine(b, now)
                            }
                        }
                    }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem({ Text("Open chat") }, { menu = false; open(b) })
                        DropdownMenuItem({ Text("Its page") }, { menu = false; page = b.id })
                        if (b.can_pause == true) DropdownMenuItem({ Text(pause) }, { menu = false; toggle(b) })
                        DropdownMenuItem({ Text("Remove") }, { menu = false; removing = b })
                    }
                }
            }
            list.muse?.let { muse -> item { QuietButton(muse.name, { nav.push(place(Places.MUSE, id)) }) } }
        }
    }
    removing?.let { b -> Confirm("Remove ${b.name}?", "Its threads stay, as any thread.", "Remove", { removing = null }) {
        removing = null
        state.startOrSay(model, "remove-${b.id}") { state.act(BotAction.Remove(b.id)) }
    } }
    bots.firstOrNull { it.id == page }?.let { BotSheet(model, nav, host, it, { page = null }) }
}
