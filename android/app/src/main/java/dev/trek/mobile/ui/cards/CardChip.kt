package dev.trek.mobile.ui.cards

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.CardWords
import dev.trek.mobile.model.busy
import dev.trek.mobile.model.chipParts
import dev.trek.mobile.model.chipUntil
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.ui.pressable
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

/**
 * The composer's status chip for the thread's newest card, as the computer's: a pill of the page's
 * own colour with a hairline and a faint shadow, a mark (a spinner while it works, a dot while it
 * waits or once it's done, the merge glyph once merged), the name in ink and the state, in colour
 * only when it's a verdict.
 */
@Composable
fun CardChip(card: RemoteCard) {
    if (CardWords.creatingPr(card)) {
        // A pull request on its way: the computer's dark "Creating PR" chip.
        val ink = CardInk.onButton
        Row(
            Modifier.heightIn(min = 32.dp).clip(CircleShape).background(CardInk.button).padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            RingSpinner(12.dp, ink)
            Text("Creating PR", style = TrekType.inter(13f, FontWeight.Medium), color = ink, maxLines = 1)
        }
        return
    }
    val c = Trek.colors
    val (what, state) = card.chipParts
    val hue = chipHue(card)
    val style = TrekType.inter(13f)
    Row(
        Modifier.heightIn(min = 32.dp)
            .shadow(1.dp, CircleShape, ambientColor = Color.Black.copy(alpha = 0.05f), spotColor = Color.Black.copy(alpha = 0.05f))
            .clip(CircleShape).background(CardInk.chipFill).border(1.dp, CardInk.chipBorder, CircleShape)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        when {
            card.busy -> RingSpinner(12.dp)
            card.phase == CardPhase.MERGED -> CardIcon(R.drawable.card_git_merge, 12.dp, hue?.mark() ?: c.muted)
            else -> Box(Modifier.size(6.dp).clip(CircleShape).background(hue?.mark() ?: c.muted))
        }
        Text(what, style = style, color = c.text, maxLines = 1)
        Text(state, style = style, color = hue?.text() ?: c.muted, maxLines = 1)
    }
}

/** The verdict's colour, or none while work is under way. */
internal fun chipHue(card: RemoteCard): CardHue? {
    if (card.busy) return null
    return when (card.phase) {
        CardPhase.CONFLICTED -> CardHue.CAUTION
        CardPhase.READY, CardPhase.PASSED, CardPhase.PUBLISHED -> CardHue.GREEN
        CardPhase.MERGED -> CardHue.PURPLE
        CardPhase.FAILED -> CardHue.RED
        else -> null
    }
}

/**
 * Over the composer, on the right: the chip of the thread's newest card, while it's news. A good
 * finish lingers a few seconds and goes; a failure stays until the next message. Tap it for the
 * card itself, live, with its buttons. With no card out, the computer's "Create PR" chip while the
 * thread's branch has work to open one for.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CardChipRow(model: AppModel, key: String, items: List<Item>, thread: ThreadSummary?) {
    // Ticks the chip away once a finished card has lingered.
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(items.size) { now = System.currentTimeMillis() }
    val found = CardWords.chipCard(items, now)
    val until = found?.card?.chipUntil
    LaunchedEffect(until) {
        if (until == null) return@LaunchedEffect
        delay(maxOf(0, until - System.currentTimeMillis()))
        now = System.currentTimeMillis()
    }
    var showing by remember(key) { mutableStateOf(false) }
    // Create PR was pressed and the turn it started hasn't made the PR (or ended) yet.
    var creating by remember(key) { mutableStateOf(false) }
    val opens = CardWords.createPrOffered(thread, items)
    // "Creating PR" holds until the PR's card comes in, or the turn ends without one.
    val running = thread?.run_state == "working"
    var wasRunning by remember(key) { mutableStateOf(running) }
    LaunchedEffect(running) {
        if (creating && wasRunning && !running) creating = false
        wasRunning = running
    }
    LaunchedEffect(found?.id) { if (found != null) creating = false }

    val ui by model.ui.collectAsStateWithLifecycle()
    val host = ui.hosts.firstOrNull { it.hostId == key.substringBefore(':') }
    // The last chip stays drawn while it fades out.
    val shown = remember(key) { arrayOfNulls<RemoteCard>(1) }
    found?.card?.let { shown[0] = it }
    val enter = fadeIn() + scaleIn(initialScale = 0.96f, transformOrigin = TransformOrigin(1f, 0.5f))
    val exit = fadeOut() + scaleOut(targetScale = 0.96f, transformOrigin = TransformOrigin(1f, 0.5f))
    AnimatedVisibility(creating && found == null, enter = fadeIn(), exit = fadeOut()) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            Box(Modifier.semantics(mergeDescendants = true) {}) { CardChip(RemoteCard()) }
        }
    }
    AnimatedVisibility(!creating && found == null && opens, enter = enter, exit = exit) {
        val source = remember { MutableInteractionSource() }
        val agent = thread?.agent?.name?.takeIf { it.isNotEmpty() } ?: "the agent"
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            Box(
                Modifier.minimumInteractiveComponentSize().pressable(source)
                    .clickable(source, indication = null, role = Role.Button, onClickLabel = "Asks $agent to open a pull request") {
                        if (host?.state !is ConnectionState.Connected) {
                            model.notice("${host?.name ?: "That computer"} isn't connected.")
                            return@clickable
                        }
                        creating = true
                        model.sendLater(key, CardWords.CREATE_PR, null) { failed -> if (failed != null) creating = false }
                    }
                    .heightIn(min = 32.dp).clip(CircleShape).background(CardInk.button).padding(horizontal = 14.dp)
                    .testTag("create-pr"),
                contentAlignment = Alignment.Center,
            ) {
                Text(CardWords.CREATE_PR, style = TrekType.inter(13f, FontWeight.Medium), color = CardInk.onButton, maxLines = 1)
            }
        }
    }
    AnimatedVisibility(found != null, enter = enter, exit = exit) {
        val card = found?.card ?: shown[0] ?: return@AnimatedVisibility
        val (what, state) = card.chipParts
        val spoken = if (CardWords.creatingPr(card)) "Creating PR" else "$what $state"
        val source = remember { MutableInteractionSource() }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            Box(
                // 32dp to see, 48dp to touch.
                Modifier.minimumInteractiveComponentSize().pressable(source)
                    .clickable(source, indication = null, role = Role.Button) { showing = true }
                    .clearAndSetSemantics {
                        role = Role.Button
                        contentDescription = spoken
                        onClick("Shows the card") { showing = true; true }
                    }
                    .testTag("card-chip"),
            ) { CardChip(card) }
        }
    }
    if (showing) {
        val c = Trek.colors
        ModalBottomSheet(onDismissRequest = { showing = false }, sheetState = rememberModalBottomSheetState(), containerColor = c.window) {
            // The newest card, live, with its buttons.
            CardWords.newest(items)?.let { card ->
                Box(Modifier.verticalScroll(rememberScrollState()).padding(16.dp)) {
                    LiveCard(card, cardAct(model, key, card))
                }
            }
        }
    }
}

/** A card in the transcript, with its buttons when this computer takes them from the phone. */
@Composable
fun TranscriptCard(model: AppModel, key: String, card: RemoteCard) {
    Box(Modifier.padding(vertical = 2.dp)) { LiveCard(card, cardAct(model, key, card)) }
}

/** Presses a card's button on the computer, or null when it doesn't take them from the phone (feature `card_actions`). */
@Composable
private fun cardAct(model: AppModel, key: String, card: RemoteCard): CardAct? {
    val ui by model.ui.collectAsStateWithLifecycle()
    val hostId = key.substringBefore(':')
    val serves = ui.hosts.firstOrNull { it.hostId == hostId }?.features?.contains("card_actions") == true
    return if (serves) { a, done -> model.cardAction(key, card.key, a, done) } else null
}
