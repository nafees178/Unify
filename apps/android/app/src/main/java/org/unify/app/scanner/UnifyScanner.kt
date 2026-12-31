package org.unify.app.scanner

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PointF
import android.graphics.pdf.PdfDocument
import android.net.Uri
import java.io.File
import java.io.FileOutputStream
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/**
 * Local offline document scanner (M19) with:
 *   - Sobel-gradient edge scoring + 4-corner document quad detection
 *     (OpenCV algorithmic approach without ~35 MB native `.so` bloat or proprietary Play Services).
 *   - Projective 4-point perspective warp via Android `Matrix.setPolyToPoly`.
 *   - High-contrast document enhancement filter.
 *   - Multi-page local PDF export via `android.graphics.pdf.PdfDocument`.
 */
object UnifyScanner {
    data class DocumentQuad(
        val topLeft: PointF,
        val topRight: PointF,
        val bottomRight: PointF,
        val bottomLeft: PointF,
    )

    /**
     * Detects the dominant bright rectangular document boundary inside `source`
     * using downsampled grayscale + Sobel edge magnitude projection.
     * Falls back safely to an inset full-frame quad if edges are low-contrast.
     */
    fun detectDocumentQuad(source: Bitmap): DocumentQuad {
        val maxSide = 200
        val scale = min(1f, maxSide.toFloat() / max(source.width, source.height).coerceAtLeast(1))
        val w = (source.width * scale).toInt().coerceAtLeast(16)
        val h = (source.height * scale).toInt().coerceAtLeast(16)
        val small = Bitmap.createScaledBitmap(source, w, h, true)
        try {
            val pixels = IntArray(w * h)
            small.getPixels(pixels, 0, w, 0, 0, w, h)
            val luma = FloatArray(w * h)
            for (i in pixels.indices) {
                val p = pixels[i]
                luma[i] = 0.299f * Color.red(p) + 0.587f * Color.green(p) + 0.114f * Color.blue(p)
            }
            // Compute Sobel edge magnitude and collect strong border points per quadrant.
            val invScale = 1f / scale
            val marginX = w / 20
            val marginY = h / 20
            val edges = ArrayList<Pair<Int, Int>>()
            var sumMag = 0f
            val mags = FloatArray(w * h)
            for (y in 1 until h - 1) {
                for (x in 1 until w - 1) {
                    val gx = -luma[(y - 1) * w + (x - 1)] + luma[(y - 1) * w + (x + 1)] -
                        2f * luma[y * w + (x - 1)] + 2f * luma[y * w + (x + 1)] -
                        luma[(y + 1) * w + (x - 1)] + luma[(y + 1) * w + (x + 1)]
                    val gy = -luma[(y - 1) * w + (x - 1)] - 2f * luma[(y - 1) * w + x] - luma[(y - 1) * w + (x + 1)] +
                        luma[(y + 1) * w + (x - 1)] + 2f * luma[(y + 1) * w + x] + luma[(y + 1) * w + (x + 1)]
                    val mag = sqrt(gx * gx + gy * gy)
                    mags[y * w + x] = mag
                    sumMag += mag
                }
            }
            val threshold = max(65f, (sumMag / (w * h)) * 2.4f)
            for (y in marginY until h - marginY) {
                for (x in marginX until w - marginX) {
                    if (mags[y * w + x] >= threshold) {
                        edges.add(x to y)
                    }
                }
            }
            if (edges.size < 24) {
                val ix = source.width * 0.04f
                val iy = source.height * 0.04f
                return DocumentQuad(
                    PointF(ix, iy),
                    PointF(source.width - ix, iy),
                    PointF(source.width - ix, source.height - iy),
                    PointF(ix, source.height - iy),
                )
            }
            // Extreme sum/diff points reliably approximate the 4 convex document corners.
            var tl = edges[0]; var minSum = Int.MAX_VALUE
            var br = edges[0]; var maxSum = Int.MIN_VALUE
            var tr = edges[0]; var minDiff = Int.MAX_VALUE
            var bl = edges[0]; var maxDiff = Int.MIN_VALUE
            for (pt in edges) {
                val s = pt.first + pt.second
                val d = pt.second - pt.first
                if (s < minSum) { minSum = s; tl = pt }
                if (s > maxSum) { maxSum = s; br = pt }
                if (d < minDiff) { minDiff = d; tr = pt }
                if (d > maxDiff) { maxDiff = d; bl = pt }
            }
            return DocumentQuad(
                PointF(tl.first * invScale, tl.second * invScale),
                PointF(tr.first * invScale, tr.second * invScale),
                PointF(br.first * invScale, br.second * invScale),
                PointF(bl.first * invScale, bl.second * invScale),
            )
        } finally {
            if (small !== source) small.recycle()
        }
    }

    /**
     * Applies a real 4-point projective perspective transform flattening `quad` into an upright rectangle.
     */
    fun warpDocumentPerspective(source: Bitmap, quad: DocumentQuad): Bitmap {
        val topW = hypot(quad.topRight.x - quad.topLeft.x, quad.topRight.y - quad.topLeft.y)
        val botW = hypot(quad.bottomRight.x - quad.bottomLeft.x, quad.bottomRight.y - quad.bottomLeft.y)
        val leftH = hypot(quad.bottomLeft.x - quad.topLeft.x, quad.bottomLeft.y - quad.topLeft.y)
        val rightH = hypot(quad.bottomRight.x - quad.topRight.x, quad.bottomRight.y - quad.topRight.y)
        val dstW = max(topW, botW).toInt().coerceIn(64, source.width * 2)
        val dstH = max(leftH, rightH).toInt().coerceIn(64, source.height * 2)
        val srcPts = floatArrayOf(
            quad.topLeft.x, quad.topLeft.y,
            quad.topRight.x, quad.topRight.y,
            quad.bottomRight.x, quad.bottomRight.y,
            quad.bottomLeft.x, quad.bottomLeft.y,
        )
        val dstPts = floatArrayOf(
            0f, 0f,
            dstW.toFloat(), 0f,
            dstW.toFloat(), dstH.toFloat(),
            0f, dstH.toFloat(),
        )
        val matrix = Matrix()
        val ok = matrix.setPolyToPoly(srcPts, 0, dstPts, 0, 4)
        if (!ok || abs(dstW - dstH) > max(dstW, dstH)) {
            return Bitmap.createBitmap(source)
        }
        val output = Bitmap.createBitmap(dstW, dstH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(output)
        canvas.drawColor(Color.WHITE)
        canvas.drawBitmap(source, matrix, Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG))
        return output
    }

    /** Crisp grayscale + contrast enhancement for readable scanned documents. */
    fun enhanceDocument(source: Bitmap, contrast: Float = 1.45f, brightness: Float = -24f): Bitmap {
        val out = Bitmap.createBitmap(source.width, source.height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        val bw = ColorMatrix().apply { setSaturation(0f) }
        val gain = ColorMatrix(
            floatArrayOf(
                contrast, 0f, 0f, 0f, brightness,
                0f, contrast, 0f, 0f, brightness,
                0f, 0f, contrast, 0f, brightness,
                0f, 0f, 0f, 1f, 0f,
            ),
        )
        bw.postConcat(gain)
        val paint = Paint(Paint.FILTER_BITMAP_FLAG).apply { colorFilter = ColorMatrixColorFilter(bw) }
        canvas.drawBitmap(source, 0f, 0f, paint)
        return out
    }

    fun exportImagesToPdf(
        context: Context,
        imageUris: List<Uri>,
        outputFileName: String = "unify_scan_${System.currentTimeMillis()}.pdf",
        autoCropAndEnhance: Boolean = true,
    ): File {
        require(imageUris.isNotEmpty()) { "At least one image is required" }
        val doc = PdfDocument()
        try {
            imageUris.forEachIndexed { index, uri ->
                val stream = context.contentResolver.openInputStream(uri)
                    ?: throw IllegalStateException("Cannot open image URI: $uri")
                val raw: Bitmap = stream.use { BitmapFactory.decodeStream(it) }
                    ?: throw IllegalStateException("Failed to decode image URI: $uri")
                val bitmap = if (autoCropAndEnhance) {
                    val quad = detectDocumentQuad(raw)
                    val warped = warpDocumentPerspective(raw, quad)
                    if (warped !== raw) raw.recycle()
                    val enhanced = enhanceDocument(warped)
                    if (enhanced !== warped) warped.recycle()
                    enhanced
                } else raw
                val pageInfo = PdfDocument.PageInfo.Builder(bitmap.width, bitmap.height, index + 1).create()
                val page = doc.startPage(pageInfo)
                page.canvas.drawBitmap(bitmap, 0f, 0f, null)
                doc.finishPage(page)
                bitmap.recycle()
            }
            val outFile = File(context.cacheDir, outputFileName)
            FileOutputStream(outFile).use { fos -> doc.writeTo(fos) }
            return outFile
        } finally {
            doc.close()
        }
    }

    fun exportBitmapToPdf(
        context: Context,
        bitmap: Bitmap,
        outputFileName: String = "unify_cam_scan_${System.currentTimeMillis()}.pdf",
        autoCropAndEnhance: Boolean = true,
    ): File {
        val processed = if (autoCropAndEnhance) {
            val quad = detectDocumentQuad(bitmap)
            val warped = warpDocumentPerspective(bitmap, quad)
            val enhanced = enhanceDocument(warped)
            if (warped !== bitmap && warped !== enhanced) warped.recycle()
            enhanced
        } else bitmap
        val doc = PdfDocument()
        try {
            val pageInfo = PdfDocument.PageInfo.Builder(processed.width, processed.height, 1).create()
            val page = doc.startPage(pageInfo)
            page.canvas.drawBitmap(processed, 0f, 0f, null)
            doc.finishPage(page)
            val outFile = File(context.cacheDir, outputFileName)
            FileOutputStream(outFile).use { fos -> doc.writeTo(fos) }
            return outFile
        } finally {
            doc.close()
            if (processed !== bitmap) processed.recycle()
        }
    }
}
