use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use unify_types::UnifyError;

/// Declarative workflow DAG node (M24-T01). No arbitrary code execution.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkflowNode {
    pub id: String,
    pub action_type: String,
    pub next: Vec<String>,
    pub requires_consent: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkflowDefinition {
    pub rule_id: String,
    pub version: u32,
    pub trigger: String,
    pub nodes: Vec<WorkflowNode>,
}

/// Result of a side-effect-free dry run of a workflow DAG (M24-T05).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DryRunStep {
    pub node_id: String,
    pub action_type: String,
    pub outcome: String,
}

/// Validate that a workflow DAG has no cycles or dangling edges.
pub fn validate_dag(def: &WorkflowDefinition) -> Result<(), UnifyError> {
    let mut adjacency: HashMap<&str, Vec<&str>> = HashMap::new();
    for node in &def.nodes {
        adjacency.insert(
            node.id.as_str(),
            node.next.iter().map(String::as_str).collect(),
        );
    }

    for node in &def.nodes {
        for target in &node.next {
            if !adjacency.contains_key(target.as_str()) {
                return Err(UnifyError::InvalidArgument(format!(
                    "dangling edge {} -> {target}",
                    node.id
                )));
            }
        }
    }

    fn dfs<'a>(
        node: &'a str,
        adj: &HashMap<&'a str, Vec<&'a str>>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> Result<(), UnifyError> {
        if visited.contains(node) {
            return Ok(());
        }
        if !visiting.insert(node) {
            return Err(UnifyError::InvalidArgument(format!(
                "cycle detected at workflow node '{node}'"
            )));
        }
        if let Some(nexts) = adj.get(node) {
            for &n in nexts {
                dfs(n, adj, visiting, visited)?;
            }
        }
        visiting.remove(node);
        visited.insert(node);
        Ok(())
    }

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for node in &def.nodes {
        dfs(node.id.as_str(), &adjacency, &mut visiting, &mut visited)?;
    }
    Ok(())
}

/// Execute a workflow dry run without side effects or private data access.
pub fn dry_run_workflow(def: &WorkflowDefinition) -> Result<Vec<DryRunStep>, UnifyError> {
    validate_dag(def)?;
    Ok(def
        .nodes
        .iter()
        .map(|n| DryRunStep {
            node_id: n.id.clone(),
            action_type: n.action_type.clone(),
            outcome: if n.requires_consent {
                "would_prompt_consent".into()
            } else {
                "would_execute".into()
            },
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    Completed,
    WaitingConsent,
    SkippedDuplicate,
    SkippedCooldown,
}

/// Real stateful workflow executor with trigger deduplication, cooldown enforcement,
/// and mandatory consent gates for sensitive actions (M24-T04).
#[derive(Default)]
pub struct WorkflowExecutor {
    seen_triggers: HashSet<(String, String)>,
    last_run_ms: HashMap<String, i64>,
}

impl WorkflowExecutor {
    pub fn execute<F>(
        &mut self,
        def: &WorkflowDefinition,
        trigger_event_id: &str,
        cooldown_ms: i64,
        now_ms: i64,
        mut dispatch: F,
    ) -> Result<ExecutionStatus, UnifyError>
    where
        F: FnMut(&WorkflowNode) -> Result<(), UnifyError>,
    {
        validate_dag(def)?;
        let dedup_key = (def.rule_id.clone(), trigger_event_id.to_string());
        if !self.seen_triggers.insert(dedup_key) {
            return Ok(ExecutionStatus::SkippedDuplicate);
        }
        if let Some(&prev) = self.last_run_ms.get(&def.rule_id) {
            if now_ms.saturating_sub(prev) < cooldown_ms {
                return Ok(ExecutionStatus::SkippedCooldown);
            }
        }
        self.last_run_ms.insert(def.rule_id.clone(), now_ms);

        for node in &def.nodes {
            if node.requires_consent {
                // Automation must NEVER silently start camera, mic, screen capture, or remote input.
                return Ok(ExecutionStatus::WaitingConsent);
            }
            dispatch(node)?;
        }
        Ok(ExecutionStatus::Completed)
    }
}

/// Built-in workflow templates from Master Implementation Plan §8 M24-T06.
pub fn builtin_templates() -> Vec<WorkflowDefinition> {
    vec![
        WorkflowDefinition {
            rule_id: "tpl.study_mode".into(),
            version: 1,
            trigger: "manual".into(),
            nodes: vec![
                WorkflowNode { id: "display".into(), action_type: "offer_display".into(), next: vec!["dnd".into()], requires_consent: true },
                WorkflowNode { id: "dnd".into(), action_type: "request_dnd".into(), next: vec![], requires_consent: false },
            ],
        },
        WorkflowDefinition {
            rule_id: "tpl.photo_backup".into(),
            version: 1,
            trigger: "charging_unmetered".into(),
            nodes: vec![
                WorkflowNode { id: "backup".into(), action_type: "m07_backup_one_way".into(), next: vec![], requires_consent: false },
            ],
        },
        WorkflowDefinition {
            rule_id: "tpl.desk_departure".into(),
            version: 1,
            trigger: "peer_absent".into(),
            nodes: vec![
                WorkflowNode { id: "warn".into(), action_type: "notify_warning".into(), next: vec!["lock".into()], requires_consent: false },
                WorkflowNode { id: "lock".into(), action_type: "native_lock_pc".into(), next: vec![], requires_consent: false },
            ],
        },
        WorkflowDefinition {
            rule_id: "tpl.transfer_complete".into(),
            version: 1,
            trigger: "transfer_completed".into(),
            nodes: vec![
                WorkflowNode { id: "offer".into(), action_type: "offer_open_folder".into(), next: vec![], requires_consent: false },
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dag_validator_rejects_cycles() {
        let cyclic = WorkflowDefinition {
            rule_id: "r1".into(),
            version: 1,
            trigger: "manual".into(),
            nodes: vec![
                WorkflowNode { id: "a".into(), action_type: "notify".into(), next: vec!["b".into()], requires_consent: false },
                WorkflowNode { id: "b".into(), action_type: "note".into(), next: vec!["a".into()], requires_consent: false },
            ],
        };
        assert!(validate_dag(&cyclic).is_err());
    }

    #[test]
    fn all_builtin_templates_validate_and_dry_run() {
        for tpl in builtin_templates() {
            let steps = dry_run_workflow(&tpl).unwrap();
            assert!(!steps.is_empty());
        }
    }

    #[test]
    fn executor_dedups_enforces_cooldown_and_halts_for_consent() {
        let mut exec = WorkflowExecutor::default();
        let mut ran = Vec::new();
        let backup = builtin_templates()
            .into_iter()
            .find(|t| t.rule_id == "tpl.photo_backup")
            .unwrap();
        let study = builtin_templates()
            .into_iter()
            .find(|t| t.rule_id == "tpl.study_mode")
            .unwrap();

        let status = exec
            .execute(&backup, "evt-1", 10_000, 1_000, |n| {
                ran.push(n.id.clone());
                Ok(())
            })
            .unwrap();
        assert_eq!(status, ExecutionStatus::Completed);
        assert_eq!(ran, vec!["backup"]);

        // Duplicate trigger rejected
        assert_eq!(
            exec.execute(&backup, "evt-1", 10_000, 2_000, |_| Ok(())).unwrap(),
            ExecutionStatus::SkippedDuplicate
        );
        // Cooldown enforced
        assert_eq!(
            exec.execute(&backup, "evt-2", 10_000, 5_000, |_| Ok(())).unwrap(),
            ExecutionStatus::SkippedCooldown
        );
        // Consent-gated template never runs silently
        assert_eq!(
            exec.execute(&study, "evt-3", 0, 20_000, |_| panic!("must not execute without consent"))
                .unwrap(),
            ExecutionStatus::WaitingConsent
        );
    }
}
