//! The serializable task payload the adapter hands its harness subprocess.
//!
//! A [`crate::Harness`] adapter cannot pass an in-process `TaskContext`
//! across a process boundary, so it projects the parts a harness needs into
//! this JSON-serializable [`HarnessTask`] and writes it to the child's
//! stdin. The scoped bearer rides in `token` so the harness authenticates
//! to `/mcp` as the agent — the adapter never makes escurel writes itself.

use escurel_runner_core::TaskContext;
use serde::{Deserialize, Serialize};

/// The task a harness subprocess reads on stdin: instructions, input,
/// the `/mcp` endpoint, the allowed-tool surface, and the scoped bearer.
///
/// This is the harness wire contract — the same JSON shape every adapter
/// hands every harness, so a harness binary stays adapter-agnostic.
#[derive(Clone, Serialize, Deserialize)]
pub struct HarnessTask {
    /// The agent's instructions (skill body + task framing + event).
    pub instructions: String,
    /// The agent's input (event + instance state + history).
    pub input: String,
    /// The gateway `/mcp` endpoint the harness calls.
    pub mcp_endpoint: String,
    /// The narrowed tool surface the run may call.
    pub allowed_tools: Vec<String>,
    /// Tenant-scoped bearer for the `/mcp` toolset.
    pub token: String,
}

impl HarnessTask {
    /// Project a [`TaskContext`] into the serializable wire payload. This is
    /// the single point where the packaged scoped token is read out of the
    /// `TaskContext`'s opaque holder for transport to the subprocess.
    pub fn from_context(ctx: &TaskContext) -> Self {
        Self {
            instructions: ctx.instructions.clone(),
            input: ctx.input.clone(),
            mcp_endpoint: ctx.mcp_endpoint.clone(),
            allowed_tools: ctx.allowed_tools.clone(),
            token: ctx.token_str().to_owned(),
        }
    }
}

/// Everything but the bearer, which must not reach a log.
impl std::fmt::Debug for HarnessTask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HarnessTask")
            .field("instructions", &self.instructions)
            .field("input", &self.input)
            .field("mcp_endpoint", &self.mcp_endpoint)
            .field("allowed_tools", &self.allowed_tools)
            .field("token", &escurel_types::redact::REDACTED)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_shows_the_task_but_not_its_token() {
        let task = HarnessTask {
            instructions: "fold it".to_owned(),
            input: String::new(),
            mcp_endpoint: "http://gw/mcp".to_owned(),
            allowed_tools: Vec::new(),
            token: "run-bearer-0123456789".to_owned(),
        };
        let text = format!("{task:?}");
        assert!(
            text.contains("fold it") && !text.contains("run-bearer"),
            "{text}"
        );
        assert!(serde_json::to_string(&task).unwrap().contains("run-bearer"));
    }
}
