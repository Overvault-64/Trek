package dev.trek.mobile.model

import dev.trek.mobile.proto.AgentOption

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
     * the one picked here, else the computer's own follow-up setting, else steer.
     */
    fun mode(working: Boolean, picked: String?, computer: String?): String? = when {
        !working -> null
        picked != null -> picked
        computer == "queue" -> "queue"
        else -> "steer"
    }

    fun modeLabel(mode: String) = if (mode == "queue") "Queue for after this turn" else "Steer the running turn"
    fun modeHelp(mode: String) = if (mode == "queue") "Waits until the current turn ends" else "Goes into the running turn at its next step"
}

/** What the new-thread screen starts with: the computer's own "New thread" defaults where they still hold. */
object NewThreadDefaults {
    /** The computer's default agent, else its first. */
    fun agent(agents: List<AgentOption>, defaultAgent: String?): AgentOption? =
        agents.firstOrNull { it.key == defaultAgent } ?: agents.firstOrNull()

    /** The computer's default model, for its default agent only, and only one that agent offers; null is the agent's own default. */
    fun model(agent: AgentOption?, defaultAgent: String?, defaultModel: String?): String? {
        if (agent == null || agent.key != defaultAgent || defaultModel == null) return null
        return agent.models.firstOrNull { it.id == defaultModel }?.id
    }
}
