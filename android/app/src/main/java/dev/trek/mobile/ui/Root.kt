package dev.trek.mobile.ui

import androidx.activity.compose.BackHandler
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.LaunchedEffect
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ThreadGroups
import dev.trek.mobile.model.ThreadSections

/**
 * The app's screens: a stack over the five tabs, as on the iPhone. A screen that isn't one of
 * these is a [Place], named in Places.kt, so a new screen needs no change here.
 */
sealed interface Screen {
    data object Home : Screen
    data object Scan : Screen
    data object EnterCode : Screen
    data object NewThread : Screen
    data class Thread(val key: String) : Screen
    data class Note(val hostId: String, val noteId: String) : Screen
    /** A screen pushed by name ([Places]), with an optional argument (an id). */
    data class Place(val route: String, val arg: String? = null) : Screen
}

/** What a screen can do to move around. Every screen gets one; none needs Root for it. */
interface Nav {
    fun push(screen: Screen)
    fun pop()
    fun openThread(key: String) = push(Screen.Thread(key))
    fun newThread() = push(Screen.NewThread)
    fun place(route: String, arg: String? = null) = push(Screen.Place(route, arg))
    /** Switches tab and goes back to it (as from a result that belongs to another tab). */
    fun tab(to: Tab)
}

/** The app. [startTab] and [start] open it somewhere other than the list (the screen pictures). */
@Composable
fun TrekRoot(model: AppModel, startTab: Tab = Tab.Threads, start: List<Screen> = emptyList()) {
    val ui by model.ui.collectAsStateWithLifecycle()
    var stack by rememberSaveable(stateSaver = ScreenStackSaver) { mutableStateOf(listOf<Screen>(Screen.Home) + start) }
    // Each screen and tab keeps its own state (folded sections, scroll) while another is up.
    val screenStates = rememberSaveableStateHolder()
    val tabStates = rememberSaveableStateHolder()
    // A screen that leaves the stack leaves its state too: opened again, it starts afresh.
    fun leave(gone: List<Screen>) = gone.filter { it !in stack }.forEach { screenStates.removeState(screenKey(it)) }
    fun go(next: List<Screen>) {
        val before = stack
        stack = next
        leave(before)
    }
    // A second tap on the way out mustn't open the same screen twice.
    fun push(s: Screen) { if (stack.last() != s) stack = stack + s }
    fun pop() { if (stack.size > 1) go(stack.dropLast(1)) }
    fun home() { go(listOf(Screen.Home)) }

    var tab by rememberSaveable { mutableStateOf(startTab) }
    val nav = remember {
        object : Nav {
            override fun push(screen: Screen) = push(screen)
            override fun pop() = pop()
            override fun tab(to: Tab) { home(); tab = to }
        }
    }

    // Screens slide, and Android's predictive back drags the screen under into view while the
    // finger moves: let go past the line and the top one goes, or back out and it stays.
    val screens = remember { SeekableTransitionState(stack.last()) }
    LaunchedEffect(stack.last()) { screens.animateTo(stack.last()) }
    PredictiveBackHandler(enabled = stack.size > 1) { events ->
        // `enabled` lands a frame late: a second Back right after a pop finds nothing under.
        val under = stack.getOrNull(stack.size - 2) ?: return@PredictiveBackHandler events.collect {}
        try {
            events.collect { screens.seekTo(it.progress, targetState = under) }
            pop()
        } catch (e: CancellationException) {
            // The gesture was backed out of: this coroutine is cancelled, so settle back unbound.
            withContext(NonCancellable) { screens.animateTo(stack.last()) }
            throw e
        }
    }
    // Back from Settings goes to Threads, then leaves the app, as Android's tabbed apps do.
    val welcome = ui.loaded && ui.hosts.isEmpty()
    BackHandler(enabled = stack.size == 1 && tab != Tab.Threads && !welcome) { tab = Tab.Threads }

    @Composable
    fun ScreenBody(screen: Screen) = when (screen) {
        is Screen.Thread -> ThreadScreen(model, screen.key, onBack = ::pop)
        is Screen.Note -> NoteScreen(model, screen.hostId, screen.noteId, onBack = ::pop)
        is Screen.Place -> PlaceBody(model, screen, nav)
        Screen.Home -> if (welcome) {
            WelcomeScreen(onScan = { push(Screen.Scan) }, onType = { push(Screen.EnterCode) }, onDemo = { model.startDemo(); tab = Tab.Threads })
        } else {
            val listed = remember(ui.threads) { ThreadSections.listed(ui.threads) }
            val waiting = remember(listed) { ThreadGroups.waitingOnYou(listed) }
            val needsYou = waiting.size
            val working = remember(listed) { ThreadGroups.workingCount(listed) }
            Box(Modifier.fillMaxSize()) {
                tabStates.SaveableStateProvider(tab.name) {
                    when (tab) {
                        Tab.Threads -> HomeScreen(
                            ui, model, onOpen = { push(Screen.Thread(it)) }, onNewThread = { push(Screen.NewThread) },
                            onPairAgain = { push(Screen.Scan) },
                        )
                        Tab.Basecamp -> BasecampScreen(model, onOpen = { push(Screen.Thread(it)) }, onNewThread = { push(Screen.NewThread) }, nav = nav)
                        Tab.Notes -> NotesScreen(model, onOpen = { h, n -> push(Screen.Note(h, n)) })
                        Tab.Search -> SearchScreen(model, onOpen = { push(Screen.Thread(it)) })
                        Tab.Settings -> SettingsScreen(ui, model, onScan = { push(Screen.Scan) }, onType = { push(Screen.EnterCode) }, nav = nav)
                    }
                }
                BottomFade(TabBarRoom + NewThreadRoom)
                TabBar(tab, needsYou, onTab = { tab = it })
                NewThreadPill(working, waiting, awayWords(ui.hosts), onClick = { push(Screen.NewThread) }, onOpen = { push(Screen.Thread(it)) })
            }
        }
        Screen.Scan -> ScanScreen(
            onLink = { model.offer(it); pop() },
            onBack = ::pop,
            onType = { pop(); push(Screen.EnterCode) },
        )
        Screen.EnterCode -> EnterCodeScreen(model, onBack = ::pop)
        // Started: the thread takes the new-thread screen's place, if that's still on top (closed
        // meanwhile, the thread is just in the list).
        Screen.NewThread -> NewThreadScreen(model, onBack = ::pop, onStarted = { if (stack.last() == Screen.NewThread) go(stack.dropLast(1) + Screen.Thread(it)) })
    }

    val still = reduceMotion()
    val screenTransition = rememberTransition(screens, label = "screen")
    screenTransition.AnimatedContent(
        transitionSpec = {
            // Deeper in the stack slides in from the right; a screen that left the stack slides back.
            val inward = if (initialState !in stack) -1 else stack.indexOf(targetState) - stack.indexOf(initialState)
            when {
                still || inward == 0 -> fadeIn(tween(160)) togetherWith fadeOut(tween(120))
                // A screen opens from the right over the one it came from, as on the iPhone.
                inward > 0 -> (slideInHorizontally(tween(320)) { it } + fadeIn(tween(200))) togetherWith
                    (slideOutHorizontally(tween(320)) { -it / 4 } + fadeOut(tween(320)))
                else -> (slideInHorizontally(tween(320)) { -it / 4 } + fadeIn(tween(320))) togetherWith
                    (slideOutHorizontally(tween(320)) { it } + fadeOut(tween(240)))
            }
        },
    ) { screen ->
        // While screens slide, only the one arriving takes touches: a tap meant for the one
        // leaving (a second tap on a row, an Allow under the finger) goes nowhere.
        val arriving = screen == screenTransition.targetState
        Box(Modifier.fillMaxSize().then(if (arriving) Modifier else Modifier.pointerInput(Unit) {
            awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
        })) {
            screenStates.SaveableStateProvider(screenKey(screen)) { ScreenBody(screen) }
        }
    }
    PairingDialogs(model, ui.pairing, onPaired = { home(); tab = Tab.Threads })
}

/** A screen's name for its saved state. */
private fun screenKey(s: Screen) = when (s) {
    is Screen.Thread -> "Thread:" + s.key
    is Screen.Note -> "Note:" + s.hostId + "/" + s.noteId
    is Screen.Place -> "Place:" + s.route + (s.arg?.let { "/$it" } ?: "")
    else -> s.javaClass.simpleName
}

/** How deep a screen sits: the tabs at the bottom, everything else one step in. */
private val ScreenStackSaver = androidx.compose.runtime.saveable.Saver<List<Screen>, List<String>>(
    save = { list -> list.map(::screenKey) },
    restore = { names ->
        names.mapNotNull {
            when (it) {
                "Home" -> Screen.Home
                "Scan" -> Screen.Scan
                "EnterCode" -> Screen.EnterCode
                "NewThread" -> Screen.NewThread
                else -> when {
                    it.startsWith("Thread:") -> Screen.Thread(it.removePrefix("Thread:"))
                    it.startsWith("Place:") -> it.removePrefix("Place:").split('/', limit = 2).let { p -> Screen.Place(p[0], p.getOrNull(1)) }
                    it.startsWith("Note:") -> it.removePrefix("Note:").split('/', limit = 2).takeIf { p -> p.size == 2 }?.let { (h, n) -> Screen.Note(h, n) }
                    else -> null
                }
            }
        }.ifEmpty { listOf(Screen.Home) }
    },
)
