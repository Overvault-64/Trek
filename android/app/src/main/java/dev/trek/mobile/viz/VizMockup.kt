package dev.trek.mobile.viz

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

// An interface mockup: a tree of semantic UI parts drawn in Trek's own controls, optionally inside a
// device's chrome. Images are placeholders by design: nothing is ever loaded. Trek on iPhone's
// VizMockup.swift.

@Composable
fun VizMockup(nodes: List<MockNode>, look: VizLook, enter: Float) {
    val framed = nodes.any { it.kind == MockKind.Frame }

    @Composable
    fun parts(modifier: Modifier) {
        Column(
            modifier.fillMaxWidth(),
            horizontalAlignment = if (framed) Alignment.CenterHorizontally else Alignment.Start,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            for (node in nodes) MockPart(node, look, enter, stretch = true)
        }
    }
    if (framed) {
        // Devices stand on the inset surface, like artboards.
        VizInset(look) { parts(Modifier) }
    } else {
        val shape = RoundedCornerShape(11.dp)
        parts(Modifier.background(look.gap, shape).border(1.dp, look.hairline, shape).padding(12.dp))
    }
}

/** Up to two initials from a name. */
fun vizInitials(name: String): String =
    name.split(Regex("\\s+")).mapNotNull { word -> word.firstOrNull { it.isLetterOrDigit() } }.take(2).joinToString("").uppercase()

@Composable
private fun Words(text: String, size: Float, color: Color, weight: FontWeight = FontWeight.Normal, modifier: Modifier = Modifier, lines: Int = Int.MAX_VALUE) {
    VizText(text, vizStyle(size, color, weight), modifier, maxLines = lines)
}

/**
 * One part. [stretch]: whether a part that fills its line may (in a row it keeps its own width, as
 * it would beside others).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MockPart(node: MockNode, look: VizLook, enter: Float, stretch: Boolean) {
    val text = node.text ?: ""
    val color = look.tone(node.tone)
    val wide = if (stretch) Modifier.fillMaxWidth() else Modifier
    // As wide as its widest line, in a row.
    val own = if (stretch) Modifier.fillMaxWidth() else Modifier.width(IntrinsicSize.Max)
    val between = if (stretch) Arrangement.SpaceBetween else Arrangement.spacedBy(12.dp)

    when (node.kind) {
        MockKind.Frame -> MockChrome(node, look, enter)
        MockKind.Row -> FlowRow(wide, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (child in node.children) MockPart(child, look, enter, stretch = false)
        }
        MockKind.Column -> Column(wide, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (child in node.children) MockPart(child, look, enter, stretch)
        }
        MockKind.Card -> {
            val shape = RoundedCornerShape(10.dp)
            Column(
                (if (stretch) Modifier.fillMaxWidth() else Modifier).widthIn(min = 150.dp)
                    .background(look.fg.copy(alpha = if (look.dark) 0.03f else 0.015f), shape).border(1.dp, look.hairline, shape).padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (node.text != null) Words(text, 13.5f, look.fg, FontWeight.Medium)
                for (child in node.children) MockPart(child, look, enter, stretch)
            }
        }
        MockKind.List -> Column(wide, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (node.text != null) Words(text, 12f, look.muted, FontWeight.Medium, Modifier.padding(horizontal = 4.dp))
            val shape = RoundedCornerShape(9.dp)
            Column(wide.clip(shape).border(1.dp, look.hairline, shape)) {
                node.children.forEachIndexed { i, child ->
                    Row(
                        wide.drawBehind { if (i > 0) drawRect(look.grid, size = Size(size.width, 1.dp.toPx())) }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Box(if (stretch) Modifier.weight(1f) else Modifier) { MockPart(child, look, enter, stretch) }
                        if (child.kind == MockKind.Text) VizIcon(VizIcons.FORWARD, look.muted.copy(alpha = 0.7f), 11f)
                    }
                }
            }
        }
        MockKind.Nav -> Row(
            wide.height(44.dp).drawBehind { drawRect(look.hairline, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx())) }
                .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (node.text != null) Words(text, 14f, look.fg, FontWeight.SemiBold, lines = 1)
            if (stretch) Spacer(Modifier.weight(1f))
            for (child in node.children) {
                if (child.kind == MockKind.Text) {
                    Words(child.text ?: "", 12.5f, look.muted, lines = 1)
                } else {
                    MockPart(child, look, enter, stretch = false)
                }
            }
        }
        MockKind.Tabs -> {
            val active = node.value ?: node.children.firstOrNull()?.text
            Row(
                wide.drawBehind { drawRect(look.hairline, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx())) },
                verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                for (child in node.children) {
                    val label = child.text ?: ""
                    val on = label == active
                    Column(
                        Modifier.width(IntrinsicSize.Max).padding(top = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(7.dp),
                    ) {
                        Words(label, 13f, if (on) look.fg else look.muted, if (on) FontWeight.Medium else FontWeight.Normal, Modifier.widthIn(max = 200.dp), 1)
                        Box(Modifier.fillMaxWidth().height(2.dp).background(if (on) color else Color.Transparent, RoundedCornerShape(topStart = 2.dp, topEnd = 2.dp)))
                    }
                }
            }
        }
        MockKind.Text -> Words(text, 13f, look.fg.copy(alpha = 0.88f))
        MockKind.Metric -> Column(Modifier.widthIn(min = 100.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Words(text, 12f, look.muted)
            Words(node.value ?: "", 19f, if (node.tone != null) color else look.fg, FontWeight.SemiBold)
        }
        MockKind.Button -> {
            val primary = node.tone == null || node.tone == VizTone.Accent
            val neutral = node.tone == VizTone.Neutral
            val shape = RoundedCornerShape(8.dp)
            Box(
                Modifier.height(32.dp)
                    .then(
                        when {
                            primary -> Modifier.vizShadow(0.3f, 1.5f.dp, 1.dp, 8.dp, color).background(color, shape)
                            neutral -> Modifier.border(1.dp, look.fg.copy(alpha = 0.16f), shape)
                            else -> Modifier.background(color.copy(alpha = 0.12f), shape)
                        },
                    )
                    .padding(horizontal = 13.dp),
                contentAlignment = Alignment.Center,
            ) { Words(text, 13f, if (primary) look.onAccent else if (neutral) look.fg else color, FontWeight.Medium, lines = 1) }
        }
        MockKind.Badge -> Row(
            Modifier.height(21.dp).background(color.copy(alpha = 0.12f), CircleShape).padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Box(Modifier.size(5.dp).background(color, CircleShape))
            Words(text, 11.5f, color, FontWeight.Medium, lines = 1)
        }
        MockKind.Divider -> Box(wide.height(1.dp).background(look.hairline))
        MockKind.Input -> {
            val typed = node.value
            Column(wide, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (typed != null) Words(text, 12f, look.muted)
                val shape = RoundedCornerShape(8.dp)
                Row(
                    wide.height(34.dp).background(look.gap, shape)
                        .border(1.dp, if (typed != null) color.copy(alpha = 0.6f) else look.fg.copy(alpha = 0.14f), shape)
                        .padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    VizIcon(VizIcons.SEARCH, look.muted, 12f)
                    Words(typed ?: text, 13f, if (typed != null) look.fg else look.muted.copy(alpha = 0.8f), lines = 1)
                }
            }
        }
        MockKind.Toggle -> {
            val on = node.value == "on"
            val knob = if (on && (node.tone == null || node.tone == VizTone.Accent)) look.onAccent else Color.White
            Row(wide, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = between) {
                Words(text, 13.5f, look.fg, modifier = if (stretch) Modifier.weight(1f, fill = false) else Modifier)
                Box(
                    Modifier.size(36.dp, 21.dp).background(if (on) color else look.fg.copy(alpha = 0.16f), CircleShape)
                        .semantics { contentDescription = if (on) "On" else "Off" }.padding(2.dp),
                    contentAlignment = if (on) Alignment.CenterEnd else Alignment.CenterStart,
                ) { Box(Modifier.size(17.dp).vizShadow(0.25f, 1.dp, 1.dp, 9.dp).background(knob, CircleShape)) }
            }
        }
        MockKind.Progress -> {
            val value = node.value ?: ""
            val frac = ((VizSchema.progressFraction(value) ?: 0.0) * enter).toFloat()
            Column(own, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Words(text, 13f, look.fg, modifier = Modifier.weight(1f, fill = false))
                    Text(
                        if (value.endsWith("%")) value else "$value%", style = vizStyle(12f, look.muted, mono = true),
                        maxLines = 1, modifier = Modifier.padding(start = 8.dp),
                    )
                }
                Box(
                    Modifier.fillMaxWidth().height(6.dp).drawBehind {
                        val r = CornerRadius(size.height / 2)
                        drawRoundRect(look.fg.copy(alpha = 0.08f), cornerRadius = r)
                        if (frac > 0) drawRoundRect(color, size = Size(size.width * frac, size.height), cornerRadius = r)
                    },
                )
            }
        }
        MockKind.Avatar -> {
            val tint = if (node.tone != null) color else look.series(text.toByteArray().fold(0) { a, b -> (a * 31 + (b.toInt() and 0xFF)) and 0xFFFF })
            Box(
                Modifier.size(30.dp).background(look.gap, CircleShape).background(tint.copy(alpha = 0.28f), CircleShape)
                    .border(1.dp, tint.copy(alpha = 0.45f), CircleShape).semantics { contentDescription = text },
                contentAlignment = Alignment.Center,
            ) { Text(vizInitials(text), style = vizStyle(11f, look.fg, FontWeight.SemiBold), maxLines = 1) }
        }
        MockKind.Image -> {
            val (w, h) = when (node.value) {
                "square" -> 140 to 140
                "tall" -> 130 to 190
                else -> null to 132
            }
            val shape = RoundedCornerShape(9.dp)
            val width = if (w != null) Modifier.width(w.dp) else if (stretch) Modifier.fillMaxWidth() else Modifier.widthIn(min = 60.dp)
            Column(
                width.height(h.dp)
                    .background(Brush.linearGradient(listOf(look.fg.copy(alpha = 0.07f), look.fg.copy(alpha = 0.025f))), shape)
                    .border(1.dp, look.grid, shape),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
            ) {
                VizIcon(VizIcons.PHOTO, look.muted.copy(alpha = 0.7f), 20f)
                if (node.text != null) Words(text, 12f, look.muted, modifier = Modifier.padding(horizontal = 8.dp), lines = 1)
            }
        }
    }
}

/**
 * A frame's chrome: a phone or tablet with its status bar, or a browser or window with its traffic
 * lights.
 */
@Composable
private fun MockChrome(node: MockNode, look: VizLook, enter: Float) {
    val device = node.device ?: MockDevice.Window

    @Composable
    fun content(modifier: Modifier) {
        Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            for (child in node.children) MockPart(child, look, enter, stretch = true)
        }
    }
    when (device) {
        MockDevice.Phone, MockDevice.Tablet -> {
            val phone = device == MockDevice.Phone
            val outer = RoundedCornerShape(if (phone) 38.dp else 24.dp)
            val inner = RoundedCornerShape(if (phone) 30.dp else 14.dp)
            Box(
                Modifier.widthIn(max = if (phone) 296.dp else 560.dp).fillMaxWidth()
                    .vizShadow(if (look.dark) 0.5f else 0.12f, 16.dp, 12.dp, if (phone) 38.dp else 24.dp)
                    .background(look.gap, outer)
                    .background(if (look.dark) look.fg.copy(alpha = 0.07f) else Color.Black.copy(alpha = 0.82f), outer)
                    .border(1.dp, look.fg.copy(alpha = if (look.dark) 0.16f else 0.14f), outer)
                    .padding(if (phone) 7.dp else 10.dp),
            ) {
                Box(Modifier.fillMaxWidth().clip(inner).background(look.gap), contentAlignment = Alignment.TopCenter) {
                    Column(Modifier.fillMaxWidth().heightIn(min = if (phone) 440.dp else 300.dp), verticalArrangement = Arrangement.SpaceBetween) {
                        Column {
                            Row(
                                Modifier.fillMaxWidth().height(if (phone) 36.dp else 28.dp).padding(horizontal = if (phone) 24.dp else 18.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text("9:41", style = vizStyle(12.5f, look.fg, FontWeight.SemiBold))
                                Spacer(Modifier.weight(1f))
                                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                    VizIcon(VizIcons.CELLULAR, look.fg, 11f)
                                    VizIcon(VizIcons.WIFI, look.fg, 11f)
                                    VizIcon(VizIcons.BATTERY, look.fg, 11f)
                                }
                            }
                            Column(
                                Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 12.dp),
                                verticalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
                                node.text?.let { Words(it, 21f, look.fg, FontWeight.SemiBold) }
                                content(Modifier)
                            }
                        }
                        if (phone) {
                            Box(Modifier.fillMaxWidth().height(20.dp), contentAlignment = Alignment.Center) {
                                Box(Modifier.size(108.dp, 4.dp).background(look.fg.copy(alpha = 0.35f), CircleShape))
                            }
                        }
                    }
                    if (phone) Box(Modifier.padding(top = 10.dp).size(86.dp, 24.dp).background(Color.Black, CircleShape))
                }
            }
        }
        MockDevice.Browser, MockDevice.Window -> {
            val browser = device == MockDevice.Browser
            val shape = RoundedCornerShape(11.dp)
            Column(
                Modifier.fillMaxWidth().vizShadow(if (look.dark) 0.5f else 0.12f, 16.dp, 12.dp, 11.dp).clip(shape).background(look.gap)
                    .border(1.dp, look.fg.copy(alpha = if (look.dark) 0.14f else 0.12f), shape),
            ) {
                Row(
                    Modifier.fillMaxWidth().height(if (browser) 40.dp else 34.dp).background(look.fg.copy(alpha = if (look.dark) 0.04f else 0.03f))
                        .drawBehind { drawRect(look.hairline, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx())) }
                        .padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        for (light in listOf(0xFFFF5F57, 0xFFFEBC2E, 0xFF28C840)) {
                            Box(Modifier.size(10.dp).background(Color(light).copy(alpha = if (look.dark) 0.85f else 1f), CircleShape))
                        }
                    }
                    if (browser) {
                        VizIcon(VizIcons.BACK, look.muted.copy(alpha = 0.7f), 12f)
                        Row(
                            Modifier.weight(1f).height(24.dp).background(look.fg.copy(alpha = 0.06f), RoundedCornerShape(7.dp)).padding(horizontal = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
                        ) {
                            VizIcon(VizIcons.LOCK, look.muted, 9f)
                            Text(node.text ?: "app", style = vizStyle(11.5f, look.muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    } else {
                        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                            Words(node.text ?: "", 12.5f, look.fg.copy(alpha = 0.8f), FontWeight.Medium, Modifier.wrapContentWidth(), 1)
                        }
                    }
                    Spacer(Modifier.width(if (browser) 8.dp else 46.dp))
                }
                content(Modifier.padding(14.dp))
            }
        }
    }
}
