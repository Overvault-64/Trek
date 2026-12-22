package dev.trek.mobile

import android.app.Application
import android.os.Build
import android.provider.Settings
import android.text.format.DateFormat
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.IconStore
import dev.trek.mobile.model.DraftStore
import dev.trek.mobile.model.LookStore
import dev.trek.mobile.model.Prefs
import dev.trek.mobile.model.Sharing
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.PhoneStore
import dev.trek.mobile.phone.SealedBox
import dev.trek.mobile.store.KeystoreSealer
import dev.trek.mobile.store.PairingStore
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import okhttp3.OkHttpClient

class TrekApp : Application() {
    lateinit var model: AppModel
        private set

    override fun onCreate() {
        super.onCreate()
        Clock.hours24 = DateFormat.is24HourFormat(this)
        // Copies of what was picked to send: no composer holds one at launch.
        dev.trek.mobile.model.Picking.clearCopies(this)
        val store = PairingStore(File(noBackupFilesDir, "pairings.bin"), KeystoreSealer())
        val http = OkHttpClient()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val phonePrefs = AppPrefs(getSharedPreferences("phone-models", MODE_PRIVATE))
        model = AppModel(
            store = store,
            http = http,
            scope = scope,
            appVersion = BuildConfig.VERSION_NAME,
            deviceName = ::deviceName,
            demoFlag = PrefsDemoFlag(getSharedPreferences("trek", MODE_PRIVATE)),
            icons = IconStore(File(cacheDir, "icons")),
            looks = LookStore(AppPrefs(getSharedPreferences("appearance", MODE_PRIVATE))) { it == DemoHost.ID },
            kept = AppPrefs(getSharedPreferences("trek", MODE_PRIVATE)),
            phone = PhoneModels(
                phonePrefs, SealedBox(File(noBackupFilesDir, "phone-models.bin"), KeystoreSealer("trek-phone-models")), http, scope,
                PhoneStore(File(noBackupFilesDir, "PhoneThreads")),
            ),
            sharing = Sharing(phonePrefs),
            prefs = phonePrefs,
            draftStore = DraftStore(AppPrefs(getSharedPreferences("drafts", MODE_PRIVATE)), scope),
        )
        model.start()
    }

    /** The phone's name as its owner set it ("Sam's Pixel"), else its model. */
    private fun deviceName(): String =
        Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() }
            ?: Build.MODEL
}

/** The demo's on/off, kept in the app's preferences (not a secret: nothing of the user's is in it). */
private class PrefsDemoFlag(private val prefs: android.content.SharedPreferences) : dev.trek.mobile.model.DemoFlag {
    override var on: Boolean
        get() = prefs.getBoolean("demo", false)
        set(value) = prefs.edit().putBoolean("demo", value).apply()
}

/** Settings › Appearance and the last look a computer sent. */
private class AppPrefs(private val prefs: android.content.SharedPreferences) : Prefs {
    override fun string(key: String): String? = prefs.getString(key, null)
    override fun set(key: String, value: String?) = prefs.edit().putString(key, value).apply()
}
