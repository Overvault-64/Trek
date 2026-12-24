package dev.trek.mobile.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.captureRoboImage
import dev.trek.mobile.proto.Item
import dev.trek.mobile.ui.UserMessage
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w360dp-h200dp-480dpi")
class QuoteShots(private val mode: String) {
    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun cases() = listOf(arrayOf<Any>("light"), arrayOf<Any>("dark"))
    }

    @get:Rule val compose = createComposeRule()

    @Test fun quoteAboveTheQuestion() {
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        val question = "How far is it from the fork to the lookout?"
        val message = "<conversation-quote>\n>From: assistant\n>Before: …fork, follow the \n>After:  to the lookout…\n> ridge trail\n</conversation-quote>\n\n$question"
        compose.setContent {
            TrekTheme {
                Box(Modifier.fillMaxSize().background(Trek.colors.window).padding(20.dp)) {
                    UserMessage(Item(id = "quote", kind = "user", text = message))
                }
            }
        }
        compose.onNodeWithText("“ridge trail”").assertIsDisplayed()
        compose.onNodeWithText(question).assertIsDisplayed()
        compose.onNodeWithText("conversation-quote", substring = true).assertDoesNotExist()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/quote-$mode.png")
    }
}
