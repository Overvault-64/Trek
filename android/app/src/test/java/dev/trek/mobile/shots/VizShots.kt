package dev.trek.mobile.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.captureRoboImage
import dev.trek.mobile.demo.VIZ_GALLERY
import dev.trek.mobile.demo.VIZ_MENDED
import dev.trek.mobile.demo.VIZ_STREAMING
import dev.trek.mobile.ui.Markdown
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekTheme
import dev.trek.mobile.viz.VizCard
import dev.trek.mobile.viz.VizRead
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Each kind of visualization in its answer, light and dark, as `viz-KIND-MODE.png`; the Data view,
 * a picked mark, a block still being written and ones with mistakes too.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h2200dp-420dpi")
class VizShots(private val name: String, private val mode: String) {
    companion object {
        private fun kindOf(answer: String): String = answer.substringAfter("\"type\":\"").substringBefore('"')

        private fun block(kind: String): String =
            VIZ_GALLERY.first { kindOf(it) == kind }.substringAfter("```trek-viz\n").substringBefore("\n```")

        private fun written(chars: Int): String = VIZ_STREAMING.substringBefore("```trek-viz\n") + "```trek-viz\n" +
            VIZ_STREAMING.substringAfter("```trek-viz\n").take(chars)

        private val pictures: List<Pair<String, @Composable () -> Unit>> =
            VIZ_GALLERY.map { answer -> kindOf(answer) to @Composable { Markdown(answer) } } + listOf(
                "mended" to @Composable { Markdown(VIZ_MENDED) },
                "pending" to @Composable { Markdown(written(40), live = true) },
                "drawing" to @Composable { Markdown(written(220), live = true) },
                "bar-data" to @Composable { VizCard(VizRead.read(block("bar")), drawing = false, showData = true) },
                "line-picked" to @Composable { VizCard(VizRead.read(block("line")), drawing = false, picked = 2) },
                "donut-picked" to @Composable { VizCard(VizRead.read(block("donut")), drawing = false, picked = 1) },
                "wrong" to @Composable {
                    Markdown(
                        "```trek-viz\nnot a chart at all\n```\n\n```trek-viz\n" +
                            """{"version":1,"type":"bar","title":"A name far too long to fit on one line of a narrow card, and then some more of it","bars":[{"label":"an extraordinarily long label for one bar","value":1234567},{"label":"b","value":-40}],"unit":"milliseconds"}""" +
                            "\n```",
                    )
                },
            )

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = pictures.flatMap { (name) -> listOf(arrayOf<Any>(name, "light"), arrayOf<Any>(name, "dark")) }
    }

    @get:Rule val compose = createComposeRule()

    @Test fun picture() {
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        // A block still arriving breathes for ever: the clock is stepped, never waited out.
        compose.mainClock.autoAdvance = false
        val content = pictures.first { it.first == name }.second
        compose.setContent {
            TrekTheme {
                Box(Modifier.testTag("page").fillMaxWidth().background(Trek.colors.window).padding(20.dp)) { content() }
            }
        }
        repeat(8) { compose.mainClock.advanceTimeBy(250) }
        compose.onNodeWithTag("page").captureRoboImage("build/outputs/roborazzi/viz-$name-$mode.png")
    }
}
