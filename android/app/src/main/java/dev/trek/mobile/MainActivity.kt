package dev.trek.mobile

import android.content.Intent
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme

class MainActivity : FragmentActivity() {
    private val model get() = (application as TrekApp).model

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        handle(intent)
        setContent {
            TrekTheme {
                TrekRoot(model)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    override fun onResume() {
        super.onResume()
        model.wake()
    }

    /** A `trek://pair` link only opens the confirmation: links don't act. */
    private fun handle(intent: Intent?) {
        val data = intent?.dataString ?: return
        PairingLink.parse(data)?.let { model.offer(it) }
    }
}
