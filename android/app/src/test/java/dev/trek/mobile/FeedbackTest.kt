package dev.trek.mobile

import dev.trek.mobile.model.Feedback
import dev.trek.mobile.model.FeedbackDiagnostics
import dev.trek.mobile.model.FeedbackFailed
import dev.trek.mobile.model.FeedbackKind
import dev.trek.mobile.model.FeedbackSender
import dev.trek.mobile.model.PostHogProject
import dev.trek.mobile.ui.settings.summary
import java.net.UnknownHostException
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.HttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** PostHog's stand-in: answers `status` (or fails), and keeps what it was given. */
private class FakePostHog : FeedbackSender {
    var status = 200
    var offline = false
    val posted = mutableListOf<Pair<HttpUrl, JsonObject>>()

    override suspend fun post(body: String, url: HttpUrl): Int {
        if (offline) throw UnknownHostException(url.host)
        posted += url to Json.parseToJsonElement(body).jsonObject
        return status
    }
}

/** As the iPhone's FeedbackTests. */
class FeedbackTest {
    // Made as the test runs: written out, it would look like a real one.
    private val key = "phc_" + "0123456789" + "abcdefABCDEF"
    private val project = PostHogProject(key, "https://us.i.posthog.com")

    private fun bug(message: String = "The thread list froze", email: String = "") =
        Feedback(FeedbackKind.bug, message, email, FeedbackDiagnostics("0.4.41", "Android", "15", "aarch64"))
    private fun JsonObject.text(key: String) = this[key]?.jsonPrimitive?.content

    @Test fun onlyAProjectKeyIsAKey() {
        assertEquals(project, PostHogProject.from(key, ""))
        // A build without the settings leaves them empty.
        assertNull(PostHogProject.from("", ""))
        assertNull(PostHogProject.from(key.replace("phc_", "phx_"), null))
        assertNull(PostHogProject.from(key, "http://example.com"))
        assertEquals("https://eu.i.posthog.com/batch/", PostHogProject.from(key, "https://eu.i.posthog.com/")?.batchUrl.toString())
    }

    @Test fun itNeedsAMessageAndAnEmailThatCouldBeOne() {
        assertEquals("Write what happened first.", bug("   ").problem)
        assertEquals("That email address doesn't look right.", bug(email = "me at example").problem)
        assertTrue(bug(email = "me@example").problem != null)
        assertNull(bug(email = " me@example.com ").problem)
        assertNull(bug().problem)
    }

    @Test fun theEventCarriesThePhoneOnlyWithDiagnostics() {
        val body = bug(email = "me@example.com").body(key)
        assertEquals(key, body.text("api_key"))
        val event = body["batch"]!!.jsonArray.first().jsonObject
        assertEquals("feedback", event.text("event"))
        val p = event["properties"]!!.jsonObject
        assertEquals("The thread list froze", p.text("message"))
        assertEquals("me@example.com", p.text("email"))
        assertEquals("Android", p.text("\$os"))
        assertEquals("false", p.text("\$process_person_profile"))
        val q = bug().copy(diagnostics = null).properties
        assertTrue(q["\$os"] == null && q["\$app_version"] == null && q["email"] == null)
        assertEquals("false", q.text("diagnostics"))
    }

    @Test fun theReportSaysWhatWouldGoAndTheIssueLeavesTheEmailOut() {
        val report = bug(email = "me@example.com").report
        assertTrue(report.startsWith("Trek feedback: Bug\n\nThe thread list froze"))
        assertTrue(report.contains("Reply to: me@example.com") && report.contains("Android 15, aarch64"))
        assertEquals("Sends your message and email, Trek 0.4.41 on Android 15 (aarch64).", bug(email = "me@example.com").summary)
        assertEquals("Sends your message, and nothing else.", bug().copy(diagnostics = null).summary)
        val url = bug(email = "me@example.com").githubIssueUrl
        assertEquals("The thread list froze", url.queryParameter("title"))
        assertEquals("bug", url.queryParameter("labels"))
        val body = url.queryParameter("body")!!
        assertTrue(body.contains("The thread list froze") && body.contains("Android 15"))
        assertFalse("an issue is public", url.toString().contains("example.com"))
    }

    @Test fun itGoesToPostHogAndSaysWhenItDidnt() {
        fun send(to: PostHogProject?, with: FakePostHog) = runBlocking { bug().send(to, with) }
        fun refused(to: PostHogProject?, with: FakePostHog) = assertThrows(FeedbackFailed::class.java) { send(to, with) }.message!!
        val posthog = FakePostHog()
        send(project, posthog)
        assertEquals(listOf("https://us.i.posthog.com/batch/"), posthog.posted.map { it.first.toString() })
        posthog.status = 503
        assertTrue(refused(project, posthog).contains("PostHog answered 503"))
        posthog.offline = true
        assertTrue(refused(project, posthog).contains("no connection"))
        // Without a key nothing goes at all.
        val untouched = FakePostHog()
        assertEquals(FeedbackFailed.NO_KEY, refused(null, untouched))
        assertTrue(untouched.posted.isEmpty())
    }
}
