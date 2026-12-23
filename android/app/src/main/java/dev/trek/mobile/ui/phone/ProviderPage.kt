package dev.trek.mobile.ui.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.LoopbackSignIn
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.phone.HuggingFace
import dev.trek.mobile.phone.OpenRouterSignIn
import dev.trek.mobile.phone.PhoneCatalog
import dev.trek.mobile.phone.PhoneKeyCheck
import dev.trek.mobile.phone.PhoneKeys
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.PhoneProviderError
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.AgentLogo
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.webLink
import dev.trek.mobile.ui.integrations.signInTab
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.net.URI

/** One provider's key: paste it (or sign in, for OpenRouter and Hugging Face), see that it works, remove it. */
@Composable
fun ProviderPage(model: AppModel, nav: Nav, id: String) {
    val phone = model.phone
    val p = PhoneCatalog.provider(id)
    if (phone == null || p == null) return FormPage(p?.name ?: "Provider", nav::pop) {}
    val version by phone.version.collectAsStateWithLifecycle()
    val saved = remember(version) { phone.keys.has(id) }
    val isHub = id == HuggingFace.ID
    /** Whose Hugging Face sign-in is in use; null with a pasted token. */
    val account = remember(version) { if (isHub) phone.huggingFace.account?.name else null }
    val listed = remember(version) { phone.lists.models(p).size }
    val signsIn = isHub || id == "openrouter"
    /** What the provider calls what's pasted. */
    val noun = if (isHub) "token" else "key"
    // The key lives in memory only while it's typed: never in the page's saved state.
    var typed by remember { mutableStateOf("") }
    var check by remember { mutableStateOf<PhoneKeyCheck?>(null) }
    var checking by remember { mutableStateOf(false) }
    var saveFailed by remember { mutableStateOf(false) }
    var removeFailed by remember { mutableStateOf(false) }
    var notWhole by remember { mutableStateOf(false) }
    val signIns by phone.signIns.collectAsStateWithLifecycle()
    val signingIn = signIns[id]?.busy == true
    val signInError = signIns[id]?.trouble
    // Said once: another visit to the page starts clean. A page drawn anew while the browser was open still hears.
    DisposableEffect(id) { onDispose { if (phone.signIns.value[id]?.busy == false) phone.signIn(id, null) } }
    val browser = signInTab(model)
    val focus = LocalFocusManager.current

    fun runCheck() {
        if (checking) return
        checking = true
        model.later {
            try {
                val found = phone.check(p)
                // The answer counts only while there's still a key it can be about.
                if (phone.keys.has(id)) check = found
            } finally {
                checking = false
            }
        }
    }
    fun save() {
        if (typed.isBlank()) return
        notWhole = !PhoneKeys.sendable(typed.trim())
        saveFailed = !notWhole && !phone.keys.save(typed.trim(), id)
        if (notWhole || saveFailed) return
        typed = ""
        check = null
        focus.clearFocus()
        runCheck()
    }
    fun signIn() {
        if (phone.signIns.value[id]?.busy == true) return
        phone.signIn(id, PhoneModels.SignIn(true))
        model.later {
            var trouble: String? = null
            try {
                if (isHub) {
                    val attempt = HuggingFace.Attempt()
                    // Closed by the user: nothing to say.
                    val callback = LoopbackSignIn.run(browser, HuggingFace.CALLBACK_PATH, attempt.state) { attempt.url(it) } ?: return@later
                    phone.huggingFace.finish(attempt, callback)
                } else {
                    val key = OpenRouterSignIn.run(browser, phone.http) ?: return@later
                    if (!phone.keys.save(key, id)) throw PhoneProviderError("This phone didn't keep the key. Try again.")
                }
                runCheck()
            } catch (e: PhoneProviderError) {
                trouble = e.message
            } catch (e: RequestFailed) {
                trouble = e.message
            } finally {
                phone.signIn(id, trouble?.let { PhoneModels.SignIn(false, it) })
            }
        }
    }

    FormPage(p.name, nav::pop) {
        section(key = "about") {
            row("about") {
                AgentLogo(p.id, 40.dp)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(p.name, style = TrekType.title3, color = Trek.colors.label)
                    Text(p.blurb, style = TrekType.subheadline, color = Trek.colors.muted)
                }
            }
        }
        if (saved) section(
            footer = "Kept on this ${ThisDevice.NOUN} only: not synced, not in backups, never sent to a paired computer or to Trek.", key = "saved",
        ) {
            val line = if (account != null) "Signed in as $account" + (if (listed > 0) " · ${models(listed)}" else "")
            else noun.replaceFirstChar { it.uppercase() } + " saved" + (if (listed > 0) " · ${models(listed)} in the model menu" else "")
            said(line, if (account == null) R.drawable.ic_key_fill else R.drawable.ic_person_crop_circle_badge_checkmark, 17.3f, TrekType.body, "saved") { Trek.colors.text }
            check?.let { checked(it) }
            action(if (account == null) "Check the $noun and its models" else "Check its models", busy = checking, key = "check", tag = "check-key") { runCheck() }
            if (isHub) webLink("See your usage", HuggingFace.USAGE, key = "usage")
            action(if (account == null) "Remove $noun" else "Sign out", destructive = true, key = "remove", tag = "remove-key") {
                removeFailed = !(if (isHub) phone.huggingFace.signOut() else phone.keys.remove(id))
                if (!removeFailed) {
                    phone.lists.forget(id)
                    check = null
                }
            }
            if (removeFailed) trouble("This phone kept the $noun. Try again.", "remove-failed")
        } else {
            if (signsIn) section(
                footer = if (isHub) "Approve Trek on Hugging Face's page. Models run on your account's included credits, then at Hugging Face's prices. Nothing to copy."
                else "Approve Trek in OpenRouter's page and it hands this ${ThisDevice.NOUN} a key on your account, paid from your OpenRouter credits. Nothing to copy.",
                key = "sign-in",
            ) {
                action("Sign in with ${p.name}", busy = signingIn, key = "sign-in", tag = "$id-sign-in", icon = R.drawable.ic_person_crop_circle_badge_checkmark) { signIn() }
                signInError?.let { trouble(it, "sign-in-error") }
            }
            section(
                if (signsIn) "Or paste a $noun" else "API key",
                "Kept on this ${ThisDevice.NOUN} only, encrypted: not synced, not backed up. Never sent to a paired computer or to Trek.", key = "key",
            ) {
                row("api-key") { FormField(p.keyPrompt, typed, { typed = it }, Modifier.weight(1f), secret = true, tag = "api-key", onDone = ::save) }
                action("Save $noun", enabled = typed.isNotBlank(), key = "save", tag = "save-key") { save() }
                if (notWhole) trouble(PhoneKeys.notWhole(noun), "not-whole")
                if (saveFailed) trouble("This phone didn't keep the $noun. Try again.", "save-failed")
                webLink("Get a $noun at ${runCatching { URI(p.keysPage).host }.getOrNull() ?: p.keysPage}", p.keysPage, key = "get")
            }
        }
    }
}

/** What went wrong, small and in red. */
internal fun RowsScope.trouble(words: String, tag: String) =
    said(words, R.drawable.ic_exclamationmark_triangle_fill, 13f, TrekType.footnote, tag) { Trek.colors.failed }

private fun RowsScope.checked(check: PhoneKeyCheck) = when (check) {
    is PhoneKeyCheck.Works -> said("It works" + if (check.models > 0) ": ${models(check.models)}" else "", R.drawable.ic_checkmark_circle_fill, 17f, TrekType.body, "checked") { Trek.colors.done }
    is PhoneKeyCheck.Refused -> said(check.why, R.drawable.ic_xmark_octagon_fill, 17f, TrekType.body, "checked") { Trek.colors.failed }
    is PhoneKeyCheck.Unchecked -> said(check.why, R.drawable.ic_wifi_exclamationmark, 17f, TrekType.body, "checked") { Trek.colors.muted }
}
