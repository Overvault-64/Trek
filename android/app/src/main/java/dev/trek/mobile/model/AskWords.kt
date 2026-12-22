package dev.trek.mobile.model

import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.SecretAsk
import dev.trek.mobile.proto.ServerAsk
import dev.trek.mobile.proto.ThreadSummary

/**
 * What a computer says about a secret's request, for devices that can't answer it: "Needs
 * GITHUB_TOKEN. Enter it on this Mac." Here "this Mac" is somewhere else, and the card takes it.
 * (The iPhone's `SecretWords`.)
 */
object SecretWords {
    /** "Needs GITHUB_TOKEN. Enter it on this Mac." ("this PC" from Windows): its name. */
    fun asked(text: String): String? = between(text, "Needs ", ". Enter it on ")

    /** "Asked for GITHUB_TOKEN on this Mac.": a request that's over, given or not. */
    fun closed(text: String): String? = between(text, "Asked for ", " on this ")

    /** "GITHUB_TOKEN saved for this session. The agent has its file's path, not the value." */
    fun saved(text: String): String? = between(text, "", " saved for this session. ")

    private fun between(text: String, start: String, end: String): String? {
        if (!text.startsWith(start)) return null
        val at = text.indexOf(end, start.length)
        if (at < 0) return null
        val name = text.substring(start.length, at)
        // A plain variable name, as the computer takes no other: anything else is some other notice.
        return name.takeIf { it.isNotEmpty() && it.all { c -> c.code < 128 && (c.isLetterOrDigit() || c == '_') } }
    }

    fun needs(name: String) = "Needs $name"
    fun given(name: String) = "$name given"
    fun notGiven(name: String) = "$name not given"

    /** Kept in the composer while the card is up: short, as it's said in a notice. */
    const val IN_CARD = "The secret goes in the card, not the chat. What you typed stays here."

    /** The same, where the card can't take it: there's nothing to choose there. */
    fun noMessage(name: String, agent: String) =
        "$agent is waiting for $name, so no message can go yet. Stop the turn to say something else."


    /**
     * The transcript as it's drawn: the notice of the request that's waiting gives its place to
     * the card, and one that's over is a single line, "GITHUB_TOKEN given" or "not given".
     */
    fun shown(items: List<Item>, waiting: SecretAsk?): List<Item> {
        fun text(i: Item) = if (i.kind == "notice") i.text else null
        if (items.none { i -> text(i)?.let { asked(it) != null || closed(it) != null || saved(it) != null } == true }) return items
        val out = ArrayList<Item>(items.size)
        // Names given by a notice further down, not yet matched to their request.
        val givenBelow = mutableMapOf<String, Int>()
        for (item in items.asReversed()) {
            val t = text(item)
            if (t == null) { out.add(item); continue }
            val saved = saved(t)
            val name = closed(t) ?: asked(t)
            when {
                saved != null -> {
                    givenBelow[saved] = (givenBelow[saved] ?: 0) + 1
                    out.add(item.copy(text = given(saved)))
                }
                name != null -> {
                    val n = givenBelow[name] ?: 0
                    when {
                        n > 0 -> givenBelow[name] = n - 1
                        closed(t) != null -> out.add(item.copy(text = notGiven(name)))
                        waiting?.name != name -> out.add(item.copy(text = needs(name)))
                    }
                }
                else -> out.add(item)
            }
        }
        return out.asReversed()
    }
}

/**
 * What a computer says of a server's question to devices that can't show it: "Gmail asks before
 * “trash thread”. Answer it on this Mac." Here the card takes it.
 */
object ServerAskWords {
    /** The server question `row` waits for, when all of it can be shown here. */
    fun of(row: ThreadSummary?): ServerAsk? = row?.server?.takeIf { it.readable }

    /**
     * The transcript as it's drawn: the waiting question's notice gives its place to the card, and
     * one that's over leaves the line that says what was picked.
     */
    fun shown(items: List<Item>, waiting: ServerAsk?): List<Item> = items.filter { item ->
        val text = item.text.takeIf { item.kind == "notice" } ?: return@filter true
        if (text.contains(" asks before ") && text.contains(". Answer it on this ")) {
            return@filter waiting?.let { !text.startsWith(it.form.title) } ?: true
        }
        !(text.contains(" asked before ") && listOf(" on this Mac.", " on this PC.", " on this computer.").any { text.endsWith(it) })
    }
}

/** A row as this app shows it everywhere: what it waits for, never where else to answer it. */
fun ThreadSummary.tidied(): ThreadSummary {
    var row = this
    val needs = row.needs
    if (needs?.kind == "question") {
        // A Trek too old to send the request itself still says its name.
        SecretWords.asked(needs.text)?.let {
            row = row.copy(needs = needs.copy(text = SecretWords.needs(it)), secret = row.secret ?: SecretAsk(name = it))
        }
    }
    row.server?.let { ask ->
        row = if (!ask.readable) row.copy(server = null)
        else if (row.needs?.kind == "question") row.copy(needs = row.needs?.copy(text = ask.form.title)) else row
    }
    return row
}
