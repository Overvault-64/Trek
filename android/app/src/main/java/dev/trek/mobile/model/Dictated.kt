package dev.trek.mobile.model

/**
 * What dictation has heard so far: the rounds the recogniser has closed by itself, and the one it
 * is still revising (every partial result replaces it whole, which is how "it is can" becomes "it
 * is. Can you make the button?").
 */
data class Dictated(val settled: String = "", val live: String = "") {
    /** Everything heard, one space between rounds. */
    val text: String get() = listOf(settled, live).map { it.trim() }.filter { it.isNotEmpty() }.joinToString(" ")

    val isEmpty: Boolean get() = text.isEmpty()

    /** A partial result for the round under way. */
    fun revise(partial: String) = copy(live = partial)

    /** The recogniser closed the round (it does after a pause): keep it and start the next. */
    fun settle(): Dictated {
        val round = live.trim()
        if (round.isEmpty()) return copy(live = "")
        return Dictated(if (settled.isEmpty()) round else "$settled $round", "")
    }

    /**
     * What the field holds when the user keeps these words: after whatever was typed, a space
     * between when both are there (none added when the typed text already ends in whitespace).
     */
    fun mergedInto(typed: String): String {
        val heard = text
        if (heard.isEmpty()) return typed
        if (typed.isEmpty()) return heard
        return if (typed.last().isWhitespace()) typed + heard else "$typed $heard"
    }

    companion object {
        /**
         * A loudness for the waveform, 0…1, from the recogniser's level in dB (`onRmsChanged`:
         * about −2 in silence to 10 when speaking up).
         */
        fun level(rmsDb: Float): Float = ((rmsDb + 2f) / 12f).coerceIn(0f, 1f)
    }
}
