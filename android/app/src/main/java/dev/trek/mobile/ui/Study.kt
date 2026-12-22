package dev.trek.mobile.ui

import androidx.compose.runtime.Composable
import dev.trek.mobile.model.AppModel

/** Study, as on the iPhone. Drawn in full by its own change; for now, its screen and title. */
@Composable
fun StudyScreen(model: AppModel, nav: Nav) {
    PushedScreen("Study", onBack = nav::pop) {}
}
