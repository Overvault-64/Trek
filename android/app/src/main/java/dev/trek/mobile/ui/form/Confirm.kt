package dev.trek.mobile.ui.form

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import dev.trek.mobile.ui.glass
import dev.trek.mobile.ui.reduceMotion
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

private val Tip = 13.dp

/** A bubble: a card with a point in the middle of its top. */
private object Bubble : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline = with(density) {
        val top = Tip.toPx()
        val card = Path().apply { addRoundRect(RoundRect(0f, top, size.width, size.height, CornerRadius(34.dp.toPx()))) }
        val x = size.width / 2
        val half = 16.dp.toPx()
        val round = 3.dp.toPx()
        val point = Path().apply {
            moveTo(x - half, top + 1)
            quadraticTo(x - half + round, top, x - half + round * 2, top - round)
            lineTo(x - round, round)
            quadraticTo(x, 0f, x + round, round)
            lineTo(x + half - round * 2, top - round)
            quadraticTo(x + half - round, top, x + half, top + 1)
            close()
        }
        Outline.Generic(Path.combine(PathOperation.Union, card, point))
    }
}

/** Over the whole window, wherever on the page it was asked for: a row further down must not push the bubble off the screen. */
private object WholeWindow : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize) = IntOffset.Zero
}

/**
 * "Remove …?" with what that means, before something goes: a bubble at the foot of the page, with
 * the one thing it does. A tap beside it, or back, leaves everything as it was.
 */
@Composable
fun Confirm(title: String, message: String?, confirm: String, onDismiss: () -> Unit, destructive: Boolean = true, onConfirm: () -> Unit) =
    Choices(title, message, listOf(confirm to onConfirm), onDismiss, destructive)

/** The same bubble with several things it can do, one under the other. */
@Composable
fun Choices(title: String, message: String?, choices: List<Pair<String, () -> Unit>>, onDismiss: () -> Unit, destructive: Boolean = false, tag: String = "confirming") {
    val c = Trek.colors
    val still = reduceMotion()
    val shown = remember { Animatable(if (still) 1f else 0f) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) { shown.animateTo(1f, spring(dampingRatio = 0.8f, stiffness = 500f)) }
    var closing by remember { mutableStateOf(false) }
    fun close(then: () -> Unit) {
        if (closing) return
        closing = true
        scope.launch {
            if (!still) shown.animateTo(0f, tween(140))
            then()
        }
    }
    // Read here: the popup is a window of its own, which has no insets to tell.
    val foot = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Popup(WholeWindow, onDismissRequest = { close(onDismiss) }, properties = PopupProperties(focusable = true, clippingEnabled = false)) {
        Box(
            Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Cancel") { close(onDismiss) }
                .padding(bottom = maxOf(foot, 34.dp)),
            contentAlignment = Alignment.BottomCenter,
        ) {
            Column(
                Modifier.width(240.dp)
                    .graphicsLayer {
                        val s = 0.85f + 0.15f * shown.value
                        scaleX = s
                        scaleY = s
                        alpha = shown.value.coerceIn(0f, 1f)
                        transformOrigin = TransformOrigin(0.5f, 0f)
                    }
                    // A tap on the bubble itself does nothing.
                    .pointerInput(Unit) { detectTapGestures {} }
                    .glass(Bubble, solid = true).semantics { paneTitle = title }.testTag(tag)
                    .verticalScroll(rememberScrollState())
                    .padding(start = 16.dp, end = 16.dp, top = Tip + 22.dp, bottom = 16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(title, style = TrekType.body, color = c.label, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() })
                message?.let {
                    Text(it, style = TrekType.footnote, color = c.sectionName, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 4.dp))
                }
                for ((i, choice) in choices.withIndex()) {
                    val (confirm, onConfirm) = choice
                    val source = remember { MutableInteractionSource() }
                    val pressed by source.collectIsPressedAsState()
                    Box(
                        Modifier.padding(top = if (i == 0) 18.dp else 8.dp).fillMaxWidth().heightIn(min = 48.dp).clip(CircleShape)
                            .background(c.label.copy(alpha = if (pressed) 0.2f else 0.12f))
                            .clickable(source, null, role = Role.Button) { close { onDismiss(); onConfirm() } }
                            .testTag("confirm"),
                        contentAlignment = Alignment.Center,
                    ) { Text(confirm, style = TrekType.inter(17f, FontWeight.Medium), color = if (destructive) c.destructive else c.label) }
                }
            }
        }
    }
}
