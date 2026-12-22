package dev.trek.mobile.ui

import androidx.compose.runtime.Composable
import dev.trek.mobile.model.AppModel

/** Bots, as on the iPhone. Drawn in full by its own change; for now, its screen and title. */
@Composable
fun BotsScreen(model: AppModel, nav: Nav) {
    PushedScreen("Bots", onBack = nav::pop) {}
}
