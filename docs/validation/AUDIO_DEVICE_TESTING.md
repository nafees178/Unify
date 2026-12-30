# Audio Device Validation (M11 Virtual Mic / M12 Streaming)

## M11 Virtual Microphone (`SysVAD`)
- Confirm capture endpoint enumerates without altering the user's default system microphone.
- Verify silence is emitted immediately on stop, mute, or packet loss.
- Measure end-to-end latency and verify clean uninstall.

## M12 Playback Audio (WASAPI Loopback)
- Stream permitted desktop playback audio (Opus) to Android speaker/headset.
- Measure glitches/minute and 30-minute drift; confirm DRM/protected apps are respected.
