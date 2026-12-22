package dev.trek.mobile.ui.cards

import androidx.compose.runtime.Composable
import dev.trek.mobile.R
import dev.trek.mobile.model.CardWords
import dev.trek.mobile.model.channelLabel
import dev.trek.mobile.model.platforms
import dev.trek.mobile.model.releaseName
import dev.trek.mobile.model.tookMs
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.RemoteCard

/**
 * A release the agent cut: its version and channel, the platforms it builds for and how long it has
 * taken, its jobs building one by one and then publishing, and how it ended: published (the
 * downloads are up; its notes), or what failed (Re-run, View log).
 */
@Composable
fun ReleaseCard(card: RemoteCard, act: ((CardAction) -> Unit)?) {
    val now = cardNow(!card.phase.terminal)
    CardFrame(card, releaseHeader(card, now), content = { JobsSection(card, now) }, footer = { PipelineOutcome(card, act, now) })
}

private fun releaseHeader(card: RemoteCard, now: Long): HeaderSpec {
    val hue = when (card.phase) {
        CardPhase.PUBLISHED -> CardHue.GREEN
        CardPhase.FAILED, CardPhase.CLOSED -> CardHue.RED
        else -> CardHue.BLUE
    }
    // "Release" strong, then the version.
    val (name, version) = card.releaseName
    val meta = buildList {
        if (card.head.isNotEmpty()) add(Meta.Pill(card.head))
        card.platforms.takeIf { it.isNotEmpty() }?.let { add(Meta.Words(it)) }
        card.tookMs(now).takeIf { it > 0 }?.let { add(Meta.Words(CardWords.duration(it))) }
    }
    // A long version ("v0.4.28-nightly.20261030") may break after its hyphen.
    val breakable = version?.replace("-", "-\u200B")
    return HeaderSpec(
        R.drawable.lucide_rocket, hue, name, breakable,
        badge = card.channel.takeIf { it.isNotEmpty() }?.let { Badge(card.channelLabel) }, meta = meta,
    )
}
