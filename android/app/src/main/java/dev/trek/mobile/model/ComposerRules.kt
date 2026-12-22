package dev.trek.mobile.model

/** What the composer's round button does, and where a message goes: as Trek on iPhone has it. */
object ComposerRules {
    enum class Button { SEND, STOP, OFF }

    /**
     * Words typed or something attached: Send. Nothing while a turn runs: Stop. Nothing on an idle
     * thread: nothing.
     */
    fun button(working: Boolean, text: String, attached: Boolean = false): Button = when {
        text.isNotBlank() || attached -> Button.SEND
        working -> Button.STOP
        else -> Button.OFF
    }

    /**
     * The `mode` a message is sent with: only while a turn runs (an idle thread just starts one),
     * the one picked here, else this phone's own setting, else steer.
     */
    fun mode(working: Boolean, picked: String?, setting: String?): String? = when {
        !working -> null
        picked != null -> picked
        setting == "queue" -> "queue"
        else -> "steer"
    }

    fun modeLabel(mode: String) = if (mode == "queue") "Queue for after this turn" else "Steer the running turn"
    fun modeHelp(mode: String) = if (mode == "queue") "Waits until the current turn ends" else "Goes into the running turn at its next step"
}
