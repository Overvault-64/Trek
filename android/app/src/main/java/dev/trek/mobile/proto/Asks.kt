package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull

// What a thread waits on that isn't an item of its transcript: a secret its agent asked for, and
// what a remote server asks before it does something (docs/MOBILE.md, "A secret from another
// computer" and "What a server asks"). Both come on the thread's row.

/** A thread waits for a secret (`ThreadSummary.secret`, feature `secret_answer`). */
@Serializable
data class SecretAsk(
    /** Empty from a Trek too old to take one from here: it says what it needs, nothing more. */
    val request_id: String = "",
    /** What the agent calls it: a plain variable name (`GITHUB_TOKEN`). */
    val name: String = "",
    /** Why it wants it, in its words. */
    val why: String = "",
) {
    companion object {
        /** The first Trek that takes one from a paired device. */
        const val SINCE = "0.4.68"
    }
}

/** A remote server asks the person before it does something (`ThreadSummary.server`, feature `server_answer`). */
@Serializable
data class ServerAsk(
    val request_id: String = "",
    val form: ServerForm = ServerForm(),
    /** Whether a choice kept at the server ("Always allow …") may be picked from here. */
    val lasting: Boolean = false,
) {
    /** All of it can be shown here: half a question isn't put to anybody. */
    val readable: Boolean get() = request_id.isNotEmpty() && form.from.isNotEmpty() && form.fields.none { it.kind() == ServerField.Kind.UNKNOWN }
}

/** `trek_core::server_form::ServerForm`. */
@Serializable
data class ServerForm(
    /** The connection that asks, and the account it's signed in to. */
    val from: String = "",
    val account: String? = null,
    /** The tool by its own name, and in words: what's shown is the words. */
    val tool: String = "",
    val label: String = "",
    /** The server's words, plain: nothing in them acts. */
    val message: String = "",
    val fields: List<ServerField> = emptyList(),
    /** It has asked about this call before. */
    val again: Boolean = false,
) {
    /** "Gmail asks before “trash thread”". */
    val title: String get() = "$from asks before “${label.ifEmpty { tool }}”"

    /** The field, when the whole question is one pick: a row of buttons, answered with one tap. */
    val buttons: ServerField?
        get() = fields.singleOrNull()?.takeIf { it.kind() == ServerField.Kind.CHOICE && it.choices.size <= 8 }

    /** Whether any choice, or any yes, is kept at the server. */
    val lasts: Boolean get() = fields.any { f -> f.lasting || f.choices.any { it.lasting } }

    /** Whether `given` picks anything the server would keep for later. */
    fun picksLasting(given: Map<String, ServerValue>): Boolean = fields.any { f ->
        val v = given[f.key] ?: return@any false
        (f.lasting && v == ServerValue.Yes(true)) || f.choices.any { it.lasting && v.has(it.value) }
    }

    /** What's filled in to begin with: the server's suggestions, but never a choice it would keep. */
    val suggested: Map<String, ServerValue>
        get() = if (buttons != null) emptyMap() else buildMap {
            for (f in fields) {
                val d = f.defaultValue() ?: continue
                if (f.lasting || picksLasting(mapOf(f.key to d))) continue
                put(f.key, d)
            }
        }

    /** Nothing that's needed is missing. (What a field takes, the computer checks.) */
    fun complete(given: Map<String, ServerValue>): Boolean = fields.all { !it.required || given[it.key]?.isEmpty == false }

    /** `given` as it goes: only what was asked for, nothing empty, a number as a number. */
    fun answer(given: Map<String, ServerValue>): JsonObject = JsonObject(buildMap {
        for (f in fields) {
            val v = given[f.key] ?: continue
            if (v.isEmpty) continue
            put(f.key, if (f.kind() == ServerField.Kind.NUMBER && v is ServerValue.Text) {
                val t = v.text.trim()
                t.toLongOrNull()?.let(::JsonPrimitive) ?: t.toDoubleOrNull()?.let(::JsonPrimitive) ?: JsonPrimitive(t)
            } else v.json)
        }
    })
}

@Serializable
data class ServerField(
    val key: String = "",
    val title: String = "",
    val about: String = "",
    val required: Boolean = false,
    /** text · number · yes_no · choice · several; anything else is a form this app can't show. */
    val kind: String = "",
    val choices: List<ServerChoice> = emptyList(),
    val whole: Boolean = false,
    /** `email`, `uri`, `date` or `date-time`. */
    val format: String? = null,
    val default: JsonElement? = null,
    /** A yes or no whose yes is kept for later, by the server. */
    val lasting: Boolean = false,
) {
    enum class Kind { TEXT, NUMBER, YES_NO, CHOICE, SEVERAL, UNKNOWN }

    fun kind(): Kind = when (kind) {
        "text" -> Kind.TEXT
        "number" -> Kind.NUMBER
        "yes_no" -> Kind.YES_NO
        "choice" -> Kind.CHOICE
        "several" -> Kind.SEVERAL
        else -> Kind.UNKNOWN
    }

    /** As the card shows it. */
    val shown: String get() = title.ifEmpty { key }

    fun defaultValue(): ServerValue? = default?.let(ServerValue::of)
}

@Serializable
data class ServerChoice(
    val value: String = "",
    val title: String = "",
    /** It's kept for later, by the server. */
    val lasting: Boolean = false,
    /** It says no. */
    val no: Boolean = false,
) {
    val shown: String get() = title.ifEmpty { value }
}

/** What a field holds. */
sealed interface ServerValue {
    data class Text(val text: String) : ServerValue
    data class Whole(val n: Long) : ServerValue
    data class Number(val n: Double) : ServerValue
    data class Yes(val yes: Boolean) : ServerValue
    data class Several(val all: List<String>) : ServerValue

    val isEmpty: Boolean
        get() = when (this) {
            is Text -> text.isBlank()
            is Several -> all.isEmpty()
            else -> false
        }

    /** Whether choice `value` is picked in it. */
    fun has(value: String): Boolean = when (this) {
        is Text -> text == value
        is Several -> value in all
        else -> false
    }

    /** As it's typed. */
    val typed: String
        get() = when (this) {
            is Text -> text
            is Whole -> n.toString()
            is Number -> n.toString()
            else -> ""
        }

    val json: JsonElement
        get() = when (this) {
            is Text -> JsonPrimitive(text)
            is Whole -> JsonPrimitive(n)
            is Number -> JsonPrimitive(n)
            is Yes -> JsonPrimitive(yes)
            is Several -> JsonArray(all.map(::JsonPrimitive))
        }

    companion object {
        fun of(e: JsonElement): ServerValue? = when (e) {
            is JsonArray -> Several(e.mapNotNull { (it as? JsonPrimitive)?.contentOrNull })
            is JsonPrimitive -> when {
                e.isString -> Text(e.content)
                e.booleanOrNull != null -> Yes(e.booleanOrNull!!)
                e.longOrNull != null -> Whole(e.longOrNull!!)
                e.doubleOrNull != null -> Number(e.doubleOrNull!!)
                else -> null
            }
            else -> null
        }
    }
}

/** The rule an approval's "Always allow…" would add (feature `rules`). */
@Serializable
data class RuleDraft(
    /** command · edit · fetch · tool */
    val kind: String = "tool",
    val pattern: String = "",
) {
    /** As the computer's Settings › Permissions names it. */
    val label: String
        get() = when (kind) {
            "command" -> "Command"
            "edit" -> "File edit"
            "fetch" -> "Web fetch"
            else -> "Tool"
        }

    val placeholder: String
        get() = when (kind) {
            "command" -> "A command, like rm or git push"
            "edit" -> "A file or folder, like ~/.ssh/** or *.lock"
            "fetch" -> "An address, like example.com"
            else -> "A tool's name, like WebSearch or mcp__github__*"
        }
}
