package dev.trek.mobile.viz

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import dev.trek.mobile.demo.VIZ_GALLERY
import dev.trek.mobile.model.Block
import dev.trek.mobile.proto.Item
import dev.trek.mobile.ui.StepsRow
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A chart in a thought, inside an open run of steps: the run's line mustn't ask it how tall it is. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h2200dp-420dpi")
class VizInStepsTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun aThoughtWithAChartOpens() {
        // The kinds that are laid out against the width they get.
        val answers = VIZ_GALLERY.filter { answer -> listOf("bar", "table", "timeline", "heatmap").any { "\"type\":\"$it\"" in answer } }
            .joinToString("\n\n")
        val thought = Item(id = "r1", kind = "reasoning", text = answers)
        compose.setContent { TrekTheme { StepsRow(Block.Steps(listOf(thought)), open = true, onToggle = {}) } }
        compose.onNodeWithText("Thought process").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Build time by crate").assertIsDisplayed()
    }
}
