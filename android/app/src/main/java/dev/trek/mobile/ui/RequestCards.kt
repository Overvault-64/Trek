package dev.trek.mobile.ui

import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.delay
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.HelpOutline
import androidx.compose.material.icons.filled.MoreHoriz
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material.icons.outlined.Checklist
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.model.CommandRisk
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.QA
import dev.trek.mobile.ui.theme.Trek
import kotlinx.coroutines.launch

/** Who wants to do what, and the card's rules, as plain values (tested apart from Compose). */
object ApprovalWords {
    /** "Run command" → "run a command": the request's title as the end of a sentence. */
    fun phrase(title: String): String {
        val t = title.lowercase()
        return when {
            t.startsWith("run") || t.startsWith("bash") || t.startsWith("exec") -> "run a command"
            t.startsWith("edit") || t.startsWith("write") || t.startsWith("apply") -> "change files"
            t.startsWith("fetch") || t.startsWith("web") -> "go online"
            t.isEmpty() -> "do something"
            else -> "use $title"
        }
    }

    private const val BOT = "trek-browser-ask-each-time-no-session-bot-"

    /** A bot's request, and Muse's, already says whose it is. */
    fun heading(agent: String, requestId: String, title: String): String =
        if (requestId.startsWith(BOT)) title else "$agent wants to ${phrase(title)}"

    /** Roughly how many lines the detail wraps to (~40 monospaced characters a line). */
    fun estimatedLines(detail: String): Int =
        detail.split('\n').sumOf { maxOf(1, (it.length + 39) / 40) }

    fun isLong(detail: String) = estimatedLines(detail) > 7

    /** Muse's words are opened in full before Allow takes them: what matters may be at the end. */
    fun mustOpen(requestId: String, long: Boolean, expanded: Boolean) =
        long && !expanded && requestId.startsWith(BOT + "send-muse-")

    /** The card's line when it's asked about every time. */
    fun everyTime(item: Item): String? = item.asked_by?.let {
        if (item.asked_by_trek == true) "Trek always asks about $it." else "Your rule asks about this every time: $it."
    }

    /** "Allow for this session" is offered unless it's asked about every time or offers its own. */
    /** `macAllows`: the computer's Settings › Phone switch (null: not known yet, as an older Trek says nothing). */
    fun offersSession(item: Item, macAllows: Boolean?) = macAllows != false && item.asked_by == null && item.session_label == null
}

/** How long a card's buttons ignore taps after it appears. */
const val ARM_MS = 500L

/** A pending request's card, whichever kind. `answer` returns the computer's refusal, or null. */
@Composable
fun RequestCard(
    item: Item, agentName: String, sessionAllowed: Boolean?,
    /** Sends the answer; `done` comes back with the computer's refusal, or null. It outlives the card. */
    answer: (AnswerResponse, done: (String?) -> Unit) -> Unit,
    onNotice: (String) -> Unit,
    /** The requests on screen: when it changes, a card can have moved under the finger. */
    arm: Any? = null,
) {
    var busy by remember(item.id) { mutableStateOf(false) }
    // A tap meant for the card before mustn't land on this one, nor on one that moved up into its
    // place: the buttons wait a moment each time the requests on screen change.
    var armed by remember(item.id) { mutableStateOf(false) }
    LaunchedEffect(item.id, arm) {
        armed = false
        delay(ARM_MS)
        armed = true
    }
    val send: (AnswerResponse) -> Unit = { r ->
        if (!busy && armed) {
            busy = true
            // Answered: the card stays busy until the computer takes it away. Refused: it can be
            // answered again.
            answer(r) { refusal -> if (refusal != null) busy = false }
        }
    }
    when (item.kind) {
        "approval" -> ApprovalCard(item, agentName, sessionAllowed, busy, send, onNotice)
        "question" -> QuestionCard(item, agentName, busy, send)
        "plan" -> PlanCard(item, agentName, busy, send, onNotice)
    }
}

@Composable
private fun CardChrome(icon: ImageVector, title: String, tag: String, content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(c.raised)
            .border(1.5.dp, c.ember.copy(alpha = 0.55f), RoundedCornerShape(16.dp))
            .background(c.ember.copy(alpha = 0.05f))
            .padding(14.dp)
            .animateContentSize()
            .testTag(tag),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(icon, null, tint = c.ember, modifier = Modifier.size(18.dp))
            Text(title, style = MaterialTheme.typography.titleSmall, color = c.text)
        }
        content()
    }
}

@Composable
private fun ApprovalCard(item: Item, agentName: String, sessionAllowed: Boolean?, busy: Boolean, send: (AnswerResponse) -> Unit, onNotice: (String) -> Unit) {
    val c = Trek.colors
    val detail = item.detail.orEmpty()
    val long = ApprovalWords.isLong(detail)
    var expanded by rememberSaveable(item.id) { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    val warning = remember(detail) { CommandRisk.warning(detail) }
    val read = !long || expanded
    val locked = ApprovalWords.mustOpen(item.request_id.orEmpty(), long, expanded)
    val activity = LocalContext.current as? FragmentActivity
    val scope = rememberCoroutineScope()
    val title = item.title.orEmpty()

    CardChrome(Icons.Outlined.Shield, ApprovalWords.heading(agentName, item.request_id.orEmpty(), title), "approval-card") {
        // The command or file in full: wrapped, monospaced. A long one folds at about seven lines.
        Box(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(c.text.copy(alpha = 0.05f))
                .fadeBottom(long && !expanded)
                .heightIn(max = if (!long) 2000.dp else if (expanded) 300.dp else 124.dp)
                .verticalScroll(rememberScrollState(), enabled = expanded)
                .padding(10.dp),
        ) {
            Text(detail, style = Trek.mono, color = c.text, modifier = Modifier.testTag("approval-detail"))
        }
        if (long) {
            Text(
                if (expanded) "Show less" else "Show all ${ApprovalWords.estimatedLines(detail)} lines",
                color = c.emberInk, style = MaterialTheme.typography.labelLarge,
                modifier = Modifier.clickable { expanded = !expanded }.padding(vertical = 4.dp),
            )
        }
        warning?.let {
            Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Icon(Icons.Filled.Warning, null, tint = c.failed, modifier = Modifier.size(16.dp).padding(top = 2.dp))
                Text("Looks destructive: $it. Read it all before allowing.", color = c.failed, style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.Medium), modifier = Modifier.testTag("destructive"))
            }
        }
        ApprovalWords.everyTime(item)?.let { Text(it, color = c.muted, style = MaterialTheme.typography.bodySmall) }

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            QuietButton("Deny", { send(AnswerResponse.Approval("deny", read = false)) }, Modifier.weight(1f).testTag("deny"))
            val allowLabel = if (item.session_label == null) "Allow" else "Allow once"
            // A destructive-looking command gets no visual push towards Allow.
            val guard = rememberTouchGuard()
            val allow = {
                if (guard.obscured) onNotice(OBSCURED) else if (!locked) send(AnswerResponse.Approval("allow", read))
            }
            if (warning == null) {
                EmberButton(allowLabel, allow, Modifier.weight(1f).watchObscured(guard).testTag("allow"), enabled = !busy && !locked)
            } else {
                QuietButton(allowLabel, allow, Modifier.weight(1f).watchObscured(guard).testTag("allow"))
            }
            if (ApprovalWords.offersSession(item, sessionAllowed)) {
                Box {
                    IconButton(onClick = { menu = true }, modifier = Modifier.testTag("approval-more")) {
                        Icon(Icons.Filled.MoreHoriz, "More options", tint = c.text)
                    }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem(
                            text = { Text("Allow for this session…") },
                            onClick = {
                                menu = false
                                // It stops the agent asking for this kind of action: the owner first.
                                val a = activity ?: return@DropdownMenuItem
                                scope.launch {
                                    when (val r = DeviceOwner.confirm(a, "Let $agentName ${ApprovalWords.phrase(title)} without asking again this session.")) {
                                        DeviceOwner.Result.Confirmed -> send(AnswerResponse.Approval("allow_for_session", read))
                                        DeviceOwner.Result.Cancelled -> Unit
                                        is DeviceOwner.Result.Refused -> onNotice(r.message)
                                    }
                                }
                            },
                        )
                    }
                }
            }
        }
        // Muse's own "for an hour": no screen lock, whoever holds the phone can send these.
        item.session_label?.let { label ->
            val guard = rememberTouchGuard()
            QuietButton(
                label,
                { if (guard.obscured) onNotice(OBSCURED) else if (!locked) send(AnswerResponse.Approval("allow_for_session", read)) },
                Modifier.fillMaxWidth().watchObscured(guard).testTag("allow-session"),
            )
        }
    }
}

@Composable
private fun QuestionCard(item: Item, agentName: String, busy: Boolean, send: (AnswerResponse) -> Unit) {
    val c = Trek.colors
    val questions = item.questions.orEmpty()
    val picks = remember(item.id) { mutableStateMapOf<Int, Set<String>>() }
    val typed = remember(item.id) { mutableStateMapOf<Int, String>() }
    val answers = questions.mapIndexedNotNull { qi, q ->
        val own = typed[qi].orEmpty().trim()
        val chosen = q.options.map { it.label }.filter { picks[qi]?.contains(it) == true }
        val value = own.ifEmpty { chosen.joinToString(", ") }
        if (value.isEmpty()) null else QA(q.question, value)
    }
    CardChrome(Icons.AutoMirrored.Outlined.HelpOutline, "$agentName has a question", "question-card") {
        questions.forEachIndexed { qi, q ->
            Text(q.question, style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium), color = c.text)
            q.options.forEach { o ->
                val on = picks[qi]?.contains(o.label) == true
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp))
                        .border(1.dp, if (on) c.accent.copy(alpha = 0.7f) else c.text.copy(alpha = 0.1f), RoundedCornerShape(10.dp))
                        .background(if (on) c.accent.copy(alpha = 0.08f) else c.raised)
                        .clickable {
                            val now = picks[qi].orEmpty()
                            picks[qi] = if (on) now - o.label else if (q.multi) now + o.label else setOf(o.label)
                            if (!q.multi) typed[qi] = ""
                        }
                        .padding(horizontal = 6.dp, vertical = 4.dp)
                        .testTag("option-${o.label}"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (q.multi) {
                        Checkbox(on, null, colors = CheckboxDefaults.colors(checkedColor = c.accent))
                    } else {
                        RadioButton(on, null, colors = RadioButtonDefaults.colors(selectedColor = c.accent))
                    }
                    Column(Modifier.padding(start = 6.dp)) {
                        Text(o.label, style = MaterialTheme.typography.titleSmall, color = c.text)
                        o.description?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = c.muted) }
                    }
                }
            }
            OutlinedTextField(
                typed[qi].orEmpty(), { typed[qi] = it }, Modifier.fillMaxWidth().testTag("answer-$qi"),
                placeholder = { Text(if (q.options.isEmpty()) "Your answer" else "Or type an answer") },
                visualTransformation = if (q.secret) PasswordVisualTransformation() else VisualTransformation.None,
                keyboardOptions = if (q.secret) KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false) else KeyboardOptions.Default,
            )
        }
        EmberButton("Answer", { send(AnswerResponse.Questions(answers)) }, Modifier.fillMaxWidth().testTag("send-answer"), enabled = !busy && answers.size == questions.size && questions.isNotEmpty())
    }
}

@Composable
private fun PlanCard(item: Item, agentName: String, busy: Boolean, send: (AnswerResponse) -> Unit, onNotice: (String) -> Unit) {
    val c = Trek.colors
    var all by rememberSaveable(item.id) { mutableStateOf(false) }
    var revising by rememberSaveable(item.id) { mutableStateOf(false) }
    var feedback by rememberSaveable(item.id) { mutableStateOf("") }
    CardChrome(Icons.Outlined.Checklist, "$agentName's plan", "plan-card") {
        val scroll = rememberScrollState()
        val folds = all || scroll.maxValue > 0
        Box(
            Modifier.fillMaxWidth().fadeBottom(!all && scroll.maxValue > 0)
                .heightIn(max = if (all) 360.dp else 150.dp).verticalScroll(scroll, enabled = all),
        ) {
            Markdown(item.markdown.orEmpty())
        }
        if (folds) {
            Text(
                if (all) "Show less" else "Show the whole plan", color = c.emberInk, style = MaterialTheme.typography.labelLarge,
                modifier = Modifier.clickable { all = !all }.padding(vertical = 4.dp),
            )
        }
        if (revising) {
            OutlinedTextField(feedback, { feedback = it }, Modifier.fillMaxWidth().testTag("plan-feedback"), placeholder = { Text("What should change?") }, maxLines = 4)
        } else {
            Text("Nothing has been changed yet.", style = MaterialTheme.typography.bodySmall, color = c.muted)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            QuietButton(if (revising) "Send back" else "Keep planning", {
                if (revising) send(AnswerResponse.Plan(false, feedback)) else revising = true
            }, Modifier.weight(1f).testTag("keep-planning"))
            val guard = rememberTouchGuard()
            EmberButton(
                "Approve and start",
                { if (guard.obscured) onNotice(OBSCURED) else send(AnswerResponse.Plan(true, null)) },
                Modifier.weight(1f).watchObscured(guard).testTag("approve-plan"), enabled = !busy,
            )
        }
    }
}

/** Folded text fades out at the bottom instead of stopping mid-line. */
private fun Modifier.fadeBottom(on: Boolean, fade: Dp = 36.dp): Modifier = if (!on) this else this
    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        val h = fade.toPx().coerceAtMost(size.height)
        drawRect(
            Brush.verticalGradient(listOf(Color.Black, Color.Transparent), startY = size.height - h, endY = size.height),
            blendMode = BlendMode.DstIn,
        )
    }
