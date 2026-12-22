package dev.trek.mobile.ui

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import dev.trek.mobile.model.Dictated
import java.util.Locale

/**
 * Voice input for the composer: the phone's speech recogniser with partial results, revised live
 * until the user keeps or drops the words, as Trek on iPhone dictates. The recogniser ends a round
 * after a pause; a fresh one starts at once, so listening goes on through it. Nothing here touches
 * the computer: dictation works whether or not one is connected. Main thread only.
 */
class Dictation(private val context: Context) {
    var listening by mutableStateOf(false)
        private set
    var heard by mutableStateOf(Dictated())
        private set
    /** Loudness of the last few seconds, 0…1, newest last: the composer's waveform. */
    var levels by mutableStateOf(listOf<Float>())
        private set

    private var recognizer: SpeechRecognizer? = null
    /** The recogniser keeps the audio on the phone. */
    private var onDevice = false
    /**
     * The round listening now. Each round has its own listener; one from an older round (a late
     * result or error from the round before) is ignored, so it can't settle words twice or open a
     * second round.
     */
    private var generation = 0
    private var onFailure: ((String) -> Unit)? = null
    private var pendingLevel = 0f
    private var lastLevelAt = 0L
    /** Rounds restarted within a blink of each other: a recogniser that ends at once every time is broken. */
    private var restarts = 0
    private var lastRestartAt = 0L

    /** Listen until [keep] or [drop]. The microphone permission is already granted. `failed` gets one plain sentence. */
    fun start(failed: (String) -> Unit) {
        if (listening) return
        onFailure = failed
        if (!SpeechRecognizer.isRecognitionAvailable(context)) {
            val language = Locale.getDefault().displayLanguage.ifEmpty { "your language" }
            return fail("Speech recognition isn't available for $language on this phone.")
        }
        // On the phone where it can be, as on the iPhone: the audio doesn't leave it.
        onDevice = if (Build.VERSION.SDK_INT >= 31) {
            runCatching { SpeechRecognizer.isOnDeviceRecognitionAvailable(context) }.getOrDefault(false)
        } else false
        val r = runCatching {
            if (onDevice && Build.VERSION.SDK_INT >= 31) SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
            else SpeechRecognizer.createSpeechRecognizer(context)
        }.getOrNull()
            ?: return fail("Speech recognition isn't available right now. Try again in a moment.")
        recognizer = r
        listening = true
        openRound()
    }

    /** Stop listening and hand back what was heard ("" when nothing was). */
    fun keep(): String {
        heard = heard.settle()
        val text = heard.text
        finish()
        return text
    }

    /** Stop listening and throw the words away. */
    fun drop() = finish()

    /** The words and bars a picture of the listening composer shows, with no recogniser. */
    internal fun showing(heard: Dictated, levels: List<Float>) {
        this.heard = heard
        this.levels = levels
        listening = true
    }

    private fun openRound() {
        generation += 1
        recognizer?.setRecognitionListener(Round(generation))
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, Locale.getDefault().toLanguageTag())
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            .putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, context.packageName)
            // Where the recogniser can't be on the phone alone, it's asked to stay there if it can.
            .apply { if (!onDevice) putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true) }
        runCatching { recognizer?.startListening(intent) }
            .onFailure { fail("Speech recognition isn't available right now. Try again in a moment.") }
    }

    /** The recogniser closed the round (it heard a pause, or nothing): keep it and start the next. */
    private fun nextRound() {
        heard = heard.settle()
        val now = SystemClock.elapsedRealtime()
        restarts = if (now - lastRestartAt < 300) restarts + 1 else 0
        lastRestartAt = now
        if (restarts > 10) return fail("Speech recognition stopped working. Tap the microphone to try again.")
        openRound()
    }

    /** For a round put off a moment while the recogniser is still busy with the last. */
    private val later = Handler(Looper.getMainLooper())

    private inner class Round(private val round: Int) : RecognitionListener {
        private val current get() = listening && round == generation

        override fun onReadyForSpeech(params: Bundle?) = Unit
        override fun onBeginningOfSpeech() = Unit
        override fun onBufferReceived(buffer: ByteArray?) = Unit
        override fun onEndOfSpeech() = Unit
        override fun onEvent(eventType: Int, params: Bundle?) = Unit

        override fun onRmsChanged(rmsdB: Float) {
            if (current) push(Dictated.level(rmsdB))
        }

        override fun onPartialResults(partialResults: Bundle?) {
            if (!current) return
            words(partialResults)?.let { heard = heard.revise(it) }
        }

        override fun onResults(results: Bundle?) {
            if (!current) return
            words(results)?.let { heard = heard.revise(it) }
            nextRound()
        }

        override fun onError(error: Int) {
            if (!current) return
            when (error) {
                // Nothing to transcribe yet, or a round ended under the next one: listening goes on.
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT, SpeechRecognizer.ERROR_CLIENT -> nextRound()
                // The last round hasn't let go yet: cancel it and start the next a moment later.
                SpeechRecognizer.ERROR_RECOGNIZER_BUSY -> {
                    runCatching { recognizer?.cancel() }
                    later.postDelayed({ if (current) nextRound() }, 250)
                }
                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS ->
                    fail("Trek needs the microphone to hear you. Turn it on in Settings › Apps › Trek › Permissions.")
                SpeechRecognizer.ERROR_AUDIO ->
                    fail("The microphone isn't available right now. Another app may be using it.")
                SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT, SpeechRecognizer.ERROR_SERVER ->
                    fail("Speech recognition needs a connection on this phone. Try again in a moment.")
                SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED, SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE -> {
                    val language = Locale.getDefault().displayLanguage.ifEmpty { "your language" }
                    fail("Speech recognition isn't available for $language on this phone.")
                }
                else -> fail("Speech recognition isn't available right now. Try again in a moment.")
            }
        }
    }

    private fun words(b: Bundle?): String? =
        b?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.takeIf { it.isNotBlank() }

    /** A bar for the strip, at most every ~70 ms; older than 64 bars have scrolled off the left. */
    private fun push(level: Float) {
        if (!listening) return
        pendingLevel = maxOf(pendingLevel, level)
        val now = SystemClock.elapsedRealtime()
        if (now - lastLevelAt < 70) return
        lastLevelAt = now
        levels = (levels + pendingLevel).takeLast(64)
        pendingLevel = 0f
    }

    /** Everything stops, and the heard words and bars are cleared. */
    private fun finish() {
        later.removeCallbacksAndMessages(null)
        generation += 1
        recognizer?.let {
            runCatching { it.cancel() }
            runCatching { it.destroy() }
        }
        recognizer = null
        heard = Dictated()
        levels = emptyList()
        pendingLevel = 0f
        restarts = 0
        listening = false
    }

    private fun fail(reason: String) {
        val report = onFailure
        onFailure = null
        finish()
        report?.invoke(reason)
    }
}

/** A dictation the composer uses instead of its own: a picture of it listening. */
val LocalDictation = staticCompositionLocalOf<Dictation?> { null }
