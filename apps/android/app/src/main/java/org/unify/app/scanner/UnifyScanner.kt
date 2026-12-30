package org.unify.app.scanner

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.pdf.PdfDocument
import android.net.Uri
import java.io.File
import java.io.FileOutputStream

/**
 * Real multi-page PDF exporter for M19 Continuity Document Scanner using Android PdfDocument.
 * Operates completely locally (no cloud upload).
 */
object UnifyScanner {
    fun exportImagesToPdf(
        context: Context,
        imageUris: List<Uri>,
        outputFileName: String = "unify_scan_${System.currentTimeMillis()}.pdf",
    ): File {
        require(imageUris.isNotEmpty()) { "At least one image is required" }
        val doc = PdfDocument()
        try {
            imageUris.forEachIndexed { index, uri ->
                val stream = context.contentResolver.openInputStream(uri)
                    ?: throw IllegalStateException("Cannot open image URI: $uri")
                val bitmap: Bitmap = stream.use { BitmapFactory.decodeStream(it) }
                    ?: throw IllegalStateException("Failed to decode image URI: $uri")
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
    ): File {
        val doc = PdfDocument()
        try {
            val pageInfo = PdfDocument.PageInfo.Builder(bitmap.width, bitmap.height, 1).create()
            val page = doc.startPage(pageInfo)
            page.canvas.drawBitmap(bitmap, 0f, 0f, null)
            doc.finishPage(page)
            val outFile = File(context.cacheDir, outputFileName)
            FileOutputStream(outFile).use { fos -> doc.writeTo(fos) }
            return outFile
        } finally {
            doc.close()
        }
    }
}
