package dev.trek.mobile.shots

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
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
 * A thread's Git button, its Git sheet, and the changed files with a diff, from the demo, light
 * and dark, as [ScreenShots] draws the screens.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@OptIn(ExperimentalRoborazziApi::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class GitShots(private val name: String, private val mode: String) {
    companion object {
        private const val PAIRING = "crates/trek-remote/src/pairing.rs"

        /** Name, thread, and what's done once it's up. */
        private val shots: List<Triple<String, String, ComposeContentTestRule.() -> Unit>> = listOf(
            Triple("git-button", "t-inbox") {},
            Triple("git-sheet", "t-tailscale") { git() },
            Triple("git-sheet-end", "t-tailscale") {
                git()
                repeat(4) { onNodeWithTag("git-list").performTouchInput { swipeUp() } }
            },
            Triple("diff-sheet", "t-tailscale") { changes() },
            Triple("diff-file", "t-tailscale") {
                changes()
                onNodeWithTag("file-$PAIRING").performClick()
            },
        )

        private fun ComposeContentTestRule.git() = onNodeWithTag("git").performClick()

        /** "View diff" on the turn's changes card. */
        private fun ComposeContentTestRule.changes() {
            onNodeWithTag("transcript").performScrollToNode(hasTestTag("view-diff"))
            waitForIdle()
            onNodeWithTag("view-diff").performClick()
        }

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = shots.flatMap { (name) -> listOf(arrayOf<Any>(name, "light"), arrayOf<Any>(name, "dark")) }
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    @Test fun shot() {
        val (_, thread, act) = shots.first { it.first == name }
        val model = AppModel(
            PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain),
            OkHttpClient(), scope, "shots", { "Phone" },
        ).also { it.startDemo() }
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        compose.setContent {
            TrekTheme { TrekRoot(model, startTab = Tab.Threads, start = listOf(Screen.Thread("${DemoHost.ID}:$thread"))) }
        }
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        settle(8)
        // The folder's git, read before the sheet opens: in a test, a sheet's own effects wait for input to run.
        val key = "${DemoHost.ID}:$thread"
        model.git.load(key)
        compose.waitUntil(10_000) { model.git.ui.value.run { key in status && key in branches } }
        compose.act()
        settle(8)
        captureScreenRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }

    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }
}
