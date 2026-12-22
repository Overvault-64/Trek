package dev.trek.mobile.model

import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ModelOption

/** Names for models, as the iPhone's ModelNaming has them. */
object ModelNaming {
    /**
     * A model the agent didn't name, named from its id: `claude-opus-5-5` is "Opus 5.5",
     * `gpt-5.6-sol` "GPT-5.6 Sol", `kimi-k3` "Kimi K3". The id itself is never shown.
     */
    fun display(id: String): String {
        fun String.digits() = isNotEmpty() && all(Char::isDigit)
        val words = id.split('-').filter { it.isNotEmpty() }.toMutableList()
        // A dated snapshot (`…-20251001`) and the vendor before the family say nothing more.
        if (words.lastOrNull()?.let { it.length == 8 && it.digits() } == true) words.removeAt(words.lastIndex)
        if (words.size > 1 && words[0].lowercase() in listOf("claude", "anthropic")) words.removeAt(0)
        val out = mutableListOf<String>()
        for (w in words) {
            val before = out.lastOrNull()
            when {
                w.lowercase() == "gpt" -> out += "GPT"
                // `gpt-5.6` is "GPT-5.6".
                before == "GPT" && w.first().isDigit() -> out[out.lastIndex] = "GPT-$w"
                // Version digits split by hyphens (`5-5`) join with a dot.
                before != null && w.digits() && before.all { it.isDigit() || it == '.' } -> out[out.lastIndex] = "$before.$w"
                else -> out += w.replaceFirstChar(Char::uppercase)
            }
        }
        return out.joinToString(" ").ifEmpty { id }
    }

    /** One model's id is another's with a date after it. */
    private fun same(id: String, listed: String): Boolean {
        fun dated(a: String, b: String) = a.startsWith("$b-") && a.drop(b.length + 1).let { it.length == 8 && it.all(Char::isDigit) }
        return id == listed || dated(id, listed) || dated(listed, id)
    }

    /** The agent's model when nothing was picked: Opus 5.5 for Claude, else its own default, else the first. */
    fun defaultModel(agent: AgentOption?): ModelOption? = agent?.models?.let { all ->
        all.firstOrNull { it.id == "claude-opus-5-5" } ?: all.firstOrNull { it.id == agent.default_model } ?: all.firstOrNull()
    }

    /** What's picked, else the agent's default. */
    fun current(id: String?, agent: AgentOption?): ModelOption? =
        if (id == null) defaultModel(agent) else agent?.models?.firstOrNull { same(id, it.id) } ?: ModelOption(id, display(id))
}
