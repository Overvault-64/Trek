package dev.trek.mobile.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.ThreadActions
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.time.LocalDate
import java.time.LocalTime
import java.time.YearMonth
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.time.temporal.WeekFields
import java.util.Locale
import kotlin.math.abs
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

/** Snooze until a time of the user's choosing: tomorrow at 9:00 to start with. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SnoozePicker(row: HostThread, actions: ThreadActions, onDismiss: () -> Unit) {
    val c = Trek.colors
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val start = remember { Clock.tomorrowMorning() }
    var day by rememberSaveable { mutableLongStateOf(start.toLocalDate().toEpochDay()) }
    var second by rememberSaveable { mutableIntStateOf(start.toLocalTime().toSecondOfDay()) }
    val date = LocalDate.ofEpochDay(day)
    val time = LocalTime.ofSecondOfDay(second.toLong())
    var closing by remember { mutableStateOf(false) }
    val at = date.atTime(time).atZone(ZoneId.systemDefault())
    val ready = at.isAfter(ZonedDateTime.now().plusMinutes(1))
    fun close(then: () -> Unit = {}) {
        // Once: the sheet takes taps until it has slid away.
        if (closing) return
        closing = true
        then()
        scope.launch { sheet.hide(); onDismiss() }
    }
    FullSheet(sheet, onDismiss, c.sheet, Modifier.testTag("snooze-picker")) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).navigationBarsPadding()) {
            SheetBar("Snooze", "Snooze", ready, onCancel = { close() }, onConfirm = { close { actions.snooze(row, at.toInstant().toEpochMilli()) } }, tag = "snooze-confirm")
            Text(
                row.thread.title, style = TrekType.subheadline, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 17.dp),
            )
            DayAndTime(date, time, { day = it.toEpochDay() }, { second = it.toSecondOfDay() }, Modifier.padding(top = 24.dp))
            Text(
                "It comes back to the inbox then, or sooner if it needs you.", style = TrekType.footnote, color = c.muted,
                modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 24.dp),
            )
        }
    }
}

/** How far ahead the calendar goes. */
private const val MONTHS = 60

/** The iPhone's calendar: a month at a time, days gone by greyed, and the time under it. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun DayAndTime(date: LocalDate, time: LocalTime, onDate: (LocalDate) -> Unit, onTime: (LocalTime) -> Unit, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val today = remember { LocalDate.now() }
    val first = remember { YearMonth.from(today) }
    val scope = rememberCoroutineScope()
    val pages = rememberPagerState(ChronoUnit.MONTHS.between(first, YearMonth.from(date)).toInt()) { MONTHS }
    val month = first.plusMonths(pages.currentPage.toLong())
    var wheels by remember { mutableStateOf(false) }
    val locale = Locale.getDefault()
    val turn by animateFloatAsState(if (wheels) 90f else 0f, label = "months")
    Column(modifier.fillMaxWidth().heightIn(min = 44.dp + WeekDays + Week * 6 + 29.dp)) {
        Row(Modifier.fillMaxWidth().height(44.dp).padding(start = 32.dp, end = 21.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.clip(CircleShape).clickable(role = Role.Button, onClickLabel = "Picks a month and year") { wheels = !wheels }.padding(8.dp).testTag("snooze-month"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.5.dp),
            ) {
                Text(month.format(DateTimeFormatter.ofPattern("LLLL yyyy", locale)), style = TrekType.headline, color = c.label)
                Symbol(R.drawable.ic_chevron_right, 14f, c.label, Modifier.graphicsLayer { rotationZ = turn })
            }
            Spacer(Modifier.weight(1f))
            if (!wheels) for ((step, icon, says) in listOf(Triple(-1, R.drawable.ic_chevron_left, "Previous month"), Triple(1, R.drawable.ic_chevron_right, "Next month"))) {
                val to = pages.currentPage + step
                val can = to in 0 until MONTHS
                Box(
                    Modifier.size(45.dp).clip(CircleShape).clickable(enabled = can, role = Role.Button) { scope.launch { pages.animateScrollToPage(to) } }
                        .semantics { contentDescription = says },
                    contentAlignment = Alignment.Center,
                ) { Symbol(icon, 20f, if (can) c.label else c.label.copy(alpha = 0.26f)) }
            }
        }
        AnimatedContent(wheels, transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "calendar") { picking ->
            if (picking) Row(Modifier.fillMaxWidth().height(WeekDays + Week * 5), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                // The wheels hold months still to come: the year's own first is the calendar's.
                fun show(m: YearMonth) = scope.launch { pages.scrollToPage(ChronoUnit.MONTHS.between(first, m).toInt().coerceIn(0, MONTHS - 1)) }
                Wheel((1..12).map { YearMonth.of(2000, it).month.getDisplayName(TextStyle.FULL_STANDALONE, locale) }, month.monthValue - 1, Modifier.width(150.dp)) { show(month.withMonth(it + 1)) }
                val years = (first.year..first.plusMonths(MONTHS - 1L).year).toList()
                Wheel(years.map { "$it" }, (month.year - first.year).coerceIn(years.indices), Modifier.width(90.dp)) { show(month.withYear(years[it])) }
            } else Column {
                val starts = WeekFields.of(locale).firstDayOfWeek
                Row(Modifier.fillMaxWidth().height(WeekDays).padding(start = 28.dp, end = 28.dp, top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    for (i in 0..6L) Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                        Text(
                            starts.plus(i).getDisplayName(TextStyle.SHORT_STANDALONE, locale).uppercase(locale), style = TrekType.inter(13f, FontWeight.SemiBold),
                            color = c.sectionName, maxLines = 1,
                        )
                    }
                }
                HorizontalPager(pages, Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) { p ->
                    val shown = first.plusMonths(p.toLong())
                    val blank = ((shown.atDay(1).dayOfWeek.value - starts.value) + 7) % 7
                    val weeks = (blank + shown.lengthOfMonth() + 6) / 7
                    Column(Modifier.fillMaxWidth().padding(horizontal = 28.dp)) {
                        for (w in 0 until weeks) Row(Modifier.fillMaxWidth().height(Week), verticalAlignment = Alignment.CenterVertically) {
                            for (d in 0..6) Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                                val n = w * 7 + d - blank + 1
                                if (n in 1..shown.lengthOfMonth()) Day(shown.atDay(n), date, today, onDate)
                            }
                        }
                    }
                }
            }
        }
        TimeRow(time, onTime)
    }
}

private val Week = 50.dp
private val WeekDays = 30.dp

@Composable
private fun Day(day: LocalDate, picked: LocalDate, today: LocalDate, onDate: (LocalDate) -> Unit) {
    val c = Trek.colors
    val on = day == picked
    val past = day.isBefore(today)
    Box(
        Modifier.size(44.dp).clip(CircleShape)
            .background(if (on) c.label else if (day == today) c.label.copy(alpha = if (c.dark) 0.14f else 0.11f) else Color.Transparent)
            .clickable(enabled = !past, role = Role.Button) { onDate(day) }
            .semantics { selected = on; contentDescription = day.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL)) },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            "${day.dayOfMonth}", style = TrekType.inter(20f, if (on) FontWeight.SemiBold else FontWeight.Normal),
            color = if (on) c.sheet else if (past) c.label.copy(alpha = if (c.dark) 0.2f else 0.15f) else c.label,
        )
    }
}

/** "Time", and what it's set to: a tap opens wheels to set it. */
@Composable
private fun TimeRow(time: LocalTime, onTime: (LocalTime) -> Unit) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().height(Week).padding(start = 37.dp, end = 28.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("Time", style = TrekType.headline, color = c.label, modifier = Modifier.weight(1f))
        Box {
            Box(
                Modifier.height(36.dp).clip(CircleShape).background(c.label.copy(alpha = if (c.dark) 0.14f else 0.07f)).clickable(role = Role.Button) { open = true }
                    .padding(horizontal = 12.dp).testTag("snooze-time"),
                contentAlignment = Alignment.Center,
            ) { Text(Clock.time(LocalDate.now().atTime(time).atZone(ZoneId.systemDefault())), style = TrekType.body, color = c.label, maxLines = 1) }
            TrekMenu(open, { open = false }) {
                Row(Modifier.width(250.dp).height(Wheeled * 5), horizontalArrangement = Arrangement.Center) {
                    val whole = Clock.hours24
                    val hours = if (whole) (0..23).toList() else (1..12).toList()
                    val afternoon = time.hour >= 12
                    val hour = if (whole) time.hour else (time.hour + 11) % 12
                    Wheel(hours.map { if (whole) "%02d".format(it) else "$it" }, hour, Modifier.width(64.dp), says = "Hour") {
                        onTime(time.withHour(if (whole) it else (it + 1) % 12 + if (afternoon) 12 else 0))
                    }
                    Wheel((0..59).map { "%02d".format(it) }, time.minute, Modifier.width(64.dp), says = "Minute") { onTime(time.withMinute(it)) }
                    if (!whole) Wheel(listOf("AM", "PM"), if (afternoon) 1 else 0, Modifier.width(64.dp), says = "AM or PM") { onTime(time.withHour(time.hour % 12 + if (it == 1) 12 else 0)) }
                }
            }
        }
    }
}

private val Wheeled = 34.dp

/** One of the iPhone's wheels: it stops on a choice, which stands on a grey band. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Wheel(items: List<String>, at: Int, modifier: Modifier = Modifier, says: String? = null, onPick: (Int) -> Unit) {
    val c = Trek.colors
    val list = rememberLazyListState(at)
    val pick by rememberUpdatedState(onPick)
    val now by rememberUpdatedState(at)
    val scope = rememberCoroutineScope()
    val near by remember {
        derivedStateOf {
            val info = list.layoutInfo
            val middle = (info.viewportStartOffset + info.viewportEndOffset) / 2
            info.visibleItemsInfo.minByOrNull { abs(it.offset + it.size / 2 - middle) }?.index ?: at
        }
    }
    var picks by remember { mutableIntStateOf(0) }
    LaunchedEffect(list) {
        snapshotFlow { list.isScrollInProgress to near }.distinctUntilChanged().collect { (moving, i) ->
            if (!moving && i != now) {
                pick(i)
                picks++
            }
        }
    }
    // Back to what's set, where that isn't what it stopped on: a month gone by, say.
    LaunchedEffect(at, picks) {
        repeat(4) { withFrameNanos {} }
        if (!list.isScrollInProgress && near != now) list.animateScrollToItem(now)
    }
    Box(modifier.height(Wheeled * 5).semantics { says?.let { contentDescription = "$it, ${items[at]}" } }, contentAlignment = Alignment.Center) {
        Box(Modifier.fillMaxWidth().padding(horizontal = 2.dp).height(Wheeled).clip(RoundedCornerShape(9.dp)).background(c.label.copy(alpha = 0.07f)))
        LazyColumn(
            Modifier.height(Wheeled * 5).fillMaxWidth(), list, contentPadding = PaddingValues(vertical = Wheeled * 2), flingBehavior = rememberSnapFlingBehavior(list),
        ) {
            items(items.size) { i ->
                Box(
                    Modifier.fillMaxWidth().height(Wheeled).graphicsLayer { alpha = when (abs(i - near)) { 0 -> 1f; 1 -> 0.45f; else -> 0.2f } }
                        .clickable(remember { MutableInteractionSource() }, null) { scope.launch { list.animateScrollToItem(i) } },
                    contentAlignment = Alignment.Center,
                ) { Text(items[i], style = TrekType.inter(20f), color = c.label, maxLines = 1) }
            }
        }
    }
}
