package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.MediaChunk
import dev.trek.mobile.proto.NoteAsset
import dev.trek.mobile.proto.NoteAssetRequest
import dev.trek.mobile.proto.NoteFileChunk
import dev.trek.mobile.proto.NoteFileRequest
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** A line of a note, as the preview draws it. [index]: the first line it came from (0-based), for ticking boxes. */
data class NoteLine(val index: Int, val kind: Kind, val text: String = "") {
    sealed interface Kind {
        data object Blank : Kind
        data object Paragraph : Kind
        data object Quote : Kind
        data object Code : Kind
        data object Rule : Kind
        data class Heading(val level: Int) : Kind
        data class Bullet(val indent: Int) : Kind
        data class Numbered(val n: Int, val indent: Int) : Kind
        data class Check(val done: Boolean, val indent: Int) : Kind
        /** A line of nothing but pictures. */
        data class Images(val images: List<MediaLink>) : Kind
        /** A line that's only a link to a file kept with the notes: `[name](attachments/…)`. */
        data class File(val file: NoteFileRef) : Kind
    }

    companion object {
        fun parse(body: String): List<NoteLine> {
            val out = mutableListOf<NoteLine>()
            var fence: Pair<Int, MutableList<String>>? = null
            fun close(f: Pair<Int, List<String>>) = out.add(NoteLine(f.first, Kind.Code, f.second.joinToString("\n")))
            for ((i, raw) in body.split("\n").withIndex()) {
                val s = raw.trim(' ', '\t', '\r')
                val open = fence
                if (s.startsWith("```")) {
                    if (open != null) close(open)
                    fence = if (open != null) null else i to mutableListOf()
                    continue
                }
                if (open != null) { open.second.add(raw); continue }
                val indent = raw.takeWhile { it == ' ' || it == '\t' }.sumOf { (if (it == '\t') 2 else 1).toInt() } / 2
                out.add(line(i, s, indent))
            }
            fence?.let(::close)
            return out
        }

        private val heading = Regex("""(#{1,6})\s+(.*)""")
        private val check = Regex("""[-*+]\s+\[([ xX])\]\s?(.*)""")
        private val bullet = Regex("""[-*+]\s+(.*)""")
        private val numbered = Regex("""(\d+)[.)]\s+(.*)""")
        private val quote = Regex(""">\s?(.*)""")

        private fun line(i: Int, s: String, indent: Int): NoteLine {
            if (s.isEmpty()) return NoteLine(i, Kind.Blank)
            if (s == "---" || s == "***") return NoteLine(i, Kind.Rule)
            if (s.startsWith("![")) NoteFileRef.images(s)?.let { return NoteLine(i, Kind.Images(it), s) }
            if (s.startsWith("[")) NoteFileRef.only(s)?.let { return NoteLine(i, Kind.File(it), s) }
            heading.matchEntire(s)?.let { return NoteLine(i, Kind.Heading(it.groupValues[1].length), it.groupValues[2]) }
            check.matchEntire(s)?.let { return NoteLine(i, Kind.Check(it.groupValues[1] != " ", indent), it.groupValues[2]) }
            bullet.matchEntire(s)?.let { return NoteLine(i, Kind.Bullet(indent), it.groupValues[1]) }
            numbered.matchEntire(s)?.let { return NoteLine(i, Kind.Numbered(it.groupValues[1].toIntOrNull() ?: 1, indent), it.groupValues[2]) }
            quote.matchEntire(s)?.let { return NoteLine(i, Kind.Quote, it.groupValues[1]) }
            return NoteLine(i, Kind.Paragraph, s)
        }
    }
}

/** A file kept with the notes, linked on a line of its own: `[name](attachments/<file>)`. */
data class NoteFileRef(val name: String, val path: String) {
    enum class Kind { PDF, VIDEO, OTHER }

    val ext: String get() = path.substringAfterLast('/').substringAfterLast('.', "").lowercase()

    /** What it shows as: a PDF's first page, a video's poster, else a chip. */
    val kind: Kind
        get() = when (ext) {
            "pdf" -> Kind.PDF
            in MediaLink.videoExtensions -> Kind.VIDEO
            else -> Kind.OTHER
        }

    /** Its link text, else its file's name. */
    val label: String get() = name.trim().ifEmpty { path.substringAfterLast('/') }

    companion object {
        private val link = Regex("""\[([^\]\n]*)\]\(\s*(?:<([^>\n]+)>|([^)\s]+))(?:\s+"[^"\n]*")?\s*\)""")
        private val image = Regex("""!\[([^\]\n]*)\]\(\s*(?:<([^>\n]+)>|([^)\s]+))(?:\s+"[^"\n]*")?\s*\)""")

        private fun MatchResult.at() = (groups[2]?.value ?: groups[3]?.value.orEmpty()).removePrefix("./")

        /** A path kept with the notes: only those does the computer send. */
        fun isKept(path: String) = path.startsWith("attachments/") && ".." !in path

        /** The file a line links, when the line is that link and nothing else, and the link is to a file kept with the notes. */
        fun only(line: String): NoteFileRef? {
            val m = link.matchEntire(LenientLinks.normalize(line)) ?: return null
            val path = m.at()
            val file = path.removePrefix("attachments/")
            if (file == path || file.isEmpty() || file.startsWith(".") || "/" in file || ".." in file) return null
            return NoteFileRef(m.groupValues[1], path)
        }

        /** The pictures on a line that's nothing but pictures, else null: any link will do, as a note draws them all. */
        fun images(line: String): List<MediaLink>? {
            val s = LenientLinks.normalize(line)
            val found = image.findAll(s).map { MediaLink(it.groupValues[1], it.at()) }.toList()
            return found.takeIf { it.isNotEmpty() && s.replace(image, "").isBlank() }
        }
    }
}

/** Inline markdown with the HTML the computer's notes use for colour, highlights and underline. */
object NoteInline {
    private const val OPEN = '\uE000'
    private const val CLOSE = '\uE001'
    private const val FIRST = 0xE100
    private val tag = Regex("""<(/?)(span|mark|u)((?:\s[^>]*)?)>""", RegexOption.IGNORE_CASE)

    /**
     * The tags are swapped for private-use characters before the markdown is read, so emphasis may
     * run across them; the characters are then taken out again, styling what's between.
     */
    fun styled(line: String, code: SpanStyle, link: SpanStyle): AnnotatedString {
        val styles = mutableListOf<SpanStyle>()
        val source = tag.replace(line) { m ->
            if (m.groupValues[1].isEmpty()) {
                styles.add(style(m.groupValues[2].lowercase(), m.groupValues[3]))
                // The style's number rides along after the marker.
                "$OPEN${(FIRST + styles.size - 1).toChar()}"
            } else "$CLOSE"
        }
        val parsed = MarkdownParser.inline(LenientLinks.normalize(source), code, link)
        if (styles.isEmpty() && CLOSE !in parsed) return parsed
        return buildAnnotatedString {
            val open = ArrayDeque<SpanStyle>()
            var from = 0
            fun flush(to: Int) {
                if (to <= from) return
                fun put(depth: Int) {
                    if (depth == open.size) append(parsed.subSequence(from, to)) else withStyle(open[depth]) { put(depth + 1) }
                }
                put(0)
            }
            var i = 0
            while (i < parsed.length) {
                when (parsed[i]) {
                    OPEN -> {
                        flush(i)
                        styles.getOrNull((parsed.getOrNull(i + 1)?.code ?: 0) - FIRST)?.let { open.addLast(it); i++ }
                        from = i + 1
                    }
                    CLOSE -> {
                        flush(i)
                        open.removeLastOrNull()
                        from = i + 1
                    }
                }
                i++
            }
            flush(parsed.length)
        }
    }

    private fun style(tag: String, attributes: String): SpanStyle = when (tag) {
        "u" -> SpanStyle(textDecoration = TextDecoration.Underline)
        "mark" -> SpanStyle(background = value("background(?:-color)?", attributes)?.let(::color) ?: Color(0xFFFACC15).copy(alpha = 0.32f))
        else -> SpanStyle(color = value("color", attributes)?.let(::color) ?: Color.Unspecified)
    }

    /** A CSS property's value in a `style="…"` attribute. */
    private fun value(property: String, attributes: String): String? =
        Regex("""(?:^|[\s;"'])$property\s*:\s*([^;"']+)""", RegexOption.IGNORE_CASE).find(attributes)?.groupValues?.get(1)?.trim()

    private val named = mapOf(
        "red" to 0xEF4444, "orange" to 0xF97316, "yellow" to 0xEAB308, "green" to 0x22C55E, "teal" to 0x14B8A6,
        "blue" to 0x3B82F6, "purple" to 0xA855F7, "pink" to 0xEC4899, "gray" to 0x9CA3AF, "grey" to 0x9CA3AF,
    )

    /** `#rgb`, `#rrggbb`, `#rrggbbaa`, or one of the computer's colour names. */
    fun color(css: String): Color? {
        val s = css.lowercase()
        named[s]?.let { return Color(0xFF000000 or it.toLong()) }
        if (!s.startsWith("#")) return null
        val digits = s.drop(1).let { d -> if (d.length == 3 || d.length == 4) d.map { "$it$it" }.joinToString("") else d }
        if (digits.any { it !in '0'..'9' && it !in 'a'..'f' }) return null
        return when (digits.length) {
            6 -> Color(0xFF000000 or digits.toLong(16))
            8 -> digits.toLong(16).let { v -> Color(0xFF000000 or (v shr 8)).copy(alpha = (v and 0xFF) / 255f) }
            else -> null
        }
    }
}

/** Whatever a link's encoding hid, nothing but what's kept with the notes is asked for. */
private fun keptOnly(path: String) {
    if (!NoteFileRef.isKept(path)) throw RequestFailed("That file isn't kept with your notes", "not_found")
}

/** Where a note's pictures come from: its computer, when it sends them. */
internal fun notePictures(model: AppModel, hostId: String, noteId: String, features: List<String>) =
    ThreadMedia("$hostId:notes", noteId, Feature.NOTE_IMAGES in features, NoteFileRef::isKept) { m ->
        keptOnly(m.path)
        val a = model.ask(hostId, NoteAssetRequest(noteId, m.path, m.maxPx, m.long)).read<NoteAsset>()
        MediaChunk(path = a.path, mime = a.mime, bytes_b64 = a.data, width = a.width, height = a.height, cut = a.cut)
    }

/** Where the other files kept with the notes come from, a piece at a time. */
internal fun noteFiles(model: AppModel, hostId: String, features: List<String>) =
    ThreadMedia("$hostId:notes", "", Feature.NOTE_FILES in features, NoteFileRef::isKept) { m ->
        keptOnly(m.path)
        val f = model.ask(hostId, NoteFileRequest(m.path, m.offset, m.length ?: ThreadFiles.PIECE)).read<NoteFileChunk>()
        MediaChunk(path = f.path, mime = f.mime, offset = f.offset, total = f.total, bytes_b64 = f.bytes_b64)
    }

/**
 * A note as it reads, line by line as the computer's preview draws it: headings, bullets, numbered
 * and check lists, quotes, code, inline marks with colours, pictures on lines of their own (a tap
 * shows them full screen, stepping through the note's others) and the files kept with the notes.
 * Ticking a box changes that line in the note.
 */
@Composable
fun NoteMarkdown(text: String, pictures: ThreadMedia?, files: ThreadMedia?, modifier: Modifier = Modifier, size: Float = 17f, onToggle: ((Int) -> Unit)? = null) {
    val lines = remember(text) { NoteLine.parse(text) }
    // What the viewer can show: not a picture only the computer can open.
    val gallery = remember(lines) { lines.flatMap { (it.kind as? NoteLine.Kind.Images)?.images.orEmpty() }.filter { it.web != null || NoteFileRef.isKept(it.path) } }
    var viewing by remember { mutableStateOf<Int?>(null) }
    CompositionLocalProvider(LocalThreadMedia provides pictures) {
        Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(7.dp)) {
            for (line in lines) when (val k = line.kind) {
                is NoteLine.Kind.Images -> for (image in k.images) Box(Modifier.padding(vertical = 4.dp)) {
                    AnswerImage(image, tallest = 320.dp) { viewing = gallery.indexOf(image).takeIf { it >= 0 } }
                }
                is NoteLine.Kind.File -> CompositionLocalProvider(LocalThreadMedia provides files) {
                    Box(Modifier.padding(vertical = 4.dp)) { NoteFileCard(k.file) }
                }
                else -> Line(line, size, onToggle)
            }
        }
        viewing?.let { start -> PictureViewer(gallery, start) { viewing = null } }
    }
}

@Composable
private fun Line(line: NoteLine, s: Float, onToggle: ((Int) -> Unit)?) {
    val c = Trek.colors
    when (val k = line.kind) {
        NoteLine.Kind.Blank -> Spacer(Modifier.height((s * 0.2f).dp))
        is NoteLine.Kind.Heading -> Inline(
            line.text, s * when (k.level) { 1 -> 1.4f; 2 -> 1.2f; else -> 1.08f }, FontWeight.Bold,
            modifier = Modifier.padding(top = if (k.level == 1) 4.dp else 2.dp).semantics { heading() },
        )
        NoteLine.Kind.Paragraph -> Inline(line.text, s)
        is NoteLine.Kind.Bullet -> Row(Modifier.padding(start = (k.indent * 18 + 4).dp), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            // Its foot 0.28 of the text over the baseline.
            val foot = with(LocalDensity.current) { (s * 0.28f).dp.roundToPx() }
            Box(Modifier.alignBy { it.measuredHeight + foot }.size(5.dp).clip(CircleShape).background(c.text.copy(alpha = 0.55f)))
            Inline(line.text, s, modifier = Modifier.alignBy(FirstBaseline))
        }
        is NoteLine.Kind.Numbered -> Row(Modifier.padding(start = (k.indent * 18).dp), horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            Text("${k.n}.", style = TrekType.inter(s).copy(fontFeatureSettings = TrekType.tabular), color = c.muted, modifier = Modifier.alignBy(FirstBaseline))
            Inline(line.text, s, modifier = Modifier.alignBy(FirstBaseline))
        }
        is NoteLine.Kind.Check -> Row(Modifier.padding(start = (k.indent * 18).dp), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            // The box is a mark's size; its touch reaches past it.
            Box(
                Modifier.alignBy { (it.measuredHeight * 0.8f).toInt() }.reach(symbolSize(R.drawable.ic_circle, s * 1.05f), 40.dp)
                    .then(
                        if (onToggle == null) Modifier
                        else Modifier.clickable(remember { MutableInteractionSource() }, null, role = Role.Checkbox) { onToggle(line.index) },
                    )
                    .semantics {
                        contentDescription = if (k.done) "Done" else "Not done"
                        role = Role.Checkbox
                        toggleableState = ToggleableState(k.done)
                    },
                contentAlignment = androidx.compose.ui.Alignment.Center,
            ) { Symbol(if (k.done) R.drawable.ic_checkmark_circle_fill else R.drawable.ic_circle, s * 1.05f, if (k.done) c.done else c.muted) }
            Inline(line.text, s, color = if (k.done) c.muted else c.text, struck = k.done, modifier = Modifier.alignBy(FirstBaseline))
        }
        NoteLine.Kind.Quote -> Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.width(3.dp).fillMaxHeight().clip(RoundedCornerShape(1.5.dp)).background(c.text.copy(alpha = 0.2f)))
            Inline(line.text, s, color = c.muted)
        }
        NoteLine.Kind.Code -> Box(Modifier.clip(RoundedCornerShape(12.dp)).background(c.text.copy(alpha = 0.05f)).horizontalScroll(rememberScrollState())) {
            Text(line.text, style = TrekType.mono(s * 0.8f), color = c.text, modifier = Modifier.padding(12.dp))
        }
        NoteLine.Kind.Rule -> Box(Modifier.padding(vertical = 4.dp).fillMaxWidth().height(0.5.dp).background(c.text.copy(alpha = 0.18f)))
        is NoteLine.Kind.Images, is NoteLine.Kind.File -> Unit
    }
}

@Composable
private fun Inline(text: String, size: Float, weight: FontWeight = FontWeight.Normal, color: Color = Trek.colors.label, struck: Boolean = false, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val code = SpanStyle(fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium, fontSize = (size * 0.86f).sp)
    val link = SpanStyle(color = c.link)
    val styled = remember(text, size, c.dark) { NoteInline.styled(text, code, link) }
    CodeChipText(
        styled, modifier = modifier,
        style = TrekType.inter(size, weight, extraLine = 2f).copy(color = color, textDecoration = if (struck) TextDecoration.LineThrough else null),
    )
}
