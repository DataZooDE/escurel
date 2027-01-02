//! MCP tool-surface profile shared across `escurel-server` and `escurel-cli`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// MCP tool-surface profile (`ESCUREL_MCP_TOOL_PROFILE`, `?profile=`,
/// `X-Escurel-Profile`, `escurel mcp --profile`, `escurel connect --profile`).
///
/// Ordered from narrowest to widest (`Personal < Knowledge < Agent < Full`) so
/// per-request overrides can be intersected via [`Ord::min`] and can never
/// widen a server baseline or caller role.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ToolProfile {
    /// Core personal / small-team KB tools (19 tools: KB + export + inbox triage + draft review, compact descriptions, < 16 KB).
    Personal,
    /// Knowledge workspace tools (23 tools: Personal + blob/validate/events/query).
    Knowledge,
    /// Full agent-callable surface (all `scope: "agent"` tools).
    Agent,
    /// Entire MCP surface (all agent + admin tools; default).
    #[default]
    Full,
}

impl ToolProfile {
    /// Canonical lowercase profile names in narrowest-to-widest order.
    pub const ALL_NAMES: [&'static str; 4] = ["personal", "knowledge", "agent", "full"];

    /// Parse a profile name (`full` | `agent` | `knowledge` | `personal`), case-insensitively.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "full" => Ok(Self::Full),
            "agent" => Ok(Self::Agent),
            "knowledge" => Ok(Self::Knowledge),
            "personal" => Ok(Self::Personal),
            other => Err(format!(
                "unknown MCP tool profile `{other}`; expected `full`, `agent`, `knowledge`, or `personal`"
            )),
        }
    }

    /// Canonical lowercase profile name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Knowledge => "knowledge",
            Self::Agent => "agent",
            Self::Full => "full",
        }
    }
}

impl fmt::Display for ToolProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ToolProfile {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ord_and_roundtrip_invariants() {
        assert!(ToolProfile::Personal < ToolProfile::Knowledge);
        assert!(ToolProfile::Knowledge < ToolProfile::Agent);
        assert!(ToolProfile::Agent < ToolProfile::Full);
        assert_eq!(ToolProfile::default(), ToolProfile::Full);

        for name in ToolProfile::ALL_NAMES {
            let parsed: ToolProfile = name.parse().unwrap();
            assert_eq!(parsed.as_str(), name);
            assert_eq!(parsed.to_string(), name);
            let json = serde_json::to_string(&parsed).unwrap();
            let back: ToolProfile = serde_json::from_str(&json).unwrap();
            assert_eq!(back, parsed);
        }

        assert_eq!(ToolProfile::parse("  PeRsOnAl "), Ok(ToolProfile::Personal));
        assert!(ToolProfile::parse("").is_err());
        assert!(ToolProfile::parse("   ").is_err());
        assert!(ToolProfile::parse("bogus").is_err());
    }
}
