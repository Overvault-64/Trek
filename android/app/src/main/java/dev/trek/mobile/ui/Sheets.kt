package dev.trek.mobile.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekType

/** The iPhone's own ground for a sheet that sets none. */
val TrekColors.sheet: Color get() = if (dark) Color(0xFF1C1C1E) else Color.White

/** What's drawn is in a [FullSheet], where neither the status bar nor the tab bar is over it. */
val LocalInSheet = staticCompositionLocalOf { false }

/** Over a page's bar in a sheet: its buttons stand 16dp under the sheet's top. */
internal val SheetBarGap = 11.dp

/** Between the status bar and a sheet at its full height. */
internal val SheetGap = 8.dp

/** A sheet as tall as the iPhone's large one: up to just under the status bar, dragged down to close. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FullSheet(
    state: SheetState, onDismiss: () -> Unit, color: Color, modifier: Modifier = Modifier,
    properties: ModalBottomSheetProperties = ModalBottomSheetProperties(), content: @Composable BoxScope.() -> Unit,
) {
    val statusBar = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val dim = dimming()
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = state, properties = properties, containerColor = color, dragHandle = null, contentWindowInsets = { WindowInsets(0) },
        shape = RoundedCornerShape(topStart = 38.dp, topEnd = 38.dp), scrimColor = Color.Black.copy(alpha = dim),
    ) {
        Box(modifier.fillMaxWidth().below(statusBar + SheetGap).consumeWindowInsets(WindowInsets.statusBars), content = content)
    }
}

/** All the height there is but [gap]: over the keyboard too, where a set height would push the sheet's top under the status bar. */
private fun Modifier.below(gap: Dp) = layout { measurable, constraints ->
    val high = (constraints.maxHeight - gap.roundToPx()).coerceAtLeast(0)
    val sheet = measurable.measure(constraints.copy(minHeight = high, maxHeight = high))
    layout(sheet.width, high) { sheet.place(0, 0) }
}

/** A sheet's bar: Cancel, its title, and the one thing it does. */
@Composable
fun SheetBar(title: String, confirm: String, enabled: Boolean, onCancel: () -> Unit, onConfirm: () -> Unit, tag: String) =
    Box(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp)) {
        BarWords("Cancel", FontWeight.Normal, true, Modifier.align(Alignment.CenterStart).testTag("sheet-cancel"), onCancel)
        Text(title, style = TrekType.headline, color = Trek.colors.label, modifier = Modifier.align(Alignment.Center).semantics { heading() })
        BarWords(confirm, FontWeight.SemiBold, enabled, Modifier.align(Alignment.CenterEnd).testTag(tag), onConfirm)
    }

/** A bar's button of words, in glass. */
@Composable
internal fun BarWords(text: String, weight: FontWeight, enabled: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val c = Trek.colors
    Box(
        modifier.heightIn(min = 44.dp).pressable(source).glass()
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 17.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = TrekType.inter(17f, weight), color = if (enabled) c.text else c.muted.copy(alpha = 0.6f), maxLines = 1) }
}
