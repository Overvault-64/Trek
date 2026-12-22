package dev.trek.mobile.ui

import androidx.compose.runtime.Composable
import dev.trek.mobile.model.AppModel

/** Connections, as on the iPhone. Drawn in full by its own change; for now, its screen and title. */
@Composable
fun ConnectionsScreen(model: AppModel, nav: Nav) {
    PushedScreen("Connections", onBack = nav::pop) {}
}
