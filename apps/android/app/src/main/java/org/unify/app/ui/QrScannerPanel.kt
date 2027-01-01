package org.unify.app.ui

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.Settings
import android.view.HapticFeedbackConstants
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.Camera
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
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

private val QR_HINTS = mapOf(
    DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
    DecodeHintType.TRY_HARDER to true,
)

/**
 * Dedicated CameraX + ZXing QR Scanner with:
 * - Automatic runtime `CAMERA` permission prompt & resume-from-Settings detection
 * - Rotation-aware YUV luminance conversion + `HybridBinarizer`/`GlobalHistogramBinarizer`/inverted fallback
 * - Clear live status feedback ("Starting camera", "Looking for QR code", "QR code detected!", errors)
 * - Torch toggle, haptic confirmation, and gallery/image QR fallback
 */
@Composable
fun QrScannerPanel(
    paused: Boolean = false,
    statusOverride: String? = null,
    onScanned: (String) -> Unit,
) {
    val context = LocalContext.current
    val view = LocalView.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val onResult by rememberUpdatedState(onScanned)

    var hasPermission by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    var permissionDeniedOnce by remember { mutableStateOf(false) }
    var scannerStatus by remember { mutableStateOf("Starting camera…") }
    var frameCounter by remember { mutableIntStateOf(0) }
    var cameraError by remember { mutableStateOf<String?>(null) }
    var torchOn by remember { mutableStateOf(false) }
    var cameraRef by remember { mutableStateOf<Camera?>(null) }
    var hasFlash by remember { mutableStateOf(false) }
    var resumeToken by remember { mutableIntStateOf(0) }

    val permissionLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        hasPermission = granted
        if (!granted) {
            permissionDeniedOnce = true
            scannerStatus = "Camera permission is required to scan QR codes."
        } else {
            cameraError = null
            scannerStatus = "Starting camera…"
            resumeToken++
        }
    }

    val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            try {
                val decoded = decodeQrImage(context, uri)
                scannerStatus = "QR code detected from image!"
                view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                onResult(decoded)
            } catch (e: Throwable) {
                cameraError = "No valid Unify QR code found in image (${e.message ?: "decode failed"})."
            }
        }
    }

    // Re-check permission whenever the user returns from Android App Settings.
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                val grantedNow = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                if (grantedNow && !hasPermission) {
                    hasPermission = true
                    cameraError = null
                    resumeToken++
                }
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    // Request camera permission automatically when entering the scanner.
    LaunchedEffect(Unit) {
        if (!hasPermission) {
            permissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    if (!hasPermission) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(MaterialTheme.colorScheme.surface)
                .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(16.dp))
                .padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("Camera permission needed", style = MaterialTheme.typography.titleMedium)
            Text(
                "Allow camera access to scan another device's Unify pairing QR code. Camera access is never required for nearby discovery or manual address pairing.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { permissionLauncher.launch(Manifest.permission.CAMERA) }) {
                    Text(if (permissionDeniedOnce) "Try again" else "Allow camera")
                }
                OutlinedButton(onClick = {
                    runCatching {
                        context.startActivity(
                            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                                data = Uri.fromParts("package", context.packageName, null)
                            },
                        )
                    }
                }) { Text("Open Settings") }
            }
            OutlinedButton(
                onClick = { imagePicker.launch(arrayOf("image/*")) },
                modifier = Modifier.fillMaxWidth(),
            ) { Text("Choose QR image instead") }
            cameraError?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
        }
        return
    }

    val previewView = remember {
        PreviewView(context).apply {
            implementationMode = PreviewView.ImplementationMode.PERFORMANCE
            scaleType = PreviewView.ScaleType.FILL_CENTER
        }
    }

    val pausedFlag = remember { AtomicBoolean(paused) }
    val scannedFlag = remember { AtomicBoolean(false) }
    pausedFlag.set(paused)
    LaunchedEffect(paused) {
        if (paused) {
            scannerStatus = "Paused while connecting…"
        } else {
            scannedFlag.set(false)
            scannerStatus = "Looking for QR code…"
        }
    }

    DisposableEffect(lifecycleOwner, previewView, hasPermission, resumeToken) {
        val closed = AtomicBoolean(false)
        val executor = Executors.newSingleThreadExecutor()
        val main = ContextCompat.getMainExecutor(context)
        val providerFuture = ProcessCameraProvider.getInstance(context)
        val preview = Preview.Builder().build()
        val analysis = ImageAnalysis.Builder()
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
            .build()
        var lastAnalyzeMs = 0L

        analysis.setAnalyzer(executor) { image ->
            try {
                if (closed.get() || pausedFlag.get() || scannedFlag.get()) return@setAnalyzer
                val now = System.currentTimeMillis()
                if (now - lastAnalyzeMs < 140L) return@setAnalyzer
                lastAnalyzeMs = now
                val decoded = decodeQr(image)
                if (decoded != null && scannedFlag.compareAndSet(false, true)) {
                    main.execute {
                        if (!closed.get()) {
                            scannerStatus = "QR code detected!"
                            view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                            onResult(decoded)
                        }
                    }
                } else {
                    main.execute {
                        if (!closed.get() && !pausedFlag.get() && !scannedFlag.get()) {
                            frameCounter++
                        }
                    }
                }
            } finally {
                image.close()
            }
        }

        providerFuture.addListener({
            if (closed.get()) return@addListener
            try {
                val provider = providerFuture.get()
                provider.unbindAll()
                val selector = if (provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
                    CameraSelector.DEFAULT_BACK_CAMERA
                } else {
                    CameraSelector.DEFAULT_FRONT_CAMERA
                }
                preview.setSurfaceProvider(previewView.surfaceProvider)
                val cam = provider.bindToLifecycle(lifecycleOwner, selector, preview, analysis)
                cameraRef = cam
                hasFlash = cam.cameraInfo.hasFlashUnit()
                cameraError = null
                scannerStatus = if (pausedFlag.get()) "Paused while connecting…" else "Looking for QR code…"
            } catch (e: Exception) {
                cameraError = "Camera unavailable: ${e.message ?: e.javaClass.simpleName}"
                scannerStatus = "Camera failed to start"
            }
        }, main)

        onDispose {
            closed.set(true)
            analysis.clearAnalyzer()
            cameraRef = null
            if (providerFuture.isDone) runCatching { providerFuture.get().unbind(preview, analysis) }
            executor.shutdown()
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(300.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(Color.Black),
            contentAlignment = Alignment.Center,
        ) {
            AndroidView(factory = { previewView }, modifier = Modifier.fillMaxSize())
            // Crisp viewfinder reticle so user can align monitor QR clearly
            Box(
                modifier = Modifier
                    .size(200.dp)
                    .border(
                        width = 2.dp,
                        color = if (paused) Color(0xFF72D6AD) else Color(0xCCA5A6FA),
                        shape = RoundedCornerShape(18.dp),
                    ),
            )
            // Bottom translucent status pill
            val activeLabel = statusOverride ?: cameraError ?: when {
                paused -> "QR detected — connecting…"
                frameCounter > 0 -> "Looking for QR code… (scanning)"
                else -> scannerStatus
            }
            Text(
                activeLabel,
                color = Color.White,
                style = MaterialTheme.typography.labelMedium,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(12.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(Color(0xBB101318))
                    .padding(horizontal = 14.dp, vertical = 6.dp),
            )
        }
        Text(
            "Point your camera at another device's Unify QR code. Keep the code flat inside the square.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (hasFlash) {
                OutlinedButton(onClick = {
                    torchOn = !torchOn
                    cameraRef?.cameraControl?.enableTorch(torchOn)
                }) { Text(if (torchOn) "Flash off" else "Flash on") }
            }
            OutlinedButton(onClick = { imagePicker.launch(arrayOf("image/*")) }) {
                Text("Choose QR image")
            }
        }
        cameraError?.let {
            Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }
    }
}

private fun decodeQr(image: ImageProxy): String? {
    val plane = image.planes.firstOrNull() ?: return null
    val buffer = plane.buffer.duplicate()
    val start = buffer.position()
    val w = image.width
    val h = image.height
    val rowStride = plane.rowStride
    val pixelStride = plane.pixelStride
    val raw = ByteArray(w * h)
    for (y in 0 until h) {
        val rowOff = start + y * rowStride
        val dstOff = y * w
        if (pixelStride == 1 && rowOff + w <= buffer.limit()) {
            buffer.position(rowOff)
            buffer.get(raw, dstOff, w)
        } else {
            for (x in 0 until w) {
                val idx = rowOff + x * pixelStride
                if (idx < buffer.limit()) raw[dstOff + x] = buffer.get(idx)
            }
        }
    }
    // Rotate luminance buffer to match sensor orientation so portrait/landscape scans both decode cleanly.
    val rotation = image.imageInfo.rotationDegrees
    val (luminance, width, height) = rotateLuminance(raw, w, h, rotation)
    val reader = MultiFormatReader().apply { setHints(QR_HINTS) }

    val source = PlanarYUVLuminanceSource(luminance, width, height, 0, 0, width, height, false)
    // Try HybridBinarizer → GlobalHistogramBinarizer (better on backlit monitors) → Inverted.
    return runCatching { reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text }.getOrNull()
        ?: runCatching { reader.decodeWithState(BinaryBitmap(GlobalHistogramBinarizer(source))).text }.getOrNull()
        ?: runCatching { reader.decodeWithState(BinaryBitmap(HybridBinarizer(source.invert()))).text }.getOrNull()
}

private fun rotateLuminance(src: ByteArray, w: Int, h: Int, rotationDegrees: Int): Triple<ByteArray, Int, Int> {
    return when ((rotationDegrees % 360 + 360) % 360) {
        90 -> {
            val out = ByteArray(w * h)
            for (y in 0 until h) for (x in 0 until w) out[x * h + (h - 1 - y)] = src[y * w + x]
            Triple(out, h, w)
        }
        180 -> {
            val out = ByteArray(w * h)
            for (i in src.indices) out[src.size - 1 - i] = src[i]
            Triple(out, w, h)
        }
        270 -> {
            val out = ByteArray(w * h)
            for (y in 0 until h) for (x in 0 until w) out[(w - 1 - x) * h + y] = src[y * w + x]
            Triple(out, h, w)
        }
        else -> Triple(src, w, h)
    }
}

/** Decode a user-selected QR image locally when a camera cannot focus or is unavailable. */
fun decodeQrImage(context: Context, uri: Uri): String {
    val resolver = context.contentResolver
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
    require(bounds.outWidth > 0 && bounds.outHeight > 0) { "Invalid image" }
    val options = BitmapFactory.Options().apply {
        while (maxOf(bounds.outWidth, bounds.outHeight) / inSampleSize.coerceAtLeast(1) > 2048) {
            inSampleSize = inSampleSize.coerceAtLeast(1) * 2
        }
    }
    val bitmap = resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
        ?: throw IllegalArgumentException("Unable to open QR image")
    try {
        val pixels = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        val source = RGBLuminanceSource(bitmap.width, bitmap.height, pixels)
        val reader = MultiFormatReader().apply { setHints(QR_HINTS) }
        return runCatching { reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text }.getOrNull()
            ?: runCatching { reader.decodeWithState(BinaryBitmap(GlobalHistogramBinarizer(source))).text }.getOrNull()
            ?: reader.decodeWithState(BinaryBitmap(HybridBinarizer(source.invert()))).text
    } finally {
        bitmap.recycle()
    }
}
