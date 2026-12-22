package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ResetCredit
import dev.trek.mobile.proto.UsageReply
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update

/** A computer's Usage card, as last told: it stays up while it's asked for again. `spending`: the resets being used. */
data class HeldUsage(
    val reply: UsageReply? = null, val loading: Boolean = false, val failed: String? = null, val spending: Set<String> = emptySet(),
) {
    /** It's being asked, or some agent hasn't answered the computer yet. */
    val asking: Boolean get() = loading || reply?.loading == true

    /** The most used of any limit, 0–100: the button's needle and tint follow it. */
    val peak: Double? get() = reply?.peak
}

/** The most used of any limit, 0–100. */
val UsageReply.peak: Double? get() = providers.flatMap { it.limits }.maxOfOrNull { it.percent }

/** Each computer's plan usage, kept while the app runs: the button, the sheet and the page read the same. */
class Usages(
    private val ask: suspend (hostId: String) -> UsageReply,
    private val spend: suspend (hostId: String, creditId: String) -> Unit,
    private val later: (suspend () -> Unit) -> Unit,
    private val notice: (String, Boolean) -> Unit,
) {
    private val _held = MutableStateFlow<Map<String, HeldUsage>>(emptyMap())
    val held: StateFlow<Map<String, HeldUsage>> = _held

    private fun change(hostId: String, with: (HeldUsage) -> HeldUsage) =
        _held.update { it + (hostId to with(it[hostId] ?: HeldUsage())) }

    /** Asks the computer. [quiet]: nobody pressed for it, so a refusal isn't said over the page. */
    fun load(hostId: String, quiet: Boolean = false) {
        // One asking at a time for a computer: its answer is as fresh as another's would be.
        if (_held.value[hostId]?.loading == true) return
        change(hostId) { it.copy(loading = true, failed = null) }
        later { read(hostId, quiet) }
    }

    private suspend fun read(hostId: String, quiet: Boolean) {
        repeat(ROUNDS) { round ->
            try {
                val got = ask(hostId)
                change(hostId) { it.copy(reply = got, loading = false, failed = null) }
                // Some agent was still answering: ask again shortly for the rest.
                if (!got.loading) return
            } catch (e: RequestFailed) {
                val words = e.message ?: "No answer"
                if (!quiet && _held.value[hostId]?.reply != null) notice(words, true)
                change(hostId) { it.copy(reply = it.reply?.copy(loading = false), loading = false, failed = words) }
                return
            }
            if (round == ROUNDS - 1) change(hostId) { it.copy(reply = it.reply?.copy(loading = false)) } else delay(AGAIN)
        }
    }

    /** Spends a reset the agent granted: once, however often it's pressed while it's on its way. */
    fun use(hostId: String, credit: ResetCredit) {
        if (credit.id in _held.value[hostId]?.spending.orEmpty()) return
        change(hostId) { it.copy(spending = it.spending + credit.id) }
        later {
            val refused = try {
                spend(hostId, credit.id)
                null
            } catch (e: RequestFailed) {
                e.message ?: "The computer didn't take that."
            }
            notice(refused ?: "Usage limits reset", refused != null)
            change(hostId) { it.copy(spending = it.spending - credit.id) }
            // Read again either way: with no answer, this is what says whether it was spent.
            load(hostId, quiet = true)
        }
    }

    private companion object {
        const val AGAIN = 3_000L
        /** How often a computer still asking its agents is asked again. */
        const val ROUNDS = 12
    }
}
