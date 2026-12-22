package dev.trek.mobile.ui.form

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.Haptics
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** One of a few, side by side, as SwiftUI's segmented Picker draws them. `label`: what is picked, for a screen reader. */
@Composable
fun <T> Segments(options: List<Pair<T, String>>, selected: T, label: String, modifier: Modifier = Modifier, onPick: (T) -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    BoxWithConstraints(
        modifier.fillMaxWidth().height(32.dp).clip(CircleShape).background(Color(0xFF767680).copy(alpha = if (c.dark) 0.24f else 0.12f))
            .semantics { contentDescription = label },
    ) {
        val each = maxWidth / options.size
        val at = options.indexOfFirst { it.first == selected }
        val x by animateDpAsState(each * at.coerceAtLeast(0), spring(dampingRatio = 0.85f, stiffness = 600f), label = "segment")
        if (at >= 0) Box(
            Modifier.offset(x = x).width(each).fillMaxHeight().padding(2.dp).shadow(1.dp, CircleShape)
                .background(if (c.dark) Color(0xFF636366) else Color.White, CircleShape),
        )
        Row(Modifier.fillMaxSize().selectableGroup()) {
            options.forEach { (value, words) ->
                val on = value == selected
                Box(
                    Modifier.weight(1f).fillMaxHeight().selectable(on, null, null, role = Role.RadioButton) { if (!on) { Haptics.tick(view); onPick(value) } },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        words, style = TrekType.inter(13f, if (on) FontWeight.SemiBold else FontWeight.Medium), color = c.label,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
