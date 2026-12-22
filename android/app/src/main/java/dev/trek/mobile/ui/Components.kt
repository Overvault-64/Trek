package dev.trek.mobile.ui

import android.view.MotionEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.ui.theme.Trek

/** Ember: the action on what needs you, and Send. Dark text on it in both modes. */
@Composable
fun EmberButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.heightIn(min = 48.dp),
        colors = ButtonDefaults.buttonColors(containerColor = Trek.colors.ember, contentColor = Trek.colors.onEmber),
        shape = RoundedCornerShape(12.dp),
    ) { Text(text, fontWeight = FontWeight.SemiBold) }
}

/** The theme's main button: the accent (Harbour's blue in Trek's own themes). */
@Composable
fun AccentButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.heightIn(min = 48.dp),
        colors = ButtonDefaults.buttonColors(containerColor = Trek.colors.accent, contentColor = Trek.colors.onAccent),
        shape = RoundedCornerShape(12.dp),
    ) { Text(text, fontWeight = FontWeight.SemiBold) }
}

/** A plain button in the ink: never competes with what needs the user. */
@Composable
fun QuietButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, color: Color? = null) {
    OutlinedButton(
        onClick = onClick,
        modifier = modifier.heightIn(min = 48.dp),
        shape = RoundedCornerShape(12.dp),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = color ?: Trek.colors.text),
    ) { Text(text, fontWeight = FontWeight.Medium) }
}

@Composable
fun Card(modifier: Modifier = Modifier, padding: PaddingValues = PaddingValues(16.dp), content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Trek.colors.raised)
            .border(1.dp, Trek.colors.border, RoundedCornerShape(14.dp))
            .padding(padding),
        verticalArrangement = Arrangement.spacedBy(8.dp),
        content = content,
    )
}

@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier, color: Color? = null) {
    Text(
        text.uppercase(),
        modifier = modifier.padding(start = 4.dp, top = 16.dp, bottom = 6.dp),
        style = MaterialTheme.typography.labelMedium.copy(letterSpacing = 0.8.sp, fontWeight = FontWeight.SemiBold),
        color = color ?: Trek.colors.muted,
    )
}

/** A project's badge: a solid tile in its colour with its two letters. */
@Composable
fun ProjectBadge(hue: Int, monogram: String, size: Dp = 22.dp) {
    Box(
        Modifier.size(size).clip(RoundedCornerShape(6.dp)).background(Trek.colors.project(hue)),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            monogram.take(2).uppercase(),
            color = Trek.colors.projectLetters,
            fontSize = (size.value * 0.42f).sp,
            fontWeight = FontWeight.Bold,
        )
    }
}

/**
 * A status mark, never colour alone: ember dot for "needs you", blue for working, a red ring for
 * failed, emerald for done and unseen. Named for screen readers.
 */
@Composable
fun StatusDot(kind: StatusKind, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val m = modifier.size(10.dp).semantics { contentDescription = kind.label }
    when (kind) {
        StatusKind.NeedsYou -> Box(m.clip(CircleShape).background(c.ember))
        StatusKind.Working -> Box(m.clip(CircleShape).background(c.working))
        StatusKind.Failed -> Box(m.border(2.dp, c.failed, CircleShape))
        StatusKind.DoneUnseen -> Box(m.clip(CircleShape).background(c.done))
        StatusKind.Background -> Box(m.clip(CircleShape).background(c.working.copy(alpha = 0.55f)))
        StatusKind.Idle -> Box(m)
    }
}

enum class StatusKind(val label: String) {
    NeedsYou("Needs you"), Working("Working"), Failed("Failed"), DoneUnseen("Done, unread"), Background("Running in the background"), Idle("")
}

@Composable
fun Banner(text: String, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(Trek.colors.surface).padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, style = MaterialTheme.typography.bodyMedium, color = Trek.colors.text)
    }
}

/**
 * Whether the touch that's about to click came through another app's window drawn over Trek
 * (tapjacking). Pair and Allow ignore such a touch; Android 12 and later also hide those windows.
 */
class TouchGuard {
    var obscured = false
        internal set
}

@Composable
fun rememberTouchGuard(): TouchGuard = remember { TouchGuard() }

/** Watches the touches that reach this element for [TouchGuard]; it never consumes one. */
@OptIn(ExperimentalComposeUiApi::class)
fun Modifier.watchObscured(guard: TouchGuard): Modifier = pointerInteropFilter { e ->
    if (e.actionMasked == MotionEvent.ACTION_DOWN) {
        guard.obscured = e.flags and (MotionEvent.FLAG_WINDOW_IS_OBSCURED or MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED) != 0
    }
    false
}
