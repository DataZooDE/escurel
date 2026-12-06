//! The canonical form of a person's account in a remote store.
//!
//! The one four-eyes rule of a store proposal compares the identities a
//! signed token asserts for the reviewer with the editors a remote store
//! reports for each version. Both come from outside escurel, in whatever
//! spelling the issuer and the store use, so they are compared only in one
//! canonical form: `<namespace>:<value>`.
//!
//! * The **namespace** names the system the account lives in (a configured
//!   string; for a remote store, `ESCUREL_MIRROR_IDENTITY_NAMESPACE`). It is
//!   1 to 64 ASCII letters, digits, `.`, `_` or `-`, starting with a letter
//!   or digit, and is lowercased.
//! * The **value** is the account inside it: not empty, no whitespace, no
//!   control characters. It is lowercased unless its namespace is declared
//!   case-sensitive ([`IdentityRules`]). Lowercasing an id that is in fact
//!   case-sensitive can only make two accounts compare equal, which refuses a
//!   reviewer rather than letting an editor through: the safe direction.
//! * The whole form is at most [`IDENTITY_MAX_BYTES`] bytes.
//!
//! Anything else is not an identity. A claim entry that does not parse makes
//! the caller's identities absent (nobody can accept on them); an editor that
//! does not parse counts as a version with no author.

use std::fmt;

/// The longest canonical identity, in bytes.
pub const IDENTITY_MAX_BYTES: usize = 256;

/// The longest namespace, in bytes.
pub const NAMESPACE_MAX_BYTES: usize = 64;

/// Which namespaces compare their values case-sensitively. Every other
/// namespace's value is lowercased.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityRules {
    case_sensitive: Vec<String>,
}

impl IdentityRules {
    /// Rules under which the values of `namespaces` keep their case.
    #[must_use]
    pub fn with_case_sensitive<I, S>(namespaces: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self {
            case_sensitive: namespaces
                .into_iter()
                .map(|n| n.as_ref().trim().to_ascii_lowercase())
                .filter(|n| !n.is_empty())
                .collect(),
        }
    }

    fn keeps_case(&self, namespace: &str) -> bool {
        self.case_sensitive.iter().any(|n| n == namespace)
    }
}

/// Why a string is not an identity.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IdentityError {
    #[error("an identity is `<namespace>:<value>`")]
    NoNamespace,
    #[error("the namespace is 1 to 64 ASCII letters, digits, `.`, `_` or `-`")]
    BadNamespace,
    #[error("the value is empty or holds whitespace or control characters")]
    BadValue,
    #[error("an identity is at most {IDENTITY_MAX_BYTES} bytes")]
    TooLong,
}

/// A person's account, in canonical form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Identity {
    canonical: String,
    split: usize,
}

impl Identity {
    /// Parse `raw` (surrounding whitespace ignored) into canonical form.
    ///
    /// # Errors
    ///
    /// `raw` is not `<namespace>:<value>` as the module describes.
    pub fn parse(raw: &str, rules: &IdentityRules) -> Result<Self, IdentityError> {
        let raw = raw.trim();
        let (ns, value) = raw.split_once(':').ok_or(IdentityError::NoNamespace)?;
        let ns = ns.to_ascii_lowercase();
        if !namespace_ok(&ns) {
            return Err(IdentityError::BadNamespace);
        }
        if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(IdentityError::BadValue);
        }
        let value = if rules.keeps_case(&ns) {
            value.to_owned()
        } else {
            value.to_lowercase()
        };
        let canonical = format!("{ns}:{value}");
        if canonical.len() > IDENTITY_MAX_BYTES {
            return Err(IdentityError::TooLong);
        }
        Ok(Self {
            split: ns.len(),
            canonical,
        })
    }

    /// The canonical form.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.canonical
    }

    /// The namespace (lowercase).
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.canonical[..self.split]
    }

    /// The value inside the namespace.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.canonical[self.split + 1..]
    }

    /// The canonical string.
    #[must_use]
    pub fn into_string(self) -> String {
        self.canonical
    }
}

impl fmt::Display for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical)
    }
}

/// Whether `ns` (already lowercased) is a namespace.
#[must_use]
pub fn namespace_ok(ns: &str) -> bool {
    !ns.is_empty()
        && ns.len() <= NAMESPACE_MAX_BYTES
        && ns.as_bytes()[0].is_ascii_alphanumeric()
        && ns.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}

/// Every entry of `raw` in canonical form, duplicates dropped, order kept.
///
/// # Errors
///
/// The first entry that is not an identity: the list as a whole is refused,
/// never silently shortened.
pub fn canonical_identities<S: AsRef<str>>(
    raw: &[S],
    rules: &IdentityRules,
) -> Result<Vec<String>, IdentityError> {
    let mut out: Vec<String> = Vec::with_capacity(raw.len());
    for r in raw {
        let id = Identity::parse(r.as_ref(), rules)?.into_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canon(raw: &str) -> Result<String, IdentityError> {
        Identity::parse(raw, &IdentityRules::default()).map(Identity::into_string)
    }

    #[test]
    fn namespace_and_value_are_lowercased_and_trimmed() {
        assert_eq!(canon("  STORE:T1:Alice ").unwrap(), "store:t1:alice");
        let id = Identity::parse("Mail:Jr@Example.ORG", &IdentityRules::default()).unwrap();
        assert_eq!(id.namespace(), "mail");
        assert_eq!(id.value(), "jr@example.org");
    }

    #[test]
    fn a_case_sensitive_namespace_keeps_the_value_s_case() {
        let rules = IdentityRules::with_case_sensitive(["Perm"]);
        assert_eq!(
            Identity::parse("PERM:AbC", &rules).unwrap().as_str(),
            "perm:AbC"
        );
    }

    #[test]
    fn malformed_identities_are_refused() {
        assert_eq!(canon("alice"), Err(IdentityError::NoNamespace));
        assert_eq!(canon(":alice"), Err(IdentityError::BadNamespace));
        assert_eq!(canon("-x:alice"), Err(IdentityError::BadNamespace));
        assert_eq!(canon("st ore:alice"), Err(IdentityError::BadNamespace));
        assert_eq!(canon("store:"), Err(IdentityError::BadValue));
        assert_eq!(canon("store:al ice"), Err(IdentityError::BadValue));
        assert_eq!(canon("store:al\u{7}ice"), Err(IdentityError::BadValue));
        assert_eq!(
            canon(&format!("store:{}", "a".repeat(IDENTITY_MAX_BYTES))),
            Err(IdentityError::TooLong)
        );
    }

    #[test]
    fn a_list_is_canonical_and_deduplicated_or_refused_whole() {
        let rules = IdentityRules::default();
        assert_eq!(
            canonical_identities(&["store:A", "STORE:a", "mail:b"], &rules).unwrap(),
            ["store:a", "mail:b"]
        );
        assert!(canonical_identities(&["store:a", "nonsense"], &rules).is_err());
    }
}
