package dev.trek.mobile.ui.phone

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.phone.ChatGPTAccount
import dev.trek.mobile.phone.ChatGPTAccounts
import dev.trek.mobile.phone.ChatGPTEndpoints
import dev.trek.mobile.phone.ChatGPTState
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.AgentLogo
import dev.trek.mobile.ui.InkButton
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.RowInsets
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.destructive
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.form.placeholder
import dev.trek.mobile.ui.integrations.signInTab
import dev.trek.mobile.ui.pressable
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/**
 * Settings › This phone › ChatGPT: the user's ChatGPT plan in Trek (OpenAI's UI guidelines for plan
 * usage: what the button says, the first-time card, where usage is managed). Sign in, see which
 * account is in use, switch, sign out.
 */
@Composable
fun ChatGPTPage(model: AppModel, nav: Nav) {
    val phone = model.phone ?: return FormPage("ChatGPT", nav::pop) {}
    val accounts = phone.accounts
    val s by accounts.state.collectAsStateWithLifecycle()
    val version by phone.version.collectAsStateWithLifecycle()
    val browser = signInTab(model)
    val read = remember(version, s.active) { s.active?.let { phone.lists.cached(ChatGPTAccounts.list(it.id)).size } ?: 0 }
    DisposableEffect(Unit) { onDispose { accounts.clearNote() } }
    fun signIn(a: ChatGPTAccount?, consent: Boolean = false) = model.later { accounts.signIn(a, browser, consent) }

    FormPage("ChatGPT", nav::pop) {
        chatGPTSection(model, s)
        if (s.signedIn.isNotEmpty()) {
            section(if (s.signedIn.size > 1) "Accounts" else "Account", key = "accounts") {
                for (a in s.signedIn) {
                    val inUse = a.id == s.active?.id
                    row("account-${a.id}") { AccountRow(s.label(a), a.usesPlan, inUse, Modifier.weight(1f)) }
                    if (!a.usesPlan) action("Turn on plan use", enabled = !s.signingIn, key = "consent-${a.id}", tag = "chatgpt-consent") { signIn(a, consent = true) }
                    else if (!inUse) action("Use this account", key = "use-${a.id}", tag = "chatgpt-use") { model.later { accounts.use(a) } }
                    action(
                        if (s.signedIn.size > 1) "Sign out of ${s.label(a)}" else "Sign out", destructive = true, busy = a.id in s.leaving,
                        key = "out-${a.id}", tag = "chatgpt-sign-out",
                    ) { model.later { accounts.signOut(a) } }
                }
            }
            section(key = "plan") {
                val active = s.active
                if (active != null) row("plan") { ChatGPTPlanRow(s.limited, modifier = Modifier.weight(1f)) }
                if (s.readingModels) row("reading") {
                    Text("Reading its models…", style = TrekType.body, color = Trek.colors.muted, modifier = Modifier.weight(1f))
                    Spinner()
                } else if (active != null) action(if (read > 0) "${models(read)} · Check again" else "Read its models", key = "read", tag = "chatgpt-models") {
                    accounts.clearNote()
                    model.later { accounts.readModels(active) }
                }
            }
        }
        if (s.all.isNotEmpty()) section(key = "others") {
            for (a in s.others) raw("other-${a.id}") {
                Swipeable(listOf(SwipeAction("Forget", Trek.colors.destructive) { accounts.forget(a) })) {
                    SignedOutRow("Sign in to ${s.label(a)}", !s.signingIn, { signIn(a) }) { accounts.forget(a) }
                }
            }
            action("Use a different account", enabled = !s.signingIn, key = "another", tag = "chatgpt-another") { signIn(null) }
            val last = s.last
            if (s.signedIn.isEmpty() && last != null) {
                action("Forget ${s.label(last)}", destructive = true, enabled = !s.signingIn, key = "forget", tag = "chatgpt-forget") { accounts.forget(last) }
            }
        }
    }
    ChatGPTWelcome(model)
}

@Composable
private fun AccountRow(name: String, usesPlan: Boolean, inUse: Boolean, modifier: Modifier) {
    val c = Trek.colors
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(Modifier.semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(name, style = TrekType.headline, color = c.label, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(if (!usesPlan) "Signed in. Plan use is off." else if (inUse) "In use" else "Ready", style = TrekType.subheadline, color = c.muted)
            }
            if (inUse) Icon(painterResource(R.drawable.ic_checkmark_circle_fill), null, tint = c.done, modifier = Modifier.size(20.4.dp))
        }
        if (!usesPlan) Text("To run threads on it, let Trek use your ChatGPT plan.", style = TrekType.footnote, color = c.muted)
    }
}

/** A row that signs in again; held, it offers to forget the account. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SignedOutRow(title: String, enabled: Boolean, onSignIn: () -> Unit, onForget: () -> Unit) {
    val c = Trek.colors
    var menu by remember { mutableStateOf(false) }
    Box {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 52.dp)
                .combinedClickable(enabled = enabled, role = Role.Button, onLongClickLabel = "Forget This Account", onLongClick = { menu = true }, onClick = onSignIn)
                .padding(RowInsets),
            verticalAlignment = Alignment.CenterVertically,
        ) { Text(title, style = TrekType.body, color = if (enabled) c.text else c.placeholder) }
        DropdownMenu(menu, { menu = false }, shape = RoundedCornerShape(20.dp), containerColor = c.raised) {
            DropdownMenuItem(
                text = { Text("Forget This Account", style = TrekType.body, color = c.destructive) },
                leadingIcon = { Icon(painterResource(R.drawable.ic_trash), null, tint = c.destructive, modifier = Modifier.size(20.4.dp)) },
                onClick = { menu = false; onForget() },
            )
        }
    }
}

/**
 * What the plan does in Trek, and the button that signs in to it while nothing is: first in
 * Settings › This phone, and on ChatGPT's own page.
 */
internal fun FormScope.chatGPTSection(model: AppModel, s: ChatGPTState) = section(footer = "Your sign-in stays on this ${ThisDevice.NOUN}, encrypted.", key = "chatgpt") {
    row("card", closesAtText = true) {
        val c = Trek.colors
        val browser = signInTab(model)
        Column(Modifier.weight(1f).padding(vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(Modifier.semantics(mergeDescendants = true) { heading() }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                AgentLogo("openai", 30.dp)
                Text("Use your ChatGPT plan", style = TrekType.title3, color = c.label)
            }
            Text(
                "Run threads on this ${ThisDevice.NOUN} with the usage included in your ChatGPT plan or credits. There's no key to copy.",
                style = TrekType.subheadline, color = c.muted,
            )
            if (s.signedIn.isEmpty()) {
                ContinueWithChatGPT(s.signingIn) { model.later { model.phone?.accounts?.signIn(s.last, browser) } }
                s.last?.let { Text("Signs in to ${s.label(it)} again.", style = TrekType.footnote, color = c.muted) }
            }
            s.note?.let { Said(it, R.drawable.ic_exclamationmark_triangle_fill, 13f, TrekType.footnote, c.failed, Modifier.testTag("chatgpt-note"), 0.dp, 6.dp) }
        }
    }
}

/**
 * OpenAI's button for starting the sign-in: its words, its mark, black on light and white on dark,
 * at the proportions of its brand sheet (45 high, a 21dp mark, 12dp corners).
 */
@Composable
private fun ContinueWithChatGPT(busy: Boolean, onClick: () -> Unit) {
    val dark = Trek.colors.dark
    val ink = if (dark) Color.Black else Color.White
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.widthIn(max = 340.dp).fillMaxWidth().heightIn(min = 45.dp).pressable(source).clip(RoundedCornerShape(12.dp))
            .background(if (dark) Color.White else Color.Black)
            .clickable(source, null, !busy, role = Role.Button, onClick = onClick).testTag("continue-with-chatgpt")
            .padding(horizontal = 18.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
    ) {
        if (busy) Spinner(21.dp, ink) else Icon(painterResource(R.drawable.glyph_openai), null, tint = ink, modifier = Modifier.size(21.dp))
        Text("Continue with ChatGPT", style = TrekType.headline, color = ink)
    }
}

/**
 * "Using ChatGPT plan", with where its usage is managed: beside the model menu and the composer of
 * a thread that runs on it. At the limit it says so, and Manage usage is what to do. `compact`:
 * over the composer, smaller, on its own plate only at the limit.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ChatGPTPlanRow(limited: Boolean, modifier: Modifier = Modifier, compact: Boolean = false) {
    val c = Trek.colors
    val context = LocalContext.current
    val style = if (compact) TrekType.footnote else TrekType.subheadline
    val ink = if (limited) c.text else c.muted
    val plate = if (compact && limited) Modifier.clip(RoundedCornerShape(14.dp)).background(c.text.copy(alpha = 0.06f)).padding(10.dp) else Modifier
    // Beside each other, or one over the other where the words are large.
    FlowRow(
        modifier.then(plate).testTag("chatgpt-plan"),
        horizontalArrangement = if (!compact || limited) Arrangement.SpaceBetween else Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            Icon(painterResource(R.drawable.glyph_openai), null, tint = ink, modifier = Modifier.size(15.dp))
            Text(if (limited) "Usage limit reached" else "Using ChatGPT plan", style = style.copy(fontWeight = if (limited) FontWeight.SemiBold else FontWeight.Medium), color = ink)
        }
        Text(
            "Manage usage", style = style.copy(fontWeight = FontWeight.SemiBold), color = if (limited) c.window else c.accent,
            modifier = Modifier.clip(CircleShape).then(if (limited) Modifier.background(c.text) else Modifier)
                .clickable(role = Role.Button) { openUrl(context, ChatGPTEndpoints.USAGE) }
                .padding(horizontal = if (limited) 12.dp else 0.dp, vertical = if (limited) 6.dp else 0.dp),
        )
    }
}

/** Once, after the first sign-in with plan use on. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ChatGPTWelcome(model: AppModel) {
    val accounts = model.phone?.accounts ?: return
    val s by accounts.state.collectAsStateWithLifecycle()
    if (!s.welcoming) return
    val c = Trek.colors
    val context = LocalContext.current
    val sheet = rememberModalBottomSheetState()
    val scope = rememberCoroutineScope()
    ModalBottomSheet(accounts::welcomed, sheetState = sheet, containerColor = c.raised) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(24.dp).testTag("chatgpt-welcome"),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            AgentLogo("openai", 56.dp)
            Text("You're using your ChatGPT plan", style = TrekType.inter(22f, FontWeight.SemiBold), color = c.text, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() })
            Text(
                "ChatGPT threads on this ${ThisDevice.NOUN} use the usage included in your plan or credits. You can see it, and give Trek a limit, in ChatGPT's settings.",
                style = TrekType.body, color = c.muted, textAlign = TextAlign.Center,
            )
            InkButton("Got it", { scope.launch { sheet.hide(); accounts.welcomed() } }, Modifier.fillMaxWidth().padding(top = 8.dp).testTag("chatgpt-got-it"))
            Text(
                "Manage usage", style = TrekType.subheadline, color = c.accent,
                modifier = Modifier.clickable(role = Role.Button) { openUrl(context, ChatGPTEndpoints.USAGE) },
            )
        }
    }
}
