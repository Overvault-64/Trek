package dev.trek.mobile.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.ComposerRules
import dev.trek.mobile.proto.Queued
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * The floating glass composer under a thread, as Trek on iPhone draws it. While a turn runs, a
 * follow-up steers it or waits for after it (the computer's follow-up setting, changeable here),
 * and an empty box's button is Stop.
 */
@Composable
fun Composer(
    text: String,
    onText: (String) -> Unit,
    placeholder: String,
    working: Boolean,
    mode: String,
    onMode: (String) -> Unit,
    busy: Boolean,
    onSend: () -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = Trek.colors
    val view = LocalView.current
    val button = ComposerRules.button(working, text)
    // The words with the caret. Words put back from outside (a message that didn't go) put the
    // caret at their end, so what's typed next follows them.
    var field by remember { mutableStateOf(TextFieldValue(text, TextRange(text.length))) }
    val shown = if (field.text == text) field else TextFieldValue(text, TextRange(text.length)).also { field = it }
    Row(
        modifier.fillMaxWidth().glass(RoundedCornerShape(Trek.corner(22f))),
        verticalAlignment = Alignment.Bottom,
    ) {
        Column(Modifier.weight(1f).padding(start = 16.dp, top = 11.dp, bottom = 11.dp, end = 4.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            AnimatedVisibility(working, enter = fadeIn(), exit = fadeOut()) { ModeChip(mode, onMode) }
            Box(contentAlignment = Alignment.CenterStart) {
                if (text.isEmpty()) Text(placeholder, color = c.muted, style = TrekType.body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                BasicTextField(
                    shown, { field = it; if (it.text != text) onText(it.text) },
                    // Named by the placeholder while empty; once typed, TalkBack reads the words.
                    Modifier.fillMaxWidth().testTag("composer").semantics { if (text.isEmpty()) contentDescription = placeholder },
                    textStyle = TrekType.body.copy(color = c.text),
                    cursorBrush = SolidColor(c.text),
                    maxLines = 6,
                )
            }
        }
        // Send is the screen's one main button: ember. Stop is ink. Nothing to send: a muted circle.
        val stops = button == ComposerRules.Button.STOP
        val fill = when (button) {
            ComposerRules.Button.SEND -> c.ember
            ComposerRules.Button.STOP -> c.text
            ComposerRules.Button.OFF -> c.muted.copy(alpha = 0.35f)
        }
        val source = remember { MutableInteractionSource() }
        Box(
            Modifier.padding(5.dp).size(34.dp).pressable(source, small = true).clip(CircleShape).background(fill)
                .clickable(source, indication = null, role = Role.Button, enabled = !busy && button != ComposerRules.Button.OFF) {
                    if (stops) {
                        Haptics.tick(view)
                        onStop()
                    } else {
                        Haptics.confirm(view)
                        onSend()
                    }
                }
                .semantics { contentDescription = if (stops) "Stop" else "Send" }
                .testTag(if (stops) "stop" else "send"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painterResource(if (stops) R.drawable.ic_stop_fill else R.drawable.ic_arrow_up), null,
                tint = if (stops) c.window else c.onEmber, modifier = Modifier.size(sym(if (stops) 13f else 16f)),
            )
        }
    }
}

/** Where a follow-up goes while a turn runs, and a menu to change it. */
@Composable
private fun ModeChip(mode: String, onMode: (String) -> Unit) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    Box {
        Row(
            Modifier.clip(RoundedCornerShape(6.dp)).clickable(role = Role.DropdownList) { open = true }.padding(vertical = 2.dp)
                .semantics { contentDescription = "Follow-up mode: ${ComposerRules.modeLabel(mode)}" }.testTag("follow-up-mode"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Icon(painterResource(modeIcon(mode)), null, tint = c.muted, modifier = Modifier.size(sym(11f, modeFactor(mode))))
            Text(ComposerRules.modeLabel(mode), color = c.muted, style = TrekType.inter(12f, FontWeight.SemiBold))
            Icon(painterResource(R.drawable.ic_chevron_down), null, tint = c.muted, modifier = Modifier.size(sym(8f)))
        }
        DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
            for (m in listOf("steer", "queue")) {
                DropdownMenuItem(
                    text = {
                        Column {
                            Text(if (m == "steer") "Steer" else "Queue", style = TrekType.body, color = c.text)
                            Text(ComposerRules.modeHelp(m), style = TrekType.footnote, color = c.muted)
                        }
                    },
                    leadingIcon = { Icon(painterResource(modeIcon(m)), null, tint = c.text, modifier = Modifier.requiredSize(sym(15f, modeFactor(m)))) },
                    trailingIcon = if (m == mode) {
                        { Icon(painterResource(R.drawable.ic_checkmark), null, tint = c.text, modifier = Modifier.size(sym(15f))) }
                    } else null,
                    onClick = { onMode(m); open = false },
                    modifier = Modifier.testTag("mode-$m"),
                )
            }
        }
    }
}

private fun modeIcon(mode: String) = if (mode == "queue") R.drawable.ic_text_line_last_and_arrowtriangle_forward else R.drawable.ic_arrow_turn_down_right

private fun modeFactor(mode: String) = if (mode == "queue") 1.45f else 1.2f

/** Follow-ups the computer holds for after the running turn, above the composer. */
@Composable
fun QueuedStrip(queued: List<Queued>) {
    if (queued.isEmpty()) return
    val c = Trek.colors
    Column(Modifier.fillMaxWidth().padding(horizontal = 10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for (q in queued) {
            val words = q.text.ifBlank { if (q.images > 0) "A picture" else "A message" }
            Row(
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.semantics(mergeDescendants = true) {}.testTag("queued"),
            ) {
                Icon(painterResource(R.drawable.ic_clock), null, tint = c.muted, modifier = Modifier.size(sym(12f)))
                Text("Queued", color = c.muted, style = TrekType.inter(12f, FontWeight.SemiBold))
                Text(words, color = c.text, style = TrekType.footnote, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
