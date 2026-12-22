package dev.trek.mobile.viz

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Every chart of numbers down to the smallest there is lays out and draws at a phone's width. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h2200dp-420dpi")
class VizSizesDrawTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun numbersOfEverySizeDraw() {
        val blocks = VizBrokenTest.sized()
        var at by mutableIntStateOf(0)
        // The clock is stepped, so an entrance plays out and nothing waits on it.
        compose.mainClock.autoAdvance = false
        compose.setContent {
            TrekTheme {
                Box(Modifier.width(343.dp).testTag("card")) {
                    key(at) { VizCard(VizRead.read(blocks[at].second), drawing = false) }
                }
            }
        }
        for (i in blocks.indices) {
            compose.runOnUiThread { at = i }
            repeat(8) { compose.mainClock.advanceTimeBy(250) }
            // Drawn, not only laid out: a mark's arithmetic runs as it is painted.
            var painted = 0
            compose.runOnUiThread {
                val view = compose.activity.window.decorView
                val image = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
                view.draw(Canvas(image))
                val pixels = IntArray(image.width * image.height)
                image.getPixels(pixels, 0, image.width, 0, 0, image.width, image.height)
                painted = pixels.distinct().size
                image.recycle()
            }
            val bounds = compose.onNodeWithTag("card").getUnclippedBoundsInRoot()
            val tall = bounds.bottom - bounds.top
            val wide = bounds.right - bounds.left
            val name = blocks[i].first
            assertTrue("$name: $bounds", tall > 60.dp && tall < 5000.dp && wide <= 343.5.dp)
            // More than a blank page: the card and what is in it were painted.
            assertTrue("$name: $painted colours", painted > 2)
        }
    }
}
