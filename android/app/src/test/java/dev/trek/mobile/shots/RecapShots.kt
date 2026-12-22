package dev.trek.mobile.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.ElevationProfile
import dev.trek.mobile.proto.ProfileBucket
import dev.trek.mobile.proto.ProfileTick
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.RecapSpan
import dev.trek.mobile.proto.Tile
import dev.trek.mobile.ui.OlderRecap
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekTheme
import kotlin.math.roundToInt
import kotlin.math.sin
import org.junit.Rule
import dev.trek.mobile.ui.Breath
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Basecamp from a computer that tells the older recap, which the demo's doesn't: a day, and a day with nothing in it. */
@OptIn(ExperimentalRoborazziApi::class)
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class RecapShots(private val name: String, private val mode: String) {
    /** Working dots drawn halfway through their breath, lit, as a picture of the iPhone catches them. */
    @Before fun holdBreath() { Breath.now = { Breath.PERIOD_MS / 2 } }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = listOf("basecamp-recap", "basecamp-recap-empty").flatMap { listOf(arrayOf<Any>(it, "light"), arrayOf<Any>(it, "dark")) }

        private val claude = AgentRef("claude-code", "Claude Code", "claude-code")
        private val codex = AgentRef("codex", "Codex", "codex")
        private val trek = ProjectRef("p-trek", "trek", 272, "TR")

        private fun day(): BasecampReply {
            val buckets = (0 until 24).map { i ->
                val shape = if (i in 9 until 20) sin(i * 0.7) * 0.5 + 0.5 else 0.0
                val prompts = (shape * 6).roundToInt()
                ProfileBucket(shape * 25, "$i", if (prompts == 0) "$i · quiet" else "$i · $prompts prompts", prompts)
            }
            var sum = 0.0
            val all = buckets.sumOf { it.value }
            return BasecampReply(
                range = "today", title = "Today's trek", updated_at = System.currentTimeMillis(),
                narrative = listOf(
                    RecapSpan("text", "You sent "), RecapSpan("strong", "33 prompts"), RecapSpan("text", " across "), RecapSpan("strong", "9 threads"),
                    RecapSpan("text", ". Most of it went into "), RecapSpan("project", "trek", project = trek), RecapSpan("text", ", with "),
                    RecapSpan("model", "Claude Opus 5.5", agent = claude), RecapSpan("text", " carrying "), RecapSpan("strong", "77%"),
                    RecapSpan("text", " of the tokens, ahead of "), RecapSpan("model", "GPT-6 Astra", agent = codex), RecapSpan("text", "."),
                ),
                profile = ElevationProfile(
                    buckets, buckets.indices.maxBy { buckets[it].value }, 18, 0.75, "Peak at 11 AM", "33 prompts",
                    listOf(ProfileTick(0.25, "6 AM"), ProfileTick(0.5, "Noon"), ProfileTick(0.75, "6 PM")),
                ),
                tiles = listOf(
                    Tile("best_model", "Your best model", "Claude Opus 5.5", "77% of tokens · 14 turns", claude),
                    Tile("worked_most_on", "You worked most on", "trek", "22 prompts · 1.2M tokens", project = trek),
                    Tile("tokens", "You used", "7.2M tokens", "at API prices today", sparkline = buckets.map { sum += it.value; sum / all }),
                    Tile("agent_time", "Your agents worked for", "2h 13m", "1 turn failed today"),
                    Tile("plan_left", "Left on Claude", "36%", "Weekly · resets in 4d", claude, percent = 36.0),
                    Tile("plan_left", "Left on Codex", "9%", "5-hour limit · resets in 58m", codex, percent = 9.0),
                ),
            )
        }
    }

    @get:Rule val compose = createComposeRule()

    @Test fun recap() {
        RuntimeEnvironment.setQualifiers(if (mode == "dark") "+night" else "+notnight")
        val reply = if (name.endsWith("empty")) BasecampReply(range = "today", empty = true) else day()
        compose.setContent {
            TrekTheme {
                Column(Modifier.fillMaxSize().background(Trek.colors.window).padding(16.dp), Arrangement.spacedBy(16.dp)) { OlderRecap(reply, false, {}, {}, {}) }
            }
        }
        compose.mainClock.advanceTimeBy(2_000)
        captureScreenRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }
}
