package dev.trek.mobile.ui

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel

/** The app's screens. A plain stack: a phone remote doesn't need more navigation than this. */
sealed interface Screen {
    data object Home : Screen
    data object Scan : Screen
    data object EnterCode : Screen
    data object Settings : Screen
    data class Thread(val key: String) : Screen
}

@Composable
fun TrekRoot(model: AppModel) {
    val ui by model.ui.collectAsStateWithLifecycle()
    var stack by rememberSaveable(stateSaver = ScreenStackSaver) { mutableStateOf(listOf<Screen>(Screen.Home)) }
    fun push(s: Screen) { stack = stack + s }
    fun pop() { if (stack.size > 1) stack = stack.dropLast(1) }
    fun home() { stack = listOf(Screen.Home) }

    BackHandler(enabled = stack.size > 1) { pop() }

    when (val top = stack.last()) {
        is Screen.Thread -> ThreadScreen(model, top.key, onBack = ::pop)
        Screen.Home -> if (ui.loaded && ui.hosts.isEmpty()) {
            WelcomeScreen(onScan = { push(Screen.Scan) }, onType = { push(Screen.EnterCode) })
        } else {
            HomeScreen(ui, model.notices, onSettings = { push(Screen.Settings) }, onOpen = { push(Screen.Thread(it)) }, onRefresh = model::wake)
        }
        Screen.Scan -> ScanScreen(
            onLink = { model.offer(it); pop() },
            onBack = ::pop,
            onType = { pop(); push(Screen.EnterCode) },
        )
        Screen.EnterCode -> EnterCodeScreen(model, onBack = ::pop)
        Screen.Settings -> SettingsScreen(
            ui, model,
            onBack = ::pop,
            onScan = { push(Screen.Scan) },
            onType = { push(Screen.EnterCode) },
        )
    }
    PairingDialogs(model, ui.pairing, onPaired = ::home)
}

private val ScreenStackSaver = androidx.compose.runtime.saveable.Saver<List<Screen>, List<String>>(
    save = { list -> list.map { if (it is Screen.Thread) "Thread:" + it.key else it.javaClass.simpleName } },
    restore = { names ->
        names.mapNotNull {
            when (it) {
                "Home" -> Screen.Home
                "Scan" -> Screen.Scan
                "EnterCode" -> Screen.EnterCode
                "Settings" -> Screen.Settings
                else -> if (it.startsWith("Thread:")) Screen.Thread(it.removePrefix("Thread:")) else null
            }
        }.ifEmpty { listOf(Screen.Home) }
    },
)
