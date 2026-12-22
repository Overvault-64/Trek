package dev.trek.mobile

import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import dev.trek.mobile.model.NoteEditing
import dev.trek.mobile.model.NoteEditing.Block
import dev.trek.mobile.model.NoteEditing.Edit
import dev.trek.mobile.ui.NoteFileRef
import dev.trek.mobile.ui.NoteInline
import dev.trek.mobile.ui.NoteLine
import dev.trek.mobile.ui.NoteLine.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The note's formatting, and how its lines read. */
class NoteEditingTest {
    @Test fun wrapsAndUnwrapsTheSelection() {
        val e = NoteEditing.wrap("make it bold", 8, 12, "**", "**")
        assertEquals("make it **bold**", e.text)
        assertEquals("bold", e.text.substring(e.start, e.end))
        assertEquals("make it bold", NoteEditing.wrap(e.text, e.start, e.end, "**", "**").text)
    }

    @Test fun nothingSelectedPutsTheCursorBetweenTheMarks() = assertEquals(Edit("a ****", 4), NoteEditing.wrap("a ", 2, 2, "**", "**"))

    @Test fun linesTurnIntoAListAndBack() {
        val e = NoteEditing.toggle("milk\nbread", 0, 10, Block.Checklist)
        assertEquals("- [ ] milk\n- [ ] bread", e.text)
        assertEquals("milk\nbread", NoteEditing.toggle(e.text, 0, e.text.length, Block.Checklist).text)
        assertEquals("1. milk\n2. bread", NoteEditing.toggle("milk\nbread", 0, 10, Block.Numbers).text)
        assertEquals("# milk", NoteEditing.toggle("milk", 0, 0, Block.Heading(1)).text)
    }

    private fun typeReturn(text: String, at: Int = text.length): Edit? {
        val new = text.substring(0, at) + "\n" + text.substring(at)
        return NoteEditing.insertedNewline(text, new, at + 1)?.let { NoteEditing.newline(new, it) }
    }

    @Test fun returnInTheMiddleOfAListCarriesItOnToo() = assertEquals(Edit("- a\n- \n- b", 6), typeReturn("- a\n- b", at = 3))

    @Test fun returnCarriesAListOn() {
        assertEquals(Edit("- milk\n- ", 9), typeReturn("- milk"))
        assertEquals(Edit("9. milk\n10. ", 12), typeReturn("9. milk"))
        assertEquals("- [x] milk\n- [ ] ", typeReturn("- [x] milk")?.text)
    }

    @Test fun returnOnAnEmptyItemEndsTheList() = assertEquals(Edit("- milk\n", 7), typeReturn("- milk\n- "))

    @Test fun returnAfterWordsOrAHeadingIsOnlyAReturn() {
        assertNull(typeReturn("milk"))
        assertNull(typeReturn("# Milk"))
        assertNull(NoteEditing.insertedNewline("ab", "abc", 3))
    }

    @Test fun ticksOnlyTheLineAsked() {
        val text = "- [ ] a\n- [ ] b"
        assertEquals("- [ ] a\n- [x] b", NoteEditing.toggleCheck(text, 1))
        assertEquals(text, NoteEditing.toggleCheck("- [ ] a\n- [x] b", 1))
        assertNull(NoteEditing.toggleCheck("words", 0))
    }

    @Test fun theTitleIsTheFirstLineWithWords() {
        assertEquals("0.3.5 release", NoteEditing.title("\n# 0.3.5 release\nmore"))
        assertEquals("Untitled", NoteEditing.title(" \n"))
    }

    @Test fun linesReadAsTheComputersPreview() {
        val lines = NoteLine.parse("# Title\n\n- [x] done\n  - deep\n2. two\n> said\n```\na\nb\n```\n---\nwords")
        assertEquals(
            listOf(Kind.Heading(1), Kind.Blank, Kind.Check(true, 0), Kind.Bullet(1), Kind.Numbered(2, 0), Kind.Quote, Kind.Code, Kind.Rule, Kind.Paragraph),
            lines.map { it.kind },
        )
        assertEquals("a\nb", lines[6].text)
        // Ticking goes by the line in the note.
        assertEquals(2, lines[2].index)
        assertEquals(11, lines.last().index)
    }

    @Test fun picturesAndFilesOnLinesOfTheirOwn() {
        val image = NoteLine.parse("![Board](attachments/a.png)").single().kind
        assertTrue(image is Kind.Images && image.images.single().path == "attachments/a.png")
        val file = NoteLine.parse("[Plan](attachments/plan.pdf)").single().kind
        assertTrue(file is Kind.File && file.file.kind == NoteFileRef.Kind.PDF && file.file.label == "Plan")
        assertEquals(Kind.Paragraph, NoteLine.parse("See [Plan](attachments/plan.pdf)").single().kind)
        // Only what's kept with the notes.
        assertNull(NoteFileRef.only("[x](attachments/../secret.txt)"))
        assertNull(NoteFileRef.only("[x](/etc/hosts)"))
        assertNull(NoteFileRef.only("[x](https://example.com/a.pdf)"))
    }

    @Test fun anUnderscoreInsideAWordStays() {
        assertEquals("my_file_name and so", NoteInline.styled("my_file_name and _so_", SpanStyle(), SpanStyle()).text)
    }

    @Test fun marksAndColoursAreStyledAndTheirTagsGone() {
        val s = NoteInline.styled("Ask **Mara** about <u>the <span style=\"color: #ef4444\">red</span></u> <mark>page</mark>", SpanStyle(), SpanStyle())
        assertEquals("Ask Mara about the red page", s.text)
        fun over(word: String) = s.spanStyles.filter { it.start <= s.text.indexOf(word) && it.end >= s.text.indexOf(word) + word.length }.map { it.item }
        assertTrue(over("Mara").any { (it.fontWeight?.weight ?: 0) >= FontWeight.SemiBold.weight })
        assertTrue(over("red").any { it.color == NoteInline.color("#ef4444") } && over("red").any { it.textDecoration == TextDecoration.Underline })
        assertTrue(over("page").any { it.background.alpha > 0f })
        assertNull(NoteInline.color("#12"))
    }
}
