package dev.trek.mobile.phone

import dev.trek.mobile.net.OAuthCallback
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.serialization.Serializable
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request

/**
 * The user's Hugging Face account on this phone: signed in with the browser, or with a token they
 * pasted. It runs models at Hugging Face's Inference Providers, a provider like the others.
 *
 * The token is kept where every provider's key is ([PhoneKeys], under `huggingface`); a sign-in also
 * has the record here, which says whose it is and renews it.
 */
class HuggingFace(
    private val box: SealedBox, private val keys: PhoneKeys, private val lists: PhoneModelLists, private val http: OkHttpClient,
    private val scope: CoroutineScope, private val site: String = SITE, private val now: () -> Long = System::currentTimeMillis,
) {
    @Serializable
    data class Account(
        val name: String,
        /** The token this says whose it is: another in its place (pasted) is another account's. */
        val token: String,
        val refresh: String? = null,
        val expires: Long? = null,
    ) {
        // Never in a log by accident.
        override fun toString() = "HuggingFace.Account"
    }

    /** The signed-in account; null when there's none, or a pasted token is in use. */
    val account: Account?
        get() = keys.key(ID)?.let { key -> box.readAs<Account>(RECORD)?.takeIf { it.token == key } }

    fun signOut(): Boolean {
        if (!keys.remove(ID)) return false
        box.remove(RECORD)
        lists.forget(ID)
        return true
    }

    class Attempt(val verifier: String = Pkce.random(48), val state: String = Pkce.random(24)) {
        /** Set once the listener has its port. */
        var redirect = ""

        fun url(port: Int): String {
            redirect = "http://127.0.0.1:$port$CALLBACK_PATH"
            return "$SITE/oauth/authorize".asUrl().newBuilder()
                .addQueryParameter("client_id", CLIENT_ID)
                .addQueryParameter("redirect_uri", redirect)
                .addQueryParameter("response_type", "code")
                .addQueryParameter("scope", SCOPES.joinToString(" "))
                .addQueryParameter("state", state)
                .addQueryParameter("code_challenge", Pkce.challenge(verifier))
                .addQueryParameter("code_challenge_method", "S256")
                .build().toString()
        }

        fun code(callback: HttpUrl): String {
            val values = OAuthCallback(callback)
            if (values["state"] != state) throw PhoneProviderError("That answer was for another sign-in. Try again.")
            values["error"]?.let {
                throw PhoneProviderError(
                    if (it == "access_denied") "Hugging Face wasn't connected: the request was declined."
                    else "Hugging Face didn't finish the sign-in. ${values["error_description"] ?: "Try again."}",
                )
            }
            return values["code"] ?: throw PhoneProviderError("Hugging Face didn't finish the sign-in. Try again.")
        }
    }

    /** Trades the code for a token, asks whose it is, and keeps both. */
    suspend fun finish(attempt: Attempt, callback: HttpUrl) {
        val t = granted(listOf(
            "grant_type" to "authorization_code", "client_id" to CLIENT_ID, "code" to attempt.code(callback),
            "redirect_uri" to attempt.redirect, "code_verifier" to attempt.verifier,
        ))
        val who = try {
            parseObject(http.within(30).ask(Request.Builder().url("$site/oauth/userinfo").header("Authorization", "Bearer ${t.token}").build()).body)
        } catch (_: IOException) { null }
        val name = who?.text("preferred_username") ?: who?.text("name") ?: "Hugging Face"
        if (!box.writeAs(RECORD, Account(name, t.token, t.refresh, t.expires)) || !keys.save(t.token, ID)) {
            throw PhoneProviderError("This phone didn't keep the sign-in. Try again.")
        }
    }

    private var renewing: Deferred<String>? = null

    /** The token to send, renewed first when it's about to run out; null when there's none. */
    suspend fun token(): String? {
        // One renewal at a time, and on its own: a turn that's stopped doesn't stop it half way. The
        // account is read here too: one read before another's renewal has a refresh token that's spent.
        val task = synchronized(this) {
            renewing ?: run {
                val key = keys.key(ID) ?: return null
                val a = account ?: return key
                val expires = a.expires ?: return key
                if (expires - now() >= 120_000) return key
                val refresh = a.refresh ?: return if (expires > now()) key else throw ended()
                scope.async(start = CoroutineStart.LAZY) {
                    try { renew(a, refresh) } finally { synchronized(this@HuggingFace) { renewing = null } }
                }.also { renewing = it }
            }
        }
        return task.await()
    }

    private suspend fun renew(a: Account, refresh: String): String {
        val t = try {
            granted(listOf("grant_type" to "refresh_token", "client_id" to CLIENT_ID, "refresh_token" to refresh))
        } catch (_: Refused) {
            throw ended()
        }
        // Signed out meanwhile: nothing comes back.
        if (account != a) throw ended()
        box.writeAs(RECORD, Account(a.name, t.token, t.refresh ?: refresh, t.expires))
        keys.save(t.token, ID)
        return t.token
    }

    private class Granted(val token: String, val refresh: String?, val expires: Long?)
    private class Refused : PhoneProviderError("Hugging Face didn't accept the sign-in. Try again.")

    private suspend fun granted(fields: List<Pair<String, String>>): Granted {
        val heard = try { http.within(30).ask(form("$site/oauth/token".asUrl(), fields)) } catch (e: IOException) {
            throw PhoneProviderError("Hugging Face couldn't be reached: ${e.words()}")
        }
        val o = parseObject(heard.body)
        val token = o?.text("access_token")
        if (heard.status != 200 || token.isNullOrEmpty()) {
            if (heard.status in 400..499) throw Refused()
            throw PhoneProviderError("Hugging Face didn't answer the sign-in (${heard.status}). Try again in a moment.")
        }
        return Granted(token, o.text("refresh_token"), o.number("expires_in")?.let { now() + (it * 1000).toLong() })
    }

    companion object {
        const val ID = "huggingface"
        private const val RECORD = "huggingface.account"
        /**
         * Trek's client at Hugging Face is this file on Trek's site (a Client ID Metadata Document): no
         * registration and no secret, as suits an app whose source is public.
         */
        const val CLIENT_ID = "https://trekdesktop.com/.well-known/oauth-cimd"
        const val CALLBACK_PATH = "/callback"
        /** Who you are; Inference Providers; public models whose owners gave you access. */
        val SCOPES = listOf("openid", "profile", "inference-api", "gated-repos")
        const val SITE = "https://huggingface.co"
        /** Where a token is made, with the one permission it needs ticked. */
        const val TOKENS_PAGE = "https://huggingface.co/settings/tokens/new?ownUserPermissions=inference.serverless.write&tokenType=fineGrained"
        const val USAGE = "https://huggingface.co/settings/inference-providers/overview"

        fun ended() = PhoneProviderError("Your Hugging Face sign-in has ended. Sign in again in Settings › ${ThisDevice.NAME} › Hugging Face.")
    }
}
