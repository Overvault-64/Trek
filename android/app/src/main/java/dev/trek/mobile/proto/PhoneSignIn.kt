package dev.trek.mobile.proto

import dev.trek.mobile.net.OAuthCallback
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

// Signing in to a connection here, on the phone, rather than in the browser of the computer it's
// for (`phone_sign_in`, `crates/trek-remote/src/protocol/phone_sign_in.rs`). Neither the page's
// address nor what came back is ever printed.

/** A step of it. */
sealed interface PhoneSignInStep {
    /** Do this, and give me the page if it needs a sign-in. */
    data class Begin(val action: ConnectionAction) : PhoneSignInStep
    /** The page's port is taken here: the same at another. */
    data class AnotherPort(val attempt: Long) : PhoneSignInStep
    /** What the page came back with: the callback's query, as it came. */
    data class Finish(val attempt: Long, val answer: String) : PhoneSignInStep {
        override fun toString() = "Finish($attempt)"
    }
    data class Cancel(val attempt: Long) : PhoneSignInStep
}

data class DoPhoneSignIn(val step: PhoneSignInStep) : ClientMessage {
    override fun encode(id: String?) = obj("phone_sign_in", id) {
        when (val s = step) {
            is PhoneSignInStep.Begin -> {
                val (name, fields) = s.action.wire
                put("step", "begin")
                putJsonObject("ask") { put("action", name); fields() }
            }
            is PhoneSignInStep.AnotherPort -> { put("step", "another_port"); put("attempt", s.attempt) }
            is PhoneSignInStep.Finish -> { put("step", "finish"); put("attempt", s.attempt); put("answer", s.answer) }
            is PhoneSignInStep.Cancel -> { put("step", "cancel"); put("attempt", s.attempt) }
        }
    }
}

/** The page to open, and where it comes back to. */
@Serializable
data class PhoneSignInPage(val attempt: Long, val url: String, val redirect: String) {
    class Opens(val url: String, val port: Int, val path: String, val state: String)

    /**
     * What it takes to open it; null for a page that isn't one to open here: not encrypted, or not
     * coming back to this phone.
     */
    val opens: Opens?
        get() {
            val page = url.toHttpUrlOrNull() ?: return null
            val back = redirect.toHttpUrlOrNull() ?: return null
            if (!page.isHttps || page.username.isNotEmpty() || page.password.isNotEmpty()) return null
            if (!redirect.startsWith("http://127.0.0.1:") || back.host != "127.0.0.1") return null
            val asked = OAuthCallback(page)
            if (asked["redirect_uri"] != redirect) return null
            return Opens(url, back.port, back.encodedPath, asked["state"] ?: return null)
        }

    override fun toString() = "PhoneSignInPage($attempt)"
}

/** The reply: the connections as they are now, and the page to open or why it didn't go through. */
@Serializable
data class PhoneSignInReply(val connections: ConnectionsList = ConnectionsList(), val page: PhoneSignInPage? = null, val why: String? = null)

/** It can lead to a sign-in. */
val ConnectionAction.maySignIn: Boolean
    get() = when (this) {
        is ConnectionAction.Add, is ConnectionAction.SignIn, is ConnectionAction.SetClient, is ConnectionAction.AddAccount,
        is ConnectionAction.RetryAccount, is ConnectionAction.OtherClient, is ConnectionAction.AccountSignIn -> true
        is ConnectionAction.SetOn -> on
        is ConnectionAction.AppOn -> on
        is ConnectionAction.Remove, is ConnectionAction.CancelSignIn, is ConnectionAction.SignOut, is ConnectionAction.Check,
        is ConnectionAction.SetValues, is ConnectionAction.CancelAccount, is ConnectionAction.AccountOn,
        is ConnectionAction.CheckAccount, is ConnectionAction.RemoveAccount -> false
    }
