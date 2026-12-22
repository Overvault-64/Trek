package dev.trek.mobile

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import dev.trek.mobile.model.AppIconChoice

/**
 * The app's icon on the Home screen: the one of the manifest's three aliases that's on. It's
 * changed as the user leaves for Home or Recents ([MainActivity]): turning off the alias an app was
 * opened by makes Android remove its task, with whatever is open in it.
 */
object AppIcon {
    private fun name(context: Context, choice: AppIconChoice) = ComponentName(context.packageName, "dev.trek.mobile.${choice.alias}")

    /** Puts [choice] on the Home screen, if it isn't there already. */
    fun apply(context: Context, choice: AppIconChoice) {
        val pm = context.packageManager
        fun set(c: AppIconChoice, on: Boolean) {
            val now = pm.getComponentEnabledSetting(name(context, c))
            val isOn = if (now == PackageManager.COMPONENT_ENABLED_STATE_DEFAULT) c == AppIconChoice.NIGHT else now == PackageManager.COMPONENT_ENABLED_STATE_ENABLED
            if (isOn != on) pm.setComponentEnabledSetting(
                name(context, c),
                if (on) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
                PackageManager.DONT_KILL_APP,
            )
        }
        // The new one first: there's never none.
        set(choice, true)
        AppIconChoice.entries.filter { it != choice }.forEach { set(it, false) }
    }
}
