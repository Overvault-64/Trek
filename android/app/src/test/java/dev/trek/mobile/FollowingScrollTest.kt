package dev.trek.mobile

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.rememberFollowingScroll
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The sub-agent sheet's log: a reader at the end follows it, anyone else keeps their place. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class FollowingScrollTest {
    @get:Rule val compose = createComposeRule()

    private var rows by mutableStateOf(20)
    private lateinit var scroll: ScrollState

    private fun open() {
        compose.setContent {
            scroll = rememberFollowingScroll()
            Column(Modifier.size(360.dp, 600.dp).verticalScroll(scroll).testTag("log")) {
                repeat(rows) { Box(Modifier.fillMaxWidth().height(100.dp).background(Color.Gray)) }
            }
        }
        compose.waitForIdle()
    }

    private fun more(n: Int) {
        rows += n
        compose.waitForIdle()
    }

    @Test fun opensAtTheEndAndFollows() {
        open()
        assertEquals(scroll.maxValue, scroll.value)
        more(3)
        assertEquals(scroll.maxValue, scroll.value)
    }

    @Test fun aReaderUpKeepsTheirPlace() {
        open()
        compose.onNodeWithTag("log").performTouchInput { swipeDown(startY = top + 40f, endY = bottom - 40f) }
        compose.waitForIdle()
        val was = scroll.value
        assertTrue(was < scroll.maxValue)
        more(5)
        assertEquals(was, scroll.value)
    }

    @Test fun aMoveWithoutAFingerCountsAsReading() {
        open()
        compose.runOnIdle { runBlocking { scroll.scrollTo(300) } }
        compose.waitForIdle()
        more(5)
        assertEquals(300, scroll.value)
    }

    @Test fun backAtTheEndFollowsAgain() {
        open()
        compose.onNodeWithTag("log").performTouchInput { swipeDown(startY = top + 40f, endY = bottom - 40f) }
        compose.waitForIdle()
        compose.onNodeWithTag("log").performTouchInput { swipeUp(startY = bottom - 40f, endY = top + 10f) }
        compose.onNodeWithTag("log").performTouchInput { swipeUp(startY = bottom - 40f, endY = top + 10f) }
        compose.waitForIdle()
        more(3)
        assertEquals(scroll.maxValue, scroll.value)
    }
}
