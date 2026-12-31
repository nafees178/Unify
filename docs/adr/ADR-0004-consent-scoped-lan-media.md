# ADR-0004 — Consent-scoped LAN media transport

## Decision

Use a dedicated streaming connection opened through the existing pinned, mutually authenticated PeerRuntime TLS transport after a viewer requests a specific peer session and the source user approves. Each stream has a session ID, validated peer IDs, negotiated codec/format, bounded frames and stop/revocation handling. Android screen sources use MediaProjection with explicit system consent and a foreground service, MediaCodec H.264 access units. Windows embedded WebView2 uses WebCodecs and a binary Tauri IPC packet path for decoding and rendering. Windows playback audio uses WASAPI loopback; Android playback uses AudioTrack; the Android microphone uses AudioRecord with explicit permission and foreground capture. Audio is initially 48 kHz signed 16-bit PCM with bounded 20 ms packets.

## Rationale and limitations

The previous native libwebrtc binary acquisition remains unresolved. This path uses platform encoders/decoders and the known authenticated LAN transport without waiting for a virtual driver or external media broker. TCP head-of-line blocking and lack of WebRTC congestion/jitter/ICE mechanisms remain limitations. PCM is uncompressed, video profile adaptation is preliminary and physical performance/compatibility is unverified. Explicit stop and distrust terminate streams. Capture cannot proceed using an expired or unrelated session. Windows in-app microphone playback is separate from system microphone registration. Protected content remains subject to OS capture rules. Evaluate a reproducibly pinned WebRTC or other supported realtime transport and driver integration independently.

Platform references:

- Android MediaProjection: https://developer.android.com/media/grow/media-projection
- WebCodecs: https://developer.mozilla.org/en-US/docs/Web/API/WebCodecs_API
- Windows loopback: https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording
- Windows stream flags: https://learn.microsoft.com/en-us/windows/win32/coreaudio/audclnt-streamflags-xxx-constants
