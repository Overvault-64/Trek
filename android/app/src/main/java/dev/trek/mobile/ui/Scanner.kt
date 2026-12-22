package dev.trek.mobile.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.ui.theme.Trek
import java.util.concurrent.Executors

/** What a scanned code says: a pairing link, the web remote's code, or something else. */
sealed interface Scanned {
    data class Link(val link: PairingLink) : Scanned
    data class NotForThisApp(val text: String) : Scanned

    companion object {
        fun read(text: String): Scanned {
            PairingLink.parse(text)?.let { return Link(it) }
            if (text.startsWith("https://trekdesktop.com/remote/")) {
                return NotForThisApp("That's the code for a phone's browser. On your computer choose Trek on iPhone instead: the same code pairs this app.")
            }
            if (text.startsWith("trek:")) return NotForThisApp("That link is incomplete or damaged. Show the pairing code again.")
            return NotForThisApp("That isn't a Trek pairing code.")
        }
    }
}

/** The camera, reading QR codes until one is a pairing link. A scan only opens the confirmation. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ScanScreen(onLink: (PairingLink) -> Unit, onBack: () -> Unit, onType: () -> Unit) {
    val context = LocalContext.current
    var allowed by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    var asked by remember { mutableStateOf(false) }
    var hint by remember { mutableStateOf<String?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it; asked = true }
    LaunchedEffect(Unit) { if (!allowed) ask.launch(Manifest.permission.CAMERA) }

    Scaffold(
        containerColor = Color.Black,
        topBar = {
            TopAppBar(
                title = { Text("Scan the code") },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = Color.Black, titleContentColor = Color.White, navigationIconContentColor = Color.White),
            )
        },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad)) {
            if (allowed) {
                CameraPreview(
                    onText = { text ->
                        when (val s = Scanned.read(text)) {
                            is Scanned.Link -> { onLink(s.link); true }
                            is Scanned.NotForThisApp -> { hint = s.text; false }
                        }
                    },
                    onNoCamera = { hint = "This phone's camera isn't available. Enter the address and code instead." },
                )
                Box(Modifier.align(Alignment.Center).size(240.dp).border(2.dp, Color.White.copy(alpha = 0.8f), RoundedCornerShape(20.dp)))
            }
            Column(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(Color.Black.copy(alpha = 0.6f)).padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                val words = when {
                    !allowed && asked -> "Trek needs the camera to read the code. Allow it in Settings, or enter the address and code."
                    !allowed -> "Allow the camera to scan."
                    else -> hint ?: "Point the camera at the QR code in Trek's Settings › Phone & Machines."
                }
                Text(words, color = Color.White, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
                QuietButton("Enter address and code", onType, color = Color.White)
            }
        }
    }
}

/**
 * CameraX preview with ZXing reading each frame's luminance. `onText` returns true to stop. The
 * camera is let go when the screen goes, and never taken once it has: Back or "Enter address and
 * code" mid-start mustn't leave it on. A phone without a back camera uses its front one.
 */
@Composable
private fun CameraPreview(onText: (String) -> Boolean, onNoCamera: () -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val executor = remember { Executors.newSingleThreadExecutor() }
    val reader = remember {
        MultiFormatReader().apply { setHints(mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.TRY_HARDER to true)) }
    }
    // Touched on the main thread only.
    val camera = remember { CameraHold() }
    DisposableEffect(Unit) {
        onDispose {
            camera.gone = true
            camera.provider?.unbindAll()
            executor.shutdown()
        }
    }
    AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            val view = PreviewView(ctx)
            val future = ProcessCameraProvider.getInstance(ctx)
            future.addListener({
                if (camera.gone) return@addListener
                val provider = runCatching { future.get() }.getOrNull() ?: return@addListener onNoCamera()
                camera.provider = provider
                val selector = listOf(CameraSelector.DEFAULT_BACK_CAMERA, CameraSelector.DEFAULT_FRONT_CAMERA)
                    .firstOrNull { runCatching { provider.hasCamera(it) }.getOrDefault(false) }
                    ?: return@addListener onNoCamera()
                val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                val analysis = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
                analysis.setAnalyzer(executor) { image ->
                    val text = decode(reader, image)
                    image.close()
                    if (text != null && !camera.done) {
                        ContextCompat.getMainExecutor(context).execute {
                            if (!camera.done && !camera.gone && onText(text)) {
                                camera.done = true
                                provider.unbindAll()
                            }
                        }
                    }
                }
                provider.unbindAll()
                runCatching { provider.bindToLifecycle(owner, selector, preview, analysis) }.onFailure { onNoCamera() }
            }, ContextCompat.getMainExecutor(ctx))
            view
        },
    )
}

private class CameraHold {
    var provider: ProcessCameraProvider? = null
    var gone = false
    var done = false
}

private fun decode(reader: MultiFormatReader, image: ImageProxy): String? {
    val plane = image.planes.firstOrNull() ?: return null
    val buffer = plane.buffer
    val bytes = ByteArray(buffer.remaining()).also { buffer.get(it) }
    val source = PlanarYUVLuminanceSource(bytes, plane.rowStride, image.height, 0, 0, image.width, image.height, false)
    return try {
        reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text
    } catch (_: Exception) {
        null
    } finally {
        reader.reset()
    }
}
