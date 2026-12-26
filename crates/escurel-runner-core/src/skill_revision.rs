//! Private captured instructions and public metadata for one run. No bearer/config secrets.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRevision {
    pub page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub sha256: String,
    pub hash_kind: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillInstructions {
    pub revision: SkillRevision,
    pub body: String,
    pub autonomy: crate::Autonomy,
}

impl std::fmt::Debug for SkillInstructions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SkillInstructions")
            .field("revision", &self.revision)
            .field("autonomy", &self.autonomy)
            .finish_non_exhaustive()
    }
}

impl SkillInstructions {
    pub fn capture(page_id: &str, page: &escurel_types::ExpandResponse) -> Self {
        Self {
            revision: SkillRevision {
                page_id: page_id.to_owned(),
                version: page.version.clone(),
                hash_kind: if page.content_sha256.is_some() {
                    "stored_markdown"
                } else {
                    "effective_skill"
                }
                .to_owned(),
                sha256: page.content_sha256.clone().unwrap_or_else(|| {
                    format!(
                        "{:x}",
                        Sha256::digest(format!("{}\n{}", page.frontmatter, page.body))
                    )
                }),
            },
            body: page.body.clone(),
            autonomy: crate::Autonomy::from_frontmatter(&page.frontmatter),
        }
    }
}

/// Retained for the lifetime of the runner ledger, including after an explicit retry.
/// Credentials are freshly minted for every attempt and are never part of this record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunPolicy {
    pub skill: crate::SkillContract,
    pub harness: String,
    pub model: Option<String>,
    #[serde(default)]
    pub thinking: Option<escurel_types::runtime::ThinkingLevel>,
    pub agent: Option<String>,
}
