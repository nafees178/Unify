use chrono::Utc;
use unify_db::Database;
use unify_types::{GrantEpoch, PeerId, TrustState, UnifyError};

/// Context for evaluating the four independent authorization gates (§9.1):
/// 1. Trusted authenticated identity
/// 2. Current local module/peer/resource grant (matching grant epoch)
/// 3. Current OS permission and supported capability
/// 4. Fresh interactive session consent/lease when required
pub struct AuthzRequest<'a> {
    pub peer_id: PeerId,
    pub scope: &'a str,
    pub resource_id: Option<&'a str>,
    pub operation: &'a str,
    pub os_permission_granted: bool,
    pub capability_supported: bool,
    pub requires_fresh_consent: bool,
    pub has_fresh_consent: bool,
}

/// Evaluate all four gates against the local SQLite database. Default deny.
pub fn evaluate_request(db: &Database, req: &AuthzRequest<'_>) -> Result<GrantEpoch, UnifyError> {
    // Gate 1: Trusted authenticated identity
    let peer = db
        .get_peer(&req.peer_id)?
        .ok_or_else(|| UnifyError::Untrusted(format!("unknown peer {}", req.peer_id.short_hex())))?;

    match peer.trust_state {
        TrustState::Trusted => {}
        TrustState::Revoked => {
            return Err(UnifyError::Revoked(format!(
                "peer {} is revoked",
                req.peer_id.short_hex()
            )));
        }
        _ => {
            return Err(UnifyError::Untrusted(format!(
                "peer {} is not trusted",
                req.peer_id.short_hex()
            )));
        }
    }

    // Gate 3: OS permission and capability check
    if !req.capability_supported {
        return Err(UnifyError::Unsupported(format!(
            "capability {} not supported on this endpoint",
            req.scope
        )));
    }
    if !req.os_permission_granted {
        return Err(UnifyError::PermissionRequired(format!(
            "OS permission required for {}",
            req.scope
        )));
    }

    // Gate 2: Local resource grant matching current epoch
    let now_ms = Utc::now().timestamp_millis();
    let granted = db.has_active_grant(
        &req.peer_id,
        req.scope,
        req.resource_id,
        req.operation,
        now_ms,
        peer.grant_epoch,
    )?;
    if !granted {
        return Err(UnifyError::UserDeclined(format!(
            "no active grant for scope={} op={}",
            req.scope, req.operation
        )));
    }

    // Gate 4: Fresh interactive consent for sensitive/live sessions
    if req.requires_fresh_consent && !req.has_fresh_consent {
        return Err(UnifyError::UserDeclined(format!(
            "fresh local consent required for {}",
            req.scope
        )));
    }

    Ok(peer.grant_epoch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unify_db::{GrantRecord, PeerRecord};
    use unify_types::OperationId;

    #[test]
    fn four_gate_authorization_denies_by_default() {
        let db = Database::open_in_memory().unwrap();
        let peer_id = PeerId([3u8; 32]);

        let base_req = AuthzRequest {
            peer_id,
            scope: "m01.transfer",
            resource_id: None,
            operation: "send",
            os_permission_granted: true,
            capability_supported: true,
            requires_fresh_consent: false,
            has_fresh_consent: false,
        };
        assert!(evaluate_request(&db, &base_req).is_err());

        db.upsert_peer(&PeerRecord {
            peer_id,
            public_key: vec![1u8; 32],
            alias: None,
            reported_name: "Tablet".into(),
            device_type: "tablet".into(),
            trust_state: TrustState::Trusted,
            grant_epoch: GrantEpoch(1),
            paired_at: Some(10),
            last_seen: Some(10),
        })
        .unwrap();

        // Still denied without explicit grant.
        assert!(evaluate_request(&db, &base_req).is_err());

        db.insert_grant(&GrantRecord {
            grant_id: OperationId::new(),
            peer_id,
            scope: "m01.transfer".into(),
            resource_id: None,
            operations: "send".into(),
            approved_at: 10,
            expires_at: None,
            epoch: GrantEpoch(1),
        })
        .unwrap();

        assert_eq!(evaluate_request(&db, &base_req).unwrap(), GrantEpoch(1));

        // Fresh consent gate enforced.
        let sensitive_req = AuthzRequest {
            requires_fresh_consent: true,
            has_fresh_consent: false,
            ..base_req
        };
        assert!(evaluate_request(&db, &sensitive_req).is_err());
    }
}
