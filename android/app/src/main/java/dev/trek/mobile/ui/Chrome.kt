package dev.trek.mobile.ui

import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarVisuals
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.trek.mobile.model.ArtStyle
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.StatusLook
import dev.trek.mobile.model.HostThread
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.MachineNames
import dev.trek.mobile.model.Toast
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import androidx.compose.runtime.State
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.FirstBaseline
import dev.trek.mobile.ui.theme.Inter
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.secondaryLabel
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.withTimeoutOrNull

/** The page is behind a sheet. */
val LocalCovered = staticCompositionLocalOf { false }

/** The height of a bar's row of buttons, under the status bar. */
val BarHeight = 54.dp

/** How far the floating tab bar reaches up from the bottom edge, past the navigation bar. */
val TabBarRoom = 62.dp + 12.dp

/**
 * The ground behind a screen's top bar: clear while the content sits below it; solid, with a
 * short fade under it, once the content scrolls beneath; and the small title once the large one
 * has gone (Trek on iPhone's ScreenChrome).
 */
@Composable
fun BoxScope.TopGround(
    under: Boolean,
    title: String?,
    showTitle: Boolean,
    leading: @Composable RowScope.() -> Unit = {},
    trailing: @Composable RowScope.() -> Unit = {},
    below: Dp = 0.dp,
    /** The page's own ground, where it isn't the window's. */
    ground: Color = Trek.colors.window,
    /** The page's art, which goes on under the bar where it's edge to edge. */
    art: ArtSurface? = null,
    /** Once the page scrolls: a bar of its own colour closed off by a line, not a ground that fades. */
    bar: Boolean = false,
    /** A title of the page's own between the buttons, always shown (the thread's), and the line under it. */
    middleTitle: String? = null,
    middleSubtitle: String? = null,
    titleColor: Color = Trek.colors.text,
    /** The small title at the bar's start: its buttons leave no room for it in the middle. */
    titleAtStart: Boolean = false,
    /** A title of the page's own between the buttons, always shown (the thread's, with its subtitle). */
    middle: (@Composable () -> Unit)? = null,
) {
    val over = art != null && artStyle(art) == ArtStyle.FULL
    val c = Trek.colors
    val shown by animateFloatAsState(if (under) 1f else 0f, tween(180), label = "ground")
    Column(Modifier.align(Alignment.TopCenter).fillMaxWidth()) {
        // [below] keeps the ground going under whatever rides just beneath the bar (the context pill).
        val fill = if (!bar) ground else if (c.dark) c.text.copy(alpha = 0.055f).compositeOver(ground).copy(alpha = 0.96f) else c.raised.copy(alpha = 0.96f)
        Box(Modifier.fillMaxWidth().graphicsLayer { alpha = shown }.background(fill)) {
            if (art != null) ArtBackdrop(art, fullOnly = true, modifier = Modifier.matchParentSize())
            Spacer(Modifier.statusBarsPadding().height(BarHeight + below))
        }
        if (bar) Box(Modifier.fillMaxWidth().height(0.5.dp).graphicsLayer { alpha = shown }.background(c.text.copy(alpha = 0.12f)))
        else if (!over) Box(
            Modifier.fillMaxWidth().height(18.dp).graphicsLayer { alpha = shown }
                .background(Brush.verticalGradient(listOf(ground, ground.copy(alpha = 0f)))),
        )
    }
    if (middle != null) {
        // A title between the bar's buttons, as iOS sets an inline one: centred on the screen
        // while it fits there, else in the room the buttons leave, cut short at its end.
        Layout(
            content = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically, content = leading)
                Box(contentAlignment = Alignment.Center) { middle() }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically, content = trailing)
            },
            modifier = Modifier.align(Alignment.TopCenter).fillMaxWidth().statusBarsPadding().height(BarHeight).padding(horizontal = 16.dp),
        ) { parts, box ->
            val w = box.maxWidth
            val h = box.maxHeight
            val loose = Constraints(maxWidth = w, maxHeight = h)
            val lead = parts[0].measure(loose)
            val trail = parts[2].measure(loose)
            val gap = 10.dp.roundToPx()
            val left = if (lead.width > 0) lead.width + gap else 0
            val right = if (trail.width > 0) trail.width + gap else 0
            val mid = parts[1].measure(Constraints(maxWidth = (w - left - right).coerceAtLeast(0), maxHeight = h))
            val x = ((w - mid.width) / 2).coerceIn(left, (w - right - mid.width).coerceAtLeast(left))
            layout(w, h) {
                // Mirrored in right-to-left languages, as the bar's other screens are.
                lead.placeRelative(0, (h - lead.height) / 2)
                mid.placeRelative(x, (h - mid.height) / 2)
                trail.placeRelative(w - trail.width, (h - trail.height) / 2)
            }
        }
        return
    }
    if (middleTitle != null) {
        // A title between the bar's buttons, as iOS sets an inline one with a subtitle: centred on
        // the bar while it fits there, else from the start of the room the buttons leave (beside
        // Back), cut short at its end.
        val centred = remember { mutableStateOf(true) }
        Layout(
            content = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically, content = leading)
                TitleLines(middleTitle, middleSubtitle, centred)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically, content = trailing)
            },
            modifier = Modifier.align(Alignment.TopCenter).fillMaxWidth().statusBarsPadding().height(BarHeight).padding(horizontal = 16.dp),
        ) { parts, box ->
            val w = box.maxWidth
            val h = box.maxHeight
            val loose = Constraints(maxWidth = w, maxHeight = h)
            val lead = parts[0].measure(loose)
            val trail = parts[2].measure(loose)
            val gap = 12.dp.roundToPx()
            val left = if (lead.width > 0) lead.width + gap else 0
            val right = if (trail.width > 0) trail.width + gap else 0
            val mid = parts[1].measure(Constraints(maxWidth = (w - left - right).coerceAtLeast(0), maxHeight = h))
            val middle = (w - mid.width) / 2
            val fits = middle >= left && middle + mid.width <= w - right
            centred.value = fits
            layout(w, h) {
                // Mirrored in right-to-left languages, as the bar's other screens are.
                lead.placeRelative(0, (h - lead.height) / 2)
                mid.placeRelative(if (fits) middle else left, 0)
                trail.placeRelative(w - trail.width, (h - trail.height) / 2)
            }
        }
        return
    }
    Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().statusBarsPadding().height(BarHeight)) {
        Row(
            Modifier.align(Alignment.CenterStart).padding(start = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically, content = leading,
        )
        if (title != null) {
            AnimatedVisibility(
                showTitle, if (titleAtStart) Modifier.align(Alignment.CenterStart).padding(start = 16.dp) else Modifier.align(Alignment.Center).padding(horizontal = 110.dp),
                enter = fadeIn(tween(150)), exit = fadeOut(tween(150)),
            ) {
                Text(
                    title, style = TrekType.headline, color = titleColor, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() },
                )
            }
        }
        Row(
            Modifier.align(Alignment.CenterEnd).padding(end = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(11.dp), verticalAlignment = Alignment.CenterVertically, content = trailing,
        )
    }
}

/**
 * A bar's title and the line under it, as UIKit sets an inline title with a subtitle: the title in
 * the look's face (Trek on iPhone's `TrekFont.styleBars`) and the system's ink; the line under it in
 * the system's face at 12 points and its secondary grey, whatever the look (Console's isn't
 * monospaced). Both lines centred while [centred], else from the start; the pair sits on the
 * buttons' middle, the title's caps and the line's baseline 0.5dp below it either way.
 */
@Composable
private fun TitleLines(title: String, subtitle: String?, centred: State<Boolean>) {
    val c = Trek.colors
    val titleStyle = TrekType.headline
    val subStyle = TrekType.caption.copy(fontFamily = Inter, fontWeight = FontWeight.Normal, fontSize = TrekType.fit(12f), lineHeight = TrekType.fit(12f) * 1.21f)
    Layout(
        content = {
            Text(title, style = titleStyle, color = c.label, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (subtitle != null) Text(subtitle, style = subStyle, color = c.secondaryLabel, maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        modifier = Modifier.semantics(mergeDescendants = true) { heading() },
    ) { lines, box ->
        val placed = lines.map { it.measure(box.copy(minWidth = 0, minHeight = 0)) }
        val w = placed.maxOf { it.width }
        val h = box.maxHeight
        // The title's cap height, and from its baseline to the line's (the iPhone's 15.6 at 12 points).
        val cap = 0.727f * titleStyle.fontSize.toPx()
        val baselines = if (placed.size == 1) listOf(h / 2f + cap / 2) else {
            val step = 1.3f * subStyle.fontSize.toPx()
            val top = h / 2f + 0.5.dp.toPx() - (cap + step) / 2
            listOf(top + cap, top + cap + step)
        }
        layout(w, h) {
            placed.forEachIndexed { i, line ->
                val base = line[FirstBaseline].takeIf { it != AlignmentLine.Unspecified } ?: line.height
                line.placeRelative(if (centred.value) (w - line.width) / 2 else 0, (baselines[i] - base).roundToInt())
            }
        }
    }
}

/**
 * A screen pushed over the tabs, as a NavigationStack page on the iPhone: a back button, the
 * large title as the list's first row (small in the bar once it scrolls away), and the list.
 */
@Composable
fun PushedScreen(
    title: String,
    onBack: () -> Unit,
    largeTitle: Boolean = true,
    trailing: @Composable RowScope.() -> Unit = {},
    state: LazyListState = rememberLazyListState(),
    content: LazyListScope.() -> Unit,
) {
    val c = Trek.colors
    val density = LocalDensity.current
    val under by remember { derivedStateOf { state.canScrollBackward } }
    val small by remember {
        derivedStateOf { !largeTitle || state.firstVisibleItemIndex > 0 || state.firstVisibleItemScrollOffset > with(density) { 36.dp.toPx() } }
    }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Box(Modifier.fillMaxSize().background(c.window)) {
        LazyColumn(
            Modifier.fillMaxSize(), state = state,
            // The tab bar and New thread stay up under a page in a tab.
            contentPadding = PaddingValues(top = top + BarHeight + 4.dp, bottom = bottom + TabBarRoom + NewThreadRoom + BottomFadeLift + BottomFadeHeight),
        ) {
            if (largeTitle) item(key = "title") { LargeTitle(title) }
            content()
        }
        TopGround(
            under = under, title = title, showTitle = small,
            leading = { GlassCircle(R.drawable.ic_chevron_left, "Back", onBack, Modifier.testTag("back")) },
            trailing = trailing,
        )
    }
}

/** A screen's large title, as the first thing in its list. */
@Composable
fun LargeTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text, style = TrekType.largeTitle, color = Trek.colors.text,
        modifier = modifier.padding(start = 20.dp, end = 16.dp, bottom = 6.dp).semantics { heading() },
    )
}

/** The trail picture across the top of a screen, fading into the ground (Welcome). */
@Composable
fun Backdrop(height: Dp, modifier: Modifier = Modifier) {
    Image(
        painterResource(if (Trek.colors.dark) R.drawable.backdrop_dark else R.drawable.backdrop), null, contentScale = ContentScale.Crop,
        modifier = modifier.fillMaxWidth().height(height).fadingDown(),
    )
}

/** How tall the fade above the bars is, and the solid ground it ends on above their top edge. */
val BottomFadeHeight = 32.dp
val BottomFadeLift = 10.dp

/**
 * Rows fade out above the "New thread" pill and the tab bar, as on the iPhone (`BottomBarsFade`):
 * a fade eased most of the way to solid by its middle, then solid ground from [BottomFadeLift]
 * above the bars' top edge ([height] over the gesture bar) down to the screen's foot, so nothing
 * reads between the pill and the tab bar.
 */
@Composable
fun BoxScope.BottomFade(height: Dp, ground: Color = Trek.colors.window) {
    val nav = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val total = nav + height + BottomFadeLift + BottomFadeHeight
    val f = BottomFadeHeight / total
    Box(
        Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(total)
            .background(Brush.verticalGradient(0f to ground.copy(alpha = 0f), 0.55f * f to ground.copy(alpha = 0.75f), f to ground, 1f to ground)),
    )
}

/** Set at [points], whatever the text size: a tab bar's words don't grow on the iPhone. */
@Composable
private fun TextStyle.fixedAt(points: Float): TextStyle = with(LocalDensity.current) { copy(fontSize = points.dp.toSp(), lineHeight = (points * 1.21f).dp.toSp()) }

/** A tab's symbol, in the iPhone's points. */
private const val TabSymbol = 22.5f

/** Each tab with the iPhone's symbol, filled as iOS fills it in the tab bar, and its drawing's factor. */
enum class Tab(val label: String, val icon: Int, val factor: Float = 1.2f) {
    Threads("Threads", R.drawable.ic_bubble_left_and_text_bubble_right_fill, 1.45f),
    Basecamp("Basecamp", R.drawable.ic_mountain_2_fill, 1.77f),
    Notes("Notes", R.drawable.ic_note_text),
    Settings("Settings", R.drawable.ic_gearshape_fill),
    Search("Search", R.drawable.ic_magnifyingglass),
}

/**
 * The floating glass tab bar of Trek on iPhone: every tab in the system's label colour, the chosen one on a soft
 * pill, and a red count on Threads for what waits on the user.
 */
@Composable
fun BoxScope.TabBar(tab: Tab, needsYou: Int, onTab: (Tab) -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    Row(
        Modifier.align(Alignment.BottomCenter).fillMaxWidth()
            .padding(WindowInsets.navigationBars.asPaddingValues())
            .padding(start = 20.dp, end = 20.dp, bottom = 12.dp)
            .height(62.dp)
            .glass(CircleShape).padding(horizontal = 12.dp, vertical = 4.dp)
            // The chosen one's pill is wider than its share of the bar, as on the iPhone, and stops
            // short of the bar's ends. The bar draws it, behind every tab: it reaches under its neighbours.
            .drawBehind {
                val each = size.width / Tab.entries.size
                // The longest name's is wider yet.
                val beside = if (tab == Tab.Basecamp) 12.5.dp else 7.dp
                val left = (if (tab == Tab.entries.first()) 8.dp else beside).toPx()
                val right = (if (tab == Tab.entries.last()) 8.dp else beside).toPx()
                val at = if (layoutDirection == LayoutDirection.Rtl) Tab.entries.lastIndex - tab.ordinal else tab.ordinal
                drawRoundRect(
                    if (c.dark) c.window.copy(alpha = 0.85f) else c.text.copy(alpha = 0.08f), Offset(each * at - left, 0f),
                    Size(each + left + right, size.height), CornerRadius(size.height / 2),
                )
            }
            .testTag("tab-bar"),
    ) {
        Tab.entries.forEach { t ->
            val source = remember { MutableInteractionSource() }
            val chosen = t == tab
            Box(
                Modifier.weight(1f).fillMaxHeight()
                    .pressable(source, small = true)
                    .clickable(source, indication = null, role = Role.Tab) {
                        if (!chosen) Haptics.tick(view)
                        onTab(t)
                    }
                    .semantics {
                        selected = chosen
                        contentDescription = if (t == Tab.Threads && needsYou > 0) "${t.label}, $needsYou need you" else t.label
                    }
                    .testTag("tab-${t.name}"),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    // One height for every tab, so the labels line up: the wide drawings spill sideways.
                    Box(Modifier.height(26.dp), contentAlignment = Alignment.Center) {
                        Icon(painterResource(t.icon), null, tint = c.label, modifier = Modifier.requiredSize(sym(TabSymbol, t.factor)))
                        if (t == Tab.Threads && needsYou > 0) {
                            // The badge does grow, from its top left corner, and never shrinks.
                            val more = (TrekType.grown(12f) - 12f).coerceAtLeast(0f)
                            val high = 18.dp + (more * 1.3f).dp
                            Text(
                                if (needsYou > 99) "99+" else "$needsYou",
                                style = TrekType.inter(12f, FontWeight.Medium).fixedAt(12f + more * 0.9f), color = Color.White,
                                textAlign = TextAlign.Center,
                                // The tab's own description says the count: the badge isn't read twice.
                                modifier = Modifier.clearAndSetSemantics {}.align(Alignment.TopStart).offset(x = sym(TabSymbol, t.factor) - 3.dp, y = (-5).dp)
                                    .clip(CircleShape).background(Badge).height(high).widthIn(min = high).padding(horizontal = 5.dp).wrapContentHeight(),
                            )
                        }
                    }
                    Spacer(Modifier.height(2.dp))
                    Text(t.label, style = TrekType.inter(10f, if (chosen) FontWeight.SemiBold else FontWeight.Medium).copy(letterSpacing = 0.2.sp).fixedAt(10f * Trek.drawn.look.uiScale.toFloat()), color = c.label, maxLines = 1, modifier = Modifier.clearAndSetSemantics {})
                }
            }
        }
    }
}

/** The room the "New thread" pill takes above the tab bar. */
val NewThreadRoom = 50.dp + 7.dp

/**
 * The glass pill over the tab bar on every tab, as on the iPhone: start a new thread, a hand
 * with how many threads wait on the user (one opens it; more, a list to pick from), and how many
 * agents are at work, or which computer can't be reached: beacons for work the phone can no longer
 * see would claim more than it knows.
 */
@Composable
fun BoxScope.NewThreadPill(working: Int, waiting: List<HostThread>, away: Away?, onClick: () -> Unit, onOpen: (String) -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    var choosing by remember { mutableStateOf(false) }
    Row(
        Modifier.align(Alignment.BottomCenter)
            .padding(WindowInsets.navigationBars.asPaddingValues())
            .padding(start = 20.dp, end = 20.dp, bottom = TabBarRoom + 7.dp)
            .fillMaxWidth().height(50.dp)
            .glass(CircleShape)
            .testTag("new-thread-pill"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier.weight(1f).fillMaxHeight().pressable(source)
                .clickable(source, indication = null, role = Role.Button, onClick = onClick)
                .semantics(mergeDescendants = true) { contentDescription = "New thread" }
                .padding(start = 18.dp, end = 8.dp)
                .testTag("new-thread"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Icon(painterResource(R.drawable.ic_plus), null, tint = c.text, modifier = Modifier.size(sym(15f)))
            Text("New thread", style = TrekType.inter(17f, FontWeight.Medium), color = c.text, maxLines = 1)
        }
        if (waiting.isNotEmpty()) Box {
            Row(
                Modifier.fillMaxHeight().clip(CircleShape)
                    .clickable(role = Role.Button, onClickLabel = if (waiting.size == 1) "Opens it" else "Lists them") {
                        if (waiting.size == 1) onOpen(waiting.first().key) else choosing = true
                    }
                    .semantics(mergeDescendants = true) { contentDescription = "${waiting.size} waiting on you" }
                    .padding(horizontal = 8.dp)
                    .testTag("waiting"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(painterResource(R.drawable.ic_hand_raised_fill), null, tint = c.emberInk, modifier = Modifier.size(sym(TrekType.grown(13f))))
                Text("${waiting.size}", style = TrekType.inter(13f, FontWeight.SemiBold), color = c.emberInk, modifier = Modifier.clearAndSetSemantics {})
            }
            DropdownMenu(choosing, onDismissRequest = { choosing = false }, containerColor = c.raised) {
                Text(
                    "Waiting on you", style = TrekType.footnote, color = c.muted,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).semantics { heading() },
                )
                waiting.take(8).forEach { t ->
                    DropdownMenuItem(
                        text = {
                            Text(
                                "${t.thread.title} · ${StatusLook.of(t.thread)?.label ?: "Needs you"}",
                                style = TrekType.subheadline, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            )
                        },
                        onClick = { choosing = false; onOpen(t.key) },
                    )
                }
            }
        }
        if (away != null) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.widthIn(max = 170.dp).padding(start = 6.dp, end = 16.dp).semantics(mergeDescendants = true) {}.testTag("away"),
            ) {
                Symbol(if (away.notLetIn) R.drawable.ic_exclamationmark_bubble else R.drawable.ic_wifi_exclamationmark, 13f, c.caution)
                Text(away.words, style = TrekType.inter(13f, FontWeight.Medium), color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        } else if (working > 0) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.padding(start = 6.dp, end = 16.dp).semantics(mergeDescendants = true) { contentDescription = "$working working" },
            ) {
                Breathing(c.working, Modifier.size(6.dp))
                Text("$working working", style = TrekType.inter(13f, FontWeight.Medium), color = c.muted, modifier = Modifier.clearAndSetSemantics {})
            }
        } else Spacer(Modifier.width(10.dp))
    }
}

/** The computers that can't be reached, in the pill's words. */
data class Away(val words: String, val notLetIn: Boolean)

/** "Can't reach MacBook Pro", "Not let in yet" by one that answers, or how many are offline. */
fun awayWords(hosts: List<HostUi>): Away? {
    val away = hosts.filter { it.isAway }
    val one = away.singleOrNull()
    return when {
        away.isEmpty() -> null
        one == null -> Away("${away.size} machines offline", away.all { it.notLetIn })
        one.notLetIn -> Away("Not let in yet", true)
        else -> Away("Can't reach ${MachineNames.short(one.name)}", false)
    }
}

/** The system's badge red, as on the iPhone's tab bar. */
private val Badge = Color(0xFFFF3B30)

/**
 * Trek's toast: glass, under the bar at the top, an icon in the done or failed colour and a line
 * or two of words.
 */
@Composable
fun BoxScope.Toasts(host: SnackbarHostState) {
    SnackbarHost(
        host,
        Modifier.align(Alignment.TopCenter).padding(WindowInsets.statusBars.asPaddingValues()).padding(top = BarHeight + 4.dp, start = 24.dp, end = 24.dp),
    ) { data ->
        Row(
            Modifier.fillMaxWidth().glass(RoundedCornerShape(22.dp)).padding(horizontal = 16.dp, vertical = 11.dp).testTag("toast"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val failed = (data.visuals as? ToastVisuals)?.toast?.isError ?: true
            Icon(
                painterResource(if (failed) R.drawable.ic_exclamationmark_circle_fill else R.drawable.ic_checkmark_circle_fill), null,
                tint = if (failed) Trek.colors.failed else Trek.colors.done, modifier = Modifier.size(sym(15f)),
            )
            Text(data.visuals.message, style = TrekType.inter(15f, FontWeight.Medium), color = Trek.colors.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

private class ToastVisuals(val toast: Toast) : SnackbarVisuals {
    override val message get() = toast.text
    override val actionLabel: String? = null
    override val withDismissAction = false
    override val duration = SnackbarDuration.Indefinite
}

/** Shows each notice for its time; a newer one takes the older one's place at once. */
@Composable
fun CollectToasts(notices: Flow<Toast>, host: SnackbarHostState) {
    // Each toast reaches one screen: the sheet over this one, not the page behind it.
    if (LocalCovered.current) return
    val view = LocalView.current
    LaunchedEffect(notices) {
        notices.collectLatest { t ->
            if (t.isError) Haptics.reject(view)
            withTimeoutOrNull(t.ms) { host.showSnackbar(ToastVisuals(t)) }
        }
    }
}

/**
 * The few haptics Trek on iPhone plays, in Android's own: a tick for a choice, a confirm for an
 * answer that went, a reject for one that didn't. Android leaves them out when the user turned
 * touch feedback off.
 */
object Haptics {
    fun tick(view: View) {
        view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
    }

    fun confirm(view: View) {
        view.performHapticFeedback(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY)
    }

    fun reject(view: View) {
        view.performHapticFeedback(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) HapticFeedbackConstants.REJECT else HapticFeedbackConstants.LONG_PRESS)
    }
}
