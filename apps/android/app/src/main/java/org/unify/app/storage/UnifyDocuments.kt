package org.unify.app.storage

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import java.io.File

object UnifyDocuments {
    private const val MAX_STAGED_BYTES = 512L * 1024 * 1024

    data class SelectedFile(val uri: Uri, val relativePath: String)

    fun stageDocument(resolver: ContentResolver, uri: Uri, file: File) {
        resolver.openInputStream(uri)?.use { input ->
            file.outputStream().use { output ->
                val buffer = ByteArray(512 * 1024)
                var total = 0L
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    total += count
                    require(total <= MAX_STAGED_BYTES) { "File exceeds the 512 MB staging limit" }
                    output.write(buffer, 0, count)
                }
            }
        } ?: error("The selected document is no longer accessible")
    }

    /** Enumerate only the system-authorized document tree. IDs are opaque provider handles. */
    fun scanTree(resolver: ContentResolver, tree: Uri): List<SelectedFile> {
        data class Folder(val id: String, val relative: String, val depth: Int)
        val pending = ArrayDeque<Folder>()
        pending.add(Folder(DocumentsContract.getTreeDocumentId(tree), "", 0))
        val visited = mutableSetOf<String>()
        val files = mutableListOf<SelectedFile>()
        val projection = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE)
        while (pending.isNotEmpty()) {
            val folder = pending.removeFirst()
            if (!visited.add(folder.id)) continue
            require(folder.depth <= 64 && visited.size <= 20_000) { "Selected folder hierarchy exceeds supported limits" }
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder.id)
            val cursor = resolver.query(children, projection, null, null, null) ?: error("Unable to read selected folder")
            cursor.use {
                while (it.moveToNext()) {
                    val id = it.getString(0)
                    val name = it.getString(1) ?: error("A document has no filename")
                    require(name.isNotBlank() && '/' !in name && '\\' !in name && name != "." && name != "..") { "Unsupported document filename" }
                    val relative = if (folder.relative.isEmpty()) name else "${folder.relative}/$name"
                    require(relative.toByteArray(Charsets.UTF_8).size <= 1024) { "Document path is too long" }
                    if (it.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR) {
                        pending.add(Folder(id, relative, folder.depth + 1))
                    } else {
                        require(files.size < 10_000) { "Select a folder with at most 10,000 files" }
                        files.add(SelectedFile(DocumentsContract.buildDocumentUriUsingTree(tree, id), relative))
                    }
                }
            }
        }
        return files.sortedBy { it.relativePath }
    }
}
