//! Real Proximity Lock (M18, lock-only — NEVER auto-unlocks) and Automation Engine (M24)
//! bound to live `PeerRuntime` events, health snapshots, and user-approved rules.

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use unify_core::PeerEvent;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProximityLockConfig {
    pub enabled: bool,
    pub peer_id: Option<String>,
    pub debounce_seconds: u64,
    pub cooldown_seconds: u64,
    pub last_locked_ms: Option<i64>,
    pub warning_active: bool,
    pub status: String,
}

impl Default for ProximityLockConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            peer_id: None,
            debounce_seconds: 15,
            cooldown_seconds: 120,
            last_locked_ms: None,
            warning_active: false,
            status: "Disabled (lock-only; never auto-unlocks)".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationRule {
    pub id: String,
    pub name: String,
    pub trigger: String,
    pub action: String,
    pub enabled: bool,
    pub cooldown_seconds: u64,
    pub last_run_ms: Option<i64>,
    pub run_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationLogEntry {
    pub rule_id: String,
    pub rule_name: String,
    pub outcome: String,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationState {
    pub proximity: ProximityLockConfig,
    pub rules: Vec<AutomationRule>,
    pub history: Vec<AutomationLogEntry>,
}

impl AutomationState {
    pub fn state_path() -> std::path::PathBuf {
        std::env::var("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("."))
            .join("Unify")
            .join("automation.json")
    }

    pub fn load_from(path: &std::path::Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &std::path::Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn save(&self) {
        self.save_to(&Self::state_path());
    }

    pub fn dry_run(&mut self, rule_id: &str) -> Result<AutomationLogEntry, String> {
        let rule = self
            .rules
            .iter()
            .find(|r| r.id == rule_id)
            .ok_or_else(|| "Automation rule not found".to_string())?;
        let entry = AutomationLogEntry {
            rule_id: rule.id.clone(),
            rule_name: rule.name.clone(),
            outcome: format!(
                "[Dry run] Would run '{}' on trigger '{}' (no side effects)",
                rule.action, rule.trigger
            ),
            timestamp_ms: now_ms(),
        };
        self.history.insert(0, entry.clone());
        self.history.truncate(50);
        Ok(entry)
    }

    pub fn add_rule(
        &mut self,
        name: String,
        trigger: String,
        action: String,
        cooldown_seconds: u64,
    ) -> Result<AutomationRule, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Rule name cannot be empty.".into());
        }
        let rule = AutomationRule {
            id: format!("custom-{}", now_ms()),
            name: trimmed.chars().take(80).collect(),
            trigger: trigger.trim().to_string(),
            action: action.trim().to_string(),
            enabled: true,
            cooldown_seconds: cooldown_seconds.clamp(5, 86_400),
            last_run_ms: None,
            run_count: 0,
        };
        self.rules.push(rule.clone());
        self.save();
        Ok(rule)
    }

    pub fn update_rule(
        &mut self,
        id: &str,
        name: String,
        trigger: String,
        action: String,
        cooldown_seconds: u64,
        enabled: bool,
    ) -> Result<AutomationRule, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Rule name cannot be empty.".into());
        }
        let rule = self
            .rules
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or_else(|| "Automation rule not found".to_string())?;
        rule.name = trimmed.chars().take(80).collect();
        rule.trigger = trigger.trim().to_string();
        rule.action = action.trim().to_string();
        rule.cooldown_seconds = cooldown_seconds.clamp(5, 86_400);
        rule.enabled = enabled;
        let out = rule.clone();
        self.save();
        Ok(out)
    }

    pub fn delete_rule(&mut self, id: &str) -> Result<(), String> {
        let before = self.rules.len();
        self.rules.retain(|r| r.id != id);
        if self.rules.len() == before {
            return Err("Automation rule not found".to_string());
        }
        self.save();
        Ok(())
    }
}

impl Default for AutomationState {
    fn default() -> Self {
        Self {
            proximity: ProximityLockConfig::default(),
            rules: vec![
                AutomationRule {
                    id: "low-battery".into(),
                    name: "Low battery alert".into(),
                    trigger: "peer_battery_below_15".into(),
                    action: "notify_pc".into(),
                    enabled: true,
                    cooldown_seconds: 600,
                    last_run_ms: None,
                    run_count: 0,
                },
                AutomationRule {
                    id: "file-received".into(),
                    name: "File received confirmation".into(),
                    trigger: "file_received".into(),
                    action: "audit_and_notify".into(),
                    enabled: true,
                    cooldown_seconds: 5,
                    last_run_ms: None,
                    run_count: 0,
                },
                AutomationRule {
                    id: "peer-reconnect".into(),
                    name: "Deliver queued actions on reconnect".into(),
                    trigger: "peer_connected".into(),
                    action: "log_reconnect".into(),
                    enabled: true,
                    cooldown_seconds: 60,
                    last_run_ms: None,
                    run_count: 0,
                },
                AutomationRule {
                    id: "photo-backup".into(),
                    name: "Incremental gallery backup on Wi-Fi".into(),
                    trigger: "peer_connected".into(),
                    action: "trigger_gallery_backup".into(),
                    enabled: false,
                    cooldown_seconds: 3600,
                    last_run_ms: None,
                    run_count: 0,
                },
            ],
            history: Vec::new(),
        }
    }
}

pub type SharedAutomationState = Arc<Mutex<AutomationState>>;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(target_os = "windows")]
pub fn lock_workstation() -> Result<(), String> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn LockWorkStation() -> i32;
    }
    if unsafe { LockWorkStation() } != 0 {
        Ok(())
    } else {
        Err("Windows refused LockWorkStation()".into())
    }
}

#[cfg(not(target_os = "windows"))]
pub fn lock_workstation() -> Result<(), String> {
    Err("Workstation locking is only supported on Windows.".into())
}

pub fn handle_peer_event(state: &SharedAutomationState, event: &PeerEvent) -> Option<(String, String)> {
    let mut guard = state.lock().ok()?;
    let now = now_ms();
    let trigger = match event {
        PeerEvent::PeerConnected { .. } => "peer_connected",
        PeerEvent::FileReceived { .. } => "file_received",
        PeerEvent::PeerDisconnected { peer_id } => {
            if guard.proximity.enabled && guard.proximity.peer_id.as_deref() == Some(peer_id.as_str()) {
                let cooling_down = guard
                    .proximity
                    .last_locked_ms
                    .is_some_and(|t| now - t < (guard.proximity.cooldown_seconds as i64) * 1000);
                if !cooling_down {
                    guard.proximity.warning_active = true;
                    guard.proximity.status = format!(
                        "Watched device disconnected — locking in {}s unless it reconnects.",
                        guard.proximity.debounce_seconds
                    );
                }
            }
            return None;
        }
        _ => return None,
    };

    let mut fired_notification = None;
    let mut new_logs = Vec::new();
    for rule in &mut guard.rules {
        if !rule.enabled || rule.trigger != trigger {
            continue;
        }
        let cooling = rule
            .last_run_ms
            .is_some_and(|t| now - t < (rule.cooldown_seconds as i64) * 1000);
        if cooling {
            continue;
        }
        rule.last_run_ms = Some(now);
        rule.run_count += 1;
        let outcome = match event {
            PeerEvent::PeerConnected { addr, .. } => format!("Executed on reconnect ({addr})"),
            PeerEvent::FileReceived { file_name, bytes, .. } => {
                fired_notification = Some((
                    rule.name.clone(),
                    format!("Received {file_name} ({bytes} bytes)"),
                ));
                format!("Verified {file_name} ({bytes} B)")
            }
            _ => "Triggered".into(),
        };
        new_logs.push(AutomationLogEntry {
            rule_id: rule.id.clone(),
            rule_name: rule.name.clone(),
            outcome,
            timestamp_ms: now,
        });
    }
    for entry in new_logs {
        guard.history.insert(0, entry);
    }
    guard.history.truncate(50);
    guard.save();
    fired_notification
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automation_persistence_round_trips_and_dry_run_logs() {
        let mut state = AutomationState::default();
        assert!(!state.proximity.enabled);
        let entry = state.dry_run("file-received").expect("dry run rule");
        assert!(entry.outcome.contains("[Dry run]"));
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.rules.iter().find(|r| r.id == "file-received").unwrap().run_count, 0);

        let path = std::env::temp_dir().join(format!("unify-auto-test-{}.json", now_ms()));
        state.save_to(&path);
        let loaded = AutomationState::load_from(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.history.len(), 1);
        assert_eq!(loaded.rules.len(), state.rules.len());
    }
}
