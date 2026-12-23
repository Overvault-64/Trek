package dev.trek.mobile

import dev.trek.mobile.ui.theme.LookPace
import dev.trek.mobile.model.AppearanceKey
import dev.trek.mobile.model.ArtChoice
import dev.trek.mobile.model.ArtCollection
import dev.trek.mobile.model.ArtPiece
import dev.trek.mobile.model.ArtPlacement
import dev.trek.mobile.model.ArtStyle
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.FollowedLook
import dev.trek.mobile.model.Look
import dev.trek.mobile.model.LookColors
import dev.trek.mobile.model.LookComputer
import dev.trek.mobile.model.LookStore
import dev.trek.mobile.model.MacLook
import dev.trek.mobile.model.Scrim
import dev.trek.mobile.model.Prefs
import dev.trek.mobile.model.followed
import dev.trek.mobile.model.followedLook
import dev.trek.mobile.proto.wireJson
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

private class MapSettings : Prefs {
    val map = mutableMapOf<String, String>()
    override fun string(key: String) = map[key]
    override fun set(key: String, value: String?) { if (value == null) map.remove(key) else map[key] = value }
}

/** Trek themes and background art: LookTests on the iPhone. */
class LookTest {
    /** The repository's root: tests run in `android/app` (or `android`). */
    private val root: File = generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "crates/trek-core/themes").isDirectory }

    /** A theme file's top-level keys and tables, as far as Trek's built-ins use TOML. */
    private fun toml(id: String): Map<String, Map<String, String>> {
        val out = mutableMapOf<String, MutableMap<String, String>>()
        var table = ""
        for (raw in File(root, "crates/trek-core/themes/$id.toml").readLines()) {
            val line = raw.trim()
            if (line.isEmpty() || line.startsWith("#")) continue
            if (line.startsWith("[")) { table = line.trim('[', ']'); continue }
            val (key, value) = line.split("=", limit = 2).map { it.trim() }
            out.getOrPut(table) { mutableMapOf() }[key] = value.substringBefore(" #").trim().trim('"')
        }
        return out
    }

    @Test fun `the built-ins are the computer's files`() {
        for (id in listOf("console", "journal", "alpenglow")) {
            val file = toml(id)
            val top = file.getValue("")
            val fonts = file["fonts"].orEmpty()
            val look = Look.builtIn(id)!!
            assertEquals(top["name"], look.name)
            assertEquals(top["description"], look.description)
            assertEquals(top["mode"], look.mode.key)
            assertEquals(fonts["ui"], look.uiFont.key)
            assertEquals(fonts["conversation"], look.conversationFont.key)
            assertEquals(file["shape"]?.get("corners")?.toDouble(), look.corners)
            assertEquals(file["shape"]?.get("density"), look.density.key)
            assertEquals(file["motion"]?.get("style"), look.motion.key)
            // Sizes: the file's, else its density's (themes.rs `Density::sizes`).
            val (ui, conversation) = mapOf("compact" to (13.0 to 13.5), "regular" to (14.0 to 14.5), "roomy" to (15.0 to 16.0)).getValue(look.density.key)
            assertEquals(fonts["ui_size"]?.toDouble() ?: ui, look.uiSize, 0.0)
            assertEquals(fonts["conversation_size"]?.toDouble() ?: conversation, look.conversationSize, 0.0)
            assertEquals(Look.Palette.of(file["dark"]), look.dark)
            assertEquals(Look.Palette.of(file["light"]), look.light)
            assertTrue(!look.dark.isEmpty && !look.light.isEmpty)
            assertEquals(file["background"]?.get("art"), look.art)
        }
    }

    @Test fun `every built-in is on the computer and Trek comes first`() {
        assertEquals(listOf("trek", "console", "journal", "alpenglow"), Look.builtIn.map { it.id })
        val files = File(root, "crates/trek-core/themes").list()!!.filter { it.endsWith(".toml") }.map { it.removeSuffix(".toml") }
        assertEquals(files.toSet(), Look.builtIn.drop(1).map { it.id }.toSet())
        assertTrue(Look.Trek.dark.isEmpty && Look.Trek.light.isEmpty)
    }

    @Test fun colours() {
        assertEquals(0x6BDB9AFFL, Look.colour("#6BDB9A"))
        assertEquals(0x6BDB9A80L, Look.colour("#6BDB9A80"))
        for (bad in listOf("6BDB9A", "#6BDB9", "#GGGGGG", "#-12345")) assertNull(bad, Look.colour(bad))
    }

    private fun macLook(json: String) = wireJson.decodeFromString(MacLook.serializer(), json)

    @Test fun `the snapshot brings the computer's look`() {
        val mac = macLook("""{"theme":{"id":"journal","name":"Journal","mode":"light","ui_font":"sans","conversation_font":"serif",
            "ui_size":15.0,"conversation_size":16.0,"corners":1.25,"density":"roomy","motion":"calm",
            "dark":{"accent":"#B7C77EFF","window":"#14110EFF","text":"#ECE4D8FF"},
            "light":{"accent":"#56692AFF","on_accent":"#FFFFFFFF","window":"#FBF8F2FF"}},
            "background":"builtin:paintings/matterhorn","placement":"chat","dim":0.5}""")
        val look = mac.look
        assertEquals("journal", look.id)
        assertEquals(Look.Face.SERIF, look.conversationFont)
        assertEquals(listOf(15.0, 16.0, 1.25), listOf(look.uiSize, look.conversationSize, look.corners))
        assertEquals(listOf(Look.Density.ROOMY, Look.Motion.CALM, Look.Mode.LIGHT), listOf(look.density, look.motion, look.mode))
        assertEquals(0x56692AFFL, look.light.accent)
        assertEquals(0xFFFFFFFFL, look.light.onAccent)
        assertEquals(0x14110EFFL, look.dark.window)
        assertNull(look.dark.sidebar)
        assertEquals(ArtChoice(ArtPiece.named("builtin:oxbow")!!.copy(key = "x"), ArtPlacement.CHAT, 0.5).copy(piece = mac.art!!.piece), mac.art)
        assertEquals("matterhorn", mac.art!!.piece.key)
    }

    @Test fun `with no look sent, Match your Mac is Trek's own`() {
        assertEquals(Look.Trek to null, LookStore.resolve("mac", "mac", null, null, null))
    }

    @Test fun `a newer computer's values read as the nearest known`() {
        val mac = macLook("""{"theme":{"id":"neon","name":"Neon","mode":"twilight","ui_font":"cursive","conversation_font":"mono",
            "ui_size":40,"conversation_size":-3,"corners":9,"density":"airy","motion":"bouncy","future":true,
            "dark":{"accent":"#FF00FF","glow":"#FFFFFF","text":"not a colour"}},
            "background":"builtin:paintings/elsewhere","placement":"floating","dim":0.3,"extra":[1,2]}""")
        val look = mac.look
        assertEquals(listOf(Look.Mode.ANY, Look.Face.SANS, Look.Face.MONO), listOf(look.mode, look.uiFont, look.conversationFont))
        assertEquals(listOf(18.0, 12.0, 2.0), listOf(look.uiSize, look.conversationSize, look.corners))
        assertEquals(listOf(Look.Density.REGULAR, Look.Motion.STANDARD), listOf(look.density, look.motion))
        assertEquals(0xFF00FFFFL, look.dark.accent)
        assertNull(look.dark.text)
        assertNull("art this phone hasn't got isn't drawn", mac.art)
    }

    @Test fun `a demo computer's look goes there and back`() {
        val art = ArtChoice(ArtPiece.named("builtin:ascii/braille")!!, ArtPlacement.SIDEBAR, 0.2)
        for (look in Look.builtIn) {
            val back = macLook(wireJson.encodeToString(MacLook.serializer(), MacLook.of(look, art)))
            assertEquals(look.copy(art = art.piece.spec), back.look)
            assertEquals(art, back.art)
        }
    }

    // Colours

    @Test fun `Trek keeps the app's own colours`() {
        assertEquals(LookColors.Trek, LookColors.of(Look.Trek))
    }

    @Test fun `a theme's nine colours map to the app's`() {
        val c = LookColors.of(Look.Console)
        assertEquals(0x0B0D0C to 0xF6F6F1, c.background.dark to c.background.light)
        assertEquals("grouped lists stand on the sidebar in light, the window in dark", 0xEEEEE7 to 0x0B0D0C, c.grouped.light to c.grouped.dark)
        assertEquals(listOf(0x151A18, 0x121615, 0x222A26), listOf(c.surface.dark, c.elevated.dark, c.border.dark))
        assertEquals(listOf(0xD4DDD7, 0x7C8A82), listOf(c.foreground.dark, c.muted.dark))
        assertEquals(listOf(0x6BDB9A, 0x6BDB9A, 0x06140C), listOf(c.accent.dark, c.link.dark, c.onAccent.dark))
    }

    @Test fun `no look repaints what needs you or the main button`() {
        for (look in Look.builtIn) {
            val c = LookColors.of(look)
            val t = LookColors.Trek
            assertEquals(look.id, listOf(t.ember, t.onEmber, t.emberInk), listOf(c.ember, c.onEmber, c.emberInk))
        }
    }

    @Test fun `an accent without text on it gets text that reads`() {
        val c = LookColors.of(Look(id = "mine", name = "Mine", dark = Look.Palette(accent = 0xFFE066FF), light = Look.Palette(accent = 0x1F4E99FF)))
        assertEquals(0x111111 to 0xFFFFFF, c.onAccent.dark to c.onAccent.light)
        assertEquals("what it leaves out stays Trek's", 0x0A101C, c.background.dark)
    }

    @Test fun `motion, sizes and corners scale`() {
        assertEquals(listOf(1.0, 0.75, 1.35, 1.35), Look.builtIn.map { it.motion.scale })
        assertEquals(0.0, Look.Motion.STILL.scale, 0.0)
        assertEquals(listOf(1.0, 1.0), listOf(Look.Trek.uiScale, Look.Trek.conversationScale))
        assertEquals(16 / 14.5, Look.Journal.conversationScale, 1e-9)
        assertEquals(13.0 / 14, Look.Console.uiScale, 1e-9)
    }

    // Background art

    @Test fun `every piece is in the app and named as on the computer`() {
        assertEquals(20, ArtPiece.all.map { it.spec }.toSet().size)
        val drawables = File(root, "android/app/src/main/res").listFiles()!!.filter { it.name.startsWith("drawable") }
            .flatMap { it.list()!!.toList() }.map { it.substringBefore('.') }.toSet()
        for (p in ArtPiece.all) for (name in listOf(p.asset, p.thumbnail)) assertTrue(name, name in drawables)
        assertEquals(ArtCollection.CLASSIC, ArtPiece.named("builtin:dawn")?.collection)
        assertEquals("Oxbow", ArtPiece.named("builtin:paintings/oxbow")?.name)
        assertEquals("a bare name, as the computer reads it", ArtCollection.PAINTINGS, ArtPiece.named("builtin:oxbow")?.collection)
        assertNull(ArtPiece.named("/pictures/hills.png"))
        // The computer's list, in its order (crates/trek-app/src/backgrounds.rs).
        val ids = mutableListOf<String>()
        var afterPainting = false
        for (raw in File(root, "crates/trek-app/src/backgrounds.rs").readLines()) {
            val line = raw.trim()
            if (line.startsWith("piece(\"") || afterPainting) line.split('"').getOrNull(1)?.let(ids::add)
            afterPainting = line == "painting("
        }
        assertEquals(ids, ArtPiece.all.map { it.key })
    }

    @Test fun `art shows where its placement puts it`() {
        fun choice(spec: String, placement: ArtPlacement) = ArtChoice(ArtPiece.named(spec)!!, placement, 0.0)
        val chat = choice("builtin:paintings/oxbow", ArtPlacement.CHAT)
        assertTrue(ArtSurface.entries.all { chat.shows(it) == ArtStyle.FULL })
        val ascii = choice("builtin:ascii/braille", ArtPlacement.CHAT)
        assertEquals(listOf(ArtStyle.FULL, null, null, null), ArtSurface.entries.map(ascii::shows))
        val header = choice("builtin:dawn", ArtPlacement.NEW_THREAD)
        assertEquals(listOf(ArtStyle.HEADER, null, ArtStyle.HEADER, ArtStyle.HEADER), ArtSurface.entries.map(header::shows))
    }

    @Test fun `the phone's own choice`() {
        val (look, art) = LookStore.resolve("journal", "builtin:dawn", null, "chat", 2.0)
        assertEquals(Look.Journal, look)
        assertEquals(ArtChoice(ArtPiece.named("builtin:dawn")!!, ArtPlacement.CHAT, 0.9), art)
        assertEquals("a collection says where its art goes", ArtPlacement.SIDEBAR,
            LookStore.resolve("mac", "builtin:ascii/led", null, "chat", null).second?.placement)
        val mac = MacLook.of(Look.Alpenglow, ArtChoice(ArtPiece.named("builtin:light/aurora")!!, ArtPlacement.CHAT, 0.1))
        assertEquals("aurora", LookStore.resolve("console", "mac", mac, null, null).second?.piece?.key)
        assertNull(LookStore.resolve("mac", "none", mac, null, null).second)
        assertEquals(Look.Console, LookStore.resolve("console", "mac", mac, null, null).first)
    }

    // The scrim

    @Test fun `the scrim is the least that keeps the ratio`() {
        val ground = 0x0A0A0B
        val text = 0xE4E4E7
        val a = Scrim.alpha(0xFFFFFF, ground, text, 4.5)
        fun over(alpha: Double) = Scrim.contrast(Scrim.rgb(text), Scrim.mix(Scrim.rgb(0xFFFFFF), Scrim.rgb(ground), alpha))
        assertTrue(over(a) >= 4.5 && over(a - 0.03) < 4.5)
        assertEquals("plain ground needs none", 0.0, Scrim.alpha(ground, ground, text, 4.5), 0.0)
        assertEquals(0.7, Scrim.withDim(0.4, 0.5), 1e-9)
        assertEquals(0.2, Scrim.withDim(0.0, 0.2), 1e-9)
    }

    /** Classic's extremes are pure white and black, which the most a scrim takes doesn't always cover for grey text. */
    @Test fun `text over every collection's extreme keeps its ratio`() {
        for (look in Look.builtIn) for (collection in ArtCollection.entries - ArtCollection.CLASSIC) for (dark in listOf(true, false)) {
            val c = LookColors.of(look)
            val ground = c.background.rgb(dark)
            val choice = ArtChoice(ArtPiece.all.first { it.collection == collection }, ArtPlacement.CHAT, 0.0)
            val alpha = Scrim.over(choice, dark, ground, c.foreground.rgb(dark), c.muted.rgb(dark))
            val under = Scrim.mix(Scrim.rgb(collection.extreme(dark)), Scrim.rgb(ground), alpha)
            val at = "${look.id} $collection dark=$dark"
            assertTrue(at, Scrim.contrast(Scrim.rgb(c.foreground.rgb(dark)), under) >= 4.49)
            assertTrue(at, Scrim.contrast(Scrim.rgb(c.muted.rgb(dark)), under) >= 2.99)
        }
    }
}

/** A theme's pace, on top of the phone's own setting. */
class LookPaceTest {
    @Test fun aThemesPaceIsOnTopOfThePhones() {
        var motion = Look.Motion.CALM
        var phone = 1f
        val pace = LookPace({ phone }) { motion }
        assertEquals(1.35f, pace.scaleFactor, 0.001f)
        phone = 0.5f
        motion = Look.Motion.BRISK
        assertEquals(0.375f, pace.scaleFactor, 0.001f)
        // Still leaves the moves out elsewhere: it doesn't stop what shows that work goes on.
        motion = Look.Motion.STILL
        assertEquals(0.5f, pace.scaleFactor, 0.001f)
        phone = 0f
        assertEquals(0f, pace.scaleFactor, 0f)
    }
}

/**
 * "Match your Mac" with two computers paired: a laptop (Console, with a painting), paired first,
 * and a studio computer (Trek's own look). It follows one of them, whichever answers first
 * (FollowedLookTests on the iPhone).
 */
class FollowedLookTest {
    private val console = MacLook.of(Look.Console, ArtChoice(ArtPiece.named("builtin:paintings/notch")!!, ArtPlacement.CHAT, 0.0))
    private val plain = MacLook.of(Look.Trek, null)
    private val journal = MacLook.of(Look.Journal, null)
    private val alpenglow = MacLook.of(Look.Alpenglow, null)

    private val settings = MapSettings()
    private var store = newStore()
    private var computers = listOf(LookComputer("laptop", "Laptop"), LookComputer("studio", "Studio"))
    private var picked: String? = null

    private fun newStore() = LookStore(settings) { it == "demo" }
    private fun draw() = store.follow(computers.followedLook(picked))

    private fun answers(id: String, look: MacLook?) {
        computers = computers.map { if (it.id == id) it.copy(heard = true, look = look) else it }
        draw()
    }

    private fun relaunch() {
        computers = computers.map { it.copy(heard = false, look = null) }
        store = newStore()
    }

    /** What the next launch opens in, before any computer answers. */
    private val opensIn get() = newStore().look.id

    private fun shows(id: String, opens: String = id) = assertEquals(id to opens, store.look.id to opensIn)

    @Test fun `the second computer answering first changes nothing`() {
        answers("laptop", console)
        relaunch()
        shows("console")
        answers("studio", plain)
        shows("console")
        assertEquals("builtin:paintings/notch", store.art?.piece?.spec)
        answers("laptop", console)
        shows("console")
    }

    @Test fun `only the followed one's changes come through`() {
        answers("laptop", console)
        answers("studio", alpenglow)
        shows("console")
        answers("laptop", journal)
        shows("journal")
        assertNull(store.art)
    }

    @Test fun `the followed one never answering keeps its look`() {
        answers("laptop", console)
        repeat(2) {
            relaunch()
            answers("studio", plain)
            shows("console")
        }
    }

    @Test fun `with nothing kept another stands in and isn't kept`() {
        answers("studio", journal)
        shows("journal", opens = "trek")
        assertEquals("studio", store.macHost)
        computers = listOf(computers[0], LookComputer("third", "Studio"), computers[1])
        answers("third", alpenglow)
        shows("journal", opens = "trek")
        answers("laptop", console)
        shows("console")
        assertEquals("laptop", store.macHost)
    }

    @Test fun `an old Trek that answered isn't stood in for`() {
        answers("laptop", null)
        answers("studio", journal)
        shows("trek")
        relaunch()
        answers("studio", journal)
        shows("trek")
    }

    @Test fun `unpairing the followed one follows the next, and the last one's look stays`() {
        answers("laptop", console)
        answers("studio", journal)
        computers = computers.drop(1)
        draw()
        shows("journal")
        computers = emptyList()
        draw()
        shows("journal")
    }

    @Test fun `the chooser picks which is followed`() {
        answers("laptop", console)
        answers("studio", journal)
        picked = "studio"
        draw()
        shows("journal")
        relaunch()
        answers("laptop", console)
        shows("journal")
        // One that isn't connected: the look on screen stays until it answers.
        relaunch()
        picked = "laptop"
        draw()
        assertEquals("journal" to "studio", store.look.id to store.macHost)
        answers("laptop", console)
        shows("console")
        assertEquals("not paired any more: the first again", "laptop", computers.followed("gone")?.id)
    }

    @Test fun `the demo's look never replaces a computer's`() {
        val demo = FollowedLook("demo", heard = true, look = alpenglow)
        store.follow(demo)
        shows("alpenglow")
        draw()
        shows("trek")
        answers("laptop", console)
        store.follow(demo)
        shows("alpenglow", opens = "console")
        relaunch()
        draw()
        shows("console")
    }

    @Test fun `a store keeps the last look`() {
        store.follow(FollowedLook("mac", heard = true, look = alpenglow))
        for (now in listOf(FollowedLook("mac"), FollowedLook("mac", heard = true))) {
            store.follow(now)
            shows("alpenglow")
        }
        settings.set(AppearanceKey.TREK_THEME, "journal")
        store.refresh()
        assertEquals(Look.Journal, store.look)
        assertNotNull(store.mac)
    }
}
