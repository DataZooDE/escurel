//! Unified temp/OS ignore patterns, glob matching, and ignore rule evaluation
//! shared across `escurel ingest` and the local folder watcher.

use std::path::Path;

/// Default glob patterns ignored in local directories (Office locks, OS
/// metadata, temp files, Syncthing metadata/backups, and `.git`).
pub const DEFAULT_IGNORE_PATTERNS: &[&str] = &[
    "~$*",
    ".DS_Store",
    "Thumbs.db",
    "*.tmp",
    ".git",
    ".stversions",
    ".stfolder",
];

/// Default directory names skipped when walking local trees.
pub const DEFAULT_IGNORED_DIRS: &[&str] = &[".git", ".stversions", ".stfolder"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct PatternRule {
    pattern: String,
    ignore_ascii_case: bool,
}

impl PatternRule {
    fn matches(&self, text: &str) -> bool {
        glob_match_impl(&self.pattern, text, self.ignore_ascii_case)
    }
}

/// Evaluates default OS/temp ignore rules plus optional user-configured globs
/// against relative `/` paths or single path components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreRules {
    component_patterns: Vec<PatternRule>,
    path_patterns: Vec<PatternRule>,
}

impl Default for IgnoreRules {
    fn default() -> Self {
        Self::new(&[])
    }
}

impl IgnoreRules {
    /// Build ignore rules combining [`DEFAULT_IGNORE_PATTERNS`] (matched ASCII
    /// case-insensitively for cross-platform OS/Office consistency) and `custom`
    /// glob patterns.
    #[must_use]
    pub fn new(custom: &[String]) -> Self {
        let mut all: Vec<(String, bool)> = DEFAULT_IGNORE_PATTERNS
            .iter()
            .map(|s| ((*s).to_owned(), true))
            .collect();
        for pat in custom {
            let trimmed = pat.trim();
            if !trimmed.is_empty()
                && !all
                    .iter()
                    .any(|(existing, _)| existing.eq_ignore_ascii_case(trimmed))
            {
                all.push((trimmed.to_owned(), false));
            }
        }
        let mut component_patterns = Vec::new();
        let mut path_patterns = Vec::new();
        for (pat, ignore_ascii_case) in all {
            let norm = pat.replace('\\', "/");
            if norm.contains('/') {
                path_patterns.push(PatternRule {
                    pattern: norm.trim_start_matches("./").to_owned(),
                    ignore_ascii_case,
                });
            } else {
                component_patterns.push(PatternRule {
                    pattern: norm,
                    ignore_ascii_case,
                });
            }
        }
        Self {
            component_patterns,
            path_patterns,
        }
    }

    /// Return `true` if a single filename or directory component matches any component rule.
    #[must_use]
    pub fn is_ignored_component(&self, name: &str) -> bool {
        !name.is_empty()
            && self
                .component_patterns
                .iter()
                .any(|rule| rule.matches(name))
    }

    /// Return `true` if a `/`-separated relative path matches any component or path rule.
    #[must_use]
    pub fn is_ignored_rel(&self, rel_slash: &str) -> bool {
        let rel_trimmed = rel_slash.trim_start_matches("./");
        if rel_trimmed.is_empty() {
            return false;
        }
        for seg in rel_trimmed.split('/') {
            if self.is_ignored_component(seg) {
                return true;
            }
        }
        for rule in &self.path_patterns {
            if rule.matches(rel_trimmed) {
                return true;
            }
            if let Some(prefix) = rule.pattern.strip_suffix("/*")
                && (rel_trimmed == prefix || rel_trimmed.starts_with(&format!("{prefix}/")))
            {
                return true;
            }
        }
        false
    }
}

/// Return `true` if `path`'s filename matches the default OS/temp ignore rules
/// (Office `~$*`, `.DS_Store`, `Thumbs.db`/`thumbs.db`, `*.tmp`/`*.TMP`, etc.).
#[must_use]
pub fn is_ignored_temp_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    IgnoreRules::default().is_ignored_component(name)
}

/// Return `true` if a directory name should be skipped during recursive walks.
#[must_use]
pub fn is_ignored_dir_name(name: &str) -> bool {
    DEFAULT_IGNORED_DIRS
        .iter()
        .any(|d| d.eq_ignore_ascii_case(name))
}

/// Simple iterative glob matcher supporting `*` and `?` (case-sensitive).
#[must_use]
pub fn glob_match(pattern: &str, text: &str) -> bool {
    glob_match_impl(pattern, text, false)
}

/// Simple iterative glob matcher supporting `*` and `?` (ASCII case-insensitive).
#[must_use]
pub fn glob_match_ignore_ascii_case(pattern: &str, text: &str) -> bool {
    glob_match_impl(pattern, text, true)
}

fn glob_match_impl(pattern: &str, text: &str, ignore_ascii_case: bool) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);

    while ti < t.len() {
        let eq = pi < p.len()
            && (p[pi] == '?'
                || p[pi] == t[ti]
                || (ignore_ascii_case && p[pi].eq_ignore_ascii_case(&t[ti])));
        if eq {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            star_t = ti;
            pi += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_custom_ignore_rules_match_components_and_paths() {
        let rules = IgnoreRules::new(&["*.secret".to_owned(), "private/*".to_owned()]);
        assert!(rules.is_ignored_rel("~$locked.docx"));
        assert!(rules.is_ignored_rel("sub/~$budget.xlsx"));
        assert!(rules.is_ignored_rel(".DS_Store"));
        assert!(rules.is_ignored_rel("nested/Thumbs.db"));
        assert!(rules.is_ignored_rel("nested/thumbs.db"));
        assert!(rules.is_ignored_rel("draft.tmp"));
        assert!(rules.is_ignored_rel("DRAFT.TMP"));
        assert!(rules.is_ignored_rel(".git/HEAD"));
        assert!(rules.is_ignored_rel("keys.secret"));
        assert!(rules.is_ignored_rel("private/roadmap.md"));
        assert!(rules.is_ignored_rel(".stversions/roadmap~20261219.md"));
        assert!(rules.is_ignored_rel(".stfolder/marker"));
        assert!(!rules.is_ignored_rel("projektplan.md"));
        assert!(!rules.is_ignored_rel("docs/vertrag_entwurf.docx"));
    }

    #[test]
    fn is_ignored_temp_file_handles_mixed_case() {
        assert!(is_ignored_temp_file(Path::new("docs/~$draft.docx")));
        assert!(is_ignored_temp_file(Path::new(".DS_Store")));
        assert!(is_ignored_temp_file(Path::new("folder/Thumbs.db")));
        assert!(is_ignored_temp_file(Path::new("folder/thumbs.db")));
        assert!(is_ignored_temp_file(Path::new("scratch.tmp")));
        assert!(is_ignored_temp_file(Path::new("SCRATCH.TMP")));
        assert!(!is_ignored_temp_file(Path::new("draft.docx")));
        assert!(!is_ignored_temp_file(Path::new("notes.md")));
    }

    #[test]
    fn glob_match_exact_and_case_insensitive() {
        assert!(glob_match("*.secret", "a.secret"));
        assert!(!glob_match("*.secret", "a.SECRET"));
        assert!(glob_match_ignore_ascii_case("*.tmp", "SCRATCH.TMP"));
        assert!(glob_match("a?c", "abc"));
        assert!(!glob_match("a?c", "abbc"));
    }
}
