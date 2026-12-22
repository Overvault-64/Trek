package dev.trek.mobile.model

/** What a paired computer is, as its `machine_info` said: its threads are marked with it. */
enum class MachineKind(val word: String?) {
    MAC("Mac"), WINDOWS("Windows"), LINUX("Linux"), UNKNOWN(null);

    companion object {
        fun of(platform: String?): MachineKind = when (platform?.lowercase()) {
            "macos", "mac", "darwin" -> MAC
            "windows" -> WINDOWS
            "linux" -> LINUX
            else -> UNKNOWN
        }
    }
}

object MachineNames {
    /**
     * A computer's name for a row: without its owner ("Sam's MacBook Pro" is "MacBook Pro"), which
     * every computer of one person shares.
     */
    fun short(name: String): String {
        for (mark in listOf("’s ", "'s ")) {
            val i = name.indexOf(mark)
            if (i > 0) name.substring(i + mark.length).trim().takeIf { it.isNotEmpty() }?.let { return it }
        }
        return name
    }

    /**
     * A computer's own words for itself ("Codex isn't set up on this Mac"), read somewhere else:
     * by its name.
     */
    fun naming(machine: String, text: String): String =
        listOf("this Mac", "This Mac", "this PC", "This PC", "this computer", "This computer")
            .fold(text) { t, own -> t.replace(own, machine) }
}
