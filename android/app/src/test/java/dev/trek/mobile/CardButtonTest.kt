package dev.trek.mobile

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertHeightIsEqualTo
import androidx.compose.ui.test.assertTouchHeightIsEqualTo
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.cards.ButtonLook
import dev.trek.mobile.ui.cards.CardButton
import dev.trek.mobile.ui.cards.CardButtonSpec
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A live card's button: as tall as the iPhone's in its row, and still a full finger to touch. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class CardButtonTest {
    @get:Rule val compose = createComposeRule()

    @Test fun itTakes34dpInItsRowAnd48dpToTouch() {
        var taps = 0
        compose.setContent {
            TrekTheme {
                Box(Modifier.padding(40.dp)) { CardButton(CardButtonSpec("Merge", ButtonLook.Dark) { taps += 1 }) }
            }
        }
        val button = compose.onNodeWithTag("card-button-Merge")
        button.assertHeightIsEqualTo(34.dp).assertTouchHeightIsEqualTo(48.dp)
        // Just above what's drawn, inside the touch: still a tap on it.
        button.performTouchInput { click(Offset(centerX, -5.dp.toPx())) }
        compose.runOnIdle { assertEquals(1, taps) }
    }
}
