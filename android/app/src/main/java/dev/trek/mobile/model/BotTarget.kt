package dev.trek.mobile.model

import dev.trek.mobile.proto.BotUnsent

/** Drafts belong to one computer, bot and destination, even when switching chats during a send. */
data class BotTarget(val bot: String, val conversation: String?)
data class TalkDraft(val text: String = "", val sending: String? = null, val failed: BotUnsent? = null) {
    val busy get() = sending != null
    override fun toString() = "TalkDraft(busy=$busy)"
}
