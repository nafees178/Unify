use super::*;
use std::collections::VecDeque;
use tokio_rustls::client::TlsStream;

const MAX_PACKET: usize = 900_000;
const MAX_BUFFER_PACKETS: usize = 12;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaSessionView {
    pub session_id: String,
    pub peer_id: String,
    pub direction: String,
    pub state: String,
    pub kind: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub frames: u64,
    pub dropped_frames: u64,
    pub bytes_received: u64,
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
    packets: VecDeque<MediaPacketView>,
    last_sequence: Option<u64>,
    waiting_key: bool,
    frames: u64,
    dropped: u64,
    bytes: u64,
}

impl Session {
    fn new(peer: PeerId, request: v1::MediaRequest) -> Self {
        Self { peer, request, state: "pending", packets: VecDeque::new(), last_sequence: None, waiting_key: true, frames: 0, dropped: 0, bytes: 0 }
    }
    fn id(&self) -> String { hex::encode(&self.request.media_id) }
    fn alive(&self) -> bool { self.state == "active" || self.state == "pending" && self.request.expires_at_ms > Utc::now().timestamp_millis() }
    fn view(&self, direction: &str) -> MediaSessionView {
        MediaSessionView { session_id: self.id(), peer_id: self.peer.to_hex(), direction: direction.into(), state: if self.alive() { self.state } else { "stopped" }.into(), kind: self.request.kind.clone(), codec: self.request.codec.clone(), width: self.request.width, height: self.request.height, fps: self.request.fps, bitrate_kbps: self.request.bitrate_kbps, frames: self.frames, dropped_frames: self.dropped, bytes_received: self.bytes }
    }
    fn stop(&mut self) { self.state = "stopped"; self.packets.clear(); }
    fn push(&mut self, packet: v1::MediaPacket) -> Result<(), UnifyError> {
        if packet.encoded.is_empty() || packet.encoded.len() > MAX_PACKET || self.last_sequence.is_some_and(|last| packet.sequence <= last) {
            return Err(UnifyError::InvalidArgument("invalid media packet".into()));
        }
        if self.last_sequence.is_some_and(|last| packet.sequence != last + 1) || self.packets.len() >= MAX_BUFFER_PACKETS {
            self.dropped += self.packets.len() as u64;
            self.packets.clear();
            self.waiting_key = true;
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

#[derive(Default)]
pub(super) struct MediaHub {
    viewer: Option<Session>,
    source: Option<Session>,
    writer: Option<Arc<tokio::sync::Mutex<tokio::io::WriteHalf<TlsStream<TcpStream>>>>>,
}

impl MediaHub {
    pub(super) fn views(&self) -> Vec<MediaSessionView> {
        self.viewer.iter().map(|s| s.view("viewer")).chain(self.source.iter().map(|s| s.view("source"))).collect()
    }
    pub(super) fn stop_all(&mut self) {
        if let Some(s) = self.viewer.as_mut() { s.stop(); }
        if let Some(s) = self.source.as_mut() { s.stop(); }
        self.writer = None;
    }
    pub(super) fn stop_peer(&mut self, peer: PeerId) {
        if self.viewer.as_ref().is_some_and(|s| s.peer == peer) { self.viewer.as_mut().unwrap().stop(); }
        if self.source.as_ref().is_some_and(|s| s.peer == peer) { self.source.as_mut().unwrap().stop(); self.writer = None; }
    }
}

fn valid_request(request: &v1::MediaRequest) -> bool {
    request.media_id.len() == 16 && request.kind == "android_mirror" && request.codec == "h264_annexb"
        && (160..=1920).contains(&request.width) && (160..=1920).contains(&request.height)
        && request.width % 2 == 0 && request.height % 2 == 0
        && (5..=30).contains(&request.fps) && (250..=8_000).contains(&request.bitrate_kbps)
        && request.expires_at_ms > Utc::now().timestamp_millis() && request.expires_at_ms <= Utc::now().timestamp_millis() + 120_000
}

impl PeerRuntime {
    pub async fn request_screen_mirror(&self, peer: PeerId, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<String, UnifyError> {
        let request = v1::MediaRequest { media_id: OperationId::new().as_bytes().to_vec(), kind: "android_mirror".into(), codec: "h264_annexb".into(), width, height, fps, bitrate_kbps, expires_at_ms: Utc::now().timestamp_millis() + 120_000 };
        if !valid_request(&request) { return Err(UnifyError::InvalidArgument("invalid mirror quality".into())); }
        let id = hex::encode(&request.media_id);
        {
            let mut st = self.inner.lock().unwrap();
            if st.mode != AvailabilityMode::Available || st.media.viewer.as_ref().is_some_and(Session::alive) { return Err(UnifyError::Busy("another viewer session is active".into())); }
            st.media.viewer = Some(Session::new(peer, request.clone()));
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

    pub(super) fn register_media_request(&self, sender: PeerId, request: v1::MediaRequest) -> Result<(), UnifyError> {
        if !valid_request(&request) { return Err(UnifyError::InvalidArgument("invalid mirror request".into())); }
        let mut st = self.inner.lock().unwrap();
        if !matches!(st.device_type.as_str(), "phone" | "tablet" | "android") { return Err(UnifyError::Unsupported("screen source is not supported".into())); }
        if st.media.source.as_ref().is_some_and(Session::alive) { return Err(UnifyError::Busy("screen capture request already active".into())); }
        st.media.source = Some(Session::new(sender, request));
        Ok(())
    }

    /// Called only after the platform capture consent is granted for this specific session.
    pub async fn start_screen_source(&self, id: &str, width: u32, height: u32) -> Result<(), UnifyError> {
        let (peer, request_id) = {
            let st = self.inner.lock().unwrap();
            let s = st.media.source.as_ref().filter(|s| s.id() == id && s.state == "pending" && s.alive()).ok_or_else(|| UnifyError::Expired("capture request expired".into()))?;
            if st.mode != AvailabilityMode::Available || width < 160 || height < 160 || width > s.request.width.max(s.request.height) || height > s.request.width.max(s.request.height) || width % 2 != 0 || height % 2 != 0 { return Err(UnifyError::InvalidArgument("capture dimensions exceed requested profile".into())); }
            (s.peer, s.request.media_id.clone())
        };
        let mut tls = self.connect_trusted_peer(peer).await?;
        let env = self.media_envelope(peer, v1::envelope::Payload::MediaStreamOpen(v1::MediaStreamOpen { media_id: request_id, codec: "h264_annexb".into(), width, height }));
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        let mut st = self.inner.lock().unwrap();
        if st.mode != AvailabilityMode::Available { return Err(UnifyError::Offline("capture stopped".into())); }
        let s = st.media.source.as_mut().filter(|s| s.id() == id && s.state == "pending" && s.alive()).ok_or_else(|| UnifyError::Expired("capture request withdrawn".into()))?;
        s.state = "active";
        s.request.width = width;
        s.request.height = height;
        let (mut reader, writer) = tokio::io::split(tls);
        st.media.writer = Some(Arc::new(tokio::sync::Mutex::new(writer)));
        let runtime = self.clone();
        let id = id.to_string();
        tokio::spawn(async move {
            let mut unused = [0u8; 1];
            loop {
                let active = { let st = runtime.inner.lock().unwrap(); st.media.source.as_ref().is_some_and(|s| s.id() == id && s.state == "active") };
                if !active { break; }
                if tokio::time::timeout(std::time::Duration::from_millis(250), reader.read(&mut unused)).await.is_ok() { break; }
            }
            runtime.stop_media_session(&id);
        });
        Ok(())
    }

    pub async fn send_screen_packet(&self, id: &str, sequence: u64, timestamp_us: u64, key_frame: bool, encoded: Vec<u8>) -> Result<(), UnifyError> {
        if encoded.is_empty() || encoded.len() > MAX_PACKET { return Err(UnifyError::Quota("encoded media packet too large".into())); }
        let (peer, media_id, writer) = {
            let st = self.inner.lock().unwrap();
            let s = st.media.source.as_ref().filter(|s| s.id() == id && s.state == "active").ok_or_else(|| UnifyError::Offline("capture session stopped".into()))?;
            if st.mode != AvailabilityMode::Available || !st.db.get_peer(&s.peer)?.is_some_and(|peer| peer.trust_state == TrustState::Trusted) { return Err(UnifyError::Untrusted("capture authorization withdrawn".into())); }
            let writer = st.media.writer.clone().ok_or_else(|| UnifyError::Offline("media connection closed".into()))?;
            (s.peer, s.request.media_id.clone(), writer)
        };
        let packet_size = encoded.len() as u64;
        let env = self.media_envelope(peer, v1::envelope::Payload::MediaPacket(v1::MediaPacket { media_id, sequence, timestamp_us, key_frame, encoded }));
        let result = async {
            let mut stream = writer.lock().await;
            tokio::time::timeout(std::time::Duration::from_secs(2), write_envelope(&mut *stream, &env, MAX_FRAME_BYTES)).await.map_err(|_| UnifyError::Offline("media transport stalled".into()))?
        }.await;
        if result.is_err() { self.stop_media_session(id); }
        else if let Some(s) = self.inner.lock().unwrap().media.source.as_mut().filter(|s| s.id() == id && s.state == "active") {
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
            if let Some(s) = st.media.viewer.as_mut().filter(|s| available && s.id() == id && s.peer == peer && s.state == "pending" && s.alive() && open.codec == s.request.codec && open.width >= 160 && open.height >= 160 && open.width <= s.request.width.max(s.request.height) && open.height <= s.request.width.max(s.request.height)) {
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
                let active = { let st = self.inner.lock().unwrap(); st.mode == AvailabilityMode::Available && st.media.viewer.as_ref().is_some_and(|s| s.id() == id && s.state == "active") && st.db.get_peer(&peer)?.is_some_and(|p| p.trust_state == TrustState::Trusted) };
                if !active || last_packet.elapsed().as_secs() > 8 { break; }
                let env = match tokio::time::timeout(std::time::Duration::from_millis(250), read_envelope(stream, buf, MAX_FRAME_BYTES)).await { Ok(result) => result?, Err(_) => continue };
                if env.protocol_major != PROTOCOL_MAJOR || env.sender_id != peer.as_bytes() || env.recipient_id != self.local_peer_id().as_bytes() { return Err(UnifyError::Untrusted("media packet identity mismatch".into())); }
                let Some(v1::envelope::Payload::MediaPacket(packet)) = env.payload else { return Err(UnifyError::InvalidArgument("unexpected media payload".into())); };
                if packet.media_id != open.media_id { return Err(UnifyError::Untrusted("media packet session mismatch".into())); }
                let mut st = self.inner.lock().unwrap();
                if st.mode != AvailabilityMode::Available { break; }
                let Some(s) = st.media.viewer.as_mut().filter(|s| s.id() == id && s.state == "active") else { break; };
                s.push(packet)?;
                last_packet = std::time::Instant::now();
            }
            Ok(())
        }.await;
        self.stop_media_session(&id);
        result
    }

    pub fn media_session_active(&self, id: &str) -> bool {
        let st = self.inner.lock().unwrap();
        st.mode == AvailabilityMode::Available && [st.media.viewer.as_ref(), st.media.source.as_ref()].into_iter().flatten().any(|session| session.id() == id && session.state == "active")
    }

    pub fn take_screen_packets(&self, id: &str) -> Vec<MediaPacketView> {
        let mut st = self.inner.lock().unwrap();
        st.media.viewer.as_mut().filter(|s| s.id() == id && s.state == "active").map(|s| s.packets.drain(..).collect()).unwrap_or_default()
    }

    pub(super) fn cancel_media_from_peer(&self, peer: PeerId, id: &str) -> Result<(), UnifyError> {
        let mut st = self.inner.lock().unwrap();
        let mut matched = false;
        if let Some(session) = st.media.viewer.as_mut().filter(|s| s.id() == id && s.peer == peer) { session.stop(); matched = true; }
        if let Some(session) = st.media.source.as_mut().filter(|s| s.id() == id && s.peer == peer) { session.stop(); st.media.writer = None; matched = true; }
        if matched { Ok(()) } else { Err(UnifyError::NotFound("media session not found".into())) }
    }

    pub async fn cancel_media_session(&self, id: &str) {
        let peer = {
            let st = self.inner.lock().unwrap();
            [st.media.viewer.as_ref(), st.media.source.as_ref()].into_iter().flatten().find(|s| s.id() == id).map(|s| s.peer)
        };
        self.stop_media_session(id);
        let Some(peer) = peer else { return; };
        let Ok(media_id) = hex::decode(id) else { return; };
        if let Ok(mut stream) = self.connect_trusted_peer(peer).await {
            let env = self.media_envelope(peer, v1::envelope::Payload::MediaCancel(v1::MediaCancel { media_id }));
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), write_envelope(&mut stream, &env, MAX_FRAME_BYTES)).await;
        }
    }

    pub fn stop_media_session(&self, id: &str) {
        let mut st = self.inner.lock().unwrap();
        if st.media.viewer.as_ref().is_some_and(|s| s.id() == id) { st.media.viewer.as_mut().unwrap().stop(); }
        if st.media.source.as_ref().is_some_and(|s| s.id() == id) { st.media.source.as_mut().unwrap().stop(); st.media.writer = None; }
    }
}
