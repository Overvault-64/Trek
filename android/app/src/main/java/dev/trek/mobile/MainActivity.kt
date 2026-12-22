package dev.trek.mobile

import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.text.format.DateFormat
import dev.trek.mobile.model.Clock
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.phone.OpenRouterSignIn
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.integrations.SignInTab
import dev.trek.mobile.ui.theme.TrekTheme

class MainActivity : FragmentActivity() {
    private val model get() = (application as TrekApp).model

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        // Trek's icon, tapped with a sign-in's page over Trek: back to that, not a second Trek over it.
        if (!isTaskRoot && intent.action == Intent.ACTION_MAIN && intent.hasCategory(Intent.CATEGORY_LAUNCHER)) return finish()
        // Other apps' windows can't be drawn over Trek's (tapjacking Pair or Allow).
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) window.setHideOverlayWindows(true)
        // A link opens the confirmation once: not again when the activity is recreated (rotation,
        // a theme change) with the same intent.
        // Nor when Recents reopens a task a link first started: that link was offered then.
        val fromRecents = intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (savedInstanceState == null && !fromRecents) handle(intent)
        setContent {
            TrekTheme(model.looks) {
                TrekRoot(model)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handle(intent)
    }

    override fun onResume() {
        super.onResume()
        SignInTab.over(this)
        Clock.hours24 = DateFormat.is24HourFormat(this)
        model.active(true)
        model.wake()
    }

    override fun onPause() {
        model.active(false)
        super.onPause()
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) AppIcon.apply(this, model.looks.appearance.value.icon)
    }

    /** A `trek://pair` link only opens the confirmation: links don't act. */
    private fun handle(intent: Intent?) {
        val data = intent?.dataString ?: return
        if (OpenRouterSignIn.arrived(data)) return
        PairingLink.parse(data)?.let { model.offer(it) }
    }
}
