package dev.trek.mobile

import android.graphics.BitmapFactory
import android.util.Base64
import dev.trek.mobile.demo.DemoIntegrations
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.IconReply
import dev.trek.mobile.proto.IntegrationIcon
import dev.trek.mobile.proto.ServerMessage
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The icon chosen for a project: how it's asked for, and that what the demo answers is a picture. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class ProjectIconTest {
    @Test fun aProjectsIconIsAskedForByItsId() = assertEquals(
        buildJsonObject { put("type", "icon"); put("id", "7"); put("project_id", "p-atlas") },
        Json.parseToJsonElement(IntegrationIcon(project = "p-atlas").encode("7").toString()),
    )

    @Test fun theDemoAnswersWithAPicture() {
        val demo = DemoIntegrations(0)
        fun ask(id: String) = (demo.answer(IntegrationIcon(project = id)) as ServerMessage.Reply).read<IconReply>()
        for ((id, tinted) in listOf("p-atlas" to true, "p-field" to false)) {
            val icon = ask(id)
            assertEquals(id, tinted, icon.template)
            val png = Base64.decode(icon.png, Base64.DEFAULT)
            assertEquals(id, 96, BitmapFactory.decodeByteArray(png, 0, png.size).width)
        }
        // A project with no icon of its own keeps its letters.
        assertThrows(RequestFailed::class.java) { ask("p-none") }
    }
}
