use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use unify_core::PeerRuntime;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
    IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX,
    eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u32 = 2;
const PACKET_BYTES: usize = (SAMPLE_RATE * CHANNELS * 2 / 50) as usize;
const SEND_QUEUE_CAPACITY: usize = 8;

const AUDCLNT_E_DEVICE_INVALIDATED_HR: i32 = 0x8889_0004u32 as i32;
const AUDCLNT_E_DEVICE_IN_USE_HR: i32 = 0x8889_000Au32 as i32;
const AUDCLNT_E_ENDPOINT_CREATE_FAILED_HR: i32 = 0x8889_000Fu32 as i32;
const AUDCLNT_E_SERVICE_NOT_RUNNING_HR: i32 = 0x8889_0010u32 as i32;

static CAPTURING: AtomicBool = AtomicBool::new(false);

struct CaptureGuard;
impl Drop for CaptureGuard {
    fn drop(&mut self) {
        CAPTURING.store(false, Ordering::Release);
    }
}

struct ComApartment;
impl ComApartment {
    fn initialize() -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

struct AudioPacket {
    sequence: u64,
    timestamp_us: u64,
    pcm: Vec<u8>,
}

fn format_wasapi_error(err: &windows::core::Error) -> String {
    match err.code().0 {
        AUDCLNT_E_DEVICE_INVALIDATED_HR => {
            "Default Windows audio output device changed or was disconnected (AUDCLNT_E_DEVICE_INVALIDATED). Re-select your playback device and restart audio sharing.".into()
        }
        AUDCLNT_E_DEVICE_IN_USE_HR => {
            "Windows audio endpoint is in exclusive use by another application (AUDCLNT_E_DEVICE_IN_USE).".into()
        }
        AUDCLNT_E_ENDPOINT_CREATE_FAILED_HR => {
            "Failed to open the Windows audio loopback endpoint (AUDCLNT_E_ENDPOINT_CREATE_FAILED).".into()
        }
        AUDCLNT_E_SERVICE_NOT_RUNNING_HR => {
            "Windows Audio service is not running (AUDCLNT_E_SERVICE_NOT_RUNNING).".into()
        }
        _ => err.to_string(),
    }
}

/// Capture the default Windows render endpoint using WASAPI shared-mode loopback.
/// Decouples WASAPI buffer draining from async network sends via a bounded channel so
/// Wi-Fi stalls never overflow or freeze the audio capture thread.
pub fn start_loopback(
    runtime: PeerRuntime,
    handle: tokio::runtime::Handle,
    session: String,
) -> Result<(), String> {
    if CAPTURING.swap(true, Ordering::AcqRel) {
        return Err("An audio capture is already running".into());
    }
    let thread = std::thread::Builder::new()
        .name("unify-wasapi-loopback".into())
        .spawn(move || {
            let _guard = CaptureGuard;
            match capture_loopback(&runtime, &handle, &session) {
                Ok(()) => {
                    // Normal stop/shutdown only — never clobber a failed session state.
                    handle.block_on(runtime.cancel_media_session(&session));
                }
                Err(error) => {
                    runtime.fail_media_session(
                        &session,
                        format!("Windows audio capture failed: {error}"),
                    );
                }
            }
        });
    if let Err(error) = thread {
        CAPTURING.store(false, Ordering::Release);
        return Err(error.to_string());
    }
    Ok(())
}

fn capture_loopback(
    runtime: &PeerRuntime,
    handle: &tokio::runtime::Handle,
    session: &str,
) -> Result<(), String> {
    let _com = ComApartment::initialize().map_err(|e| format_wasapi_error(&e))?;
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| format_wasapi_error(&e))?;
    let endpoint = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map_err(|e| format_wasapi_error(&e))?;
    let client: IAudioClient = unsafe { endpoint.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format_wasapi_error(&e))?;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * CHANNELS * 2,
        nBlockAlign: (CHANNELS * 2) as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            1_000_000,
            0,
            &format,
            None,
        )
    }
    .map_err(|e| format_wasapi_error(&e))?;

    let capture: IAudioCaptureClient =
        unsafe { client.GetService() }.map_err(|e| format_wasapi_error(&e))?;
    handle
        .block_on(runtime.start_audio_source(session, CHANNELS))
        .map_err(|e| e.to_string())?;
    unsafe { client.Start() }.map_err(|e| format_wasapi_error(&e))?;

    let (tx, mut rx) = mpsc::channel::<AudioPacket>(SEND_QUEUE_CAPACITY);
    let sender_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let sender_rt = runtime.clone();
    let sender_session = session.to_string();
    let sender_err_slot = sender_error.clone();

    let sender_task = handle.spawn(async move {
        while let Some(pkt) = rx.recv().await {
            if !sender_rt.media_session_active(&sender_session) {
                break;
            }
            if let Err(err) = sender_rt
                .send_audio_packet(&sender_session, pkt.sequence, pkt.timestamp_us, pkt.pcm)
                .await
            {
                if let Ok(mut guard) = sender_err_slot.lock() {
                    *guard = Some(err.to_string());
                }
                break;
            }
        }
    });

    let capture_result = (|| -> Result<(), String> {
        let mut buffer = VecDeque::<u8>::new();
        let mut sequence = 0u64;
        let mut next_packet = Instant::now() + Duration::from_millis(20);
        let mut last_audio_at = Instant::now();

        while runtime.media_session_active(session) {
            loop {
                let next_frames =
                    unsafe { capture.GetNextPacketSize() }.map_err(|e| format_wasapi_error(&e))?;
                if next_frames == 0 {
                    break;
                }
                let mut data = std::ptr::null_mut();
                let mut frames = 0;
                let mut flags = 0;
                unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
                    .map_err(|e| format_wasapi_error(&e))?;
                let size = frames as usize * CHANNELS as usize * 2;
                if size <= 2 * 1024 * 1024 {
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        buffer.extend(std::iter::repeat_n(0u8, size));
                    } else {
                        buffer.extend(unsafe { std::slice::from_raw_parts(data, size) });
                    }
                    last_audio_at = Instant::now();
                }
                unsafe { capture.ReleaseBuffer(frames) }.map_err(|e| format_wasapi_error(&e))?;
                while buffer.len() > PACKET_BYTES * 6 {
                    buffer.drain(..PACKET_BYTES);
                }
            }

            let now = Instant::now();
            if now >= next_packet {
                let maybe_pcm = if buffer.len() >= PACKET_BYTES {
                    // Always emit complete 20ms packets; never zero-pad partial audio frames.
                    Some(buffer.drain(..PACKET_BYTES).collect::<Vec<u8>>())
                } else if now.duration_since(last_audio_at) >= Duration::from_millis(60)
                    && buffer.is_empty()
                {
                    // Idle render endpoint delivers no WASAPI packets; send clean keepalive silence.
                    Some(vec![0u8; PACKET_BYTES])
                } else {
                    None
                };

                if let Some(pcm) = maybe_pcm {
                    let pkt = AudioPacket {
                        sequence,
                        timestamp_us: sequence * 20_000,
                        pcm,
                    };
                    match tx.try_send(pkt) {
                        Ok(()) => {
                            sequence += 1;
                        }
                        Err(TrySendError::Full(_)) => {
                            // Drop one 20ms packet rather than stalling WASAPI capture draining.
                            sequence += 1;
                        }
                        Err(TrySendError::Closed(_)) => {
                            break;
                        }
                    }
                    next_packet += Duration::from_millis(20);
                    if next_packet < now {
                        next_packet = now + Duration::from_millis(20);
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(2));
                }
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(())
    })();

    // Drop sender channel so the async task exits cleanly without flushing a partial tail.
    drop(tx);
    let _ = handle.block_on(sender_task);
    unsafe {
        let _ = client.Stop();
    }

    if let Err(err) = capture_result {
        return Err(err);
    }
    if let Ok(mut guard) = sender_error.lock() {
        if let Some(err) = guard.take() {
            return Err(err);
        }
    }
    Ok(())
}
