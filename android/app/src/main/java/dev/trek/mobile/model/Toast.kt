package dev.trek.mobile.model

/** A short message at the top of the screen: something done, or what went wrong. */
data class Toast(val text: String, val isError: Boolean = true) {
    /** How long it stays: longer when something went wrong. */
    val ms: Long get() = if (isError) 5_000 else 3_000
}
