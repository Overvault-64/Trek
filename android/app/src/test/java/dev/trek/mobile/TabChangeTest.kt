package dev.trek.mobile

import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.activity.ComponentActivity
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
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
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * A tab shows its own page once it's picked, not the last tab's picture with the new page unseen
 * under it. Read from the pixels, drawn from the layers as a phone draws them: the page's contents
 * are right even when its picture isn't.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class TabChangeTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private var before: String? = null

    @Before fun layers() { before = System.setProperty(MODE, "hardware") }
    @After fun stop() {
        scope.cancel()
        before?.let { System.setProperty(MODE, it) } ?: System.clearProperty(MODE)
    }

    @Test fun eachTabDrawsItsOwnPage() {
        val dir = Files.createTempDirectory("trek").toFile()
        val model = AppModel(PairingStore(File(dir, "p.bin"), Plain), OkHttpClient(), scope, "tabs", { "Phone" }).also { it.startDemo() }
        compose.setContent { TrekTheme { TrekRoot(model) } }
        compose.waitUntil(10_000) { model.ui.value.run { threads.isNotEmpty() && hosts.all { it.connected } } }
        settle()
        val stale = mutableListOf<String>()
        var last = Tab.Threads
        var shown = title()
        for (tab in listOf(Tab.Basecamp, Tab.Threads, Tab.Notes, Tab.Basecamp, Tab.Settings, Tab.Threads)) {
            compose.onNodeWithTag("tab-${tab.name}").performClick()
            settle()
            val now = title()
            if (now.sameAs(shown)) stale += "$last to $tab"
            last = tab
            shown = now
        }
        assertEquals("changes that left the last page's title up", emptyList<String>(), stale)
    }

    private fun settle() {
        repeat(6) {
            Thread.sleep(100)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }

    /** Where every tab has its large title, as it's on the screen. */
    private fun title(): Bitmap {
        val window = compose.activity.window
        val whole = Bitmap.createBitmap(window.decorView.width, window.decorView.height, Bitmap.Config.ARGB_8888)
        var result = -1
        PixelCopy.request(window, whole, { result = it }, Handler(Looper.getMainLooper()))
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(PixelCopy.SUCCESS, result)
        val px = compose.density.density
        return Bitmap.createBitmap(whole, (16 * px).toInt(), (60 * px).toInt(), (170 * px).toInt(), (90 * px).toInt())
    }

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private companion object { const val MODE = "robolectric.pixelCopyRenderMode" }
}
