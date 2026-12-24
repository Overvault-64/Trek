package dev.trek.mobile.shots

import android.content.Context
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoStage
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ThreadGrouping
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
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
import dev.trek.mobile.ui.Breath
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The thread list's states that take a touch to reach: scrolled, by status, a row's swipe and menu,
 * snoozing, deleting and the list's own menu. Pictures as in [ScreenShots].
 */
@OptIn(ExperimentalTestApi::class, ExperimentalRoborazziApi::class)
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class HomeShots(private val name: String, private val mode: String) {
    /** Working dots drawn halfway through their breath, lit, as a picture of the iPhone catches them. */
    @Before fun holdBreath() { Breath.now = { Breath.PERIOD_MS / 2 } }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = states.keys.flatMap { listOf(arrayOf<Any>(it, "light"), arrayOf<Any>(it, "dark")) }

        private const val ROW = "row-t-flaky"
        private fun ComposeContentTestRule.menu() = onNodeWithTag(ROW).performTouchInput { longClick() }

        /** Name, and the touches that lead there. A name with "status" opens the list by status. */
        val states: Map<String, ComposeContentTestRule.() -> Unit> = mapOf(
            "list-end" to { repeat(3) { onNodeWithTag("thread-list").performTouchInput { swipeUp() } } },
            "list-status" to {},
            "list-status-end" to { repeat(3) { onNodeWithTag("thread-list").performTouchInput { swipeUp() } } },
            "list-settled" to {
                onNodeWithTag("thread-list").performScrollToNode(hasTestTag("section-Settled"))
                // Up from behind the New thread pill, which would take the tap.
                onNodeWithTag("thread-list").performTouchInput { swipeUp() }
                onNodeWithTag("section-Settled").performClick()
                waitForIdle()
                onNodeWithTag("thread-list").performTouchInput { swipeUp() }
            },
            "list-swipe" to {
                onNodeWithTag(ROW).performTouchInput {
                    down(centerRight.copy(x = width * 0.8f))
                    repeat(10) { moveBy(androidx.compose.ui.geometry.Offset(-width * 0.03f, 0f), 30) }
                    advanceEventTime(300)
                    up()
                }
            },
            "row-menu" to { menu() },
            "row-snooze" to {
                menu()
                waitForIdle()
                onNodeWithText("Snooze").performClick()
            },
            "snooze-picker" to {
                menu()
                waitForIdle()
                onNodeWithText("Snooze").performClick()
                waitForIdle()
                onNodeWithText("Pick a time…").performClick()
            },
            "row-delete" to {
                menu()
                waitForIdle()
                onNodeWithText("Delete…").performClick()
            },
            "list-menu" to { onNodeWithTag("list-menu").performClick() },
            "list-empty" to {},
            "list-quiet" to {},
            "list-two-machines" to {},
            "list-connecting" to {},
            "list-offline" to {},
            "list-refused" to {},
            "list-identity" to {},
        )

        /** The banner over the list, by how the demo's connection stands. */
        private val connections: Map<String, ConnectionState> get() = mapOf(
            "list-connecting" to ConnectionState.Searching("Looking for ${DemoHost.NAME} on this Wi-Fi…"),
            "list-offline" to ConnectionState.Searching("This Wi-Fi may not let devices see each other. Trying Tailscale…", waiting = true),
            "list-refused" to ConnectionState.Unauthorized("This computer no longer knows this phone. Pair again to carry on."),
            "list-identity" to ConnectionState.IdentityChanged("B138-0087", "7F21-C4D0"),
        )
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    /** The demo's answers come on real time; the screen's clock follows. */
    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }

    @Test fun state() {
        // The logos and pictures come in a night version too, by the phone's own setting.
        RuntimeEnvironment.setQualifiers(if (mode == "dark") "+night" else "+notnight")
        if ("status" in name) {
            ApplicationProvider.getApplicationContext<Context>().getSharedPreferences("trek", Context.MODE_PRIVATE)
                .edit().putString("threadGrouping", ThreadGrouping.STATUS.name).commit()
        }
        val stage = when (name) { "list-empty" -> DemoStage.EMPTY; "list-quiet" -> DemoStage.QUIET; else -> DemoStage.BUSY }
        val model = AppModel(
            PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "shots", { "Phone" },
        ).also { it.startDemo(stage, second = name == "list-two-machines") }
        compose.setContent { TrekTheme(model.looks) { TrekRoot(model) } }
        compose.waitUntil(10_000) { model.ui.value.run { hosts.all { h -> h.connected && (stage == DemoStage.EMPTY || threads.any { it.hostId == h.hostId }) } } }
        connections[name]?.let(model::setDemoState)
        settle(6)
        states.getValue(name)(compose)
        settle(5)
        captureScreenRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }
}
