package dev.trek.mobile.ui.cards

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.CardWords
import dev.trek.mobile.model.doneDetail
import dev.trek.mobile.model.doneTitle
import dev.trek.mobile.model.eventLabel
import dev.trek.mobile.model.failureDetail
import dev.trek.mobile.model.failureTitle
import dev.trek.mobile.model.pipelineState
import dev.trek.mobile.model.runName
import dev.trek.mobile.model.timeLabel
import dev.trek.mobile.model.tookMs
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.RemoteCard

/**
 * A GitHub Actions run the agent watches: the workflow and what it's for, its jobs as they queue,
 * run and finish (each with how long it took), the time it has taken so far, and how it ended: all
 * passed (Open run), or what failed (Re-run, View log).
 */
@Composable
fun RunCard(card: RemoteCard, act: CardAct?) {
    val now = cardNow(!card.phase.terminal)
    CardFrame(card, runHeader(card, now), content = { JobsSection(card, now) }, footer = { PipelineOutcome(card, act, now) })
}

private fun runHeader(card: RemoteCard, now: Long): HeaderSpec {
    val (icon, hue) = when (card.phase) {
        CardPhase.PASSED -> R.drawable.card_check to CardHue.GREEN
        CardPhase.FAILED, CardPhase.CLOSED -> R.drawable.card_x to CardHue.RED
        else -> R.drawable.card_workflow to CardHue.BLUE
    }
    val meta = buildList {
        if (card.head.isNotEmpty()) add(Meta.Pill(card.head))
        CardWords.jobs(card.stages.size).takeIf { it.isNotEmpty() }?.let { add(Meta.Words(it)) }
        card.tookMs(now).takeIf { it > 0 }?.let { add(Meta.Words(CardWords.duration(it))) }
    }
    return HeaderSpec(
        icon, hue, card.runName, card.subject.ifEmpty { null },
        badge = card.eventLabel.takeIf { it.isNotEmpty() }?.let { Badge(it) }, meta = meta,
    )
}

/** A run's or release's jobs: "JOBS (3) · 2 of 3 passed", then each with its mark and time. */
@Composable
internal fun JobsSection(card: RemoteCard, now: Long) {
    if (card.stages.isNotEmpty()) {
        CardDivider()
        Column(Modifier.padding(bottom = 6.dp)) {
            CardSectionLabel("JOBS (${card.stages.size})", if (card.phase.terminal) null else card.pipelineState)
            for (s in card.stages) CardJobRow(s.state, s.label, s.timeLabel(now))
        }
    } else if (!card.phase.terminal) {
        CardDivider()
        CardStep(card.step.ifEmpty { "Waiting for the run to start" })
    }
}

/**
 * How a run or release ended: passed or published (a quiet link to it), or failed (Re-run when the
 * computer takes it from here, and View log). Nothing while it's still going: the jobs say that.
 */
@Composable
internal fun PipelineOutcome(card: RemoteCard, act: CardAct?, now: Long) {
    val uri = LocalUriHandler.current
    var rerunPressed by remember(card.phase) { mutableStateOf(false) }
    when (card.phase) {
        CardPhase.PASSED, CardPhase.PUBLISHED -> {
            CardDivider()
            // What's left to do with it: look at it on GitHub.
            val notes = card.notesUrl
            val url = card.url
            val link = when {
                card.kind == CardKind.RELEASE && notes != null ->
                    CardButtonSpec("Notes", ButtonLook.Link(CardHue.GREEN)) { runCatching { uri.openUri(notes) } }
                url != null ->
                    CardButtonSpec(if (card.kind == CardKind.RELEASE) "Run" else "Open run", ButtonLook.Link(CardHue.GREEN)) { runCatching { uri.openUri(url) } }
                else -> null
            }
            CardOutcome(R.drawable.card_check, CardHue.GREEN, card.doneTitle, card.doneDetail(now), inline = link)
        }
        CardPhase.FAILED, CardPhase.CLOSED -> {
            CardDivider()
            CardOutcome(
                R.drawable.card_triangle_alert, CardHue.RED, card.failureTitle, card.failureDetail,
                actions = {
                    CardActions {
                        if (rerunPressed) {
                            CardButton(CardButtonSpec("Re-running", ButtonLook.Busy))
                        } else if (CardAction.RERUN in card.actions && act != null) {
                            CardButton(CardButtonSpec("Re-run", ButtonLook.Light) {
                                rerunPressed = true
                                // Refused: Re-run comes back (the notice says why).
                                act(CardAction.RERUN) { refused -> if (refused != null) rerunPressed = false }
                            })
                        }
                        card.url?.let { url -> CardButton(CardButtonSpec("View log", ButtonLook.Dark) { runCatching { uri.openUri(url) } }) }
                    }
                },
            )
        }
        else -> Unit
    }
}
