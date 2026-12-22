package dev.trek.mobile.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.ThreadActions
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.Section
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.ZonedDateTime
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** What swiping a row one way uncovers. */
class SwipeAction(val label: String, val icon: Int, val color: Color, val run: () -> Unit)

/** The swipes' colours that aren't a state: the iPhone's `Trek.sky`, `Trek.teal` and indigo. */
@Composable private fun sky() = if (Trek.colors.dark) Color(0xFF5AA9FF) else Color(0xFF2B6CC4)
@Composable private fun teal() = if (Trek.colors.dark) Color(0xFF2DD4BF) else Color(0xFF0F766E)
@Composable private fun indigo() = if (Trek.colors.dark) Color(0xFF5E5CE6) else Color(0xFF5856D6)

/** A row's swipes: read or unread from the leading edge; snooze or wake from the trailing one. */
@Composable
fun rowSwipes(row: HostThread, actions: ThreadActions, onSnooze: () -> Unit): Pair<SwipeAction?, SwipeAction?> {
    val t = row.thread
    val leading = when {
        t.unseen -> SwipeAction("Read", R.drawable.lucide_check, Trek.colors.done) { actions.markRead(row) }
        actions.serves(row, Feature.MARK_UNREAD) -> SwipeAction("Unread", R.drawable.lucide_circle_dot, sky()) { actions.markUnread(row) }
        else -> null
    }
    val trailing = when {
        !actions.serves(row, Feature.SNOOZE) -> null
        t.sectionKind == Section.SNOOZED -> SwipeAction("Wake", R.drawable.lucide_sun, teal()) { actions.wake(row) }
        else -> SwipeAction("Snooze", R.drawable.moon_zzz, indigo(), onSnooze)
    }
    return leading to trailing
}

private enum class Side { LEADING, TRAILING }

/**
 * A row that slides under the finger to uncover its action, as a list's rows do on the iPhone: let
 * go part way and the button stays out to tap; carry on across and it's done. One row at a time
 * (`open`, by key). A screen reader gets the same actions by name ([swipesByName]).
 */
@Composable
fun SwipeRow(key: String, open: MutableState<String?>, leading: SwipeAction?, trailing: SwipeAction?, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val view = LocalView.current
    val density = LocalDensity.current
    val rest = with(density) { 76.dp.toPx() }
    val offset = remember(key) { Animatable(0f) }
    var width by remember { mutableIntStateOf(1) }
    var armed by remember { mutableStateOf(false) }
    fun settle(to: Float, speed: Float = 0f) = scope.launch { offset.animateTo(to, spring(dampingRatio = 0.9f, stiffness = 500f), speed) }
    fun run(a: SwipeAction) {
        open.value = null
        settle(0f)
        a.run()
    }
    // Another row opened, or the list scrolled: this one closes.
    LaunchedEffect(open.value) { if (open.value != key && offset.value != 0f) settle(0f) }
    // Where the finger has it, added up here: the drawn offset follows a moment later.
    val finger = remember(key) { floatArrayOf(0f) }
    val drag = rememberDraggableState { d ->
        val to = (finger[0] + d).coerceIn(if (trailing != null) -width.toFloat() else 0f, if (leading != null) width.toFloat() else 0f)
        finger[0] = to
        // Past here, letting go does it: felt once each way.
        val now = abs(to) > width * FULL
        if (now != armed) {
            armed = now
            Haptics.tick(view)
        }
        scope.launch { offset.snapTo(to) }
    }
    Box(
        Modifier.fillMaxWidth().onSizeChanged { width = it.width.coerceAtLeast(1) }
            .draggable(
                drag, Orientation.Horizontal, enabled = leading != null || trailing != null,
                reverseDirection = LocalLayoutDirection.current == LayoutDirection.Rtl,
                onDragStarted = {
                    finger[0] = offset.value
                    open.value = key
                },
                onDragStopped = { speed ->
                    val x = finger[0]
                    val action = if (x > 0) leading else trailing
                    armed = false
                    when {
                        action != null && abs(x) > width * FULL -> run(action)
                        action != null && (abs(x) > rest / 2 || abs(speed) > 900 && speed * x > 0) -> settle(if (x > 0) rest else -rest, speed)
                        else -> {
                            open.value = null
                            settle(0f, speed)
                        }
                    }
                },
            ),
    ) {
        val x = offset.value
        if (x != 0f) (if (x > 0) leading else trailing)?.let { a ->
            Uncovered(a, with(density) { abs(x).toDp() }, if (x > 0) Side.LEADING else Side.TRAILING) { run(a) }
        }
        Box(Modifier.offset { IntOffset(offset.value.roundToInt(), 0) }) { content() }
    }
}

/** The swipes, by name, for a screen reader: on the row itself, which is what it lands on. */
fun Modifier.swipesByName(leading: SwipeAction?, trailing: SwipeAction?): Modifier {
    val named = listOfNotNull(leading, trailing).map { a -> CustomAccessibilityAction(a.label) { a.run(); true } }
    return if (named.isEmpty()) this else semantics { customActions = named }
}

/** How far across a row the finger goes for the action to run by itself. */
private const val FULL = 0.55f

@Composable
private fun androidx.compose.foundation.layout.BoxScope.Uncovered(a: SwipeAction, room: androidx.compose.ui.unit.Dp, side: Side, onClick: () -> Unit) {
    Box(
        Modifier.matchParentSize().clearAndSetSemantics {},
        contentAlignment = if (side == Side.LEADING) Alignment.CenterStart else Alignment.CenterEnd,
    ) {
        Box(
            Modifier.width(room).padding(horizontal = 8.dp).fillMaxHeight().padding(vertical = 3.dp).clip(CircleShape).background(a.color)
                .clickable(role = Role.Button, onClick = onClick),
            contentAlignment = Alignment.Center,
        ) { if (room > 44.dp) Icon(painterResource(a.icon), null, tint = Color.White, modifier = Modifier.size(20.dp)) }
    }
}

/** A row of a menu: its words, then its symbol, red for what stops or deletes. */
@Composable
internal fun MenuRow(text: String, icon: Int? = null, danger: Boolean = false, onClick: () -> Unit) {
    val c = Trek.colors
    val ink = if (danger) c.failed else c.text
    DropdownMenuItem(
        text = { Text(text, style = TrekType.body, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = {
            if (icon != null) Icon(painterResource(icon), null, tint = ink, modifier = Modifier.size(19.dp))
        },
        onClick = onClick,
    )
}

/** Trek's menus: a raised card with round corners. */
@Composable
internal fun TrekMenu(open: Boolean, onDismiss: () -> Unit, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    DropdownMenu(open, onDismiss, shape = RoundedCornerShape(18.dp), containerColor = Trek.colors.raised, border = BorderStroke(0.75.dp, Trek.colors.border), content = content)
}

/** A row of the list's menu: a tick's place, a symbol if it has one, its words. [on] null: it isn't a choice. */
@Composable
internal fun CheckRow(text: String, on: Boolean?, icon: Int? = null, onClick: () -> Unit) {
    val c = Trek.colors
    DropdownMenuItem(
        text = { Text(text, style = TrekType.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(17.dp)) { if (on == true) Icon(painterResource(R.drawable.lucide_check), null, tint = c.text) }
                if (icon != null) Icon(painterResource(icon), null, tint = c.text, modifier = Modifier.size(20.dp))
            }
        },
        onClick = onClick,
        modifier = if (on != null) Modifier.semantics { selected = on } else Modifier,
    )
}

/** A thread's long-press menu: what its computer serves of Trek's own thread menu. */
@Composable
fun RowMenu(
    row: HostThread, open: Boolean, actions: ThreadActions, onDismiss: () -> Unit,
    onPickTime: () -> Unit, onDelete: () -> Unit,
) {
    val t = row.thread
    val clipboard = LocalClipboardManager.current
    var snoozing by remember { mutableStateOf(false) }
    // Back to the first page as it opens, not as it closes: it would show for the fade out.
    LaunchedEffect(open) { if (open) snoozing = false }
    fun pick(run: () -> Unit) {
        onDismiss()
        run()
    }
    val snoozed = t.sectionKind == Section.SNOOZED
    TrekMenu(open, onDismiss) {
        if (snoozing) {
            // The iPhone's submenu, in the menu's own place: Android's menus don't nest.
            MenuRow(if (snoozed) "Snoozed" else "Snooze", R.drawable.lucide_chevron_left) { snoozing = false }
            HorizontalDivider(color = Trek.colors.border)
            for (p in SnoozePreset.entries) MenuRow(p.label) { pick { actions.snooze(row, p) } }
            MenuRow("Pick a time…", R.drawable.lucide_calendar) { pick(onPickTime) }
            if (snoozed) {
                HorizontalDivider(color = Trek.colors.border)
                MenuRow("Wake now", R.drawable.lucide_sun) { pick { actions.wake(row) } }
            }
            return@TrekMenu
        }
        MenuRow("Copy title", R.drawable.lucide_copy) { pick { clipboard.setText(AnnotatedString(t.title)) } }
        if (t.runState == RunState.WORKING) MenuRow("Stop", R.drawable.lucide_square_fill, danger = true) { pick { actions.stop(row) } }
        if (t.sectionKind == Section.SETTLED) MenuRow("Back to the inbox", R.drawable.lucide_inbox) { pick { actions.unsettle(row) } }
        else if (t.sectionKind != Section.PINNED) MenuRow("Settle", R.drawable.lucide_circle_check) { pick { actions.settle(row) } }
        if (actions.serves(row, Feature.SNOOZE)) MenuRow(if (snoozed) "Snoozed" else "Snooze", R.drawable.moon_zzz) { snoozing = true }
        if (t.unseen) MenuRow("Mark read", R.drawable.lucide_circle_check) { pick { actions.markRead(row) } }
        else if (actions.serves(row, Feature.MARK_UNREAD)) MenuRow("Mark unread", R.drawable.lucide_circle) { pick { actions.markUnread(row) } }
        if (actions.serves(row, Feature.REGENERATE_TITLE)) MenuRow("Regenerate title", R.drawable.lucide_sparkles) { pick { actions.regenerateTitle(row) } }
        if (actions.serves(row, Feature.DELETE)) {
            HorizontalDivider(color = Trek.colors.border)
            MenuRow("Delete…", R.drawable.lucide_trash_2, danger = true) { pick(onDelete) }
        }
    }
}

/** The snooze choices a swipe asks for: the computer's presets, or a time of one's own. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SnoozeChoice(row: HostThread, actions: ThreadActions, onPickTime: () -> Unit, onDismiss: () -> Unit) {
    val c = Trek.colors
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.raised) {
        Column(Modifier.fillMaxWidth().padding(bottom = 20.dp).testTag("snooze-choice"), horizontalAlignment = Alignment.CenterHorizontally) {
            Text("Snooze", style = TrekType.headline, color = c.text, modifier = Modifier.semantics { heading() })
            Text(row.thread.title, style = TrekType.footnote, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 24.dp, vertical = 4.dp))
            for (p in SnoozePreset.entries) Choice(p.label) { onDismiss(); actions.snooze(row, p) }
            Choice("Pick a time…") { onDismiss(); onPickTime() }
        }
    }
}

@Composable
private fun Choice(text: String, onClick: () -> Unit) {
    Box(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 24.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = TrekType.body, color = Trek.colors.text) }
}

/** Snooze until a time of the user's choosing: tomorrow at 9:00 to start with. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SnoozePicker(row: HostThread, actions: ThreadActions, onDismiss: () -> Unit) {
    val c = Trek.colors
    val zone = ZoneId.systemDefault()
    val start = remember { Clock.tomorrowMorning() }
    val today = remember { LocalDate.now() }
    // The calendar counts days in UTC, whatever the phone's time zone.
    val days = rememberDatePickerState(
        initialSelectedDateMillis = start.toLocalDate().atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
        yearRange = today.year..today.year + 5,
        selectableDates = object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long) = !day(utcTimeMillis).isBefore(today)
            override fun isSelectableYear(year: Int) = year >= today.year
        },
    )
    val time = rememberTimePickerState(start.hour, start.minute, Clock.hours24)
    var pickingTime by remember { mutableStateOf(false) }
    val at: ZonedDateTime? = days.selectedDateMillis?.let { day(it).atTime(LocalTime.of(time.hour, time.minute)).atZone(zone) }
    val ready = at != null && at.isAfter(ZonedDateTime.now().plusMinutes(1))
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.raised) {
        Column(Modifier.fillMaxWidth().testTag("snooze-picker").verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("Cancel", style = TrekType.body, color = c.text, modifier = Modifier.clip(CircleShape).clickable(role = Role.Button, onClick = onDismiss).padding(8.dp))
                Text("Snooze", style = TrekType.headline, color = c.text, textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.weight(1f).semantics { heading() })
                Text(
                    "Snooze", style = TrekType.headline, color = if (ready) c.text else c.muted.copy(alpha = 0.6f),
                    modifier = Modifier.clip(CircleShape).clickable(enabled = ready, role = Role.Button) {
                        at?.let { actions.snooze(row, it.toInstant().toEpochMilli()) }
                        onDismiss()
                    }.padding(8.dp).testTag("snooze-confirm"),
                )
            }
            Text(row.thread.title, style = TrekType.subheadline, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
            DatePicker(
                days, title = null, headline = null, showModeToggle = false,
                colors = DatePickerDefaults.colors(
                    containerColor = Color.Transparent, selectedDayContainerColor = c.text, selectedDayContentColor = c.window,
                    todayDateBorderColor = c.muted, todayContentColor = c.text, dayContentColor = c.text, weekdayContentColor = c.muted,
                ),
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Until", style = TrekType.body, color = c.text, modifier = Modifier.weight(1f))
                Text(
                    Clock.time(start.with(LocalTime.of(time.hour, time.minute))), style = TrekType.body, color = c.text,
                    modifier = Modifier.clip(CircleShape).background(c.text.copy(alpha = 0.08f)).clickable(role = Role.Button) { pickingTime = true }
                        .padding(horizontal = 14.dp, vertical = 8.dp).testTag("snooze-time"),
                )
            }
            Text("It comes back to the inbox then, or sooner if it needs you.", style = TrekType.footnote, color = c.muted)
        }
    }
    if (pickingTime) AlertDialog(
        onDismissRequest = { pickingTime = false }, containerColor = c.raised,
        confirmButton = { TextButton({ pickingTime = false }) { Text("Done", style = TrekType.headline, color = c.text) } },
        text = { TimePicker(time) },
    )
}

private fun day(utc: Long): LocalDate = Instant.ofEpochMilli(utc).atZone(ZoneOffset.UTC).toLocalDate()

/** The computer's words before a thread is deleted, waiting for the user. */
data class DeleteAsk(val row: HostThread, val message: String)

@Composable
fun DeleteConfirmation(ask: DeleteAsk, onDelete: () -> Unit, onDismiss: () -> Unit) {
    val c = Trek.colors
    AlertDialog(
        onDismissRequest = onDismiss, containerColor = c.raised,
        title = { Text("Delete “${ask.row.thread.title}”?", style = TrekType.headline, color = c.text) },
        text = { Text(ask.message, style = TrekType.subheadline, color = c.text) },
        confirmButton = { TextButton({ onDismiss(); onDelete() }, Modifier.testTag("delete-confirm")) { Text("Delete", style = TrekType.headline, color = c.failed) } },
        dismissButton = { TextButton(onDismiss) { Text("Cancel", style = TrekType.body, color = c.text) } },
        modifier = Modifier.testTag("delete-ask"),
    )
}
