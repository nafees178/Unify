package org.unify.app.ui

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.dp
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.unify.bridge.UnifyCoreBridge
import java.net.Inet4Address
import java.net.NetworkInterface

private fun detectLocalIpv4(): String? {
    return try {
        NetworkInterface.getNetworkInterfaces()?.toList()?.flatMap { iface ->
            if (!iface.isUp || iface.isLoopback) emptyList()
            else iface.inetAddresses.toList()
        }?.firstOrNull { addr ->
            addr is Inet4Address && !addr.isLoopbackAddress && !addr.isAnyLocalAddress
        }?.hostAddress
    } catch (_: Throwable) {
        null
    }
}

private fun encodeQrBitmap(payload: String, sizePx: Int = 512): Bitmap {
    val matrix = QRCodeWriter().encode(payload, BarcodeFormat.QR_CODE, sizePx, sizePx)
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
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var nonce by remember { mutableStateOf(0) }

    LaunchedEffect(nonce) {
        error = null
        val (bmp, err) = withContext(Dispatchers.IO) {
            try {
                val ip = detectLocalIpv4()
                    ?: return@withContext null to "Connect to Wi-Fi to generate a pairing QR code."
                val payload = UnifyCoreBridge.nativeGetQrBootstrap(ip)
                if (payload.startsWith("error:")) {
                    null to payload.removePrefix("error:")
                } else {
                    encodeQrBitmap(payload) to null
                }
            } catch (e: Throwable) {
                null to (e.message ?: e.javaClass.simpleName)
            }
        }
        bitmap = bmp
        error = err
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Pair with QR Code", style = MaterialTheme.typography.titleSmall)
            val bmp = bitmap
            if (bmp != null) {
                Image(
                    bitmap = bmp.asImageBitmap(),
                    contentDescription = "Unify pairing QR code",
                    modifier = Modifier.size(180.dp),
                )
                Text(
                    "Expires in 5 min · Contains no private keys. Confirm the 6-digit code on both devices.",
                    style = MaterialTheme.typography.bodySmall,
                )
            } else {
                Text(error ?: "Generating QR…", style = MaterialTheme.typography.bodySmall)
            }
            OutlinedButton(onClick = { nonce++ }) {
                Text("Refresh QR")
            }
        }
    }
}
