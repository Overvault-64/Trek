package dev.trek.mobile.model

import android.os.Build
import dev.trek.mobile.BuildConfig
import java.io.IOException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.UnknownHostException
import java.time.Instant
import java.time.temporal.ChronoUnit
import java.util.UUID
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

// Feedback from the phone (Settings › Send feedback…), as the computer's form sends it: what
// happened, a bug, an idea or something else, an email if the user would like a reply, and, unless
// they turn it off, the app's version, Android's and the architecture. It goes straight to PostHog
// as a `feedback` event with the project key the app was built with (docs/PRIVACY.md); without
// one, or in the demo, nothing is sent and the report is copied instead.

@Suppress("EnumEntryName")
enum class FeedbackKind(val label: String, val placeholder: String) {
    bug("Bug", "What happened, and what did you expect?"),
    idea("Idea", "What would you like Trek to do?"),
    other("Other", "What's on your mind?"),
}

/** What "Include diagnostics" adds. */
data class FeedbackDiagnostics(val appVersion: String, val os: String, val osVersion: String, val arch: String) {
    companion object {
        val here: FeedbackDiagnostics
            get() = FeedbackDiagnostics(
                BuildConfig.VERSION_NAME, "Android", Build.VERSION.RELEASE.orEmpty(),
                when (val abi = Build.SUPPORTED_ABIS?.firstOrNull().orEmpty()) { "arm64-v8a" -> "aarch64"; else -> abi },
            )
    }
}

data class Feedback(
    val kind: FeedbackKind = FeedbackKind.bug,
    val message: String = "",
    val email: String = "",
    val diagnostics: FeedbackDiagnostics? = null,
) {
    val trimmedMessage: String get() = message.trim()
    val trimmedEmail: String get() = email.trim()

    /** What's wrong with it as typed, if anything. */
    val problem: String?
        get() = when {
            trimmedMessage.isEmpty() -> "Write what happened first."
            trimmedEmail.isNotEmpty() && !plausible(trimmedEmail) -> "That email address doesn't look right."
            else -> null
        }

    /** The `feedback` event's properties: the phone's details only with diagnostics. */
    val properties: JsonObject
        get() = buildJsonObject {
            put("\$lib", "trek-android")
            put("\$process_person_profile", false)
            put("\$geoip_disable", true)
            put("kind", kind.name)
            put("message", trimmedMessage)
            put("diagnostics", diagnostics != null)
            if (trimmedEmail.isNotEmpty()) put("email", trimmedEmail)
            diagnostics?.let {
                put("\$app_version", it.appVersion)
                put("\$os", it.os)
                put("\$os_version", it.osVersion)
                put("arch", it.arch)
            }
        }

    /** The request body PostHog's batch API takes. A one-off id: feedback is tied to nothing. */
    fun body(apiKey: String, at: Instant = Instant.now(), id: UUID = UUID.randomUUID()): JsonObject = buildJsonObject {
        put("api_key", apiKey)
        put("batch", buildJsonArray {
            add(buildJsonObject {
                put("event", "feedback")
                put("distinct_id", id.toString())
                put("properties", properties)
                put("timestamp", at.truncatedTo(ChronoUnit.MILLIS).toString())
                put("uuid", UUID.randomUUID().toString())
            })
        })
    }

    /** The report as text: what the form shows before sending, and what Copy report copies. */
    val report: String
        get() = buildString {
            append("Trek feedback: ${kind.label}\n\n$trimmedMessage\n")
            if (trimmedEmail.isNotEmpty()) append("\nReply to: $trimmedEmail\n")
            append(diagnostics?.let { "\nTrek ${it.appVersion} for Android\n${it.os} ${it.osVersion}, ${it.arch}\n" } ?: "\nNo diagnostics.\n")
        }

    /** A new GitHub issue, filled in; never the email (an issue is public). */
    val githubIssueUrl: HttpUrl
        get() {
            val body = "$trimmedMessage\n" + diagnostics?.let { "\n**Trek** ${it.appVersion} for Android · ${it.os} ${it.osVersion}, ${it.arch}\n" }.orEmpty()
            val url = "https://github.com/dokyit/Trek/issues/new".toHttpUrl().newBuilder()
                .addQueryParameter("title", trimmedMessage.lineSequence().first().take(80)).addQueryParameter("body", body)
            when (kind) {
                FeedbackKind.bug -> url.addQueryParameter("labels", "bug")
                FeedbackKind.idea -> url.addQueryParameter("labels", "enhancement")
                FeedbackKind.other -> Unit
            }
            return url.build()
        }

    /** Sends it to `project` through `sender`; [FeedbackFailed] when it didn't go. */
    suspend fun send(project: PostHogProject?, sender: FeedbackSender) {
        if (project == null) throw FeedbackFailed(FeedbackFailed.NO_KEY)
        val status = try {
            sender.post(body(project.key).toString(), project.batchUrl)
        } catch (e: IOException) {
            val offline = e is UnknownHostException || e is ConnectException || e is NoRouteToHostException
            throw FeedbackFailed.because(if (offline) "no connection" else e.message ?: "it didn't answer")
        }
        if (status !in 200..299) throw FeedbackFailed.because("PostHog answered $status")
    }

    companion object {
        /** One `@`, a dot after it, no spaces. */
        fun plausible(email: String): Boolean {
            val parts = email.split('@')
            if (parts.size != 2 || parts[0].isEmpty() || email.any(Char::isWhitespace)) return false
            return '.' in parts[1] && !parts[1].startsWith('.') && !parts[1].endsWith('.')
        }
    }
}

/**
 * The PostHog project the app was built with: `TREK_POSTHOG_KEY` and `TREK_POSTHOG_HOST` where it
 * was built (the same as the computer's). Only a project key, which can add events and read nothing.
 */
data class PostHogProject(val key: String, val host: String) {
    val hostName: String get() = host.removePrefix("https://")
    val batchUrl: HttpUrl get() = "$host/batch/".toHttpUrl()

    companion object {
        const val DEFAULT_HOST = "https://us.i.posthog.com"

        fun from(key: String?, host: String?): PostHogProject? {
            val k = key?.trim().orEmpty()
            if (!k.startsWith("phc_") || k.length < 20) return null
            val h = host?.trim().orEmpty().ifEmpty { DEFAULT_HOST }
            if (!h.startsWith("https://")) return null
            return PostHogProject(k, h.trimEnd('/'))
        }

        /** The app's, if it was built with one. */
        val compiled: PostHogProject? get() = from(BuildConfig.POSTHOG_KEY, BuildConfig.POSTHOG_HOST)
    }
}

class FeedbackFailed(message: String) : Exception(message) {
    companion object {
        /** The app was built without a key. */
        const val NO_KEY = "This build can't send reports. Copy the report and email it to support@trekdesktop.com, or report it on GitHub."
        fun because(why: String) = FeedbackFailed("Couldn't send it ($why). Try again, or copy the report.")
    }
}

/** What posts a report: PostHog over the network, or a stand-in in tests. The answer's status. */
fun interface FeedbackSender { suspend fun post(body: String, url: HttpUrl): Int }

object HttpFeedback : FeedbackSender {
    private val http by lazy { OkHttpClient.Builder().callTimeout(20, TimeUnit.SECONDS).build() }

    override suspend fun post(body: String, url: HttpUrl): Int = withContext(Dispatchers.IO) {
        http.newCall(Request.Builder().url(url).post(body.toRequestBody("application/json".toMediaType())).build()).execute().use { it.code }
    }
}
