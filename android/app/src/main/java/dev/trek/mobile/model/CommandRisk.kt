package dev.trek.mobile.model

/**
 * Spots approval requests that can destroy work: deleting files, rewriting remote history, running
 * as root, piping the internet into a shell. The approval card then gives Allow and Deny equal
 * weight and says why, so a quick thumb doesn't allow `rm -rf` the way it allows `cargo test`.
 * A heuristic for the eye, not a sandbox. The same rules as the iPhone's `CommandRisk.swift`.
 */
object CommandRisk {
    private data class Rule(val pattern: String, val caseSensitive: Boolean, val reason: String)

    private val rules = listOf(
        Rule("""\brm\s+(-[a-z]*\s+)*-[a-z]*[rf]""", false, "deletes files"),
        Rule("""\brm\s+(-[a-z]*\s+)*--(recursive|force)\b""", false, "deletes files"),
        Rule("""\bfind\b.*\s-delete\b""", false, "deletes files"),
        Rule("""\bgit\s+push\b.*(\s--force(-with-lease)?\b|\s-f\b|\s\+\S)""", false, "rewrites history on the remote"),
        Rule("""\bgit\s+reset\s+--hard\b""", false, "throws away uncommitted changes"),
        Rule("""\bgit\s+(checkout|restore)\s+(--\s+)?\.(\s|$)""", false, "throws away uncommitted changes"),
        Rule("""\bgit\s+clean\s+-[a-z]*f""", false, "deletes untracked files"),
        Rule("""\bgit\s+branch\s+(-D|--delete\s+--force)\b""", true, "deletes a branch"),
        Rule("""(^|[\s;&|(])(sudo|doas)\s""", false, "runs as root"),
        Rule("""\b(curl|wget)\b[^|;]*\|\s*(sudo\s+)?(ba|z|da|k|fi)?sh\b""", false, "runs a script straight from the internet"),
        Rule("""\b(ba|z)?sh\s+(-c\s+)?["']?\$\((curl|wget)\b""", false, "runs a script straight from the internet"),
        Rule("""\b(mkfs(\.\w+)?|diskutil\s+(erase\w*|partitionDisk))\b""", false, "erases a disk"),
        Rule("""\bdd\s+.*\bof=/dev/""", false, "writes straight to a disk"),
        Rule("""\bchmod\s+(-R\s+)?0?777\b""", false, "opens up file permissions"),
        Rule("""\b(drop\s+(table|database|schema)|truncate\s+table)\b""", false, "deletes database data"),
        Rule("""\b(terraform\s+destroy|kubectl\s+delete|docker\s+system\s+prune)\b""", false, "destroys resources"),
    )

    private val compiled = rules.map {
        val options = if (it.caseSensitive) emptySet() else setOf(RegexOption.IGNORE_CASE)
        Regex(it.pattern, options) to it.reason
    }

    /** Why the command looks destructive ("deletes files"), or null. At most two reasons. */
    fun warning(command: String): String? {
        val reasons = mutableListOf<String>()
        for ((regex, reason) in compiled) {
            if (reason !in reasons && regex.containsMatchIn(command)) reasons.add(reason)
        }
        return when (reasons.size) {
            0 -> null
            1 -> reasons[0]
            else -> "${reasons[0]} and ${reasons[1]}"
        }
    }
}
