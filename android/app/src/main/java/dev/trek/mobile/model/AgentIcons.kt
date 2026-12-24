package dev.trek.mobile.model

/** Agents added on a computer, which have icons of their own (the iPhone's `learnIcons` and `iconHost`). */
object AgentIcons {
    /** The agents with an icon of their own, by key: its hash. From the computers' agents and their threads. */
    fun of(ui: UiState): Map<String, String> {
        val byAgent = HashMap<String, String>()
        for (list in ui.agents.values) for (a in list) a.icon?.let { byAgent[a.key] = it }
        for (t in ui.threads) t.thread.agent.icon?.let { byAgent[t.thread.agent.key] = it }
        return byAgent
    }

    /**
     * The computer to ask for `agent`'s icon `hash`: one that lists the agent with that icon,
     * through its agents or a thread of its that runs it (the one picked when it's one of them,
     * else one connected). With none naming that very icon, one that at least lists the agent.
     */
    fun host(ui: UiState, agent: String, hash: String): String? {
        var has = ui.hosts.filter { h ->
            ui.agents[h.hostId].orEmpty().any { it.key == agent && it.icon == hash } ||
                ui.threads.any { it.hostId == h.hostId && it.thread.agent.key == agent && it.thread.agent.icon == hash }
        }
        if (has.isEmpty()) has = ui.hosts.filter { h -> ui.agents[h.hostId].orEmpty().any { it.key == agent } }
        val picked = ui.selected
        if (picked != null && has.any { it.hostId == picked.hostId }) return picked.hostId
        return (has.firstOrNull { it.connected } ?: has.firstOrNull())?.hostId
    }
}
