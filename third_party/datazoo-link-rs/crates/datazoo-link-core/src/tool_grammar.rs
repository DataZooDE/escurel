pub const HARD_MAX_TOOL_NAME_LEN: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolGrammarKind {
    DottedPackTool,
    SimpleIdentifier,
    DottedOrSimple,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolGrammar {
    pub kind: ToolGrammarKind,
    pub max_len: usize,
}

impl Default for ToolGrammar {
    fn default() -> Self {
        Self::dotted_or_simple(128)
    }
}

impl ToolGrammar {
    pub const fn dotted_pack_tool(max_len: usize) -> Self {
        Self {
            kind: ToolGrammarKind::DottedPackTool,
            max_len,
        }
    }

    pub const fn simple_identifier(max_len: usize) -> Self {
        Self {
            kind: ToolGrammarKind::SimpleIdentifier,
            max_len,
        }
    }

    pub const fn dotted_or_simple(max_len: usize) -> Self {
        Self {
            kind: ToolGrammarKind::DottedOrSimple,
            max_len,
        }
    }

    pub fn is_valid(&self, name: &str) -> bool {
        let limit = self.max_len.min(HARD_MAX_TOOL_NAME_LEN);
        if name.is_empty() || limit == 0 || name.len() > limit {
            return false;
        }
        let mut segments = 0usize;
        for seg in name.split('.') {
            if seg.is_empty() {
                return false;
            }
            let bytes = seg.as_bytes();
            if !bytes[0].is_ascii_alphabetic() {
                return false;
            }
            if !bytes[1..]
                .iter()
                .all(|&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return false;
            }
            segments += 1;
        }
        match self.kind {
            ToolGrammarKind::DottedPackTool => segments >= 2,
            ToolGrammarKind::SimpleIdentifier => segments == 1,
            ToolGrammarKind::DottedOrSimple => segments >= 1,
        }
    }
}
