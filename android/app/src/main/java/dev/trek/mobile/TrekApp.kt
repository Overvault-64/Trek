package dev.trek.mobile

import android.app.Application
import android.os.Build
import android.provider.Settings
import dev.trek.mobile.model.AppModel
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
        val store = PairingStore(File(noBackupFilesDir, "pairings.bin"), KeystoreSealer())
        model = AppModel(
            store = store,
            http = OkHttpClient(),
            scope = CoroutineScope(SupervisorJob() + Dispatchers.Default),
            appVersion = BuildConfig.VERSION_NAME,
            deviceName = ::deviceName,
        )
        model.start()
    }

    /** The phone's name as its owner set it ("Sam's Pixel"), else its model. */
    private fun deviceName(): String =
        Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() }
            ?: Build.MODEL
}
