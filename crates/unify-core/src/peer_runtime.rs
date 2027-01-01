mod media;
pub use media::{MediaSessionView, MediaPacketView};
use bytes::BytesMut;
use chrono::Utc;
use rand::RngCore;
use ring::aead;
use rustls::pki_types::ServerName;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use unify_db::{Database, PeerRecord};
use unify_identity::{derive_sas_code, LocalIdentity};
use unify_protocol::{v1, MAX_FRAME_BYTES, PROTOCOL_MAJOR, PROTOCOL_MINOR};
use unify_transfer::{staging::StagedFileWriter, sanitize_relative_path, sha256_bytes, CollisionPolicy};
use unify_sync::{CopyOutcome, SyncEntry, SyncReport};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use unify_transport::{
    build_tls_client_config, build_tls_server_config, cert_fingerprint, read_envelope,
    write_envelope, PinStore,
};
use unify_types::{GrantEpoch, OperationId, PeerId, TrustState, UnifyError};

/// User-facing networking availability state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvailabilityMode {
    /// Listening, discoverable, accepting authorized connections and pairing requests.
    Available,
    /// Listener stays bound but new incoming connections/pairing are refused.
    Paused,
    /// Listener stopped and outgoing requests disabled.
    Offline,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredPeer {
    pub temp_id: String,
    pub display_name: String,
    pub device_type: String,
    pub host: String,
    pub port: u16,
    pub last_seen_ms: i64,
    pub protocol_major: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum PairingDirection {
    Incoming,
    Outgoing,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingPairingView {
    pub request_id: String,
    pub direction: PairingDirection,
    pub remote_peer_id: String,
    pub remote_name: String,
    pub remote_device_type: String,
    pub remote_addr: String,
    /// Transcript-derived 6-digit Short Authentication String (SAS) verified on both devices.
    pub sas_code: String,
    pub expires_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthView {
    pub battery_percent: Option<u32>,
    pub charging: Option<bool>,
    pub storage_free_bytes: Option<u64>,
    pub storage_total_bytes: Option<u64>,
    pub sampled_at_ms: i64,
    pub stale_after_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrustedPeerView {
    pub peer_id: String,
    pub short_id: String,
    pub name: String,
    pub device_type: String,
    pub online: bool,
    pub last_endpoint: Option<String>,
    pub last_seen_ms: Option<i64>,
    pub grant_epoch: u64,
    pub supported_features: Vec<String>,
    pub allowed_native_actions: Vec<String>,
    pub health: Option<HealthView>,
    pub rtt_ms: Option<u64>,
    pub sync_destination: Option<String>,
}

/// Truthful capability matrix derived from local & remote device types.
/// Never advertises platform-restricted features for unsupported peer combinations.
pub fn supported_features_for_pair(local_type: &str, remote_type: &str) -> Vec<String> {
    let mut features = vec![
        "file_transfer".to_string(),
        "inbox_notes".to_string(),
        "clipboard_send".to_string(),
        "url_handoff".to_string(),
        "find_device".to_string(),
    ];
    let local_is_win = matches!(local_type, "desktop" | "laptop" | "windows");
    let remote_is_win = matches!(remote_type, "desktop" | "laptop" | "windows");
    let local_is_android = matches!(local_type, "phone" | "tablet" | "android");
    let remote_is_android = matches!(remote_type, "phone" | "tablet" | "android");

    if remote_is_android { features.extend(["android_screen_mirror".into(), "wireless_microphone".into()]); }
    if remote_is_win { features.push("windows_audio_stream".into()); }
    if remote_is_android { features.extend(["browse_contacts".to_string(), "communication_offer".to_string()]); }
    if local_is_win && remote_is_android {
        features.push("receive_notifications".to_string());
        features.push("extended_display_host_experimental".to_string());
        features.push("continuity_camera_receiver_conditional".to_string());
    }
    if local_is_android && remote_is_win {
        features.push("send_notifications".to_string());
        features.push("extended_display_receiver_experimental".to_string());
        features.push("continuity_camera_source_conditional".to_string());
        features.push("remote_controller".to_string());
    }
    features
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReceivedNoteView {
    pub message_id: String,
    pub body: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditEventView {
    pub module_id: String,
    pub action_code: String,
    pub outcome: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingHandoffView {
    pub activity_id: String,
    pub from_peer: String,
    pub from_name: String,
    pub url: String,
    pub expires_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForwardedNotificationView {
    pub notification_id: String,
    pub from_peer: String,
    pub from_name: String,
    pub app_label: String,
    pub title: String,
    pub preview: String,
    pub posted_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransferHistoryView {
    pub transfer_id: String,
    pub peer_name: String,
    pub direction: String,
    pub state: String,
    pub file_name: String,
    pub total_bytes: u64,
    pub committed_bytes: u64,
    pub updated_at_ms: i64,
    pub saved_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingCommunicationView {
    pub offer_id: String,
    pub from_peer: String,
    pub from_name: String,
    pub action: String,
    pub phone_number: String,
    pub body: String,
    pub expires_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuntimeSnapshot {
    pub running: bool,
    pub mode: AvailabilityMode,
    pub device_name: String,
    pub device_type: String,
    pub local_peer_id: String,
    pub local_short_id: String,
    pub local_port: u16,
    pub discovered_peers: Vec<DiscoveredPeer>,
    pub pending_pairings: Vec<PendingPairingView>,
    pub pending_handoffs: Vec<PendingHandoffView>,
    pub pending_communications: Vec<PendingCommunicationView>,
    pub media_sessions: Vec<MediaSessionView>,
    pub forwarded_notifications: Vec<ForwardedNotificationView>,
    pub transfers: Vec<TransferHistoryView>,
    pub trusted_peers: Vec<TrustedPeerView>,
    pub connected_peer_ids: Vec<String>,
    pub clipboard_paused: bool,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PeerEvent {
    StateChanged { mode: AvailabilityMode, port: u16 },
    PeerDiscovered { peer: DiscoveredPeer },
    PeerLost { temp_id: String },
    PairingRequested { pairing: PendingPairingView },
    PairingCompleted { peer_id: String, name: String, device_type: String },
    PairingFailed { request_id: String, reason: String },
    NoteReceived { message_id: String, from_peer: String, body: String },
    ClipboardReceived { from_peer: String, text: String },
    FileReceived { from_peer: String, file_name: String, saved_path: String, bytes: u64 },
    HandoffReceived { from_peer: String, url: String },
    RingReceived { from_peer: String, active: bool },
    NotificationReceived { from_peer: String, app_name: String, title: String, body: String },
    PeerConnected { peer_id: String, addr: String },
    PeerDisconnected { peer_id: String },
    PeerRevoked { peer_id: String },
}

/// Platform-owned execution request. Completion requires an actual handler result.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NativeActionRequest {
    pub request_id: String,
    pub from_peer: String,
    pub expires_at_ms: i64,
    pub action: NativeAction,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeAction {
    Ring { duration_seconds: u32, vibrate: bool },
    Clipboard { text: String },
    Media { command: String },
    Input { action: String, dx: i32, dy: i32 },
    GalleryDownload { item_id: String, download_id: String },
    ContactQuery { search: String, offset: u32 },
    SyncProviderProbe { root: String, relative_path: String, hash: String, size_bytes: u64 },
    SyncProviderCommit { root: String, relative_path: String, hash: String, size_bytes: u64, staged_path: String },
}

const NATIVE_FEATURES: &[&str] = &["ring", "clipboard", "handoff", "media", "notifications", "files", "health", "health_share", "gallery", "contacts", "communications", "input"];

const GALLERY_MAX_ITEMS: usize = 100_000;
const GALLERY_PAGE_SIZE: usize = 32;
const GALLERY_MAX_ORIGINAL_BYTES: u64 = 512 * 1024 * 1024;
const GALLERY_DOWNLOAD_TTL_MS: i64 = 5 * 60 * 1000;

fn valid_gallery_item(item: &v1::GalleryItem) -> bool {
    !item.item_id.is_empty() && item.item_id.len() <= 64 && item.item_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !item.display_name.is_empty() && item.display_name.len() <= 255 && item.album.len() <= 128
        && item.mime_type.len() <= 80 && (item.mime_type.starts_with("image/") || item.mime_type.starts_with("video/"))
        && item.thumbnail_jpeg_base64.len() <= 16_384
        && item.thumbnail_jpeg_base64.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

fn gallery_page(items: &[v1::GalleryItem], query: &v1::GalleryQuery) -> v1::GalleryPage {
    let search = query.search.to_lowercase();
    let photos = items.iter().filter(|item| item.mime_type.starts_with("image/")).count() as u32;
    let videos = items.len() as u32 - photos;
    let mut albums: Vec<_> = items.iter().map(|item| item.album.clone()).collect();
    albums.sort();
    albums.dedup();
    let matches: Vec<_> = items.iter().filter(|item| {
        (query.album.is_empty() || item.album == query.album)
            && (query.media_type.is_empty() || item.mime_type.starts_with(&query.media_type))
            && (search.is_empty() || item.display_name.to_lowercase().contains(&search) || item.album.to_lowercase().contains(&search))
    }).collect();
    let offset = (query.offset as usize).min(matches.len());
    let end = (offset + GALLERY_PAGE_SIZE).min(matches.len());
    v1::GalleryPage {
        items: matches[offset..end].iter().map(|item| (*item).clone()).collect(),
        total: matches.len() as u32, next_offset: end as u32, has_more: end < matches.len(), photos, videos, albums,
    }
}

impl NativeAction {
    fn feature(&self) -> &'static str {
        match self {
            Self::Ring { .. } => "ring",
            Self::Clipboard { .. } => "clipboard",
            Self::Media { .. } => "media",
            Self::Input { .. } => "input",
            Self::GalleryDownload { .. } => "gallery",
            Self::ContactQuery { .. } => "contacts",
            Self::SyncProviderProbe { .. } | Self::SyncProviderCommit { .. } => "sync_provider",
        }
    }
}

fn valid_phone_number(number: &str) -> bool {
    !number.is_empty() && number.len() <= 64 && number.bytes().any(|b| b.is_ascii_digit())
        && number.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b' ' | b'-' | b'(' | b')' | b'.'))
}

fn valid_contact_page(page: &v1::ContactPage, offset: u32) -> bool {
    page.entries.len() <= 32 && page.next_offset == offset.saturating_add(page.entries.len() as u32)
        && (!page.has_more || !page.entries.is_empty())
        && page.entries.iter().all(|entry| valid_phone_number(&entry.phone_number) && !entry.display_name.is_empty() && entry.display_name.len() <= 512)
}

fn valid_communication(offer: &v1::CommunicationOffer) -> bool {
    offer.offer_id.len() == 16 && valid_phone_number(&offer.phone_number) && offer.body.len() <= 4096
        && matches!(offer.action.as_str(), "dial" | "message") && (offer.action != "dial" || offer.body.is_empty())
}

fn visible_communications(st: &SharedState) -> Vec<PendingCommunicationView> {
    let now = Utc::now().timestamp_millis();
    st.pending_communications.iter().filter_map(|(id, (sender, offer))| {
        if st.mode != AvailabilityMode::Available || offer.expires_at_ms <= now { return None; }
        let peer = st.db.get_peer(sender).ok().flatten()?;
        if peer.trust_state != TrustState::Trusted || !native_permission(&st.db, &peer, "communications").unwrap_or(false) { return None; }
        Some(PendingCommunicationView { offer_id: id.clone(), from_peer: sender.to_hex(), from_name: peer.alias.unwrap_or(peer.reported_name), action: offer.action.clone(), phone_number: offer.phone_number.clone(), body: offer.body.clone(), expires_at_ms: offer.expires_at_ms })
    }).collect()
}

fn valid_media_command(command: &str) -> bool {
    matches!(command, "play_pause" | "next" | "prev" | "vol_up" | "vol_down" | "mute")
}

fn native_permission(db: &Database, peer: &PeerRecord, feature: &str) -> Result<bool, UnifyError> {
    db.has_active_grant(&peer.peer_id, &format!("native.{feature}"), None, "receive", Utc::now().timestamp_millis(), peer.grant_epoch)
}

struct PendingApproval {
    view: PendingPairingView,
    tx: Option<oneshot::Sender<bool>>,
}

struct IncomingFile {
    writer: StagedFileWriter,
    record_id: Vec<u8>,
    file_name: String,
    expected_hash: [u8; 32],
    total_bytes: u64,
    requested_gallery: bool,
    sync_destination: Option<SyncDestination>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SyncDestination {
    Filesystem(PathBuf),
    Provider(String),
}

struct SyncTransferGrant {
    destination: SyncDestination,
    entry: SyncEntry,
    expires_at_ms: i64,
}

const SYNC_MAX_FILE_BYTES: u64 = 16 * 1024 * 1024 * 1024;

fn validate_sync_entry(entry: &SyncEntry) -> Result<(), UnifyError> {
    if entry.path_key.len() > 1024 || entry.size_bytes > SYNC_MAX_FILE_BYTES { return Err(UnifyError::Quota("sync file exceeds supported limits".into())); }
    let relative = sanitize_relative_path(&entry.path_key)?;
    if relative.to_string_lossy().replace('\\', "/") != entry.path_key || relative.components().any(|part| part.as_os_str() == ".unify-staging") {
        return Err(UnifyError::InvalidArgument("invalid sync relative path".into()));
    }
    Ok(())
}

struct GalleryDownloadGrant {
    item_id: String,
    file_name: String,
    size_bytes: u64,
    expires_at_ms: i64,
}

impl GalleryDownloadGrant {
    fn from_item(item: &v1::GalleryItem) -> Result<Self, UnifyError> {
        if !valid_gallery_item(item) || item.size_bytes > GALLERY_MAX_ORIGINAL_BYTES {
            return Err(UnifyError::Quota("gallery original exceeds supported download size".into()));
        }
        let path = sanitize_relative_path(&item.display_name)?;
        if path.components().count() != 1 || path == Path::new(".unify-staging") {
            return Err(UnifyError::InvalidArgument("invalid gallery filename".into()));
        }
        Ok(Self {
            item_id: item.item_id.clone(), file_name: path.to_string_lossy().into_owned(), size_bytes: item.size_bytes,
            expires_at_ms: Utc::now().timestamp_millis() + GALLERY_DOWNLOAD_TTL_MS,
        })
    }

    fn matches_file(&self, name: &str, size: u64, now: i64) -> bool {
        self.expires_at_ms > now && self.file_name == name && size <= GALLERY_MAX_ORIGINAL_BYTES
            && (self.size_bytes == 0 || self.size_bytes == size)
    }
}

const ROUTE_HINT_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;

fn local_record_key(identity: &LocalIdentity, label: &[u8]) -> Result<aead::LessSafeKey, UnifyError> {
    let hkdf = hkdf::Hkdf::<Sha256>::new(Some(b"unify-route-at-rest-v1"), &identity.key_der);
    let mut key = [0u8; 32];
    hkdf.expand(label, &mut key).map_err(|_| UnifyError::TransientIo("route key derivation failed".into()))?;
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &key).map_err(|_| UnifyError::TransientIo("route key initialization failed".into()))?;
    Ok(aead::LessSafeKey::new(key))
}

fn save_route(st: &SharedState, peer_id: PeerId, address: &str, now: i64) -> Result<(), UnifyError> {
    let endpoint = address.parse::<std::net::SocketAddr>().map_err(|_| UnifyError::InvalidArgument("route must be a socket address".into()))?;
    if endpoint.ip().is_unspecified() || endpoint.ip().is_multicast() || endpoint.port() == 0 {
        return Err(UnifyError::InvalidArgument("invalid route endpoint".into()));
    }
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce);
    let mut sealed = endpoint.to_string().into_bytes();
    local_record_key(&st.identity, b"encrypted peer route")?.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(peer_id.as_bytes()), &mut sealed)
        .map_err(|_| UnifyError::TransientIo("route encryption failed".into()))?;
    let mut encrypted = Vec::with_capacity(12 + sealed.len());
    encrypted.extend_from_slice(&nonce);
    encrypted.extend_from_slice(&sealed);
    st.db.save_authenticated_route(&peer_id, &encrypted, now, now + ROUTE_HINT_TTL_MS)
}

fn load_route(identity: &LocalIdentity, peer_id: PeerId, encrypted: &[u8]) -> Option<String> {
    let nonce: [u8; 12] = encrypted.get(..12)?.try_into().ok()?;
    let mut sealed = encrypted.get(12..)?.to_vec();
    let plain = local_record_key(identity, b"encrypted peer route").ok()?.open_in_place(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(peer_id.as_bytes()), &mut sealed).ok()?;
    let endpoint = std::str::from_utf8(plain).ok()?.parse::<std::net::SocketAddr>().ok()?;
    if endpoint.ip().is_unspecified() || endpoint.ip().is_multicast() || endpoint.port() == 0 { return None; }
    Some(endpoint.to_string())
}

fn sync_destination(st: &SharedState, peer_id: PeerId) -> Option<SyncDestination> {
    let encrypted = st.db.sync_destination(&peer_id).ok().flatten()?;
    let nonce: [u8; 12] = encrypted.get(..12)?.try_into().ok()?;
    let mut sealed = encrypted.get(12..)?.to_vec();
    let plain = local_record_key(&st.identity, b"encrypted sync destination").ok()?.open_in_place(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(peer_id.as_bytes()), &mut sealed).ok()?;
    let handle = std::str::from_utf8(plain).ok()?;
    if let Some(root) = handle.strip_prefix("saf:") { return Some(SyncDestination::Provider(root.to_string())); }
    let path = PathBuf::from(handle);
    if !path.is_dir() || path.canonicalize().ok()? != path { return None; }
    Some(SyncDestination::Filesystem(path))
}

fn handoff_aad(peer_id: PeerId, activity_id: &[u8]) -> Vec<u8> {
    [peer_id.as_bytes().as_slice(), activity_id].concat()
}

fn encrypt_handoff(identity: &LocalIdentity, peer_id: PeerId, activity_id: &[u8], url: &str) -> Result<Vec<u8>, UnifyError> {
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce);
    let mut sealed = url.as_bytes().to_vec();
    local_record_key(identity, b"encrypted handoff")?.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(handoff_aad(peer_id, activity_id)), &mut sealed).map_err(|_| UnifyError::TransientIo("handoff encryption failed".into()))?;
    Ok([nonce.as_slice(), sealed.as_slice()].concat())
}

fn decrypt_handoff(identity: &LocalIdentity, record: &unify_db::StoredHandoff) -> Option<String> {
    let nonce = record.encrypted_descriptor.get(..12)?.try_into().ok()?;
    let mut sealed = record.encrypted_descriptor.get(12..)?.to_vec();
    let plain = local_record_key(identity, b"encrypted handoff").ok()?.open_in_place(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(handoff_aad(record.peer_id, &record.activity_id)), &mut sealed).ok()?;
    let url = std::str::from_utf8(plain).ok()?;
    is_safe_handoff_url(url).then(|| url.to_string())
}

fn visible_handoffs(st: &SharedState) -> Vec<PendingHandoffView> {
    st.db.pending_handoffs(Utc::now().timestamp_millis()).unwrap_or_default().into_iter().filter_map(|record| {
        let peer = st.db.get_peer(&record.peer_id).ok().flatten()?;
        if peer.trust_state != TrustState::Trusted || !native_permission(&st.db, &peer, "handoff").unwrap_or(false) { return None; }
        let url = decrypt_handoff(&st.identity, &record)?;
        Some(PendingHandoffView { activity_id: hex::encode(&record.activity_id), from_peer: record.peer_id.to_hex(), from_name: peer.alias.unwrap_or(peer.reported_name), url, expires_at_ms: record.expires_at })
    }).collect()
}

fn notification_preview(identity: &LocalIdentity, record: &unify_db::StoredNotification) -> Option<(String, String)> {
    let encrypted = record.encrypted_preview.as_ref()?;
    let nonce = encrypted.get(..12)?.try_into().ok()?;
    let mut sealed = encrypted.get(12..)?.to_vec();
    let plain = local_record_key(identity, b"encrypted notification").ok()?.open_in_place(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(handoff_aad(record.peer_id, &record.notification_id)), &mut sealed).ok()?;
    serde_json::from_slice(plain).ok()
}

fn visible_notifications(st: &SharedState) -> Vec<ForwardedNotificationView> {
    st.db.forwarded_notifications(Utc::now().timestamp_millis()).unwrap_or_default().into_iter().filter_map(|record| {
        let peer = st.db.get_peer(&record.peer_id).ok().flatten()?;
        if peer.trust_state != TrustState::Trusted || !native_permission(&st.db, &peer, "notifications").unwrap_or(false) { return None; }
        let (title, preview) = notification_preview(&st.identity, &record)?;
        Some(ForwardedNotificationView { notification_id: hex::encode(&record.notification_id), from_peer: record.peer_id.to_hex(), from_name: peer.alias.unwrap_or(peer.reported_name), app_label: record.app_label, title, preview, posted_at_ms: record.posted_at })
    }).collect()
}

struct SharedState {
    mode: AvailabilityMode,
    device_name: String,
    device_type: String,
    local_port: u16,
    receive_dir: PathBuf,
    identity: LocalIdentity,
    db: Database,
    pins: PinStore,
    discovered: HashMap<String, DiscoveredPeer>,
    peer_endpoints: HashMap<PeerId, String>,
    route_last_saved: HashMap<PeerId, i64>,
    connected_peers: HashMap<PeerId, i64>,
    peer_rtt: HashMap<PeerId, u64>,
    local_health: Option<v1::HealthSnapshot>,
    gallery_catalogs: HashMap<PeerId, Vec<v1::GalleryItem>>,
    pending_communications: HashMap<String, (PeerId, v1::CommunicationOffer)>,
    media: media::MediaHub,
    seen_communication_offers: HashMap<String, i64>,
    incoming_gallery_downloads: HashMap<(PeerId, Vec<u8>), GalleryDownloadGrant>,
    outgoing_gallery_downloads: HashMap<(PeerId, Vec<u8>), GalleryDownloadGrant>,
    incoming_sync_grants: HashMap<(PeerId, Vec<u8>), SyncTransferGrant>,
    last_health_send: HashMap<PeerId, i64>,
    pending_pairings: HashMap<String, PendingApproval>,
    incoming_files: HashMap<(PeerId, Vec<u8>), Arc<Mutex<Option<IncomingFile>>>>,
    pending_native_actions: HashMap<String, oneshot::Sender<Result<String, UnifyError>>>,
    cancelled_transfers: std::collections::HashSet<Vec<u8>>,
    last_error: Option<String>,
}

impl SharedState {
    fn expire_gallery_downloads(&mut self, now: i64) {
        let expired: Vec<_> = self.incoming_gallery_downloads.iter().filter(|(_, grant)| grant.expires_at_ms <= now).map(|(key, _)| key.clone()).collect();
        for key in expired {
            self.incoming_gallery_downloads.remove(&key);
            let _ = self.db.update_file_transfer(&key.1, None, "expired", None);
        }
        self.outgoing_gallery_downloads.retain(|_, grant| grant.expires_at_ms > now);
        self.incoming_sync_grants.retain(|_, grant| grant.expires_at_ms > now);
    }
}

/// Decentralized, symmetric peer-to-peer runtime shared by Windows and Android.
/// Every device acts simultaneously as listener, discoverer, pairing initiator/responder,
/// and bidirectional feature peer — no central server required.
#[derive(Clone)]
pub struct PeerRuntime {
    inner: Arc<Mutex<SharedState>>,
    event_tx: broadcast::Sender<PeerEvent>,
    shutdown_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
    listener_task: Arc<Mutex<Option<JoinHandle<()>>>>,
    heartbeat_task: Arc<Mutex<Option<JoinHandle<()>>>>,
    native_tx: mpsc::Sender<NativeActionRequest>,
    native_rx: Arc<Mutex<mpsc::Receiver<NativeActionRequest>>>,
    transfer_commit_lock: Arc<Mutex<()>>,
    /// Persistent pooled mutual-TLS 1.3 streams reused for low-latency input & stylus commands
    /// (avoids a full TCP+TLS handshake on every mouse move or pen sample).
    input_streams: Arc<tokio::sync::Mutex<HashMap<PeerId, Arc<tokio::sync::Mutex<tokio_rustls::client::TlsStream<TcpStream>>>>>>,
}

impl PeerRuntime {
    /// Create a persistent runtime backed by SQLite + saved identity on disk.
    pub fn open(
        db_path: &Path,
        device_name: impl Into<String>,
        device_type: impl Into<String>,
        receive_dir: PathBuf,
    ) -> Result<Self, UnifyError> {
        let device_name = device_name.into();
        let device_type = device_type.into();
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| UnifyError::TransientIo(format!("create db dir failed: {e}")))?;
            }
        }
        fs::create_dir_all(&receive_dir)
            .map_err(|e| UnifyError::TransientIo(format!("create receive dir failed: {e}")))?;
        let identity_path = db_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("identity.json");
        let identity = LocalIdentity::load_or_generate(&identity_path, &device_name)?;
        let db = Database::open(db_path)?;
        Self::from_parts(identity, db, device_name, device_type, receive_dir)
    }

    /// Create an isolated in-memory runtime for automated tests.
    pub fn open_in_memory(
        device_name: impl Into<String>,
        device_type: impl Into<String>,
        receive_dir: PathBuf,
    ) -> Result<Self, UnifyError> {
        let device_name = device_name.into();
        let device_type = device_type.into();
        fs::create_dir_all(&receive_dir)
            .map_err(|e| UnifyError::TransientIo(format!("create receive dir failed: {e}")))?;
        let identity = LocalIdentity::generate(&device_name)?;
        let db = Database::open_in_memory()?;
        Self::from_parts(identity, db, device_name, device_type, receive_dir)
    }

    fn from_parts(
        identity: LocalIdentity,
        db: Database,
        device_name: String,
        device_type: String,
        receive_dir: PathBuf,
    ) -> Result<Self, UnifyError> {
        let pins = PinStore::new();
        db.interrupt_unfinished_transfers()?;
        let mut peer_endpoints = HashMap::new();
        let mut route_last_saved = HashMap::new();
        // Reload all trusted peer certificate pins from persistent SQLite storage.
        for peer in db.list_trusted_peers()? {
            if !peer.public_key.is_empty() {
                pins.allow_cert_der(&peer.public_key);
                if let Some(encrypted) = db.authenticated_route(&peer.peer_id, Utc::now().timestamp_millis())? {
                    if let Some(endpoint) = load_route(&identity, peer.peer_id, &encrypted) {
                        peer_endpoints.insert(peer.peer_id, endpoint);
                        route_last_saved.insert(peer.peer_id, Utc::now().timestamp_millis());
                    }
                }
            }
        }
        let (event_tx, _) = broadcast::channel(256);
        let (native_tx, native_rx) = mpsc::channel(64);
        Ok(Self {
            inner: Arc::new(Mutex::new(SharedState {
                mode: AvailabilityMode::Offline,
                device_name,
                device_type,
                local_port: 0,
                receive_dir,
                identity,
                db,
                pins,
                discovered: HashMap::new(),
                peer_endpoints,
                route_last_saved,
                connected_peers: HashMap::new(),
                peer_rtt: HashMap::new(),
                local_health: None,
                gallery_catalogs: HashMap::new(),
                pending_communications: HashMap::new(),
                media: media::MediaHub::default(),
                seen_communication_offers: HashMap::new(),
                incoming_gallery_downloads: HashMap::new(),
                outgoing_gallery_downloads: HashMap::new(),
                incoming_sync_grants: HashMap::new(),
                last_health_send: HashMap::new(),
                pending_pairings: HashMap::new(),
                incoming_files: HashMap::new(),
                pending_native_actions: HashMap::new(),
                cancelled_transfers: std::collections::HashSet::new(),
                last_error: None,
            })),
            event_tx,
            shutdown_tx: Arc::new(Mutex::new(None)),
            listener_task: Arc::new(Mutex::new(None)),
            heartbeat_task: Arc::new(Mutex::new(None)),
            native_tx,
            native_rx: Arc::new(Mutex::new(native_rx)),
            transfer_commit_lock: Arc::new(Mutex::new(())),
            input_streams: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        })
    }

    pub fn try_take_native_action(&self) -> Option<NativeActionRequest> {
        let mut receiver = self.native_rx.lock().unwrap();
        while let Ok(request) = receiver.try_recv() {
            if request.expires_at_ms <= Utc::now().timestamp_millis() {
                continue;
            }
            let trusted = hex::decode(&request.from_peer).ok()
                .and_then(|bytes| PeerId::from_bytes(&bytes).ok())
                .is_some_and(|id| {
                    let st = self.inner.lock().unwrap();
                    st.mode == AvailabilityMode::Available && (request.action.feature() != "clipboard" || !st.db.clipboard_paused().unwrap_or(true)) && st.db.get_peer(&id).ok().flatten().is_some_and(|peer| peer.trust_state == TrustState::Trusted && Self::native_action_allowed(&st, &peer, &request.action).unwrap_or(false))
                });
            if trusted {
                return Some(request);
            }
            self.complete_native_action(&request.request_id, Err(UnifyError::Untrusted("native action no longer authorized".into())));
        }
        None
    }

    pub fn complete_native_action(&self, request_id: &str, result: Result<(), UnifyError>) -> bool {
        self.complete_native_action_value(request_id, result.map(|()| "ok".into()))
    }

    pub fn complete_native_action_value(&self, request_id: &str, result: Result<String, UnifyError>) -> bool {
        let sender = self.inner.lock().unwrap().pending_native_actions.remove(request_id);
        sender.is_some_and(|sender| sender.send(result).is_ok())
    }

    fn native_action_allowed(st: &SharedState, peer: &PeerRecord, action: &NativeAction) -> Result<bool, UnifyError> {
        match action {
            NativeAction::SyncProviderProbe { root, .. } | NativeAction::SyncProviderCommit { root, .. } => {
                Ok(sync_destination(st, peer.peer_id) == Some(SyncDestination::Provider(root.clone())))
            }
            _ => native_permission(&st.db, peer, action.feature()),
        }
    }

    async fn execute_native_action(&self, sender_id: PeerId, action: NativeAction) -> Result<(), UnifyError> {
        self.execute_native_action_value(sender_id, action).await.map(|_| ())
    }

    async fn execute_native_action_value(&self, sender_id: PeerId, action: NativeAction) -> Result<String, UnifyError> {
        {
            let st = self.inner.lock().unwrap();
            let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
            if action.feature() == "clipboard" && st.db.clipboard_paused()? {
                return Err(UnifyError::PermissionRequired("receiving clipboard is paused".into()));
            }
            if !Self::native_action_allowed(&st, &peer, &action)? {
                return Err(UnifyError::PermissionRequired(format!("allow {} from this peer on the receiving device", action.feature())));
            }
        }
        let timeout_seconds = if action.feature() == "sync_provider" { 120 } else { 5 };
        let request_id = OperationId::new().0.to_string();
        let (tx, rx) = oneshot::channel();
        self.inner.lock().unwrap().pending_native_actions.insert(request_id.clone(), tx);
        let request = NativeActionRequest {
            request_id: request_id.clone(),
            from_peer: sender_id.to_hex(),
            expires_at_ms: Utc::now().timestamp_millis() + timeout_seconds as i64 * 1000,
            action,
        };
        if self.native_tx.try_send(request).is_err() {
            self.inner.lock().unwrap().pending_native_actions.remove(&request_id);
            return Err(UnifyError::Busy("native action queue unavailable".into()));
        }
        let result = tokio::time::timeout(std::time::Duration::from_secs(timeout_seconds), rx).await;
        self.inner.lock().unwrap().pending_native_actions.remove(&request_id);
        match result {
            Ok(Ok(result)) => result,
            _ => Err(UnifyError::OsRestricted("platform action was not confirmed".into())),
        }
    }

    pub fn native_feature_authorized(&self, sender: PeerId, feature: &str) -> bool {
        let st = self.inner.lock().unwrap();
        st.mode == AvailabilityMode::Available && st.db.get_peer(&sender).ok().flatten().is_some_and(|peer| peer.trust_state == TrustState::Trusted && native_permission(&st.db, &peer, feature).unwrap_or(false))
    }

    /// Atomically revalidate and consume an offer when the local user accepts or declines.
    pub fn take_communication_offer(&self, offer_id: &str, accepted: bool) -> Result<PendingCommunicationView, UnifyError> {
        let mut st = self.inner.lock().unwrap();
        let offer = visible_communications(&st).into_iter().find(|offer| offer.offer_id == offer_id)
            .ok_or_else(|| UnifyError::NotFound("communication offer expired or withdrawn".into()))?;
        st.pending_communications.remove(offer_id);
        let _ = st.db.record_audit(None, "m06.communications", "offer_resolved", if accepted { "accepted" } else { "declined" }, None);
        Ok(offer)
    }

    /// Revalidate a pending URL immediately before opening it on this device.
    pub fn handoff_url(&self, activity_id: &str) -> Result<String, UnifyError> {
        let st = self.inner.lock().unwrap();
        visible_handoffs(&st).into_iter().find(|offer| offer.activity_id == activity_id).map(|offer| offer.url)
            .ok_or_else(|| UnifyError::NotFound("handoff is no longer available".into()))
    }

    pub fn resolve_handoff(&self, activity_id: &str, opened: bool) -> Result<(), UnifyError> {
        let id = hex::decode(activity_id).map_err(|_| UnifyError::InvalidArgument("invalid handoff identifier".into()))?;
        let st = self.inner.lock().unwrap();
        if !visible_handoffs(&st).iter().any(|offer| offer.activity_id == activity_id) { return Err(UnifyError::NotFound("handoff is no longer available".into())); }
        if !st.db.resolve_handoff(&id, if opened { "opened" } else { "declined" }, Utc::now().timestamp_millis())? { return Err(UnifyError::NotFound("handoff already resolved".into())); }
        Ok(())
    }

    pub fn update_local_health(&self, battery: Option<u32>, charging: bool, storage: Option<(u64, u64)>) {
        let mut st = self.inner.lock().unwrap();
        let battery = battery.filter(|pct| *pct <= 100);
        let storage = storage.filter(|(free, total)| *total > 0 && free <= total);
        st.local_health = Some(v1::HealthSnapshot {
            online: true, has_battery: battery.is_some(), battery_percent: battery.unwrap_or(0), charging,
            has_storage: storage.is_some(), storage_free_bytes: storage.map(|(free, _)| free).unwrap_or(0),
            storage_total_bytes: storage.map(|(_, total)| total).unwrap_or(0), route_label: String::new(), rtt_ms: 0,
        });
    }

    pub async fn publish_local_health(&self, peer_id: PeerId) -> Result<(), UnifyError> {
        let sample = self.inner.lock().unwrap().local_health.clone().ok_or_else(|| UnifyError::Unsupported("local health sample unavailable".into()))?;
        self.send_health(peer_id, sample).await
    }

    async fn maybe_publish_health(&self, peer_id: PeerId) {
        let should_send = {
            let mut st = self.inner.lock().unwrap();
            let now = Utc::now().timestamp_millis();
            let allowed = st.db.get_peer(&peer_id).ok().flatten().is_some_and(|peer| native_permission(&st.db, &peer, "health_share").unwrap_or(false));
            let ready = allowed && st.local_health.is_some() && !st.last_health_send.get(&peer_id).is_some_and(|last| now - last < 60_000);
            if ready { st.last_health_send.insert(peer_id, now); }
            ready
        };
        if should_send { let _ = tokio::time::timeout(std::time::Duration::from_secs(5), self.publish_local_health(peer_id)).await; }
    }

    pub fn set_clipboard_paused(&self, paused: bool) -> Result<(), UnifyError> {
        self.inner.lock().unwrap().db.set_clipboard_paused(paused)
    }

    pub fn set_native_permission(&self, peer_id: PeerId, feature: &str, enabled: bool) -> Result<(), UnifyError> {
        if !NATIVE_FEATURES.contains(&feature) {
            return Err(UnifyError::InvalidArgument("unknown native feature".into()));
        }
        let mut st = self.inner.lock().unwrap();
        st.db.set_native_permission(&peer_id, &format!("native.{feature}"), enabled)?;
        if feature == "communications" && !enabled { st.pending_communications.retain(|_, (sender, _)| *sender != peer_id); }
        if feature == "gallery" && !enabled {
            st.gallery_catalogs.remove(&peer_id);
            st.outgoing_gallery_downloads.retain(|(peer, _), _| *peer != peer_id);
        }
        Ok(())
    }

    /// Replace the exact, platform-selected gallery for a single trusted recipient.
    /// Entries contain opaque IDs and metadata only, never a path or content URI.
    pub fn set_shared_gallery(&self, peer_id: PeerId, mut items: Vec<v1::GalleryItem>) -> Result<(), UnifyError> {
        if items.len() > GALLERY_MAX_ITEMS || items.iter().any(|item| !valid_gallery_item(item)) {
            return Err(UnifyError::InvalidArgument("invalid or oversized gallery selection".into()));
        }
        let mut ids = std::collections::HashSet::new();
        if items.iter().any(|item| !ids.insert(&item.item_id)) {
            return Err(UnifyError::InvalidArgument("duplicate gallery item IDs".into()));
        }
        let mut st = self.inner.lock().unwrap();
        let peer = st.db.get_peer(&peer_id)?.filter(|peer| peer.trust_state == TrustState::Trusted)
            .ok_or_else(|| UnifyError::Untrusted("unknown gallery recipient".into()))?;
        if !native_permission(&st.db, &peer, "gallery")? {
            return Err(UnifyError::PermissionRequired("enable gallery sharing for this device".into()));
        }
        items.sort_by(|a, b| b.added_at_ms.cmp(&a.added_at_ms).then_with(|| a.item_id.cmp(&b.item_id)));
        st.outgoing_gallery_downloads.retain(|(peer, _), _| *peer != peer_id);
        st.gallery_catalogs.insert(peer_id, items);
        Ok(())
    }

    /// Set or remove the local folder a specific peer may synchronize into.
    pub fn set_sync_destination(&self, peer_id: PeerId, destination: Option<&Path>) -> Result<(), UnifyError> {
        let handle = if let Some(path) = destination {
            let path = path.canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            if !path.is_dir() { return Err(UnifyError::InvalidArgument("sync destination must be a folder".into())); }
            Some(path.to_str().ok_or_else(|| UnifyError::InvalidArgument("unsupported folder path".into()))?.to_string())
        } else { None };
        self.set_sync_destination_handle(peer_id, handle)
    }

    pub fn set_sync_provider(&self, peer_id: PeerId, root: Option<&str>) -> Result<(), UnifyError> {
        if root.is_some_and(|root| !root.starts_with("content://") || root.len() > 4096) {
            return Err(UnifyError::InvalidArgument("invalid document tree".into()));
        }
        self.set_sync_destination_handle(peer_id, root.map(|root| format!("saf:{root}")))
    }

    pub fn sync_provider_authorized(&self, peer_id: PeerId, root: &str) -> bool {
        let st = self.inner.lock().unwrap();
        st.mode == AvailabilityMode::Available && sync_destination(&st, peer_id) == Some(SyncDestination::Provider(root.to_string()))
    }

    fn set_sync_destination_handle(&self, peer_id: PeerId, handle: Option<String>) -> Result<(), UnifyError> {
        let mut st = self.inner.lock().unwrap();
        let encrypted = if let Some(handle) = handle {
            let mut nonce = [0u8; 12];
            rand::thread_rng().fill_bytes(&mut nonce);
            let mut sealed = handle.into_bytes();
            local_record_key(&st.identity, b"encrypted sync destination")?.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(peer_id.as_bytes()), &mut sealed).map_err(|_| UnifyError::TransientIo("sync destination encryption failed".into()))?;
            Some([nonce.as_slice(), sealed.as_slice()].concat())
        } else { None };
        st.db.set_sync_destination(&peer_id, encrypted.as_deref())?;
        st.incoming_sync_grants.retain(|(peer, _), _| *peer != peer_id);
        Ok(())
    }

    pub fn subscribe(&self) -> broadcast::Receiver<PeerEvent> {
        self.event_tx.subscribe()
    }

    pub fn local_peer_id(&self) -> PeerId {
        self.inner.lock().unwrap().identity.peer_id
    }

    pub fn local_port(&self) -> u16 {
        self.inner.lock().unwrap().local_port
    }

    pub fn availability(&self) -> AvailabilityMode {
        self.inner.lock().unwrap().mode
    }

    /// Generate a versioned, expiring QR bootstrap payload containing NO private keys
    /// or reusable secrets. Scanning starts a normal SAS-verified pairing handshake.
    pub fn qr_bootstrap_json(&self, host: &str, ttl_secs: i64) -> Result<String, UnifyError> {
        let st = self.inner.lock().unwrap();
        let payload = unify_discovery::QrBootstrapPayload {
            version: 2,
            peer_id: st.identity.peer_id.to_hex(),
            certificate_fingerprint: cert_fingerprint(&rustls::pki_types::CertificateDer::from(st.identity.cert_der.as_slice())).to_hex(),
            display_name: st.device_name.clone(),
            device_type: st.device_type.clone(),
            host: host.trim().to_string(),
            port: st.local_port,
            expires_at_ms: Utc::now().timestamp_millis() + ttl_secs.clamp(30, 600) * 1000,
        };
        unify_discovery::encode_qr_bootstrap(&payload)
    }

    /// Classify a transport/pairing error into a user-actionable diagnostic message.
    /// Never recommends disabling the firewall or bypassing OS permissions.
    pub fn classify_error(err: &UnifyError) -> String {
        match err {
            UnifyError::Offline(detail) => format!(
                "Peer unreachable on local network ({detail}). Verify both devices are on the same Wi-Fi (not a guest/isolated network) and Unify is Available."
            ),
            UnifyError::Untrusted(detail) => format!(
                "Authentication failed ({detail}). Confirm the 6-digit verification code on both devices before trusting."
            ),
            UnifyError::Revoked(detail) => format!(
                "Access revoked ({detail}). This device was removed and must be re-paired explicitly."
            ),
            UnifyError::Expired(detail) => format!(
                "Request expired ({detail}). Send a fresh pairing request."
            ),
            UnifyError::PermissionRequired(detail) => format!(
                "Permission required ({detail}). Open Device Details → Permissions on the receiving device to grant this Unify capability, or allow the requested OS permission in Settings."
            ),
            UnifyError::VersionMismatch(detail) => format!(
                "Protocol incompatibility ({detail}). Update Unify to matching versions on both devices."
            ),
            other => other.to_string(),
        }
    }

    /// Start the symmetric mutual-TLS 1.3 TCP listener on `bind_addr` (e.g. `"0.0.0.0:0"`).
    pub async fn start(&self, bind_addr: &str) -> Result<u16, UnifyError> {
        self.stop().await;

        let listener = TcpListener::bind(bind_addr).await.map_err(|e| {
            let msg = format!("listener bind {bind_addr} failed: {e}");
            if let Ok(mut st) = self.inner.lock() {
                st.last_error = Some(msg.clone());
            }
            UnifyError::TransientIo(msg)
        })?;
        let port = listener
            .local_addr()
            .map_err(|e| UnifyError::TransientIo(format!("local_addr failed: {e}")))?
            .port();

        let (identity, pins) = {
            let mut st = self.inner.lock().unwrap();
            st.local_port = port;
            st.mode = AvailabilityMode::Available;
            st.last_error = None;
            (st.identity.clone(), st.pins.clone())
        };

        // Transport accepts TLS handshakes from both pinned peers and unpinned pairing attempts;
        // every non-pairing envelope is strictly gated by `pins.is_pinned(peer_cert)` + SQLite trust state.
        let server_cfg = build_tls_server_config(&identity, pins, true)?;
        let acceptor = TlsAcceptor::from(server_cfg);
        let (shut_tx, mut shut_rx) = watch::channel(false);
        let heartbeat_shutdown = shut_tx.subscribe();
        *self.shutdown_tx.lock().unwrap() = Some(shut_tx);
        let heartbeat_runtime = self.clone();
        *self.heartbeat_task.lock().unwrap() = Some(tokio::spawn(async move {
            heartbeat_runtime.run_heartbeats(heartbeat_shutdown).await;
        }));

        let rt = self.clone();
        let handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shut_rx.changed() => {
                        if *shut_rx.borrow() {
                            break;
                        }
                    }
                    res = listener.accept() => {
                        match res {
                            Ok((tcp, remote_addr)) => {
                                if rt.availability() != AvailabilityMode::Available {
                                    drop(tcp);
                                    continue;
                                }
                                let acceptor = acceptor.clone();
                                let rt_conn = rt.clone();
                                tokio::spawn(async move {
                                    if let Err(err) = rt_conn.handle_incoming(acceptor, tcp, remote_addr.to_string()).await {
                                        tracing::debug!(?err, %remote_addr, "incoming peer session ended");
                                    }
                                });
                            }
                            Err(e) => {
                                tracing::warn!(?e, "listener accept error");
                                if let Ok(mut st) = rt.inner.lock() {
                                    st.last_error = Some(format!("accept error: {e}"));
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                            }
                        }
                    }
                }
            }
        });
        *self.listener_task.lock().unwrap() = Some(handle);
        let _ = self.event_tx.send(PeerEvent::StateChanged {
            mode: AvailabilityMode::Available,
            port,
        });

        // Start native RFC 6762 mDNS advertisement & discovery on non-loopback binds
        // so Windows and Android peers discover each other automatically with zero manual IP entry.
        if !cfg!(target_os = "android") && !bind_addr.starts_with("127.") {
            let (dev_name, dev_type, short_id) = {
                let st = self.inner.lock().unwrap();
                (
                    st.device_name.clone(),
                    st.device_type.clone(),
                    st.identity.peer_id.short_hex(),
                )
            };
            let inst_label = format!("Unify-{dev_name}-{short_id}");
            let platform = if cfg!(target_os = "windows") {
                "windows"
            } else if cfg!(target_os = "android") {
                "android"
            } else {
                "other"
            };
            let rt_mdns = self.clone();
            let shut_rx_mdns = self
                .shutdown_tx
                .lock()
                .unwrap()
                .as_ref()
                .expect("shutdown channel set")
                .subscribe();
            unify_discovery::spawn_mdns_loop(
                inst_label,
                dev_name,
                dev_type,
                platform.to_string(),
                port,
                Arc::new(move |peer| {
                    rt_mdns.register_discovered(DiscoveredPeer {
                        temp_id: peer.instance_name,
                        display_name: peer.display_name,
                        device_type: peer.device_type,
                        host: peer.host.to_string(),
                        port: peer.port,
                        last_seen_ms: Utc::now().timestamp_millis(),
                        protocol_major: PROTOCOL_MAJOR,
                    });
                }),
                shut_rx_mdns,
            );
        }
        Ok(port)
    }

    async fn run_heartbeats(&self, mut shutdown: watch::Receiver<bool>) {
        let mut interval = tokio::time::interval_at(tokio::time::Instant::now() + std::time::Duration::from_secs(3), std::time::Duration::from_secs(15));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = shutdown.changed() => break,
                _ = interval.tick() => {
                    let peers = {
                        let mut st = self.inner.lock().unwrap();
                        let _ = st.db.expire_handoffs(Utc::now().timestamp_millis());
                        let _ = st.db.expire_notifications(Utc::now().timestamp_millis());
                        st.expire_gallery_downloads(Utc::now().timestamp_millis());
                        if st.mode != AvailabilityMode::Available { continue; }
                        st.db.list_trusted_peers().unwrap_or_default().into_iter().map(|p| p.peer_id).collect::<Vec<_>>()
                    };
                    for batch in peers.chunks(8) {
                        let mut probes = tokio::task::JoinSet::new();
                        for &peer_id in batch {
                            let rt = self.clone();
                            probes.spawn(async move {
                                let started = Utc::now().timestamp_millis();
                                let result = tokio::time::timeout(std::time::Duration::from_secs(8), rt.ping_peer(peer_id)).await;
                                if matches!(result, Ok(Ok(()))) { rt.maybe_publish_health(peer_id).await; }
                                else {
                                    let mut st = rt.inner.lock().unwrap();
                                    if st.connected_peers.get(&peer_id).is_some_and(|seen| *seen <= started) {
                                        st.connected_peers.remove(&peer_id);
                                        let _ = rt.event_tx.send(PeerEvent::PeerDisconnected { peer_id: peer_id.to_hex() });
                                    }
                                }
                            });
                        }
                        while probes.join_next().await.is_some() {}
                    }
                }
            }
        }
    }

    /// Stop the listener cleanly and mark the runtime offline.
    pub async fn stop(&self) {
        if let Some(tx) = self.shutdown_tx.lock().unwrap().take() {
            let _ = tx.send(true);
        }
        let heartbeat = self.heartbeat_task.lock().unwrap().take();
        if let Some(task) = heartbeat { task.abort(); let _ = task.await; }
        let handle = self.listener_task.lock().unwrap().take();
        if let Some(h) = handle {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), h).await;
        }
        let mut st = self.inner.lock().unwrap();
        st.mode = AvailabilityMode::Offline;
        st.local_port = 0;
        st.connected_peers.clear();
        st.peer_rtt.clear();
        st.gallery_catalogs.clear();
        st.pending_communications.clear();
        st.media.stop_all();
        for (_, id) in st.incoming_gallery_downloads.keys() { let _ = st.db.update_file_transfer(id, None, "interrupted", None); }
        st.incoming_gallery_downloads.clear();
        st.outgoing_gallery_downloads.clear();
        st.incoming_sync_grants.clear();
        st.pending_native_actions.clear();
        let _ = self.event_tx.send(PeerEvent::StateChanged {
            mode: AvailabilityMode::Offline,
            port: 0,
        });
    }

    /// Switch availability mode without tearing down persistent trust state.
    pub fn set_availability(&self, mode: AvailabilityMode) {
        let port = {
            let mut st = self.inner.lock().unwrap();
            st.mode = mode;
            if mode != AvailabilityMode::Available {
                st.connected_peers.clear();
                st.peer_rtt.clear();
                st.pending_communications.clear();
                st.media.stop_all();
            }
            st.local_port
        };
        let _ = self.event_tx.send(PeerEvent::StateChanged { mode, port });
    }

    /// Register or refresh a peer discovered via mDNS/DNS-SD or local announcement.
    pub fn register_discovered(&self, peer: DiscoveredPeer) {
        // Ignore loopback/unspecified advertised addresses for safety.
        let host = peer.host.trim();
        if host.is_empty() || host == "0.0.0.0" || peer.port == 0 {
            return;
        }
        {
            let mut st = self.inner.lock().unwrap();
            st.discovered.insert(peer.temp_id.clone(), peer.clone());
        }
        let _ = self.event_tx.send(PeerEvent::PeerDiscovered { peer });
    }

    pub fn remove_discovered(&self, temp_id: &str) {
        let removed = {
            let mut st = self.inner.lock().unwrap();
            st.discovered.remove(temp_id).is_some()
        };
        if removed {
            let _ = self.event_tx.send(PeerEvent::PeerLost {
                temp_id: temp_id.to_string(),
            });
        }
    }

    pub fn snapshot(&self) -> RuntimeSnapshot {
        let st = self.inner.lock().unwrap();
        let trusted_rows = st.db.list_trusted_peers().unwrap_or_default();
        let local_type = st.device_type.clone();
        let trusted_peers = trusted_rows
            .into_iter()
            .map(|p| {
                let supported_features = supported_features_for_pair(&local_type, &p.device_type);
                let allowed_native_actions = NATIVE_FEATURES.iter().filter(|feature| native_permission(&st.db, &p, feature).unwrap_or(false)).map(|feature| feature.to_string()).collect();
                let health = if native_permission(&st.db, &p, "health").unwrap_or(false) {
                    st.db.last_health_sample(&p.peer_id).ok().flatten().and_then(|(_, json, _)| serde_json::from_str(&json).ok())
                } else { None };
                TrustedPeerView {
                    peer_id: p.peer_id.to_hex(),
                    short_id: p.peer_id.short_hex(),
                    name: p.alias.unwrap_or(p.reported_name),
                    device_type: p.device_type,
                    online: st.connected_peers.get(&p.peer_id).is_some_and(|seen| Utc::now().timestamp_millis() - seen < 45_000),
                    last_endpoint: st.peer_endpoints.get(&p.peer_id).cloned(),
                    last_seen_ms: p.last_seen,
                    grant_epoch: p.grant_epoch.0,
                    allowed_native_actions,
                    health,
                    rtt_ms: st.connected_peers.get(&p.peer_id).filter(|seen| Utc::now().timestamp_millis() - **seen < 45_000).and_then(|_| st.peer_rtt.get(&p.peer_id).copied()),
                    sync_destination: sync_destination(&st, p.peer_id).map(|destination| match destination { SyncDestination::Filesystem(path) => path.to_string_lossy().into_owned(), SyncDestination::Provider(_) => "Selected Android folder".into() }),
                    supported_features,
                }
            })
            .collect();
        let pending_pairings = st
            .pending_pairings
            .values()
            .map(|p| p.view.clone())
            .collect();
        let connected_peer_ids = st.connected_peers.iter().filter(|(_, seen)| Utc::now().timestamp_millis() - **seen < 45_000).map(|(id, _)| id.to_hex()).collect();
        RuntimeSnapshot {
            running: st.local_port != 0 && st.mode != AvailabilityMode::Offline,
            mode: st.mode,
            device_name: st.device_name.clone(),
            device_type: st.device_type.clone(),
            local_peer_id: st.identity.peer_id.to_hex(),
            local_short_id: st.identity.peer_id.short_hex(),
            local_port: st.local_port,
            discovered_peers: st.discovered.values().filter(|peer| {
                let addr = peer.host.parse::<std::net::IpAddr>().ok().map(|ip| std::net::SocketAddr::new(ip, peer.port).to_string());
                Utc::now().timestamp_millis() - peer.last_seen_ms < 120_000 && !st.peer_endpoints.iter().any(|(id, endpoint)| st.route_last_saved.contains_key(id) && Some(endpoint) == addr.as_ref())
            }).cloned().collect(),
            pending_pairings,
            pending_handoffs: visible_handoffs(&st),
            pending_communications: visible_communications(&st),
            media_sessions: st.media.views(),
            forwarded_notifications: visible_notifications(&st),
            transfers: st.db.recent_file_transfers().unwrap_or_default().into_iter().map(|record| TransferHistoryView {
                transfer_id: hex::encode(record.transfer_id), peer_name: st.db.get_peer(&record.peer_id).ok().flatten().map(|p| p.alias.unwrap_or(p.reported_name)).unwrap_or_else(|| "Device".into()),
                direction: record.direction, state: record.state, file_name: record.file_name, total_bytes: record.total_bytes, committed_bytes: record.committed_bytes, updated_at_ms: record.updated_at, saved_path: record.final_path,
            }).collect(),
            trusted_peers,
            connected_peer_ids,
            clipboard_paused: st.db.clipboard_paused().unwrap_or(true),
            last_error: st.last_error.clone(),
        }
    }

    pub fn list_notes(&self, limit: i64) -> Result<Vec<ReceivedNoteView>, UnifyError> {
        let st = self.inner.lock().unwrap();
        let rows = st.db.list_inbox_notes_with_ids(limit)?;
        Ok(rows
            .into_iter()
            .map(|(id, body, ts)| ReceivedNoteView {
                message_id: id,
                body: String::from_utf8_lossy(&body).into_owned(),
                created_at_ms: ts,
            })
            .collect())
    }

    pub fn receive_dir(&self) -> PathBuf {
        self.inner.lock().unwrap().receive_dir.clone()
    }

    pub fn set_receive_dir(&self, dir: PathBuf) -> Result<PathBuf, UnifyError> {
        fs::create_dir_all(&dir)
            .map_err(|e| UnifyError::TransientIo(format!("create receive dir failed: {e}")))?;
        let canonical = dir.canonicalize().unwrap_or(dir);
        self.inner.lock().unwrap().receive_dir = canonical.clone();
        Ok(canonical)
    }

    pub fn cancel_transfer(&self, transfer_id_hex: &str) -> Result<(), UnifyError> {
        let id = hex::decode(transfer_id_hex)
            .map_err(|_| UnifyError::InvalidArgument("invalid transfer id".into()))?;
        let mut st = self.inner.lock().unwrap();
        st.cancelled_transfers.insert(id.clone());
        let _ = st.db.update_file_transfer(&id, None, "cancelled", None);
        Ok(())
    }

    pub fn received_file_path(&self, transfer_id: &str) -> Result<PathBuf, UnifyError> {
        let id = hex::decode(transfer_id).map_err(|_| UnifyError::InvalidArgument("invalid transfer id".into()))?;
        let st = self.inner.lock().unwrap();
        let record = st.db.recent_file_transfers()?.into_iter().find(|t| t.transfer_id == id && t.direction == "received" && t.state == "completed")
            .ok_or_else(|| UnifyError::NotFound("completed received file unavailable".into()))?;
        let path = PathBuf::from(record.final_path.ok_or_else(|| UnifyError::NotFound("file path unavailable".into()))?);
        let root = st.receive_dir.canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        let path = path.canonicalize().map_err(|e| UnifyError::NotFound(e.to_string()))?;
        if !path.starts_with(root) || !path.is_file() { return Err(UnifyError::PermissionRequired("received path is outside destination".into())); }
        Ok(path)
    }

    pub fn delete_note(&self, message_id_hex: &str) -> Result<usize, UnifyError> {
        self.inner.lock().unwrap().db.delete_inbox_note(message_id_hex)
    }

    pub fn list_audit_events(&self, limit: i64) -> Result<Vec<AuditEventView>, UnifyError> {
        let st = self.inner.lock().unwrap();
        let rows = st.db.list_audit_events(limit)?;
        Ok(rows
            .into_iter()
            .map(|(m, a, o, ts)| AuditEventView {
                module_id: m,
                action_code: a,
                outcome: o,
                created_at_ms: ts,
            })
            .collect())
    }

    /// Record/update a known reachable endpoint for a trusted peer (e.g. after IP change).
    pub fn set_peer_endpoint(&self, peer_id: PeerId, addr: impl Into<String>) {
        let mut st = self.inner.lock().unwrap();
        st.route_last_saved.remove(&peer_id);
        st.peer_endpoints.insert(peer_id, addr.into());
    }

    /// Revoke a trusted peer immediately: drop its TLS pin, increment grant epoch,
    /// remove it from connected sessions, and persist revocation in SQLite.
    pub fn revoke_peer(&self, peer_id: &PeerId) -> Result<(), UnifyError> {
        let mut st = self.inner.lock().unwrap();
        if let Some(record) = st.db.get_peer(peer_id)? {
            if !record.public_key.is_empty() {
                st.pins.revoke_cert_der(&record.public_key);
            }
        }
        let _ = st.db.revoke_peer(peer_id)?;
        st.connected_peers.remove(peer_id);
        st.peer_rtt.remove(peer_id);
        st.last_health_send.remove(peer_id);
        st.gallery_catalogs.remove(peer_id);
        st.pending_communications.retain(|_, (sender, _)| sender != peer_id);
        st.media.stop_peer(*peer_id);
        let cancelled: Vec<_> = st.incoming_gallery_downloads.keys().filter(|(peer, _)| peer == peer_id).cloned().collect();
        for key in cancelled {
            st.incoming_gallery_downloads.remove(&key);
            let _ = st.db.update_file_transfer(&key.1, None, "cancelled", None);
        }
        st.outgoing_gallery_downloads.retain(|(peer, _), _| peer != peer_id);
        st.incoming_sync_grants.retain(|(peer, _), _| peer != peer_id);
        st.peer_endpoints.remove(peer_id);
        st.route_last_saved.remove(peer_id);
        let _ = st.db.record_audit(
            Some(peer_id),
            "core.trust",
            "peer_revoked",
            "revoked",
            None,
        );
        let _ = self.event_tx.send(PeerEvent::PeerRevoked {
            peer_id: peer_id.to_hex(),
        });
        Ok(())
    }

    /// Accept a pending incoming or outgoing pairing request after verifying the 6-digit SAS code.
    pub fn accept_pairing(&self, request_id: &str) -> Result<(), UnifyError> {
        let tx = {
            let mut st = self.inner.lock().unwrap();
            let entry = st
                .pending_pairings
                .get_mut(request_id)
                .ok_or_else(|| UnifyError::NotFound("pairing request not found".into()))?;
            entry
                .tx
                .take()
                .ok_or_else(|| UnifyError::InvalidArgument("pairing already answered".into()))?
        };
        let _ = tx.send(true);
        Ok(())
    }

    /// Reject a pending pairing request without persisting trust.
    pub fn reject_pairing(&self, request_id: &str) -> Result<(), UnifyError> {
        let tx = {
            let mut st = self.inner.lock().unwrap();
            let mut entry = st
                .pending_pairings
                .remove(request_id)
                .ok_or_else(|| UnifyError::NotFound("pairing request not found".into()))?;
            entry.tx.take()
        };
        if let Some(t) = tx {
            let _ = t.send(false);
        }
        let _ = self.event_tx.send(PeerEvent::PairingFailed {
            request_id: request_id.to_string(),
            reason: "rejected by user".into(),
        });
        Ok(())
    }

    /// Initiate a symmetric, SAS-verified pairing handshake with a remote peer.
    /// Returns the `PendingPairingView` (with the 6-digit SAS code) once the remote peer replies.
    /// The actual handshake completes asynchronously when BOTH users call `accept_pairing`.
    pub async fn request_pairing(
        &self,
        addr: String,
    ) -> Result<(PendingPairingView, JoinHandle<Result<PeerId, UnifyError>>), UnifyError> {
        self.request_pairing_expected(addr, None).await
    }

    pub async fn request_pairing_from_qr(&self, raw: &str) -> Result<(PendingPairingView, JoinHandle<Result<PeerId, UnifyError>>), UnifyError> {
        let payload = unify_discovery::decode_qr_bootstrap(raw, Utc::now().timestamp_millis())?;
        let ip = payload.host.parse::<std::net::IpAddr>().map_err(|_| UnifyError::InvalidArgument("invalid QR host".into()))?;
        let addr = std::net::SocketAddr::new(ip, payload.port).to_string();
        self.request_pairing_expected(addr, Some(payload)).await
    }

    async fn request_pairing_expected(&self, addr: String, expected: Option<unify_discovery::QrBootstrapPayload>) -> Result<(PendingPairingView, JoinHandle<Result<PeerId, UnifyError>>), UnifyError> {
        let (identity, pins, local_name, local_type) = {
            let st = self.inner.lock().unwrap();
            (
                st.identity.clone(),
                st.pins.clone(),
                st.device_name.clone(),
                st.device_type.clone(),
            )
        };
        let client_cfg = build_tls_client_config(&identity, pins, true)?;
        let connector = TlsConnector::from(client_cfg);
        let tcp = tokio::time::timeout(std::time::Duration::from_secs(8), TcpStream::connect(&addr)).await
            .map_err(|_| UnifyError::Offline("pairing endpoint timed out".into()))?
            .map_err(|e| UnifyError::Offline(format!("connect {addr} failed: {e}")))?;
        let server_name = ServerName::try_from("unify.local")
            .map_err(|e| UnifyError::InvalidArgument(format!("server name: {e}")))?
            .to_owned();
        let mut tls = tokio::time::timeout(std::time::Duration::from_secs(8), connector.connect(server_name, tcp)).await
            .map_err(|_| UnifyError::Offline("pairing TLS handshake timed out".into()))?
            .map_err(|e| UnifyError::Untrusted(format!("TLS handshake failed: {e}")))?;

        let remote_cert_der = tls
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|c| c.first())
            .map(|c| c.as_ref().to_vec())
            .ok_or_else(|| UnifyError::Untrusted("remote peer presented no certificate".into()))?;

        if let Some(payload) = &expected {
            let actual = cert_fingerprint(&rustls::pki_types::CertificateDer::from(remote_cert_der.as_slice())).to_hex();
            if !actual.eq_ignore_ascii_case(&payload.certificate_fingerprint) {
                return Err(UnifyError::Untrusted("QR certificate fingerprint mismatch".into()));
            }
        }
        let mut init_nonce = [0u8; 16];
        let mut invite_id = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut init_nonce);
        rand::thread_rng().fill_bytes(&mut invite_id);

        let hello = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            sender_id: identity.peer_id.as_bytes().to_vec(),
            module_id: "core.pairing".into(),
            message_kind: v1::MessageKind::PairHello as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::PairHello(v1::PairHello {
                invite_id: invite_id.to_vec(),
                initiator_nonce: init_nonce.to_vec(),
                initiator_fingerprint: identity.peer_id.as_bytes().to_vec(),
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                device_name: local_name,
                device_type: local_type,
                listening_port: u32::from(self.local_port()),
            })),
            ..Default::default()
        };
        write_envelope(&mut tls, &hello, MAX_FRAME_BYTES).await?;

        let mut buf = BytesMut::new();
        let ch_env = tokio::time::timeout(std::time::Duration::from_secs(8), read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)).await
            .map_err(|_| UnifyError::Offline("pairing challenge timed out".into()))??;
        let ch = match ch_env.payload {
            Some(v1::envelope::Payload::PairChallenge(c)) => c,
            _ => return Err(UnifyError::InvalidArgument("expected PairChallenge".into())),
        };
        let remote_peer_id = PeerId::from_bytes(&ch.responder_fingerprint)?;
        if let Some(payload) = &expected {
            if !remote_peer_id.to_hex().eq_ignore_ascii_case(&payload.peer_id) || Utc::now().timestamp_millis() >= payload.expires_at_ms {
                return Err(UnifyError::Untrusted("QR peer identity mismatch or expired".into()));
            }
        }
        let channel_binding = tls.get_ref().1.export_keying_material([0u8; 32], b"EXPORTER-Unify-Pairing-v2", None)
            .map_err(|e| UnifyError::Untrusted(format!("pairing channel binding failed: {e}")))?;
        let sas_nonce = [init_nonce.as_slice(), channel_binding.as_slice()].concat();
        let sas_code = derive_sas_code(&identity.peer_id, &remote_peer_id, &sas_nonce, &ch.responder_nonce);
        let request_id = OperationId::new().0.to_string();
        let view = PendingPairingView {
            request_id: request_id.clone(),
            direction: PairingDirection::Outgoing,
            remote_peer_id: remote_peer_id.to_hex(),
            remote_name: ch.device_name.clone(),
            remote_device_type: ch.device_type.clone(),
            remote_addr: addr.clone(),
            sas_code,
            expires_at_ms: Utc::now().timestamp_millis() + 60_000,
        };
        let (tx, rx) = oneshot::channel::<bool>();
        {
            let mut st = self.inner.lock().unwrap();
            st.pending_pairings.insert(
                request_id.clone(),
                PendingApproval {
                    view: view.clone(),
                    tx: Some(tx),
                },
            );
        }
        let _ = self.event_tx.send(PeerEvent::PairingRequested {
            pairing: view.clone(),
        });

        let rt = self.clone();
        let req_id_clone = request_id.clone();
        let remote_name = ch.device_name;
        let remote_type = ch.device_type;
        let handle = tokio::spawn(async move {
            let approved = tokio::time::timeout(std::time::Duration::from_secs(60), rx)
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or(false);

            {
                let mut st = rt.inner.lock().unwrap();
                st.pending_pairings.remove(&req_id_clone);
            }

            let confirm = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                sender_id: identity.peer_id.as_bytes().to_vec(),
                recipient_id: remote_peer_id.as_bytes().to_vec(),
                module_id: "core.pairing".into(),
                message_kind: v1::MessageKind::PairConfirm as i32,
                schema_version: 1,
                payload: Some(v1::envelope::Payload::PairConfirm(v1::PairConfirm {
                    invite_id: invite_id.to_vec(),
                    initiator_proof: Vec::new(),
                    approved,
                })),
                ..Default::default()
            };
            let _ = write_envelope(&mut tls, &confirm, MAX_FRAME_BYTES).await;

            if !approved {
                let _ = rt.event_tx.send(PeerEvent::PairingFailed {
                    request_id: req_id_clone,
                    reason: "declined locally".into(),
                });
                return Err(UnifyError::UserDeclined("pairing declined locally".into()));
            }

            let commit_env = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await?;
            let committed = match commit_env.payload {
                Some(v1::envelope::Payload::PairCommit(c)) => c.committed,
                _ => false,
            };
            if !committed {
                let _ = rt.event_tx.send(PeerEvent::PairingFailed {
                    request_id: req_id_clone,
                    reason: "rejected by remote peer".into(),
                });
                return Err(UnifyError::UserDeclined("pairing rejected by remote peer".into()));
            }

            rt.commit_trusted_peer(remote_peer_id, remote_cert_der, &remote_name, &remote_type, &addr)?;
            Ok(remote_peer_id)
        });
        Ok((view, handle))
    }

    fn commit_trusted_peer(
        &self,
        remote_peer_id: PeerId,
        remote_cert_der: Vec<u8>,
        remote_name: &str,
        remote_type: &str,
        addr: &str,
    ) -> Result<(), UnifyError> {
        let now = Utc::now().timestamp_millis();
        {
            let mut st = self.inner.lock().unwrap();
            st.pins.allow_cert_der(&remote_cert_der);
            st.db.upsert_peer(&PeerRecord {
                peer_id: remote_peer_id,
                public_key: remote_cert_der,
                alias: None,
                reported_name: remote_name.to_string(),
                device_type: remote_type.to_string(),
                trust_state: TrustState::Trusted,
                grant_epoch: GrantEpoch(1),
                paired_at: Some(now),
                last_seen: Some(now),
            })?;
            if !addr.is_empty() {
                match save_route(&st, remote_peer_id, addr, now) {
                    Ok(()) => { st.route_last_saved.insert(remote_peer_id, now); },
                    Err(error) => tracing::warn!(?error, "could not persist pairing route hint"),
                }
                st.peer_endpoints.insert(remote_peer_id, addr.to_string());
            }
            st.connected_peers.insert(remote_peer_id, now);
            // Enable all standard continuity permissions by default on newly paired devices
            // so users don't have to manually flip 12 toggles. Any toggle can be turned off anytime.
            for feature in NATIVE_FEATURES {
                let _ = st.db.set_native_permission(&remote_peer_id, &format!("native.{feature}"), true);
            }
            let _ = st.db.record_audit(
                Some(&remote_peer_id),
                "core.trust",
                "peer_paired_sas",
                "ok",
                None,
            );
        }
        let _ = self.event_tx.send(PeerEvent::PairingCompleted {
            peer_id: remote_peer_id.to_hex(),
            name: remote_name.to_string(),
            device_type: remote_type.to_string(),
        });
        Ok(())
    }

    async fn handle_incoming(
        &self,
        acceptor: TlsAcceptor,
        tcp: TcpStream,
        remote_addr: String,
    ) -> Result<(), UnifyError> {
        let mut tls = tokio::time::timeout(std::time::Duration::from_secs(8), acceptor.accept(tcp)).await
            .map_err(|_| UnifyError::Offline("incoming TLS handshake timed out".into()))?
            .map_err(|e| UnifyError::Untrusted(format!("TLS accept failed: {e}")))?;
        let remote_cert_der = tls
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|c| c.first())
            .map(|c| c.as_ref().to_vec())
            .ok_or_else(|| UnifyError::Untrusted("missing client cert".into()))?;
        let cert_der_ref = rustls::pki_types::CertificateDer::from(remote_cert_der.as_slice());
        let remote_cert_fp = cert_fingerprint(&cert_der_ref);

        let mut buf = BytesMut::new();
        let first = tokio::time::timeout(std::time::Duration::from_secs(8), read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)).await
            .map_err(|_| UnifyError::Offline("incoming request timed out".into()))??;

        // Pairing path (allowed for unpinned peers; strictly gated on explicit SAS confirmation).
        if let Some(v1::envelope::Payload::PairHello(hello)) = first.payload.clone() {
            let channel_binding = tls.get_ref().1.export_keying_material([0u8; 32], b"EXPORTER-Unify-Pairing-v2", None)
                .map_err(|e| UnifyError::Untrusted(format!("pairing channel binding failed: {e}")))?;
            return self
                .handle_incoming_pairing(&mut tls, &mut buf, hello, remote_cert_der, remote_addr, channel_binding)
                .await;
        }

        // All non-pairing messages MUST come from a pinned, non-revoked trusted peer.
        let sender_id = PeerId::from_bytes(&first.sender_id)?;
        {
            let mut st = self.inner.lock().unwrap();
            if !st.pins.is_pinned(&cert_der_ref) {
                return Err(UnifyError::Untrusted(format!(
                    "unpinned cert {remote_cert_fp:?} rejected"
                )));
            }
            match st.db.get_peer(&sender_id)? {
                Some(p) if p.trust_state == TrustState::Trusted => {
                    let stored_fp = cert_fingerprint(&rustls::pki_types::CertificateDer::from(
                        p.public_key.as_slice(),
                    ));
                    if stored_fp != remote_cert_fp {
                        return Err(UnifyError::Untrusted("cert fingerprint mismatch".into()));
                    }
                    let mut updated = p;
                    updated.last_seen = Some(Utc::now().timestamp_millis());
                    let _ = st.db.upsert_peer(&updated);
                }
                Some(p) if p.trust_state == TrustState::Revoked => {
                    return Err(UnifyError::Revoked("peer is revoked".into()));
                }
                _ => {
                    return Err(UnifyError::Untrusted("unknown peer".into()));
                }
            }
            st.connected_peers
                .insert(sender_id, Utc::now().timestamp_millis());
        }
        let _ = self.event_tx.send(PeerEvent::PeerConnected {
            peer_id: sender_id.to_hex(),
            addr: remote_addr.clone(),
        });

        if let Some(v1::envelope::Payload::MediaStreamOpen(open)) = first.payload.clone() {
            if first.protocol_major != PROTOCOL_MAJOR || first.recipient_id != self.local_peer_id().as_bytes() {
                return Err(UnifyError::Untrusted("media stream target mismatch".into()));
            }
            return self.receive_media_stream(&mut tls, &mut buf, sender_id, first.message_id, open).await;
        }
        let mut request = first;
        loop {
            let correlation = request.message_id.clone();
            if let Err(error) = self.dispatch_authenticated(&mut tls, sender_id, request).await {
                self.write_operation_result(&mut tls, self.local_peer_id(), sender_id, correlation, Some(&error)).await?;
            }
            match read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await {
                Ok(next) => request = next,
                Err(_) => break,
            }
        }
        Ok(())
    }

    async fn handle_incoming_pairing<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
        &self,
        stream: &mut S,
        buf: &mut BytesMut,
        hello: v1::PairHello,
        remote_cert_der: Vec<u8>,
        remote_addr: String,
        channel_binding: [u8; 32],
    ) -> Result<(), UnifyError> {
        let initiator_id = PeerId::from_bytes(&hello.initiator_fingerprint)?;
        let (local_id, local_name, local_type) = {
            let st = self.inner.lock().unwrap();
            if st.mode != AvailabilityMode::Available {
                return Err(UnifyError::Busy("peer is paused or offline".into()));
            }
            (
                st.identity.peer_id,
                st.device_name.clone(),
                st.device_type.clone(),
            )
        };

        let mut resp_nonce = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut resp_nonce);

        let challenge = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: initiator_id.as_bytes().to_vec(),
            module_id: "core.pairing".into(),
            message_kind: v1::MessageKind::PairChallenge as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::PairChallenge(v1::PairChallenge {
                invite_id: hello.invite_id.clone(),
                responder_nonce: resp_nonce.to_vec(),
                responder_fingerprint: local_id.as_bytes().to_vec(),
                hmac_proof: Vec::new(),
                device_name: local_name,
                device_type: local_type,
            })),
            ..Default::default()
        };
        write_envelope(stream, &challenge, MAX_FRAME_BYTES).await?;

        let sas_nonce = [hello.initiator_nonce.as_slice(), channel_binding.as_slice()].concat();
        let sas_code = derive_sas_code(&initiator_id, &local_id, &sas_nonce, &resp_nonce);
        let request_id = OperationId::new().0.to_string();
        let view = PendingPairingView {
            request_id: request_id.clone(),
            direction: PairingDirection::Incoming,
            remote_peer_id: initiator_id.to_hex(),
            remote_name: hello.device_name.clone(),
            remote_device_type: hello.device_type.clone(),
            remote_addr: remote_addr.clone(),
            sas_code,
            expires_at_ms: Utc::now().timestamp_millis() + 60_000,
        };
        let (tx, rx) = oneshot::channel::<bool>();
        {
            let mut st = self.inner.lock().unwrap();
            st.pending_pairings.insert(
                request_id.clone(),
                PendingApproval {
                    view: view.clone(),
                    tx: Some(tx),
                },
            );
        }
        let _ = self.event_tx.send(PeerEvent::PairingRequested { pairing: view });

        let local_approved = tokio::time::timeout(std::time::Duration::from_secs(60), rx)
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(false);
        {
            let mut st = self.inner.lock().unwrap();
            st.pending_pairings.remove(&request_id);
        }

        let confirm_env = read_envelope(stream, buf, MAX_FRAME_BYTES).await?;
        let remote_approved = match confirm_env.payload {
            Some(v1::envelope::Payload::PairConfirm(c)) => c.approved,
            _ => false,
        };

        let committed = local_approved && remote_approved;
        let commit = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: initiator_id.as_bytes().to_vec(),
            module_id: "core.pairing".into(),
            message_kind: v1::MessageKind::PairCommit as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::PairCommit(v1::PairCommit {
                invite_id: hello.invite_id,
                committed,
                grant_epoch: 1,
            })),
            ..Default::default()
        };
        write_envelope(stream, &commit, MAX_FRAME_BYTES).await?;

        if !committed {
            let _ = self.event_tx.send(PeerEvent::PairingFailed {
                request_id,
                reason: "pairing not approved by both peers".into(),
            });
            return Err(UnifyError::UserDeclined("pairing not approved".into()));
        }

        let advertised_endpoint = remote_addr.parse::<std::net::SocketAddr>().ok()
            .zip(u16::try_from(hello.listening_port).ok().filter(|port| *port != 0))
            .map(|(source, port)| std::net::SocketAddr::new(source.ip(), port).to_string())
            .unwrap_or_default();
        self.commit_trusted_peer(
            initiator_id,
            remote_cert_der,
            &hello.device_name,
            &hello.device_type,
            &advertised_endpoint,
        )?;
        Ok(())
    }

    async fn dispatch_authenticated<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
        &self,
        stream: &mut S,
        sender_id: PeerId,
        env: v1::Envelope,
    ) -> Result<(), UnifyError> {
        let local_id = self.local_peer_id();
        if env.protocol_major != PROTOCOL_MAJOR {
            return Err(UnifyError::VersionMismatch("unsupported protocol major".into()));
        }
        if env.sender_id != sender_id.as_bytes() || env.recipient_id != local_id.as_bytes() {
            return Err(UnifyError::Untrusted("message identity does not match authenticated session".into()));
        }
        {
            let st = self.inner.lock().unwrap();
            if st.mode != AvailabilityMode::Available || !st.db.get_peer(&sender_id)?.is_some_and(|p| p.trust_state == TrustState::Trusted) {
                return Err(UnifyError::Untrusted("peer is unavailable or no longer authorized".into()));
            }
        }
        let now = Utc::now().timestamp_millis();
        match env.payload {
            Some(v1::envelope::Payload::Ping(p)) => {
                let pong = v1::Envelope {
                    protocol_major: PROTOCOL_MAJOR,
                    protocol_minor: PROTOCOL_MINOR,
                    sender_id: local_id.as_bytes().to_vec(),
                    recipient_id: sender_id.as_bytes().to_vec(),
                    module_id: "core.transport".into(),
                    message_kind: v1::MessageKind::Pong as i32,
                    schema_version: 1,
                    payload: Some(v1::envelope::Payload::Pong(v1::Pong { nonce: p.nonce })),
                    ..Default::default()
                };
                write_envelope(stream, &pong, MAX_FRAME_BYTES).await?;
            }
            Some(v1::envelope::Payload::NoteSend(note)) => {
                let msg_id = OperationId::new();
                let body = note.body_text;
                {
                    let st = self.inner.lock().unwrap();
                    st.db.insert_inbox_note(
                        &msg_id,
                        &sender_id,
                        body.as_bytes(),
                        now,
                        None,
                    )?;
                    let _ = st.db.record_audit(
                        Some(&sender_id),
                        "m20.inbox",
                        "note_received",
                        "ok",
                        Some(&msg_id),
                    );
                }
                let _ = self.event_tx.send(PeerEvent::NoteReceived {
                    message_id: msg_id.0.to_string(),
                    from_peer: sender_id.to_hex(),
                    body,
                });
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::ClipboardOffer(clip)) => {
                if clip.mime_type != "text/plain" || !clip.is_manual || clip.size_bytes != clip.text_payload.len() as u64 || clip.text_payload.len() > 262_144 || clip.content_hash != sha256_bytes(&clip.text_payload) {
                    return Err(UnifyError::InvalidArgument("invalid manual clipboard content".into()));
                }
                let text = String::from_utf8(clip.text_payload).map_err(|_| UnifyError::InvalidArgument("clipboard text must be UTF-8".into()))?;
                self.execute_native_action(sender_id, NativeAction::Clipboard { text: text.clone() }).await?;
                {
                    let st = self.inner.lock().unwrap();
                    let _ = st.db.record_audit(
                        Some(&sender_id),
                        "m03.clipboard",
                        "clip_received",
                        &format!("{}B", text.len()),
                        None,
                    );
                }
                let _ = self.event_tx.send(PeerEvent::ClipboardReceived {
                    from_peer: sender_id.to_hex(),
                    text,
                });
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::HandoffOffer(offer)) => {
                let url = offer.url_or_descriptor;
                if offer.activity_type != "url" || offer.activity_id.len() != 16 || !is_safe_handoff_url(&url) {
                    return Err(UnifyError::InvalidArgument("invalid handoff URL offer".into()));
                }
                if offer.expires_at_ms <= now || offer.expires_at_ms > now + 600_000 {
                    return Err(UnifyError::Expired("handoff expiry out of range".into()));
                }
                {
                    let st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    if !native_permission(&st.db, &peer, "handoff")? { return Err(UnifyError::PermissionRequired("allow incoming handoff on receiving device".into())); }
                    let encrypted = encrypt_handoff(&st.identity, sender_id, &offer.activity_id, &url)?;
                    st.db.store_handoff(&offer.activity_id, &sender_id, &encrypted, offer.expires_at_ms)?;
                    let _ = st.db.record_audit(Some(&sender_id), "m13.handoff", "offer_received", "pending_user_approval", None);
                }
                let _ = self.event_tx.send(PeerEvent::HandoffReceived { from_peer: sender_id.to_hex(), url });
                self.write_pending_approval(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::MediaCancel(cancel)) => {
                self.cancel_media_from_peer(sender_id, &hex::encode(cancel.media_id))?;
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::MediaRequest(request)) => {
                self.register_media_request(sender_id, request)?;
                self.write_pending_approval(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::ContactQuery(query)) => {
                if query.search.len() > 256 || query.offset > 100_000 { return Err(UnifyError::InvalidArgument("invalid contact query".into())); }
                let offset = query.offset;
                let raw = self.execute_native_action_value(sender_id, NativeAction::ContactQuery { search: query.search, offset }).await?;
                let page: v1::ContactPage = serde_json::from_str(&raw).map_err(|_| UnifyError::OsRestricted("invalid native contacts response".into()))?;
                if !valid_contact_page(&page, offset) || !self.native_feature_authorized(sender_id, "contacts") { return Err(UnifyError::PermissionRequired("contacts access was withdrawn or invalid".into())); }
                let reply = v1::Envelope {
                    protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR, sender_id: local_id.as_bytes().to_vec(), recipient_id: sender_id.as_bytes().to_vec(), correlation_id: env.message_id, module_id: "m06.communications".into(), message_kind: v1::MessageKind::Ack as i32, schema_version: 1,
                    result: Some(v1::WireResult { status: v1::ResultStatus::Ok as i32, ..Default::default() }), payload: Some(v1::envelope::Payload::ContactPage(page)), ..Default::default()
                };
                write_envelope(stream, &reply, MAX_FRAME_BYTES).await?;
            }
            Some(v1::envelope::Payload::CommunicationOffer(offer)) => {
                if !valid_communication(&offer) || offer.expires_at_ms <= now || offer.expires_at_ms > now + 300_000 { return Err(UnifyError::InvalidArgument("invalid communication offer".into())); }
                {
                    let mut st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    if !native_permission(&st.db, &peer, "communications")? || !matches!(st.device_type.as_str(), "phone" | "tablet" | "android") { return Err(UnifyError::PermissionRequired("enable communication offers on the phone".into())); }
                    st.pending_communications.retain(|_, (_, old)| old.expires_at_ms > now);
                    if st.pending_communications.len() >= 32 || st.pending_communications.values().filter(|(id, _)| *id == sender_id).count() >= 8 { return Err(UnifyError::Busy("communication offer queue full".into())); }
                    let id = format!("{}:{}", sender_id.to_hex(), hex::encode(&offer.offer_id));
                    st.seen_communication_offers.retain(|_, expiry| *expiry > now);
                    if st.seen_communication_offers.contains_key(&id) { return Err(UnifyError::Conflict("duplicate communication offer".into())); }
                    if st.seen_communication_offers.len() >= 256 { return Err(UnifyError::Busy("communication offer rate limit reached".into())); }
                    st.seen_communication_offers.insert(id.clone(), offer.expires_at_ms);
                    st.pending_communications.insert(id, (sender_id, offer));
                    let _ = st.db.record_audit(Some(&sender_id), "m06.communications", "offer_received", "pending_user_approval", None);
                }
                self.write_pending_approval(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::SyncProbe(probe)) => {
                if probe.transfer_id.len() != 16 { return Err(UnifyError::InvalidArgument("invalid sync transfer ID".into())); }
                let content_hash = probe.content_hash.as_slice().try_into().map_err(|_| UnifyError::InvalidArgument("invalid sync content hash".into()))?;
                let entry = SyncEntry { path_key: probe.relative_path, content_hash, size_bytes: probe.size_bytes };
                validate_sync_entry(&entry)?;
                let destination = sync_destination(&self.inner.lock().unwrap(), sender_id).ok_or_else(|| UnifyError::PermissionRequired("choose a receive folder for this peer".into()))?;
                let needed = match &destination {
                    SyncDestination::Filesystem(root) => {
                        let checked_root = root.clone();
                        let checked_entry = entry.clone();
                        tokio::task::spawn_blocking(move || unify_sync::matching_destination(&checked_root, &checked_entry).map(|matched| matched.is_none())).await.map_err(|_| UnifyError::TransientIo("folder comparison interrupted".into()))??
                    }
                    SyncDestination::Provider(root) => {
                        match self.execute_native_action_value(sender_id, NativeAction::SyncProviderProbe { root: root.clone(), relative_path: entry.path_key.clone(), hash: hex::encode(entry.content_hash), size_bytes: entry.size_bytes }).await?.as_str() {
                            "needed" => true, "unchanged" => false,
                            _ => return Err(UnifyError::OsRestricted("invalid provider comparison".into())),
                        }
                    }
                };
                {
                    let mut st = self.inner.lock().unwrap();
                    if sync_destination(&st, sender_id).as_ref() != Some(&destination) { return Err(UnifyError::PermissionRequired("sync destination changed".into())); }
                    if needed {
                        st.incoming_sync_grants.retain(|_, grant| grant.expires_at_ms > now);
                        if st.incoming_sync_grants.len() >= 64 { return Err(UnifyError::Busy("sync comparison queue full".into())); }
                        st.incoming_sync_grants.insert((sender_id, probe.transfer_id), SyncTransferGrant { destination, entry, expires_at_ms: now + 5 * 60 * 1000 });
                    }
                }
                let reply = v1::Envelope {
                    protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
                    sender_id: local_id.as_bytes().to_vec(), recipient_id: sender_id.as_bytes().to_vec(), correlation_id: env.message_id,
                    module_id: "m09.sync".into(), message_kind: v1::MessageKind::Ack as i32, schema_version: 1,
                    result: Some(v1::WireResult { status: v1::ResultStatus::Ok as i32, ..Default::default() }),
                    payload: Some(v1::envelope::Payload::SyncProbeResult(v1::SyncProbeResult { needed })), ..Default::default()
                };
                write_envelope(stream, &reply, MAX_FRAME_BYTES).await?;
            }
            Some(v1::envelope::Payload::GalleryDownload(download)) => {
                if download.download_id.len() != 16 { return Err(UnifyError::InvalidArgument("invalid gallery download ID".into())); }
                let key = (sender_id, download.download_id.clone());
                {
                    let mut st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    if !native_permission(&st.db, &peer, "gallery")? { return Err(UnifyError::PermissionRequired("gallery access withdrawn".into())); }
                    let item = st.gallery_catalogs.get(&sender_id).and_then(|items| items.iter().find(|item| item.item_id == download.item_id))
                        .ok_or_else(|| UnifyError::NotFound("gallery item is no longer shared".into()))?;
                    let grant = GalleryDownloadGrant::from_item(item)?;
                    st.outgoing_gallery_downloads.retain(|_, grant| grant.expires_at_ms > now);
                    if st.outgoing_gallery_downloads.contains_key(&key) || st.outgoing_gallery_downloads.len() >= 64 {
                        return Err(UnifyError::Busy("gallery download queue unavailable".into()));
                    }
                    st.outgoing_gallery_downloads.insert(key.clone(), grant);
                }
                let result = self.execute_native_action(sender_id, NativeAction::GalleryDownload {
                    item_id: download.item_id, download_id: hex::encode(&download.download_id),
                }).await;
                if result.is_err() { self.inner.lock().unwrap().outgoing_gallery_downloads.remove(&key); }
                result?;
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::GalleryQuery(query)) => {
                if query.search.len() > 256 || query.album.len() > 128 || !matches!(query.media_type.as_str(), "" | "image/" | "video/") {
                    return Err(UnifyError::InvalidArgument("invalid gallery filter".into()));
                }
                let page = {
                    let st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    if !native_permission(&st.db, &peer, "gallery")? { return Err(UnifyError::PermissionRequired("enable gallery sharing for this device".into())); }
                    gallery_page(st.gallery_catalogs.get(&sender_id).map(Vec::as_slice).unwrap_or_default(), &query)
                };
                let reply = v1::Envelope {
                    protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
                    sender_id: local_id.as_bytes().to_vec(), recipient_id: sender_id.as_bytes().to_vec(), correlation_id: env.message_id,
                    module_id: "m07.gallery".into(), message_kind: v1::MessageKind::Ack as i32, schema_version: 1,
                    result: Some(v1::WireResult { status: v1::ResultStatus::Ok as i32, ..Default::default() }),
                    payload: Some(v1::envelope::Payload::GalleryPage(page)), ..Default::default()
                };
                write_envelope(stream, &reply, MAX_FRAME_BYTES).await?;
            }
            Some(v1::envelope::Payload::HealthSnapshot(sample)) => {
                if sample.has_battery && sample.battery_percent > 100 || sample.has_storage && (sample.storage_total_bytes == 0 || sample.storage_free_bytes > sample.storage_total_bytes) {
                    return Err(UnifyError::InvalidArgument("invalid device health sample".into()));
                }
                {
                    let st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    if !native_permission(&st.db, &peer, "health")? { return Err(UnifyError::PermissionRequired("allow incoming health on receiving device".into())); }
                    let view = HealthView {
                        battery_percent: sample.has_battery.then_some(sample.battery_percent),
                        charging: sample.has_battery.then_some(sample.charging),
                        storage_free_bytes: sample.has_storage.then_some(sample.storage_free_bytes),
                        storage_total_bytes: sample.has_storage.then_some(sample.storage_total_bytes),
                        sampled_at_ms: now, stale_after_ms: now + 120_000,
                    };
                    let json = serde_json::to_string(&view).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
                    st.db.save_health_sample(&sender_id, now, &json, now + 120_000)?;
                }
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::MediaCommand(media)) => {
                if !valid_media_command(&media.command) { return Err(UnifyError::Unsupported("unknown media command".into())); }
                self.execute_native_action(sender_id, NativeAction::Media { command: media.command.clone() }).await?;
                {
                    let st = self.inner.lock().unwrap();
                    let _ = st.db.record_audit(Some(&sender_id), "m15.media", &media.command, "dispatched", None);
                }
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::InputCommand(input)) => {
                if input.action.is_empty() || input.action.len() > 512 {
                    return Err(UnifyError::InvalidArgument("invalid input command".into()));
                }
                if let Some(session_id) = input.action.strip_prefix("display_ready:") {
                    if self.mark_media_viewer_ready_for_peer(sender_id, session_id.trim()) {
                        self.write_ack(stream, local_id, sender_id, env.message_id).await?;
                        return Ok(());
                    }
                    return Err(UnifyError::NotFound("extended display session not pending for this peer".into()));
                }
                self.execute_native_action(sender_id, NativeAction::Input {
                    action: input.action.clone(),
                    dx: input.dx,
                    dy: input.dy,
                }).await?;
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::RingRequest(req)) => {
                let active = req.duration_seconds > 0;
                if req.duration_seconds > 30 {
                    return Err(UnifyError::InvalidArgument("ring duration must be at most 30 seconds".into()));
                }
                self.execute_native_action(sender_id, NativeAction::Ring { duration_seconds: req.duration_seconds, vibrate: req.vibrate }).await?;
                {
                    let st = self.inner.lock().unwrap();
                    let _ = st.db.record_audit(
                        Some(&sender_id),
                        "m17.find",
                        "ring_received",
                        if active { "start" } else { "stop" },
                        None,
                    );
                }
                let _ = self.event_tx.send(PeerEvent::RingReceived {
                    from_peer: sender_id.to_hex(),
                    active,
                });
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::NotificationEvent(notif)) => {
                if notif.notification_id.len() != 16 || notif.revision == 0 || notif.revision > i64::MAX as u64 || notif.app_label.len() > 320 || notif.title.len() > 512 || notif.preview_text.len() > 640 || notif.supports_reply || !notif.action_token.is_empty() {
                    return Err(UnifyError::InvalidArgument("invalid notification event".into()));
                }
                {
                    let st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    if !native_permission(&st.db, &peer, "notifications")? { return Err(UnifyError::PermissionRequired("allow incoming notifications on receiving device".into())); }
                    let encrypted_preview = if notif.removed { None } else {
                        let mut nonce = [0u8; 12];
                        rand::thread_rng().fill_bytes(&mut nonce);
                        let mut sealed = serde_json::to_vec(&(&notif.title, &notif.preview_text)).map_err(|_| UnifyError::InvalidArgument("invalid notification text".into()))?;
                        local_record_key(&st.identity, b"encrypted notification")?.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(handoff_aad(sender_id, &notif.notification_id)), &mut sealed).map_err(|_| UnifyError::TransientIo("notification encryption failed".into()))?;
                        Some([nonce.as_slice(), sealed.as_slice()].concat())
                    };
                    let record = unify_db::StoredNotification { peer_id: sender_id, notification_id: notif.notification_id, revision: notif.revision as i64, app_label: notif.app_label.clone(), encrypted_preview, posted_at: now };
                    st.db.store_forwarded_notification(&record, now + 24 * 60 * 60 * 1000, notif.removed)?;
                    let _ = st.db.record_audit(Some(&sender_id), "m05.notifications", if notif.removed { "removed" } else { "received" }, "ok", None);
                }
                if !notif.removed {
                    let _ = self.event_tx.send(PeerEvent::NotificationReceived { from_peer: sender_id.to_hex(), app_name: notif.app_label, title: notif.title, body: notif.preview_text });
                }
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::TransferOffer(offer)) => {
                let safe_rel = sanitize_relative_path(&offer.label)?;
                let requested_sync = !offer.sync_transfer_id.is_empty();
                if offer.transfer_id.len() != 16 || offer.item_count != 1 || (!requested_sync && safe_rel.components().count() != 1) || safe_rel == Path::new(".unify-staging") || (requested_sync && !offer.gallery_download_id.is_empty()) {
                    return Err(UnifyError::InvalidArgument("invalid single-file transfer offer".into()));
                }
                let expected_hash: [u8; 32] = offer.manifest_hash.as_slice().try_into()
                    .map_err(|_| UnifyError::InvalidArgument("invalid file hash".into()))?;
                let key = (sender_id, offer.transfer_id.clone());
                {
                    let mut st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    let requested_gallery = !offer.gallery_download_id.is_empty();
                    let file_name = safe_rel.to_string_lossy().replace('\\', "/");
                    let authorized_sync_root = if requested_sync {
                        let grant = st.incoming_sync_grants.get(&key).ok_or_else(|| UnifyError::PermissionRequired("sync transfer must be compared first".into()))?;
                        if offer.sync_transfer_id != offer.transfer_id || grant.expires_at_ms <= now || grant.entry.path_key != file_name || grant.entry.content_hash != expected_hash || grant.entry.size_bytes != offer.total_bytes || sync_destination(&st, sender_id).as_ref() != Some(&grant.destination) {
                            return Err(UnifyError::PermissionRequired("sync transfer differs from the authorized comparison".into()));
                        }
                        Some(grant.destination.clone())
                    } else { None };
                    if requested_gallery {
                        if offer.gallery_download_id != offer.transfer_id || !st.incoming_gallery_downloads.get(&key).is_some_and(|grant| grant.matches_file(&file_name, offer.total_bytes, now)) {
                            return Err(UnifyError::PermissionRequired("gallery original was not requested or the request expired".into()));
                        }
                    } else if !requested_sync && !native_permission(&st.db, &peer, "files")? { return Err(UnifyError::PermissionRequired("allow incoming files on receiving device".into())); }
                    if st.incoming_files.contains_key(&key) {
                        return Err(UnifyError::Conflict("transfer already active".into()));
                    }
                    if st.incoming_files.keys().filter(|(peer, _)| *peer == sender_id).count() >= 8 {
                        return Err(UnifyError::Quota("too many active transfers".into()));
                    }
                    let stage_dir = st.receive_dir.join(".unify-staging");
                    let stage_id = format!("{}_{}", sender_id.to_hex(), hex::encode(&offer.transfer_id));
                    let writer = StagedFileWriter::create(&stage_dir, &stage_id, 0, offer.total_bytes, offer.chunk_size as usize)?;
                    let record_id = if requested_gallery {
                        st.db.activate_gallery_download(&offer.transfer_id, offer.total_bytes, &expected_hash)?;
                        st.incoming_gallery_downloads.remove(&key);
                        offer.transfer_id.clone()
                    } else {
                        let id = OperationId::new().as_bytes().to_vec();
                        st.db.begin_file_transfer(&id, &sender_id, "received", &file_name, offer.total_bytes, &expected_hash)?;
                        id
                    };
                    if requested_sync { st.incoming_sync_grants.remove(&key); }
                    st.incoming_files.insert(key, Arc::new(Mutex::new(Some(IncomingFile {
                        writer, record_id, file_name, expected_hash, total_bytes: offer.total_bytes, requested_gallery, sync_destination: authorized_sync_root,
                    }))));
                }
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::TransferChunkData(chunk)) => {
                if chunk.item_id != 0 {
                    return Err(UnifyError::InvalidArgument("unexpected transfer item".into()));
                }
                let hash: [u8; 32] = chunk.chunk_hash.as_slice().try_into()
                    .map_err(|_| UnifyError::InvalidArgument("invalid chunk hash".into()))?;
                let entry = { let st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    let entry = st.incoming_files.get(&(sender_id, chunk.transfer_id)).cloned().ok_or_else(|| UnifyError::NotFound("unknown transfer".into()))?;
                    let guard = entry.lock().unwrap();
                    let file = guard.as_ref().ok_or_else(|| UnifyError::NotFound("transfer already closed".into()))?;
                    if let Some(root) = &file.sync_destination {
                        if sync_destination(&st, sender_id).as_ref() != Some(root) { return Err(UnifyError::PermissionRequired("sync destination withdrawn".into())); }
                    } else if !file.requested_gallery && !native_permission(&st.db, &peer, "files")? { return Err(UnifyError::PermissionRequired("file permission withdrawn".into())); }
                    drop(guard);
                    entry
                };
                let (record_id, committed, total) = tokio::task::spawn_blocking(move || {
                    let mut guard = entry.lock().unwrap();
                    let file = guard.as_mut().ok_or_else(|| UnifyError::NotFound("transfer already closed".into()))?;
                    file.writer.write_verified_chunk(chunk.chunk_index, chunk.offset, &chunk.data, &hash)?;
                    Ok::<_, UnifyError>((file.record_id.clone(), file.writer.durable_bytes(), file.total_bytes))
                }).await.map_err(|_| UnifyError::TransientIo("chunk write interrupted".into()))??;
                if committed == total || committed % (1024 * 1024) == 0 { self.inner.lock().unwrap().db.update_file_transfer(&record_id, Some(committed), "transferring", None)?; }
                self.write_ack(stream, local_id, sender_id, env.message_id).await?;
            }
            Some(v1::envelope::Payload::TransferCommit(commit)) => {
                let (file, receive_dir) = {
                    let mut st = self.inner.lock().unwrap();
                    let peer = st.db.get_peer(&sender_id)?.ok_or_else(|| UnifyError::Untrusted("unknown peer".into()))?;
                    let key = (sender_id, commit.transfer_id);
                    let entry = st.incoming_files.get(&key).cloned()
                        .ok_or_else(|| UnifyError::NotFound("unknown transfer".into()))?;
                    let guard = entry.lock().unwrap();
                    let incoming = guard.as_ref().ok_or_else(|| UnifyError::NotFound("transfer already closed".into()))?;
                    if let Some(root) = &incoming.sync_destination {
                        if sync_destination(&st, sender_id).as_ref() != Some(root) { return Err(UnifyError::PermissionRequired("sync destination withdrawn".into())); }
                    } else if !incoming.requested_gallery && !native_permission(&st.db, &peer, "files")? { return Err(UnifyError::PermissionRequired("file permission withdrawn".into())); }
                    drop(guard);
                    st.incoming_files.remove(&key);
                    (entry, st.receive_dir.clone())
                };
                let record_id = file.lock().unwrap().as_ref().ok_or_else(|| UnifyError::NotFound("transfer already closed".into()))?.record_id.clone();
                let commit_lock = self.transfer_commit_lock.clone();
                let runtime = self.clone();
                let result = async {
                    let file = file.lock().unwrap().take().ok_or_else(|| UnifyError::NotFound("transfer already closed".into()))?;
                    if !commit.verified || commit.committed_bytes != file.total_bytes {
                        return Err(UnifyError::IntegrityFailed("transfer commit size does not match offer".into()));
                    }
                    let size = file.total_bytes;
                    if let Some(SyncDestination::Provider(root)) = file.sync_destination.clone() {
                        let entry = SyncEntry { path_key: file.file_name, content_hash: file.expected_hash, size_bytes: size };
                        let staged = tokio::task::spawn_blocking(move || file.writer.verify_staged(&file.expected_hash)).await.map_err(|_| UnifyError::TransientIo("transfer verification interrupted".into()))??;
                        let action = NativeAction::SyncProviderCommit { root, relative_path: entry.path_key.clone(), hash: hex::encode(entry.content_hash), size_bytes: size, staged_path: staged.to_string_lossy().into_owned() };
                        let result = runtime.execute_native_action_value(sender_id, action).await;
                        let _ = fs::remove_file(&staged);
                        let outcome = match result?.as_str() {
                            "copied" => CopyOutcome::Copied, "conflict" => CopyOutcome::ConflictCopy, "unchanged" => CopyOutcome::Unchanged,
                            _ => return Err(UnifyError::OsRestricted("invalid provider commit result".into())),
                        };
                        return Ok((None, entry.path_key, size, Some(outcome)));
                    }
                    tokio::task::spawn_blocking(move || {
                        let _commit_guard = commit_lock.lock().unwrap();
                        let (path, sync_outcome) = if let Some(SyncDestination::Filesystem(destination)) = file.sync_destination {
                            let staged = file.writer.verify_staged(&file.expected_hash)?;
                            let entry = SyncEntry { path_key: file.file_name, content_hash: file.expected_hash, size_bytes: size };
                            let result = unify_sync::copy_verified_into_folder(&staged, &destination, &entry);
                            let _ = fs::remove_file(&staged);
                            let (outcome, path) = result?;
                            (path, Some(outcome))
                        } else {
                            (file.writer.verify_and_commit(&receive_dir, &file.file_name, &file.expected_hash, CollisionPolicy::KeepBoth)?
                                .ok_or_else(|| UnifyError::Conflict("transfer destination not committed".into()))?, None)
                        };
                        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        Ok::<_, UnifyError>((Some(path), name, size, sync_outcome))
                    }).await.map_err(|_| UnifyError::TransientIo("transfer verification interrupted".into()))?
                }.await;
                let (path, file_name, size, sync_outcome) = match result {
                    Ok(value) => value,
                    Err(error) => { let _ = self.inner.lock().unwrap().db.update_file_transfer(&record_id, None, "failed", None); return Err(error); }
                };
                {
                    let st = self.inner.lock().unwrap();
                    st.db.update_file_transfer(&record_id, Some(size), "completed", path.as_ref().map(|p| p.to_str().unwrap_or_default()))?;
                    let _ = st.db.record_audit(Some(&sender_id), "m01.transfer", "file_received",
                        &format!("{file_name} ({size}B)"), None);
                }
                let _ = self.event_tx.send(PeerEvent::FileReceived {
                    from_peer: sender_id.to_hex(), file_name, saved_path: path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), bytes: size,
                });
                if let Some(outcome) = sync_outcome {
                    let reply = v1::Envelope {
                        protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
                        sender_id: local_id.as_bytes().to_vec(), recipient_id: sender_id.as_bytes().to_vec(), correlation_id: env.message_id,
                        module_id: "m09.sync".into(), message_kind: v1::MessageKind::Ack as i32, schema_version: 1,
                        result: Some(v1::WireResult { status: v1::ResultStatus::Ok as i32, ..Default::default() }),
                        payload: Some(v1::envelope::Payload::SyncCommitResult(v1::SyncCommitResult { conflict_copy: outcome == CopyOutcome::ConflictCopy, unchanged: outcome == CopyOutcome::Unchanged })), ..Default::default()
                    };
                    write_envelope(stream, &reply, MAX_FRAME_BYTES).await?;
                } else { self.write_ack(stream, local_id, sender_id, env.message_id).await?; }
            }
            _ => return Err(UnifyError::Unsupported("operation not implemented by this peer".into())),
        }
        Ok(())
    }

    async fn write_pending_approval<S: tokio::io::AsyncWrite + Unpin>(&self, stream: &mut S, local_id: PeerId, recipient_id: PeerId, corr_id: Vec<u8>) -> Result<(), UnifyError> {
        let reply = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
            sender_id: local_id.as_bytes().to_vec(), recipient_id: recipient_id.as_bytes().to_vec(), correlation_id: corr_id,
            message_kind: v1::MessageKind::Ack as i32, schema_version: 1,
            result: Some(v1::WireResult { status: v1::ResultStatus::PendingApproval as i32, error_code: v1::ErrorCode::Unspecified as i32, retry_after_ms: 0, redacted_context: "awaiting recipient approval".into() }),
            ..Default::default()
        };
        write_envelope(stream, &reply, MAX_FRAME_BYTES).await
    }

    async fn write_ack<S: tokio::io::AsyncWrite + Unpin>(
        &self,
        stream: &mut S,
        local_id: PeerId,
        recipient_id: PeerId,
        corr_id: Vec<u8>,
    ) -> Result<(), UnifyError> {
        self.write_operation_result(stream, local_id, recipient_id, corr_id, None).await
    }

    async fn write_operation_result<S: tokio::io::AsyncWrite + Unpin>(
        &self, stream: &mut S, local_id: PeerId, recipient_id: PeerId, corr_id: Vec<u8>, error: Option<&UnifyError>,
    ) -> Result<(), UnifyError> {
        let (status, code) = match error {
            None => (v1::ResultStatus::Ok, v1::ErrorCode::Unspecified),
            Some(error) => {
                use unify_types::ErrorCode as E;
                let code = match error.code() {
                    E::Untrusted => v1::ErrorCode::Untrusted,
                    E::Revoked => v1::ErrorCode::Revoked,
                    E::PermissionRequired => v1::ErrorCode::PermissionRequired,
                    E::UserDeclined => v1::ErrorCode::UserDeclined,
                    E::Unsupported => v1::ErrorCode::Unsupported,
                    E::VersionMismatch => v1::ErrorCode::VersionMismatch,
                    E::Offline => v1::ErrorCode::Offline,
                    E::Expired => v1::ErrorCode::Expired,
                    E::Busy => v1::ErrorCode::Busy,
                    E::Quota => v1::ErrorCode::Quota,
                    E::NotFound => v1::ErrorCode::NotFound,
                    E::InvalidArgument => v1::ErrorCode::InvalidArgument,
                    E::IntegrityFailed => v1::ErrorCode::IntegrityFailed,
                    E::Conflict => v1::ErrorCode::Conflict,
                    E::Cancelled => v1::ErrorCode::Cancelled,
                    E::OsRestricted => v1::ErrorCode::OsRestricted,
                    E::TransientIo => v1::ErrorCode::TransientIo,
                };
                (v1::ResultStatus::Error, code)
            }
        };
        let redacted_context = match error {
            None => String::new(),
            Some(err) => {
                // Send clean human-readable message without prefixing raw `ERROR_CODE_*` enum
                // names (the typed `error_code` field already carries the machine-readable code).
                let raw = err.to_string();
                let safe: String = raw.chars().filter(|c| !c.is_control()).take(220).collect();
                safe.trim().to_string()
            }
        };
        let ack = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: recipient_id.as_bytes().to_vec(),
            correlation_id: corr_id,
            message_kind: v1::MessageKind::Ack as i32,
            schema_version: 1,
            result: Some(v1::WireResult {
                status: status as i32,
                error_code: code as i32,
                retry_after_ms: 0,
                redacted_context,
            }),
            ..Default::default()
        };
        write_envelope(stream, &ack, MAX_FRAME_BYTES).await
    }

    async fn read_operation_result<S: tokio::io::AsyncRead + Unpin>(
        stream: &mut S, buf: &mut BytesMut, request: &v1::Envelope,
    ) -> Result<v1::Envelope, UnifyError> {
        let timeout = if matches!(request.payload, Some(v1::envelope::Payload::SyncProbe(_) | v1::envelope::Payload::TransferCommit(_))) { 135 } else { 15 };
        let response = tokio::time::timeout(std::time::Duration::from_secs(timeout), read_envelope(stream, buf, MAX_FRAME_BYTES))
            .await.map_err(|_| UnifyError::Offline("operation response timed out".into()))??;
        if response.protocol_major != PROTOCOL_MAJOR || response.sender_id != request.recipient_id || response.recipient_id != request.sender_id
            || response.correlation_id != request.message_id || response.message_kind != v1::MessageKind::Ack as i32 {
            return Err(UnifyError::Untrusted("operation response did not match request".into()));
        }
        let result = response.result.as_ref().ok_or_else(|| UnifyError::InvalidArgument("missing operation result".into()))?;
        if result.status == v1::ResultStatus::PendingApproval as i32 && matches!(request.payload, Some(v1::envelope::Payload::HandoffOffer(_) | v1::envelope::Payload::CommunicationOffer(_) | v1::envelope::Payload::MediaRequest(_))) { return Ok(response); }
        if result.status != v1::ResultStatus::Ok as i32 {
            // Strip any legacy leading `ERROR_CODE_*:` prefix emitted by older peers so errors
            // stay concise and never double-prefix raw enum names.
            let mut trimmed = result.redacted_context.trim();
            while let Some(rest) = trimmed.strip_prefix("ERROR_CODE_") {
                if let Some(colon) = rest.find(':') {
                    trimmed = rest[colon + 1..].trim();
                } else {
                    trimmed = "";
                    break;
                }
            }
            let detail = if trimmed.is_empty() {
                "remote operation rejected".to_string()
            } else {
                trimmed.to_string()
            };
            return Err(match v1::ErrorCode::try_from(result.error_code).ok() {
                Some(v1::ErrorCode::PermissionRequired) => UnifyError::PermissionRequired(
                    if trimmed.is_empty() {
                        "enable the feature on the receiving device and try again".into()
                    } else {
                        trimmed.to_string()
                    },
                ),
                Some(v1::ErrorCode::OsRestricted) => UnifyError::OsRestricted(
                    if trimmed.is_empty() {
                        "receiving app could not execute the request".into()
                    } else {
                        trimmed.to_string()
                    },
                ),
                Some(v1::ErrorCode::Unsupported) => UnifyError::Unsupported(detail),
                Some(v1::ErrorCode::InvalidArgument) => UnifyError::InvalidArgument(detail),
                Some(v1::ErrorCode::Busy) => UnifyError::Busy(detail),
                Some(v1::ErrorCode::Expired) => UnifyError::Expired(detail),
                Some(v1::ErrorCode::Offline) => UnifyError::Offline(detail),
                Some(v1::ErrorCode::UserDeclined) => UnifyError::UserDeclined(detail),
                Some(v1::ErrorCode::Conflict) => UnifyError::Conflict(detail),
                Some(v1::ErrorCode::Cancelled) => UnifyError::Cancelled(detail),
                Some(v1::ErrorCode::IntegrityFailed) => UnifyError::IntegrityFailed(detail),
                Some(v1::ErrorCode::NotFound) => UnifyError::NotFound(detail),
                Some(v1::ErrorCode::Untrusted) => UnifyError::Untrusted(detail),
                Some(v1::ErrorCode::Revoked) => UnifyError::Revoked(detail),
                Some(v1::ErrorCode::Quota) => UnifyError::Quota(detail),
                Some(v1::ErrorCode::VersionMismatch) => UnifyError::VersionMismatch(detail),
                _ => UnifyError::TransientIo(detail),
            });
        }
        Ok(response)
    }

    async fn connect_trusted_peer(
        &self,
        peer_id: PeerId,
    ) -> Result<tokio_rustls::client::TlsStream<TcpStream>, UnifyError> {
        let (identity, candidates, expected_cert) = {
            let st = self.inner.lock().unwrap();
            if st.mode == AvailabilityMode::Offline {
                return Err(UnifyError::Offline("runtime is offline".into()));
            }
            let expected_cert = match st.db.get_peer(&peer_id)? {
                Some(p) if p.trust_state == TrustState::Trusted => p.public_key,
                Some(p) if p.trust_state == TrustState::Revoked => {
                    return Err(UnifyError::Revoked("peer is revoked".into()));
                }
                _ => return Err(UnifyError::Untrusted("peer is not trusted".into())),
            };
            let mut candidates = Vec::new();
            let now = Utc::now().timestamp_millis();
            if let Some(addr) = st.peer_endpoints.get(&peer_id) {
                if !st.route_last_saved.get(&peer_id).is_some_and(|saved| now - saved > ROUTE_HINT_TTL_MS) { candidates.push(addr.clone()); }
            }
            let mut discoveries = st.discovered.values().collect::<Vec<_>>();
            discoveries.sort_by_key(|p| std::cmp::Reverse(p.last_seen_ms));
            for peer in discoveries.into_iter().take(16) {
                if peer.protocol_major != PROTOCOL_MAJOR || now - peer.last_seen_ms > 120_000 {
                    continue;
                }
                if let Ok(ip) = peer.host.parse::<std::net::IpAddr>() {
                    let addr = std::net::SocketAddr::new(ip, peer.port).to_string();
                    if !candidates.contains(&addr) {
                        candidates.push(addr);
                    }
                }
            }
            (st.identity.clone(), candidates, expected_cert)
        };
        let pins = PinStore::new();
        pins.allow_cert_der(&expected_cert);
        let connector = TlsConnector::from(build_tls_client_config(&identity, pins, false)?);
        let server_name = ServerName::try_from("unify.local")
            .map_err(|e| UnifyError::InvalidArgument(format!("server name: {e}")))?
            .to_owned();
        for addr in candidates {
            let connection = tokio::time::timeout(std::time::Duration::from_secs(3), async {
                let tcp = TcpStream::connect(&addr).await?;
                connector.connect(server_name.clone(), tcp).await
            }).await;
            if let Ok(Ok(tls)) = connection {
                let mut st = self.inner.lock().unwrap();
                if !st.db.get_peer(&peer_id)?.is_some_and(|p| p.trust_state == TrustState::Trusted && p.public_key == expected_cert) {
                    return Err(UnifyError::Revoked("peer trust changed while connecting".into()));
                }
                let now = Utc::now().timestamp_millis();
                let refresh = st.peer_endpoints.get(&peer_id) != Some(&addr) || !st.route_last_saved.get(&peer_id).is_some_and(|saved| now - saved < 3_600_000);
                if refresh {
                    match save_route(&st, peer_id, &addr, now) {
                        Ok(()) => { st.route_last_saved.insert(peer_id, now); },
                        Err(error) => tracing::warn!(?error, "could not persist authenticated route hint"),
                    }
                }
                st.peer_endpoints.insert(peer_id, addr);
                return Ok(tls);
            }
        }
        Err(UnifyError::Offline("no reachable endpoint authenticated as the requested peer".into()))
    }

    pub async fn ping_peer(&self, peer_id: PeerId) -> Result<(), UnifyError> {
        let local_id = self.local_peer_id();
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let started = std::time::Instant::now();
        let nonce: u64 = rand::random();
        let ping = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "core.transport".into(),
            message_kind: v1::MessageKind::Ping as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::Ping(v1::Ping { nonce })),
            ..Default::default()
        };
        write_envelope(&mut tls, &ping, MAX_FRAME_BYTES).await?;
        let mut buf = BytesMut::new();
        let resp = tokio::time::timeout(std::time::Duration::from_secs(4), read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)).await
            .map_err(|_| UnifyError::Offline("heartbeat timed out".into()))??;
        if resp.message_kind != v1::MessageKind::Pong as i32 || resp.protocol_major != PROTOCOL_MAJOR || resp.sender_id != peer_id.as_bytes() || resp.recipient_id != local_id.as_bytes() || !matches!(resp.payload, Some(v1::envelope::Payload::Pong(pong)) if pong.nonce == nonce) {
            return Err(UnifyError::Untrusted("heartbeat response did not match authenticated peer".into()));
        }
        self.inner.lock().unwrap().peer_rtt.insert(peer_id, started.elapsed().as_millis() as u64);
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    fn mark_peer_reachable(&self, peer_id: PeerId) {
        let mut st = self.inner.lock().unwrap();
        if st.mode == AvailabilityMode::Offline || !st.db.get_peer(&peer_id).ok().flatten().is_some_and(|peer| peer.trust_state == TrustState::Trusted) { return; }
        let now = Utc::now().timestamp_millis();
        let previous = st.connected_peers.insert(peer_id, now);
        if previous.is_none_or(|seen| now - seen >= 45_000) {
            let addr = st.peer_endpoints.get(&peer_id).cloned().unwrap_or_default();
            let _ = self.event_tx.send(PeerEvent::PeerConnected { peer_id: peer_id.to_hex(), addr });
        }
    }

    pub async fn send_note(&self, peer_id: PeerId, body: &str) -> Result<(), UnifyError> {
        let local_id = self.local_peer_id();
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let msg_id = OperationId::new();
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            message_id: msg_id.as_bytes().to_vec(),
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m20.inbox".into(),
            message_kind: v1::MessageKind::Request as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::NoteSend(v1::NoteSend {
                message_id: msg_id.as_bytes().to_vec(),
                origin_id: local_id.as_bytes().to_vec(),
                thread_id: msg_id.as_bytes().to_vec(),
                body_text: body.to_string(),
                created_at_ms: Utc::now().timestamp_millis(),
                expires_at_ms: 0,
            })),
            ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let mut buf = BytesMut::new();
        Self::read_operation_result(&mut tls, &mut buf, &env).await?;
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    pub async fn send_clipboard(&self, peer_id: PeerId, text: &str) -> Result<(), UnifyError> {
        if self.inner.lock().unwrap().db.clipboard_paused()? {
            return Err(UnifyError::PermissionRequired("outgoing clipboard is paused".into()));
        }
        if text.len() > 262_144 { return Err(UnifyError::InvalidArgument("clipboard exceeds 256 KiB".into())); }
        let local_id = self.local_peer_id();
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let item_id = OperationId::new();
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            message_id: item_id.as_bytes().to_vec(),
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m03.clipboard".into(),
            message_kind: v1::MessageKind::Request as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::ClipboardOffer(v1::ClipboardOffer {
                item_id: item_id.as_bytes().to_vec(),
                content_hash: sha256_bytes(text.as_bytes()).to_vec(),
                generation: 1,
                mime_type: "text/plain".into(),
                size_bytes: text.len() as u64,
                text_payload: text.as_bytes().to_vec(),
                is_manual: true,
            })),
            ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let mut buf = BytesMut::new();
        Self::read_operation_result(&mut tls, &mut buf, &env).await?;
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    pub async fn send_handoff_url(&self, peer_id: PeerId, url: &str) -> Result<(), UnifyError> {
        if !is_safe_handoff_url(url) {
            return Err(UnifyError::InvalidArgument("invalid handoff URL".into()));
        }
        let local_id = self.local_peer_id();
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let act_id = OperationId::new();
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            message_id: act_id.as_bytes().to_vec(),
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m13.handoff".into(),
            message_kind: v1::MessageKind::Request as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::HandoffOffer(v1::HandoffOffer {
                activity_id: act_id.as_bytes().to_vec(),
                activity_type: "url".into(),
                url_or_descriptor: url.to_string(),
                expires_at_ms: Utc::now().timestamp_millis() + 300_000,
            })),
            ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let mut buf = BytesMut::new();
        Self::read_operation_result(&mut tls, &mut buf, &env).await?;
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    pub async fn send_health(&self, peer_id: PeerId, sample: v1::HealthSnapshot) -> Result<(), UnifyError> {
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
            message_id: OperationId::new().as_bytes().to_vec(),
            sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m16.health".into(), message_kind: v1::MessageKind::Event as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::HealthSnapshot(sample)), ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    pub async fn browse_contacts(&self, peer_id: PeerId, search: String, offset: u32) -> Result<v1::ContactPage, UnifyError> {
        if search.len() > 256 || offset > 100_000 { return Err(UnifyError::InvalidArgument("invalid contact query".into())); }
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR, message_id: OperationId::new().as_bytes().to_vec(), sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(), module_id: "m06.communications".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::ContactQuery(v1::ContactQuery { search, offset })), ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let response = Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        let Some(v1::envelope::Payload::ContactPage(page)) = response.payload else { return Err(UnifyError::InvalidArgument("missing contact page".into())); };
        if !valid_contact_page(&page, offset) { return Err(UnifyError::InvalidArgument("invalid contact page".into())); }
        Ok(page)
    }

    pub async fn offer_communication(&self, peer_id: PeerId, action: String, phone_number: String, body: String) -> Result<(), UnifyError> {
        let offer = v1::CommunicationOffer { offer_id: OperationId::new().as_bytes().to_vec(), action, phone_number, body, expires_at_ms: Utc::now().timestamp_millis() + 120_000 };
        if !valid_communication(&offer) { return Err(UnifyError::InvalidArgument("invalid phone number or communication offer".into())); }
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR, message_id: OperationId::new().as_bytes().to_vec(), sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(), module_id: "m06.communications".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::CommunicationOffer(offer)), ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let response = Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        if !response.result.is_some_and(|result| result.status == v1::ResultStatus::PendingApproval as i32) { return Err(UnifyError::InvalidArgument("missing phone confirmation status".into())); }
        Ok(())
    }

    pub async fn browse_gallery(&self, peer_id: PeerId, offset: u32, search: String, album: String, media_type: String) -> Result<v1::GalleryPage, UnifyError> {
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
            message_id: OperationId::new().as_bytes().to_vec(),
            sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m07.gallery".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::GalleryQuery(v1::GalleryQuery { offset, search, album, media_type })), ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let response = Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        let Some(v1::envelope::Payload::GalleryPage(page)) = response.payload else { return Err(UnifyError::InvalidArgument("missing gallery page".into())); };
        if page.items.len() > GALLERY_PAGE_SIZE || page.total as usize > GALLERY_MAX_ITEMS || page.albums.len() > GALLERY_MAX_ITEMS
            || page.items.iter().any(|item| !valid_gallery_item(item)) || page.albums.iter().any(|album| album.len() > 128) {
            return Err(UnifyError::InvalidArgument("invalid remote gallery page".into()));
        }
        self.mark_peer_reachable(peer_id);
        Ok(page)
    }

    /// Authorize exactly one incoming original in response to a user-selected item.
    pub async fn request_gallery_download(&self, peer_id: PeerId, item: v1::GalleryItem) -> Result<(), UnifyError> {
        let grant = GalleryDownloadGrant::from_item(&item)?;
        let download_id = OperationId::new().as_bytes().to_vec();
        let key = (peer_id, download_id.clone());
        {
            let mut st = self.inner.lock().unwrap();
            let now = Utc::now().timestamp_millis();
            if st.mode != AvailabilityMode::Available || !st.db.get_peer(&peer_id)?.is_some_and(|peer| peer.trust_state == TrustState::Trusted) {
                return Err(UnifyError::Offline("gallery source is unavailable or untrusted".into()));
            }
            st.expire_gallery_downloads(now);
            if st.incoming_gallery_downloads.len() >= 64 { return Err(UnifyError::Busy("gallery download queue full".into())); }
            st.db.begin_gallery_download(&download_id, &peer_id, &grant.file_name, grant.size_bytes)?;
            st.incoming_gallery_downloads.insert(key.clone(), grant);
        }
        let result = async {
            let mut tls = self.connect_trusted_peer(peer_id).await?;
            let env = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
                message_id: OperationId::new().as_bytes().to_vec(),
                sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(),
                module_id: "m07.gallery".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1,
                payload: Some(v1::envelope::Payload::GalleryDownload(v1::GalleryDownload { item_id: item.item_id, download_id })), ..Default::default()
            };
            write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
            Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
            Ok(())
        }.await;
        if result.is_err() {
            let mut st = self.inner.lock().unwrap();
            if st.incoming_gallery_downloads.remove(&key).is_some() { let _ = st.db.update_file_transfer(&key.1, None, "failed", None); }
        }
        result
    }

    fn ensure_gallery_shared(&self, peer_id: PeerId, item_id: &str) -> Result<(), UnifyError> {
        let st = self.inner.lock().unwrap();
        let peer = st.db.get_peer(&peer_id)?.filter(|peer| peer.trust_state == TrustState::Trusted)
            .ok_or_else(|| UnifyError::Untrusted("unknown gallery recipient".into()))?;
        if st.mode != AvailabilityMode::Available || !native_permission(&st.db, &peer, "gallery")? || !st.gallery_catalogs.get(&peer_id).is_some_and(|items| items.iter().any(|item| item.item_id == item_id)) {
            return Err(UnifyError::PermissionRequired("gallery selection is no longer shared".into()));
        }
        Ok(())
    }

    /// Called by the platform after staging the selected content URI in private storage.
    pub async fn send_gallery_file(&self, peer_id: PeerId, item_id: &str, download_id: Vec<u8>, file_path: &Path) -> Result<u64, UnifyError> {
        self.ensure_gallery_shared(peer_id, item_id)?;
        let size = tokio::fs::metadata(file_path).await.map_err(|e| UnifyError::TransientIo(e.to_string()))?.len();
        let grant = self.inner.lock().unwrap().outgoing_gallery_downloads.remove(&(peer_id, download_id.clone()))
            .ok_or_else(|| UnifyError::PermissionRequired("gallery download is no longer authorized".into()))?;
        if grant.item_id != item_id || !grant.matches_file(&grant.file_name, size, Utc::now().timestamp_millis()) {
            return Err(UnifyError::PermissionRequired("selected media changed or expired".into()));
        }
        self.send_file_inner(peer_id, file_path, &grant.file_name, Some((download_id, item_id.to_string())), None).await.map(|(bytes, _)| bytes)
    }

    /// Compare a single source entry against the peer's locally authorized folder.
    pub async fn sync_file_to_peer(&self, peer_id: PeerId, source: &Path, entry: SyncEntry) -> Result<CopyOutcome, UnifyError> {
        validate_sync_entry(&entry)?;
        let transfer_id = OperationId::new().as_bytes().to_vec();
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
            message_id: OperationId::new().as_bytes().to_vec(),
            sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m09.sync".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::SyncProbe(v1::SyncProbe { transfer_id: transfer_id.clone(), relative_path: entry.path_key.clone(), content_hash: entry.content_hash.to_vec(), size_bytes: entry.size_bytes })), ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let reply = Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        let Some(v1::envelope::Payload::SyncProbeResult(probe)) = reply.payload else { return Err(UnifyError::InvalidArgument("missing sync comparison".into())); };
        drop(tls);
        if !probe.needed { return Ok(CopyOutcome::Unchanged); }
        self.send_file_inner(peer_id, source, &entry.path_key, None, Some((transfer_id, entry.content_hash, entry.size_bytes))).await?.1.ok_or_else(|| UnifyError::InvalidArgument("missing sync commit result".into()))
    }

    pub async fn sync_staged_file(&self, peer_id: PeerId, source: &Path, relative_path: String) -> Result<CopyOutcome, UnifyError> {
        let path = source.to_path_buf();
        let (content_hash, size_bytes) = tokio::task::spawn_blocking(move || unify_sync::hash_file(&path)).await.map_err(|_| UnifyError::TransientIo("source hashing interrupted".into()))??;
        self.sync_file_to_peer(peer_id, source, SyncEntry { path_key: relative_path, content_hash, size_bytes }).await
    }

    pub async fn sync_folder_to_peer(&self, peer_id: PeerId, root: &Path) -> Result<SyncReport, UnifyError> {
        let root = root.canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        if !root.is_dir() { return Err(UnifyError::InvalidArgument("sync source must be a folder".into())); }
        let scan_root = root.clone();
        let manifest = tokio::task::spawn_blocking(move || unify_sync::scan_directory(&scan_root)).await.map_err(|_| UnifyError::TransientIo("source folder scan interrupted".into()))??;
        if manifest.len() > 10_000 { return Err(UnifyError::Quota("select a source folder with at most 10,000 files".into())); }
        let mut report = SyncReport::default();
        for entry in manifest.into_values() {
            validate_sync_entry(&entry)?;
            let source = root.join(&entry.path_key).canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            if !source.starts_with(&root) { return Err(UnifyError::PermissionRequired("sync source escaped selected folder".into())); }
            let size = entry.size_bytes;
            match self.sync_file_to_peer(peer_id, &source, entry).await? {
                CopyOutcome::Unchanged => report.skipped_unchanged += 1,
                outcome => {
                    report.copied_files += 1;
                    report.copied_bytes += size;
                    if outcome == CopyOutcome::ConflictCopy { report.conflict_copies += 1; }
                }
            }
        }
        Ok(report)
    }

    pub async fn send_notification(&self, peer_id: PeerId, notification: v1::NotificationEvent) -> Result<(), UnifyError> {
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
            message_id: OperationId::new().as_bytes().to_vec(), sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m05.notifications".into(), message_kind: v1::MessageKind::Event as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::NotificationEvent(notification)), ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    pub async fn send_media_command(&self, peer_id: PeerId, command: &str) -> Result<(), UnifyError> {
        if !valid_media_command(command) { return Err(UnifyError::Unsupported("unknown media command".into())); }
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
            message_id: OperationId::new().as_bytes().to_vec(),
            sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m15.media".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::MediaCommand(v1::MediaCommand { command: command.to_string() })),
            ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        Self::read_operation_result(&mut tls, &mut BytesMut::new(), &env).await?;
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    pub async fn send_input_command(&self, peer_id: PeerId, action: &str, dx: i32, dy: i32) -> Result<(), UnifyError> {
        if action.is_empty() || action.len() > 512 {
            return Err(UnifyError::InvalidArgument("invalid input command".into()));
        }
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR, protocol_minor: PROTOCOL_MINOR,
            message_id: OperationId::new().as_bytes().to_vec(),
            sender_id: self.local_peer_id().as_bytes().to_vec(), recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m14.input".into(), message_kind: v1::MessageKind::Request as i32, schema_version: 1,
            payload: Some(v1::envelope::Payload::InputCommand(v1::InputCommand {
                action: action.to_string(),
                dx,
                dy,
            })),
            ..Default::default()
        };

        // Reuse a persistent mutual-TLS 1.3 connection per peer; reconnect cleanly once if stale.
        for attempt in 0..2 {
            let stream_arc = {
                let mut pool = self.input_streams.lock().await;
                if let Some(existing) = pool.get(&peer_id).cloned() {
                    existing
                } else {
                    let fresh = self.connect_trusted_peer(peer_id).await?;
                    let arc = Arc::new(tokio::sync::Mutex::new(fresh));
                    pool.insert(peer_id, arc.clone());
                    arc
                }
            };
            let mut tls = stream_arc.lock().await;
            let io_res = async {
                write_envelope(&mut *tls, &env, MAX_FRAME_BYTES).await?;
                Self::read_operation_result(&mut *tls, &mut BytesMut::new(), &env).await?;
                Ok::<(), UnifyError>(())
            }.await;
            match io_res {
                Ok(()) => {
                    self.mark_peer_reachable(peer_id);
                    return Ok(());
                }
                Err(err) => {
                    drop(tls);
                    // Only retry once on transport drop — never retry permission/policy rejections.
                    let retryable = matches!(err, UnifyError::TransientIo(_) | UnifyError::Offline(_));
                    self.input_streams.lock().await.remove(&peer_id);
                    if !retryable || attempt == 1 {
                        return Err(err);
                    }
                }
            }
        }
        Err(UnifyError::Offline("input connection lost".into()))
    }

    pub async fn send_ring(&self, peer_id: PeerId, start: bool) -> Result<(), UnifyError> {
        let local_id = self.local_peer_id();
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let req_id = OperationId::new();
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            message_id: req_id.as_bytes().to_vec(),
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m17.find".into(),
            message_kind: v1::MessageKind::Request as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::RingRequest(v1::RingRequest {
                request_id: req_id.as_bytes().to_vec(),
                duration_seconds: if start { 30 } else { 0 },
                vibrate: true,
            })),
            ..Default::default()
        };
        write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
        let mut buf = BytesMut::new();
        Self::read_operation_result(&mut tls, &mut buf, &env).await?;
        self.mark_peer_reachable(peer_id);
        Ok(())
    }

    /// Stream a file directly to any trusted peer (PC or Android) using chunked TLS frames.
    pub async fn send_file(
        &self,
        peer_id: PeerId,
        file_path: &Path,
        display_name: &str,
    ) -> Result<u64, UnifyError> {
        self.send_file_inner(peer_id, file_path, display_name, None, None).await.map(|(bytes, _)| bytes)
    }

    async fn send_file_inner(&self, peer_id: PeerId, file_path: &Path, display_name: &str, gallery: Option<(Vec<u8>, String)>, sync: Option<(Vec<u8>, [u8; 32], u64)>) -> Result<(u64, Option<CopyOutcome>), UnifyError> {
        let safe_name = sanitize_relative_path(display_name)?
            .to_string_lossy()
            .into_owned();
        // High-throughput pipelined chunk transfer (modeled on LocalSend / Syncthing):
        // 512 KiB chunks (fits safely inside 1 MiB MAX_FRAME_BYTES with protobuf framing)
        // with a sliding window of 8 in-flight chunks to saturate LAN/Wi-Fi instead of
        // stalling on stop-and-wait RTT per chunk. 100% wire-compatible with existing receivers.
        const CHUNK: usize = 512 * 1024;
        const PIPELINE_WINDOW: usize = 8;
        let mut file = tokio::fs::File::open(file_path).await
            .map_err(|e| UnifyError::TransientIo(format!("open file failed: {e}")))?;
        let total = file.metadata().await.map_err(|e| UnifyError::TransientIo(format!("file metadata failed: {e}")))?.len();
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; CHUNK];
        loop {
            let n = file.read(&mut buffer).await.map_err(|e| UnifyError::TransientIo(format!("read file failed: {e}")))?;
            if n == 0 { break; }
            hasher.update(&buffer[..n]);
        }
        let file_hash = hasher.finalize();
        if let Some((_, expected, size)) = &sync {
            if file_hash.as_slice() != expected || total != *size { return Err(UnifyError::IntegrityFailed("sync source changed after comparison".into())); }
        }
        file.seek(std::io::SeekFrom::Start(0)).await.map_err(|e| UnifyError::TransientIo(format!("seek file failed: {e}")))?;
        let local_id = self.local_peer_id();
        let transfer_id = gallery.as_ref().map(|(id, _)| id.clone()).or_else(|| sync.as_ref().map(|(id, _, _)| id.clone())).unwrap_or_else(|| OperationId::new().as_bytes().to_vec());
        self.inner.lock().unwrap().db.begin_file_transfer(&transfer_id, &peer_id, "sent", &safe_name, total, &file_hash)?;
        let result = async {
        if let Some((_, item)) = &gallery { self.ensure_gallery_shared(peer_id, item)?; }
        let mut tls = self.connect_trusted_peer(peer_id).await?;
        let mut buf = BytesMut::new();

        let offer = v1::Envelope {
            message_id: OperationId::new().as_bytes().to_vec(),
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m01.transfer".into(),
            message_kind: v1::MessageKind::Request as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::TransferOffer(v1::TransferOffer {
                transfer_id: transfer_id.clone(),
                manifest_hash: file_hash.to_vec(),
                total_bytes: total,
                item_count: 1,
                label: safe_name,
                chunk_size: CHUNK as u32,
                bulk_grant_token: Vec::new(),
                gallery_download_id: gallery.as_ref().map(|(id, _)| id.clone()).unwrap_or_default(),
                sync_transfer_id: sync.as_ref().map(|(id, _, _)| id.clone()).unwrap_or_default(),
            })),
            ..Default::default()
        };
        write_envelope(&mut tls, &offer, MAX_FRAME_BYTES).await?;
        Self::read_operation_result(&mut tls, &mut buf, &offer).await?;

        let mut inflight: std::collections::VecDeque<(v1::Envelope, u64)> = std::collections::VecDeque::with_capacity(PIPELINE_WINDOW);
        let total_chunks = unify_transfer::chunk_count(total, CHUNK)?;
        for idx in 0..total_chunks {
            if self.inner.lock().unwrap().cancelled_transfers.contains(&transfer_id) {
                return Err(UnifyError::UserDeclined("transfer cancelled".into()));
            }
            if let Some((_, item)) = &gallery { self.ensure_gallery_shared(peer_id, item)?; }
            let offset = u64::from(idx) * CHUNK as u64;
            let length = (total - offset).min(CHUNK as u64) as usize;
            let slice = &mut buffer[..length];
            file.read_exact(slice).await.map_err(|e| UnifyError::TransientIo(format!("read transfer chunk failed: {e}")))?;
            let chunk = v1::Envelope {
                message_id: OperationId::new().as_bytes().to_vec(),
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                sender_id: local_id.as_bytes().to_vec(),
                recipient_id: peer_id.as_bytes().to_vec(),
                module_id: "m01.transfer".into(),
                message_kind: v1::MessageKind::Request as i32,
                schema_version: 1,
                payload: Some(v1::envelope::Payload::TransferChunkData(
                    v1::TransferChunkData {
                        transfer_id: transfer_id.clone(),
                        item_id: 0,
                        chunk_index: idx,
                        offset,
                        chunk_hash: sha256_bytes(slice).to_vec(),
                        data: slice.to_vec(),
                    },
                )),
                ..Default::default()
            };
            write_envelope(&mut tls, &chunk, MAX_FRAME_BYTES).await?;
            let committed = offset + length as u64;
            inflight.push_back((chunk, committed));
            if inflight.len() >= PIPELINE_WINDOW {
                if let Some((sent_env, done_bytes)) = inflight.pop_front() {
                    Self::read_operation_result(&mut tls, &mut buf, &sent_env).await?;
                    if done_bytes == total || done_bytes % (2 * 1024 * 1024) == 0 {
                        self.inner.lock().unwrap().db.update_file_transfer(&transfer_id, Some(done_bytes), "transferring", None)?;
                    }
                }
            }
        }
        // Drain remaining in-flight chunk ACKs before sending TransferCommit.
        while let Some((sent_env, done_bytes)) = inflight.pop_front() {
            Self::read_operation_result(&mut tls, &mut buf, &sent_env).await?;
            if done_bytes == total || done_bytes % (2 * 1024 * 1024) == 0 {
                self.inner.lock().unwrap().db.update_file_transfer(&transfer_id, Some(done_bytes), "transferring", None)?;
            }
        }
        if let Some((_, item)) = &gallery { self.ensure_gallery_shared(peer_id, item)?; }
        let commit = v1::Envelope {
            message_id: OperationId::new().as_bytes().to_vec(),
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            sender_id: local_id.as_bytes().to_vec(),
            recipient_id: peer_id.as_bytes().to_vec(),
            module_id: "m01.transfer".into(),
            message_kind: v1::MessageKind::Request as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::TransferCommit(v1::TransferCommit {
                transfer_id: transfer_id.clone(),
                verified: true,
                committed_bytes: total,
                error_reason: String::new(),
            })),
            ..Default::default()
        };
        write_envelope(&mut tls, &commit, MAX_FRAME_BYTES).await?;
        let response = Self::read_operation_result(&mut tls, &mut buf, &commit).await?;
        let outcome = if sync.is_some() {
            let Some(v1::envelope::Payload::SyncCommitResult(result)) = response.payload else { return Err(UnifyError::InvalidArgument("missing sync commit outcome".into())); };
            Some(if result.unchanged { CopyOutcome::Unchanged } else if result.conflict_copy { CopyOutcome::ConflictCopy } else { CopyOutcome::Copied })
        } else { None };
        self.mark_peer_reachable(peer_id);
        Ok::<_, UnifyError>((total, outcome))
        }.await;
        let was_cancelled = self.inner.lock().unwrap().cancelled_transfers.remove(&transfer_id);
        let state = if result.is_ok() { "completed" } else if was_cancelled { "cancelled" } else { "failed" };
        self.inner.lock().unwrap().db.update_file_transfer(&transfer_id, result.as_ref().ok().map(|(bytes, _)| *bytes), state, None)?;
        result
    }
}

fn is_safe_handoff_url(url: &str) -> bool {
    unify_features::is_safe_handoff_url(url)
}
