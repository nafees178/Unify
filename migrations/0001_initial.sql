-- Unify SQLite Schema v1 (Master Implementation Plan §5.2)
-- All UUIDs stored as 16-byte blobs, fingerprints as 32-byte blobs, times as UTC epoch ms.

CREATE TABLE IF NOT EXISTS schema_meta (
    version     INTEGER PRIMARY KEY,
    applied_at  INTEGER NOT NULL,
    checksum    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS installation (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    public_key   BLOB NOT NULL,
    key_ref      TEXT NOT NULL,
    display_name TEXT NOT NULL,
    platform     TEXT NOT NULL,
    created_at   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS peers (
    peer_id       BLOB PRIMARY KEY CHECK (length(peer_id) = 32),
    public_key    BLOB NOT NULL,
    alias         TEXT,
    reported_name TEXT NOT NULL,
    device_type   TEXT NOT NULL,
    trust_state   TEXT NOT NULL,
    grant_epoch   INTEGER NOT NULL DEFAULT 1 CHECK (grant_epoch >= 1),
    paired_at     INTEGER,
    last_seen     INTEGER,
    icon          TEXT
);

CREATE TABLE IF NOT EXISTS peer_routes (
    peer_id            BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    route_id           TEXT NOT NULL,
    transport          TEXT NOT NULL,
    encrypted_endpoint BLOB NOT NULL,
    last_success       INTEGER,
    expiry             INTEGER,
    PRIMARY KEY (peer_id, route_id)
);

CREATE TABLE IF NOT EXISTS peer_capabilities (
    peer_id    BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    module_id  TEXT NOT NULL,
    direction  TEXT NOT NULL,
    version    TEXT NOT NULL,
    status     TEXT NOT NULL,
    limits     TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (peer_id, module_id, direction)
);

CREATE TABLE IF NOT EXISTS grants (
    grant_id    BLOB PRIMARY KEY CHECK (length(grant_id) = 16),
    peer_id     BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    scope       TEXT NOT NULL,
    resource_id TEXT,
    operations  TEXT NOT NULL,
    approved_at INTEGER NOT NULL,
    expires_at  INTEGER,
    epoch       INTEGER NOT NULL CHECK (epoch >= 1)
);
CREATE INDEX IF NOT EXISTS idx_grants_peer_scope ON grants(peer_id, scope);

CREATE TABLE IF NOT EXISTS settings (
    namespace      TEXT NOT NULL,
    key            TEXT NOT NULL,
    schema_version INTEGER NOT NULL DEFAULT 1,
    value          TEXT NOT NULL,
    updated_at     INTEGER NOT NULL,
    PRIMARY KEY (namespace, key)
);

CREATE TABLE IF NOT EXISTS resource_roots (
    root_id                   BLOB PRIMARY KEY CHECK (length(root_id) = 16),
    owner_local               INTEGER NOT NULL CHECK (owner_local IN (0, 1)),
    type                      TEXT NOT NULL,
    platform_handle_encrypted BLOB NOT NULL,
    rights                    TEXT NOT NULL,
    provider_flags            TEXT NOT NULL DEFAULT '{}',
    label                     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS transfer_groups (
    group_id        BLOB PRIMARY KEY CHECK (length(group_id) = 16),
    created_at      INTEGER NOT NULL,
    source_snapshot TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS transfers (
    transfer_id      BLOB PRIMARY KEY CHECK (length(transfer_id) = 16),
    peer_id          BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    group_id         BLOB REFERENCES transfer_groups(group_id) ON DELETE SET NULL,
    direction        TEXT NOT NULL,
    state            TEXT NOT NULL,
    manifest_hash    BLOB NOT NULL,
    destination_root TEXT,
    collision_policy TEXT NOT NULL DEFAULT 'ask',
    total_bytes      INTEGER NOT NULL CHECK (total_bytes >= 0),
    committed_bytes  INTEGER NOT NULL DEFAULT 0 CHECK (committed_bytes >= 0),
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    expiry           INTEGER
);
CREATE INDEX IF NOT EXISTS idx_transfers_state_peer ON transfers(state, peer_id);

CREATE TABLE IF NOT EXISTS transfer_items (
    transfer_id     BLOB NOT NULL REFERENCES transfers(transfer_id) ON DELETE CASCADE,
    item_id         INTEGER NOT NULL CHECK (item_id >= 0),
    relative_path   TEXT NOT NULL,
    bytes           INTEGER NOT NULL CHECK (bytes >= 0),
    source_revision TEXT,
    content_hash    BLOB,
    temp_handle     TEXT,
    final_handle    TEXT,
    state           TEXT NOT NULL,
    PRIMARY KEY (transfer_id, item_id)
);

CREATE TABLE IF NOT EXISTS transfer_chunks (
    transfer_id   BLOB NOT NULL REFERENCES transfers(transfer_id) ON DELETE CASCADE,
    item_id       INTEGER NOT NULL,
    chunk_index   INTEGER NOT NULL CHECK (chunk_index >= 0),
    offset        INTEGER NOT NULL CHECK (offset >= 0),
    bytes         INTEGER NOT NULL CHECK (bytes >= 0),
    hash          BLOB NOT NULL,
    durable_state TEXT NOT NULL,
    PRIMARY KEY (transfer_id, item_id, chunk_index)
);

CREATE TABLE IF NOT EXISTS operations (
    peer_id      BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    module_id    TEXT NOT NULL,
    op_id        BLOB NOT NULL CHECK (length(op_id) = 16),
    request_hash BLOB NOT NULL,
    outcome_code TEXT NOT NULL,
    result_ref   TEXT,
    expiry       INTEGER,
    PRIMARY KEY (peer_id, module_id, op_id)
);

CREATE TABLE IF NOT EXISTS outbox (
    event_id          BLOB PRIMARY KEY CHECK (length(event_id) = 16),
    peer_id           BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    kind              TEXT NOT NULL,
    encrypted_payload BLOB NOT NULL,
    attempt           INTEGER NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    next_attempt      INTEGER NOT NULL,
    expiry            INTEGER,
    state             TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_outbox_state_next ON outbox(state, next_attempt);

CREATE TABLE IF NOT EXISTS cursors (
    peer_id       BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    stream_id     TEXT NOT NULL,
    last_revision INTEGER NOT NULL DEFAULT 0,
    updated_at    INTEGER NOT NULL,
    PRIMARY KEY (peer_id, stream_id)
);

CREATE TABLE IF NOT EXISTS clipboard_items (
    item_id       BLOB PRIMARY KEY CHECK (length(item_id) = 16),
    origin_peer   BLOB REFERENCES peers(peer_id) ON DELETE SET NULL,
    content_hash  BLOB NOT NULL,
    mime          TEXT NOT NULL,
    encrypted_ref BLOB NOT NULL,
    created_at    INTEGER NOT NULL,
    expiry        INTEGER,
    pinned        INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1))
);

CREATE TABLE IF NOT EXISTS notifications (
    peer_id           BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    notification_id   BLOB NOT NULL,
    revision          INTEGER NOT NULL,
    app_label         TEXT NOT NULL,
    encrypted_preview BLOB,
    posted_at         INTEGER NOT NULL,
    expiry            INTEGER,
    removed           INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
    PRIMARY KEY (peer_id, notification_id)
);

CREATE TABLE IF NOT EXISTS contacts_cache (
    peer_id          BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    contact_id       TEXT NOT NULL,
    revision         INTEGER NOT NULL,
    encrypted_fields BLOB NOT NULL,
    scope            TEXT NOT NULL,
    expiry           INTEGER,
    PRIMARY KEY (peer_id, contact_id)
);

CREATE TABLE IF NOT EXISTS call_history (
    peer_id           BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    call_id           TEXT NOT NULL,
    encrypted_summary BLOB NOT NULL,
    timestamp         INTEGER NOT NULL,
    expiry            INTEGER,
    PRIMARY KEY (peer_id, call_id)
);

CREATE TABLE IF NOT EXISTS sms_cache (
    peer_id          BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    message_id       TEXT NOT NULL,
    thread_id        TEXT NOT NULL,
    encrypted_fields BLOB NOT NULL,
    delivery_state   TEXT NOT NULL,
    expiry           INTEGER,
    PRIMARY KEY (peer_id, message_id)
);

CREATE TABLE IF NOT EXISTS media_index (
    peer_id            BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    media_id           TEXT NOT NULL,
    album_id           TEXT,
    revision           INTEGER NOT NULL,
    size               INTEGER NOT NULL CHECK (size >= 0),
    hash               BLOB,
    encrypted_metadata BLOB NOT NULL,
    owner_root         TEXT,
    PRIMARY KEY (peer_id, media_id)
);

CREATE TABLE IF NOT EXISTS cache_objects (
    cache_id       BLOB PRIMARY KEY CHECK (length(cache_id) = 16),
    peer_id        BLOB REFERENCES peers(peer_id) ON DELETE CASCADE,
    purpose        TEXT NOT NULL,
    content_hash   BLOB NOT NULL,
    encrypted_path BLOB NOT NULL,
    bytes          INTEGER NOT NULL CHECK (bytes >= 0),
    last_access    INTEGER NOT NULL,
    expiry         INTEGER
);

CREATE TABLE IF NOT EXISTS backup_jobs (
    job_id           BLOB PRIMARY KEY CHECK (length(job_id) = 16),
    source_peer      BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    destination_root TEXT NOT NULL,
    selection        TEXT NOT NULL,
    schedule         TEXT NOT NULL,
    cursor           TEXT,
    state            TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS backup_items (
    job_id       BLOB NOT NULL REFERENCES backup_jobs(job_id) ON DELETE CASCADE,
    media_id     TEXT NOT NULL,
    revision     INTEGER NOT NULL,
    hash         BLOB NOT NULL,
    transfer_id  BLOB,
    result       TEXT NOT NULL,
    completed_at INTEGER,
    PRIMARY KEY (job_id, media_id, revision)
);

CREATE TABLE IF NOT EXISTS sync_jobs (
    job_id     BLOB PRIMARY KEY CHECK (length(job_id) = 16),
    mode       TEXT NOT NULL,
    version    INTEGER NOT NULL DEFAULT 1,
    policy     TEXT NOT NULL,
    schedule   TEXT NOT NULL,
    state      TEXT NOT NULL,
    owner_id   BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_members (
    job_id      BLOB NOT NULL REFERENCES sync_jobs(job_id) ON DELETE CASCADE,
    member_id   TEXT NOT NULL,
    peer_id     BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    root_id     BLOB NOT NULL,
    role        TEXT NOT NULL,
    last_cursor TEXT,
    PRIMARY KEY (job_id, member_id)
);

CREATE TABLE IF NOT EXISTS sync_entries (
    job_id          BLOB NOT NULL REFERENCES sync_jobs(job_id) ON DELETE CASCADE,
    member_id       TEXT NOT NULL,
    path_key        TEXT NOT NULL,
    file_id         TEXT,
    revision_vector TEXT NOT NULL,
    hash            BLOB,
    size            INTEGER NOT NULL CHECK (size >= 0),
    mtime           INTEGER NOT NULL,
    tombstone       INTEGER NOT NULL DEFAULT 0 CHECK (tombstone IN (0, 1)),
    base_hash       BLOB,
    PRIMARY KEY (job_id, member_id, path_key)
);

CREATE TABLE IF NOT EXISTS sync_conflicts (
    conflict_id BLOB PRIMARY KEY CHECK (length(conflict_id) = 16),
    job_id      BLOB NOT NULL REFERENCES sync_jobs(job_id) ON DELETE CASCADE,
    path_key    TEXT NOT NULL,
    versions    TEXT NOT NULL,
    state       TEXT NOT NULL,
    resolution  TEXT
);

CREATE TABLE IF NOT EXISTS file_versions (
    version_id  BLOB PRIMARY KEY CHECK (length(version_id) = 16),
    job_id      BLOB NOT NULL REFERENCES sync_jobs(job_id) ON DELETE CASCADE,
    entry_id    TEXT NOT NULL,
    hash        BLOB NOT NULL,
    content_ref TEXT NOT NULL,
    bytes       INTEGER NOT NULL CHECK (bytes >= 0),
    created_at  INTEGER NOT NULL,
    expiry      INTEGER
);

CREATE TABLE IF NOT EXISTS sessions (
    session_id      BLOB PRIMARY KEY CHECK (length(session_id) = 16),
    peer_id         BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    kind            TEXT NOT NULL,
    mode            TEXT NOT NULL,
    state           TEXT NOT NULL,
    started_at      INTEGER NOT NULL,
    ended_at        INTEGER,
    reason          TEXT,
    quality_summary TEXT
);

CREATE TABLE IF NOT EXISTS handoff_items (
    activity_id          BLOB PRIMARY KEY CHECK (length(activity_id) = 16),
    peer_id              BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    type                 TEXT NOT NULL,
    encrypted_descriptor BLOB NOT NULL,
    expires_at           INTEGER NOT NULL,
    state                TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS inbox_messages (
    message_id     BLOB PRIMARY KEY CHECK (length(message_id) = 16),
    origin_id      BLOB NOT NULL CHECK (length(origin_id) = 32),
    thread_id      BLOB NOT NULL CHECK (length(thread_id) = 16),
    encrypted_body BLOB NOT NULL,
    attachment_ref TEXT,
    pinned         INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    created_at     INTEGER NOT NULL,
    expiry         INTEGER
);

CREATE TABLE IF NOT EXISTS inbox_deliveries (
    message_id BLOB NOT NULL REFERENCES inbox_messages(message_id) ON DELETE CASCADE,
    peer_id    BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    state      TEXT NOT NULL,
    ack_at     INTEGER,
    read_at    INTEGER,
    PRIMARY KEY (message_id, peer_id)
);

CREATE TABLE IF NOT EXISTS health_samples (
    peer_id     BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    metric_id   TEXT NOT NULL,
    sampled_at  INTEGER NOT NULL,
    value       TEXT NOT NULL,
    unit        TEXT NOT NULL,
    source      TEXT NOT NULL,
    stale_after INTEGER NOT NULL,
    PRIMARY KEY (peer_id, metric_id, sampled_at)
);

CREATE TABLE IF NOT EXISTS layouts (
    layout_id    BLOB PRIMARY KEY CHECK (length(layout_id) = 16),
    revision     INTEGER NOT NULL DEFAULT 1,
    device_rects TEXT NOT NULL,
    orientations TEXT NOT NULL,
    transforms   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS remote_profiles (
    profile_id        BLOB PRIMARY KEY CHECK (length(profile_id) = 16),
    kind              TEXT NOT NULL,
    validated_mapping TEXT NOT NULL,
    target_scope      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS automation_rules (
    rule_id     BLOB PRIMARY KEY CHECK (length(rule_id) = 16),
    version     INTEGER NOT NULL DEFAULT 1,
    executor_id BLOB NOT NULL,
    enabled     INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    definition  TEXT NOT NULL,
    cooldown    INTEGER NOT NULL DEFAULT 0 CHECK (cooldown >= 0),
    policy      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS automation_runs (
    run_id           BLOB PRIMARY KEY CHECK (length(run_id) = 16),
    rule_id          BLOB NOT NULL REFERENCES automation_rules(rule_id) ON DELETE CASCADE,
    trigger_event_id TEXT NOT NULL,
    state            TEXT NOT NULL,
    started_at       INTEGER NOT NULL,
    deadline         INTEGER,
    UNIQUE (rule_id, trigger_event_id)
);

CREATE TABLE IF NOT EXISTS automation_steps (
    run_id      BLOB NOT NULL REFERENCES automation_runs(run_id) ON DELETE CASCADE,
    node_id     TEXT NOT NULL,
    attempt     INTEGER NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    op_id       BLOB,
    state       TEXT NOT NULL,
    result_code TEXT,
    updated_at  INTEGER NOT NULL,
    PRIMARY KEY (run_id, node_id)
);

CREATE TABLE IF NOT EXISTS plugins (
    plugin_id      TEXT PRIMARY KEY,
    version        TEXT NOT NULL,
    manifest       TEXT NOT NULL,
    publisher_hash TEXT NOT NULL,
    state          TEXT NOT NULL,
    storage_ref    TEXT
);

CREATE TABLE IF NOT EXISTS plugin_grants (
    plugin_id   TEXT NOT NULL REFERENCES plugins(plugin_id) ON DELETE CASCADE,
    scope       TEXT NOT NULL,
    peer_id     BLOB NOT NULL REFERENCES peers(peer_id) ON DELETE CASCADE,
    approved_at INTEGER NOT NULL,
    expiry      INTEGER,
    PRIMARY KEY (plugin_id, scope, peer_id)
);

CREATE TABLE IF NOT EXISTS audit_events (
    event_id    BLOB PRIMARY KEY CHECK (length(event_id) = 16),
    peer_id     BLOB,
    module_id   TEXT NOT NULL,
    action_code TEXT NOT NULL,
    outcome     TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    session_id  BLOB
);
CREATE INDEX IF NOT EXISTS idx_audit_created_at ON audit_events(created_at);
