package dev.trek.mobile.ui

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Shown
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.net.URLDecoder
import java.net.URLEncoder
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.roundToInt
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filterNot
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.withContext

/** The place `route`, about `args` in order (a computer, a bot), as one string. */
fun place(route: String, vararg args: String): Screen.Place =
    Screen.Place(route, args.takeIf { it.isNotEmpty() }?.joinToString("&") { URLEncoder.encode(it, "UTF-8") })

/** What a place is about, by position; null when it wasn't said. */
fun Screen.Place.arg(i: Int): String? = arg?.split("&")?.getOrNull(i)?.let { URLDecoder.decode(it, "UTF-8") }

/** The pages open in one tab, the last on top. The tab bar stays under them, as on the iPhone. */
@Stable
class TabPages(initial: List<Screen.Place> = emptyList()) {
    var stack by mutableStateOf(initial)
        private set

    fun push(p: Screen.Place) { if (stack.lastOrNull() != p) stack = stack + p }
    fun pop() { stack = stack.dropLast(1) }
    /** Takes `page` off with what's over it, and the page it was opened from too when that's a `through`. */
    fun close(page: Screen.Place, through: String?) { stack = stack.closing(page, through) }
    fun clear() { stack = emptyList() }

    companion object {
        val Saver = Saver<TabPages, List<String>>(
            save = { p -> p.stack.map(::pageKey) },
            restore = { l -> TabPages(l.map { k -> k.split('/', limit = 2).let { Screen.Place(it[0], it.getOrNull(1)) } }) },
        )
    }
}

/** The pages left when `page` closes; all of them when it has gone already. */
internal fun <S : Screen> List<S>.closing(page: Screen.Place, through: String?): List<S> {
    val i = lastIndexOf<Screen>(page)
    if (i < 0) return this
    return take(if (through != null && (getOrNull(i - 1) as? Screen.Place)?.route == through) i - 1 else i)
}

private fun pageKey(p: Screen.Place) = p.route + (p.arg?.let { "/$it" } ?: "")

/** `root`, with the pages opened from it sliding in over it, and Back taking them off again while `inFront`. */
@Composable
fun PlaceStack(model: AppModel, places: TabPages, nav: Nav, inFront: Boolean, root: @Composable () -> Unit) {
    val top = places.stack.lastOrNull()
    val shown = remember { SeekableTransitionState(places.stack) }
    LaunchedEffect(places.stack) { shown.animateTo(places.stack) }
    PredictiveBackHandler(enabled = inFront && top != null) { events ->
        val under = places.stack.dropLast(1)
        try {
            events.collect { shown.seekTo(it.progress, targetState = under) }
            places.pop()
        } catch (e: CancellationException) {
            withContext(NonCancellable) { shown.animateTo(places.stack) }
            throw e
        }
    }
    val states = rememberSaveableStateHolder()
    // A page that was closed starts afresh when it's opened again.
    var before by remember { mutableStateOf(places.stack) }
    LaunchedEffect(places.stack) {
        before.filter { it !in places.stack }.forEach { states.removeState(pageKey(it)) }
        before = places.stack
    }
    val still = reduceMotion()
    val transition = rememberTransition(shown, label = "places")
    transition.AnimatedContent(
        transitionSpec = {
            when {
                still -> fadeIn(tween(160)) togetherWith fadeOut(tween(120))
                targetState.size >= initialState.size -> (slideInHorizontally(tween(320)) { it }) togetherWith
                    (slideOutHorizontally(tween(320)) { -it / 4 } + fadeOut(tween(320)))
                else -> (slideInHorizontally(tween(320)) { -it / 4 } + fadeIn(tween(320))).togetherWith(slideOutHorizontally(tween(320)) { it })
                    .apply { targetContentZIndex = -1f }
            }
        },
        contentKey = { it.lastOrNull()?.let(::pageKey) ?: "" },
    ) { stack ->
        val page = stack.lastOrNull()
        val arriving = stack == transition.targetState
        Box(Modifier.fillMaxSize().then(if (arriving) Modifier else Modifier.pointerInput(Unit) {
            awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
        })) {
            states.SaveableStateProvider(page?.let(::pageKey) ?: "") { if (page == null) root() else PlaceBody(model, page, nav) }
        }
    }
}

/**
 * The toast over everything: in from the top, and back up the way it came by itself or flicked.
 * While a finger is on it, it stays. What went wrong is felt as well as shown. [from]: a sheet's
 * own, drawn over the sheet (a window of its own, which covers the app's).
 */
@Composable
fun BoxScope.ShownToasts(model: AppModel, from: kotlinx.coroutines.flow.Flow<Shown> = model.shown) {
    var toast by remember { mutableStateOf<Shown?>(null) }
    var up by remember { mutableStateOf(false) }
    var held by remember { mutableStateOf(false) }
    var drag by remember { mutableFloatStateOf(0f) }
    val view = LocalView.current
    LaunchedEffect(Unit) {
        // What's only spoken leaves the toast that's up alone.
        from.onEach { if (it.spoken) view.announceForAccessibility(it.text) }.filterNot { it.spoken }.collectLatest {
            toast = it
            drag = 0f
            up = true
            if (it.error) Haptics.reject(view)
            var left = if (it.error) 5_000L else 3_000L
            while (up && left > 0) {
                delay(100)
                // Let go of, it stays a moment longer.
                left = if (held) 2_000L else left - 100
            }
            up = false
            delay(260)
        }
    }
    val still = reduceMotion()
    AnimatedVisibility(
        up, Modifier.align(Alignment.TopCenter),
        enter = if (still) fadeIn(tween(160)) else slideInVertically(tween(300)) { -it } + fadeIn(tween(200)),
        exit = if (still) fadeOut(tween(120)) else slideOutVertically(tween(240)) { -it } + fadeOut(tween(200)),
    ) {
        val c = Trek.colors
        val t = toast ?: return@AnimatedVisibility
        Row(
            Modifier.statusBarsPadding().padding(top = BarHeight + 4.dp, start = 24.dp, end = 24.dp)
                .offset { IntOffset(0, drag.roundToInt()) }
                .draggable(
                    rememberDraggableState { d -> drag += if (drag + d > 0) d * 0.35f else d }, Orientation.Vertical,
                    onDragStarted = { held = true },
                    onDragStopped = { v -> held = false; if (drag < -28 || v < -500) up = false else drag = 0f },
                )
                .glass(RoundedCornerShape(22.dp)).padding(horizontal = 16.dp, vertical = 11.dp)
                .semantics { liveRegion = LiveRegionMode.Polite }.testTag("shown"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(
                painterResource(if (t.error) R.drawable.lucide_circle_alert else R.drawable.lucide_circle_check), null,
                tint = if (t.error) c.failed else c.done, modifier = Modifier.size(18.dp),
            )
            Text(t.text, style = TrekType.inter(15f, FontWeight.Medium), color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}
