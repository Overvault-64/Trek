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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.ArtStyle
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** The page is behind a sheet. */
val LocalCovered = staticCompositionLocalOf { false }

/** The height of a bar's row of buttons, under the status bar. */
val BarHeight = 54.dp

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
    titleColor: Color = Trek.colors.text,
    /** The small title at the bar's start: its buttons leave no room for it in the middle. */
    titleAtStart: Boolean = false,
    /** A title of the page's own between the buttons, always shown (the thread's, with its subtitle). */
    middle: (@Composable () -> Unit)? = null,
    /** Room over the bar where no status bar makes it: a sheet's. */
    above: Dp = 0.dp,
) {
    val over = art != null && artStyle(art) == ArtStyle.FULL
    val c = Trek.colors
    val shown by animateFloatAsState(if (under) 1f else 0f, tween(180), label = "ground")
    Column(Modifier.align(Alignment.TopCenter).fillMaxWidth()) {
        // [below] keeps the ground going under whatever rides just beneath the bar (the context pill).
        val fill = if (!bar) ground else if (c.dark) c.text.copy(alpha = 0.055f).compositeOver(ground).copy(alpha = 0.96f) else c.raised.copy(alpha = 0.96f)
        Box(Modifier.fillMaxWidth().graphicsLayer { alpha = shown }.background(fill)) {
            if (art != null) ArtBackdrop(art, fullOnly = true, modifier = Modifier.matchParentSize())
            Spacer(Modifier.statusBarsPadding().padding(top = above).height(BarHeight + below))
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
            modifier = Modifier.align(Alignment.TopCenter).fillMaxWidth().statusBarsPadding().padding(top = above).height(BarHeight).padding(horizontal = 16.dp),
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
    Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().statusBarsPadding().padding(top = above).height(BarHeight)) {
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
            contentPadding = aboveBars(top + BarHeight + 4.dp, bottom + BottomFadeLift + BottomFadeHeight),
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
