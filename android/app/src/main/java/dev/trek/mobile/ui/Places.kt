package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * The screens pushed by name over the tabs, and where on the iPhone each lives: Bots and Study
 * are pages of Basecamp, Connections a page of Settings. A new screen gets a name here and a
 * line in [PlaceBody]; its own file draws it.
 */
object Places {
    /** The computer's bots (`IntegrationPlace(kind: .bots)`). */
    const val BOTS = "bots"
    /** Study mode (`StudyPlace`). */
    const val STUDY = "study"
    /** The computer's connections (`IntegrationPlace` from Settings). */
    const val CONNECTIONS = "connections"
}

/** Draws a [Screen.Place]. A name nobody draws yet shows its bare screen, so nothing crashes. */
@Composable
fun PlaceBody(model: AppModel, place: Screen.Place, nav: Nav) {
    when (place.route) {
        Places.BOTS -> BotsScreen(model, nav)
        Places.STUDY -> StudyScreen(model, nav)
        Places.CONNECTIONS -> ConnectionsScreen(model, nav)
        else -> PushedScreen(place.route, onBack = nav::pop) {}
    }
}

/** What a place is, in a line, and its symbol (the iPhone's `IntegrationKind` and `StudySessions`). */
enum class PlaceKind(val route: String, val title: String, val icon: Int, val summary: String) {
    Bots(Places.BOTS, "Bots", R.drawable.lucide_bot, "Telegram, MausBot, Manus and Trek's own"),
    Study(Places.STUDY, "Study", R.drawable.lucide_graduation_cap, "Learn, practise, take a quiz or solve a problem, with a tutor"),
    Connections(Places.CONNECTIONS, "Connections", R.drawable.lucide_waypoints, "Google Workspace, Microsoft 365, GitHub and more"),
}

/**
 * The places Basecamp opens on a phone, where the tab bar has no room for more: Bots and Study,
 * side by side (Connections are in Settings). The iPhone's `BasecampPlaceRows`.
 */
@Composable
fun BasecampPlaceRows(onOpen: (String) -> Unit, modifier: Modifier = Modifier) {
    val c = Trek.colors
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        for (p in listOf(PlaceKind.Bots, PlaceKind.Study)) {
            val source = remember { MutableInteractionSource() }
            val shape = RoundedCornerShape(12.dp)
            Row(
                Modifier.weight(1f).height(44.dp).pressable(source, small = true).clip(shape).background(c.surface)
                    .border(0.5.dp, c.border, shape)
                    .clickable(source, indication = null, role = Role.Button) { onOpen(p.route) }
                    .padding(horizontal = 12.dp)
                    .testTag("place-${p.route}"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(painterResource(p.icon), null, tint = c.accent, modifier = Modifier.size(16.dp))
                Text(p.title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text, modifier = Modifier.weight(1f))
                Icon(painterResource(R.drawable.lucide_chevron_right), null, tint = c.muted, modifier = Modifier.size(12.dp))
            }
        }
    }
}
