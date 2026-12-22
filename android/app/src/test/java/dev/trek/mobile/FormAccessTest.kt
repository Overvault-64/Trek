package dev.trek.mobile

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertTouchHeightIsEqualTo
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.dp
import dev.trek.mobile.proto.Rule as PermissionRule
import dev.trek.mobile.proto.RuleKind
import dev.trek.mobile.proto.RuleVerdict
import dev.trek.mobile.ui.form.RowBody
import dev.trek.mobile.ui.form.RowInsets
import dev.trek.mobile.ui.form.Segments
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable
import dev.trek.mobile.ui.settings.RuleRow
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a screen reader and a finger get from the form's rows. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class FormAccessTest {
    @get:Rule val compose = createComposeRule()

    /** What a swipe offers is on the element the screen reader stops at: the row with its words. */
    @Test fun aSwipesActionsAreOnTheRowItself() {
        var removed = 0
        val rule = PermissionRule(RuleKind.tool, "rm", RuleVerdict.deny)
        compose.setContent {
            TrekTheme {
                Column {
                    Swipeable(listOf(SwipeAction("Remove", Color.Red) { removed += 1 })) { RowBody({}, true, null, RowInsets) { Text("A row") } }
                    Swipeable(listOf(SwipeAction("Remove", Color.Red) { removed += 10 })) { RuleRow(rule) }
                }
            }
        }
        val row = compose.onNodeWithText("A row").assertHasClickAction().fetchSemanticsNode()
        val plain = compose.onNodeWithContentDescription(rule.shown).fetchSemanticsNode()
        for (node in listOf(row, plain)) {
            val actions = node.config.getOrNull(SemanticsActions.CustomActions).orEmpty()
            assertEquals(listOf("Remove"), actions.map { it.label })
            compose.runOnIdle { actions.first().action() }
        }
        assertEquals(11, removed)
    }

    /** The segments are drawn 32 dp high; a finger has 48. */
    @Test fun segmentsHaveRoomForAFinger() {
        compose.setContent {
            TrekTheme { Segments(listOf(1 to "One", 2 to "Two"), 1, null, Modifier.padding(vertical = 20.dp)) {} }
        }
        compose.onNodeWithText("Two").assertTouchHeightIsEqualTo(48.dp)
        assertEquals(false, compose.onNodeWithText("Two").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Selected))
    }
}
