package dev.trek.mobile.ui

import android.widget.Toast
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.PairingUi
import dev.trek.mobile.ui.theme.Trek

/** The first screen with nothing paired: how to pair, and the two ways to. */
@Composable
fun WelcomeScreen(onScan: () -> Unit, onType: () -> Unit) {
    Scaffold(containerColor = Trek.colors.window) { pad ->
        Column(
            Modifier.fillMaxSize().padding(pad).padding(24.dp).verticalScroll(rememberScrollState()),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Spacer(Modifier.height(48.dp))
            Icon(painterResource(R.drawable.trek_mark), contentDescription = null, tint = androidx.compose.ui.graphics.Color.Unspecified, modifier = Modifier.size(88.dp))
            Spacer(Modifier.height(24.dp))
            Text("Trek on your phone", style = MaterialTheme.typography.headlineMedium, color = Trek.colors.text)
            Spacer(Modifier.height(8.dp))
            Text(
                "Your agents keep running on your computer. Pair this phone to see what needs you, answer it, and keep threads going.",
                style = MaterialTheme.typography.bodyLarge, color = Trek.colors.muted, textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(24.dp))
            Card {
                Text("On your computer", style = MaterialTheme.typography.titleSmall, color = Trek.colors.text)
                Text(
                    "Open Trek, then Settings › Phone & Machines › Show pairing code, and choose Trek on iPhone: the same code pairs this app. Scan it here, with Scan the code, not with the phone's camera app.",
                    style = MaterialTheme.typography.bodyMedium, color = Trek.colors.muted,
                )
            }
            Spacer(Modifier.height(24.dp))
            AccentButton("Scan the code", onScan, Modifier.fillMaxWidth().testTag("scan"))
            Spacer(Modifier.height(10.dp))
            QuietButton("Enter address and code", onType, Modifier.fillMaxWidth().testTag("type-code"))
            Spacer(Modifier.height(48.dp))
        }
    }
}

/** Typed pairing: the address, the code and the short fingerprint, as the computer shows them. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EnterCodeScreen(model: AppModel, onBack: () -> Unit) {
    var address by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var fingerprint by rememberSaveable { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    Scaffold(
        containerColor = Trek.colors.window,
        topBar = {
            TopAppBar(
                title = { Text("Enter address and code") },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = Trek.colors.window),
            )
        },
    ) { pad ->
        Column(
            Modifier.fillMaxSize().padding(pad).imePadding().padding(horizontal = 20.dp).verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(
                "Type what your computer shows beside the QR code.",
                style = MaterialTheme.typography.bodyMedium, color = Trek.colors.muted,
            )
            OutlinedTextField(
                address, { address = it; error = null }, Modifier.fillMaxWidth().testTag("address"),
                label = { Text("Address") }, placeholder = { Text("192.168.1.20:7420") }, singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            )
            OutlinedTextField(
                code, { code = it; error = null }, Modifier.fillMaxWidth().testTag("code"),
                label = { Text("Pairing code") }, placeholder = { Text("K7Q2-9XMV") }, singleLine = true,
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, keyboardType = KeyboardType.Ascii),
            )
            OutlinedTextField(
                fingerprint, { fingerprint = it; error = null }, Modifier.fillMaxWidth().testTag("fingerprint"),
                label = { Text("Fingerprint") }, placeholder = { Text("ABCD-1234-EF56-7890") }, singleLine = true,
                textStyle = Trek.mono,
                supportingText = { Text("Leave it empty only for a computer that doesn't encrypt its connection.") },
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, keyboardType = KeyboardType.Ascii),
            )
            error?.let { Text(it, color = Trek.colors.failed, style = MaterialTheme.typography.bodyMedium) }
            AccentButton("Continue", {
                error = model.offerTyped(address, code, fingerprint)
            }, Modifier.fillMaxWidth().testTag("continue"))
        }
    }
}

/**
 * Over every screen while pairing: "Pair with <name>?" (nothing is sent until the user says so),
 * the "Unencrypted connection" warning for a computer without TLS, progress, and the outcome.
 */
@Composable
fun PairingDialogs(model: AppModel, pairing: PairingUi?, onPaired: () -> Unit) {
    val context = LocalContext.current
    when (pairing) {
        null -> Unit
        is PairingUi.Confirm -> if (pairing.encrypted) {
            AlertDialog(
                onDismissRequest = model::cancelPairing,
                icon = { Icon(Icons.Filled.Lock, null) },
                title = { Text("Pair with ${pairing.link.name ?: "this computer"}?") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(pairing.link.address, style = Trek.mono, color = Trek.colors.text)
                        Text("Check that your computer shows this fingerprint:", color = Trek.colors.muted)
                        Text(
                            pairing.shortFingerprint ?: "",
                            style = Trek.mono.copy(fontWeight = FontWeight.Medium),
                            color = Trek.colors.text,
                            modifier = Modifier.testTag("confirm-fingerprint"),
                        )
                    }
                },
                confirmButton = {
                    val guard = rememberTouchGuard()
                    TextButton(
                        onClick = { if (guard.obscured) Toast.makeText(context, OBSCURED, Toast.LENGTH_LONG).show() else model.pair(pairing) },
                        modifier = Modifier.watchObscured(guard).testTag("confirm-pair"),
                    ) { Text("Pair") }
                },
                dismissButton = { TextButton(onClick = model::cancelPairing) { Text("Cancel") } },
            )
        } else {
            AlertDialog(
                onDismissRequest = model::cancelPairing,
                icon = { Icon(Icons.Filled.LockOpen, null) },
                title = { Text("Unencrypted connection") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(pairing.link.address, style = Trek.mono, color = Trek.colors.text, modifier = Modifier.testTag("plain-address"))
                        Text(
                            "${pairing.link.name ?: "This computer"} doesn't encrypt its connection. Anyone on this network could read your threads " +
                                "and the token this phone gets. Pair only on a network you trust, or update Trek on the computer.",
                        )
                    }
                },
                confirmButton = {
                    val guard = rememberTouchGuard()
                    TextButton(
                        onClick = { if (guard.obscured) Toast.makeText(context, OBSCURED, Toast.LENGTH_LONG).show() else model.pair(pairing) },
                        modifier = Modifier.watchObscured(guard).testTag("pair-plain"),
                    ) {
                        Text("Pair without encryption", color = Trek.colors.failed)
                    }
                },
                dismissButton = { TextButton(onClick = model::cancelPairing) { Text("Cancel") } },
            )
        }
        is PairingUi.Working -> AlertDialog(
            onDismissRequest = {},
            title = { Text("Pairing with ${pairing.name}") },
            text = {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    CircularProgressIndicator(Modifier.size(22.dp), color = Trek.colors.working, strokeWidth = 2.5.dp)
                    Text(pairing.detail)
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = model::cancelPairing) { Text("Cancel") } },
        )
        is PairingUi.Failed -> AlertDialog(
            onDismissRequest = model::dismissPairing,
            title = { Text("Couldn't pair") },
            text = { Text(pairing.text) },
            confirmButton = { TextButton(onClick = model::dismissPairing) { Text("OK") } },
        )
        is PairingUi.Done -> AlertDialog(
            onDismissRequest = { model.dismissPairing(); onPaired() },
            title = { Text("Paired with ${pairing.name}") },
            text = { Text("Its threads show here, and what needs you comes first.") },
            confirmButton = {
                TextButton(onClick = { model.dismissPairing(); onPaired() }, modifier = Modifier.testTag("paired-ok")) { Text("Done") }
            },
        )
        is PairingUi.Replace -> AlertDialog(
            onDismissRequest = model::dismissPairing,
            title = { Text("Replace ${pairing.pairing.name}?") },
            text = {
                Text(
                    "This phone was paired with ${pairing.pairing.name} before, with fingerprint ${pairing.before}. It now answers with " +
                        "${pairing.now}. If you reinstalled Trek there or reset its phone settings, replace it. If not, cancel: " +
                        "something else may be answering in its place.",
                )
            },
            confirmButton = {
                val guard = rememberTouchGuard()
                TextButton(
                    onClick = { if (guard.obscured) Toast.makeText(context, OBSCURED, Toast.LENGTH_LONG).show() else model.replace(pairing) },
                    modifier = Modifier.watchObscured(guard).testTag("replace"),
                ) { Text("Replace") }
            },
            dismissButton = { TextButton(onClick = model::dismissPairing) { Text("Cancel") } },
        )
    }
}

/** Said when a tap on Pair or Allow came through another app's window. */
const val OBSCURED = "Another app is drawn over Trek, so that tap didn't count. Close it and try again."
