//! Authentication, OIDC verifier, JWT signing, bridge trust, and local signing-key config.

use std::sync::Arc;
use std::time::Duration;

use escurel_auth::{OidcConfig, OidcVerifier};
use serde::Deserialize;

use super::env::pick_env;
use super::{ConfigError, EnvSource, EscurelConfig};

#[derive(Debug, Default, Deserialize)]
pub(super) struct TomlAuth {
    oidc_issuer: Option<String>,
    oidc_audience: Option<String>,
    tenant_claim: Option<String>,
    admin_role_claim: Option<String>,
    admin_role_value: Option<String>,
    operator_role_value: Option<String>,
    runner_role_value: Option<String>,
    bridge_role_value: Option<String>,
    groups_claim: Option<String>,
    identities_claim: Option<String>,
    jwks_refresh_secs: Option<u64>,
    jwks_uri: Option<String>,
    pub(super) local_token_file: Option<String>,
}

/// Auth config (present only when an OIDC issuer is set).
#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub issuer: String,
    pub audience: String,
    pub tenant_claim: String,
    pub admin_role_claim: String,
    pub admin_role_value: String,
    /// Role value (same claim as admin) marking an OPERATOR credential: the only one that may
    /// name another tenant in the cross-tenant admin tools.
    pub operator_role_value: String,
    /// Role value (same claim as admin) marking the RUNNER service credential (#828):
    /// claims events, keeps the runner's books, mints per-run tokens; not admin.
    pub runner_role_value: String,
    /// Role value (same claim as admin) marking the chat BRIDGE service credential.
    pub bridge_role_value: String,
    /// JWT claim listing the subject's groups for the data-level ACL.
    /// Defaults to the same `roles` claim admin derives from.
    pub groups_claim: String,
    /// JWT claim carrying the caller's verified identities in a remote store
    /// (`ESCUREL_AUTH_IDENTITIES_CLAIM`, default `verified_identities`).
    pub identities_claim: String,
    /// The ADDITIONAL issuers (`ESCUREL_AUTH_OIDC_ISSUER_<N>`) trusted to assert the
    /// verified-identities claim (`ESCUREL_AUTH_IDENTITIES_ISSUERS`, comma-separated). The primary
    /// issuer always is; any other issuer's claim is ignored.
    pub identities_issuers: Vec<String>,
    pub jwks_refresh: Duration,
    /// Explicit JWKS URL override. When `None`, the verifier derives one from
    /// the issuer (Keycloak's `<issuer>/protocol/openid-connect/certs`). Set
    /// this for issuers that publish elsewhere — e.g. Triton at
    /// `<issuer>/.well-known/jwks.json`.
    pub jwks_uri: Option<String>,
    /// Additional trusted issuers beyond the primary, each an
    /// `(issuer, jwks_uri_override)` pair. Empty → single-issuer (the
    /// historical behaviour). The substrate sets one entry so a single
    /// Escurel trusts both Triton (forwarded inbound bearer) and Carl
    /// (self-minted dashboard token) — see `ESCUREL_AUTH_OIDC_ISSUER_2`.
    pub additional_issuers: Vec<(String, Option<String>)>,
    /// The trusted issuer that is a chat bridge (`ESCUREL_AUTH_BRIDGE_ISSUER`): every token
    /// verified against it is restricted (short TTL, no roles, groups or run claims,
    /// `captured_via: bridge:<channel>`, a few chat tools only), whatever kid it names. Must be the
    /// primary or an `ESCUREL_AUTH_OIDC_ISSUER_<N>`.
    pub bridge_issuer: Option<String>,
    /// Key ids the bridge signs under (`ESCUREL_AUTH_BRIDGE_KID`, comma-separated): a pin on the
    /// bridge entry — a token from it under any other kid is refused.
    pub bridge_kids: Vec<String>,
    /// The one tenant the bridge entry may name (`ESCUREL_AUTH_BRIDGE_TENANT`): required with a
    /// bridge issuer, and must be the served tenant, so a gateway for another tenant that trusts
    /// the same bridge issuer refuses to start rather than accept its tokens.
    pub bridge_tenant: Option<String>,
    /// The only `label_skill` a bridge token may capture under
    /// (`ESCUREL_AUTH_BRIDGE_CHAT_SKILL`, default `chat`): the label picks which skill runs.
    pub bridge_chat_skill: String,
    /// Service roles and the tools each may call (`ESCUREL_AUTH_ROLE_TOOLS`,
    /// `role=tool,tool;role=tool`). A token whose groups carry a listed role may call only those
    /// tools. Empty = no restricted role.
    pub role_tools: crate::role_gate::RoleTools,
}

impl AuthConfig {
    /// The built-in role values (admin, operator, runner, bridge): privilege markers in the roles
    /// claim, never a configurable tool ceiling and never a group name.
    #[must_use]
    pub fn builtin_role_values(&self) -> [&str; 4] {
        [
            self.admin_role_value.as_str(),
            self.operator_role_value.as_str(),
            self.runner_role_value.as_str(),
            self.bridge_role_value.as_str(),
        ]
    }
}

/// The gateway's own signing identity (workbench backend P2-6), for
/// `mint_agent_token`. The key must be one a trusted issuer's JWKS
/// publishes — this borrows an existing identity, it is not a second
/// issuer.
#[derive(Debug, Clone)]
pub struct SigningConfig {
    pub issuer: String,
    pub audience: String,
    pub kid: Option<String>,
    pub key_pem: String,
}

pub(super) fn parse_auth(
    env: &dyn EnvSource,
    toml_auth: TomlAuth,
    tenant: &str,
) -> Result<Option<AuthConfig>, ConfigError> {
    let auth = match env
        .get("ESCUREL_AUTH_OIDC_ISSUER")
        .or(toml_auth.oidc_issuer)
    {
        Some(issuer) if !issuer.is_empty() => {
            let jwks_refresh_secs = match env.get("ESCUREL_AUTH_JWKS_REFRESH_SECS") {
                Some(raw) => raw.parse::<u64>().map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_AUTH_JWKS_REFRESH_SECS",
                    value: raw,
                    reason: "expected a non-negative integer (seconds)",
                })?,
                None => toml_auth.jwks_refresh_secs.unwrap_or(300),
            };
            Some(AuthConfig {
                issuer,
                audience: pick_env(
                    env,
                    "ESCUREL_AUTH_OIDC_AUDIENCE",
                    toml_auth.oidc_audience,
                    "escurel",
                ),
                tenant_claim: pick_env(
                    env,
                    "ESCUREL_AUTH_TENANT_CLAIM",
                    toml_auth.tenant_claim,
                    "tenant",
                ),
                admin_role_claim: pick_env(
                    env,
                    "ESCUREL_AUTH_ADMIN_ROLE_CLAIM",
                    toml_auth.admin_role_claim,
                    "roles",
                ),
                admin_role_value: pick_env(
                    env,
                    "ESCUREL_AUTH_ADMIN_ROLE_VALUE",
                    toml_auth.admin_role_value,
                    "escurel:admin",
                ),
                operator_role_value: pick_env(
                    env,
                    "ESCUREL_AUTH_OPERATOR_ROLE_VALUE",
                    toml_auth.operator_role_value,
                    "escurel:operator",
                ),
                runner_role_value: pick_env(
                    env,
                    "ESCUREL_AUTH_RUNNER_ROLE_VALUE",
                    toml_auth.runner_role_value,
                    "escurel:runner",
                ),
                bridge_role_value: pick_env(
                    env,
                    "ESCUREL_AUTH_BRIDGE_ROLE_VALUE",
                    toml_auth.bridge_role_value,
                    "escurel:bridge",
                ),
                groups_claim: pick_env(
                    env,
                    "ESCUREL_AUTH_GROUPS_CLAIM",
                    toml_auth.groups_claim,
                    "roles",
                ),
                identities_claim: pick_env(
                    env,
                    "ESCUREL_AUTH_IDENTITIES_CLAIM",
                    toml_auth.identities_claim,
                    escurel_auth::IDENTITIES_CLAIM,
                ),
                identities_issuers: env
                    .get("ESCUREL_AUTH_IDENTITIES_ISSUERS")
                    .unwrap_or_default()
                    .split(',')
                    .map(str::trim)
                    .filter(|i| !i.is_empty())
                    .map(str::to_owned)
                    .collect(),
                jwks_refresh: Duration::from_secs(jwks_refresh_secs),
                jwks_uri: env
                    .get("ESCUREL_AUTH_JWKS_URI")
                    .filter(|s| !s.is_empty())
                    .or(toml_auth.jwks_uri),
                // Optional additional trusted issuers (additive; absent →
                // single-issuer). Read as a contiguous `_2.._N` sequence —
                // ISSUER_2 (Carl, dashboard self-mint), ISSUER_3 (the
                // escurel-explore BFF, browser auth bridge), and so on.
                // The first gap stops the scan, so a stray ISSUER_3 with no
                // ISSUER_2 is a misconfiguration and is not silently
                // promoted. Each entry's JWKS URI is explicit when set,
                // else derived from the issuer by the verifier.
                additional_issuers: {
                    let mut extra = Vec::new();
                    let mut n = 2;
                    while let Some(issuer_n) = env
                        .get(&format!("ESCUREL_AUTH_OIDC_ISSUER_{n}"))
                        .filter(|s| !s.is_empty())
                    {
                        let jwks_n = env
                            .get(&format!("ESCUREL_AUTH_JWKS_URI_{n}"))
                            .filter(|s| !s.is_empty());
                        extra.push((issuer_n, jwks_n));
                        n += 1;
                    }
                    extra
                },
                bridge_issuer: env
                    .get("ESCUREL_AUTH_BRIDGE_ISSUER")
                    .filter(|s| !s.is_empty()),
                bridge_kids: env
                    .get("ESCUREL_AUTH_BRIDGE_KID")
                    .unwrap_or_default()
                    .split(',')
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .map(str::to_owned)
                    .collect(),
                bridge_tenant: env
                    .get("ESCUREL_AUTH_BRIDGE_TENANT")
                    .filter(|s| !s.is_empty()),
                bridge_chat_skill: env
                    .get("ESCUREL_AUTH_BRIDGE_CHAT_SKILL")
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| escurel_types::bridge::DEFAULT_CHAT_SKILL.to_owned()),
                role_tools: crate::role_gate::RoleTools::parse(
                    &env.get("ESCUREL_AUTH_ROLE_TOOLS").unwrap_or_default(),
                )
                .map_err(ConfigError::RoleTools)?
                .with_required_runs(
                    &env.get("ESCUREL_AUTH_ROLE_REQUIRES_RUN")
                        .unwrap_or_default(),
                )
                .map_err(ConfigError::RoleRequiresRun)?,
            })
        }
        _ => None,
    };

    // A service role equal to a built-in role value would restrict every token holding it.
    if let Some(a) = auth.as_ref()
        && let Some(r) = a
            .role_tools
            .roles()
            .find(|r| a.builtin_role_values().contains(r))
    {
        return Err(ConfigError::RoleTools(format!(
            "role `{r}` is a built-in role value (admin, operator, runner or bridge)"
        )));
    }
    // Two built-in roles sharing one value would grant one through the other.
    if let Some(a) = auth.as_ref() {
        let values = a.builtin_role_values();
        if let Some(r) = a
            .role_tools
            .required_run_roles()
            .find(|r| values.contains(r))
        {
            return Err(ConfigError::RoleRequiresRun(format!(
                "role `{r}` is a built-in role value (admin, operator, runner or bridge)"
            )));
        }
        for (i, v) in values.iter().enumerate() {
            if values[..i].contains(v) {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_AUTH_RUNNER_ROLE_VALUE",
                    value: (*v).to_owned(),
                    reason: "the admin, operator, runner and bridge role values must differ",
                });
            }
        }
    }

    if let Some(a) = auth.as_ref() {
        validate_bridge_trust(a, tenant).map_err(ConfigError::Bridge)?;
        validate_identities(a).map_err(ConfigError::Identities)?;
    }

    Ok(auth)
}

pub(super) fn parse_signing(
    env: &dyn EnvSource,
    auth: Option<&AuthConfig>,
) -> Result<Option<SigningConfig>, ConfigError> {
    let signing = match env
        .get("ESCUREL_AUTH_SIGNING_KEY")
        .filter(|k| !k.trim().is_empty())
    {
        Some(key_pem) => {
            let issuer = env
                .get("ESCUREL_AUTH_SIGNING_ISSUER")
                .filter(|s| !s.is_empty())
                .or_else(|| auth.as_ref().map(|a| a.issuer.clone()))
                .ok_or(ConfigError::InvalidValue {
                    var: "ESCUREL_AUTH_SIGNING_ISSUER",
                    value: String::new(),
                    reason: "required when ESCUREL_AUTH_SIGNING_KEY is set and no OIDC issuer is configured",
                })?;
            Some(SigningConfig {
                issuer,
                audience: auth
                    .as_ref()
                    .map(|a| a.audience.clone())
                    .unwrap_or_else(|| "escurel".to_owned()),
                kid: env
                    .get("ESCUREL_AUTH_SIGNING_KID")
                    .filter(|s| !s.is_empty()),
                key_pem,
            })
        }
        None => None,
    };

    Ok(signing)
}

impl EscurelConfig {
    /// The gateway's signing identity, when configured (P2-6). A key that
    /// does not parse is a boot failure: a gateway that silently could not
    /// mint would refuse every workbench session with a misleading reason.
    pub(super) fn build_signer(&self) -> Result<Option<Arc<escurel_auth::Signer>>, ConfigError> {
        let Some(signing) = self.signing.as_ref() else {
            return Ok(None);
        };
        let signer = escurel_auth::Signer::build(
            signing.issuer.clone(),
            signing.audience.clone(),
            self.tenant.clone(),
            signing.kid.clone(),
            &signing.key_pem,
        )
        .map_err(|_| ConfigError::InvalidValue {
            var: "ESCUREL_AUTH_SIGNING_KEY",
            value: "<redacted>".to_owned(),
            reason: "not a valid RSA private key (tried PKCS#8, PKCS#1)",
        })?;
        Ok(Some(Arc::new(signer)))
    }

    pub(super) fn build_verifier(&self) -> Option<Arc<OidcVerifier>> {
        let auth = self.auth.as_ref()?;
        let mut cfg = OidcConfig::new(auth.issuer.clone(), auth.audience.clone())
            .with_tenant_claim(auth.tenant_claim.clone())
            .with_admin_role(auth.admin_role_claim.clone(), auth.admin_role_value.clone())
            .with_operator_role(auth.operator_role_value.clone())
            .with_service_roles(
                auth.runner_role_value.clone(),
                auth.bridge_role_value.clone(),
            )
            .with_groups_claim(auth.groups_claim.clone())
            .with_identities_claim(auth.identities_claim.clone());
        for issuer in &auth.identities_issuers {
            cfg = cfg.with_identities_issuer(issuer.clone());
        }
        if let Some(uri) = auth.jwks_uri.clone() {
            cfg = cfg.with_jwks_uri(uri);
        }
        for (issuer, jwks_uri) in &auth.additional_issuers {
            cfg = cfg.with_additional_issuer(issuer.clone(), jwks_uri.clone());
        }
        if let Some(issuer) = &auth.bridge_issuer {
            cfg = cfg.with_bridge_issuer(issuer.clone());
        }
        for kid in &auth.bridge_kids {
            cfg = cfg.with_bridge_kid(kid.clone());
        }
        if let Some(tenant) = &auth.bridge_tenant {
            cfg = cfg.with_bridge_tenant(tenant.clone());
        }
        // A bridge turn's groups are honoured only under the gateway's own signing identity.
        if self.bridge_mint.is_some()
            && let Ok(Some(signer)) = self.build_signer()
        {
            cfg = cfg.with_minting_identity(signer.issuer(), signer.kid());
        }
        cfg.jwks_refresh = auth.jwks_refresh;
        Some(Arc::new(OidcVerifier::new(cfg)))
    }
}

/// The chat-bridge trust binds to one trusted issuer (crew security F1): a kid
/// with no bridge entry to pin, a bridge entry the gateway does not trust, or a
/// bridge entry with no kid (every token from it would be refused) cannot mean
/// what the operator wrote.
fn validate_identities(a: &AuthConfig) -> Result<(), String> {
    let cfg = OidcConfig::new(a.issuer.clone(), a.audience.clone())
        .with_tenant_claim(a.tenant_claim.clone())
        .with_admin_role(a.admin_role_claim.clone(), a.admin_role_value.clone())
        .with_groups_claim(a.groups_claim.clone())
        .with_identities_claim(a.identities_claim.clone());
    if let Some(problem) = cfg.identities_claim_problem() {
        return Err(format!("ESCUREL_AUTH_IDENTITIES_CLAIM: {problem}"));
    }
    for issuer in &a.identities_issuers {
        if !a.additional_issuers.iter().any(|(i, _)| i == issuer) {
            return Err(format!(
                "ESCUREL_AUTH_IDENTITIES_ISSUERS names `{issuer}`, which is not an additional \
                 trusted issuer (ESCUREL_AUTH_OIDC_ISSUER_<N>); the primary issuer needs no entry"
            ));
        }
    }
    Ok(())
}

fn validate_bridge_trust(a: &AuthConfig, served_tenant: &str) -> Result<(), String> {
    let Some(bridge) = a.bridge_issuer.as_deref() else {
        return match a.bridge_kids.first() {
            Some(kid) => Err(format!(
                "ESCUREL_AUTH_BRIDGE_KID names `{kid}` but ESCUREL_AUTH_BRIDGE_ISSUER is unset; \
                 the restriction belongs to the bridge's trust entry"
            )),
            None => Ok(()),
        };
    };
    let trusted = a.issuer == bridge || a.additional_issuers.iter().any(|(i, _)| i == bridge);
    if !trusted {
        return Err(format!(
            "ESCUREL_AUTH_BRIDGE_ISSUER `{bridge}` is not a trusted issuer \
             (ESCUREL_AUTH_OIDC_ISSUER or ESCUREL_AUTH_OIDC_ISSUER_<N>)"
        ));
    }
    if a.bridge_kids.is_empty() {
        return Err(
            "ESCUREL_AUTH_BRIDGE_ISSUER is set but ESCUREL_AUTH_BRIDGE_KID lists no kid; \
             every token from the bridge would be refused"
                .to_owned(),
        );
    }
    match a.bridge_tenant.as_deref() {
        None => Err(
            "ESCUREL_AUTH_BRIDGE_TENANT is required with ESCUREL_AUTH_BRIDGE_ISSUER: \
             the one tenant the bridge's tokens may name"
                .to_owned(),
        ),
        Some(t) if t != served_tenant => Err(format!(
            "ESCUREL_AUTH_BRIDGE_TENANT `{t}` is not the served tenant `{served_tenant}`; \
             a bridge serves one tenant's gateway"
        )),
        Some(_) => Ok(()),
    }
}

/// Make sure no other user can replace files in the directory holding the
/// signing key. A directory of ours that is group- or world-writable (a loose
/// umask) is closed; one we may not change, or a shared sticky one such as
/// `/tmp`, is refused.
fn close_key_directory(dir: &std::path::Path) -> Result<(), ConfigError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let data_dir = |source| ConfigError::DataDir {
            path: dir.display().to_string(),
            source,
        };
        let mode = std::fs::metadata(dir)
            .map_err(data_dir)?
            .permissions()
            .mode();
        if mode & 0o022 == 0 {
            return Ok(());
        }
        let sticky = mode & 0o1000 != 0;
        if sticky || std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).is_err()
        {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_SERVER_DATA_DIR",
                value: format!("{} (mode {:04o})", dir.display(), mode & 0o7777),
                reason: "the directory holding the local signing key must not be writable by others",
            });
        }
        tracing::warn!(path = %dir.display(), "data directory was writable by others; set to 0700");
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Load or generate a persistent `0600` RSA signing key under `path` for
/// `ServerMode::Local` when `ESCUREL_AUTH_SIGNING_KEY` is unset.
pub(super) fn load_or_generate_local_signing_key(
    path: &std::path::Path,
) -> Result<String, ConfigError> {
    if let Some(parent) = path.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder
            .create(parent)
            .map_err(|source| ConfigError::DataDir {
                path: parent.display().to_string(),
                source,
            })?;
        close_key_directory(parent)?;
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_AUTH_SIGNING_KEY",
                value: path.display().to_string(),
                reason: "local signing key path must not be a symlink",
            });
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = meta.permissions().mode() & 0o777;
            if (mode & 0o077) != 0 {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_AUTH_SIGNING_KEY",
                    value: format!("{} (mode {mode:04o})", path.display()),
                    reason: "local signing key file must have 0600 permissions on Unix",
                });
            }
        }
        let pem = std::fs::read_to_string(path).map_err(|source| ConfigError::ReadFile {
            path: path.display().to_string(),
            source,
        })?;
        if !pem.trim().is_empty() {
            return Ok(pem);
        }
    }
    let pem =
        escurel_auth::Signer::generate_rsa_pkcs1_pem().map_err(|_| ConfigError::InvalidValue {
            var: "ESCUREL_AUTH_SIGNING_KEY",
            value: "<redacted>".to_owned(),
            reason: "failed to generate local RSA signing key",
        })?;
    // An unguessable name, created by this call or not at all: a file or link
    // waiting at the name would receive the key with its own permissions.
    let tmp = path.with_extension(format!("key.tmp.{:032x}", rand::random::<u128>()));
    {
        use std::io::Write as _;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp).map_err(|source| ConfigError::ReadFile {
            path: tmp.display().to_string(),
            source,
        })?;
        file.write_all(pem.as_bytes())
            .map_err(|source| ConfigError::ReadFile {
                path: tmp.display().to_string(),
                source,
            })?;
        let _ = file.sync_all();
    }
    std::fs::rename(&tmp, path).map_err(|source| {
        let _ = std::fs::remove_file(&tmp);
        ConfigError::ReadFile {
            path: path.display().to_string(),
            source,
        }
    })?;
    Ok(pem)
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
