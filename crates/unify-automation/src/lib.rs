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
                WorkflowNode {
                    id: "a".into(),
                    action_type: "notify".into(),
                    next: vec!["b".into()],
                    requires_consent: false,
                },
                WorkflowNode {
                    id: "b".into(),
                    action_type: "note".into(),
                    next: vec!["a".into()],
                    requires_consent: false,
                },
            ],
        };
        assert!(validate_dag(&cyclic).is_err());
    }
}
