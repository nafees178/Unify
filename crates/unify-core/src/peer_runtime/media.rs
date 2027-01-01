use super::*;
use std::collections::{HashMap, VecDeque};
use tokio_rustls::client::TlsStream;

const MAX_PACKET: usize = 900_000;
const MAX_BUFFER_PACKETS: usize = 32;
const MEDIA_REQUEST_TTL_MS: i64 = 120_000;
/// Allow up to 5 minutes of ordinary wall-clock skew between physical phone & PC clocks
/// while still bounding replay windows and enforcing local session expiry on the receiver.
const MAX_CLOCK_SKEW_MS: i64 = 300_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaSessionView {
    pub session_id: String,
    pub peer_id: String,
    pub direction: String,
    pub state: String,
    #[serde(default)]
    pub viewer_ready: bool,
    #[serde(default)]
    pub initiated_locally: bool,
    pub kind: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: u32,
    pub channels: u32,
    pub packet_ms: u32,
    pub frames: u64,
    pub dropped_frames: u64,
    pub bytes_received: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaPacketView {
    pub sequence: u64,
    pub timestamp_us: u64,
    pub key_frame: bool,
    pub encoded: Vec<u8>,
}

struct Session {
    peer: PeerId,
    request: v1::MediaRequest,
    state: &'static str,
    viewer_ready: bool,
    initiated_locally: bool,
    packets: VecDeque<MediaPacketView>,
    last_sequence: Option<u64>,
    waiting_key: bool,
    frames: u64,
    dropped: u64,
    bytes: u64,
    error: Option<String>,
}

impl Session {
    fn new(peer: PeerId, request: v1::MediaRequest, initiated_locally: bool) -> Self {
        Self { peer, request, state: "pending", viewer_ready: false, initiated_locally, packets: VecDeque::new(), last_sequence: None, waiting_key: true, frames: 0, dropped: 0, bytes: 0, error: None }
    }
    fn id(&self) -> String { hex::encode(&self.request.media_id) }
    fn alive(&self) -> bool { self.state == "active" || self.state == "pending" && self.request.expires_at_ms > Utc::now().timestamp_millis() }
    fn view(&self, direction: &str) -> MediaSessionView {
        MediaSessionView { session_id: self.id(), peer_id: self.peer.to_hex(), direction: direction.into(), state: if self.alive() || self.state == "failed" { self.state } else { "stopped" }.into(), viewer_ready: self.viewer_ready, initiated_locally: self.initiated_locally, kind: self.request.kind.clone(), codec: self.request.codec.clone(), width: self.request.width, height: self.request.height, fps: self.request.fps, bitrate_kbps: self.request.bitrate_kbps, sample_rate_hz: self.request.sample_rate_hz, channels: self.request.channels, packet_ms: self.request.packet_ms, frames: self.frames, dropped_frames: self.dropped, bytes_received: self.bytes, error: self.error.clone() }
    }
    fn stop(&mut self) { if self.error.is_none() { self.state = "stopped"; } self.packets.clear(); }
    fn push(&mut self, packet: v1::MediaPacket) -> Result<(), UnifyError> {
        if packet.encoded.is_empty() || packet.encoded.len() > MAX_PACKET || self.last_sequence.is_some_and(|last| packet.sequence <= last) {
            return Err(UnifyError::InvalidArgument("invalid media packet".into()));
        }
        if self.request.codec == "pcm_s16le" {
            if packet.encoded.len() != pcm_packet_size(&self.request) { return Err(UnifyError::InvalidArgument("invalid audio packet size".into())); }
            if self.packets.len() >= MAX_BUFFER_PACKETS { self.packets.pop_front(); self.dropped += 1; }
            if let Some(last) = self.last_sequence { self.dropped += packet.sequence.saturating_sub(last).saturating_sub(1); }
            self.waiting_key = false;
        } else if self.last_sequence.is_some_and(|last| packet.sequence != last + 1) {
            self.dropped += self.packets.len() as u64;
            self.packets.clear();
            self.waiting_key = true;
        } else if self.packets.len() >= MAX_BUFFER_PACKETS {
            // Buffer overflow: drop stale queued packets. If the incoming packet is a keyframe,
            // retain it immediately instead of forcing a wait for the next GOP.
            self.dropped += self.packets.len() as u64;
            self.packets.clear();
            self.waiting_key = !packet.key_frame;
        }
        self.last_sequence = Some(packet.sequence);
        self.frames += 1;
        self.bytes += packet.encoded.len() as u64;
        if packet.key_frame { self.waiting_key = false; }
        if self.waiting_key { self.dropped += 1; return Ok(()); }
        self.packets.push_back(MediaPacketView { sequence: packet.sequence, timestamp_us: packet.timestamp_us, key_frame: packet.key_frame, encoded: packet.encoded });
        Ok(())
    }
}

type MediaWriter = Arc<tokio::sync::Mutex<tokio::io::WriteHalf<TlsStream<TcpStream>>>>;

#[derive(Default)]
pub(super) struct MediaHub {
    viewers: HashMap<String, Session>,
    sources: HashMap<String, Session>,
    writers: HashMap<String, MediaWriter>,
}

impl MediaHub {
    fn prune_stale(&mut self) {
        self.viewers.retain(|_, s| s.alive() || s.state == "failed");
        self.sources.retain(|_, s| s.alive() || s.state == "failed");
        self.writers.retain(|id, _| self.sources.get(id).is_some_and(|s| s.state == "active"));
        // Bound history of failed/stale entries so the maps stay tiny.
        if self.viewers.len() > 16 {
            self.viewers.retain(|_, s| s.alive());
        }
        if self.sources.len() > 16 {
            self.sources.retain(|_, s| s.alive());
        }
    }
    pub(super) fn views(&self) -> Vec<MediaSessionView> {
        self.viewers
            .values()
            .map(|s| s.view("viewer"))
            .chain(self.sources.values().map(|s| s.view("source")))
            .collect()
    }
    pub(super) fn stop_all(&mut self) {
        for s in self.viewers.values_mut() { s.stop(); }
        for s in self.sources.values_mut() { s.stop(); }
        self.writers.clear();
    }
    pub(super) fn stop_peer(&mut self, peer: PeerId) {
        for s in self.viewers.values_mut() {
            if s.peer == peer { s.stop(); }
        }
        let stopped_sources: Vec<String> = self
            .sources
            .iter_mut()
            .filter_map(|(id, s)| {
                if s.peer == peer {
                    s.stop();
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();
        for id in stopped_sources {
            self.writers.remove(&id);
        }
    }
}

fn pcm_packet_size(request: &v1::MediaRequest) -> usize {
    (request.sample_rate_hz * request.packet_ms / 1000 * request.channels * 2) as usize
}

fn valid_request_at(request: &v1::MediaRequest, now_ms: i64) -> Result<(), &'static str> {
    if request.media_id.len() != 16 {
        return Err("media session ID must be 16 bytes");
    }
    if request.expires_at_ms <= now_ms.saturating_sub(MAX_CLOCK_SKEW_MS) {
        return Err("media request expired (check device clocks differ by <5 min)");
    }
    if request.expires_at_ms > now_ms.saturating_add(MEDIA_REQUEST_TTL_MS + MAX_CLOCK_SKEW_MS) {
        return Err("media request expiry too far in future (check device clocks differ by <5 min)");
    }
    match request.kind.as_str() {
        "android_mirror" => {
            if request.codec != "h264_annexb" {
                return Err("android mirror requires h264_annexb codec");
            }
            if !(160..=1920).contains(&request.width) || !(160..=1920).contains(&request.height) || request.width % 2 != 0 || request.height % 2 != 0 {
                return Err("android mirror resolution must be even and between 160x160 and 1920x1920");
            }
            if !(5..=60).contains(&request.fps) {
                return Err("android mirror frame rate must be between 5 and 60 fps");
            }
            if !(250..=12_000).contains(&request.bitrate_kbps) {
                return Err("android mirror bitrate must be between 250 and 12000 kbps");
            }
            if request.sample_rate_hz != 0 || request.channels != 0 || request.packet_ms != 0 {
                return Err("video stream must not specify audio parameters");
            }
            Ok(())
        }
        "windows_display" => {
            if request.codec != "h264_annexb" {
                return Err("extended display requires h264_annexb codec");
            }
            let min_dim = request.width.min(request.height);
            let max_dim = request.width.max(request.height);
            if min_dim < 480 || max_dim < 640 || max_dim > 3840 || min_dim > 2160 || request.width % 2 != 0 || request.height % 2 != 0 {
                return Err("extended display resolution must be even and between 640x480 and 3840x2160");
            }
            if !(15..=60).contains(&request.fps) {
                return Err("extended display frame rate must be between 15 and 60 fps");
            }
            if !(500..=20_000).contains(&request.bitrate_kbps) {
                return Err("extended display bitrate must be between 500 and 20000 kbps");
            }
            if request.sample_rate_hz != 0 || request.channels != 0 || request.packet_ms != 0 {
                return Err("video stream must not specify audio parameters");
            }
            Ok(())
        }
        "android_camera" => {
            if request.codec != "h264_annexb" {
                return Err("continuity camera requires h264_annexb codec");
            }
            if !(320..=1920).contains(&request.width) || !(240..=1920).contains(&request.height) || request.width % 2 != 0 || request.height % 2 != 0 {
                return Err("continuity camera resolution must be even and between 320x240 and 1920x1920");
            }
            if !(15..=60).contains(&request.fps) {
                return Err("continuity camera frame rate must be between 15 and 60 fps");
            }
            if !(250..=12_000).contains(&request.bitrate_kbps) {
                return Err("continuity camera bitrate must be between 250 and 12000 kbps");
            }
            if request.sample_rate_hz != 0 || request.channels != 0 || request.packet_ms != 0 {
                return Err("video stream must not specify audio parameters");
            }
            Ok(())
        }
        "windows_audio" | "wireless_mic" => {
            let expected_ch = if request.kind == "windows_audio" { 2 } else { 1 };
            if request.codec != "pcm_s16le" || request.sample_rate_hz != 48_000 || request.packet_ms != 20 || request.channels != expected_ch
                || request.width != 0 || request.height != 0 || request.fps != 0
                || request.bitrate_kbps != request.sample_rate_hz * request.channels * 16 / 1000
            {
                return Err("audio stream must be 48 kHz pcm_s16le with 20 ms packets");
            }
            Ok(())
        }
        _ => Err("unsupported media session kind"),
    }
}

fn valid_request(request: &v1::MediaRequest) -> bool {
    valid_request_at(request, Utc::now().timestamp_millis()).is_ok()
}

fn valid_open(request: &v1::MediaRequest, open: &v1::MediaStreamOpen) -> bool {
    if open.codec != request.codec { return false; }
    if request.codec == "pcm_s16le" {
        return open.width == 0 && open.height == 0 && open.sample_rate_hz == request.sample_rate_hz && open.channels == request.channels && open.packet_ms == request.packet_ms;
    }
    let min_open = if request.kind == "windows_display" { 480 } else { 160 };
    let limit_max = request.width.max(request.height);
    let limit_min = request.width.min(request.height).max(min_open);
    open.width.min(open.height) >= min_open
        && open.width.max(open.height) <= limit_max
        && open.width.min(open.height) <= limit_min
        && open.width % 2 == 0 && open.height % 2 == 0
        && open.sample_rate_hz == 0 && open.channels == 0 && open.packet_ms == 0
}

impl PeerRuntime {
    pub async fn request_screen_mirror(&self, peer: PeerId, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<String, UnifyError> {
        let request = v1::MediaRequest { media_id: OperationId::new().as_bytes().to_vec(), kind: "android_mirror".into(), codec: "h264_annexb".into(), width, height, fps, bitrate_kbps, expires_at_ms: Utc::now().timestamp_millis() + 120_000, ..Default::default() };
        self.request_media(peer, request).await
    }

    pub async fn request_extended_display(&self, peer: PeerId, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<String, UnifyError> {
        let request = v1::MediaRequest { media_id: OperationId::new().as_bytes().to_vec(), kind: "windows_display".into(), codec: "h264_annexb".into(), width, height, fps, bitrate_kbps, expires_at_ms: Utc::now().timestamp_millis() + 120_000, ..Default::default() };
        self.request_media(peer, request).await
    }

    /// Windows-initiated push offer for Extended Display: Windows is the video `source`,
    /// Android is the hardware-decoding `viewer`.
    pub async fn offer_extended_display(&self, peer: PeerId, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<String, UnifyError> {
        let request = v1::MediaRequest { media_id: OperationId::new().as_bytes().to_vec(), kind: "windows_display".into(), codec: "h264_annexb".into(), width, height, fps, bitrate_kbps, expires_at_ms: Utc::now().timestamp_millis() + 120_000, ..Default::default() };
        if !valid_request(&request) { return Err(UnifyError::InvalidArgument("invalid extended display profile".into())); }
        let id = hex::encode(&request.media_id);
        {
            let mut st = self.inner.lock().unwrap();
            st.media.prune_stale();
            if st.mode != AvailabilityMode::Available
                || st.media.sources.values().any(|s| s.alive() && s.peer == peer && s.request.kind == "windows_display")
            {
                return Err(UnifyError::Busy("an extended display session is already active for this device".into()));
            }
            st.media.sources.insert(id.clone(), Session::new(peer, request.clone(), true));
        }
        let result = async {
            let mut tls = self.connect_trusted_peer(peer).await?;
            let env = self.media_envelope(peer, v1::envelope::Payload::MediaRequest(request));
            write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
            let reply = Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
            if !reply.result.is_some_and(|r| r.status == v1::ResultStatus::PendingApproval as i32) {
                return Err(UnifyError::InvalidArgument("remote viewer did not accept extended display offer".into()));
            }
            Ok(id.clone())
        }.await;
        if result.is_err() { self.stop_media_session(&id); }
        result
    }

    pub async fn request_continuity_camera(&self, peer: PeerId, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<String, UnifyError> {
        let request = v1::MediaRequest { media_id: OperationId::new().as_bytes().to_vec(), kind: "android_camera".into(), codec: "h264_annexb".into(), width, height, fps, bitrate_kbps, expires_at_ms: Utc::now().timestamp_millis() + 120_000, ..Default::default() };
        self.request_media(peer, request).await
    }

    pub async fn request_audio(&self, peer: PeerId, microphone: bool) -> Result<String, UnifyError> {
        let channels = if microphone { 1 } else { 2 };
        let request = v1::MediaRequest { media_id: OperationId::new().as_bytes().to_vec(), kind: if microphone { "wireless_mic" } else { "windows_audio" }.into(), codec: "pcm_s16le".into(), sample_rate_hz: 48_000, channels, packet_ms: 20, bitrate_kbps: 48_000 * channels * 16 / 1000, expires_at_ms: Utc::now().timestamp_millis() + 120_000, ..Default::default() };
        self.request_media(peer, request).await
    }

    async fn request_media(&self, peer: PeerId, request: v1::MediaRequest) -> Result<String, UnifyError> {
        if !valid_request(&request) { return Err(UnifyError::InvalidArgument("invalid mirror quality".into())); }
        let id = hex::encode(&request.media_id);
        {
            let mut st = self.inner.lock().unwrap();
            st.media.prune_stale();
            if st.mode != AvailabilityMode::Available
                || st.media.viewers.values().any(|s| s.alive() && s.peer == peer && s.request.kind == request.kind)
            {
                return Err(UnifyError::Busy("another session of this type is already active for this device".into()));
            }
            st.media.viewers.insert(id.clone(), Session::new(peer, request.clone(), true));
        }
        let result = async {
            let mut tls = self.connect_trusted_peer(peer).await?;
            let env = self.media_envelope(peer, v1::envelope::Payload::MediaRequest(request));
            write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
            let reply = Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
            if !reply.result.is_some_and(|result| result.status == v1::ResultStatus::PendingApproval as i32) { return Err(UnifyError::InvalidArgument("missing capture consent state".into())); }
            Ok(id.clone())
        }.await;
        if result.is_err() { self.stop_media_session(&id); }
        result
    }

    fn media_envelope(&self, peer: PeerId, payload: v1::envelope::Payload) -> v1::Envelope {
        v1::Envelope { protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR, message_id: OperationId::new().as_bytes().to_vec(), sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer.as_bytes().to_vec(), module_id: "m08.media".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1, payload: Some(payload), ..Default::default() }
    }

    pub(super) fn register_media_request(&self, sender: PeerId, mut request: v1::MediaRequest) -> Result<(), UnifyError> {
        let now_ms = Utc::now().timestamp_millis();
        if let Err(reason) = valid_request_at(&request, now_ms) {
            return Err(UnifyError::InvalidArgument(reason.into()));
        }
        // Always enforce session expiry against the RECEIVER's local clock so sender
        // wall-clock drift never shortens or extends a pending approval window.
        request.expires_at_ms = now_ms + MEDIA_REQUEST_TTL_MS;
        let mut st = self.inner.lock().unwrap();
        st.media.prune_stale();
        let req_id = hex::encode(&request.media_id);
        let is_android = matches!(st.device_type.as_str(), "phone" | "tablet" | "android");
        let is_windows = matches!(st.device_type.as_str(), "desktop" | "laptop" | "windows");
        // Windows -> Android push offer for extended display registers Android as the `viewer`.
        if request.kind == "windows_display" && is_android {
            if st.media.viewers.values().any(|s| s.alive() && s.request.kind == "windows_display") {
                return Err(UnifyError::Busy("another display viewer session is already active".into()));
            }
            st.media.viewers.insert(req_id, Session::new(sender, request, false));
            return Ok(());
        }
        let supported = match request.kind.as_str() {
            "android_mirror" | "wireless_mic" | "android_camera" => is_android,
            "windows_audio" | "windows_display" => is_windows,
            _ => false,
        };
        if !supported { return Err(UnifyError::Unsupported("media source unavailable on this platform".into())); }
        if st.media.sources.values().any(|s| s.alive() && s.peer == sender && s.request.kind == request.kind) {
            return Err(UnifyError::Busy("a matching capture request is already active for this device".into()));
        }
        st.media.sources.insert(req_id, Session::new(sender, request, false));
        Ok(())
    }

    /// Called only after the local user's consent for the exact requested media session.
    pub async fn start_screen_source(&self, id: &str, width: u32, height: u32) -> Result<(), UnifyError> {
        self.start_media_source(id, v1::MediaStreamOpen { codec: "h264_annexb".into(), width, height, ..Default::default() }).await
    }

    pub async fn start_audio_source(&self, id: &str, channels: u32) -> Result<(), UnifyError> {
        self.start_media_source(id, v1::MediaStreamOpen { codec: "pcm_s16le".into(), sample_rate_hz: 48_000, channels, packet_ms: 20, ..Default::default() }).await
    }

    async fn start_media_source(&self, id: &str, mut open: v1::MediaStreamOpen) -> Result<(), UnifyError> {
        let peer = {
            let st = self.inner.lock().unwrap();
            let s = st.media.sources.get(id).filter(|s| s.state == "pending" && s.alive()).ok_or_else(|| UnifyError::Expired("capture request expired".into()))?;
            if st.mode != AvailabilityMode::Available || !valid_open(&s.request, &open) { return Err(UnifyError::InvalidArgument("capture format differs from requested profile".into())); }
            open.media_id = s.request.media_id.clone();
            s.peer
        };
        let width = open.width;
        let height = open.height;
        let mut tls = self.connect_trusted_peer(peer).await?;
        let env = self.media_envelope(peer, v1::envelope::Payload::MediaStreamOpen(open));
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        let mut st = self.inner.lock().unwrap();
        if st.mode != AvailabilityMode::Available { return Err(UnifyError::Offline("capture stopped".into())); }
        let s = st.media.sources.get_mut(id).filter(|s| s.state == "pending" && s.alive()).ok_or_else(|| UnifyError::Expired("capture request withdrawn".into()))?;
        s.state = "active";
        s.request.width = width;
        s.request.height = height;
        let (mut reader, writer) = tokio::io::split(tls);
        st.media.writers.insert(id.to_string(), Arc::new(tokio::sync::Mutex::new(writer)));
        let runtime = self.clone();
        let id = id.to_string();
        tokio::spawn(async move {
            let mut unused = [0u8; 1];
            loop {
                let active = { let st = runtime.inner.lock().unwrap(); st.media.sources.get(&id).is_some_and(|s| s.state == "active") };
                if !active { break; }
                if tokio::time::timeout(std::time::Duration::from_millis(250), reader.read(&mut unused)).await.is_ok() { break; }
            }
            runtime.stop_media_session(&id);
        });
        Ok(())
    }

    pub async fn send_audio_packet(&self, id: &str, sequence: u64, timestamp_us: u64, pcm: Vec<u8>) -> Result<(), UnifyError> {
        self.send_screen_packet(id, sequence, timestamp_us, true, pcm).await
    }

    pub async fn send_screen_packet(&self, id: &str, sequence: u64, timestamp_us: u64, key_frame: bool, encoded: Vec<u8>) -> Result<(), UnifyError> {
        if encoded.is_empty() || encoded.len() > MAX_PACKET { return Err(UnifyError::Quota("encoded media packet too large".into())); }
        let (peer, media_id, writer) = {
            let st = self.inner.lock().unwrap();
            let s = st.media.sources.get(id).filter(|s| s.state == "active").ok_or_else(|| UnifyError::Offline("capture session stopped".into()))?;
            if st.mode != AvailabilityMode::Available || !st.db.get_peer(&s.peer)?.is_some_and(|peer| peer.trust_state == TrustState::Trusted) { return Err(UnifyError::Untrusted("capture authorization withdrawn".into())); }
            if s.request.codec == "pcm_s16le" && (encoded.len() != pcm_packet_size(&s.request) || !key_frame) { return Err(UnifyError::InvalidArgument("invalid audio data".into())); }
            let writer = st.media.writers.get(id).cloned().ok_or_else(|| UnifyError::Offline("media connection closed".into()))?;
            (s.peer, s.request.media_id.clone(), writer)
        };
        let packet_size = encoded.len() as u64;
        let env = self.media_envelope(peer, v1::envelope::Payload::MediaPacket(v1::MediaPacket { media_id, sequence, timestamp_us, key_frame, encoded }));
        let result = async {
            let mut stream = writer.lock().await;
            tokio::time::timeout(std::time::Duration::from_secs(2), write_envelope(&mut *stream, &env, MAX_FRAME_BYTES)).await.map_err(|_| UnifyError::Offline("media transport stalled".into()))?
        }.await;
        if result.is_err() { self.stop_media_session(id); }
        else if let Some(s) = self.inner.lock().unwrap().media.sources.get_mut(id).filter(|s| s.state == "active") {
            s.frames += 1;
            s.bytes += packet_size;
        }
        result
    }

    pub(super) async fn receive_media_stream<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(&self, stream: &mut S, buf: &mut BytesMut, peer: PeerId, correlation: Vec<u8>, open: v1::MediaStreamOpen) -> Result<(), UnifyError> {
        let id = hex::encode(&open.media_id);
        let permitted = {
            let mut st = self.inner.lock().unwrap();
            let available = st.mode == AvailabilityMode::Available;
            if let Some(s) = st.media.viewers.get_mut(&id).filter(|s| available && s.peer == peer && s.state == "pending" && s.alive() && valid_open(&s.request, &open)) {
                s.state = "active";
                s.request.width = open.width;
                s.request.height = open.height;
                true
            } else { false }
        };
        if !permitted { return self.write_operation_result(stream, self.local_peer_id(), peer, correlation, Some(&UnifyError::PermissionRequired("media session not requested".into()))).await; }
        let result = async {
            self.write_ack(stream, self.local_peer_id(), peer, correlation).await?;
            let mut last_packet = std::time::Instant::now();
            loop {
                let active = { let st = self.inner.lock().unwrap(); st.mode == AvailabilityMode::Available && st.media.viewers.get(&id).is_some_and(|s| s.state == "active") && st.db.get_peer(&peer)?.is_some_and(|p| p.trust_state == TrustState::Trusted) };
                if !active || last_packet.elapsed().as_secs() > 8 { break; }
                let env = match tokio::time::timeout(std::time::Duration::from_millis(250), read_envelope(stream, buf, MAX_FRAME_BYTES)).await { Ok(result) => result?, Err(_) => continue };
                if env.protocol_major != PROTOCOL_MAJOR || env.sender_id != peer.as_bytes() || env.recipient_id != self.local_peer_id().as_bytes() { return Err(UnifyError::Untrusted("media packet identity mismatch".into())); }
                let Some(v1::envelope::Payload::MediaPacket(packet)) = env.payload else { return Err(UnifyError::InvalidArgument("unexpected media payload".into())); };
                if packet.media_id != open.media_id { return Err(UnifyError::Untrusted("media packet session mismatch".into())); }
                let mut st = self.inner.lock().unwrap();
                if st.mode != AvailabilityMode::Available { break; }
                let Some(s) = st.media.viewers.get_mut(&id).filter(|s| s.state == "active") else { break; };
                s.push(packet)?;
                last_packet = std::time::Instant::now();
            }
            Ok(())
        }.await;
        self.stop_media_session(&id);
        result
    }

    pub fn media_session_alive(&self, id: &str) -> bool {
        let st = self.inner.lock().unwrap();
        st.mode == AvailabilityMode::Available
            && (st.media.viewers.get(id).is_some_and(Session::alive)
                || st.media.sources.get(id).is_some_and(Session::alive))
    }

    pub fn take_audio_packets(&self, id: &str) -> Vec<MediaPacketView> {
        let mut st = self.inner.lock().unwrap();
        st.media.viewers.get_mut(id).filter(|s| s.state == "active" && s.request.codec == "pcm_s16le").map(|s| s.packets.drain(..).collect()).unwrap_or_default()
    }

    pub fn media_session_active(&self, id: &str) -> bool {
        let st = self.inner.lock().unwrap();
        st.mode == AvailabilityMode::Available
            && (st.media.viewers.get(id).is_some_and(|s| s.state == "active")
                || st.media.sources.get(id).is_some_and(|s| s.state == "active"))
    }

    pub fn take_screen_packets(&self, id: &str) -> Vec<MediaPacketView> {
        let mut st = self.inner.lock().unwrap();
        st.media.viewers.get_mut(id).filter(|s| s.state == "active").map(|s| s.packets.drain(..).collect()).unwrap_or_default()
    }

    pub(super) fn cancel_media_from_peer(&self, peer: PeerId, id: &str) -> Result<(), UnifyError> {
        let mut st = self.inner.lock().unwrap();
        let mut matched = false;
        if let Some(session) = st.media.viewers.get_mut(id).filter(|s| s.peer == peer) { session.stop(); matched = true; }
        if let Some(session) = st.media.sources.get_mut(id).filter(|s| s.peer == peer) { session.stop(); st.media.writers.remove(id); matched = true; }
        if matched { Ok(()) } else { Err(UnifyError::NotFound("media session not found".into())) }
    }

    pub async fn cancel_media_session(&self, id: &str) {
        let peer = {
            let st = self.inner.lock().unwrap();
            st.media.viewers.get(id).or_else(|| st.media.sources.get(id)).map(|s| s.peer)
        };
        self.stop_media_session(id);
        let Some(peer) = peer else { return; };
        let Ok(media_id) = hex::decode(id) else { return; };
        if let Ok(mut stream) = self.connect_trusted_peer(peer).await {
            let env = self.media_envelope(peer, v1::envelope::Payload::MediaCancel(v1::MediaCancel { media_id }));
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), write_envelope(&mut stream, &env, MAX_FRAME_BYTES)).await;
        }
    }

    pub fn fail_media_session(&self, id: &str, message: String) {
        let mut st = self.inner.lock().unwrap();
        if let Some(s) = st.media.viewers.get_mut(id) { s.error = Some(message.clone()); s.state = "failed"; s.packets.clear(); }
        if let Some(s) = st.media.sources.get_mut(id) { s.error = Some(message); s.state = "failed"; s.packets.clear(); st.media.writers.remove(id); }
    }

    pub fn mark_media_viewer_ready(&self, id: &str) -> bool {
        let mut st = self.inner.lock().unwrap();
        if let Some(s) = st.media.sources.get_mut(id).filter(|s| s.alive()) {
            s.viewer_ready = true;
            return true;
        }
        false
    }

    /// Marks viewer readiness ONLY if the authenticated sender owns the pending/active source session.
    pub fn mark_media_viewer_ready_for_peer(&self, peer: PeerId, id: &str) -> bool {
        let mut st = self.inner.lock().unwrap();
        if let Some(s) = st.media.sources.get_mut(id).filter(|s| s.peer == peer && s.alive()) {
            s.viewer_ready = true;
            return true;
        }
        false
    }

    pub fn is_media_viewer_ready(&self, id: &str) -> bool {
        let st = self.inner.lock().unwrap();
        st.media.sources.get(id).is_some_and(|s| s.viewer_ready)
    }

    pub fn media_session_state(&self, id: &str) -> Option<String> {
        let st = self.inner.lock().unwrap();
        st.media
            .viewers
            .get(id)
            .or_else(|| st.media.sources.get(id))
            .map(|s| s.view("viewer").state)
    }

    pub fn media_session_error(&self, id: &str) -> Option<String> {
        let st = self.inner.lock().unwrap();
        st.media
            .viewers
            .get(id)
            .or_else(|| st.media.sources.get(id))
            .and_then(|s| s.error.clone())
    }

    pub fn stop_media_session(&self, id: &str) {
        let mut st = self.inner.lock().unwrap();
        if let Some(s) = st.media.viewers.get_mut(id) { s.stop(); }
        if let Some(s) = st.media.sources.get_mut(id) { s.stop(); st.media.writers.remove(id); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_display_request(expires_at_ms: i64) -> v1::MediaRequest {
        v1::MediaRequest {
            media_id: vec![1u8; 16],
            kind: "windows_display".into(),
            codec: "h264_annexb".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 6000,
            expires_at_ms,
            ..Default::default()
        }
    }

    #[test]
    fn valid_request_tolerates_normal_clock_skew_and_blocks_replays() {
        let receiver_now = 1_800_000_000_000i64;
        // Normal case: identical clocks
        assert!(valid_request_at(&sample_display_request(receiver_now + 120_000), receiver_now).is_ok());
        // Sender clock 2 minutes ahead of receiver (previously failed with ERROR_CODE_INVALID_ARGUMENT!)
        assert!(valid_request_at(&sample_display_request(receiver_now + 240_000), receiver_now).is_ok());
        // Sender clock 2 minutes behind receiver
        assert!(valid_request_at(&sample_display_request(receiver_now - 120_000), receiver_now).is_ok());
        // Excessive future expiry (+10 min) rejected
        assert!(valid_request_at(&sample_display_request(receiver_now + 600_000), receiver_now).is_err());
        // Stale replay (-10 min) rejected
        assert!(valid_request_at(&sample_display_request(receiver_now - 600_000), receiver_now).is_err());
    }

    #[test]
    fn overflow_with_keyframe_keeps_new_keyframe() {
        let peer = PeerId([9u8; 32]);
        let mut session = Session::new(peer, sample_display_request(Utc::now().timestamp_millis() + 60_000), false);
        session.state = "active";
        // Push initial keyframe + fill to MAX_BUFFER_PACKETS (32)
        session.push(v1::MediaPacket { media_id: vec![1; 16], sequence: 0, timestamp_us: 0, key_frame: true, encoded: vec![0, 0, 0, 1, 0x65] }).unwrap();
        for seq in 1..MAX_BUFFER_PACKETS as u64 {
            session.push(v1::MediaPacket { media_id: vec![1; 16], sequence: seq, timestamp_us: seq * 16_000, key_frame: false, encoded: vec![0, 0, 0, 1, 0x41] }).unwrap();
        }
        assert_eq!(session.packets.len(), MAX_BUFFER_PACKETS);
        // Overflow packet IS a keyframe: must clear stale packets and retain the new keyframe.
        let kf_seq = MAX_BUFFER_PACKETS as u64;
        session.push(v1::MediaPacket { media_id: vec![1; 16], sequence: kf_seq, timestamp_us: kf_seq * 16_000, key_frame: true, encoded: vec![0, 0, 0, 1, 0x65, 1] }).unwrap();
        assert_eq!(session.packets.len(), 1);
        assert_eq!(session.packets[0].sequence, kf_seq);
        assert!(session.packets[0].key_frame);
        assert!(!session.waiting_key);
    }

    #[test]
    fn display_constraints_match_main_clamping() {
        let now = 1_800_000_000_000i64;
        let mut req = sample_display_request(now + 60_000);
        req.width = 640;
        req.height = 480;
        req.fps = 60;
        assert!(valid_request_at(&req, now).is_ok());
        assert!(valid_open(&req, &v1::MediaStreamOpen { codec: "h264_annexb".into(), width: 640, height: 480, ..Default::default() }));
        assert!(valid_open(&req, &v1::MediaStreamOpen { codec: "h264_annexb".into(), width: 480, height: 640, ..Default::default() }));
        // Below 640x480 rejected cleanly so main never clamps upward past request limit.
        req.width = 320;
        req.height = 240;
        assert!(valid_request_at(&req, now).is_err());
        // Above 60fps rejected cleanly.
        req.width = 1920;
        req.height = 1080;
        req.fps = 120;
        assert!(valid_request_at(&req, now).is_err());
    }
}
