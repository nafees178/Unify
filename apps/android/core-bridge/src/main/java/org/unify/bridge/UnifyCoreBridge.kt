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

    // Symmetric PeerRuntime APIs (Android acts as a full independent peer)
    external fun nativeStartPeerRuntime(
        dbPath: String,
        deviceName: String,
        deviceType: String,
        bindPort: Int,
        receiveDir: String,
    ): String
    external fun nativeStopPeerRuntime()
    external fun nativeSetAvailability(mode: String)
    external fun nativeGetRuntimeState(): String
    external fun nativeTakeNextAction(): String
    external fun nativeCompleteAction(requestId: String, success: Int)
    external fun nativeCompleteActionWithReason(requestId: String, success: Int, reason: String)
    external fun nativeSetClipboardPaused(paused: Int): String
    external fun nativeSetNativePermission(peerIdHex: String, feature: String, enabled: Int): String
    external fun nativeOnPeerDiscovered(
        tempId: String,
        name: String,
        deviceType: String,
        host: String,
        port: Int,
    )
    external fun nativeOnPeerLost(tempId: String)
    external fun nativeRequestPairing(host: String, port: Int): String
    external fun nativeRequestQrPairing(payload: String): String
    external fun nativeAcceptPairing(reqId: String): String
    external fun nativeRejectPairing(reqId: String): String
    external fun nativeRevokePeer(peerIdHex: String): String
    external fun nativeSetPeerEndpoint(peerIdHex: String, host: String, port: Int)
    external fun nativeSendNoteToPeer(peerIdHex: String, body: String): String
    external fun nativeSendClipToPeer(peerIdHex: String, text: String): String
    external fun nativeGetReceivedFilePath(transferId: String): String
    external fun nativeSendFileToPeer(
        peerIdHex: String,
        filePath: String,
        displayName: String,
    ): String
    external fun nativeSendHandoffToPeer(peerIdHex: String, url: String): String
    external fun nativeGetHandoffUrl(activityId: String): String
    external fun nativeResolveHandoff(activityId: String, opened: Int): String
    external fun nativeSendNotificationToPeer(peerIdHex: String, notificationId: String, revision: Long, appLabel: String, title: String, preview: String, removed: Int): String
    external fun nativeUpdateLocalHealth(battery: Int, charging: Int, free: Long, total: Long)
    external fun nativePublishHealth(peerIdHex: String): String
    external fun nativeSetSharedGallery(peerIdHex: String, itemsJson: String): String
    external fun nativeBrowseGallery(peerIdHex: String, offset: Int, search: String, album: String, mediaType: String): String
    external fun nativeRequestGalleryDownload(peerIdHex: String, itemJson: String): String
    external fun nativeSendGalleryFile(peerIdHex: String, itemId: String, downloadId: String, path: String): String
    external fun nativeRequestAudio(peerIdHex: String): String
    external fun nativeStartAudioSource(session: String, channels: Int): String
    external fun nativeSendAudioPacket(session: String, sequence: Long, timestamp: Long, data: ByteArray): Int
    external fun nativeTakeAudioPackets(session: String): ByteArray
    external fun nativeMediaSessionAlive(session: String): Int
    external fun nativeFailMediaSession(session: String, message: String)
    external fun nativeStartScreenSource(session: String, width: Int, height: Int): String
    external fun nativeSendScreenPacket(session: String, sequence: Long, timestamp: Long, key: Int, data: ByteArray): Int
    external fun nativeStopMediaSession(session: String)
    external fun nativeMediaSessionActive(session: String): Int
    external fun nativeMediaSessionState(session: String): String
    external fun nativeMediaSessionError(session: String): String
    external fun nativeSendPeerInput(peerIdHex: String, action: String, dx: Int, dy: Int): String
    external fun nativeRequestScreenMirror(peerIdHex: String, width: Int, height: Int, fps: Int, bitrateKbps: Int): String
    external fun nativeRequestContinuityCamera(peerIdHex: String, width: Int, height: Int, fps: Int, bitrateKbps: Int): String
    external fun nativeRequestExtendedDisplay(peerIdHex: String, width: Int, height: Int, fps: Int, bitrateKbps: Int): String
    external fun nativeTakeScreenPackets(session: String): ByteArray
    external fun nativeBrowseContacts(peerIdHex: String, search: String, offset: Int): String
    external fun nativeOfferCommunication(peerIdHex: String, action: String, phone: String, body: String): String
    external fun nativeTakeCommunicationOffer(offerId: String, accepted: Int): String
    external fun nativeContactsAuthorized(peerIdHex: String): Int
    external fun nativeCompleteContactQuery(requestId: String, page: String)
    external fun nativeSetSyncProvider(peerIdHex: String, root: String): String
    external fun nativeSyncProviderAuthorized(peerIdHex: String, root: String): Int
    external fun nativeCompleteActionValue(requestId: String, value: String)
    external fun nativeSyncStagedFile(peerIdHex: String, path: String, relativePath: String): String
    external fun nativeSendMediaToPeer(peerIdHex: String, command: String): String
    external fun nativeSendRingToPeer(peerIdHex: String, start: Int): String
    external fun nativeListRuntimeNotes(limit: Int): String
    external fun nativeGetQrBootstrap(host: String): String
}
