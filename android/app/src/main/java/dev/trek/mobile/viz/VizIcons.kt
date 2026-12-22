package dev.trek.mobile.viz

import androidx.annotation.DrawableRes
import dev.trek.mobile.R

/** A drawing of the iPhone's symbol, and how much larger its box is than the symbol's point size. */
data class VizSymbol(@DrawableRes val drawable: Int, val factor: Float = 1.2f)

/** The icons the visualizations show, each by the iPhone's symbol in that place. */
object VizIcons {
    val BAR = VizSymbol(R.drawable.ic_chart_bar_xaxis)
    /** A kind that isn't known, or isn't written yet. */
    val CHART = VizSymbol(R.drawable.ic_chart_bar, 1.29f)
    val LINE = VizSymbol(R.drawable.ic_chart_xyaxis_line)
    val DONUT = VizSymbol(R.drawable.ic_chart_pie)
    val STATS = VizSymbol(R.drawable.ic_gauge_medium)
    val TABLE = VizSymbol(R.drawable.ic_tablecells)
    val HEATMAP = VizSymbol(R.drawable.ic_square_grid_3x3)
    val TREEMAP = VizSymbol(R.drawable.ic_rectangle_3_group, 1.4f)
    val TIMELINE = VizSymbol(R.drawable.ic_calendar_day_timeline_left, 1.27f)
    val FLOW = VizSymbol(R.drawable.ic_flowchart)
    val LAYERS = VizSymbol(R.drawable.ic_square_3_layers_3d)
    val MOCKUP = VizSymbol(R.drawable.ic_macwindow)
    val TEXT = VizSymbol(R.drawable.ic_text_alignleft)
    val MORE = VizSymbol(R.drawable.ic_ellipsis)
    val COPY = VizSymbol(R.drawable.ic_doc_on_doc, 1.26f)
    val JSON = VizSymbol(R.drawable.ic_curlybraces)
    val UP_RIGHT = VizSymbol(R.drawable.ic_arrow_up_right)
    val DOWN_RIGHT = VizSymbol(R.drawable.ic_arrow_down_right)
    val BACK = VizSymbol(R.drawable.ic_chevron_left)
    val FORWARD = VizSymbol(R.drawable.ic_chevron_right)
    val LOCK = VizSymbol(R.drawable.ic_lock_fill)
    val SEARCH = VizSymbol(R.drawable.ic_magnifyingglass)
    val PHOTO = VizSymbol(R.drawable.ic_photo)
    val CELLULAR = VizSymbol(R.drawable.ic_cellularbars, 1.29f)
    val WIFI = VizSymbol(R.drawable.ic_wifi)
    val BATTERY = VizSymbol(R.drawable.ic_battery_100percent, 1.49f)

    fun kind(kind: String?): VizSymbol = when (kind) {
        "bar" -> BAR
        "line" -> LINE
        "donut" -> DONUT
        "stats" -> STATS
        "table" -> TABLE
        "heatmap" -> HEATMAP
        "treemap" -> TREEMAP
        "timeline" -> TIMELINE
        "flow" -> FLOW
        "layers" -> LAYERS
        "mockup" -> MOCKUP
        "text" -> TEXT
        else -> CHART
    }
}
