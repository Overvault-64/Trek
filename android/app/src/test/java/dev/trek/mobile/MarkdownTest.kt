package dev.trek.mobile

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import dev.trek.mobile.demo.MARKDOWN_ANSWER
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.ui.BADGE_PREFIX
import dev.trek.mobile.ui.CODE_TAG
import dev.trek.mobile.ui.FILE_TAG
import dev.trek.mobile.ui.FileIcons
import dev.trek.mobile.ui.FileType
import dev.trek.mobile.ui.MarkdownParser
import dev.trek.mobile.ui.MdBlock
import dev.trek.mobile.ui.LenientLinks
import dev.trek.mobile.ui.isLongPicture
import dev.trek.mobile.ui.MediaLink
import dev.trek.mobile.proto.MediaChunk
import dev.trek.mobile.proto.ServerMessage
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The block parser, as the iPhone's `MarkdownParser` reads the same text. */
class MarkdownTest {
    private fun blocks(s: String) = MarkdownParser.blocks(s)
    private fun list(b: MdBlock) = (b as MdBlock.Listed).list

    /** The paragraph's text, and the links in it with what they read. */
    private fun links(src: String): Pair<String, List<Pair<String, String>>> {
        val para = blocks(src).single() as MdBlock.Paragraph
        val text = MarkdownParser.inline(para.text, SpanStyle(), SpanStyle())
        return text.text to text.getLinkAnnotations(0, text.length).map {
            text.text.substring(it.start, it.end) to (it.item as androidx.compose.ui.text.LinkAnnotation.Url).url
        }
    }

    @Test fun aLinkTitleOverTwoLinesIsStillALink() {
        // The first line ends in a space: the lines join with one, and the link stays whole.
        val want = "See the long title here" to listOf("the long title" to "https://example.com")
        assertEquals(want, links("See [the long \ntitle](https://example.com) here"))
        assertEquals(want, links("See [the long \r\ntitle](https://example.com) here"))
    }

    @Test fun taskListsAreBoxesNotText() {
        val l = list(blocks("- [x] Tests for a rotated token\n- [X] A benchmark\n- [ ] A note in `CHANGELOG.md`").single())
        assertEquals(listOf(true, true, false), l.items.map { it.task })
        assertEquals(listOf(MdBlock.Paragraph("Tests for a rotated token")), l.items[0].blocks)
        assertEquals(listOf(MdBlock.Paragraph("A note in `CHANGELOG.md`")), l.items[2].blocks)
        // Not a box: no space after it, or nothing like one.
        assertNull(list(blocks("- [x]done").single()).items.single().task)
        assertNull(list(blocks("- plain").single()).items.single().task)
    }

    @Test fun aQuotesLinesAreOneQuote() {
        val q = blocks("> A cold cache after a deploy.\n> p99 spiked for a minute.\n> Now it's served from the file.").single() as MdBlock.Quote
        assertEquals(listOf(MdBlock.Paragraph("A cold cache after a deploy. p99 spiked for a minute. Now it's served from the file.")), q.blocks)
        // A paragraph runs on without its `>`; a blank line ends the quote.
        val lazy = blocks("> one\ntwo\n\nafter")
        assertEquals(MdBlock.Quote(listOf(MdBlock.Paragraph("one two"))), lazy[0])
        assertEquals(MdBlock.Paragraph("after"), lazy[1])
        // Blocks inside: a list in a quote.
        val inner = blocks("> - a\n> - b").single() as MdBlock.Quote
        assertEquals(2, list(inner.blocks.single()).items.size)
    }

    @Test fun aFenceClosesOnlyOnItsOwnKindAndLength() {
        val b = blocks("````markdown\nReload the cache with:\n\n```sh\ntrek cache reload\n```\n````\n\nAfter.")
        assertEquals(MdBlock.Code("markdown", "Reload the cache with:\n\n```sh\ntrek cache reload\n```"), b[0])
        assertEquals(MdBlock.Paragraph("After."), b[1])
        // Tildes aren't closed by backticks; a shorter run doesn't close a longer fence.
        assertEquals(MdBlock.Code("", "```\nx", closed = false), blocks("~~~\n```\nx").single())
        assertEquals(MdBlock.Code("", "``\ny"), blocks("```\n``\ny\n```").single())
        // An info string with a backtick is code in a line, not a fence.
        assertTrue(blocks("``` a`b").single() is MdBlock.Paragraph)
    }

    @Test fun aFenceInsideAListItemKeepsItsIndentation() {
        val l = list(blocks("4. Read it back:\n\n   ```rust\n   let cache = load();\n   ```\n\n5. Drop it.").single())
        assertEquals(4, l.start)
        assertTrue(l.loose)
        assertEquals(MdBlock.Code("rust", "let cache = load();"), l.items[0].blocks[1])
        assertEquals(listOf(MdBlock.Paragraph("Drop it.")), l.items[1].blocks)
    }

    @Test fun nestedBulletsSitUnderTheirItem() {
        val l = list(blocks("3. Write the cache.\n\n   - only recent\n   - at most 10_000\n     - oldest first").single())
        val inner = list(l.items[0].blocks[1])
        assertFalse(inner.ordered)
        assertEquals(2, inner.items.size)
        assertEquals(MdBlock.Paragraph("oldest first"), list(inner.items[1].blocks[1]).items.single().blocks.single())
    }

    @Test fun aPictureIsDrawnUnderTheTextItFollows() {
        val b = blocks("The settings page after the change:\n![Settings, after](docs/screens/settings-after.png)")
        assertEquals(MdBlock.Paragraph("The settings page after the change:"), b[0])
        assertEquals(MdBlock.Images(listOf(MediaLink("Settings, after", "docs/screens/settings-after.png"))), b[1])
        // On a line of its own; on the web whatever its name; not a picture by its extension: text.
        assertTrue(blocks("![a](https://example.com/shot)").single() is MdBlock.Images)
        assertTrue(blocks("![a](notes.txt)").single() is MdBlock.Paragraph)
        assertTrue(blocks("See ![a](a.png) here").single() is MdBlock.Paragraph)
        val two = MediaLink.images("![a](<a b.png>) ![b](b.jpg \"title\")")!!
        assertEquals(listOf("a b.png", "b.jpg"), two.map { it.path })
        assertEquals("settings-after.png", MediaLink("", "file://docs/settings-after.png?x=1").label)
    }

    @Test fun aLocalPathWithSpacesIsStillAPicture() {
        val shot = MediaLink.images("![shot](/Users/a/My Shots/x 1.png)")!!.single()
        assertEquals("/Users/a/My Shots/x 1.png", shot.path)
        assertEquals("C:/My Shots/x.png", MediaLink.images("![x](C:/My Shots/x.png \"title\")")!!.single().path)
        assertEquals("1:24", dev.trek.mobile.ui.videoClock(84.0))
        assertEquals("1:02:05", dev.trek.mobile.ui.videoClock(3725.0))
        // In code, on the web, or without a space: left as written.
        assertEquals("`![x](/a b.png)`", LenientLinks.normalize("`![x](/a b.png)`"))
        assertEquals("![x](https://a.b/c d.png)", LenientLinks.normalize("![x](https://a.b/c d.png)"))
        assertEquals("![x](/a/b.png)", LenientLinks.normalize("![x](/a/b.png)"))
        assertEquals("![x](</a b.png>) and [y](</c d.txt>)", LenientLinks.normalize("![x](/a b.png) and [y](/c d.txt)"))
    }

    // The iPhone's AnswerMediaTests, case for case.
    @Test fun picturesAndVideosOnTheirOwnLines() {
        assertEquals(listOf("docs/shot.png"), MediaLink.images("![after](docs/shot.png)")?.map { it.path })
        assertEquals(2, MediaLink.images("![a](a.png) ![b](https://x.dev/b)")?.size)
        assertNull("text around it: a paragraph", MediaLink.images("See ![a](a.png)"))
        assertNull("not a picture", MediaLink.images("![a](notes.txt)"))
        assertEquals("demo", MediaLink.video("[demo](clip.mp4)")?.label)
        assertEquals("/Users/me/clip.mov", MediaLink.video("[clip.mov](file:///Users/me/clip.mov)")?.path)
        assertTrue(MediaLink.video("[demo](https://x.dev/v.webm)")?.web != null)
        assertNull(MediaLink.video("[page](https://x.dev/)"))
        assertNull(MediaLink.video("the [demo](clip.mp4) is here"))
    }

    @Test fun aPathWithSpacesIsReadWhole() {
        val icloud = "/Users/someone/Library/Mobile Documents/com~apple~CloudDocs/Trek bot characters/A wood (shipped).png"
        assertEquals(listOf(icloud), MediaLink.images("![Wooden toys]($icloud)")?.map { it.path })
        assertEquals(listOf(icloud), MediaLink.images("![Wooden toys]($icloud \"Toys\")")?.map { it.path })
        assertEquals(listOf("/a/b c.png"), MediaLink.images("![a](</a/b c.png>)")?.map { it.path })
        assertEquals(listOf("/a/b c.png"), MediaLink.images("![a](/a/b%20c.png)")?.map { it.path })
        assertEquals("/Users/me/My Movies/a (1).mov", MediaLink.video("[clip](/Users/me/My Movies/a (1).mov)")?.path)
        assertEquals("code is left alone", "`![x](/a b.png)`", LenientLinks.normalize("`![x](/a b.png)`"))
        assertEquals("[x](https://x.dev/a b)", LenientLinks.normalize("[x](https://x.dev/a b)"))
        // In running text the link stays a link, read whole.
        val text = MarkdownParser.inline("See [the toys]($icloud) and more.", SpanStyle(), SpanStyle()).text
        assertEquals("See the toys and more.", text)
    }

    @Test fun markdownMakesThemBlocks() {
        assertEquals(
            listOf(
                MdBlock.Paragraph("Here:"), MdBlock.Images(listOf(MediaLink("shot", "a.png"))),
                MdBlock.Video(MediaLink("clip", "b.mov")), MdBlock.Paragraph("Done."),
            ),
            blocks("Here:\n\n![shot](a.png)\n\n[clip](b.mov)\n\nDone."),
        )
    }

    @Test fun aPictureFromTheComputerIsAReply() {
        val reply = ServerMessage.decode(
            """{"type":"media","re":"4","thread_id":"t","path":"a.png","mime":"image/jpeg","offset":0,"total":3,"bytes_b64":"AAAA","width":1,"height":1,"cut":true}""",
        ) as ServerMessage.Reply
        val chunk = reply.read<MediaChunk>()
        assertEquals("a.png", chunk.path)
        assertEquals(true, chunk.cut)
        assertTrue(isLongPicture(400, 1200))
        assertFalse(isLongPicture(200, 1200))
        assertFalse(isLongPicture(1000, 2000))
    }

    @Test fun theDemoAnswerReadsAsOnTheIphone() {
        val b = blocks(MARKDOWN_ANSWER)
        val kinds = b.map { it::class.simpleName }
        assertEquals(MdBlock.Rule, b[0])
        // The numbered list starts at 3, the tasks are boxes, the quote is one, the fence holds its fence.
        assertEquals(3, b.filterIsInstance<MdBlock.Listed>().first().list.start)
        assertEquals(listOf(true, true, false), b.filterIsInstance<MdBlock.Listed>().last().list.items.map { it.task })
        assertEquals(1, b.count { it is MdBlock.Quote })
        assertTrue((b.single { it is MdBlock.Code } as MdBlock.Code).text.endsWith("trek cache reload\n```"))
        assertEquals("Images", kinds.last())
    }

    @Test fun headingsRulesAndSetext() {
        assertEquals(MdBlock.Heading(2, "Title"), blocks("## Title ##").single())
        assertTrue(blocks("#128 is merged").single() is MdBlock.Paragraph)
        assertEquals(MdBlock.Heading(1, "Big"), blocks("Big\n===\n").first())
        assertEquals(MdBlock.Rule, blocks("* * *").single())
    }

    @Test fun pathsInCodeAreFileChips() {
        val ink = { _: String -> Color.Red }
        val s = MarkdownParser.inline("Run `./migrate` on `cache/sessions.bin`, not `cargo test`", SpanStyle(), SpanStyle(), ink)
        assertEquals(listOf("./migrate"), s.getStringAnnotations(FILE_TAG, 0, s.length).take(1).map { it.item })
        assertEquals(1, s.getStringAnnotations(CODE_TAG, 0, s.length).size)
        assertTrue(s.getStringAnnotations("androidx.compose.foundation.text.inlineContent", 0, s.length).any { it.item == BADGE_PREFIX + "./migrate" })
        // Without ink (activity lines), code stays code.
        assertTrue(MarkdownParser.inline("`a.rs`", SpanStyle(), SpanStyle()).getStringAnnotations(FILE_TAG, 0, 6).isEmpty())
    }

    @Test fun whatReadsAsAPath() {
        for (p in listOf("CHANGELOG.md", "./migrate", "src/net/", "crates/trek-app/src", "Cargo.lock", "pnpm-lock.yaml", "a/b.rs")) assertTrue(p, FileType.looksLikePath(p))
        for (p in listOf("cargo test", "and/or", "1/2", "-v", "https://x.y/z.rs", "f(x)", "..", "SESSION_NO_CACHE", "96K")) assertFalse(p, FileType.looksLikePath(p))
    }

    @Test fun fileIconsFollowTheIphonesLookup() {
        val map = wireJson.decodeFromString<FileIcons.Map>(File("src/main/assets/file-icons.json").readText())
        assertEquals("rust", map.file("crates/trek-app/src/main.rs"))
        assertEquals("package-json", map.file("atlas-web/package.json"))
        assertEquals("pnpm-lock", map.file("pnpm-lock.yaml"))
        // A longer suffix first: `vite.config.ts` before `ts`.
        assertEquals("vite", map.file("vite.config.ts"))
        assertEquals("typescript", map.file("src/legacy/polyfills.ts"))
        assertEquals("_file", map.file("./migrate"))
        assertEquals("folder_src", map.folder("src"))
        assertEquals("folder_src_open", map.folder("crates/src/", open = true))
        assertEquals("_folder_open", map.folder("atlas-web", open = true))
        assertEquals("folder_public", map.any("public/"))
        assertEquals("fi_folder_azure_devops", FileIcons.resourceName("folder_azure-devops"))
        // Every icon the map names has its drawable, light and dark.
        val icons = map.names.values + map.suffixes.values + map.folders.values.flatMap { listOf(it, it + "_open") } + listOf("_file", "_folder", "_folder_open")
        for (icon in icons.toSet()) for (dir in listOf("drawable", "drawable-night")) {
            assertTrue("$dir/${FileIcons.resourceName(icon)}", File("src/main/res/$dir/${FileIcons.resourceName(icon)}.xml").exists())
        }
    }
}
