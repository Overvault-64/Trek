package dev.trek.mobile.ui

import kotlin.math.sin
import kotlin.math.cos
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.geometry.Offset
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.proto.UsageReply
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** What the Usage button and sheet know: nothing yet, the computer's card, or why not. */
sealed interface UsageState {
    data object Asking : UsageState
    data class Read(val reply: UsageReply) : UsageState
    data class Failed(val why: String) : UsageState
    /** The computer isn't there to ask: when it will show. */
    data class Away(val words: String) : UsageState
}

/** The most used of any limit, 0–100: the button's tint and words follow it. */
internal fun peakUsed(reply: UsageReply): Double? = reply.providers.flatMap { it.limits }.maxOfOrNull { it.percent }

/** The Threads screen's Usage button: a gauge, tinted as the tightest limit nears its end. */
@Composable
fun UsageButton(model: AppModel) {
    val c = Trek.colors
    val hostId = model.mainComputer() ?: return
    var state by remember(hostId) { mutableStateOf<UsageState>(UsageState.Asking) }
    var asked by remember(hostId) { mutableIntStateOf(0) }
    var open by remember { mutableStateOf(false) }
    // Read when the list comes up (quietly) and again each time the sheet opens.
    var again by remember(hostId) { mutableIntStateOf(0) }
    LaunchedEffect(hostId, asked, again) {
        state = try {
            UsageState.Read(model.ask(hostId, ClientMessage.Usage, timeoutMs = 25_000).read())
        } catch (e: RequestFailed) {
            UsageState.Failed(e.message ?: "No answer")
        }
        // The computer is still asking some agents: ask again shortly, as the iPhone does.
        if ((state as? UsageState.Read)?.reply?.loading == true && again < 10) {
            kotlinx.coroutines.delay(3_000)
            again++
        }
    }
    val peak = (state as? UsageState.Read)?.reply?.let(::peakUsed)
    val tint = when {
        peak == null -> c.text
        peak >= 95 -> c.failed
        peak >= 80 -> c.caution
        else -> c.text
    }
    GlassCircle(
        if (peak != null) "Usage, ${(100 - peak).toInt()} percent left on the tightest limit" else "Usage",
        onClick = { open = true; asked++ },
        Modifier.testTag("usage"),
    ) { Gauge(peak ?: 0.0, tint) }
    if (open) UsageSheet(state, model.ui.value.hosts.firstOrNull { it.hostId == hostId }?.name ?: "your computer", onRetry = { asked++ }) { open = false }
}

/** A dial with seven marks: its needle stands on one of five, by how much of the tightest limit is used. */
@Composable
private fun Gauge(peak: Double, tint: Color) {
    // Clockwise from the lower left, 45° apart; the needle covers its own mark.
    val needle = when {
        peak >= 95 -> 6
        peak >= 60 -> 4
        peak >= 40 -> 3
        peak >= 15 -> 2
        else -> 0
    }
    Canvas(Modifier.size(22.dp)) {
        val u = size.minDimension / 22f
        fun at(mark: Int, r: Float): Offset {
            val a = Math.toRadians(135.0 + 45.0 * mark)
            return center + Offset((cos(a) * r * u).toFloat(), (sin(a) * r * u).toFloat())
        }
        drawCircle(tint, 9.75f * u, style = Stroke(1.9f * u))
        for (m in 0..6) if (m != needle) drawCircle(tint, 0.9f * u, at(m, 6.1f))
        // Wide at the pivot, narrow at the tip.
        val back = at(needle, -0.4f)
        val tip = at(needle, 6.2f)
        val along = (tip - back) / (tip - back).getDistance()
        val side = Offset(-along.y, along.x)
        drawPath(
            Path().apply {
                (back + side * (1.55f * u)).let { moveTo(it.x, it.y) }
                (tip + side * (0.5f * u)).let { lineTo(it.x, it.y) }
                (tip - side * (0.5f * u)).let { lineTo(it.x, it.y) }
                (back - side * (1.55f * u)).let { lineTo(it.x, it.y) }
                close()
            },
            tint,
        )
        drawCircle(tint, 1.55f * u, back)
        drawCircle(tint, 0.5f * u, tip)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun UsageSheet(state: UsageState, computer: String, onRetry: () -> Unit, onDismiss: () -> Unit) {
    val c = Trek.colors
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(), containerColor = c.raised) {
        Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 28.dp).testTag("usage-sheet")) {
            Text("Usage", style = TrekType.title3, color = c.text, modifier = Modifier.padding(bottom = 12.dp))
            when (state) {
                UsageState.Asking -> Row(
                    Modifier.fillMaxWidth().padding(vertical = 40.dp), horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CircularProgressIndicator(Modifier.size(16.dp), color = c.muted, strokeWidth = 2.dp)
                    Spacer(Modifier.size(10.dp))
                    Text("Asking your agents…", style = TrekType.subheadline, color = c.muted)
                }
                is UsageState.Away -> Text(
                    state.words, style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(vertical = 40.dp),
                )
                is UsageState.Failed -> Column(Modifier.fillMaxWidth().padding(vertical = 28.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("No answer", style = TrekType.headline, color = c.text)
                    Text(state.why, style = TrekType.subheadline, color = c.muted)
                    QuietButton("Try again", onRetry, Modifier.testTag("usage-retry"))
                }
                is UsageState.Read -> {
                    val r = state.reply
                    if (r.providers.isEmpty()) {
                        Column(Modifier.fillMaxWidth().padding(vertical = 28.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("No plan usage", style = TrekType.headline, color = c.text)
                            Text(
                                if (r.picked) "No providers picked. Choose some on the Usage card on $computer."
                                else "None of the agents on $computer reported a plan.",
                                style = TrekType.subheadline, color = c.muted,
                            )
                        }
                    } else {
                        Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            for (p in r.providers) ProviderCard(p)
                            Text(
                                if (r.picked) "The providers you picked for the Usage card on $computer. Change them there."
                                else "The providers on the Usage card on $computer, picked by Trek. Choose others there.",
                                style = TrekType.footnote, color = c.muted,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ProviderCard(p: Provider) {
    val c = Trek.colors
    val shape = RoundedCornerShape(16.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(c.text.copy(alpha = 0.04f)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            AgentLogo(p.agent.logo ?: p.agent.key, 24.dp)
            Column(Modifier.weight(1f)) {
                Text(p.agent.name, style = TrekType.headline, color = c.text)
                p.plan?.let { Text(it, style = TrekType.footnote, color = c.muted) }
            }
        }
        if (p.limits.isEmpty()) {
            Text(
                p.today ?: p.note ?: if (p.saysNoLimits) "No limits to show." else "Nothing reported yet.",
                style = TrekType.subheadline, color = c.muted,
            )
        }
        for (l in p.limits) {
            val left = (100 - l.percent).coerceIn(0.0, 100.0)
            val color = when {
                l.percent >= 95 -> c.failed
                l.percent >= 80 -> c.caution
                else -> c.text
            }
            Column(
                Modifier.semantics(mergeDescendants = true) { contentDescription = "${l.label}: ${left.toInt()} percent left" },
                verticalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Row {
                    Text(l.label, style = TrekType.subheadline, color = c.text, modifier = Modifier.weight(1f))
                    Text("${left.toInt()}% left", style = TrekType.inter(15f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular), color = color)
                }
                Box(Modifier.fillMaxWidth().height(6.dp).clip(CircleShape).background(c.text.copy(alpha = 0.10f))) {
                    Box(Modifier.fillMaxWidth((l.percent / 100).toFloat().coerceIn(0f, 1f)).fillMaxHeight().clip(CircleShape).background(color))
                }
                l.resets_at?.let { Text("Resets ${untilWords(it)}", style = TrekType.footnote, color = c.muted) }
            }
        }
        p.as_of?.let {
            val w = relativeTime(it)
            Text("From " + if (w == "now" || w == "Yesterday") w.lowercase() else "$w ago", style = TrekType.caption, color = c.muted)
        }
    }
}

/** "in 3h", "in 4d", "soon": how long until a time. */
internal fun untilWords(at: Long, now: Long = System.currentTimeMillis()): String {
    val s = (at - now) / 1000
    return when {
        s <= 60 -> "soon"
        s < 3600 -> "in ${s / 60}m"
        s < 86_400 -> "in ${s / 3600}h"
        else -> "in ${s / 86_400}d"
    }
}
