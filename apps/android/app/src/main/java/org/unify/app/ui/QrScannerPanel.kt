package org.unify.app.ui

import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.LifecycleOwner
import com.google.zxing.BinaryBitmap
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

@Composable
fun QrScannerPanel(onScanned: (String) -> Unit) {
    val context = LocalContext.current
    val owner = context as? LifecycleOwner
    val onResult by rememberUpdatedState(onScanned)
    val previewView = remember {
        PreviewView(context).apply {
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
            scaleType = PreviewView.ScaleType.FIT_CENTER
        }
    }
    var error by remember { mutableStateOf<String?>(null) }

    DisposableEffect(owner, previewView) {
        val closed = AtomicBoolean(false)
        val scanned = AtomicBoolean(false)
        val executor = Executors.newSingleThreadExecutor()
        val main = ContextCompat.getMainExecutor(context)
        val providerFuture = ProcessCameraProvider.getInstance(context)
        val preview = Preview.Builder().build()
        val analysis = ImageAnalysis.Builder()
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
            .build()
        analysis.setAnalyzer(executor) { image ->
            try {
                if (!closed.get() && !scanned.get()) {
                    val text = decodeQr(image)
                    if (text != null && scanned.compareAndSet(false, true)) {
                        main.execute { if (!closed.get()) onResult(text) }
                    }
                }
            } finally { image.close() }
        }
        providerFuture.addListener({
            if (!closed.get()) {
                try {
                    val lifecycle = owner ?: throw IllegalStateException("Camera lifecycle unavailable")
                    val provider = providerFuture.get()
                    val selector = if (provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA))
                        CameraSelector.DEFAULT_BACK_CAMERA else CameraSelector.DEFAULT_FRONT_CAMERA
                    preview.setSurfaceProvider(previewView.surfaceProvider)
                    provider.bindToLifecycle(lifecycle, selector, preview, analysis)
                } catch (e: Exception) {
                    error = "Camera unavailable: ${e.message ?: e.javaClass.simpleName}"
                }
            }
        }, main)
        onDispose {
            closed.set(true)
            analysis.clearAnalyzer()
            if (providerFuture.isDone) runCatching { providerFuture.get().unbind(preview, analysis) }
            executor.shutdown()
        }
    }

    Column {
        AndroidView(factory = { previewView }, modifier = Modifier.fillMaxWidth().height(280.dp))
        Text(error ?: "Point the camera at the Unify pairing QR code.")
    }
}

private fun decodeQr(image: ImageProxy): String? {
    return try {
        val plane = image.planes.first()
        val buffer = plane.buffer.duplicate()
        val start = buffer.position()
        val width = image.width
        val height = image.height
        val luminance = ByteArray(width * height)
        for (y in 0 until height) {
            for (x in 0 until width) {
                luminance[y * width + x] = buffer.get(start + y * plane.rowStride + x * plane.pixelStride)
            }
        }
        val source = PlanarYUVLuminanceSource(luminance, width, height, 0, 0, width, height, false)
        QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source))).text
    } catch (_: Exception) { null }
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
        return QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source))).text
    } finally { bitmap.recycle() }
}
