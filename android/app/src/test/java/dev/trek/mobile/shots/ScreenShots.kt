package dev.trek.mobile.shots

import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.demo.DemoCards
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppearanceKey
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.SharingRecipient
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.PhoneStore
import dev.trek.mobile.phone.SealedBox
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every screen drawn from the demo, light and dark, with no emulator. Pictures are made by
 * `./gradlew recordRoborazziDebug` into app/build/outputs/roborazzi/NAME-light.png and
 * NAME-dark.png. A plain test run draws nothing; it only checks each screen comes up.
 *
 * A screen of yours: add one line to [screens]. It opens in the app as it is, tab bar included.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@OptIn(ExperimentalRoborazziApi::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class ScreenShots(private val name: String, private val mode: String) {
    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = screens.flatMap { (name) -> listOf(arrayOf<Any>(name, "light"), arrayOf<Any>(name, "dark")) }

        private fun thread(id: String) = listOf(Screen.Thread("${DemoHost.ID}:$id"))

        /** Name, tab, and the screens pushed over it. */
        val screens: List<Triple<String, Tab, List<Screen>>> = listOf(
            Triple("list", Tab.Threads, emptyList()),
            Triple("basecamp", Tab.Basecamp, emptyList()),
            Triple("notes", Tab.Notes, emptyList()),
            Triple("settings", Tab.Settings, emptyList()),
            Triple("search", Tab.Search, emptyList()),
            Triple("newthread", Tab.Threads, listOf(Screen.NewThread)),
            Triple("note", Tab.Notes, listOf(Screen.Note(DemoHost.ID, "n-1"))),
            Triple("approval", Tab.Threads, thread("t-flaky")),
            Triple("question", Tab.Threads, thread("t-ratelimit")),
            Triple("plan", Tab.Threads, thread("t-settings")),
            Triple("steps", Tab.Threads, thread("t-inbox")),
            Triple("subagent", Tab.Threads, thread("t-profile")),
            Triple("markdown", Tab.Threads, thread("t-markdown")),
            Triple("math", Tab.Threads, thread("t-math")),
            Triple("viz", Tab.Threads, thread("t-viz")),
            Triple("changes", Tab.Threads, thread("t-wrap")),
            Triple("failed", Tab.Threads, thread("t-vite")),
            // The rows around messages: confirming an undo, a queued message's menu, what runs in the background.
            Triple("turn-confirm", Tab.Threads, thread("t-vite")),
            Triple("queued-menu", Tab.Threads, thread("t-inbox")),
            Triple("background", Tab.Threads, thread("t-background")),
            Triple("background-output", Tab.Threads, thread("t-background")),
            // A turn that restated what it was asked, and a turn's row at large type.
            Triple("restate", Tab.Threads, thread("t-parity")),
            Triple("failed-large", Tab.Threads, thread("t-vite")),
            // The live cards, each held in one state on the `t-card` thread ("card-" and the state).
            Triple("card-pr-creating", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-checking", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-conflicted", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-ready", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-merged", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-run-running", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-run-failed", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-release-building", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-release-published", Tab.Threads, thread(DemoCards.THREAD)),
            bots("bots-list"),
            bots("bots-list-end"),
            bots("bots-detail", bot("bot-lead")),
            bots("bots-detail-paused", bot("bot-scout")),
            bots("bots-detail-key", bot("bot-manus")),
            bots("bots-detail-answer", bot("bot-routine")),
            bots("bots-remove", bot("bot-lead")),
            bots("bots-muse", place(Places.MUSE, DemoHost.ID)),
            bots("bots-muse-end", place(Places.MUSE, DemoHost.ID)),
            bots("bots-add", addBot),
            bots("bots-hire", addBot, place(Places.HIRE_BOT, DemoHost.ID)),
            bots("bots-hire-end", addBot, place(Places.HIRE_BOT, DemoHost.ID)),
            bots("bots-connect", addBot, place(Places.CONNECT_BOT, DemoHost.ID, "telegram")),
            bots("bots-connect-code", addBot, place(Places.CONNECT_BOT, DemoHost.ID, "mausbot")),
            Triple("study-start", Tab.Basecamp, listOf(place(Places.STUDY))),
            Triple("study-start-end", Tab.Basecamp, listOf(place(Places.STUDY))),
            Triple("study-new", Tab.Basecamp, listOf(place(Places.STUDY), Screen.NewStudy("learn", DemoHost.ID))),
            Triple("study-session", Tab.Basecamp, listOf(place(Places.STUDY)) + thread("t-study-ratios")),
            connections("connections-list"),
            connections("connections-list-end"),
            connections("connections-server", place(Places.CONNECTION, DemoHost.ID, "github")),
            connections("connections-code", place(Places.CONNECTION, DemoHost.ID, "microsoft-365")),
            connections("connections-key", place(Places.CONNECTION, DemoHost.ID, "brave-search")),
            connections("connections-account", place(Places.ACCOUNT, DemoHost.ID, "gmail")),
            connections("connections-account-end", place(Places.ACCOUNT, DemoHost.ID, "gmail")),
            connections("connections-catalog", place(Places.CATALOG, DemoHost.ID)),
            connections("connections-entry", place(Places.CATALOG, DemoHost.ID), place(Places.CATALOG_ENTRY, DemoHost.ID, "supabase")),
            connections("connections-client", place(Places.CATALOG, DemoHost.ID), place(Places.CATALOG_ENTRY, DemoHost.ID, "google-workspace")),
            appearance("appearance-top"), appearance("appearance-2"), appearance("appearance-3"), appearance("appearance-end"),
            appearance("appearance-own"),
            computer("computer-top"), computer("computer-2"), computer("computer-end"),
            computer("computer-hand-holding", place(Places.HAND_HOLDING, DemoHost.ID)),
            computer("computer-rules", place(Places.RULES, DemoHost.ID)),
            computer("computer-rules-end", place(Places.RULES, DemoHost.ID)),
            Triple("feedback-form", Tab.Settings, listOf(place(Places.FEEDBACK))),
            Triple("feedback-report", Tab.Settings, listOf(place(Places.FEEDBACK))),
            phone("phone-models"), phone("phone-models-end"),
            phone("phone-providers", place(Places.PROVIDERS)),
            phone("phone-provider", place(Places.PROVIDERS), place(Places.PROVIDER, "anthropic")),
            phone("phone-server", place(Places.SERVER)),
            phone("phone-chatgpt", place(Places.CHATGPT)),
            Triple("sharing", Tab.Threads, thread("t-wrap")),
            Triple("sharing-phone", Tab.Threads, emptyList()),
            Triple("look-console", Tab.Threads, emptyList()),
            // A thread in Console's look and at the largest text, under the iPhone's names (appearance/).
            Triple("look-console-thread", Tab.Threads, thread("t-flaky")),
            Triple("text-xxLarge-thread", Tab.Threads, thread("t-flaky")),
            Triple("look-journal", Tab.Threads, thread("t-markdown")),
            Triple("look-alpenglow", Tab.Threads, emptyList()),
            Triple("look-alpenglow-thread", Tab.Threads, thread("t-markdown")),
        )

        private fun connections(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Settings, listOf(place(Places.CONNECTIONS)) + pages)
        private fun computer(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Settings, listOf(place(Places.COMPUTER, DemoHost.ID)) + pages)
        private fun phone(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Settings, listOf(place(Places.PHONE_MODELS)) + pages)
        private fun appearance(name: String) = Triple(name, Tab.Settings, listOf(place(Places.APPEARANCE)))
        private val addBot get() = place(Places.ADD_BOT, DemoHost.ID)
        private fun bot(id: String) = place(Places.BOT, DemoHost.ID, id)
        private fun bots(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Basecamp, listOf(place(Places.BOTS)) + pages)

        /** What's done on a screen once it's up, before its picture: by name, for those that need it. */
        private val acts: Map<String, ComposeContentTestRule.() -> Unit> = mapOf(
            "bots-list-end" to { end() },
            "appearance-2" to { onNodeWithTag("form-list").performScrollToKey("icon-top") },
            "appearance-3" to { onNodeWithTag("form-list").performScrollToKey("art-classic-top") },
            "appearance-end" to { onNodeWithTag("form-list").performScrollToKey("motion-top") },
            "appearance-own" to { onNodeWithTag("form-list").performScrollToKey("own-top") },
            "study-start-end" to { end() },
            "phone-models-end" to { end() },
            "computer-2" to { onNodeWithTag("form-list").performScrollToKey("interruptions-top") },
            "computer-end" to { end() },
            "computer-rules-end" to { end() },
            "feedback-report" to { onNodeWithTag("feedback-summary").performClick(); end() },
            "connections-list-end" to { end() },
            "connections-account-end" to { end() },
            "connections-code" to {
                onNodeWithTag("sign-in").performClick()
                waitUntil(5_000) { onAllNodesWithTag("sign-in-code").fetchSemanticsNodes().isNotEmpty() }
            },
            "bots-remove" to { onNodeWithTag("remove-bot").performClick() },
            "bots-muse-end" to { end() },
            "bots-hire" to { onNodeWithTag("role-lead").performClick() },
            "bots-hire-end" to { onNodeWithTag("role-lead").performClick(); end() },
            "bots-connect-code" to {
                onNodeWithTag("check").performClick()
                // The computer answers with the code in its own time.
                waitUntil(5_000) { onAllNodesWithTag("allow-code").fetchSemanticsNodes().isNotEmpty() }
            },
            "turn-confirm" to { onNodeWithTag("undo").performClick() },
            "queued-menu" to { onAllNodesWithTag("queued-menu")[0].performClick() },
            "background-output" to { onNodeWithTag("background-task").performClick() },
        )

        /** What Settings › Appearance has, for the screens that show it. */
        private val settings: Map<String, Map<String, String>> = mapOf(
            "appearance-own" to mapOf(AppearanceKey.BACKGROUND to "builtin:dawn", AppearanceKey.TEXT_SIZE to "xLarge"),
            "look-console" to mapOf(AppearanceKey.TREK_THEME to "console"),
            "look-console-thread" to mapOf(AppearanceKey.TREK_THEME to "console"),
            "text-xxLarge-thread" to mapOf(AppearanceKey.TEXT_SIZE to "xxLarge"),
            "look-journal" to mapOf(AppearanceKey.TREK_THEME to "journal"),
            "look-alpenglow" to mapOf(AppearanceKey.TREK_THEME to "alpenglow", AppearanceKey.BACKGROUND to "builtin:paintings/matterhorn"),
            "look-alpenglow-thread" to mapOf(AppearanceKey.TREK_THEME to "alpenglow", AppearanceKey.BACKGROUND to "builtin:paintings/matterhorn"),
        )

        private fun ComposeContentTestRule.end() {
            waitForIdle()
            repeat(4) { onNodeWithTag("form-list").performTouchInput { swipeUp() } }
        }
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    private fun demo(): AppModel {
        val dir = Files.createTempDirectory("trek").toFile()
        val http = OkHttpClient()
        val phone = if (!name.startsWith("phone-")) null
        else PhoneModels(MapPrefs(), SealedBox(File(dir, "phone.bin"), Plain), http, scope, PhoneStore(File(dir, "PhoneThreads")))
        return AppModel(PairingStore(File(dir, "p.bin"), Plain), http, scope, "shots", { "Phone" }, phone = phone).also { it.startDemo() }
    }

    /** Who a sheet asks about, for the pictures of it: the demo itself is never asked. */
    private val asked = mapOf(
        "sharing" to (SharingRecipient.of("claude-code", "Claude Code") to DemoHost.NAME),
        "sharing-phone" to (SharingRecipient.onPhone("direct:anthropic", "Anthropic API", null) to ThisDevice.NAME),
    )

    @Test fun screen() {
        val (_, tab, start) = screens.first { it.first == name }
        DemoCards.held = name.removePrefix("card-").takeIf { name.startsWith("card-") }
        val model = demo()
        settings[name]?.forEach { (key, value) -> model.looks.set(key, value) }
        // Dark as the phone is set dark: the logos and backdrops have night versions too.
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        if (name.endsWith("-large")) RuntimeEnvironment.setFontScale(1.5f)
        compose.setContent { TrekTheme(model.looks) { TrekRoot(model, startTab = tab, start = start) } }
        // The demo answers after a moment, as a computer would; then the screen asks for its own.
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        settle(8)
        asked[name]?.let { (who, machine) -> model.sharing.ask(who, machine) {}; settle(4) }
        acts[name]?.let { act -> compose.act(); settle(4) }
        // The whole screen, so a dialog over the app is in it too.
        captureScreenRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }

    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }
}
