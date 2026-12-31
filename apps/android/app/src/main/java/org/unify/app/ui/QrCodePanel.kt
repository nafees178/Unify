package org.unify.app.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Bitmap
import android.graphics.Color
import android.widget.Toast
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.unify.app.discovery.UnifyDiscovery
import org.unify.bridge.UnifyCoreBridge

private fun encodeQrBitmap(payload: String, sizePx: Int = 640): Bitmap {
    val hints = mapOf(EncodeHintType.MARGIN to 3)
    val matrix = QRCodeWriter().encode(payload, BarcodeFormat.QR_CODE, sizePx, sizePx, hints)
    val bmp = Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.RGB_565)
    for (x in 0 until sizePx) {
        for (y in 0 until sizePx) {
            bmp.setPixel(x, y, if (matrix[x, y]) Color.BLACK else Color.WHITE)
        }
    }
    return bmp
}

@Composable
fun QrCodePanel() {
    val context = LocalContext.current
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    var endpoint by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var nonce by remember { mutableIntStateOf(0) }

    LaunchedEffect(nonce) {
        error = null
        val (triple, err) = withContext(Dispatchers.IO) {
            try {
                val ip = UnifyDiscovery.detectPrimaryIpv4()
                    ?: return@withContext null to "Connect to Wi-Fi to generate a pairing QR code."
                val payload = UnifyCoreBridge.nativeGetQrBootstrap(ip)
                if (payload.startsWith("error:")) {
                    null to payload.removePrefix("error:")
                } else {
                    val obj = JSONObject(payload)
                    val ep = "${obj.optString("host")}:${obj.optInt("port")}"
                    Pair(encodeQrBitmap(payload), ep) to null
                }
            } catch (e: Throwable) {
                null to (e.message ?: e.javaClass.simpleName)
            }
        }
        bitmap = triple?.first
        endpoint = triple?.second
        error = err
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("Show this QR to another device", style = MaterialTheme.typography.titleMedium)
            val bmp = bitmap
            if (bmp != null) {
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(14.dp))
                        .background(androidx.compose.ui.graphics.Color.White)
                        .padding(10.dp),
                ) {
                    Image(
                        bitmap = bmp.asImageBitmap(),
                        contentDescription = "Unify pairing QR code",
                        modifier = Modifier.size(220.dp),
                    )
                }
                endpoint?.let { ep ->
                    Text("Endpoint: $ep", style = MaterialTheme.typography.labelMedium)
                }
                Text(
                    "Expires in 5 min · Contains no private keys. Confirm the 6-digit code on both devices.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                Text(error ?: "Generating QR…", style = MaterialTheme.typography.bodySmall)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { nonce++ }) { Text("Refresh QR") }
                endpoint?.let { ep ->
                    OutlinedButton(onClick = {
                        val cm = context.getSystemService(ClipboardManager::class.java)
                        cm?.setPrimaryClip(ClipData.newPlainText("Unify endpoint", ep))
                        Toast.makeText(context, "Copied $ep", Toast.LENGTH_SHORT).show()
                    }) { Text("Copy address") }
                }
            }
        }
    }
}
