use std::collections::VecDeque;
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, Ordering};
use unify_core::PeerRuntime;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
    IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX,
    eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u32 = 2;
static CAPTURING: AtomicBool = AtomicBool::new(false);

const PACKET_BYTES: usize = (SAMPLE_RATE * CHANNELS * 2 / 50) as usize;

struct ComApartment;
impl ComApartment {
    fn initialize() -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()?; }
        Ok(Self)
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) { unsafe { CoUninitialize(); } }
}

/// Capture the default Windows render endpoint using WASAPI shared-mode loopback.
/// Runs only after a user accepts the exact remote playback request.
pub fn start_loopback(runtime: PeerRuntime, handle: tokio::runtime::Handle, session: String) -> Result<(), String> {
    if CAPTURING.swap(true, Ordering::AcqRel) { return Err("An audio capture is already running".into()); }
    let thread = std::thread::Builder::new().name("unify-wasapi-loopback".into()).spawn(move || {
        let result = capture_loopback(&runtime, &handle, &session);
        if let Err(error) = result {
            runtime.fail_media_session(&session, format!("Windows audio capture failed: {error}"));
        }
        handle.block_on(runtime.cancel_media_session(&session));
        CAPTURING.store(false, Ordering::Release);
    });
    if let Err(error) = thread { CAPTURING.store(false, Ordering::Release); return Err(error.to_string()); }
    Ok(())
}

fn capture_loopback(runtime: &PeerRuntime, handle: &tokio::runtime::Handle, session: &str) -> Result<(), Box<dyn std::error::Error>> {
    let _com = ComApartment::initialize()?;
    let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let endpoint = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
    let client: IAudioClient = unsafe { endpoint.Activate(CLSCTX_ALL, None)? };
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
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            1_000_000, 0, &format, None)?;
    }
    let capture: IAudioCaptureClient = unsafe { client.GetService()? };
    handle.block_on(runtime.start_audio_source(session, CHANNELS))?;
    unsafe { client.Start()?; }
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut buffer = VecDeque::<u8>::new();
        let mut sequence = 0u64;
        let mut next_packet = Instant::now() + Duration::from_millis(40);
        while runtime.media_session_active(session) {
            while unsafe { capture.GetNextPacketSize()? } > 0 {
                let mut data = std::ptr::null_mut();
                let mut frames = 0;
                let mut flags = 0;
                unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?; }
                let size = frames as usize * CHANNELS as usize * 2;
                if size <= 2 * 1024 * 1024 {
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() { buffer.extend(std::iter::repeat_n(0, size)); }
                    else { buffer.extend(unsafe { std::slice::from_raw_parts(data, size) }); }
                }
                unsafe { capture.ReleaseBuffer(frames)?; }
                while buffer.len() > PACKET_BYTES * 6 { buffer.drain(..PACKET_BYTES); }
            }
            if Instant::now() >= next_packet {
                let available = buffer.len().min(PACKET_BYTES);
                let mut pcm: Vec<u8> = buffer.drain(..available).collect();
                pcm.resize(PACKET_BYTES, 0);
                handle.block_on(runtime.send_audio_packet(session, sequence, sequence * 20_000, pcm))?;
                sequence += 1;
                next_packet += Duration::from_millis(20);
                if next_packet < Instant::now() { next_packet = Instant::now() + Duration::from_millis(20); }
            } else { std::thread::sleep(Duration::from_millis(3)); }
        }
        Ok(())
    })();
    unsafe { let _ = client.Stop(); }
    result
}
