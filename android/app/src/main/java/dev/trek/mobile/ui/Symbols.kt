package dev.trek.mobile.ui

import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R

/**
 * The square an `ic_` drawing takes to look as large as the iPhone's symbol at [points] of text.
 * Most need 1.2 times the points; a wide symbol fills its square from side to side, so it needs more.
 */
fun symbolSize(icon: Int, points: Float): Dp = (points * (WIDE[icon] ?: 1.2f)).dp

/** One of the iPhone's symbols, sized as the iPhone sizes it: by the points of its font. */
@Composable
fun Symbol(icon: Int, points: Float, tint: Color, modifier: Modifier = Modifier, label: String? = null) =
    Icon(painterResource(icon), label, modifier.size(symbolSize(icon, points)), tint)

private val WIDE = mapOf(
    // Trek's own Lucide symbols (the iPhone's `TrekSymbol`): 1.08 times their points.
    R.drawable.lucide_list_checks to 1.08f, R.drawable.lucide_message_square to 1.08f,
    R.drawable.lucide_git_branch_plus to 1.08f, R.drawable.lucide_laptop to 1.08f,
    R.drawable.lucide_lock to 1.08f, R.drawable.lucide_file_pen to 1.08f, R.drawable.lucide_route to 1.08f,
    R.drawable.lucide_lock_open to 1.08f, R.drawable.lucide_messages_square to 1.08f,
    R.drawable.ic_arrow_down_and_line_horizontal_and_arrow_up to 1.24f,
    R.drawable.ic_arrow_up_and_line_horizontal_and_arrow_down to 1.24f,
    R.drawable.ic_battery_100percent to 1.49f,
    R.drawable.ic_brain to 1.29f,
    R.drawable.ic_bubble_left_and_bubble_right to 1.45f,
    R.drawable.ic_bubble_left_and_exclamationmark_bubble_right to 1.45f,
    R.drawable.ic_bubble_left_and_text_bubble_right to 1.45f,
    R.drawable.ic_bubble_left_and_text_bubble_right_fill to 1.45f,
    R.drawable.ic_calendar_day_timeline_left to 1.27f,
    R.drawable.ic_cellularbars to 1.29f,
    R.drawable.ic_chart_bar to 1.29f,
    R.drawable.ic_chevron_left_forwardslash_chevron_right to 1.41f,
    R.drawable.ic_circle_grid_2x1 to 1.33f,
    R.drawable.ic_clock_badge_exclamationmark_fill to 1.22f,
    R.drawable.ic_cloud to 1.22f,
    R.drawable.ic_doc_on_doc to 1.26f,
    R.drawable.ic_doc_text_magnifyingglass to 1.21f,
    R.drawable.ic_dot_radiowaves_left_and_right to 1.34f,
    R.drawable.ic_eye to 1.34f,
    R.drawable.ic_eye_slash to 1.34f,
    R.drawable.ic_folder_badge_questionmark to 1.38f,
    R.drawable.ic_hammer to 1.27f,
    R.drawable.ic_icloud to 1.26f,
    R.drawable.ic_key to 1.22f,
    R.drawable.ic_key_fill to 1.22f,
    R.drawable.ic_key_slash to 1.22f,
    R.drawable.ic_laptopcomputer to 1.45f,
    R.drawable.ic_laptopcomputer_and_iphone to 1.45f,
    R.drawable.ic_laptopcomputer_slash to 1.45f,
    R.drawable.ic_list_bullet_clipboard to 1.26f,
    R.drawable.ic_list_bullet_clipboard_fill to 1.26f,
    R.drawable.ic_macbook to 1.45f,
    R.drawable.ic_mountain_2 to 1.77f,
    R.drawable.ic_mountain_2_fill to 1.77f,
    R.drawable.ic_paintpalette to 1.22f,
    R.drawable.ic_person_2 to 1.37f,
    R.drawable.ic_person_2_fill to 1.37f,
    R.drawable.ic_person_2_wave_2 to 1.85f,
    R.drawable.ic_person_crop_circle_badge_checkmark to 1.22f,
    R.drawable.ic_photo_badge_exclamationmark to 1.42f,
    R.drawable.ic_photo_badge_plus to 1.42f,
    R.drawable.ic_photo_on_rectangle to 1.24f,
    R.drawable.ic_rectangle_3_group to 1.4f,
    R.drawable.ic_scissors to 1.3f,
    R.drawable.ic_square_and_arrow_up to 1.21f,
    R.drawable.ic_text_line_last_and_arrowtriangle_forward to 1.45f,
)
