package dev.trek.mobile

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToKey
import dev.trek.mobile.model.AppIconChoice
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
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
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Picking something in Appearance leaves the page where it was scrolled to. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w411dp-h891dp-xxhdpi")
class AppearancePlaceTest {
    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    @Test fun pickingAnIconKeepsThePlace() {
        val dir = Files.createTempDirectory("trek").toFile()
        val model = AppModel(PairingStore(File(dir, "p.bin"), Plain), OkHttpClient(), scope, "test", { "Phone" }).also { it.startDemo() }
        compose.setContent { TrekTheme(model.looks) { TrekRoot(model, startTab = Tab.Settings, start = listOf(Screen.Place(Places.APPEARANCE))) } }
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        compose.onNodeWithTag("form-list").performScrollToKey("icon-top")
        fun top() = compose.onNodeWithTag("icon-paper").fetchSemanticsNode().positionInRoot.y
        val before = top()
        compose.onNodeWithTag("icon-paper").performClick()
        compose.waitForIdle()
        assertEquals(AppIconChoice.PAPER, model.looks.appearance.value.icon)
        compose.onNodeWithTag("icon-paper").assertIsDisplayed()
        assertEquals(before, top(), 1f)
    }
}
