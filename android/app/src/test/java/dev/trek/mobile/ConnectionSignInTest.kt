package dev.trek.mobile

import dev.trek.mobile.demo.DemoConnections
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.ConnectionOutcome
import dev.trek.mobile.model.ConnectionOutcome.SignIn
import dev.trek.mobile.model.ConnectionSaid
import dev.trek.mobile.model.Integrations
import dev.trek.mobile.model.signInLine
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.LoopbackListener
import dev.trek.mobile.net.LoopbackSignIn
import dev.trek.mobile.net.OAuthCallback
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ConnectionAccount
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ConnectionAdding
import dev.trek.mobile.proto.ConnectionCatalog
import dev.trek.mobile.proto.ConnectionGroup
import dev.trek.mobile.proto.ConnectionRow
import dev.trek.mobile.proto.ConnectionStep
import dev.trek.mobile.proto.ConnectionsList
import dev.trek.mobile.proto.DoConnectionAction
import dev.trek.mobile.proto.DoPhoneSignIn
import dev.trek.mobile.proto.GetConnectionCatalog
import dev.trek.mobile.proto.GetConnections
import dev.trek.mobile.proto.PhoneSignInPage
import dev.trek.mobile.proto.PhoneSignInReply
import dev.trek.mobile.proto.PhoneSignInStep
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ServerState
import dev.trek.mobile.proto.carriesSecret
import dev.trek.mobile.proto.maySignIn
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.ui.integrations.added
import dev.trek.mobile.ui.integrations.line
import dev.trek.mobile.ui.integrations.spoken
import java.net.BindException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A connection's sign-in on this phone, as the iPhone's ConnectionSignInTests: the steps the
 * computer is sent, what comes back to the port it named, and every way it can end. The computer
 * and the browser are stand-ins, the port is real. Codes and states are made up as each test runs.
 */
class ConnectionSignInTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun stop() = scope.cancel()

    private val row = ConnectionRow("notion", "notion", "Notion", remote = true, on = true, state = ServerState.connected, words = "Connected", next = ConnectionStep("sign_out"))
    private val rows = ConnectionsList(listOf(row))

    /** The computer: answers each step, and keeps what it was sent. */
    private inner class Computer(encrypted: Boolean = true, serves: Boolean = true) {
        val steps = mutableListOf<PhoneSignInStep>()
        val others = mutableListOf<ClientMessage>()
        @Volatile var state: ConnectionState = ConnectionState.Connected("10.0.0.2:7420")
        var answers: (PhoneSignInStep) -> PhoneSignInReply = { PhoneSignInReply() }
        val it = Integrations(
            "studio", { m, _ ->
                if (state !is ConnectionState.Connected) throw RequestFailed("Studio isn't connected.")
                if (m is DoPhoneSignIn) {
                    steps += m.step
                    ServerMessage.Reply("phone_sign_in", null, wireJson.encodeToJsonElement(answers(m.step)).jsonObject)
                } else {
                    others += m
                    ServerMessage.Reply("connections", null, wireJson.encodeToJsonElement(rows).jsonObject)
                }
            }, { encrypted }, scope,
            name = { "Studio" }, state = { state }, serves = { serves && it == "phone_sign_in" },
        )
    }

    /** What the user does in the browser; returning is closing it. */
    private class Browser(val act: suspend (String) -> Unit) : SignInBrowser {
        @Volatile var closed = false
        override suspend fun show(page: String) = act(page)
        override fun close() { closed = true }
    }
    private val noPage = Browser { throw AssertionError("nothing to open") }

    private fun made() = UUID.randomUUID().toString()
    private fun free() = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { it.localPort }
    private fun page(port: Int, state: String, attempt: Long = 7, base: String = "https://auth.example.com/authorize") =
        PhoneSignInPage(attempt, "$base?client_id=c&redirect_uri=http%3A%2F%2F127.0.0.1%3A$port%2Fcallback&state=$state", "http://127.0.0.1:$port/callback")
    private fun said(page: PhoneSignInPage? = null, why: String? = null) = PhoneSignInReply(rows, page, why)
    private fun begins(page: PhoneSignInPage, then: PhoneSignInReply = said()): (PhoneSignInStep) -> PhoneSignInReply =
        { if (it is PhoneSignInStep.Begin) said(page) else then }

    /** What a browser does with the page's answer: asks this phone's port for it. The status, and where it's sent. */
    private suspend fun visit(port: Int, query: String, path: String = "/callback", host: String = "127.0.0.1:$port"): Pair<Int, String?> = withContext(Dispatchers.IO) {
        Socket("127.0.0.1", port).use { s ->
            s.soTimeout = 5_000
            s.getOutputStream().write("GET $path?$query HTTP/1.1\r\nHost: $host\r\n\r\n".toByteArray())
            val lines = s.getInputStream().bufferedReader().readLines()
            lines[0].split(' ')[1].toInt() to lines.firstOrNull { it.startsWith("Location: ") }?.removePrefix("Location: ")
        }
    }

    private fun json(m: ClientMessage, id: String? = null): JsonObject = wireJson.parseToJsonElement(m.encode(id)).jsonObject
    private fun JsonObject.text(key: String) = this[key]?.jsonPrimitive?.content

    // The steps

    @Test fun theStepsAreWhatTheComputerTakes() {
        val begin = json(DoPhoneSignIn(PhoneSignInStep.Begin(ConnectionAction.AddAccount("google", listOf("gmail")))), "4")
        assertTrue(begin.text("type") == "phone_sign_in" && begin.text("step") == "begin" && begin.text("id") == "4")
        val ask = begin["ask"]!!.jsonObject
        assertTrue(ask.text("action") == "add_account" && ask.text("group") == "google")
        assertEquals(listOf("gmail"), ask["apps"]!!.jsonArray.map { it.jsonPrimitive.content })
        val brought = "code=${made()}&state=s"
        val finish = DoPhoneSignIn(PhoneSignInStep.Finish(7, brought))
        assertTrue(json(finish).text("step") == "finish" && json(finish).text("attempt") == "7" && json(finish).text("answer") == brought)
        assertEquals("another_port", json(DoPhoneSignIn(PhoneSignInStep.AnotherPort(7))).text("step"))
        assertEquals("cancel", json(DoPhoneSignIn(PhoneSignInStep.Cancel(7))).text("step"))
        // Never over a link that isn't encrypted, and never in what a log line would print.
        for (s in listOf(PhoneSignInStep.Begin(ConnectionAction.SignIn("notion")), PhoneSignInStep.Finish(7, brought), PhoneSignInStep.AnotherPort(7))) {
            assertTrue(DoPhoneSignIn(s).carriesSecret)
        }
        assertFalse(finish.toString().contains("code="))
        assertFalse(page(50123, "only-here").toString().contains("only-here"))
        assertFalse(said(page(50123, "only-here")).toString().contains("only-here"))
    }

    @Test fun theComputersReplyIsRead() {
        val reply = ServerMessage.decode(
            """{"type":"phone_sign_in","re":"4","connections":{"servers":[],"groups":[]},"page":{"attempt":9,"url":"https://a.example.com/?state=s&redirect_uri=http%3A%2F%2F127.0.0.1%3A50123%2Fcallback","redirect":"http://127.0.0.1:50123/callback"}}""",
        ) as ServerMessage.Reply
        assertEquals("4", reply.re)
        val read = reply.read<PhoneSignInReply>()
        val opens = read.page!!.opens!!
        assertTrue(read.why == null && opens.port == 50123 && opens.path == "/callback" && opens.state == "s")
    }

    @Test fun onlyAnEncryptedPageThatComesBackHereOpens() {
        fun opens(url: String, redirect: String = "http://127.0.0.1:50123/callback") = PhoneSignInPage(1, url, redirect).opens != null
        val back = "redirect_uri=http%3A%2F%2F127.0.0.1%3A50123%2Fcallback"
        assertTrue(opens("https://a.example.com/o?state=s&$back"))
        assertFalse("in the open", opens("http://a.example.com/o?state=s&$back"))
        assertFalse("no state to know the answer by", opens("https://a.example.com/o?$back"))
        assertFalse("it goes elsewhere", opens("https://a.example.com/o?state=s&redirect_uri=https%3A%2F%2Felsewhere.example.com"))
        assertFalse(opens("https://a.example.com/o?state=s&$back", "http://10.0.0.9:50123/callback"))
        assertFalse(opens("https://someone@a.example.com/o?state=s&$back"))
        assertFalse(opens("trek://pair?state=s&$back"))
    }

    // The whole way

    @Test fun itSignsInHereAndTheComputerGetsWhatCameBack() = runBlocking {
        val mac = Computer()
        val port = free(); val state = made(); val code = made()
        mac.answers = begins(page(port, state))
        val browser = Browser {
            // Another's answer, another path, and a page that points its own name here change nothing.
            assertEquals(404, visit(port, "code=x&state=theirs").first)
            assertEquals(404, visit(port, "code=x&state=$state", path = "/other").first)
            assertEquals(404, visit(port, "code=x&state=$state", host = "elsewhere.example.com").first)
            assertEquals(302 to LoopbackSignIn.CLOSING, visit(port, "code=$code&state=$state&scope=a%20b"))
            awaitCancellation()
        }
        val went = mac.it.signInHere(ConnectionAction.SignIn("notion"), browser)
        assertTrue(went.signIn == SignIn.Done && went.why == null && went.list?.servers?.first()?.name == "notion")
        assertTrue("the page is taken away", browser.closed)
        assertEquals(listOf(PhoneSignInStep.Begin(ConnectionAction.SignIn("notion")), PhoneSignInStep.Finish(7, "code=$code&state=$state&scope=a%20b")), mac.steps)
        assertEquals("the pages show what it said", "notion", mac.it.connections.value.value?.servers?.first()?.name)
    }

    @Test fun whatTheComputerSaysOfItIsSaid() = runBlocking {
        val mac = Computer()
        val port = free(); val state = made()
        val why = "That's club@example.com. Sign in as maya@example.com."
        mac.answers = begins(page(port, state), said(why = why))
        val went = mac.it.signInHere(ConnectionAction.AccountSignIn("gmail"), Browser { visit(port, "error=access_denied&state=$state") })
        assertEquals(ConnectionSaid(why, error = true), went.said(null, null))
    }

    @Test fun closingThePageEndsItOnTheComputerAndSaysNothing() = runBlocking {
        val mac = Computer()
        mac.answers = begins(page(free(), "s"))
        val went = mac.it.signInHere(ConnectionAction.SignIn("notion"), Browser {})
        assertTrue(went.signIn == SignIn.Closed && went.why == null)
        assertEquals(PhoneSignInStep.Cancel(7), mac.steps.last())
        assertEquals(false, went.said(null, null)?.shown)
    }

    @Test fun itDoesntStayOpenForEver() = runBlocking {
        val mac = Computer()
        val port = free()
        mac.answers = begins(page(port, "s"))
        val went = mac.it.signInHere(ConnectionAction.SignIn("notion"), Browser { awaitCancellation() }, limitMs = 300)
        assertTrue(went.why!!.contains("five minutes"))
        assertEquals(PhoneSignInStep.Cancel(7), mac.steps.last())
        // And its port is let go: once the thread that listened there has returned, a moment later.
        val again = withTimeoutOrNull(1_000) {
            while (true) {
                val next = LoopbackListener("/callback") { true }
                try { return@withTimeoutOrNull next.start(port).also { next.stop() } } catch (_: BindException) { delay(20) }
            }
        }
        assertEquals(port, again)
    }

    @Test fun aPageThatCantBeShownSaysWhy() = runBlocking {
        val mac = Computer()
        mac.answers = begins(page(free(), "s"))
        val went = mac.it.signInHere(ConnectionAction.SignIn("notion"), Browser { throw RequestFailed("This phone has no browser to sign in with.") })
        assertEquals("This phone has no browser to sign in with.", went.why)
        assertEquals(PhoneSignInStep.Cancel(7), mac.steps.last())
    }

    @Test fun aPortThatsTakenIsAskedForAgainAtAnother() = runBlocking {
        val mac = Computer()
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { other ->
            val taken = other.localPort
            val port = free()
            mac.answers = {
                when (it) {
                    is PhoneSignInStep.Begin -> said(page(taken, "first"))
                    is PhoneSignInStep.AnotherPort -> said(page(port, "second", attempt = 8))
                    else -> said()
                }
            }
            val went = mac.it.signInHere(ConnectionAction.SignIn("notion"), Browser {
                assertEquals("the first page was never opened", "second", OAuthCallback(it.toHttpUrl())["state"])
                visit(port, "code=c&state=second")
            })
            assertEquals(SignIn.Done, went.signIn)
            assertEquals(
                listOf(PhoneSignInStep.Begin(ConnectionAction.SignIn("notion")), PhoneSignInStep.AnotherPort(7), PhoneSignInStep.Finish(8, "code=c&state=second")),
                mac.steps,
            )
            // Every one taken: it ends, rather than going round for ever.
            mac.answers = { if (it is PhoneSignInStep.Cancel) said() else said(page(taken, "s")) }
            val stuck = mac.it.signInHere(ConnectionAction.SignIn("notion"), noPage)
            assertTrue(stuck.why != null && stuck.signIn == SignIn.None)
            assertEquals(PhoneSignInStep.Cancel(7), mac.steps.last())
        }
    }

    /** The trip to a password manager: the link drops meanwhile, and is waited for. */
    @Test fun aTripToAnotherAppDoesntLoseIt() = runBlocking {
        val mac = Computer()
        val port = free(); val state = made()
        mac.answers = begins(page(port, state))
        val went = mac.it.signInHere(ConnectionAction.SignIn("notion"), Browser {
            mac.state = ConnectionState.Searching("Away")
            scope.launch { delay(900); mac.state = ConnectionState.Connected("10.0.0.2:7420") }
            visit(port, "code=c&state=$state")
        })
        assertTrue(went.signIn == SignIn.Done && went.why == null)
        assertEquals(PhoneSignInStep.Finish(7, "code=c&state=$state"), mac.steps.last())
    }

    /** The link went after the answer did: how it ended is in the connections, asked for again. */
    @Test fun anAnswerThatWentIsntSentTwice() = runBlocking {
        val mac = Computer()
        val port = free()
        mac.answers = {
            if (it is PhoneSignInStep.Begin) said(page(port, "s")) else {
                // The link has just gone, and is back in a moment.
                mac.state = ConnectionState.Searching("")
                scope.launch { delay(400); mac.state = ConnectionState.Connected("10.0.0.2:7420") }
                throw RequestFailed("The connection dropped.", RequestFailed.UNSURE)
            }
        }
        val went = mac.it.signInHere(ConnectionAction.SignIn("notion"), Browser { visit(port, "code=c&state=s") })
        assertTrue(went.list != null && went.why == null && went.signIn == SignIn.None)
        assertEquals(2, mac.steps.size)
        assertEquals(listOf<ClientMessage>(GetConnections), mac.others)
    }

    /** What was added when it began stays added, also when the answer is refused or lost. */
    @Test fun theConnectionsAreKeptWhenTheEndIsLost() = runBlocking {
        val mac = Computer()
        val port = free()
        val why = "That sign-in is over. Start it again."
        mac.answers = { if (it is PhoneSignInStep.Begin) said(page(port, "s")) else throw RequestFailed(why, "not_found") }
        val went = mac.it.signInHere(ConnectionAction.Add("notion", emptyList()), Browser { visit(port, "code=c&state=s") })
        assertTrue(went.why == why && went.signIn != SignIn.Closed)
        assertEquals("notion", went.list?.servers?.first()?.name)
    }

    @Test fun whatNeedsNoPageIsJustDone() = runBlocking {
        val mac = Computer()
        mac.answers = { said() }
        val went = mac.it.signInHere(ConnectionAction.SetOn("notion", true), noPage)
        assertTrue(went.list != null && went.signIn == SignIn.None && went.why == null)
        // Refused before it began.
        val busy = "It's being signed in to already. Cancel that first."
        mac.answers = { throw RequestFailed(busy, "conflict") }
        val no = mac.it.signInHere(ConnectionAction.SignIn("notion"), noPage)
        assertTrue(no.list == null && no.why == busy)
        // A page that isn't one to open here: the computer is told it's over.
        mac.answers = begins(page(50123, "s", base = "http://auth.example.com/"))
        assertTrue(mac.it.signInHere(ConnectionAction.SignIn("notion"), noPage).why!!.contains("Studio"))
        assertEquals(PhoneSignInStep.Cancel(7), mac.steps.last())
    }

    // Where it can't

    @Test fun anOlderTrekAndAPlainLinkDoAsTheyDid() = runBlocking {
        for (mac in listOf(Computer(serves = false), Computer(encrypted = false))) {
            assertFalse(mac.it.signsInHere)
            val went = mac.it.connect(ConnectionAction.SignIn("notion"), noPage)
            assertTrue(went.why == null && mac.steps.isEmpty())
            assertEquals(listOf<ClientMessage>(DoConnectionAction(ConnectionAction.SignIn("notion"))), mac.others)
        }
        assertTrue(Computer().it.signsInHere)
        assertTrue(signInLine("Studio", false).contains("browser on Studio"))
        assertFalse(signInLine("Studio", true).contains("browser"))
    }

    /** Asked all the same over a plain link, none of it goes. */
    @Test fun nothingOfItGoesOverAPlainLink() = runBlocking {
        val mac = Computer(encrypted = false)
        assertTrue(mac.it.signInHere(ConnectionAction.SignIn("notion"), noPage).why!!.contains("encrypt"))
        assertTrue(mac.steps.isEmpty())
    }

    @Test fun onlyWhatCanSignInBeginsOne() {
        assertTrue(ConnectionAction.AddAccount("google").maySignIn)
        assertTrue(ConnectionAction.AppOn("gmail", "googledrive", true).maySignIn)
        assertFalse(ConnectionAction.AppOn("gmail", "googledrive", false).maySignIn)
        assertFalse(ConnectionAction.Remove("notion").maySignIn || ConnectionAction.RemoveAccount("gmail").maySignIn)
        assertFalse(ConnectionAction.CancelSignIn("notion").maySignIn)
    }

    // How it went, in words

    private fun accounts(vararg who: String) = ConnectionsList(
        groups = listOf(ConnectionGroup("google", "Google", accounts = who.map { ConnectionAccount(it, it, true, ServerState.connected, next = ConnectionStep("none")) })),
    )

    @Test fun theNewAccountIsNamedByItsAddress() {
        val went = ConnectionOutcome(accounts("maya@example.com", "club@example.com"), signIn = SignIn.Done)
        assertEquals("Signed in to club@example.com", went.said(null, accounts("maya@example.com"))?.text)
    }

    @Test fun howItWentIsAlwaysSpoken() {
        val why = "You picked maya@example.com in the browser."
        val failed = ConnectionsList(groups = listOf(ConnectionGroup("google", "Google", adding = listOf(ConnectionAdding("google+1", why, failed = true)))))
        assertEquals(ConnectionSaid(why, error = true, shown = false), ConnectionOutcome(failed, why).said(null, null))
        assertEquals(ConnectionSaid(why, error = true), ConnectionOutcome(why = why).said(null, null))
        assertEquals(ConnectionSaid("Not signed in", shown = false), ConnectionOutcome(signIn = SignIn.Closed).said(null, null))
        assertNull(ConnectionOutcome().said(null, null))
    }

    @Test fun whatWasAddedIsSaidWhateverBecameOfItsSignIn() {
        assertNull(ConnectionOutcome(why = "No.").added("Notion", "Added Notion"))
        assertEquals(ConnectionSaid("No.", error = true), ConnectionOutcome(rows, "No.").added("Notion", "Added Notion"))
        assertEquals("Added Notion", ConnectionOutcome(rows).added("Notion", "Added Notion")?.text)
        assertEquals("Signed in to Notion", ConnectionOutcome(rows, signIn = SignIn.Done).added("Notion", "")?.text)
        assertEquals("Added Notion, not signed in yet", ConnectionOutcome(rows, signIn = SignIn.Closed).added("Notion", "")?.text)
    }

    // The demo and the catalog

    @Test fun catalogSearchFindsWhatTheComputersDoes() {
        val catalog = DemoConnections().catalog()
        fun ids(q: String, category: String? = null) = catalog.search(q, category).map { it.id }
        assertEquals(catalog.entries.size, ids("").size)
        // Every word, anywhere in the entry, whatever the case.
        assertEquals(listOf("microsoft-365"), ids("OUTLOOK teams"))
        assertEquals("the category's name counts", setOf("github", "sentry", "supabase"), ids("developer").toSet())
        assertEquals("those whose name starts with it come first", "sentry", ids("se").first())
        assertEquals(listOf("notion", "obsidian"), ids("", "notes"))
        assertTrue(ids("zzz").isEmpty())
    }

    @Test fun aListedServerSaysHowItLetsTrekIn() {
        val catalog = DemoConnections().catalog()
        fun line(id: String, here: Boolean = false, client: Boolean = false) = catalog.entry(id)!!.access.line("Studio", here, client)
        assertEquals("You sign in once it's added.", line("slack"))
        assertEquals("You sign in here. Studio keeps the sign-in, this phone doesn't.", line("slack", here = true))
        assertEquals("It needs a key from supabase.com.", line("supabase"))
        assertEquals("It signs in with your own Google client: set one up once, then every Google connection uses it.", line("google-workspace"))
        assertEquals("You sign in here, with your own Google client.", line("google-workspace", here = true, client = true))
    }

    @Test fun demoAnswersConnections() {
        assertTrue("connections" in DemoHost.FEATURES)
        var now = 0L
        val demo = DemoConnections { now }
        fun list(m: ClientMessage) = (demo.answer(m) as ServerMessage.Reply).read<ConnectionsList>()
        fun does(a: ConnectionAction) = list(DoConnectionAction(a))
        assertTrue(list(GetConnections).servers.any { it.state == ServerState.needs_sign_in })
        assertEquals(2, list(GetConnections).group("google")?.accounts?.size)
        val signing = does(ConnectionAction.SignIn("microsoft-365")).servers.first { it.name == "microsoft-365" }
        assertEquals("K7QF-2XMB", signing.sign_in?.code)
        assertTrue(does(ConnectionAction.AddAccount("google", listOf("gmail"))).moving)
        now = 13_000
        val after = list(GetConnections)
        assertFalse(after.moving)
        assertEquals(ServerState.connected, after.servers.first { it.name == "microsoft-365" }.state)
        val new = after.group("google")!!.accounts.last()
        assertEquals(listOf("gmail"), new.apps?.filter { it.on }?.map { it.entry })
        assertEquals("${new.title}. Gmail", new.spoken())
        val refused = runCatching { does(ConnectionAction.Add("supabase", listOf(""))) }.exceptionOrNull()
        assertEquals("Access token is needed", refused?.message)
        assertEquals("Off", does(ConnectionAction.SetOn("github", false)).servers.first { it.name == "github" }.words)
        val catalog = (demo.answer(GetConnectionCatalog) as ServerMessage.Reply).read<ConnectionCatalog>()
        assertTrue(catalog.entry("github")?.added == true && catalog.entry("slack")?.added == false)
        assertNotNull(catalog.entry("google-workspace")?.access?.console)
    }
}
