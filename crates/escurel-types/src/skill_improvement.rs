//! Fixed, hash-bound contract for instruction-only skill evaluation.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const EVALUATOR_VERSION: &str = "text-assertions-v1";
pub const MAX_INPUT_BYTES: usize = 32_768;
pub const MAX_OUTPUT_TOKENS: u64 = 4_096;
pub const TIMEOUT_MS: u64 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluationConfiguration {
    pub harness: String,
    pub model: String,
    pub max_attempts: u32,
    pub evaluator_version: String,
    pub samples_per_case: u32,
    pub tool_policy: String,
    pub max_turns: u32,
    pub max_input_tokens: u64,
    pub max_output_tokens: u64,
    pub timeout_ms: u64,
}
impl EvaluationConfiguration {
    pub fn bound(harness: &str, model: &str, max_attempts: u32) -> Self {
        Self {
            harness: harness.to_owned(),
            model: model.to_owned(),
            max_attempts,
            evaluator_version: EVALUATOR_VERSION.to_owned(),
            samples_per_case: 1,
            tool_policy: "none".to_owned(),
            max_turns: 1,
            max_input_tokens: MAX_INPUT_BYTES as u64,
            max_output_tokens: MAX_OUTPUT_TOKENS,
            timeout_ms: TIMEOUT_MS,
        }
    }
    pub fn valid(&self) -> bool {
        !self.harness.trim().is_empty()
            && self.harness.len() <= 128
            && !self.model.trim().is_empty()
            && self.model.len() <= 256
            && (1..=3).contains(&self.max_attempts)
            && *self == Self::bound(&self.harness, &self.model, self.max_attempts)
    }
    pub fn sha256(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(self).expect("fixed configuration serializes"))
        )
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluationSuite {
    pub cases: Vec<EvaluationCase>,
    pub acceptance: AcceptancePolicy,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluationCase {
    pub id: String,
    pub input: String,
    pub contains: Vec<String>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptancePolicy {
    pub candidate_passes_all: bool,
    pub no_regressions: bool,
}
impl EvaluationSuite {
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        (1..=20).contains(&self.cases.len())
            && self.acceptance.candidate_passes_all
            && self.acceptance.no_regressions
            && self.cases.iter().all(|case| {
                !case.id.trim().is_empty()
                    && case.id.len() <= 128
                    && ids.insert(&case.id)
                    && case.input.len() <= 8192
                    && (1..=20).contains(&case.contains.len())
                    && case
                        .contains
                        .iter()
                        .all(|s| !s.trim().is_empty() && s.len() <= 2048)
            })
    }
}
