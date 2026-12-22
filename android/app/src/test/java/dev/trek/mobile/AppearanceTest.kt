package dev.trek.mobile

import dev.trek.mobile.model.AppIconChoice
import dev.trek.mobile.model.Appearance
import dev.trek.mobile.model.AppearanceKey
import dev.trek.mobile.model.AppearanceWords
import dev.trek.mobile.model.Drawn
import dev.trek.mobile.model.FollowedLook
import dev.trek.mobile.model.Look
import dev.trek.mobile.model.LookComputer
import dev.trek.mobile.model.LookStore
import dev.trek.mobile.model.MacLook
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.TextSizeChoice
import dev.trek.mobile.ui.form.lastTwoTogether
import dev.trek.mobile.model.ThemeChoice
import dev.trek.mobile.proto.ServerMessage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class AppearanceTest {
    @Test fun nightIsTheAppsOwnIcon() {
        assertEquals(AppIconChoice.NIGHT, AppIconChoice.of(null))
        assertEquals(listOf("Night", "Lavender", "Glass"), AppIconChoice.entries.map { it.label })
        assertEquals(AppIconChoice.PAPER, AppIconChoice.of("paper"))
        assertEquals("one this version doesn't have", AppIconChoice.NIGHT, AppIconChoice.of("cream"))
    }

    /** What the iPhone's own pictures measure at Small, Medium, Default, Large and Larger. */
    @Test fun eachTextStyleGrowsAsOnTheIPhone() {
        fun points(size: Float) = TextSizeChoice.steps.map { it.sized(size) }
        assertEquals("a title", listOf(32f, 33f, 34f, 36f, 38f), points(34f))
        assertEquals("New thread", listOf(15f, 16f, 17f, 19f, 20f), points(17f))
        assertEquals("a row's second line", listOf(14f, 14f, 15f, 17f, 18f), points(15f))
        assertEquals("7 working", listOf(12f, 12f, 13f, 14f, 16f), points(13f))
        assertEquals("a row's title isn't rounded", 17f * 26 / 22, TextSizeChoice.XX_LARGE.sized(17f, exact = true))
        assertEquals("the phone's own setting decides", 34f, TextSizeChoice.SYSTEM.sized(34f))
    }

    @Test fun theLastWordOfHelpNeverStandsAlone() {
        assertEquals("Checked steps and\u00A0sources", "Checked steps and sources".lastTwoTogether())
        assertEquals("Not on now", "Not on now".lastTwoTogether())
        assertEquals("", "".lastTwoTogether())
    }

    @Test fun whatIsPickedIsKeptAndShownAtOnce() {
        val prefs = MapPrefs()
        val store = LookStore(prefs) { false }
        assertEquals(Appearance(), store.appearance.value)
        store.set(AppearanceKey.TREK_THEME, "console")
        store.set(AppearanceKey.THEME, "dark")
        store.set(AppearanceKey.TEXT_SIZE, "xLarge")
        store.set(AppearanceKey.CALM, "true")
        assertEquals("console", store.look.id)
        val again = LookStore(prefs) { false }
        assertEquals("console", again.look.id)
        assertEquals(Appearance(ThemeChoice.DARK, TextSizeChoice.X_LARGE, calm = true, trekTheme = "console"), again.appearance.value)
    }

    @Test fun aSnapshotSaysHowTheComputerLooksAndABadLookCostsOnlyItself() {
        fun snapshot(look: String) = ServerMessage.decode("""{"type":"snapshot","threads":[],"projects":[{"id":"p","name":"trek"}],"agents":[]$look}""") as ServerMessage.Snapshot
        assertNull(snapshot("").look)
        val said = snapshot(""","look":{"theme":{"id":"journal","name":"Journal","conversation_font":"serif"},"background":"builtin:paintings/oxbow","placement":"chat","new_key":1}""").look
        assertEquals(Look.Face.SERIF, said?.look?.conversationFont)
        assertNotNull(said?.art)
        val bad = snapshot(""","look":{"theme":7}""")
        assertNull(bad.look)
        assertEquals(1, bad.projects.size)
    }

    @Test fun matchYourMacSaysWhoseLookItShows() {
        val journal = MacLook.of(Look.Journal, null)
        val mac = LookComputer("a", "Studio", heard = true, look = journal)
        val store = LookStore(MapPrefs()) { false }
        assertEquals("Trek's own look until Studio says which it has on", AppearanceWords(store.drawn.value, mac).theme)
        store.follow(FollowedLook("a", true, journal))
        val words = AppearanceWords(store.drawn.value, mac)
        assertEquals("Journal on Studio", words.theme)
        assertEquals("None on Studio", words.art)
        assertEquals("Its theme shows once it connects", words.lookOf(LookComputer("b", "Desk")))
        assertEquals("Trek", words.lookOf(LookComputer("b", "Desk", heard = true)))
    }

    @Test fun whatATimedOrCompactThemeSays() {
        val console = AppearanceWords(Drawn(Look.Console, null), null)
        assertEquals("Console has them compact already", console.compact)
        assertEquals("Android already reduces motion", console.motion(true))
        assertEquals("Match phone · Night icon · phone's text size", AppearanceWords.summary(Appearance()))
    }
}
