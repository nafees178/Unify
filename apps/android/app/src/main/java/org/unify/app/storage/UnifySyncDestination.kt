package org.unify.app.storage

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.io.File
import java.security.MessageDigest
import java.util.UUID

/** Locally authorized document-tree operations. Never resolve provider IDs as filesystem paths. */
object UnifySyncDestination {
    private data class Child(val uri: Uri, val name: String, val directory: Boolean)

    private fun children(resolver: ContentResolver, tree: Uri, parent: Uri): List<Child> {
        val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getDocumentId(parent))
        val projection = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
        return resolver.query(uri, projection, null, null, null)?.use { cursor ->
            buildList {
                while (cursor.moveToNext()) {
                    require(size < 20_000) { "Destination folder has too many documents" }
                    add(Child(DocumentsContract.buildDocumentUriUsingTree(tree, cursor.getString(0)), cursor.getString(1), cursor.getString(2) == Document.MIME_TYPE_DIR))
                }
            }
        } ?: error("Unable to list destination folder")
    }

    private fun segments(path: String): List<String> = path.split('/').also { parts ->
        require(parts.size <= 65 && path.toByteArray().size <= 1024 && parts.all { it.isNotBlank() && it != "." && it != ".." && it != ".unify-staging" && '\\' !in it && '\u0000' !in it }) { "Invalid destination path" }
    }

    private fun folder(resolver: ContentResolver, tree: Uri, names: List<String>, create: Boolean, authorized: () -> Unit): Uri? {
        var parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        for (name in names) {
            authorized()
            val matches = children(resolver, tree, parent).filter { it.name.equals(name, ignoreCase = true) }
            require(matches.size <= 1) { "Ambiguous destination folder" }
            val child = matches.singleOrNull()
            if (child != null) {
                require(child.directory) { "A file blocks the destination folder" }
                parent = child.uri
            } else if (create) {
                parent = DocumentsContract.createDocument(resolver, parent, Document.MIME_TYPE_DIR, name) ?: error("Unable to create destination folder")
            } else return null
        }
        return parent
    }

    private fun matches(resolver: ContentResolver, item: Child, expected: String, size: Long, authorized: () -> Unit): Boolean {
        if (item.directory) return false
        val digest = MessageDigest.getInstance("SHA-256")
        var total = 0L
        resolver.openInputStream(item.uri)?.use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                authorized()
                val count = input.read(buffer)
                if (count < 0) break
                total += count
                if (total > size) return false
                digest.update(buffer, 0, count)
            }
        } ?: error("Unable to open destination document")
        return total == size && digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) } == expected
    }

    private fun conflictName(name: String, hash: String): String {
        val dot = name.lastIndexOf('.')
        val suffix = " (Unify ${hash.take(16)})"
        return if (dot > 0) name.substring(0, dot) + suffix + name.substring(dot) else name + suffix
    }

    private fun existing(resolver: ContentResolver, tree: Uri, parent: Uri, name: String, hash: String, size: Long, authorized: () -> Unit): Pair<String, Boolean> {
        val entries = children(resolver, tree, parent)
        val original = entries.filter { it.name.equals(name, ignoreCase = true) }
        if (original.any { matches(resolver, it, hash, size, authorized) }) return name to true
        if (original.isEmpty()) return name to false
        val conflict = conflictName(name, hash)
        val copies = entries.filter { it.name.equals(conflict, ignoreCase = true) }
        if (copies.any { matches(resolver, it, hash, size, authorized) }) return conflict to true
        require(copies.isEmpty()) { "Conflict copy already exists with different contents" }
        return conflict to false
    }

    @Synchronized
    fun probe(resolver: ContentResolver, tree: Uri, path: String, hash: String, size: Long, authorized: () -> Unit): String {
        val parts = segments(path)
        val parent = folder(resolver, tree, parts.dropLast(1), false, authorized) ?: return "needed"
        return if (existing(resolver, tree, parent, parts.last(), hash, size, authorized).second) "unchanged" else "needed"
    }

    @Synchronized
    fun commit(resolver: ContentResolver, tree: Uri, path: String, hash: String, size: Long, staged: File, authorized: () -> Unit): String {
        val parts = segments(path)
        val parent = folder(resolver, tree, parts.dropLast(1), true, authorized) ?: error("Destination folder unavailable")
        val (target, unchanged) = existing(resolver, tree, parent, parts.last(), hash, size, authorized)
        if (unchanged) return "unchanged"
        authorized()
        var pending = DocumentsContract.createDocument(resolver, parent, "application/octet-stream", ".unify-${UUID.randomUUID()}.part") ?: error("Unable to stage destination document")
        try {
            staged.inputStream().use { input ->
                resolver.openOutputStream(pending, "w")?.use { output ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        authorized()
                        val count = input.read(buffer)
                        if (count < 0) break
                        output.write(buffer, 0, count)
                    }
                    output.flush()
                } ?: error("Unable to write destination document")
            }
            check(matches(resolver, Child(pending, "", false), hash, size, authorized)) { "Destination failed integrity verification" }
            authorized()
            check(children(resolver, tree, parent).none { it.name.equals(target, ignoreCase = true) }) { "Destination changed during copy; retry synchronization" }
            pending = DocumentsContract.renameDocument(resolver, pending, target) ?: error("Provider does not support verified document publication")
            check(children(resolver, tree, parent).any { it.uri == pending && it.name == target }) { "Provider changed destination filename" }
            check(matches(resolver, Child(pending, target, false), hash, size, authorized)) { "Published document failed integrity verification" }
            return if (target == parts.last()) "copied" else "conflict"
        } catch (failure: Exception) {
            runCatching { DocumentsContract.deleteDocument(resolver, pending) }
            throw failure
        }
    }
}
