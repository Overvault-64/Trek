package dev.trek.mobile.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureRoboImage
import dev.trek.mobile.demo.DemoSubAgents
import dev.trek.mobile.ui.SubAgentPage
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekTheme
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
 * The sheet for one of the agent's own sub-agents, from the demo's: one at work that takes no
 * message, one that takes them, and one done with its answer. Light and dark, as [ScreenShots].
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class SubAgentShots(private val name: String, private val mode: String) {
    /** Working dots drawn halfway through their breath, lit, as a picture of the iPhone catches them. */
    @Before fun holdBreath() { Breath.now = { Breath.PERIOD_MS / 2 } }

    companion object {
        /** Name, thread, call, and how long after it was first asked about. */
        private val sheets = listOf(
            listOf("subagent-sheet-claude", "t-inbox", "toolu-scout", 14_000L),
            listOf("subagent-sheet-codex", "t-profile", "agent-layout", 5_000L),
            listOf("subagent-sheet-done", "t-inbox", "toolu-copy", 0L),
        )

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = sheets.flatMap { listOf(arrayOf<Any>(it[0], "light"), arrayOf<Any>(it[0], "dark")) }
    }

    @get:Rule val compose = createComposeRule()

    @Test fun sheet() {
        val (_, tid, call, after) = sheets.first { it[0] == name }
        val now = System.currentTimeMillis()
        val demo = DemoSubAgents(now)
        demo.log(tid as String, call as String, now)
        val log = demo.log(tid, call, now + after as Long)!!
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        compose.setContent {
            TrekTheme {
                // As it shows: a sheet over the dimmed thread, its top corners rounded.
                val c = Trek.colors
                Box(Modifier.fillMaxSize().background(c.window)) {
                    Box(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color.Black.copy(alpha = 0.32f)))
                    Box(
                        Modifier.fillMaxSize().padding(top = 46.dp)
                            .clip(RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                            .background(if (c.dark) c.raised else c.window),
                        contentAlignment = Alignment.BottomCenter,
                    ) {
                        SubAgentPage(log.link, log, null, false, onDone = {}, onStop = {}, onSend = { _, _ -> })
                    }
                }
            }
        }
        compose.mainClock.advanceTimeBy(500)
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }
}
