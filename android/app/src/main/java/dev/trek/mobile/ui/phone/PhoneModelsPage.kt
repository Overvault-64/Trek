package dev.trek.mobile.ui.phone

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.text.font.FontWeight
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.phone.ChatGPTState
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.phone.PhoneCatalog
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.BarWords
import dev.trek.mobile.ui.place

/**
 * Settings › This phone: the models threads on this phone can use, simplest first. The user's
 * ChatGPT plan, then the services they've set up with a key or a server of their own.
 */
@Composable
fun PhoneModelsPage(model: AppModel, nav: Nav, onDone: (() -> Unit)? = null) {
    val phone = model.phone ?: return FormPage(ThisDevice.NAME, nav::pop, large = true) {}
    val version by phone.version.collectAsStateWithLifecycle()
    val chatGPT by phone.accounts.state.collectAsStateWithLifecycle()
    val ready = remember(version) { PhoneCatalog.providers.filter { phone.keys.has(it.id) } }
    val servers = remember(version) { phone.servers.all().map { it to phone.servers.models(it).size } }

    FormPage(
        ThisDevice.NAME, if (onDone == null) nav::pop else null, large = true,
        trailing = { if (onDone != null) BarWords("Done", FontWeight.Normal, true, Modifier.testTag("setup-done"), onDone) },
    ) {
        if (chatGPT.all.isEmpty()) chatGPTSection(model, chatGPT) else section("Your subscription", key = "plan") {
            source(PhoneAgents.CHATGPT, "ChatGPT", chatGPTWords(chatGPT), chatGPT.active != null, "chatgpt") { nav.push(place(Places.CHATGPT)) }
        }
        section(
            "Other services",
            "Messages go from this ${ThisDevice.NOUN} straight to the service you pick, never through Trek. A provider bills your own account with it.",
            key = "services",
        ) {
            for (p in ready) {
                val n = phone.lists.models(p).size
                source(p.id, p.name, if (n > 0) models(n) else "Key saved", true, "provider-${p.id}") { nav.push(place(Places.PROVIDER, p.id)) }
            }
            for ((s, n) in servers) {
                source(s.logo ?: s.agentKey, s.name, "${if (n > 0) models(n) else "No models yet"} · ${s.place}", n > 0, "server-${s.id}") {
                    nav.push(place(Places.SERVER, s.id))
                }
            }
            if (ready.size < PhoneCatalog.providers.size) {
                addRow(R.drawable.ic_key, 22.dp, "Add a provider", "Claude, GPT, Gemini and more, with an API key", "add-provider") { nav.push(place(Places.PROVIDERS)) }
            }
            addRow(R.drawable.ic_server_rack, 21.6.dp, "Add your own server", "Ollama, LM Studio, llama.cpp or a company address", "add-server") {
                nav.push(place(Places.SERVER))
            }
        }
    }
    ChatGPTWelcome(model)
}

internal fun chatGPTWords(s: ChatGPTState): String {
    val a = s.active ?: return when {
        s.all.any { it.ready } -> "Choose the account to use"
        s.all.any { it.signedIn } -> "Plan use is off"
        else -> "Sign in again to use your plan"
    }
    return if (s.limited) "Usage limit reached" else "Using your plan · ${s.label(a)}"
}

/** Settings › This phone › Add a provider: the ones not set up yet, and what each is for. */
@Composable
fun ProvidersPage(model: AppModel, nav: Nav) {
    val phone = model.phone ?: return FormPage("Add a provider", nav::pop) {}
    val version by phone.version.collectAsStateWithLifecycle()
    val keys = remember(version) { PhoneCatalog.providers.filter { phone.keys.has(it.id) }.map { it.id }.toSet() }
    FormPage("Add a provider", nav::pop) {
        section(
            footer = "An API key is a long code you make on the provider's site and paste here. What you use is billed to your account there. " +
                "OpenRouter and Hugging Face also let you sign in, with no key to copy.",
            key = "providers",
        ) {
            for (p in PhoneCatalog.providers) {
                val set = p.id in keys
                source(p.id, p.name, if (set) "Set up" else p.blurb, set, "provider-${p.id}") { nav.push(place(Places.PROVIDER, p.id)) }
            }
        }
    }
}
