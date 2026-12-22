package dev.trek.mobile.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/** Lists longer than this get a search field. */
private const val SEARCH_FROM = 12

/**
 * The model picker, as on the iPhone: a rail of agents (their logos) down the side, the chosen
 * one's models beside it with the current one checked, and the effort underneath, Faster to
 * Smarter. Picking another agent's model switches agent and model in one go. It stays up until
 * Done, so a model and an effort are one visit.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ModelPickerSheet(
    agents: List<AgentOption>,
    agentKey: String,
    modelId: String?,
    effort: String?,
    onModel: (agent: String, model: String) -> Unit,
    onEffort: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val c = Trek.colors
    val view = LocalView.current
    val agent = agents.firstOrNull { it.key == agentKey }
    val current = ModelNaming.current(modelId, agent)
    val efforts = current?.efforts.orEmpty()
    var rail by rememberSaveable { mutableStateOf<String?>(null) }
    val shown = agents.firstOrNull { it.key == (rail ?: agentKey) } ?: agent
    // Tall enough for every agent on the rail and the longest list, up to most of the screen.
    val list = (agents.maxOfOrNull { it.models.size } ?: 0) * 52 + 40
    val fit = (96 + maxOf(agents.size * 56 + 8, list) + if (efforts.isEmpty()) 16 else 128).coerceAtMost(640)
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = c.raised, dragHandle = { SheetGrabber() }) {
        Column(Modifier.fillMaxWidth().height(fit.dp).testTag("model-sheet")) {
            Row(
                Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 11.dp, bottom = 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text("Model", style = TrekType.inter(20f, FontWeight.SemiBold), color = c.text, modifier = Modifier.semantics { heading() })
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        AgentLogo(agent?.logo ?: agentKey, 13.dp)
                        Text(
                            listOfNotNull(agent?.name, current?.name, effort?.let(::effortLabel)).filter { it.isNotEmpty() }.joinToString(" · "),
                            style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                val source = remember { MutableInteractionSource() }
                Box(
                    Modifier.size(40.dp).pressable(source, small = true).glass()
                        .clickable(source, indication = null, role = Role.Button) { scope.launch { sheet.hide(); onDismiss() } }
                        .semantics { contentDescription = "Done" }.testTag("sheet-done"),
                    contentAlignment = Alignment.Center,
                ) { Symbol(R.drawable.ic_checkmark, 15f, c.text) }
            }
            Row(Modifier.fillMaxWidth().weight(1f)) {
                Rail(agents, shown?.key, agentKey) { rail = it }
                Box(Modifier.padding(vertical = 4.dp).width(0.5.dp).fillMaxHeight().background(c.border))
                AnimatedContent(
                    shown, Modifier.weight(1f).fillMaxHeight(), contentKey = { it?.key }, label = "models",
                    transitionSpec = { fadeIn(tween(200)) togetherWith fadeOut(tween(200)) },
                ) { a ->
                    if (a != null) Models(a, chosen = current.takeIf { a.key == agentKey }) { m ->
                        Haptics.tick(view)
                        onModel(a.key, m.id)
                    }
                }
            }
            if (efforts.isNotEmpty()) {
                Box(Modifier.fillMaxWidth().height(0.5.dp).background(c.border))
                Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 14.dp, bottom = 18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text("Effort", style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text, modifier = Modifier.weight(1f))
                        Text("Faster", style = TrekType.inter(12f), color = c.muted, maxLines = 1)
                        Symbol(R.drawable.ic_arrow_left_and_right, 9f, c.muted)
                        Text("Smarter", style = TrekType.inter(12f), color = c.muted, maxLines = 1)
                    }
                    EffortPicker(efforts, effort) {
                        Haptics.tick(view)
                        onEffort(it)
                    }
                }
            }
        }
    }
}

/** The bar a sheet is dragged by, as the iPhone draws it. */
@Composable
internal fun SheetGrabber() =
    Box(Modifier.padding(top = 5.dp, bottom = 6.dp).size(36.dp, 5.dp).clip(CircleShape).background(Trek.colors.text.copy(alpha = 0.22f)))

/** What a model is called: its label, or its id in words when the computer gave none. */
internal val ModelOption.name: String get() = label.ifEmpty { ModelNaming.display(id) }

@Composable
private fun Rail(agents: List<AgentOption>, browsing: String?, own: String, onPick: (String) -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(14.dp)
    Column(
        Modifier.width(74.dp).fillMaxHeight().verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        for (a in agents) {
            val on = a.key == browsing
            Box(Modifier.size(50.dp)) {
                Box(
                    Modifier.fillMaxSize()
                        .then(if (on) Modifier.background(c.text.copy(alpha = 0.09f), shape).border(0.75.dp, c.text.copy(alpha = 0.12f), shape) else Modifier)
                        .clip(shape).clickable(role = Role.Tab) { onPick(a.key) }
                        .semantics { contentDescription = a.name; selected = on }.testTag("agent-${a.key}"),
                    contentAlignment = Alignment.Center,
                ) { AgentLogo(a.logo ?: a.key, 26.dp) }
                // The thread's own agent, wherever the rail is.
                if (a.key == own) Box(
                    Modifier.align(Alignment.BottomEnd).offset(2.dp, 2.dp).size(15.dp).clip(CircleShape).background(c.window),
                    contentAlignment = Alignment.Center,
                ) { Symbol(R.drawable.ic_checkmark_circle_fill, 13f, c.text) }
            }
        }
    }
}

@Composable
private fun Models(agent: AgentOption, chosen: ModelOption?, onPick: (ModelOption) -> Unit) {
    val c = Trek.colors
    var query by rememberSaveable(agent.key) { mutableStateOf("") }
    val long = agent.models.size > SEARCH_FROM
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 10.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            agent.name, style = TrekType.inter(13f, FontWeight.SemiBold), color = c.muted,
            modifier = Modifier.padding(start = 12.dp, end = 12.dp, bottom = 6.dp).semantics { heading() },
        )
        if (agent.models.isEmpty()) Text("No models on offer.", style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(12.dp))
        if (long) SearchModels(query, "Search ${agent.models.size} models") { query = it }
        // A search only narrows a list that shows its field.
        for (m in ModelNaming.filter(agent.models, if (long) query else "")) {
            val on = chosen != null && ModelNaming.same(chosen.id, m.id)
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp))
                    .background(if (on) c.text.copy(alpha = 0.06f) else Color.Transparent)
                    .clickable(role = Role.Button) { if (!on) onPick(m) }
                    .semantics { selected = on }
                    .padding(horizontal = 12.dp, vertical = 14.dp).testTag("model-${m.id}"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    m.name, style = if (on) TrekType.inter(17f, FontWeight.SemiBold) else TrekType.body, color = c.text,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (m.id == ModelNaming.defaultModel(agent)?.id) Text(
                    "Default", style = TrekType.inter(11f, FontWeight.SemiBold), color = c.muted, maxLines = 1,
                    modifier = Modifier.clip(CircleShape).background(c.text.copy(alpha = 0.06f)).padding(horizontal = 6.dp, vertical = 2.dp),
                )
                if (on) {
                    Spacer(Modifier.weight(1f))
                    Symbol(R.drawable.ic_checkmark, 15f, c.text)
                }
            }
        }
    }
}

@Composable
private fun SearchModels(query: String, placeholder: String, onQuery: (String) -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.padding(start = 2.dp, end = 2.dp, bottom = 4.dp).fillMaxWidth().clip(RoundedCornerShape(10.dp))
            .background(c.text.copy(alpha = 0.06f)).padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Symbol(R.drawable.ic_magnifyingglass, 17f, c.muted)
        Box(Modifier.weight(1f)) {
            if (query.isEmpty()) Text(placeholder, style = TrekType.subheadline, color = c.muted, maxLines = 1)
            BasicTextField(
                query, onQuery, singleLine = true, textStyle = TrekType.subheadline.copy(color = c.text), cursorBrush = SolidColor(c.text),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = placeholder }.testTag("model-search"),
            )
        }
    }
}

/**
 * Efforts side by side, lowest first, each with a little meter that fills as effort rises; the
 * current one lifted on a plate that glides to the next.
 */
@Composable
internal fun EffortPicker(efforts: List<String>, chosen: String?, modifier: Modifier = Modifier, onPick: (String) -> Unit) {
    val c = Trek.colors
    val gap = 2.dp
    val at = efforts.indexOf(chosen)
    val shape = RoundedCornerShape(13.dp)
    BoxWithConstraints(modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(c.text.copy(alpha = 0.06f)).padding(3.dp)) {
        val wide = (maxWidth - gap * (efforts.size - 1)) / efforts.size
        val x by animateDpAsState((wide + gap) * at.coerceAtLeast(0), if (reduceMotion()) snap() else spring(0.85f, 500f), label = "plate")
        if (at >= 0) Box(Modifier.matchParentSize()) {
            Box(
                Modifier.offset(x = x).width(wide).fillMaxHeight()
                    .shadow(4.dp, shape, ambientColor = Color.Black.copy(alpha = 0.12f), spotColor = Color.Black.copy(alpha = 0.12f))
                    .background(c.raised, shape).border(0.75.dp, c.text.copy(alpha = 0.1f), shape),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(gap)) {
            efforts.forEachIndexed { i, e ->
                val on = i == at
                Column(
                    Modifier.weight(1f).clip(shape).clickable(role = Role.Tab) { if (!on) onPick(e) }
                        .semantics(mergeDescendants = true) { selected = on; contentDescription = "Effort ${effortLabel(e)}" }
                        .padding(vertical = 9.dp).testTag("effort-$e"),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.Bottom) {
                        for (bar in efforts.indices) Box(
                            Modifier.size(3.dp, (4 + bar * 2).dp).clip(RoundedCornerShape(1.dp))
                                .background(if (bar <= i) (if (on) c.text else c.muted.copy(alpha = 0.8f)) else c.muted.copy(alpha = 0.22f)),
                        )
                    }
                    EffortWords(
                        effortLabel(e), TrekType.inter(if (efforts.size > 4) 11.5f else 13f, if (on) FontWeight.SemiBold else FontWeight.Medium),
                        if (on) c.text else c.muted,
                    )
                }
            }
        }
    }
}

/** An effort's name under its bars, drawn smaller where large text would cut it. */
@Composable
private fun EffortWords(words: String, style: TextStyle, color: Color) = BoxWithConstraints(Modifier.clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
    val wide = rememberTextMeasurer().measure(words, style, softWrap = false, maxLines = 1).size.width
    val k = (constraints.maxWidth / wide.coerceAtLeast(1).toFloat()).coerceIn(0.5f, 1f)
    Text(words, style = style.copy(fontSize = style.fontSize * k), color = color, maxLines = 1, softWrap = false)
}
