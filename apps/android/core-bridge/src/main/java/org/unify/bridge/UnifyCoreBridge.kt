package org.unify.bridge

/**
 * Real JNI bridge between Kotlin Android services and the shared Rust core (`unify-ffi`).
 */
object UnifyCoreBridge {
    const val PROTOCOL_MAJOR: Int = 1
    const val PROTOCOL_MINOR: Int = 0

    init {
        try {
            System.loadLibrary("unify_ffi")
        } catch (_: UnsatisfiedLinkError) {
            // Native library unavailable in JVM unit test environment.
        }
    }

    external fun nativeProtocolVersion(): Int
    external fun nativeLocalPeerId(): String
    external fun nativeSendNote(targetAddr: String, inviteJson: String, bodyText: String): String
    external fun nativeSendClip(targetAddr: String, inviteJson: String, clipText: String): String
    external fun nativeSendFile(
        targetAddr: String,
        inviteJson: String,
        filePath: String,
        displayName: String,
    ): String
    external fun nativeSendHandoffUrl(targetAddr: String, inviteJson: String, url: String): String
    external fun nativeSendHealth(
        targetAddr: String,
        inviteJson: String,
        batteryPercent: Int,
        charging: Int,
    ): String
    external fun nativeSendRing(targetAddr: String, inviteJson: String, durationSecs: Int): String
    external fun nativeSendNotification(
        targetAddr: String,
        inviteJson: String,
        appLabel: String,
        title: String,
        previewText: String,
    ): String
    external fun nativeInitStorage(dbPath: String, deviceName: String): String
    external fun nativeSaveInboxNote(bodyText: String): String
    external fun nativeListInboxNotes(limit: Int): String
    external fun nativeListTrustedPeers(): String
    external fun nativeSendInputCommand(
        targetAddr: String,
        inviteJson: String,
        action: String,
        dx: Int,
        dy: Int,
    ): String
    external fun nativeSendMediaCommand(
        targetAddr: String,
        inviteJson: String,
        command: String,
    ): String
}
