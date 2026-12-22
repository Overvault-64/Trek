package dev.trek.mobile.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekType

/** Red words on an alert's grey capsule, as the iPhone tunes its red for them. */
private val TrekColors.alertRed: Color get() = if (dark) Color(0xFFFF6C70) else Color(0xFFEA292D)

/**
 * The iPhone's alert: a glass card in the middle of the dimmed page, with what's asked, what it
 * means, and Cancel beside the one thing it does.
 */
@Composable
fun TrekAlert(
    title: String, message: String?, confirm: String, onConfirm: () -> Unit, onDismiss: () -> Unit, modifier: Modifier = Modifier, destructive: Boolean = false,
    /** Under the words: a field to fill in. */
    field: @Composable () -> Unit = {},
) {
    val c = Trek.colors
    val still = reduceMotion()
    val shown = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(Unit) { shown.animateTo(1f, spring(dampingRatio = 0.85f, stiffness = 500f)) }
    val dim = dimming()
    Dialog(onDismiss, DialogProperties(usePlatformDefaultWidth = false)) {
        val window = (LocalView.current.parent as? DialogWindowProvider)?.window
        SideEffect { window?.setDimAmount(dim) }
        Column(
            modifier.width(320.dp).graphicsLayer {
                val s = 1.12f - 0.12f * shown.value
                scaleX = s
                scaleY = s
                alpha = shown.value.coerceIn(0f, 1f)
            }.glass(RoundedCornerShape(34.dp), solid = true).semantics { paneTitle = title }
                .padding(start = 16.dp, end = 16.dp, top = 22.dp, bottom = 16.dp),
        ) {
            // The words scroll where they're too many: the buttons always show.
            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                Text(title, style = TrekType.headline, color = c.label, modifier = Modifier.padding(horizontal = 14.dp).semantics { heading() })
                if (message != null) Text(message, style = TrekType.subheadline.copy(lineHeight = 20.sp), color = c.sectionName, modifier = Modifier.padding(start = 14.dp, end = 10.dp, top = 8.dp))
                field()
            }
            Row(Modifier.padding(top = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Choice("Cancel", c.label, Modifier.weight(1f).testTag("alert-cancel"), onDismiss)
                Choice(confirm, if (destructive) c.alertRed else c.label, Modifier.weight(1f).testTag("alert-confirm")) { onDismiss(); onConfirm() }
            }
        }
    }
}

@Composable
private fun Choice(text: String, color: Color, modifier: Modifier, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Box(
        modifier.fillMaxWidth().heightIn(min = 48.dp).clip(CircleShape).background(Trek.colors.label.copy(alpha = (if (Trek.colors.dark) 0.15f else 0.19f) + if (pressed) 0.09f else 0f))
            .clickable(source, null, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = TrekType.inter(17f, FontWeight.Medium), color = color, maxLines = 1) }
}
