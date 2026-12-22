package dev.trek.mobile.ui

import android.content.res.Resources
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.imageResource
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.ArtPiece
import dev.trek.mobile.model.ArtStyle
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.Scrim
import dev.trek.mobile.ui.theme.Trek
import java.lang.ref.WeakReference

/** Each piece's picture and its small one. */
private val pictures: Map<String, Pair<Int, Int>> = mapOf(
    "classic/dawn" to (R.drawable.bg_classic_dawn to R.drawable.bg_classic_dawn_thumb),
    "classic/night" to (R.drawable.bg_classic_night to R.drawable.bg_classic_night_thumb),
    "classic/paper" to (R.drawable.bg_classic_paper to R.drawable.bg_classic_paper_thumb),
    "paintings/matterhorn" to (R.drawable.bg_paintings_matterhorn to R.drawable.bg_paintings_matterhorn_thumb),
    "paintings/kauterskill" to (R.drawable.bg_paintings_kauterskill to R.drawable.bg_paintings_kauterskill_thumb),
    "paintings/oxbow" to (R.drawable.bg_paintings_oxbow to R.drawable.bg_paintings_oxbow_thumb),
    "paintings/notch" to (R.drawable.bg_paintings_notch to R.drawable.bg_paintings_notch_thumb),
    "paintings/green-river" to (R.drawable.bg_paintings_green_river to R.drawable.bg_paintings_green_river_thumb),
    "paintings/aosta" to (R.drawable.bg_paintings_aosta to R.drawable.bg_paintings_aosta_thumb),
    "paintings/keelmen" to (R.drawable.bg_paintings_keelmen to R.drawable.bg_paintings_keelmen_thumb),
    "paintings/merced" to (R.drawable.bg_paintings_merced to R.drawable.bg_paintings_merced_thumb),
    "ascii/ramp" to (R.drawable.bg_ascii_ramp to R.drawable.bg_ascii_ramp_thumb),
    "ascii/braille" to (R.drawable.bg_ascii_braille to R.drawable.bg_ascii_braille_thumb),
    "ascii/halftone" to (R.drawable.bg_ascii_halftone to R.drawable.bg_ascii_halftone_thumb),
    "ascii/dense" to (R.drawable.bg_ascii_dense to R.drawable.bg_ascii_dense_thumb),
    "ascii/led" to (R.drawable.bg_ascii_led to R.drawable.bg_ascii_led_thumb),
    "light/streaks" to (R.drawable.bg_light_streaks to R.drawable.bg_light_streaks_thumb),
    "light/aurora" to (R.drawable.bg_light_aurora to R.drawable.bg_light_aurora_thumb),
    "light/window" to (R.drawable.bg_light_window to R.drawable.bg_light_window_thumb),
    "light/switchbacks" to (R.drawable.bg_light_switchbacks to R.drawable.bg_light_switchbacks_thumb),
)

val ArtPiece.picture: Int get() = pictures.getValue("${collection.key}/$key").first
val ArtPiece.small: Int get() = pictures.getValue("${collection.key}/$key").second

/** The art on screen, loaded once for every surface that shows a piece of it. */
private object ArtPictures {
    private var key: Any? = null
    private var held = WeakReference<ImageBitmap>(null)

    @Synchronized
    fun of(resources: Resources, id: Int): ImageBitmap {
        val asked = Triple(id, resources.configuration.uiMode, resources.configuration.densityDpi)
        held.get()?.takeIf { key == asked }?.let { return it }
        return ImageBitmap.imageResource(resources, id).also { held = WeakReference(it); key = asked }
    }
}

/** How the look's art lies behind [surface]; null when none does. */
@Composable
fun artStyle(surface: ArtSurface): ArtStyle? = Trek.drawn.art?.shows(surface)

/**
 * The art behind a surface, as the look and Settings › Appearance have it (the iPhone's
 * `ArtBackdrop`): edge to edge under the scrim its text needs, or the fading header, [height] high.
 * Nothing when no art goes there. [fullOnly]: only art edge to edge (the ground under a bar).
 */
@Composable
fun ArtBackdrop(surface: ArtSurface, height: Dp = 300.dp, fullOnly: Boolean = false, modifier: Modifier = Modifier) {
    val drawn = Trek.drawn
    val art = drawn.art ?: return
    val style = art.shows(surface) ?: return
    if (style == ArtStyle.HEADER && fullOnly) return
    val c = Trek.colors
    val resources = LocalContext.current.resources
    val picture = remember(resources, art.piece) { ArtPictures.of(resources, art.piece.picture) }
    if (style == ArtStyle.HEADER) {
        Image(
            picture, null, contentScale = ContentScale.Crop, filterQuality = FilterQuality.None,
            modifier = modifier.fillMaxWidth().height(height).fadingDown(),
        )
        return
    }
    val veil = remember(art, drawn, c.dark) {
        val k = drawn.colors
        Scrim.over(art, c.dark, k.background.rgb(c.dark), k.foreground.rgb(c.dark), k.muted.rgb(c.dark)).toFloat()
    }
    val root = LocalView.current.rootView
    // Laid out across the whole window wherever it's drawn, so the piece of it under a bar lines
    // up with the rest, and a keyboard coming up doesn't move it.
    Box(modifier.clipToBounds()) {
        Image(
            picture, null, contentScale = ContentScale.Crop, filterQuality = FilterQuality.Medium,
            modifier = Modifier.layout { measurable, room ->
                val w = maxOf(root.width, room.maxWidth)
                val h = maxOf(root.height, room.maxHeight)
                val whole = measurable.measure(Constraints.fixed(w, h))
                layout(room.maxWidth, room.maxHeight) { whole.place(0, 0) }
            }.drawWithContent {
                drawContent()
                drawRect(c.window.copy(alpha = veil))
            },
        )
    }
}

/** A picture at the top of a screen that fades into its ground. */
internal fun Modifier.fadingDown(): Modifier =
    graphicsLayer { alpha = 0.9f; compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        drawRect(Brush.verticalGradient(0f to Color.Black, 0.55f to Color.Black.copy(alpha = 0.6f), 1f to Color.Transparent), blendMode = BlendMode.DstIn)
    }
