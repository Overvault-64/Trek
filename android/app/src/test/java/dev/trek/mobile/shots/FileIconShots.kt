package dev.trek.mobile.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.ui.FileBadge
import dev.trek.mobile.ui.FolderIcon
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * A sheet of file icons as Android draws them, Latte and Mocha, to set beside the same SVGs: the
 * check that the conversion to vector drawables kept their drawing. `recordRoborazziDebug` writes
 * build/outputs/roborazzi/file-icons-light.png and -dark.png.
 */
@RunWith(RobolectricTestRunner::class)
@OptIn(ExperimentalRoborazziApi::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class FileIconShots {
    @get:Rule val compose = createComposeRule()

    /** Files by name, then folders: the ones answers name most, and the hardest to convert. */
    private val files = listOf(
        "a.rs", "a.ts", "a.js", "a.json", "a.yaml", "a.md", "a.png", "a.toml", "a.swift", "a.kt", "a.py", "a.go",
        "a.sh", "a.css", "a.html", "a.sql", "a.svg", "package.json", "pnpm-lock.yaml", "vite.config.ts", "CHANGELOG.md",
        "Cargo.toml", "Dockerfile", "migrate", "wally.toml", "humans.txt", "poetry.lock", "a.gotmpl", "justfile", "yarn.lock",
        ".python-version", "a.gleam", "a.ahk", "pesde.toml", "a.RData", ".flutter-plugins",
    )
    private val folders = listOf("x" to false, "x" to true, "src" to false, "src" to true, "public" to false, ".github" to false,
        "tests" to false, "upload" to false, "security" to false, "util" to false, "__fixtures__" to true, "upload" to true)

    private fun sheet(mode: String) {
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        compose.setContent {
            TrekTheme {
                Column(Modifier.background(Trek.colors.window).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    files.chunked(6).forEach { row ->
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) { row.forEach { FileBadge(it, 48.dp) } }
                    }
                    folders.chunked(6).forEach { row ->
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) { row.forEach { (p, open) -> FolderIcon(p, open, 48.dp) } }
                    }
                }
            }
        }
        compose.waitForIdle()
        captureScreenRoboImage("build/outputs/roborazzi/file-icons-$mode.png")
    }

    @Test fun light() = sheet("light")

    @Test fun dark() = sheet("dark")
}
