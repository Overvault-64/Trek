package dev.trek.mobile.model

import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.LoopbackSignIn
import dev.trek.mobile.net.PortTaken
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ConnectionsList
import dev.trek.mobile.proto.DoPhoneSignIn
import dev.trek.mobile.proto.PhoneSignInPage
import dev.trek.mobile.proto.PhoneSignInReply
import dev.trek.mobile.proto.PhoneSignInStep
import dev.trek.mobile.proto.maySignIn
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeout

// The computer starts a connection's sign-in and says which page to open and which port it comes
// back to; this opens it over the app, takes what comes back, and hands it to the computer, which
// checks it and finishes. The sign-in is the computer's: nothing of it is kept here.

/** How an action on a connection went. */
data class ConnectionOutcome(
    /** The connections after it; null when it wasn't done at all. */
    val list: ConnectionsList? = null,
    /** Why it, or its sign-in, didn't go through. */
    val why: String? = null,
    /** The sign-in here, if it came to one. */
    val signIn: SignIn = SignIn.None,
) {
    enum class SignIn { None, Done, Closed }

    /** Why it failed, who signed in, or `said`. A page that was closed is only spoken of: whoever closed it sees that it's gone. */
    fun said(said: String?, before: ConnectionsList?): ConnectionSaid? {
        if (why != null) return ConnectionSaid(why, error = true, shown = list?.says(why) != true)
        return when (signIn) {
            SignIn.Done -> ConnectionSaid(list?.newAccount(before)?.let { "Signed in to $it" } ?: "Signed in")
            SignIn.Closed -> ConnectionSaid("Not signed in", shown = false)
            SignIn.None -> said?.let { ConnectionSaid(it) }
        }
    }
}

/** How it went, in words: on screen too, unless the page says it already. */
data class ConnectionSaid(val text: String, val error: Boolean = false, val shown: Boolean = true)

/** The address of the account that `before` didn't have. */
fun ConnectionsList.newAccount(before: ConnectionsList?): String? {
    val had = before?.groups.orEmpty().flatMap { it.accounts }.map { it.title }.toSet()
    return groups.flatMap { it.accounts }.map { it.title }.firstOrNull { it !in had }
}

/** Whether the page that lists them says `why` already. */
fun ConnectionsList.says(why: String): Boolean = servers.any { it.detail == why || it.words == why } ||
    groups.any { g -> g.adding.any { it.words == why } || g.accounts.any { it.words == why } }

/** Said where a sign-in starts. */
fun signInLine(name: String, here: Boolean): String =
    if (here) "You sign in here. $name keeps the sign-in, this phone doesn't."
    else "The sign-in opens in the browser on $name, to finish there."

/** How long the page may stay open: the computer gives up on a sign-in after five minutes. */
const val SIGN_IN_LIMIT_MS = 290_000L

/** One step takes as long as the computer needs to reach the service. */
private const val STEP_MS = 120_000L

/** Does `action`, with the sign-in it leads to, if any, in a browser here. */
internal class ConnectionSignIn(
    private val name: String,
    private val state: () -> ConnectionState?,
    private val send: suspend (DoPhoneSignIn, Long) -> PhoneSignInReply,
    private val connections: suspend () -> ConnectionsList?,
) {
    /** What the computer said to a step. */
    private data class Said(
        val list: ConnectionsList? = null,
        val page: PhoneSignInPage? = null,
        val why: String? = null,
        /** How it went isn't known: the connection went before the answer came. */
        val unheard: Boolean = false,
    ) {
        fun outcome(signIn: ConnectionOutcome.SignIn = ConnectionOutcome.SignIn.None) = ConnectionOutcome(
            list, if (signIn == ConnectionOutcome.SignIn.Closed) null else why, if (unheard) ConnectionOutcome.SignIn.None else signIn,
        )
        fun failed(why: String) = ConnectionOutcome(list, why)
    }

    suspend fun run(action: ConnectionAction, browser: SignInBrowser, limitMs: Long = SIGN_IN_LIMIT_MS): ConnectionOutcome {
        var said = step(PhoneSignInStep.Begin(action))
        // The connections as they were last heard, where the next answer hasn't any: what was
        // added stays added when the sign-in itself is lost.
        suspend fun next(it: PhoneSignInStep): Said {
            val after = step(it)
            return after.copy(list = after.list ?: said.list)
        }
        // A port that's taken here is asked for again, at another, a few times.
        repeat(4) {
            val page = said.page ?: return said.outcome()
            val opens = page.opens
                ?: return next(PhoneSignInStep.Cancel(page.attempt)).failed("$name sent a sign-in page that can't be opened here. Sign in on $name.")
            try {
                val back = withTimeout(limitMs) { LoopbackSignIn.run(browser, opens.path, opens.state, opens.port) { opens.url } }
                    ?: return next(PhoneSignInStep.Cancel(page.attempt)).outcome(ConnectionOutcome.SignIn.Closed)
                return next(PhoneSignInStep.Finish(page.attempt, back.encodedQuery.orEmpty())).outcome(ConnectionOutcome.SignIn.Done)
            } catch (_: PortTaken) {
                said = next(PhoneSignInStep.AnotherPort(page.attempt))
            } catch (_: TimeoutCancellationException) {
                browser.close()
                return next(PhoneSignInStep.Cancel(page.attempt)).failed("The sign-in wasn't finished within five minutes. Try again.")
            } catch (e: RequestFailed) {
                return next(PhoneSignInStep.Cancel(page.attempt)).failed(e.message.orEmpty())
            }
        }
        said.page?.let { said = next(PhoneSignInStep.Cancel(it.attempt)) }
        return said.failed("Another app on this phone is in the way of the sign-in. Close it and try again.")
    }

    /**
     * One step, once the link is up: after a trip to a password manager it's being made again when
     * the page comes back, and what's secret isn't held for it.
     */
    private suspend fun step(step: PhoneSignInStep): Said {
        linked(if (step is PhoneSignInStep.Begin) 40 else 120)
        return try {
            send(DoPhoneSignIn(step), STEP_MS).let { Said(it.connections, it.page, it.why) }
        } catch (e: RequestFailed) {
            // It went, and how it ended is in the connections.
            val now = if (e.code == RequestFailed.UNSURE && step is PhoneSignInStep.Finish) { linked(40); connections() } else null
            if (now != null) Said(now, unheard = true) else Said(why = e.message.orEmpty())
        }
    }

    /** Waits for the link while it's being made, `tries` quarters of a second at most. */
    private suspend fun linked(tries: Int) = repeat(tries) {
        when (state()) {
            is ConnectionState.Connected, is ConnectionState.Unauthorized, is ConnectionState.IdentityChanged, null -> return
            else -> delay(250)
        }
    }
}

/** It can be finished here: the action leads to a sign-in, and there's a computer that hands it over. */
internal fun ConnectionAction.signsIn(here: Boolean) = here && maySignIn
