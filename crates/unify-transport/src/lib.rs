use bytes::BytesMut;
use rand::Rng;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use unify_identity::LocalIdentity;

pub mod pairing;
use unify_protocol::{encode_frame, try_decode_frame, v1, MAX_CONTROL_QUEUE, MAX_FRAME_BYTES};
use unify_types::{PeerId, QosPriority, UnifyError};

/// Heartbeat defaults per §5.1.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(15);
pub const HEARTBEAT_TIMEOUT_MISSED: u32 = 3;

/// Compute bounded exponential backoff with jitter: 1, 2, 4, ... capped at 60s (§5.1).
pub fn reconnect_backoff(attempt: u32) -> Duration {
    let base_secs = (1u64 << attempt.min(6)).min(60);
    let jitter_ms: u64 = rand::thread_rng().gen_range(0..500);
    Duration::from_secs(base_secs) + Duration::from_millis(jitter_ms)
}

/// Extract a canonical 32-byte fingerprint from an X.509 certificate DER using SHA-256.
/// Used for TLS pin matching alongside SPKI fingerprints.
pub fn cert_fingerprint(cert: &CertificateDer<'_>) -> PeerId {
    let digest = Sha256::digest(cert.as_ref());
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    PeerId(out)
}

/// Shared pin set of trusted peer certificate fingerprints (SHA-256 of DER cert).
/// Thread-safe so revocations immediately take effect on new handshakes.
#[derive(Clone, Default)]
pub struct PinStore {
    pins: Arc<RwLock<std::collections::HashSet<PeerId>>>,
}

impl PinStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allow_cert_der(&self, cert_der: &[u8]) -> PeerId {
        let id = cert_fingerprint(&CertificateDer::from(cert_der));
        if let Ok(mut set) = self.pins.write() {
            set.insert(id);
        }
        id
    }

    pub fn revoke_cert_der(&self, cert_der: &[u8]) {
        let id = cert_fingerprint(&CertificateDer::from(cert_der));
        if let Ok(mut set) = self.pins.write() {
            set.remove(&id);
        }
    }

    pub fn is_pinned(&self, cert: &CertificateDer<'_>) -> bool {
        let id = cert_fingerprint(cert);
        self.pins.read().map(|s| s.contains(&id)).unwrap_or(false)
    }
}

/// Custom verifier enforcing pinned self-signed peer certificates for mutual TLS 1.3.
#[derive(Debug)]
struct PinnedCertVerifier {
    pins: PinStore,
    allow_unpinned_for_pairing: bool,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl PinnedCertVerifier {
    fn new(pins: PinStore, allow_unpinned_for_pairing: bool) -> Self {
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        Self {
            pins,
            allow_unpinned_for_pairing,
            provider: Arc::new(provider),
        }
    }
}

impl std::fmt::Debug for PinStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PinStore").finish()
    }
}

impl ServerCertVerifier for PinnedCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if self.allow_unpinned_for_pairing || self.pins.is_pinned(end_entity) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

impl ClientCertVerifier for PinnedCertVerifier {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        if self.allow_unpinned_for_pairing || self.pins.is_pinned(end_entity) {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Build a mutual-TLS 1.3 `ServerConfig` enforcing pinned peer certificates.
/// When `allow_unpinned_for_pairing` is `true`, the connection is ONLY for pairing (§5.1).
pub fn build_tls_server_config(
    identity: &LocalIdentity,
    pins: PinStore,
    allow_unpinned_for_pairing: bool,
) -> Result<Arc<ServerConfig>, UnifyError> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(PinnedCertVerifier::new(pins, allow_unpinned_for_pairing));
    let certs = vec![CertificateDer::from(identity.cert_der.clone())];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key_der.clone()));

    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| UnifyError::InvalidArgument(format!("tls13 server version error: {e}")))?
        .with_client_cert_verifier(verifier)
        .with_single_cert(certs, key)
        .map_err(|e| UnifyError::InvalidArgument(format!("tls server cert error: {e}")))?;
    // Disable TLS session resumption so revoked peer pins are always re-verified on reconnect.
    config.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
    config.send_tls13_tickets = 0;
    Ok(Arc::new(config))
}

/// Build a mutual-TLS 1.3 `ClientConfig` enforcing pinned peer certificates.
pub fn build_tls_client_config(
    identity: &LocalIdentity,
    pins: PinStore,
    allow_unpinned_for_pairing: bool,
) -> Result<Arc<ClientConfig>, UnifyError> {
    let _ = RootCertStore::empty();
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(PinnedCertVerifier::new(pins, allow_unpinned_for_pairing));
    let certs = vec![CertificateDer::from(identity.cert_der.clone())];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key_der.clone()));

    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| UnifyError::InvalidArgument(format!("tls13 client version error: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(certs, key)
        .map_err(|e| UnifyError::InvalidArgument(format!("tls client cert error: {e}")))?;
    config.resumption = rustls::client::Resumption::disabled();
    Ok(Arc::new(config))
}

/// Bounded QoS outbound queue with reserved slots for critical stop/revoke frames (§5.1).
pub struct QosQueue {
    critical: VecDeque<v1::Envelope>,
    interactive: VecDeque<v1::Envelope>,
    state: VecDeque<v1::Envelope>,
    transfer: VecDeque<v1::Envelope>,
    background: VecDeque<v1::Envelope>,
    cap: usize,
    critical_reserve: usize,
}

impl QosQueue {
    pub fn new(cap: usize) -> Self {
        Self {
            critical: VecDeque::new(),
            interactive: VecDeque::new(),
            state: VecDeque::new(),
            transfer: VecDeque::new(),
            background: VecDeque::new(),
            cap: cap.max(16),
            critical_reserve: 16,
        }
    }

    pub fn default_control() -> Self {
        Self::new(MAX_CONTROL_QUEUE as usize)
    }

    pub fn len(&self) -> usize {
        self.critical.len()
            + self.interactive.len()
            + self.state.len()
            + self.transfer.len()
            + self.background.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn push(&mut self, priority: QosPriority, msg: v1::Envelope) -> Result<(), UnifyError> {
        if priority == QosPriority::CriticalControl {
            if self.critical.len() >= self.critical_reserve {
                return Err(UnifyError::Busy("critical control queue full".into()));
            }
            self.critical.push_back(msg);
            return Ok(());
        }

        if self.len() >= self.cap.saturating_sub(self.critical_reserve) {
            return Err(UnifyError::Busy("control queue capacity reached".into()));
        }
        match priority {
            QosPriority::CriticalControl => unreachable!(),
            QosPriority::InteractiveControl => self.interactive.push_back(msg),
            QosPriority::State => self.state.push_back(msg),
            QosPriority::ActiveTransfer => self.transfer.push_back(msg),
            QosPriority::Background => self.background.push_back(msg),
        }
        Ok(())
    }

    pub fn pop(&mut self) -> Option<(QosPriority, v1::Envelope)> {
        if let Some(m) = self.critical.pop_front() {
            return Some((QosPriority::CriticalControl, m));
        }
        if let Some(m) = self.interactive.pop_front() {
            return Some((QosPriority::InteractiveControl, m));
        }
        if let Some(m) = self.state.pop_front() {
            return Some((QosPriority::State, m));
        }
        if let Some(m) = self.transfer.pop_front() {
            return Some((QosPriority::ActiveTransfer, m));
        }
        if let Some(m) = self.background.pop_front() {
            return Some((QosPriority::Background, m));
        }
        None
    }
}

/// Write a single length-prefixed protobuf envelope to an async stream.
pub async fn write_envelope<W: AsyncWrite + Unpin>(
    writer: &mut W,
    env: &v1::Envelope,
    max_frame_bytes: usize,
) -> Result<(), UnifyError> {
    let bytes = encode_frame(env, max_frame_bytes)?;
    writer
        .write_all(&bytes)
        .await
        .map_err(|e| UnifyError::TransientIo(format!("stream write failed: {e}")))?;
    writer
        .flush()
        .await
        .map_err(|e| UnifyError::TransientIo(format!("stream flush failed: {e}")))?;
    Ok(())
}

/// Read a single length-prefixed protobuf envelope from an async stream.
pub async fn read_envelope<R: AsyncRead + Unpin>(
    reader: &mut R,
    buf: &mut BytesMut,
    max_frame_bytes: usize,
) -> Result<v1::Envelope, UnifyError> {
    loop {
        if let Some(env) = try_decode_frame(buf, max_frame_bytes)? {
            return Ok(env);
        }
        let n = reader
            .read_buf(buf)
            .await
            .map_err(|e| UnifyError::TransientIo(format!("stream read failed: {e}")))?;
        if n == 0 {
            return Err(UnifyError::Offline("peer closed stream".into()));
        }
        if buf.len() > max_frame_bytes + 4 {
            return Err(UnifyError::InvalidArgument(
                "receive buffer exceeded max frame".into(),
            ));
        }
    }
}

/// Send and receive envelopes over a duplex stream (convenience helper for tests and agents).
pub async fn send_and_recv_ping(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    env: &v1::Envelope,
) -> Result<v1::Envelope, UnifyError> {
    write_envelope(stream, env, MAX_FRAME_BYTES).await?;
    let mut buf = BytesMut::new();
    read_envelope(stream, &mut buf, MAX_FRAME_BYTES).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_rustls::{TlsAcceptor, TlsConnector};

    #[test]
    fn qos_queue_prioritizes_critical_control() {
        let mut q = QosQueue::new(32);
        let mk = |seq: u64| v1::Envelope {
            sequence: seq,
            protocol_major: 1,
            ..Default::default()
        };
        q.push(QosPriority::Background, mk(1)).unwrap();
        q.push(QosPriority::ActiveTransfer, mk(2)).unwrap();
        q.push(QosPriority::CriticalControl, mk(3)).unwrap();

        assert_eq!(q.pop().unwrap().1.sequence, 3);
        assert_eq!(q.pop().unwrap().1.sequence, 2);
        assert_eq!(q.pop().unwrap().1.sequence, 1);
    }

    #[tokio::test]
    async fn mutual_tls13_accepts_pinned_and_rejects_unpinned_or_revoked() {
        let server_id = LocalIdentity::generate("pc").unwrap();
        let client_id = LocalIdentity::generate("phone").unwrap();
        let rogue_id = LocalIdentity::generate("rogue").unwrap();

        let server_pins = PinStore::new();
        let client_pins = PinStore::new();
        server_pins.allow_cert_der(&client_id.cert_der);
        client_pins.allow_cert_der(&server_id.cert_der);

        let server_cfg = build_tls_server_config(&server_id, server_pins.clone(), false).unwrap();
        let acceptor = TlsAcceptor::from(server_cfg);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server_task = tokio::spawn({
            let acceptor = acceptor.clone();
            async move {
                // 1) Trusted client succeeds
                let (tcp, _) = listener.accept().await.unwrap();
                let mut tls = acceptor.accept(tcp).await.expect("pinned client accepted");
                let mut buf = BytesMut::new();
                let ping = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)
                    .await
                    .unwrap();
                assert_eq!(ping.message_kind, v1::MessageKind::Ping as i32);
                let pong = v1::Envelope {
                    protocol_major: 1,
                    protocol_minor: 0,
                    message_kind: v1::MessageKind::Pong as i32,
                    payload: Some(v1::envelope::Payload::Pong(v1::Pong { nonce: 7 })),
                    ..Default::default()
                };
                write_envelope(&mut tls, &pong, MAX_FRAME_BYTES)
                    .await
                    .unwrap();

                // 2) Rogue client must be rejected by mutual TLS pin check
                let (tcp2, _) = listener.accept().await.unwrap();
                assert!(acceptor.accept(tcp2).await.is_err());

                // 3) Revoked client must be rejected on next handshake
                let (tcp3, _) = listener.accept().await.unwrap();
                assert!(acceptor.accept(tcp3).await.is_err());
            }
        });

        let server_name = ServerName::try_from("unify.local").unwrap().to_owned();

        // 1) Trusted client ping/pong
        let client_cfg = build_tls_client_config(&client_id, client_pins.clone(), false).unwrap();
        let connector = TlsConnector::from(client_cfg);
        let tcp = TcpStream::connect(addr).await.unwrap();
        let mut tls = connector.connect(server_name.clone(), tcp).await.unwrap();
        let ping = v1::Envelope {
            protocol_major: 1,
            protocol_minor: 0,
            message_kind: v1::MessageKind::Ping as i32,
            payload: Some(v1::envelope::Payload::Ping(v1::Ping { nonce: 7 })),
            ..Default::default()
        };
        let resp = send_and_recv_ping(&mut tls, &ping).await.unwrap();
        assert_eq!(resp.message_kind, v1::MessageKind::Pong as i32);
        drop(tls);

        // 2) Rogue unpinned client rejected
        let rogue_pins = PinStore::new();
        rogue_pins.allow_cert_der(&server_id.cert_der);
        let rogue_cfg = build_tls_client_config(&rogue_id, rogue_pins, false).unwrap();
        let rogue_conn = TlsConnector::from(rogue_cfg);
        let tcp2 = TcpStream::connect(addr).await.unwrap();
        let _ = rogue_conn.connect(server_name.clone(), tcp2).await;

        // 3) Revoke previously trusted client and verify rejection
        server_pins.revoke_cert_der(&client_id.cert_der);
        let tcp3 = TcpStream::connect(addr).await.unwrap();
        let _ = connector.connect(server_name, tcp3).await;

        server_task.await.unwrap();
    }
}
