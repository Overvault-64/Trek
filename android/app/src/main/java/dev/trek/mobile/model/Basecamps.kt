package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.BasecampReply
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update

/** One range of a computer's Basecamp, as last told: it stays up while it's asked for again. */
data class HeldBasecamp(val reply: BasecampReply? = null, val loading: Boolean = false, val failed: String? = null)

/** Each computer's Basecamp by range, kept while the app runs, so a range opens on what it last said. */
class Basecamps(
    private val ask: suspend (hostId: String, range: String) -> BasecampReply,
    private val later: (suspend () -> Unit) -> Unit,
    private val notice: (String) -> Unit,
) {
    private val _held = MutableStateFlow<Map<Pair<String, String>, HeldBasecamp>>(emptyMap())
    val held: StateFlow<Map<Pair<String, String>, HeldBasecamp>> = _held

    private fun change(key: Pair<String, String>, with: (HeldBasecamp) -> HeldBasecamp) =
        _held.update { it + (key to with(it[key] ?: HeldBasecamp())) }

    fun load(hostId: String, range: String) {
        val key = hostId to range
        change(key) { it.copy(loading = true, failed = null) }
        later {
            try {
                val got = ask(hostId, range)
                change(key) { HeldBasecamp(got) }
            } catch (e: RequestFailed) {
                val words = e.message ?: "No answer"
                // With one on the page already, the refusal is said over it.
                if (_held.value[key]?.reply != null) notice(words)
                change(key) { it.copy(loading = false, failed = words) }
            }
        }
    }
}
