package dev.trek.mobile.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.*
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.time.Instant
import java.time.ZoneId

@Composable
internal fun LinkedRow(model: AppModel, key: String, link: Item, onOpen: (String) -> Unit) {
    val id = link.thread_id?.takeIf { it.isNotEmpty() } ?: return
    val target = key.substringBefore(':') + ":" + id
    val ui by model.ui.collectAsStateWithLifecycle()
    val t = (ui.threads.firstOrNull { it.key == target } ?: ui.unlisted[target])?.thread
    val label = when (link.link) {
        "started" -> "Started thread"
        "continued_in" -> "Continued in"
        "continued_from" -> "Continued from"
        else -> "Started by"
    }
    val out = link.link == "started" || link.link == "continued_in"
    val title = t?.title ?: link.title ?: "Thread"
    val state = LinkedState.of(link, t)
    val agent = t?.agent ?: link.agent
    val opens = (t != null || link.open) && key != target
    val c = Trek.colors
    val icon = when (link.link) {
        "started_by" -> R.drawable.ic_arrow_turn_down_right
        "started" -> R.drawable.ic_plus_bubble
        else -> R.drawable.ic_arrow_left_arrow_right
    }
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Row(Modifier.then(if (out) Modifier.fillMaxWidth() else Modifier)
            .clip(if (out) RoundedCornerShape(16.dp) else CircleShape)
            .background(c.text.copy(alpha = .045f)).clickable(enabled = opens) { onOpen(target) }
            .padding(horizontal = 12.dp, vertical = if (out) 11.dp else 7.dp),
            horizontalArrangement = Arrangement.spacedBy(if (out) 11.dp else 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Box {
                if (out && agent != null) AgentLogo(agent.key, 26.dp)
                else Icon(painterResource(icon), null, Modifier.size(if (out) 22.dp else 13.dp), tint = c.muted)
                if (out && state != null) {
                    val color = when (state) {
                        LinkedState.Working -> c.working
                        LinkedState.Approval -> c.ember
                        LinkedState.Interrupted, LinkedState.Paused -> c.caution
                        LinkedState.Failed -> c.failed
                        LinkedState.Finished -> c.done
                    }
                    Box(Modifier.align(Alignment.BottomEnd).offset(4.dp, 4.dp).background(c.window, CircleShape)
                        .padding(2.dp).size(9.dp).background(color, CircleShape))
                }
            }
            Column(Modifier.weight(1f, fill = out)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    val type = if (out) TrekType.subheadline else TrekType.footnote
                    Text(label, style = type, color = c.muted)
                    Text(title, style = type, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (out && state != null) Text(state.label, style = TrekType.footnote, color = c.muted)
            }
            if (opens) Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.size(12.dp), tint = c.muted)
        }
    }
}

@Composable
internal fun WakeRow(text: String) {
    var open by remember(text) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().clickable { open = !open }) {
        Text(wakeSummary(text), color = Trek.colors.muted, style = TrekType.footnote)
        if (open) Text(text, color = Trek.colors.muted, style = TrekType.subheadline)
    }
}

@Composable
internal fun PauseNotice(model: AppModel, row: HostThread) {
    val t = row.thread
    val cut = t.cut_short?.takeIf { model.actions.serves(row, "resume_interrupted") }
    val pause = t.pause
    if (cut == null && pause == null) return
    val c = Trek.colors
    val tint = if (cut?.state == "failed") c.failed else if (cut != null) c.ember else c.caution
    val shape = RoundedCornerShape(21.dp)
    val title: String
    val detail: String
    if (cut != null) {
        title = when (cut.state) {
            "resuming" -> "Resuming…"
            "failed" -> "Couldn't resume"
            else -> if (cut.waiting) "Waiting for you when Trek closed" else "Interrupted"
        }
        detail = when (cut.state) {
            "failed" -> cut.why ?: cut.how
            "resuming" -> cut.how
            else -> if (cut.waiting) cut.asked ?: "Its question went with Trek. Ask again to bring it back." else cut.how
        }
    } else {
        checkNotNull(pause)
        title = when {
            pause.cleared == true -> "Usage limit reset"
            pause.wrapped -> "Wrapped up before the limit"
            else -> "Usage limit reached"
        }
        val now = rememberNow()
        detail = pause.resets_at?.let { at ->
            val time = Clock.time(Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault()))
            val left = (at - now) / 1000
            (if (pause.resume) "Resumes at " else "Resets ") + time + if (left > 0) " (in ${Clock.duration(left)})" else ""
        } ?: if (pause.cleared == true) "Ready to go on" else "Reset time unknown"
    }
    var switch by remember(row.key) { mutableStateOf(false) }
    if (switch) ModelPickerSheet(model.ui.value.agents[row.hostId].orEmpty(), t.agent.key, t.model, t.effort,
        onModel = { a, m -> model.setPrefs(row.key, ClientMessage.SetPrefs("", agent = a.takeIf { it != t.agent.key }, model = m)) },
        onEffort = { model.setPrefs(row.key, ClientMessage.SetPrefs("", effort = it)) }, onDismiss = { switch = false })
    Column(Modifier.fillMaxWidth().background(c.raised, shape).border(.75.dp, if (cut == null) c.border else tint.copy(.6f), shape)
        .padding(12.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(painterResource(when {
                cut == null && pause?.wrapped == true -> R.drawable.ic_pause_circle_fill
                cut == null -> R.drawable.ic_clock_badge_exclamationmark_fill
                cut.state == "failed" -> R.drawable.ic_exclamationmark_triangle_fill
                else -> R.drawable.ic_bolt_horizontal_circle
            }), null, Modifier.size(19.dp), tint = tint)
            Column {
                Text(title, style = TrekType.subheadline, fontWeight = FontWeight.SemiBold, color = c.text)
                Text(detail, style = TrekType.footnote, color = c.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }
        }
        @Composable fun action(label: String, strong: Boolean, act: ThreadAction?) {
            Text(label, Modifier.clip(CircleShape).background(if (strong) c.accent else c.text.copy(alpha = .06f))
                .clickable { when (act) {
                    null -> switch = true
                    ThreadAction.ResumeInterrupted, ThreadAction.DismissInterrupted -> model.actions.interrupted(row, act)
                    else -> model.actions.act(row, act)
                } }
                .padding(horizontal = 12.dp, vertical = 8.dp), style = TrekType.footnote,
                fontWeight = FontWeight.Medium, color = if (strong) c.onAccent else c.text)
        }
        if (cut != null) {
            if (cut.state != "resuming") Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                action(if (cut.state == "failed") "Retry" else if (cut.waiting) "Ask again" else "Resume", true, ThreadAction.ResumeInterrupted)
                action("Dismiss", false, ThreadAction.DismissInterrupted)
            }
        } else if (pause != null && model.actions.serves(row, "limit_actions")) {
            val other = pause.other_account?.takeIf { model.actions.serves(row, "continue_on_account") }
            if (other != null) action("Continue on ${other.label}", true, ThreadAction.ContinueOnAccount(other.account))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                if (pause.resets_at == null) action(if (pause.cleared == true) "Resume" else "Try again", true, ThreadAction.TryAgain)
                else {
                    if (pause.resume) action("Cancel", false, ThreadAction.CancelResume)
                    else action("Resume at reset", other == null, ThreadAction.ResumeAtReset)
                    if (other == null && t.snoozed_until == null) action("Snooze", false, ThreadAction.SnoozeUntilReset)
                }
                action("Switch…", false, null)
            }
        }
    }
}
