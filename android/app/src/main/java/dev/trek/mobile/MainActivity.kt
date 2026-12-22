package dev.trek.mobile

import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.text.format.DateFormat
import dev.trek.mobile.model.Clock
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.platform.createLifecycleAwareWindowRecomposer
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.phone.OpenRouterSignIn
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.integrations.SignInTab
import dev.trek.mobile.ui.theme.LookPace
import dev.trek.mobile.ui.theme.TrekTheme

class MainActivity : FragmentActivity() {
    private val model get() = (application as TrekApp).model

    /** The user is going Home or to Recents, not to a page Trek opened itself. */
    private var leaving = false
    /** Trek has opened something over itself, and isn't back yet. */
    private var opened = false

    @OptIn(ExperimentalComposeUiApi::class)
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
        setContent(window.decorView.createLifecycleAwareWindowRecomposer(LookPace(this) { model.looks.drawn.value.look.motion }, lifecycle)) {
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
        Clock.hours24 = DateFormat.is24HourFormat(this)
        SignInTab.over(this)
        leaving = false
        opened = false
        model.active(true)
        model.wake()
    }

    override fun onPause() {
        model.active(false)
        super.onPause()
    }

    /** Every page this activity opens comes through here: a link, the share sheet, a picker, a sign-in. */
    @Deprecated("Deprecated in Java")
    @Suppress("DEPRECATION")
    override fun startActivityForResult(intent: Intent, requestCode: Int, options: Bundle?) {
        opened = true
        super.startActivityForResult(intent, requestCode, options)
    }

    // Android calls this for Trek's own pages too.
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        leaving = !opened && !SignInTab.isOpen
    }

    override fun onStop() {
        super.onStop()
        // Out of sight, and not under a permission's question.
        if (leaving && !isChangingConfigurations) AppIcon.apply(this, model.looks.appearance.value.icon)
    }

    /** A `trek://pair` link only opens the confirmation: links don't act. */
    private fun handle(intent: Intent?) {
        val data = intent?.dataString ?: return
        if (OpenRouterSignIn.arrived(data)) return
        PairingLink.parse(data)?.let { model.offer(it) }
    }
}
