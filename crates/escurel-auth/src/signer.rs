//! The RSA signing identity that mints escurel bearers.
//!
//! Lived in `escurel-runner-core` while only the runner minted (its own
//! service bearer, a per-run scoped token, a per-run agent token, an A2A
//! delegation). The gateway mints too now — `mint_agent_token`, the
//! workbench's way to hand an interactive agent a run-bound token
//! (knowledge-workbench backend P2-6) — and the verifier that reads these
//! claims lives here, so the claim shape has ONE home. The runner keeps
//! [`TokenSource`](https://docs.rs/escurel-runner-core) and re-exports this.
//!
//! The claim shape and the `kid` derivation are deliberately IDENTICAL to
//! the ones heron and `agent-core` use: this borrows the platform's existing
//! signing identity rather than becoming a second issuer, so the JWKS the
//! platform already publishes verifies these tokens.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use rsa::pkcs1::{DecodeRsaPrivateKey, EncodeRsaPrivateKey};
use rsa::pkcs8::DecodePrivateKey;
use rsa::traits::PublicKeyParts;
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde_json::json;

/// The claim the gateway's verifier reads for the tenant.
pub const TENANT_CLAIM: &str = "tenant";

/// The `purpose` claim on an internal-delegation token (fleet #801 Phase 4). A
/// token the runner presents to the AGENT when delegating a domain step — NOT an
/// escurel token. Shared so the escurel gateway verifier can REJECT a token
/// carrying it (a delegation bearer must never be accepted back into escurel's
/// own `/mcp`).
pub const DELEGATION_PURPOSE: &str = "internal_delegation";
/// The claim key under which [`DELEGATION_PURPOSE`] is carried.
pub const PURPOSE_CLAIM: &str = "purpose";
/// The `purpose` of a gateway-minted workbench agent bearer (P2-6).
pub const WORKBENCH_AGENT_PURPOSE: &str = "workbench_agent";

/// The run-identity claims on a per-run token (workbench backend P1). Kept in
/// lock-step with `escurel_auth::verifier` (which must not depend on this
/// crate); the gateway reads them to stamp a draft's lineage and to authorise
/// `report_progress` — so they ride on the token the runner SIGNS, never on a
/// header the harness could set.
pub const RUN_ID_CLAIM: &str = "run_id";
pub const ROOT_EVENT_ID_CLAIM: &str = "root_event_id";
pub const TRACE_ID_CLAIM: &str = "trace_id";
/// The skill a NARROWED per-run agent token is confined to (workbench
/// backend P3-6): the gateway's write ACL refuses an instance write under
/// any other skill, whatever groups the token also carries. Absent on an
/// un-narrowed token. Lock-step with `escurel_auth::verifier`.
pub const SKILL_CLAIM: &str = "skill";
/// The agent profile a per-run token runs as (#823): the id of an `agent`
/// instance page. The gateway loads that page itself and enforces its scopes,
/// so the token names the agent and never carries what it may do.
/// Lock-step with `escurel_auth::verifier`.
pub const AGENT_CLAIM: &str = "agent";

/// The run a per-run token belongs to. `trace_id` is the lineage's OTel
/// trace (one per cascade lineage) when the runner has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunClaims {
    pub run_id: String,
    pub root_event_id: String,
    pub trace_id: Option<String>,
}

fn stamp_run(claims: &mut serde_json::Value, run: Option<&RunClaims>) {
    if let Some(run) = run {
        claims[RUN_ID_CLAIM] = json!(run.run_id);
        claims[ROOT_EVENT_ID_CLAIM] = json!(run.root_event_id);
        if let Some(trace) = &run.trace_id {
            claims[TRACE_ID_CLAIM] = json!(trace);
        }
    }
}

/// Errors from building or using the signing identity.
#[derive(Debug, thiserror::Error)]
pub enum SignError {
    /// The key did not parse as PKCS#8 or PKCS#1 RSA.
    #[error("the signing key is not a valid RSA private key (tried PKCS#8, PKCS#1)")]
    KeyParse,
    /// Re-encoding the parsed key failed.
    #[error("re-encoding the RSA key failed: {0}")]
    KeyEncode(rsa::pkcs1::Error),
    /// Signing failed.
    #[error("minting failed: {0}")]
    Mint(#[from] jsonwebtoken::errors::Error),
    /// The run's `label_skill` cannot become an unambiguous token subject.
    #[error(
        "{0:?} is not usable as a per-run agent subject (expected a skill id of \
         letters, digits, '_', '-')"
    )]
    UnusableAgentSubject(String),
}

/// The RSA signing identity, built once at boot.
pub struct Signer {
    issuer: String,
    audience: String,
    tenant: String,
    kid: String,
    /// PKCS#1 PEM — the flavour `jsonwebtoken`'s RS256 path accepts.
    private_pem: Vec<u8>,
    /// The public half, base64url modulus and exponent, for [`Self::public_jwk`].
    n_b64: String,
    e_b64: String,
    /// Groups never carried by a token this signer mints for someone else
    /// ([`Self::mint_scoped`]): the deployment's role values, so a custom
    /// admin value such as `kb-admins` is stripped like `escurel:admin`.
    reserved_groups: Vec<String>,
}

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signer")
            .field("issuer", &self.issuer)
            .field("audience", &self.audience)
            .field("tenant", &self.tenant)
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

impl Signer {
    /// Build from an issuer, audience, tenant, optional `kid` and the key.
    ///
    /// Both PEM flavours are accepted deliberately: Secret Manager holds the
    /// shared key as PKCS#8, while most key-generation paths emit PKCS#1.
    /// Rejecting one is a boot failure whose message points nowhere near the
    /// cause.
    ///
    /// # Errors
    /// When the key does not parse or cannot be re-encoded.
    pub fn build(
        issuer: String,
        audience: String,
        tenant: String,
        kid: Option<String>,
        signing_key_pem: &str,
    ) -> Result<Self, SignError> {
        let raw = signing_key_pem.trim();
        let private = RsaPrivateKey::from_pkcs8_pem(raw)
            .or_else(|_| RsaPrivateKey::from_pkcs1_pem(raw))
            .map_err(|_| SignError::KeyParse)?;
        let private_pem = private
            .to_pkcs1_pem(rsa::pkcs1::LineEnding::LF)
            .map_err(SignError::KeyEncode)?
            .as_bytes()
            .to_vec();

        let public = RsaPublicKey::from(&private);
        let n_b64 = b64url(&public.n().to_bytes_be());
        let e_b64 = b64url(&public.e().to_bytes_be());
        let kid = kid.unwrap_or_else(|| derive_kid(&n_b64, &e_b64));

        Ok(Self {
            issuer,
            audience,
            tenant,
            kid,
            private_pem,
            n_b64,
            e_b64,
            reserved_groups: Vec::new(),
        })
    }

    /// The public half of the signing key as one RS256 JWK under this
    /// signer's `kid` — what a verifier's JWKS lists. Never the private key.
    #[must_use]
    pub fn public_jwk(&self) -> serde_json::Value {
        serde_json::json!({
            "kty": "RSA", "alg": "RS256", "use": "sig",
            "kid": self.kid, "n": self.n_b64, "e": self.e_b64,
        })
    }

    /// Mint a service bearer for `subject`, valid `ttl_secs`.
    ///
    /// # Errors
    /// When signing fails.
    pub fn mint(&self, subject: &str, ttl_secs: u64) -> Result<String, SignError> {
        // The runner's own orchestration identity: admin. Its writes include
        // the reserved `escurel:run-status` status events, which the gateway
        // admits only for admin (async-ops F1). This is NOT the identity a
        // background RUN executes under — that is [`Self::mint_scoped`].
        self.mint_with_roles(subject, &["escurel:admin".to_owned()], ttl_secs, None)
    }

    /// Also strip these values from every [`Self::mint_scoped`] token — the
    /// deployment's configured admin / operator / runner / bridge role values
    /// (crew Q-F10).
    #[must_use]
    pub fn with_reserved_groups(mut self, groups: Vec<String>) -> Self {
        self.reserved_groups = groups;
        self
    }

    /// The `iss` this signer mints under.
    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// The `kid` this signer mints under.
    #[must_use]
    pub fn kid(&self) -> &str {
        &self.kid
    }

    /// Generate a fresh 2048-bit RSA private key encoded as PKCS#1 PEM.
    ///
    /// Used by `ServerMode::Local` when no explicit `ESCUREL_AUTH_SIGNING_KEY`
    /// is configured so run-scoped JWTs work out of the box.
    ///
    /// # Errors
    /// Returns [`SignError::KeyEncode`] if PEM encoding fails.
    pub fn generate_rsa_pkcs1_pem() -> Result<String, SignError> {
        let mut rng = rand::rngs::OsRng;
        let private = RsaPrivateKey::new(&mut rng, 2048).map_err(|_| SignError::KeyParse)?;
        let pem = private
            .to_pkcs1_pem(rsa::pkcs1::LineEnding::LF)
            .map_err(SignError::KeyEncode)?;
        Ok(pem.to_string())
    }

    /// Mint a **per-run, caller-scoped** bearer (async-ops Phase 2c-i): the
    /// verified requester's `subject` and their RBAC `groups` as the `roles`
    /// claim — deliberately NOT `escurel:admin`. A background run's harness
    /// executes under this token, so its `/mcp` reads and writes are ACL'd to
    /// exactly what the requester may do, closing the confused deputy (a run
    /// previously executed with the runner's admin identity).
    ///
    /// **Privilege ceiling (crew final-review F1).** Any `escurel:`-prefixed
    /// role in `groups` is STRIPPED before signing — most critically
    /// `escurel:admin`, the value the gateway reads for admin. The requester's
    /// groups reach this from the run board's *mutable* frontmatter, so without
    /// this a requester who overwrote their board with
    /// `requester_groups: ["escurel:admin"]` would get the harness running as
    /// tenant admin. A per-run token can only ever carry a caller's own
    /// engagement groups, never a reserved/privileged role.
    ///
    /// # Errors
    /// When signing fails.
    pub fn mint_scoped(
        &self,
        subject: &str,
        groups: &[String],
        ttl_secs: u64,
        run: Option<&RunClaims>,
    ) -> Result<String, SignError> {
        let scoped: Vec<String> = groups
            .iter()
            .filter(|g| !g.starts_with("escurel:") && !self.reserved_groups.contains(g))
            .cloned()
            .collect();
        self.mint_with_roles(subject, &scoped, ttl_secs, run)
    }

    /// Mint a chat bridge's token for the person it answers (#824): `sub`, no
    /// roles, and the channel in `escurel_types::bridge::CHANNEL_CLAIM`. The
    /// gateway honours it as a bridge token only under a key it lists in
    /// `ESCUREL_AUTH_BRIDGE_KID`, and then bounds it whatever it says (see
    /// the verifier); this method is the shape the bridge signs, not a limit.
    ///
    /// # Errors
    /// When signing fails.
    pub fn mint_bridge(
        &self,
        subject: &str,
        channel: &str,
        ttl_secs: u64,
    ) -> Result<String, SignError> {
        let mut claims = self.claims(subject, &[], ttl_secs);
        claims[escurel_types::bridge::CHANNEL_CLAIM] = json!(channel);
        self.sign(&claims)
    }

    /// Mint a bridge TURN token at the gateway (`mint_user_token`, #830): the
    /// person (or the group principal a mapped group chat acts as) as `sub`,
    /// `groups` as `roles`, the channel in `escurel_types::bridge::CHANNEL_CLAIM`
    /// and, for a group principal, the person who asked as `act.sub`. The
    /// verifier recognises the channel claim under this issuer and confines the
    /// token like a bridge's own; the caller resolves `groups` and keeps every
    /// reserved or privileged name out of them.
    ///
    /// # Errors
    /// When signing fails.
    pub fn mint_bridge_turn(
        &self,
        subject: &str,
        channel: &str,
        groups: &[String],
        asker: Option<&str>,
        ttl_secs: u64,
    ) -> Result<String, SignError> {
        let mut claims = self.claims(subject, groups, ttl_secs);
        claims[escurel_types::bridge::CHANNEL_CLAIM] = json!(channel);
        if let Some(asker) = asker {
            claims["act"] = json!({ "sub": asker });
        }
        self.sign(&claims)
    }

    /// Mint an INTERNAL-DELEGATION bearer (fleet #801 Phase 4, AD-7): the token
    /// the runner presents to the AGENT's A2A endpoint when it delegates a domain
    /// step. It reuses the runner's key/kid/JWKS — so the agent verifies it
    /// against the identity's published JWKS, needing no new issuer — but it is
    /// deliberately NOT an escurel token:
    ///
    /// - `aud` is the AGENT's audience (a parameter), never escurel's own, so an
    ///   escurel token and a delegation token are never interchangeable.
    /// - `roles: []` — a delegation carries NO escurel authority. The agent
    ///   authorizes the runner service principal and resolves the requester's
    ///   entitlements itself; escurel does not read this token at all.
    /// - `purpose = internal_delegation` — the escurel gateway verifier REJECTS
    ///   this purpose, so a leaked/mis-routed delegation token can never be
    ///   replayed back into escurel's own `/mcp`.
    /// - `obo` carries the verified requester for AUDIT only (never re-read for
    ///   an authorization decision); `step` is the delegated step's id; a random
    ///   `jti` + `nbf` bound replay and validity. TTL should be ≤ the step timeout.
    ///
    /// # Errors
    /// When signing fails.
    pub fn mint_delegation(
        &self,
        subject: &str,
        audience: &str,
        on_behalf_of: &str,
        step: &str,
        ttl_secs: u64,
    ) -> Result<String, SignError> {
        let now = now_secs();
        let claims = json!({
            "iss": self.issuer,
            "aud": audience,
            "sub": subject,
            TENANT_CLAIM: self.tenant,
            "roles": Vec::<String>::new(),
            PURPOSE_CLAIM: DELEGATION_PURPOSE,
            "obo": on_behalf_of,
            "step": step,
            "jti": ulid::Ulid::new().to_string().to_ascii_lowercase(),
            "iat": now,
            "nbf": now,
            "exp": now + ttl_secs,
        });
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.kid.clone());
        Ok(encode(
            &header,
            &claims,
            &EncodingKey::from_rsa_pem(&self.private_pem)?,
        )?)
    }

    /// Mint a **workbench agent** bearer (knowledge-workbench backend P2-6):
    /// an interactive agent runs as `agent:<label_skill>` on a human's
    /// behalf — `act.sub` is the human — with the HUMAN's own authority and
    /// never more: an admin's mint carries `escurel:admin`, a member's mint
    /// carries their groups with every reserved `escurel:` role stripped.
    /// `purpose: workbench_agent` names the shape; the run claims make
    /// drafts stamped and `report_progress` accepted for this run.
    ///
    /// # Errors
    /// When signing fails, or `label_skill` cannot be an unambiguous subject.
    pub fn mint_workbench_agent(
        &self,
        user_subject: &str,
        label_skill: &str,
        groups: &[String],
        is_admin: bool,
        ttl_secs: u64,
        run: Option<&RunClaims>,
    ) -> Result<String, SignError> {
        let slug = agent_slug(label_skill)?;
        let roles: Vec<String> = if is_admin {
            vec!["escurel:admin".to_owned()]
        } else {
            groups
                .iter()
                .filter(|g| !g.starts_with("escurel:"))
                .cloned()
                .collect()
        };
        let now = now_secs();
        let mut claims = json!({
            "iss": self.issuer,
            "aud": self.audience,
            "sub": format!("agent:{slug}"),
            TENANT_CLAIM: self.tenant,
            "roles": roles,
            "act": { "sub": user_subject },
            PURPOSE_CLAIM: WORKBENCH_AGENT_PURPOSE,
            "jti": ulid::Ulid::new().to_string().to_ascii_lowercase(),
            "iat": now,
            "nbf": now,
            "exp": now + ttl_secs,
        });
        stamp_run(&mut claims, run);
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.kid.clone());
        Ok(encode(
            &header,
            &claims,
            &EncodingKey::from_rsa_pem(&self.private_pem)?,
        )?)
    }

    /// Mint a **per-run agent** bearer (#510): the run executes as
    /// `agent:<label_skill>` rather than as the runner, while `act.sub` keeps
    /// the runner visible as the actor that delegated to it (the RFC 8693
    /// delegation shape — "runner acting as inbox-scan").
    ///
    /// The authority is deliberately unchanged from [`Self::mint`] — same
    /// tenant, audience and `escurel:admin` role — because this lands the
    /// plumbing, not a narrowing. Narrowing the grant per skill is the
    /// follow-up that becomes possible once the token is per-run at all
    /// (#510 proposal step 2).
    ///
    /// `ttl_secs` should be the run budget: a run's token has no business
    /// outliving the run that carries it.
    ///
    /// # Errors
    /// When signing fails, or `label_skill` cannot be an unambiguous subject.
    pub fn mint_agent(
        &self,
        runner_subject: &str,
        label_skill: &str,
        ttl_secs: u64,
        run: Option<&RunClaims>,
    ) -> Result<String, SignError> {
        // Same authority the runner holds today — see the doc comment.
        self.mint_agent_with_roles(
            runner_subject,
            label_skill,
            ttl_secs,
            run,
            vec!["escurel:admin".to_owned()],
            None,
        )
    }

    /// Mint a per-run agent bearer NARROWED to one skill (#510 step 2,
    /// workbench backend P3-6): `escurel:agent` plus `groups` — the target
    /// skill's own `acl.create` / `acl.update` grants — so the harness may
    /// write that skill's instances under the gateway's write ACL and nothing
    /// else. Same subject, delegation chain and run claims as
    /// [`Self::mint_agent`]; the runner keeps its admin identity for its own
    /// bookkeeping.
    ///
    /// **Privilege ceiling.** `groups` come from a skill page, which any
    /// author of that page can edit, so — as [`Self::mint_scoped`] does for
    /// a run board — every `escurel:`-prefixed name and every reserved
    /// structural group (`public`, `owner`, `admin`) is stripped before
    /// signing. A skill page can grant its agent an engagement group, never
    /// a privileged role.
    ///
    /// # Errors
    /// When signing fails, or `label_skill` cannot be an unambiguous subject.
    pub fn mint_agent_narrowed(
        &self,
        runner_subject: &str,
        label_skill: &str,
        ttl_secs: u64,
        run: Option<&RunClaims>,
        groups: &[String],
    ) -> Result<String, SignError> {
        self.mint_agent_with_roles(
            runner_subject,
            label_skill,
            ttl_secs,
            run,
            narrowed_roles(groups),
            Some(label_skill.to_owned()),
        )
    }

    /// Mint a per-run bearer for an **agent profile** (#823): the run executes
    /// as `agent:<agent_id>`, narrowed exactly like
    /// [`Self::mint_agent_narrowed`] (`escurel:agent` + `groups`, confined to
    /// `label_skill`), and carrying the [`AGENT_CLAIM`] so the gateway applies
    /// the profile's own scopes on top. Never `escurel:admin`: an agent is the
    /// least-privilege identity, so the runner's authority does not leak in.
    ///
    /// `token_epoch` is the agent page's (#829): the token's `iat` is raised to
    /// it, as for [`Self::mint_external_agent`], so a run minted in the second
    /// of a revoke stands.
    ///
    /// # Errors
    /// When signing fails, or either id cannot be an unambiguous subject.
    // One argument per claim the run token carries; a struct would only rename them.
    #[allow(clippy::too_many_arguments)]
    pub fn mint_agent_profile(
        &self,
        runner_subject: &str,
        agent_id: &str,
        label_skill: &str,
        ttl_secs: u64,
        run: Option<&RunClaims>,
        groups: &[String],
        token_epoch: Option<u64>,
    ) -> Result<String, SignError> {
        agent_slug(label_skill)?;
        let mut claims = self.agent_claims(
            runner_subject,
            agent_id,
            ttl_secs,
            run,
            narrowed_roles(groups),
            Some(label_skill.to_owned()),
        )?;
        claims[AGENT_CLAIM] = json!(agent_id);
        issued_no_earlier_than(&mut claims, token_epoch);
        self.sign(&claims)
    }

    /// Mint a bearer for an **external agent** (#829): a harness outside
    /// escurel (Claude Code, Codex, Multica) acting as the agent profile
    /// `agent_id`, issued by `issuer_subject` (an admin, kept as `act.sub`).
    /// `escurel:agent` plus `groups` (privileged names stripped, as for every
    /// agent token) and the [`AGENT_CLAIM`], so the gateway enforces the agent
    /// page's scopes; no run and no skill claim — it belongs to no run.
    ///
    /// `iat` is `max(now, token_epoch)`: an agent revoked within this second
    /// (`token_epoch` past the current second) still gets a token that stands.
    ///
    /// # Errors
    /// When signing fails, or `agent_id` cannot be an unambiguous subject.
    pub fn mint_external_agent(
        &self,
        issuer_subject: &str,
        agent_id: &str,
        ttl_secs: u64,
        groups: &[String],
        token_epoch: Option<u64>,
    ) -> Result<String, SignError> {
        let mut claims = self.agent_claims(
            issuer_subject,
            agent_id,
            ttl_secs,
            None,
            narrowed_roles(groups),
            None,
        )?;
        claims[AGENT_CLAIM] = json!(agent_id);
        issued_no_earlier_than(&mut claims, token_epoch);
        self.sign(&claims)
    }

    /// Mint an agent confined to the listed output skills. Each skill must
    /// still grant the token's groups write access to its instances.
    pub fn mint_agent_narrowed_for_skills(
        &self,
        runner_subject: &str,
        label_skill: &str,
        ttl_secs: u64,
        run: Option<&RunClaims>,
        groups: &[String],
        skills: &[&str],
    ) -> Result<String, SignError> {
        if skills.is_empty() {
            return Err(SignError::UnusableAgentSubject(String::new()));
        }
        for skill in skills {
            agent_slug(skill)?;
        }
        self.mint_agent_with_roles(
            runner_subject,
            label_skill,
            ttl_secs,
            run,
            narrowed_roles(groups),
            Some(skills.join(",")),
        )
    }

    fn mint_agent_with_roles(
        &self,
        runner_subject: &str,
        label_skill: &str,
        ttl_secs: u64,
        run: Option<&RunClaims>,
        roles: Vec<String>,
        skill_scope: Option<String>,
    ) -> Result<String, SignError> {
        let claims = self.agent_claims(
            runner_subject,
            label_skill,
            ttl_secs,
            run,
            roles,
            skill_scope,
        )?;
        self.sign(&claims)
    }

    /// The claims of a per-run agent bearer whose subject is `agent:<slug>`.
    fn agent_claims(
        &self,
        runner_subject: &str,
        slug: &str,
        ttl_secs: u64,
        run: Option<&RunClaims>,
        roles: Vec<String>,
        skill_scope: Option<String>,
    ) -> Result<serde_json::Value, SignError> {
        let slug = agent_slug(slug)?;
        let now = now_secs();
        let mut claims = json!({
            "iss": self.issuer,
            "aud": self.audience,
            "sub": format!("agent:{slug}"),
            TENANT_CLAIM: self.tenant,
            "roles": roles,
            // RFC 8693 §4.1: who is acting, i.e. the delegation chain.
            "act": { "sub": runner_subject },
            // Distinguishes two runs of the SAME skill, and makes a leaked
            // per-run token traceable to the run that leaked it.
            "jti": ulid::Ulid::new().to_string().to_ascii_lowercase(),
            "iat": now,
            "nbf": now,
            "exp": now + ttl_secs,
        });
        stamp_run(&mut claims, run);
        if let Some(skill_scope) = skill_scope {
            // Groups are tenant-wide; the skill claim bounds instance writes.
            claims[SKILL_CLAIM] = json!(skill_scope);
        }
        Ok(claims)
    }

    /// RS256-sign `claims` under this identity's `kid`.
    fn sign(&self, claims: &serde_json::Value) -> Result<String, SignError> {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.kid.clone());
        Ok(encode(
            &header,
            claims,
            &EncodingKey::from_rsa_pem(&self.private_pem)?,
        )?)
    }

    fn mint_with_roles(
        &self,
        subject: &str,
        roles: &[String],
        ttl_secs: u64,
        run: Option<&RunClaims>,
    ) -> Result<String, SignError> {
        let mut claims = self.claims(subject, roles, ttl_secs);
        stamp_run(&mut claims, run);
        self.sign(&claims)
    }

    fn claims(&self, subject: &str, roles: &[String], ttl_secs: u64) -> serde_json::Value {
        let now = now_secs();
        json!({
            "iss": self.issuer,
            "aud": self.audience,
            "sub": subject,
            TENANT_CLAIM: self.tenant,
            "roles": roles,
            "iat": now,
            "exp": now + ttl_secs,
        })
    }
}

/// An agent token's `iat` is `max(now, token_epoch)`: the gateway refuses a
/// token issued before its agent's epoch (#829), and an epoch set in the
/// current second — or a little ahead of it, by revokes in quick succession —
/// must not refuse a token minted after the revoke. Every agent mint goes
/// through here, so the rule cannot differ between them.
fn issued_no_earlier_than(claims: &mut serde_json::Value, token_epoch: Option<u64>) {
    if let Some(epoch) = token_epoch
        && claims["iat"].as_u64().is_some_and(|iat| iat < epoch)
    {
        claims["iat"] = json!(epoch);
    }
}

/// `escurel:agent` plus `groups`, minus every privileged or structural name.
///
/// **Privilege ceiling.** The groups come from a skill page, which any author
/// of that page can edit, so every `escurel:`-prefixed name and every reserved
/// structural group (`public`, `owner`, `admin`) is stripped before signing: a
/// skill page can grant its agent an engagement group, never a privileged role.
/// A deployment's own admin / operator role VALUES are not known here; the
/// verifier refuses them on any token carrying an agent or skill claim instead.
fn narrowed_roles(groups: &[String]) -> Vec<String> {
    let mut roles = vec!["escurel:agent".to_owned()];
    for group in groups {
        let group = group.trim();
        if !group.is_empty()
            && !group.starts_with("escurel:")
            && !matches!(group, "public" | "owner" | "admin")
            && !roles.iter().any(|role| role == group)
        {
            roles.push(group.to_owned());
        }
    }
    roles
}

/// A `label_skill` usable as the `agent:` half of a token subject.
///
/// Rejected rather than normalised: a skill id that needed cleaning up could
/// be cleaned into another agent's identity, and an audit trail whose subjects
/// collide is worse than one that admits it cannot name the actor. Accepts what
/// a skill page id actually is — letters, digits, `_`, `-`, `.` — and nothing
/// that could make the subject ambiguous (whitespace, `:` the claim separator,
/// path syntax).
fn agent_slug(label_skill: &str) -> Result<&str, SignError> {
    let ok = !label_skill.is_empty()
        && !label_skill.contains("..")
        && label_skill
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if ok {
        Ok(label_skill)
    } else {
        Err(SignError::UnusableAgentSubject(label_skill.to_owned()))
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The `kid`, in the platform's scheme.
///
/// The `agent-escurel-` prefix is NOT decoration. This borrows the platform's
/// Escurel identity by sharing its key, so the gateway verifies against the
/// JWKS that identity publishes — and that document names the key
/// `agent-escurel-<fingerprint>`. A bare fingerprint is a `kid` the gateway
/// has never seen, and every token is then rejected on a `kid` miss rather
/// than on anything to do with the signature.
///
/// Derived rather than pinned, so rotating the key rotates the identifier.
fn derive_kid(n_b64: &str, e_b64: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(n_b64.as_bytes());
    h.update(b".");
    h.update(e_b64.as_bytes());
    format!("agent-escurel-{}", &b64url(&h.finalize())[..12])
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real 2048-bit RSA key, generated for this test.
    fn test_key() -> String {
        use rsa::pkcs8::EncodePrivateKey;
        let mut rng = rand::thread_rng();
        let key = RsaPrivateKey::new(&mut rng, 2048).expect("generate");
        key.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
            .expect("encode")
            .to_string()
    }

    /// The published JWK is the public half only, and verifies what the
    /// signer mints (the bridge serves it as its JWKS).
    #[test]
    fn the_public_jwk_verifies_the_signers_tokens_and_holds_no_private_part() {
        let signer = Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            Some("bridge-key".into()),
            &test_key(),
        )
        .unwrap();
        let jwk = signer.public_jwk();
        assert_eq!(jwk["kid"], "bridge-key");
        for private in ["d", "p", "q", "dp", "dq", "qi"] {
            assert!(jwk.get(private).is_none(), "{private} leaked: {jwk}");
        }
        let token = signer.mint_bridge("user:alice", "msteams", 60).unwrap();
        let key = jsonwebtoken::DecodingKey::from_rsa_components(
            jwk["n"].as_str().unwrap(),
            jwk["e"].as_str().unwrap(),
        )
        .unwrap();
        let mut v = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
        v.set_audience(&["escurel"]);
        jsonwebtoken::decode::<serde_json::Value>(&token, &key, &v).expect("verifies");
    }

    /// Workbench backend P3-6 (#510 step 2): a NARROWED agent token carries
    /// `escurel:agent` plus the skill's own write groups — never a reserved
    /// or `escurel:`-prefixed name smuggled in through the skill page — and
    /// keeps the agent subject, the delegation chain and the run claims.
    #[test]
    fn a_narrowed_agent_token_carries_escurel_agent_and_the_skills_groups_never_admin() {
        let signer = Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &test_key(),
        )
        .expect("signer");
        let run = RunClaims {
            run_id: "01HRUN".into(),
            root_event_id: "01HROOT".into(),
            trace_id: None,
        };
        let groups = [
            "ops".to_owned(),
            "escurel:admin".to_owned(),
            "admin".to_owned(),
            "owner".to_owned(),
            "ops".to_owned(),
        ];
        let token = signer
            .mint_agent_narrowed("escurel-runner", "renewal", 90, Some(&run), &groups)
            .expect("mint");
        let claims = decode_claims(&token);
        assert_eq!(claims["sub"], "agent:renewal", "{claims}");
        assert_eq!(claims["act"]["sub"], "escurel-runner", "{claims}");
        assert_eq!(
            claims["roles"],
            serde_json::json!(["escurel:agent", "ops"]),
            "agent + the skill's groups, deduplicated, nothing reserved: {claims}"
        );
        assert_eq!(claims[RUN_ID_CLAIM], "01HRUN", "{claims}");
        assert_eq!(
            claims[SKILL_CLAIM], "renewal",
            "confined to the skill, not only to its groups: {claims}"
        );
        // The un-narrowed mint is unchanged: admin, as every runner today.
        let wide = decode_claims(
            &signer
                .mint_agent("escurel-runner", "renewal", 90, None)
                .expect("mint"),
        );
        assert_eq!(wide["roles"], serde_json::json!(["escurel:admin"]));
        assert!(wide.get(SKILL_CLAIM).is_none(), "{wide}");
    }

    #[test]
    fn multi_skill_scope_round_trips_and_rejects_invalid_skills() {
        let signer = Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &test_key(),
        )
        .expect("signer");
        let mint = |skills: &[&str]| {
            signer.mint_agent_narrowed_for_skills(
                "runner",
                "triage",
                90,
                None,
                &["editors".into(), "escurel:admin".into()],
                skills,
            )
        };
        let token = mint(&["triage", "report-v2"]).expect("mint");
        let claims = decode_claims(&token);
        assert_eq!(claims[SKILL_CLAIM], "triage,report-v2");
        assert_eq!(claims["sub"], "agent:triage");
        assert_eq!(claims["roles"], json!(["escurel:agent", "editors"]));
        assert!(mint(&[]).is_err());
        assert!(mint(&["triage,private"]).is_err());
        assert!(mint(&["bad/slug"]).is_err());
    }

    /// #823: an agent-profile token runs as `agent:<agent id>`, names the
    /// agent in its own claim, is narrowed like any narrowed token and never
    /// carries admin — whatever groups the skill page offers.
    #[test]
    fn an_agent_profile_token_names_the_agent_and_never_carries_admin() {
        let signer = Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &test_key(),
        )
        .expect("signer");
        let groups = ["ops".to_owned(), "escurel:admin".to_owned()];
        let token = signer
            .mint_agent_profile("escurel-runner", "scribe", "note", 90, None, &groups, None)
            .expect("mint");
        let claims = decode_claims(&token);
        assert_eq!(claims["sub"], "agent:scribe", "{claims}");
        assert_eq!(claims[AGENT_CLAIM], "scribe", "{claims}");
        assert_eq!(claims[SKILL_CLAIM], "note", "{claims}");
        assert_eq!(claims["act"]["sub"], "escurel-runner", "{claims}");
        assert_eq!(claims["roles"], json!(["escurel:agent", "ops"]), "{claims}");
        for (agent, skill) in [("bad/agent", "note"), ("scribe", "bad/skill"), ("", "note")] {
            assert!(
                signer
                    .mint_agent_profile("r", agent, skill, 90, None, &[], None)
                    .is_err(),
                "{agent:?} / {skill:?}"
            );
        }
    }

    /// #829: both agent mints raise `iat` to the agent's `token_epoch` — never
    /// lower it — so a token minted after a revoke stands.
    #[test]
    fn every_agent_mint_is_issued_no_earlier_than_the_epoch() {
        let signer = Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &test_key(),
        )
        .expect("signer");
        let ahead = now_secs() + 30;
        let run = |epoch| {
            decode_claims(
                &signer
                    .mint_agent_profile("r", "scribe", "note", 90, None, &[], epoch)
                    .expect("mint"),
            )
        };
        let external = |epoch| {
            decode_claims(
                &signer
                    .mint_external_agent("ops:jo", "scribe", 90, &[], epoch)
                    .expect("mint"),
            )
        };
        for claims in [run(Some(ahead)), external(Some(ahead))] {
            assert_eq!(claims["iat"], json!(ahead), "{claims}");
        }
        for claims in [run(Some(1)), external(Some(1)), run(None), external(None)] {
            assert!(
                claims["iat"].as_u64().unwrap() >= now_secs() - 5,
                "{claims}"
            );
        }
    }

    fn decode_claims(token: &str) -> serde_json::Value {
        let part = token.split('.').nth(1).expect("payload");
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(part)
            .expect("b64");
        serde_json::from_slice(&bytes).expect("json")
    }

    #[test]
    fn a_minted_token_carries_the_claims_the_gateway_verifies() {
        let signer = Signer::build(
            "https://agent-lab.data-zoo.de".into(),
            "escurel".into(),
            "datazoo-loops".into(),
            None,
            &test_key(),
        )
        .expect("signer");
        let token = signer.mint("escurel-runner", 600).expect("mint");

        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3, "a JWT has three parts: {token}");
        let decode = |s: &str| {
            let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(s)
                .expect("b64");
            serde_json::from_slice::<serde_json::Value>(&bytes).expect("json")
        };
        let header = decode(parts[0]);
        let claims = decode(parts[1]);

        assert_eq!(header["alg"], "RS256");
        assert!(
            header["kid"]
                .as_str()
                .is_some_and(|k| k.starts_with("agent-escurel-")),
            "the kid must be in the platform's scheme, or every token is \
             rejected on a kid miss: {header}"
        );
        assert_eq!(claims["tenant"], "datazoo-loops", "{claims}");
        assert_eq!(claims["aud"], "escurel", "{claims}");
        assert_eq!(claims["sub"], "escurel-runner", "{claims}");
        assert_eq!(claims["roles"][0], "escurel:admin", "{claims}");
        assert!(
            claims["exp"].as_u64().unwrap_or(0) > claims["iat"].as_u64().unwrap_or(0),
            "{claims}"
        );
    }

    #[test]
    fn a_delegation_token_is_agent_scoped_carries_no_escurel_authority() {
        let signer = Signer::build(
            "https://agent-lab.data-zoo.de".into(),
            "escurel".into(), // escurel's OWN audience
            "default".into(),
            None,
            &test_key(),
        )
        .expect("signer");
        let token = signer
            .mint_delegation(
                "escurel-async-runner",
                "agent-a2a",
                "msteams:29:alice",
                "01STEP",
                120,
            )
            .expect("mint delegation");

        let parts: Vec<&str> = token.split('.').collect();
        let decode = |s: &str| {
            let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(s)
                .expect("b64");
            serde_json::from_slice::<serde_json::Value>(&bytes).expect("json")
        };
        let claims = decode(parts[1]);

        // Agent-scoped, NOT escurel's own audience — never interchangeable.
        assert_eq!(claims["aud"], "agent-a2a", "{claims}");
        assert_ne!(
            claims["aud"], "escurel",
            "must not carry escurel's audience"
        );
        // No escurel authority whatsoever.
        assert_eq!(
            claims["roles"],
            serde_json::json!([]),
            "a delegation token carries NO roles: {claims}"
        );
        // The purpose the gateway verifier rejects.
        assert_eq!(claims[PURPOSE_CLAIM], DELEGATION_PURPOSE, "{claims}");
        // Requester rides as audit-only obo; step + jti + nbf bound it.
        assert_eq!(claims["sub"], "escurel-async-runner", "{claims}");
        assert_eq!(claims["obo"], "msteams:29:alice", "{claims}");
        assert_eq!(claims["step"], "01STEP", "{claims}");
        assert!(
            claims["jti"].as_str().is_some_and(|j| !j.is_empty()),
            "{claims}"
        );
        assert!(claims["nbf"].as_u64().is_some(), "{claims}");
        assert!(
            claims["exp"].as_u64().unwrap_or(0) > claims["iat"].as_u64().unwrap_or(0),
            "{claims}"
        );
    }

    /// The claims of a JWT, without verifying it — these tests own the key.
    fn claims_of(token: &str) -> serde_json::Value {
        let payload = token.split('.').nth(1).expect("a JWT has three parts");
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(payload)
            .expect("b64");
        serde_json::from_slice(&bytes).expect("json")
    }

    /// #510: two runs on different skills must not both write as the runner.
    /// The minted per-run token names the AGENT as `sub` — that is what the
    /// gateway stamps into `last_written_by` — and keeps the runner visible as
    /// the delegating actor in `act.sub`, so "runner acting as inbox-scan" is
    /// recoverable from the token alone.
    #[test]
    fn a_per_run_agent_token_names_the_agent_and_keeps_the_runner_as_actor() {
        let signer = Signer::build(
            "https://agent-lab.data-zoo.de".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &test_key(),
        )
        .expect("signer");

        let token = signer
            .mint_agent("escurel-runner", "inbox-scan", 120, None)
            .expect("mint agent");
        let claims = claims_of(&token);

        assert_eq!(
            claims["sub"], "agent:inbox-scan",
            "the agent is the subject, so last_written_by names it: {claims}"
        );
        assert_eq!(
            claims["act"]["sub"], "escurel-runner",
            "the delegation chain to the runner stays recoverable: {claims}"
        );
        // Unchanged from today: same tenant, audience and authority, so this
        // is plumbing, not a behaviour change (#510 proposal step 2).
        assert_eq!(claims["tenant"], "acme", "{claims}");
        assert_eq!(claims["aud"], "escurel", "{claims}");
        assert_eq!(claims["roles"][0], "escurel:admin", "{claims}");
        assert_eq!(
            claims["exp"].as_u64().unwrap_or(0) - claims["iat"].as_u64().unwrap_or(0),
            120,
            "exp is bounded by the run budget handed in, not the process lifetime: {claims}"
        );
    }

    /// The whole point: two skills, two identities.
    #[test]
    fn two_skills_mint_two_distinct_subjects() {
        let signer = Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &test_key(),
        )
        .expect("signer");

        let inbox = claims_of(
            &signer
                .mint_agent("escurel-runner", "inbox-scan", 60, None)
                .expect("a"),
        );
        let hygiene = claims_of(
            &signer
                .mint_agent("escurel-runner", "crm-hygiene", 60, None)
                .expect("b"),
        );

        assert_ne!(
            inbox["sub"], hygiene["sub"],
            "two agents sharing one identity is the bug: {inbox} vs {hygiene}"
        );
        assert_eq!(inbox["act"]["sub"], hygiene["act"]["sub"], "same runner");
    }

    /// A skill id is a page id, not a claim: anything that could make the
    /// subject ambiguous is rejected rather than silently normalised into a
    /// collision with another agent's identity.
    #[test]
    fn an_unusable_skill_id_does_not_mint_an_ambiguous_subject() {
        let signer = Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &test_key(),
        )
        .expect("signer");

        for bad in ["", "   ", "has space", "with:colon", "../escalate"] {
            assert!(
                signer.mint_agent("escurel-runner", bad, 60, None).is_err(),
                "{bad:?} must not mint a subject"
            );
        }
    }
}
