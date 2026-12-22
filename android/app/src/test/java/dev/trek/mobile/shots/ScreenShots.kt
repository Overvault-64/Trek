package dev.trek.mobile.shots

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureRoboImage
import dev.trek.mobile.demo.DemoCards
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every screen drawn from the demo, light and dark, with no emulator. Pictures are made by
 * `./gradlew recordRoborazziDebug` into app/build/outputs/roborazzi/NAME-light.png and
 * NAME-dark.png. A plain test run draws nothing; it only checks each screen comes up.
 *
 * A screen of yours: add one line to [screens]. It opens in the app as it is, tab bar included.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class ScreenShots(private val name: String, private val mode: String) {
    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = screens.flatMap { (name) -> listOf(arrayOf<Any>(name, "light"), arrayOf<Any>(name, "dark")) }

        private fun thread(id: String) = listOf(Screen.Thread("${DemoHost.ID}:$id"))

        /** Name, tab, and the screens pushed over it. */
        val screens: List<Triple<String, Tab, List<Screen>>> = listOf(
            Triple("list", Tab.Threads, emptyList()),
            Triple("basecamp", Tab.Basecamp, emptyList()),
            Triple("notes", Tab.Notes, emptyList()),
            Triple("settings", Tab.Settings, emptyList()),
            Triple("search", Tab.Search, emptyList()),
            Triple("newthread", Tab.Threads, listOf(Screen.NewThread)),
            Triple("note", Tab.Notes, listOf(Screen.Note(DemoHost.ID, "n-1"))),
            Triple("approval", Tab.Threads, thread("t-flaky")),
            Triple("question", Tab.Threads, thread("t-ratelimit")),
            Triple("plan", Tab.Threads, thread("t-settings")),
            Triple("steps", Tab.Threads, thread("t-inbox")),
            Triple("subagent", Tab.Threads, thread("t-profile")),
            Triple("markdown", Tab.Threads, thread("t-markdown")),
            Triple("changes", Tab.Threads, thread("t-wrap")),
            Triple("failed", Tab.Threads, thread("t-vite")),
            // The live cards, each held in one state on the `t-card` thread ("card-" and the state).
            Triple("card-pr-creating", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-checking", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-conflicted", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-ready", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-merged", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-run-running", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-run-failed", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-release-building", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-release-published", Tab.Threads, thread(DemoCards.THREAD)),
        )
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    private fun demo() = AppModel(
        PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain),
        OkHttpClient(), scope, "shots", { "Phone" },
    ).also { it.startDemo() }

    @Test fun screen() {
        val (_, tab, start) = screens.first { it.first == name }
        DemoCards.held = name.removePrefix("card-").takeIf { name.startsWith("card-") }
        val model = demo()
        // Dark as the phone is set dark: the logos and backdrops have night versions too.
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        compose.setContent { TrekTheme { TrekRoot(model, startTab = tab, start = start) } }
        // The demo answers after a moment, as a computer would; then the screen asks for its own.
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        repeat(8) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }
}
