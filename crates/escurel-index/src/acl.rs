//! Deterministic per-instance access control.
//!
//! A `kind: skill` page declares a read policy (`visibility: public|owner`,
//! [`crate::Visibility`]) and, for `owner` visibility, the frontmatter
//! field naming the owning principal (`owner_field:`). The check here is a
//! pure comparison on the read path — resolve the instance's owner from its
//! frontmatter, compare to the verified caller subject, allow on equality
//! or the admin role, fail closed otherwise. **No LLM, no agent, no
//! probabilistic classifier is ever in the authorisation decision.**
//!
//! A skill may instead declare a per-CRUD group `acl:` block, and an
//! individual **instance** may declare one too ([`instance_acl`], #351).
//! The instance's block wins per verb, falling through to the skill's and
//! then to the tenant default — so an absent block changes nothing.
//!
//! Owner resolution handles one level of indirection: a direct field value
//! (e.g. `community_member.credential` → the platform `sub`) is the owner;
//! a `[[skill::id]]` wikilink (e.g. `event_profile.member`) is resolved to
//! the linked instance's `credential`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use escurel_md::{PageKind, YamlValue, parse};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::meta_skill::META_SKILL_PAGE_ID;
use crate::read::AclPolicy;
use crate::{Indexer, IndexerError};

/// The verified caller, for an instance ACL decision. `subject` is the
/// token `sub` claim; `is_admin` is the admin-role bypass; `token_groups`
/// are the group names projected from the JWT `groups_claim` (already
/// admin-value-stripped by the server boundary — reserved-name stripping
/// still happens here, as defence in depth).
#[derive(Debug, Clone, Copy, Default)]
pub struct AclCaller<'a> {
    pub subject: &'a str,
    pub is_admin: bool,
    pub token_groups: &'a [String],
    /// Who this subject is acting FOR, from the token's RFC 8693 `act.sub`
    /// (#510) — a per-run agent token names the runner that delegated to it.
    ///
    /// **Never an input to an ACL decision.** The authority is the subject's
    /// own; this is lineage, recorded alongside [`CAPTURED_BY_FIELD`] so an
    /// audit can answer "which agent, acting for whom". Reading it as
    /// authority would re-open the confused deputy it exists to document.
    pub actor: Option<&'a str>,
    /// The run this caller's token was minted for (`run_id` claim, workbench
    /// backend P1) — stamped onto what the run writes (a draft's lineage)
    /// and matched by `report_progress`. **Never an input to an ACL
    /// decision** either: same rule as `actor`.
    pub run_id: Option<&'a str>,
    /// That run's lineage root (`root_event_id` claim); `None` with `run_id`.
    pub root_event_id: Option<&'a str>,
    /// The skills a narrowed per-run agent token is confined to (`skill`
    /// claim, as comma-separated skill ids). The one claim here that IS an ACL
    /// input, and only ever a restriction: an instance write under any other
    /// skill is refused before the group intersection is consulted, so the
    /// token's (tenant-wide) groups cannot reach another skill that happens
    /// to grant the same group. `None` for every other caller.
    pub agent_skill: Option<&'a str>,
    /// The agent profile a per-run token runs as (#823), as the GATEWAY read
    /// it from the agent's own page — never from the token. An ACL input and
    /// only ever a restriction: its `scopes.write` globs bound every write,
    /// admin or not, on top of the skill confinement and the group grants.
    pub agent: Option<&'a escurel_types::agent_profile::AgentProfile>,
    /// The built-in service role the caller's own credential holds (#828),
    /// `None` for every other caller (and for every machine token). A runner
    /// (`escurel:runner`) is not admin: it passes the bookkeeper gates
    /// ([`Self::may_keep_books`]), reads events and skill pages, and writes its
    /// own `runtime` instance — everything else follows its ordinary ACL.
    pub service: Option<escurel_types::service_role::ServiceRole>,
    /// The other subjects the token's issuer asserts are the same person (`same_person` claim),
    /// `None` when it asserts nothing (and for every machine token). When present, review is
    /// separated by person: the gateway refuses the person's promotion of a draft any of their
    /// subjects wrote ([`Self::is_same_person`]).
    pub same_person: Option<&'a [String]>,
    /// The caller's verified identities in a remote store (the signed claim named by
    /// `ESCUREL_AUTH_IDENTITIES_CLAIM`), `None` when the token carries none (and for every machine
    /// token). Accepting a store proposal needs them, and none of them may be one of the edit's
    /// editors.
    pub verified_identities: Option<&'a [String]>,
    /// No verified identity: the gateway runs without a verifier (dev / on-host mode). Separation of
    /// duties needs identities, so it does not apply; everything else treats this caller as an admin.
    pub unauthenticated: bool,
}

impl AclCaller<'_> {
    /// Whether `other` is this caller's own subject or, when the issuer asserted the caller's person
    /// (`same_person`), one of that person's subjects. Exact comparison, as subjects are compared
    /// everywhere else.
    #[must_use]
    pub fn is_same_person(&self, other: &str) -> bool {
        other == self.subject
            || self
                .same_person
                .is_some_and(|all| all.iter().any(|s| s == other))
    }

    /// Whether the issuer asserted this caller's person, which turns on separation of duties in review.
    #[must_use]
    pub fn asserts_person(&self) -> bool {
        self.same_person.is_some()
    }

    /// Whether this caller keeps the runner's books: claims inbox events,
    /// files the run lifecycle / schedule / lint records, writes the
    /// `runtime` directory and mints per-run tokens. An admin or a runner,
    /// and never a machine caller — a token minted for a run must not
    /// impersonate the runner that minted it.
    #[must_use]
    pub fn may_keep_books(&self) -> bool {
        (self.is_admin || self.is_runner()) && !self.is_machine()
    }

    /// Whether this caller may write a `runtime` instance whose stored page is
    /// `current` (`None`: not written yet). A runner keeps its OWN page (#828):
    /// it creates one, or updates one it last wrote; another subject's page is
    /// not its to overwrite. Admins are decided before this is asked.
    #[must_use]
    pub fn may_write_runtime(&self, current: Option<&crate::ExpandedPage>) -> bool {
        self.is_runner()
            && self.may_keep_books()
            && current.is_none_or(|page| page.last_written_by.as_deref() == Some(self.subject))
    }

    /// Whether the caller's own credential holds the runner service role.
    #[must_use]
    pub fn is_runner(&self) -> bool {
        self.service == Some(escurel_types::service_role::ServiceRole::Runner)
    }

    /// Whether this caller's agent profile forbids writing `page_id`.
    #[must_use]
    pub fn agent_write_denied(&self, page_id: &str) -> bool {
        self.agent.is_some_and(|a| !a.allows_write(page_id))
    }

    /// Whether this caller is a MACHINE: a token minted for an agent run, a
    /// narrowed per-skill agent, or one acting for a runner (`run_id` /
    /// `skill` / `act.sub` claims). A person on a plain agent-role token (the
    /// extension, the CLI) is not.
    #[must_use]
    pub fn is_machine(&self) -> bool {
        self.run_id.is_some() || self.agent_skill.is_some() || self.actor.is_some()
    }
}

/// How many events mentioning an instance [`Indexer::may_read_instance`] inspects for the
/// `acl.read_referenced` grant (newest first). A bound, so a read never scans the whole bus.
const REFERENCE_SCAN_LIMIT: usize = 50;

/// The frontmatter field that carries a member's owning principal when an
/// owner is reached through a `[[community_member::id]]` wikilink.
const OWNER_CREDENTIAL_FIELD: &str = "credential";

/// The skill whose instance (id == `chat_group_id`) names the owner of a
/// chat group (ADR-13: `chat_group_id` := `community_member_id`). The
/// chat's owner is that instance's `owner_field` value, resolved the same
/// way as an instance owner.
const CHAT_OWNER_SKILL: &str = "community_member";

/// Chat groups named `page-chat:v1:<owner_sha256>:<page_id>` are bound to a page.
const PAGE_CHAT_PREFIX: &str = "page-chat:";

/// The page a page-bound chat group names, when `chat_group_id` is one
/// (`page-chat:v1:<owner_sha256>:<page_id>`); `None` for any other group.
#[must_use]
pub fn page_chat_page_id(chat_group_id: &str) -> Option<&str> {
    let rest = chat_group_id.strip_prefix(PAGE_CHAT_PREFIX)?;
    parse_page_chat(rest).map(|(_, page_id, _)| page_id)
}

/// Whether `chat_group_id` uses the page-bound naming scheme at all
/// (well-formed or not: a malformed one is refused by the ACL).
#[must_use]
pub fn is_page_chat(chat_group_id: &str) -> bool {
    chat_group_id.starts_with(PAGE_CHAT_PREFIX)
}

/// `v1:<owner_sha256>:<page_id>` → `(owner_sha256, page_id, skill)`, for a
/// well-formed instance page id only.
fn parse_page_chat(rest: &str) -> Option<(&str, &str, &str)> {
    let rest = rest.strip_prefix("v1:")?;
    let (owner_hash, page_id) = rest.split_once(':')?;
    let (skill, id) = crate::backend::rows::split_instance_page_id(page_id)?;
    if id == "."
        || id == ".."
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return None;
    }
    Some((owner_hash, page_id, skill))
}

/// Whether `page_id` + `parsed` is a `runtime` instance by path AND by its
/// declared `skill:` — the only admin-only write a runner holds.
fn is_runtime_instance(page_id: &str, parsed: &escurel_md::Page<'_>) -> bool {
    let runtime = escurel_types::runtime::RUNTIME_SKILL;
    parsed.frontmatter.page_kind == PageKind::Instance
        && crate::backend::rows::split_instance_page_id(page_id).is_some_and(|(s, _)| s == runtime)
        && parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(YamlValue::as_str)
            == Some(runtime)
}

/// The groups a skill's `acl.create` / `acl.update` grant, de-duplicated in
/// declaration order: what a per-run token narrowed to that skill carries.
#[must_use]
pub fn write_groups(acl: Option<&AclPolicy>) -> Vec<String> {
    let mut groups: Vec<String> = Vec::new();
    for g in acl
        .iter()
        .flat_map(|a| a.create.iter().chain(a.update.iter()).flatten())
    {
        let g = g.trim();
        if !g.is_empty() && !groups.iter().any(|w| w == g) {
            groups.push(g.to_owned());
        }
    }
    groups
}

fn subject_hash(subject: &str) -> String {
    format!("{:x}", Sha256::digest(subject.as_bytes()))
}

/// The `provenance` key naming the subject that captured an event.
///
/// **Server-owned.** `capture_event` overwrites whatever the caller put
/// there with the verified token subject, so it is a claim the gateway
/// makes and not one the client can forge. It lives inside the existing
/// free-form `provenance` JSON rather than in a new `events` column so the
/// change is purely additive across all three event backends (local table,
/// attached Postgres, lake) with no migration and no DDL to keep in step.
pub const CAPTURED_BY_FIELD: &str = "captured_by";

/// The `provenance` key naming the principal the capturing subject was
/// **acting for** — the runner behind a per-run agent token (#510).
///
/// **Server-owned**, exactly like [`CAPTURED_BY_FIELD`]: taken from the
/// verified token's `act.sub` and overwriting whatever the caller sent, so
/// the delegation chain is a gateway claim rather than a client assertion.
/// Absent when the caller acts as itself — the field records a delegation,
/// so an empty one would assert a chain that does not exist.
pub const CAPTURED_VIA_FIELD: &str = "captured_via";

/// The subject recorded in an event's `provenance.captured_by`, or `None`
/// when the event carries no (string) stamp — a pre-stamp legacy row.
#[must_use]
pub fn captured_by(provenance: &Value) -> Option<&str> {
    provenance.get(CAPTURED_BY_FIELD).and_then(Value::as_str)
}

/// Group names that may be granted only *structurally* — never via a
/// token claim or a DuckDB membership row. `public` is always present for
/// an authenticated caller; `owner` only when the caller's `sub` resolves
/// to the instance owner; `admin` only via the verified admin role. Any
/// occurrence of these in a token/membership source is discarded so a
/// misconfigured IdP can never impersonate them (CR §8.2).
pub(crate) const RESERVED_GROUPS: [&str; 3] = ["public", "owner", "admin"];

/// The four CRUD verbs an `acl:` block grants. `Delete` is parsed and
/// reported but, in v1, deletion flows through the same overwrite path as
/// `Update` (there is no distinct delete operation at the write boundary);
/// it is enforced as `Update`. A distinct delete-verb gate is phase 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verb {
    Read,
    Create,
    Update,
}

fn policy_verb(p: &AclPolicy, verb: Verb) -> Option<&Vec<String>> {
    match verb {
        Verb::Read => p.read.as_ref(),
        Verb::Create => p.create.as_ref(),
        Verb::Update => p.update.as_ref(),
    }
}

/// The pure half of [`Indexer::resolve_policy`]: walk `chain` most-specific
/// first and take the first block that declares `verb`, else the tenant
/// `defaults`, else an empty list (fail-closed). Split out so a caller that
/// resolves MANY policies — the skill catalogue — reads the tenant defaults
/// once instead of once per row.
fn resolve_policy_with(
    chain: &[Option<AclPolicy>],
    verb: Verb,
    defaults: &AclPolicy,
) -> Vec<String> {
    for acl in chain {
        if let Some(groups) = acl.as_ref().and_then(|p| policy_verb(p, verb)) {
            return groups.clone();
        }
    }
    policy_verb(defaults, verb).cloned().unwrap_or_default()
}

/// The shipped tenant default — reproduces today's behaviour (open read,
/// admin-only writes) for any tenant that has not configured
/// `acl_defaults` on its `escurel` meta-skill page.
fn shipped_tenant_default() -> AclPolicy {
    AclPolicy {
        read: Some(vec!["public".to_owned()]),
        create: Some(vec!["admin".to_owned()]),
        update: Some(vec!["admin".to_owned()]),
        delete: Some(vec!["admin".to_owned()]),
        ..AclPolicy::default()
    }
}

impl Indexer {
    /// Filter a skill CATALOGUE down to the rows `caller` may read (#374).
    ///
    /// `list_skills` was the one read verb that took no caller, so every
    /// authenticated principal enumerated every type in the tenant. This
    /// brings it in line with its siblings: a skill whose declared
    /// `acl.read` does not intersect the caller's effective groups is
    /// **absent** from the returned catalogue, never a distinguishable
    /// refusal.
    ///
    /// Two deliberate narrowings keep this from turning skills back into
    /// the access-control containers #351 removed:
    ///
    /// * a skill that declares **no** `acl:` block falls through to the
    ///   tenant default (`read: [public]` as shipped) and stays visible to
    ///   everyone — which is every skill in every tenant that has not opted
    ///   in;
    /// * the structural `owner` group is treated as **satisfied** here. A
    ///   skill page has no owner — `owner` is instance-grained — and the
    ///   legacy `visibility: owner` field maps to `acl.read: [owner]`
    ///   ([`crate::read::AclPolicy`]). Reading it as a catalogue
    ///   restriction would make every owner-visibility *type* vanish for
    ///   every non-admin caller, which is precisely backwards: a type whose
    ///   *instances* are private is still a discoverable type. Only an
    ///   explicit custom-group grant hides a skill.
    ///
    /// Admin bypasses, as everywhere.
    pub async fn filter_readable_skills(
        &self,
        caller: &AclCaller<'_>,
        skills: Vec<crate::read::SkillInfo>,
    ) -> Result<Vec<crate::read::SkillInfo>, IndexerError> {
        if caller.is_admin {
            return Ok(skills);
        }
        let mut effective = self.caller_groups(caller).await?;
        effective.insert("owner".to_owned());
        // Hoisted out of the loop: `resolve_policy` would re-read the
        // meta-skill page per row, turning a Tier-1 catalogue read into an
        // N+1 of indexed lookups.
        let defaults = self.tenant_acl_defaults().await?;
        let mut out = Vec::with_capacity(skills.len());
        for s in &skills {
            if intersects(
                &resolve_policy_with(std::slice::from_ref(&s.acl), Verb::Read, &defaults),
                &effective,
            ) {
                out.push(s.clone());
            }
        }
        Ok(out)
    }

    /// Whether `caller` may read an instance of `skill` with frontmatter
    /// `fm`. Deterministic: admin and public always pass; an owner-private
    /// instance passes only for its resolved owning subject; an
    /// owner-private instance whose owner cannot be resolved fails closed.
    pub async fn may_read_instance(
        &self,
        caller: &AclCaller<'_>,
        skill: &str,
        fm: &Value,
    ) -> Result<bool, IndexerError> {
        if caller.is_admin {
            return Ok(true);
        }
        let skills: Vec<crate::SkillInfo> = self.skill(skill).await?.into_iter().collect();
        let ctx = self.acl_context_inner(caller, &skills, false).await?;
        self.may_read_instance_in(&ctx, caller, skill, fm).await
    }

    /// A per-request snapshot of what instance READ decisions need: every
    /// skill's ACL (from the `skills` catalogue the caller already read), the
    /// tenant defaults and the caller's groups. Deciding a batch of hits through
    /// [`Self::may_read_instance_in`] then takes the connection a bounded number
    /// of times instead of three or more times per hit: behind a busy
    /// connection (the async runner's polling) each acquisition queues, so
    /// per-hit lookups made a non-admin search wait once per hit, per lane, per
    /// query variant. The snapshot is taken once per request; a policy edit
    /// applies from the next request.
    pub async fn acl_context(
        &self,
        caller: &AclCaller<'_>,
        skills: &[crate::SkillInfo],
    ) -> Result<AclContext, IndexerError> {
        self.acl_context_inner(caller, skills, true).await
    }

    async fn acl_context_inner(
        &self,
        caller: &AclCaller<'_>,
        skills: &[crate::SkillInfo],
        all_skills_loaded: bool,
    ) -> Result<AclContext, IndexerError> {
        if caller.is_admin {
            return Ok(AclContext::default());
        }
        self.acl_metrics
            .acl_context_builds
            .fetch_add(1, Ordering::Relaxed);
        Ok(AclContext {
            // Reversed, so that the first entry of an id wins, as in `Indexer::skill`.
            skills: skills
                .iter()
                .rev()
                .map(|s| {
                    (
                        s.id.clone(),
                        (
                            s.acl.clone(),
                            s.owner_field.clone(),
                            s.instance_acl_disabled,
                        ),
                    )
                })
                .collect(),
            defaults: self.tenant_acl_defaults().await?,
            groups: self.caller_groups(caller).await?,
            owners: tokio::sync::Mutex::new(HashMap::new()),
            all_skills_loaded,
        })
    }

    /// [`Self::may_read_instance`] decided against an [`AclContext`] built for
    /// the same `caller`. Same policy, same order; a skill missing from the
    /// context's catalogue has no skill-level ACL, exactly as a skill without a
    /// page does in [`Self::may_read_instance`].
    /// [`Self::may_read_instance`] for a whole list at once (#858): one
    /// catalogue read and one [`AclContext`], then every item decided against
    /// it. A list tool filtering item by item takes the tenant's connection
    /// three or more times per item, and behind a busy connection each of those
    /// queues. `items` are `(skill, frontmatter)`; the result is in the same
    /// order. Admins read everything.
    pub async fn readable_mask(
        &self,
        caller: &AclCaller<'_>,
        items: &[(&str, &Value)],
    ) -> Result<Vec<bool>, IndexerError> {
        if caller.is_admin || items.is_empty() {
            return Ok(vec![true; items.len()]);
        }
        let skills = self.list_skills().await?;
        let ctx = self.acl_context(caller, &skills).await?;
        let mut out = Vec::with_capacity(items.len());
        for (skill, fm) in items {
            out.push(self.may_read_instance_in(&ctx, caller, skill, fm).await?);
        }
        Ok(out)
    }

    pub async fn may_read_instance_in(
        &self,
        ctx: &AclContext,
        caller: &AclCaller<'_>,
        skill: &str,
        fm: &Value,
    ) -> Result<bool, IndexerError> {
        if caller.is_admin {
            return Ok(true);
        }
        let (acl, owner_field, instance_acl_disabled) = ctx
            .skills
            .get(skill)
            .cloned()
            .unwrap_or((None, None, false));
        if self
            .read_by_policy_with(
                &ctx.defaults,
                &ctx.groups,
                Some(&ctx.owners),
                caller,
                acl.as_ref(),
                owner_field.as_deref(),
                instance_acl_disabled,
                fm,
            )
            .await?
        {
            return Ok(true);
        }
        self.read_by_reference_with(
            ctx,
            caller,
            skill,
            acl.as_ref(),
            owner_field.as_deref(),
            instance_acl_disabled,
            fm,
        )
        .await
    }

    /// [`Self::read_by_policy`] with the tenant defaults and the caller's groups
    /// already resolved. The structural `owner` group is resolved only when the
    /// policy names it: `caller_groups` never contains `owner` (reserved), so
    /// "groups ∪ {owner if owns} intersects policy" is exactly "groups intersect
    /// policy, or policy names owner and the caller owns it".
    #[allow(clippy::too_many_arguments)]
    async fn read_by_policy_with(
        &self,
        defaults: &AclPolicy,
        groups: &HashSet<String>,
        owners: Option<&OwnerMemo>,
        caller: &AclCaller<'_>,
        acl: Option<&AclPolicy>,
        owner_field: Option<&str>,
        instance_acl_disabled: bool,
        fm: &Value,
    ) -> Result<bool, IndexerError> {
        let instance = if instance_acl_disabled {
            None
        } else {
            instance_acl(fm)
        };
        let policy = resolve_policy_with(&[instance, acl.cloned()], Verb::Read, defaults);
        if intersects(&policy, groups) {
            return Ok(true);
        }
        if !policy.iter().any(|g| g == "owner") {
            return Ok(false);
        }
        let owner = match owners {
            Some(memo) => {
                self.resolve_owner_subject_memo(memo, owner_field, fm)
                    .await?
            }
            None => self.resolve_owner_subject(owner_field, fm).await?,
        };
        Ok(owner.as_deref() == Some(caller.subject))
    }

    /// [`Self::resolve_owner_subject`], remembered per request: a wikilink owner
    /// costs a resolve + expand, and a search's hits often share one owner.
    async fn resolve_owner_subject_memo(
        &self,
        memo: &OwnerMemo,
        owner_field: Option<&str>,
        fm: &Value,
    ) -> Result<Option<String>, IndexerError> {
        let Some(raw) = owner_field.and_then(|f| fm.get(f)).and_then(Value::as_str) else {
            return Ok(None);
        };
        if let Some(hit) = memo.lock().await.get(raw) {
            return Ok(hit.clone());
        }
        let owner = self.resolve_owner_subject(owner_field, fm).await?;
        memo.lock().await.insert(raw.to_owned(), owner.clone());
        Ok(owner)
    }

    /// The `acl.read_referenced` grant: a holder may read an instance of this skill when an event
    /// it reads through `acl.read_events` references the instance as `[[skill::id]]` in its body,
    /// and that event's capturer may read the instance by the ordinary rules (so a requester cannot
    /// name somebody else's attachment). The capturer is judged by subject and stored membership:
    /// their token groups are not known after the fact.
    #[allow(clippy::too_many_arguments)]
    async fn read_by_reference_with(
        &self,
        ctx: &AclContext,
        caller: &AclCaller<'_>,
        skill: &str,
        acl: Option<&AclPolicy>,
        owner_field: Option<&str>,
        instance_acl_disabled: bool,
        fm: &Value,
    ) -> Result<bool, IndexerError> {
        let Some(granted) = acl.and_then(|a| a.read_referenced.as_ref()) else {
            return Ok(false);
        };
        if !intersects(granted, &ctx.groups) {
            return Ok(false);
        }
        let Some(id) = fm
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return Ok(false);
        };
        let needle = format!("[[{skill}::{id}");
        for event in self
            .events_mentioning(&needle, REFERENCE_SCAN_LIMIT)
            .await?
        {
            let links = escurel_md::wikilink::parse_wikilinks(&event.body)
                .into_iter()
                .any(|wl| wl.skill.as_deref() == Some(skill) && wl.id.as_deref() == Some(id));
            if !links
                || !self
                    .may_read_event_by_grant_with(Some(ctx), caller, &event)
                    .await?
            {
                continue;
            }
            let Some(capturer) = captured_by(&event.provenance) else {
                continue;
            };
            let as_capturer = AclCaller {
                subject: capturer,
                ..AclCaller::default()
            };
            let cap_groups = self.caller_groups(&as_capturer).await?;
            if self
                .read_by_policy_with(
                    &ctx.defaults,
                    &cap_groups,
                    None,
                    &as_capturer,
                    acl,
                    owner_field,
                    instance_acl_disabled,
                    fm,
                )
                .await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The `acl.read_events` grant: `caller` holds a group the event's label skill lists there,
    /// so it may read the event whoever captured it and wherever it is filed.
    pub async fn may_read_event_by_grant(
        &self,
        caller: &AclCaller<'_>,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        self.may_read_event_by_grant_with(None, caller, event).await
    }

    async fn may_read_event_by_grant_with(
        &self,
        ctx: Option<&AclContext>,
        caller: &AclCaller<'_>,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        if let Some(ctx) = ctx {
            if let Some((acl, _, _)) = ctx.skills.get(&event.label_skill) {
                let Some(granted) = acl.as_ref().and_then(|a| a.read_events.as_ref()) else {
                    return Ok(false);
                };
                return Ok(intersects(granted, &ctx.groups));
            }
            if ctx.all_skills_loaded {
                return Ok(false);
            }
            let Some((Some(acl), _, _)) = self.skill_acl(&event.label_skill).await? else {
                return Ok(false);
            };
            let Some(granted) = acl.read_events.as_ref() else {
                return Ok(false);
            };
            return Ok(intersects(granted, &ctx.groups));
        }
        let Some((Some(acl), _, _)) = self.skill_acl(&event.label_skill).await? else {
            return Ok(false);
        };
        let Some(granted) = acl.read_events.as_ref() else {
            return Ok(false);
        };
        Ok(intersects(granted, &self.caller_groups(caller).await?))
    }

    /// Whether `caller` may file an UNASSIGNED event it reads through `acl.read_events` into
    /// `target_page_id`: the target must be an existing instance the caller can read. No write grant
    /// on the target is needed; that is the point of the grant.
    pub async fn may_file_granted_event(
        &self,
        caller: &AclCaller<'_>,
        event: &crate::EventInfo,
        target_page_id: &str,
    ) -> Result<bool, IndexerError> {
        if caller.agent_write_denied(target_page_id)
            || !self.may_read_event_by_grant(caller, event).await?
        {
            return Ok(false);
        }
        match self.expand(target_page_id, None, None).await? {
            Some(target) if target.page.page_kind == PageKind::Instance => {
                self.may_read_instance(caller, &target.page.skill, &target.frontmatter)
                    .await
            }
            _ => Ok(false),
        }
    }

    /// The `acl.propose` grant: whether `caller` may hold a DRAFT of `content` for `page_id`
    /// without a write grant. The target must be an instance page whose path, incoming `skill:`
    /// and stored page (if any) all name the same skill, and that skill must list one of the
    /// caller's groups under `propose`. A narrowed agent token stays confined to its skills.
    pub async fn may_propose_page(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        content: &str,
    ) -> Result<bool, IndexerError> {
        if caller.agent_write_denied(page_id) {
            return Ok(false);
        }
        if caller.is_admin {
            return Ok(true);
        }
        let Some((path_skill, _)) = crate::backend::rows::split_instance_page_id(page_id) else {
            return Ok(false);
        };
        let Ok(parsed) = parse(content) else {
            return Ok(false);
        };
        if parsed.frontmatter.page_kind != PageKind::Instance
            || parsed
                .frontmatter
                .fields
                .get("skill")
                .and_then(YamlValue::as_str)
                != Some(path_skill)
        {
            return Ok(false);
        }
        if let Some(stored) = self.expand(page_id, None, None).await?
            && stored.page.skill != path_skill
        {
            return Ok(false);
        }
        if caller
            .agent_skill
            .is_some_and(|scope| !scope.split(',').any(|allowed| allowed == path_skill))
        {
            return Ok(false);
        }
        let Some((Some(acl), _, _)) = self.skill_acl(path_skill).await? else {
            return Ok(false);
        };
        let Some(granted) = acl.propose.as_ref() else {
            return Ok(false);
        };
        Ok(intersects(granted, &self.caller_groups(caller).await?))
    }

    /// The skill-page AUTHORITY keys (`escurel_types::skill_authority`) a
    /// write would change at `page_id` that `caller` may not change; empty =
    /// go on. `incoming` is the page as it would be, `None` for a removal.
    ///
    /// Only a skill page is judged: its path is under `markdown/skills/`, or
    /// its frontmatter splits to `kind: skill` on either side (the lenient
    /// split the key diff reads, so a page that fails the full parse is still
    /// judged). A stored page that does not split at all is judged as a skill
    /// (fail closed). A page that BECOMES a skill is a create: every key it
    /// carries counts as changed; one that STOPS being a skill removes them
    /// all. Otherwise an instance carrying `schedule`/`autonomy` as data
    /// could be relabelled `kind: skill` with nothing "changed".
    ///
    /// A change is allowed to a PERSON who is admin, who is in a group of the
    /// operator's skill-page rule (`ESCUREL_SKILL_ADMIN_GROUPS`, not `*`), or
    /// who is in the STORED skill's `acl.update` groups — never the incoming
    /// page's: a draft that lists its author there would otherwise promote
    /// itself. A create has no stored skill, so a new skill carrying authority
    /// keys is an admin's or a skill administrator's; so is a stored skill
    /// without `acl.update`. A machine
    /// (run, narrowed agent, delegated token) never changes them, admin
    /// role or not. The structural `public` group grants nothing here.
    pub async fn skill_authority_denied(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        incoming: Option<&str>,
    ) -> Result<Vec<String>, IndexerError> {
        let stored = self.read_page_markdown(page_id).await?;
        let by_path = page_id.starts_with("markdown/skills/");
        let stored_fields = stored
            .as_deref()
            .map(|md| escurel_md::split_frontmatter(md).map(|(f, _)| f));
        let was_skill = by_path
            || match &stored_fields {
                Some(Ok(fields)) => declares_skill(fields),
                Some(Err(_)) => true,
                None => false,
            };
        let is_skill = by_path
            || incoming
                .and_then(|md| escurel_md::split_frontmatter(md).ok())
                .is_some_and(|(fields, _)| declares_skill(&fields));
        if !was_skill && !is_skill {
            return Ok(Vec::new());
        }
        // A side that is not a skill carries no authority: comparing against
        // nothing makes the transition a create (or a removal) of every key.
        let changed = escurel_md::skill_md::changed_authority_keys(
            stored.as_deref().filter(|_| was_skill),
            incoming.filter(|_| is_skill),
        );
        if changed.is_empty() || caller.is_machine() {
            return Ok(changed);
        }
        if caller.is_admin {
            return Ok(Vec::new());
        }
        let mut groups = self.caller_groups(caller).await?;
        groups.remove("public");
        // The operator's skill administrators (`ESCUREL_SKILL_ADMIN_GROUPS`) set authority keys as
        // `escurel:admin` does: they are who writes skill pages, so a new skill (no stored
        // `acl.update` to grant it) is theirs too. `*` names no administrators and grants nothing here.
        if let crate::SkillWritePolicy::Groups(admins) = self.skill_write_policy()
            && admins.iter().any(|g| groups.contains(g))
        {
            return Ok(Vec::new());
        }
        let update = match stored_fields {
            Some(Ok(fields)) if was_skill => {
                let fm: Value = serde_json::from_str(&crate::indexer::mapping_to_json(&fields)?)?;
                crate::read::parse_named_acl(&fm, "acl").and_then(|acl| acl.update)
            }
            _ => None,
        };
        let Some(update) = update else {
            return Ok(changed);
        };
        if intersects(&update, &groups) {
            return Ok(Vec::new());
        }
        Ok(changed)
    }

    /// Whether `caller` may WRITE (create/overwrite) the instance page at
    /// `page_id` with `content`. Symmetric to [`Self::may_read_instance`]
    /// but WITHOUT the public shortcut: a write is allowed only for admin,
    /// or for the resolved owner of BOTH the existing page (no hijack) and
    /// the incoming content (no create-for-/transfer-to another subject).
    /// Public / no-`owner_field` instances are therefore admin-write-only.
    ///
    /// `kind: instance` pages are judged by their ACL here (P1). A SKILL page
    /// (`markdown/skills/*`, or one declaring `kind: skill`) needs admin or a
    /// group of the operator's skill-page rule ([`crate::SkillWritePolicy`],
    /// `ESCUREL_SKILL_ADMIN_GROUPS`); other pages return `Ok(true)` and keep
    /// the existing meta-skill protection.
    pub async fn may_write_page(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        content: &str,
    ) -> Result<bool, IndexerError> {
        self.may_write_page_as(caller, page_id, content, true).await
    }

    /// Whether `caller` may PROPOSE `content` at `page_id` as a draft on the
    /// strength of a write grant: [`Self::may_write_page`] without the
    /// skill-page rule. Writing a skill page is an administrator's, proposing
    /// a change to one is not; the promotion is judged by `may_write_page`.
    pub async fn may_draft_page(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        content: &str,
    ) -> Result<bool, IndexerError> {
        self.may_write_page_as(caller, page_id, content, false)
            .await
    }

    async fn may_write_page_as(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        content: &str,
        skill_pages_gated: bool,
    ) -> Result<bool, IndexerError> {
        // An agent's write scope binds even an admin-role token: it is the
        // narrowing the agent exists for.
        if caller.agent_write_denied(page_id) {
            return Ok(false);
        }
        if caller.is_admin {
            return Ok(true);
        }
        if skill_pages_gated
            && self
                .skill_page_write_denied(caller, page_id, content)
                .await?
        {
            return Ok(false);
        }
        let parsed = parse(content)?;
        // The runner keeps its own `runtime` page (#828): the one admin-only
        // write a runner credential holds, and only for a page that is a
        // runtime instance both by path and by what it declares.
        if caller.may_keep_books()
            && is_runtime_instance(page_id, &parsed)
            && caller.may_write_runtime(self.expand(page_id, None, None).await?.as_ref())
        {
            return Ok(true);
        }
        // An admin-only system skill (`agent`) is authority: neither its page,
        // a page claiming it, nor an instance under its path is a member's to
        // write — checked before every grant below can widen it.
        if crate::system_skills::is_admin_only_path(page_id)
            || crate::system_skills::declares_admin_only(&parsed.frontmatter)
        {
            return Ok(false);
        }
        let declared = |key: &str| {
            parsed
                .frontmatter
                .fields
                .get(key)
                .and_then(YamlValue::as_str)
                .unwrap_or("")
                .to_owned()
        };
        if parsed.frontmatter.page_kind != PageKind::Instance {
            return Ok(true); // P1: gate instance writes only
        }
        // Async-ops: a workflow STEP runs under a caller-scoped (non-admin)
        // token and must be able to write the instance its step PRODUCES — a
        // run-scoped, deterministic page id. The produced skills are often
        // no-owner (admin-write-only below), which would forbid the scoped
        // harness, so a `start_operation` workflow could never write its own
        // outputs. Allow it ONLY when every invariant holds:
        //   1. `page_id` is under `markdown/instances/<skill>/<stem>.md` where
        //      `<skill>` matches `parsed.frontmatter.skill` (never `workflow-run`
        //      or an admin-only skill) and respects `caller.agent_skill`;
        //   2. an ACTIVE `workflow-run` board matching `<run_slug>` exists and
        //      names THIS caller as `requested_by`;
        //   3. the `kind: workflow` skill referenced by `board.wf_skill`
        //      explicitly declares a phase producing `<skill>` for `<phase>`;
        //   4. if `page_id` already exists, it is owned by `caller.subject`
        //      (never overwriting another principal's or pre-existing page).
        // Anything that fails falls through to normal `may_write_instance`.
        if !caller.subject.is_empty()
            && self
                .may_write_workflow_produced(caller, page_id, &parsed)
                .await?
        {
            return Ok(true);
        }
        let incoming_fm: Value = serde_json::from_str(&crate::indexer::mapping_to_json(
            &parsed.frontmatter.fields,
        )?)?;
        let existing_fm: Option<Value> = self
            .expand(page_id, None, None)
            .await?
            .map(|e| e.frontmatter);
        // Every skill the write touches must grant it: the one the bytes
        // declare, the one the PATH names and the one the stored page was
        // written under. Judging the declared skill alone let a member who may
        // write notes land `skill: note` bytes under `markdown/instances/
        // customer/` (by `update_page` or by `move_page`), or overwrite a
        // stored customer by relabelling it — the same three skills
        // `validate` already consults.
        let declared_skill = declared("skill");
        let stored_skill = existing_fm
            .as_ref()
            .and_then(|f| f.get("skill"))
            .and_then(Value::as_str);
        let path_skill = crate::backend::rows::split_instance_page_id(page_id).map(|(s, _)| s);
        let mut skills = vec![declared_skill.as_str()];
        for s in [path_skill, stored_skill].into_iter().flatten() {
            if !skills.contains(&s) {
                skills.push(s);
            }
        }
        for skill in skills {
            if !self
                .may_write_instance(caller, skill, existing_fm.as_ref(), &incoming_fm)
                .await?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The deterministic write decision given the caller, the target
    /// `skill`, the existing instance frontmatter (`None` for a create),
    /// and the incoming frontmatter. Admin always passes; otherwise the
    /// caller must be the resolved owner of the existing page (if any) AND
    /// of the incoming content; an unresolved owner fails closed.
    ///
    /// One refinement on the overwrite path: an owner-scoped instance
    /// (`owner_field.is_some()`) whose existing owner is now unresolvable
    /// (`None` — an orphaned/erased tombstone) may be RECLAIMED by a caller
    /// who owns the incoming content, so the rightful owner can re-create
    /// their own erased instance. Public / no-`owner_field` instances are
    /// never reclaimable and stay admin-write-only.
    ///
    /// On the overwrite path the STORED page's own `acl:` block (#351) is
    /// consulted ahead of the skill's, so a write grant can be scoped to
    /// one instance — see [`instance_acl`] and the inline note below for
    /// why the incoming block is deliberately not read.
    pub async fn may_write_instance(
        &self,
        caller: &AclCaller<'_>,
        skill: &str,
        existing_fm: Option<&Value>,
        incoming_fm: &Value,
    ) -> Result<bool, IndexerError> {
        // No page id is passed here, so the agent scope is checked against the
        // instance page the skill and id name; with no id to name one, an
        // agent with a write scope may not write at all.
        if caller.agent.is_some() {
            let id = incoming_fm
                .get("id")
                .or_else(|| existing_fm.and_then(|f| f.get("id")))
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty());
            let denied = match id {
                Some(id) => {
                    caller.agent_write_denied(&crate::backend::rows::instance_page_id(skill, id))
                }
                None => caller.agent.is_some_and(|a| a.write.is_some()),
            };
            if denied {
                return Ok(false);
            }
        }
        if caller.is_admin {
            return Ok(true);
        }
        // A system skill's instances are admin-written, whatever its page grants.
        if crate::system_skills::is_admin_only_skill(skill) {
            return Ok(false);
        }
        // A narrowed agent token writes only its named skills' instances,
        // whatever its groups would otherwise reach.
        if caller
            .agent_skill
            .is_some_and(|scope| !scope.split(',').any(|allowed| allowed == skill))
        {
            return Ok(false);
        }
        let (acl, owner_field, instance_acl_disabled) =
            self.skill_acl(skill).await?.unwrap_or((None, None, false));
        let mut effective = self.caller_groups(caller).await?;

        // The `owner` group resolves differently per write verb (CR §4.4):
        // on CREATE the caller must own the INCOMING content (no
        // create-for-another); on OVERWRITE the caller must own the
        // EXISTING page (no hijack), with one refinement — an owner-scoped
        // instance whose existing owner is now unresolvable is ORPHANED and
        // may be RECLAIMED by a caller who owns the incoming content (so a
        // member who erased their data can re-create it). Public /
        // no-`owner_field` skills never resolve an owner and stay
        // admin-write-only via the policy intersection.
        let verb = match existing_fm {
            Some(existing) => {
                let existing_owner = self
                    .resolve_owner_subject(owner_field.as_deref(), existing)
                    .await?;
                if existing_owner.as_deref() == Some(caller.subject) {
                    effective.insert("owner".to_owned());
                } else if owner_field.is_some()
                    && existing_owner.is_none()
                    && self
                        .resolve_owner_subject(owner_field.as_deref(), incoming_fm)
                        .await?
                        .as_deref()
                        == Some(caller.subject)
                {
                    effective.insert("owner".to_owned()); // orphan reclaim
                }
                Verb::Update
            }
            None => {
                if self
                    .resolve_owner_subject(owner_field.as_deref(), incoming_fm)
                    .await?
                    .as_deref()
                    == Some(caller.subject)
                {
                    effective.insert("owner".to_owned());
                }
                Verb::Create
            }
        };

        // The instance's OWN block scopes the write, but only on the
        // overwrite path and only from the STORED page: taking it from the
        // incoming content would let a caller authorise its own write by
        // shipping a block that grants itself. A CREATE has no stored page
        // to be scoped by, so it stays skill-grained (the create grant is
        // "may add instances of this type", which is a skill-level claim).
        let instance = if instance_acl_disabled {
            None
        } else {
            existing_fm.and_then(instance_acl)
        };
        let policy = self.resolve_policy(&[instance, acl], verb).await?;
        Ok(intersects(&policy, &effective))
    }

    /// Whether `caller` may REVIEW pages of the kind `skill`: the kind's own
    /// write grant (`acl.update` and `acl.create` on the skill page, by
    /// group), judged without any page.
    ///
    /// Used for a proposal for a new object from a remote store (author
    /// decision 2026-12-05): there is no accepted page to judge from, and the
    /// proposed bytes are an edit made outside escurel, so neither their
    /// `acl:` block nor their owner field may grant anything. The per-page
    /// `owner` group therefore never applies here. Admin passes; a system
    /// skill's instances stay admin-only; an agent never reviews.
    pub async fn may_review_kind(
        &self,
        caller: &AclCaller<'_>,
        skill: &str,
    ) -> Result<bool, IndexerError> {
        if caller.is_admin {
            return Ok(true);
        }
        if skill.is_empty()
            || caller.agent.is_some()
            || caller.agent_skill.is_some()
            || crate::system_skills::is_admin_only_skill(skill)
        {
            return Ok(false);
        }
        let Some((acl, _, _)) = self.skill_acl(skill).await? else {
            return Ok(false);
        };
        let mut effective = self.caller_groups(caller).await?;
        effective.remove("owner");
        // Accepting creates a page: the kind must grant its reviewer both
        // the update (review) and the create right by group, so accepting
        // never makes a page the reviewer could not create with
        // `update_page` on a group grant (a kind whose create is narrower
        // than its update stays with those it grants).
        let update = self
            .resolve_policy(&[None, acl.clone()], Verb::Update)
            .await?;
        let create = self.resolve_policy(&[None, acl], Verb::Create).await?;
        Ok(intersects(&update, &effective) && intersects(&create, &effective))
    }

    /// Whether `caller` may review `content` proposed as a NEW page at
    /// `page_id` by a remote store: an instance page whose kind (by its path
    /// and by what it declares) `caller` may review ([`Self::may_review_kind`]).
    /// Anything else (a skill page, an admin-only path, an unparseable page)
    /// is an admin's.
    pub async fn may_review_new_page(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        content: &str,
    ) -> Result<bool, IndexerError> {
        if caller.agent_write_denied(page_id) {
            return Ok(false);
        }
        if caller.is_admin {
            return Ok(true);
        }
        let Ok(parsed) = parse(content) else {
            return Ok(false);
        };
        if parsed.frontmatter.page_kind != PageKind::Instance
            || crate::system_skills::is_admin_only_path(page_id)
            || crate::system_skills::declares_admin_only(&parsed.frontmatter)
        {
            return Ok(false);
        }
        let Some((path_skill, _)) = crate::backend::rows::split_instance_page_id(page_id) else {
            return Ok(false);
        };
        let declared = parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(YamlValue::as_str)
            .unwrap_or("");
        if declared != path_skill {
            return Ok(false);
        }
        self.may_review_kind(caller, path_skill).await
    }

    /// [`Self::may_review_kind`] evaluated against a hoisted [`AclContext`]
    /// with zero DuckDB queries.
    #[must_use]
    pub fn may_review_kind_in(
        &self,
        ctx: &AclContext,
        caller: &AclCaller<'_>,
        skill: &str,
    ) -> bool {
        if caller.is_admin {
            return true;
        }
        if skill.is_empty()
            || caller.agent.is_some()
            || caller.agent_skill.is_some()
            || crate::system_skills::is_admin_only_skill(skill)
        {
            return false;
        }
        let Some((acl, _, _)) = ctx.skills.get(skill) else {
            return false;
        };
        let update = resolve_policy_with(&[None, acl.clone()], Verb::Update, &ctx.defaults);
        let create = resolve_policy_with(&[None, acl.clone()], Verb::Create, &ctx.defaults);
        let matches = |policy: &[String]| {
            policy
                .iter()
                .any(|g| g != "owner" && ctx.groups.contains(g))
        };
        matches(&update) && matches(&create)
    }

    /// [`Self::may_review_new_page`] evaluated against a hoisted [`AclContext`]
    /// with zero DuckDB queries.
    #[must_use]
    pub fn may_review_new_page_in(
        &self,
        ctx: &AclContext,
        caller: &AclCaller<'_>,
        page_id: &str,
        content: &str,
    ) -> bool {
        if caller.agent_write_denied(page_id) {
            return false;
        }
        if caller.is_admin {
            return true;
        }
        let Ok(parsed) = parse(content) else {
            return false;
        };
        if parsed.frontmatter.page_kind != PageKind::Instance
            || crate::system_skills::is_admin_only_path(page_id)
            || crate::system_skills::declares_admin_only(&parsed.frontmatter)
        {
            return false;
        }
        let Some((path_skill, _)) = crate::backend::rows::split_instance_page_id(page_id) else {
            return false;
        };
        let declared = parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(YamlValue::as_str)
            .unwrap_or("");
        if declared != path_skill {
            return false;
        }
        self.may_review_kind_in(ctx, caller, path_skill)
    }

    /// Whether `caller` may read/append a chat group's history. The chat is
    /// owned by the [`CHAT_OWNER_SKILL`] instance whose id == `chat_group_id`
    /// (its `owner_field` value, e.g. `community_member.credential`). Admin
    /// bypasses. A `chat_group_id` with no owning instance — or an owner that
    /// cannot be resolved — is treated as ungated (compat: non-member chat
    /// groups keep their prior open behaviour), so only chats that DO map to
    /// an owned member become private.
    pub async fn may_access_chat(
        &self,
        caller: &AclCaller<'_>,
        chat_group_id: &str,
    ) -> Result<bool, IndexerError> {
        if let Some(rest) = chat_group_id.strip_prefix(PAGE_CHAT_PREFIX) {
            return self.may_access_page_chat(caller, rest).await;
        }
        if caller.is_admin {
            return Ok(true);
        }
        let page_id = crate::backend::rows::instance_page_id(CHAT_OWNER_SKILL, chat_group_id);
        let Some(expanded) = self.expand(&page_id, None, None).await? else {
            return Ok(true); // no owning instance → ungated (compat)
        };
        let owner_field = self
            .skill_acl(CHAT_OWNER_SKILL)
            .await?
            .and_then(|(_, owner_field, _)| owner_field);
        match self
            .resolve_owner_subject(owner_field.as_deref(), &expanded.frontmatter)
            .await?
        {
            Some(owner) => Ok(owner == caller.subject),
            None => Ok(true), // owner unresolvable → ungated (compat)
        }
    }

    /// Private experiment roots protect their entire event lineage even in rollout modes.
    pub async fn requires_private_event_acl(
        &self,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        self.requires_private_event_acl_in(&EventAclContext::default(), event)
            .await
    }

    /// [`Self::requires_private_event_acl`] evaluated against a hoisted [`EventAclContext`].
    pub async fn requires_private_event_acl_in(
        &self,
        ctx: &EventAclContext,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        if event.requires_private_event_acl() {
            return Ok(true);
        }
        Ok(self.improvement_root_in(ctx, event).await?.is_some())
    }

    async fn improvement_root_in(
        &self,
        ctx: &EventAclContext,
        event: &crate::EventInfo,
    ) -> Result<Option<crate::EventInfo>, IndexerError> {
        let Some(root_id) = event
            .root_event_id
            .as_deref()
            .filter(|id| *id != event.event_id)
        else {
            return Ok(None);
        };
        Ok(self
            .lookup_event_in(ctx, root_id)
            .await?
            .filter(|root| root.label_skill == "escurel-skill-improvement"))
    }

    /// Build a hoisted [`EventAclContext`] for evaluating [`Self::requires_private_event_acl_in`]
    /// and [`Self::may_read_event_in`] across `events` in O(1) DuckDB queries.
    ///
    /// When `full_acl` is `false` (e.g. `EventAclMode::Off`), only related events needed
    /// for private-lineage protection are batched — no `AclContext` or target pages are
    /// loaded. Admins and runners short-circuit with zero DuckDB queries.
    pub async fn event_acl_context_for_mode(
        &self,
        caller: &AclCaller<'_>,
        events: &[crate::EventInfo],
        full_acl: bool,
        existing_skills: Option<&[crate::SkillInfo]>,
    ) -> Result<EventAclContext, IndexerError> {
        if events.is_empty() || caller.is_admin || caller.may_keep_books() {
            return Ok(EventAclContext::default());
        }

        // 1. Collect all unique related event IDs referenced by `events` (1-hop).
        let mut prefetched_event_ids: HashSet<String> = HashSet::new();
        let mut event_ids_vec: Vec<String> = Vec::new();
        let mut push_event_id = |id: &str| {
            if prefetched_event_ids.insert(id.to_owned()) {
                event_ids_vec.push(id.to_owned());
            }
        };
        for e in events {
            if let Some(root_id) = e.root_event_id.as_deref()
                && (root_id != e.event_id
                    || e.label_skill == "escurel:skill-evaluation"
                    || e.is_private_evolve_event())
            {
                push_event_id(root_id);
            }
            if full_acl
                && e.kind == crate::EventKind::System
                && e.label_skill == "escurel:run"
                && e.instance_page_id.is_none()
                && let Some(run_id) = e.run_id.as_deref().filter(|r| !r.is_empty())
                && let Some(root_id) = e.root_event_id.as_deref().filter(|r| !r.is_empty())
                && root_id != e.event_id
            {
                let started_id = format!("run:{run_id}:started");
                push_event_id(&started_id);
                push_event_id(root_id);
            }
        }
        let prefetched_events = if event_ids_vec.is_empty() {
            HashMap::new()
        } else {
            let refs: Vec<&str> = event_ids_vec.iter().map(String::as_str).collect();
            self.get_events_by_ids(&refs).await?
        };

        if !full_acl {
            return Ok(EventAclContext {
                acl: None,
                events: prefetched_events,
                prefetched_event_ids,
                pages: HashMap::new(),
                prefetched_page_ids: HashSet::new(),
            });
        }

        // 2. Build ONE `AclContext` for the whole batch.
        let owned_skills;
        let skills_slice = match existing_skills {
            Some(s) => s,
            None => {
                owned_skills = self.list_skills().await?;
                &owned_skills
            }
        };
        let acl = self.acl_context(caller, skills_slice).await?;

        // 3. Collect unique `instance_page_id` targets for events that will actually
        //    consult their filed instance page (skipping private-lineage and
        //    `acl.read_events`-granted rows that short-circuit earlier).
        let mut prefetched_page_ids: HashSet<String> = HashSet::new();
        let mut page_ids_vec: Vec<String> = Vec::new();
        for e in events {
            let Some(page_id) = e.instance_page_id.as_deref() else {
                continue;
            };
            let is_improvement_descendant = e
                .root_event_id
                .as_deref()
                .filter(|r| *r != e.event_id)
                .and_then(|r| prefetched_events.get(r))
                .is_some_and(|root| root.label_skill == "escurel-skill-improvement");
            if e.requires_private_event_acl() || is_improvement_descendant {
                continue;
            }
            if let Some((Some(skill_acl), _, _)) = acl.skills.get(&e.label_skill)
                && let Some(granted) = skill_acl.read_events.as_ref()
                && intersects(granted, &acl.groups)
            {
                continue;
            }
            if prefetched_page_ids.insert(page_id.to_owned()) {
                page_ids_vec.push(page_id.to_owned());
            }
        }
        let prefetched_pages = if page_ids_vec.is_empty() {
            HashMap::new()
        } else {
            let refs: Vec<&str> = page_ids_vec.iter().map(String::as_str).collect();
            self.page_acl_targets_by_ids(&refs).await?
        };

        Ok(EventAclContext {
            acl: Some(acl),
            events: prefetched_events,
            prefetched_event_ids,
            pages: prefetched_pages,
            prefetched_page_ids,
        })
    }

    /// Convenience wrapper for [`Self::event_acl_context_for_mode`] with `full_acl = true`.
    pub async fn event_acl_context(
        &self,
        caller: &AclCaller<'_>,
        events: &[crate::EventInfo],
    ) -> Result<EventAclContext, IndexerError> {
        self.event_acl_context_for_mode(caller, events, true, None)
            .await
    }

    async fn lookup_event_in(
        &self,
        ctx: &EventAclContext,
        event_id: &str,
    ) -> Result<Option<crate::EventInfo>, IndexerError> {
        if ctx.prefetched_event_ids.contains(event_id) {
            return Ok(ctx.events.get(event_id).cloned());
        }
        self.get_event(event_id).await
    }

    async fn lookup_page_acl_in(
        &self,
        ctx: &EventAclContext,
        page_id: &str,
    ) -> Result<Option<(String, Value)>, IndexerError> {
        if ctx.prefetched_page_ids.contains(page_id) {
            return Ok(ctx.pages.get(page_id).cloned());
        }
        self.page_acl_target(page_id).await
    }

    async fn page_acl_target(
        &self,
        page_id: &str,
    ) -> Result<Option<(String, Value)>, IndexerError> {
        let mut map = self.page_acl_targets_by_ids(&[page_id]).await?;
        Ok(map.remove(page_id))
    }

    async fn page_acl_targets_by_ids(
        &self,
        page_ids: &[&str],
    ) -> Result<HashMap<String, (String, Value)>, IndexerError> {
        const BATCH_SIZE: usize = 500;
        if page_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let mut seen = HashSet::with_capacity(page_ids.len());
        let unique: Vec<String> = page_ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .map(str::to_owned)
            .collect();
        if unique.is_empty() {
            return Ok(HashMap::new());
        }
        let conn = self.read_conn().await?;
        crate::backend::blocking_section(|| -> Result<_, IndexerError> {
            let mut out = HashMap::with_capacity(unique.len());
            for chunk in unique.chunks(BATCH_SIZE) {
                self.acl_metrics
                    .page_acl_queries
                    .fetch_add(1, Ordering::Relaxed);
                let placeholders = vec!["?"; chunk.len()].join(", ");
                let sql = format!(
                    "SELECT page_id, skill, frontmatter::VARCHAR \
                     FROM pages WHERE scenario IS NULL AND page_id IN ({placeholders})"
                );
                let mut stmt = conn.prepare(&sql)?;
                let bindings: Vec<&str> = chunk.iter().map(String::as_str).collect();
                let rows = stmt
                    .query_map(duckdb::params_from_iter(bindings.iter()), |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                        ))
                    })?
                    .collect::<duckdb::Result<Vec<_>>>()?;
                for (pid, skill, fm_json) in rows {
                    let fm: Value = serde_json::from_str(&fm_json)?;
                    out.insert(pid, (skill, fm));
                }
            }
            Ok(out)
        })
    }

    async fn may_read_instance_with(
        &self,
        acl: Option<&AclContext>,
        caller: &AclCaller<'_>,
        skill: &str,
        fm: &Value,
    ) -> Result<bool, IndexerError> {
        match acl {
            Some(ctx) => self.may_read_instance_in(ctx, caller, skill, fm).await,
            None => self.may_read_instance(caller, skill, fm).await,
        }
    }

    /// Whether `caller` may see event `event`.
    ///
    /// **An event's visibility follows the record it belongs to; until it
    /// belongs to one, it follows the person who captured it.** Concretely:
    ///
    /// 1. admin bypasses, as everywhere;
    /// 2. an event that names an `instance_page_id` is exactly as visible
    ///    as that instance ([`Self::may_read_instance`]) — a processed
    ///    event IS that instance's history, and `list_events(instance)`
    ///    would otherwise be a second, ungated read path onto a private
    ///    record. No new ACL model: the instance ACL already decides this;
    /// 3. an event that names no instance — an un-triaged inbox item, the
    ///    case with no record to inherit from — is visible only to the
    ///    subject that captured it, recorded by the server at capture time
    ///    in [`CAPTURED_BY_FIELD`]. That is the same structural `owner`
    ///    relation instances use, resolved from the event row rather than
    ///    from frontmatter, because an event has no frontmatter;
    /// 4. an event with NO recorded capturer (captured before this stamp
    ///    existed, or by an unauthenticated dev gateway) stays ungated —
    ///    the compat fallback [`Self::may_access_chat`] already takes for
    ///    an unresolvable owner. Fail-open is deliberate and confined to
    ///    rows that predate the stamp; every event captured through this
    ///    build carries one.
    ///
    /// 5. whatever limbs 2-4 decide, the subject that captured the event's
    ///    lineage ROOT may read a `user` event in it: a reply reaches the
    ///    person who asked. A run's `system` bookkeeping is not a reply.
    ///
    /// Limb 2 governs even when the caller captured the event: once an event
    /// is filed into someone's record it is that record's to disclose. It can
    /// only ever narrow a claim, never widen one — you cannot gain access to
    /// an event by assigning it somewhere, because you must be able to read
    /// it before you may assign it at all.
    pub async fn may_read_event(
        &self,
        caller: &AclCaller<'_>,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        self.may_read_event_in(&EventAclContext::default(), caller, event)
            .await
    }

    /// [`Self::may_read_event`] evaluated against a hoisted [`EventAclContext`].
    pub async fn may_read_event_in(
        &self,
        ctx: &EventAclContext,
        caller: &AclCaller<'_>,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        // A runner reads every event: it must see what it may claim (#828).
        if caller.is_admin || caller.may_keep_books() {
            return Ok(true);
        }
        // A private request remains the boundary for every output in its lineage,
        // including ordinary run/review labels filed against a public skill page.
        if let Some(root) = self.improvement_root_in(ctx, event).await? {
            return Ok(root.provenance["captured_by"].as_str() == Some(caller.subject));
        }
        if event.label_skill == "escurel-skill-improvement" {
            return Ok(event.provenance["captured_by"].as_str() == Some(caller.subject));
        }
        if event.label_skill == "escurel:skill-evaluation" {
            let Some(id) = event.root_event_id.as_deref() else {
                return Ok(false);
            };
            let Some(root) = self.lookup_event_in(ctx, id).await? else {
                return Ok(false);
            };
            return Ok(root.label_skill == "escurel-skill-improvement"
                && root.provenance["captured_by"].as_str() == Some(caller.subject));
        }
        // Evolve receipts are lineage-scoped, not page-targeted: the source
        // page can be deleted or change owner after the user action.
        // Let only the gateway-stamped capturer of the action read them.
        if event.kind == crate::EventKind::User
            && escurel_types::evolve_labels::is_control_label(&event.label_skill)
        {
            return Ok(event.provenance["captured_by"].as_str() == Some(caller.subject));
        }
        if event.is_private_evolve_event() {
            let Some(root_id) = event.root_event_id.as_deref() else {
                return Ok(false);
            };
            let Some(root) = self.lookup_event_in(ctx, root_id).await? else {
                return Ok(false);
            };
            let expected_root =
                escurel_types::evolve_labels::root_label_for_system(&event.label_skill);
            return Ok(root.kind == crate::EventKind::User
                && root.label_skill == expected_root
                && root.provenance["captured_by"].as_str() == Some(caller.subject));
        }
        // The `acl.read_events` grant: the label's skill opens every event under it to the listed
        // groups, objectless or filed (a service worker draining one request label).
        if self
            .may_read_event_by_grant_with(ctx.acl.as_ref(), caller, event)
            .await?
        {
            return Ok(true);
        }
        // Narrow rule for `escurel:run` system events: never fall back to
        // `event.provenance["captured_by"]`. Existing target pages use page ACL;
        // dangling targets fail closed; unfiled rows require a server-anchored
        // `run:<run_id>:started` record whose genuine `user` lineage root was
        // captured by this exact authenticated subject in this same workspace.
        if event.kind == crate::EventKind::System && event.label_skill == "escurel:run" {
            return match event.instance_page_id.as_deref() {
                None => self.may_read_own_run_event_in(ctx, caller, event).await,
                Some(page_id) => match self.lookup_page_acl_in(ctx, page_id).await? {
                    Some((skill, fm)) => {
                        self.may_read_instance_with(ctx.acl.as_ref(), caller, &skill, &fm)
                            .await
                    }
                    None => Ok(false),
                },
            };
        }
        // (2) Filed into an instance → that instance's ACL decides. A named
        // page that does not exist falls through rather than deciding on a
        // dangling pointer.
        let ordinary = if let Some(page_id) = event.instance_page_id.as_deref()
            && let Some((skill, fm)) = self.lookup_page_acl_in(ctx, page_id).await?
        {
            self.may_read_instance_with(ctx.acl.as_ref(), caller, &skill, &fm)
                .await?
        } else {
            // (3)/(4) Un-triaged → the capturing subject, or ungated when none
            // was recorded.
            match captured_by(&event.provenance) {
                Some(subject) => subject == caller.subject,
                None => true,
            }
        };
        if ordinary {
            return Ok(true);
        }
        // (5) A reply is addressed to whoever asked: the subject that captured a lineage's ROOT
        // reads every `user` event in that lineage, filed or not, whoever captured it. Only the
        // root's own capturer gains anything, and only within that one lineage. `system` events
        // (a run's bookkeeping) are not replies and keep their own rule.
        if event.kind != crate::EventKind::User {
            return Ok(false);
        }
        self.captured_the_root_of_in(ctx, caller, event).await
    }

    /// Narrow check for unfiled `escurel:run` system events: ignores
    /// `event.provenance["captured_by"]` and requires both a matching
    /// server-stored `run:<run_id>:started` anchor and a genuine `user`
    /// lineage root captured by `caller.subject` in this workspace/tenant.
    async fn may_read_own_run_event_in(
        &self,
        ctx: &EventAclContext,
        caller: &AclCaller<'_>,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        let Some(run_id) = event.run_id.as_deref().filter(|r| !r.is_empty()) else {
            return Ok(false);
        };
        let Some(root_id) = event.root_event_id.as_deref().filter(|r| !r.is_empty()) else {
            return Ok(false);
        };
        if root_id == event.event_id {
            return Ok(false);
        }
        let started_id = format!("run:{run_id}:started");
        let Some(started) = self.lookup_event_in(ctx, &started_id).await? else {
            return Ok(false);
        };
        if started.kind != crate::EventKind::System
            || started.label_skill != "escurel:run"
            || started.title != "run-started"
            || started.instance_page_id.is_some()
            || started.run_id.as_deref() != Some(run_id)
            || started.root_event_id.as_deref() != Some(root_id)
        {
            return Ok(false);
        }
        let Some(root) = self.lookup_event_in(ctx, root_id).await? else {
            return Ok(false);
        };
        let is_root = root
            .root_event_id
            .as_deref()
            .is_none_or(|r| r == root.event_id);
        Ok(is_root
            && root.kind == crate::EventKind::User
            && captured_by(&root.provenance) == Some(caller.subject))
    }

    /// Whether `caller` captured the root of the lineage `event` belongs to (`root_event_id`,
    /// set from `provenance.runner|review.root_event_id` at capture). A root names itself or no
    /// root; an event that is its own root is not a reply.
    async fn captured_the_root_of_in(
        &self,
        ctx: &EventAclContext,
        caller: &AclCaller<'_>,
        event: &crate::EventInfo,
    ) -> Result<bool, IndexerError> {
        let Some(root_id) = event
            .root_event_id
            .as_deref()
            .filter(|r| *r != event.event_id)
        else {
            return Ok(false);
        };
        let Some(root) = self.lookup_event_in(ctx, root_id).await? else {
            return Ok(false);
        };
        let is_root = root
            .root_event_id
            .as_deref()
            .is_none_or(|r| r == root.event_id);
        Ok(is_root && captured_by(&root.provenance) == Some(caller.subject))
    }

    /// The `acl.reply_into` grant: `caller` holds a group the `label`'s skill lists there, so a
    /// role-restricted caller may file a reply under this label into a root of another label.
    pub async fn may_reply_into_label(
        &self,
        caller: &AclCaller<'_>,
        label: &str,
    ) -> Result<bool, IndexerError> {
        let Some((Some(acl), _, _)) = self.skill_acl(label).await? else {
            return Ok(false);
        };
        let Some(granted) = acl.reply_into.as_ref() else {
            return Ok(false);
        };
        Ok(intersects(granted, &self.caller_groups(caller).await?))
    }

    /// A page-bound chat group, `page-chat:v1:<owner_sha256>:<page_id>`
    /// (`rest` is what follows the `page-chat:` prefix). Closed by default:
    /// every malformed or unknown shape is refused. The caller must be admin
    /// or own the hash of their subject; the page must exist and be an
    /// instance of a skill that declares `chat: {page_bound: true}`; and the
    /// caller must be allowed to read that page under the skill's ACL.
    async fn may_access_page_chat(
        &self,
        caller: &AclCaller<'_>,
        rest: &str,
    ) -> Result<bool, IndexerError> {
        let Some((owner_hash, page_id, skill)) = parse_page_chat(rest) else {
            return Ok(false);
        };
        if !caller.is_admin && owner_hash != subject_hash(caller.subject) {
            return Ok(false);
        }
        let Some(fm) = self.page_chat_target(page_id, skill).await? else {
            return Ok(false);
        };
        self.may_read_instance(caller, skill, &fm).await
    }

    /// Whether a **run** may post its reply into a page-bound chat group.
    ///
    /// A run token (`run_id` + `root_event_id` claims) never reaches a page
    /// chat through the owner or admin rule: its authority is borrowed, and an
    /// agent steered by injected text must not write into a person's other
    /// conversations. It may append exactly where it was asked to answer:
    ///
    /// * the run's root event exists, names `chat_group_id` in its
    ///   provenance, and was captured by a person acting as themselves
    ///   (server-stamped `captured_by`, no `captured_via` delegation) or
    ///   relayed by a chat bridge for them (`captured_via: bridge:<channel>`,
    ///   which only a gateway-restricted bridge token produces);
    /// * that person's subject hashes to the group's owner hash;
    /// * the caller is either the runner's per-run agent (`agent:<skill>`
    ///   subject) or — for a gateway-minted token, whose verified subject is
    ///   the person who minted it — that same person;
    /// * the page exists under a `chat: {page_bound: true}` skill and the
    ///   caller or the person may read it.
    ///
    /// The role restriction (`assistant` only) is the caller's job; this is
    /// the identity half. Every other shape is refused.
    pub async fn may_reply_in_page_chat(
        &self,
        caller: &AclCaller<'_>,
        chat_group_id: &str,
    ) -> Result<bool, IndexerError> {
        let (Some(_), Some(root)) = (caller.run_id, caller.root_event_id) else {
            return Ok(false);
        };
        let Some(rest) = chat_group_id.strip_prefix(PAGE_CHAT_PREFIX) else {
            return Ok(false);
        };
        let Some((owner_hash, page_id, skill)) = parse_page_chat(rest) else {
            return Ok(false);
        };
        let Some(event) = self.get_event(root).await? else {
            return Ok(false);
        };
        if event
            .provenance
            .get("chat_group_id")
            .and_then(Value::as_str)
            != Some(chat_group_id)
            || event.provenance.get(CAPTURED_VIA_FIELD).is_some_and(|via| {
                !via.as_str()
                    .is_some_and(escurel_types::bridge::is_bridge_via)
            })
        {
            return Ok(false);
        }
        let Some(person) = captured_by(&event.provenance) else {
            return Ok(false);
        };
        if subject_hash(person) != owner_hash {
            return Ok(false);
        }
        if !(caller.subject.starts_with("agent:") || caller.subject == person) {
            return Ok(false);
        }
        let Some(fm) = self.page_chat_target(page_id, skill).await? else {
            return Ok(false);
        };
        if self.may_read_instance(caller, skill, &fm).await? {
            return Ok(true);
        }
        let as_person = AclCaller {
            subject: person,
            ..AclCaller::default()
        };
        self.may_read_instance(&as_person, skill, &fm).await
    }

    /// The frontmatter of a page-chat's page when it exists and its skill
    /// declares `chat: {page_bound: true}`; `None` otherwise.
    async fn page_chat_target(
        &self,
        page_id: &str,
        skill: &str,
    ) -> Result<Option<Value>, IndexerError> {
        let page_bound = self
            .list_skills()
            .await?
            .into_iter()
            .any(|s| s.id == skill && s.chat_page_bound);
        if !page_bound {
            return Ok(None);
        }
        Ok(self
            .expand(page_id, None, None)
            .await?
            .map(|page| page.frontmatter))
    }

    /// The groups `skill`'s `acl:` block grants `create` / `update` to, in that order without
    /// repeats: what a NARROWED per-run token for the skill carries (P3-6, #828). Empty when the
    /// skill grants no write or does not exist — a token that can write nothing.
    pub async fn skill_write_groups(&self, skill: &str) -> Result<Vec<String>, IndexerError> {
        let acl = self.skill_acl(skill).await?.and_then(|(acl, _, _)| acl);
        Ok(write_groups(acl.as_ref()))
    }

    /// The `(acl, owner_field, instance_acl_disabled)` a skill declares, or `None` when no such
    /// skill page exists in the tenant index. `acl` is `None` when the
    /// skill declares neither an `acl:` block nor a legacy `visibility:`
    /// field (→ the decision falls through to the tenant default).
    async fn skill_acl(
        &self,
        skill: &str,
    ) -> Result<Option<(Option<AclPolicy>, Option<String>, bool)>, IndexerError> {
        self.acl_metrics
            .skill_acl_queries
            .fetch_add(1, Ordering::Relaxed);
        Ok(self
            .skill(skill)
            .await?
            .map(|s| (s.acl, s.owner_field, s.instance_acl_disabled)))
    }

    /// Whether `caller` may file an event INTO `target_page_id` (#363).
    ///
    /// `assign_event` is the operation that decides which record an event
    /// belongs to — the event's visibility follows the target from that
    /// moment on — so the target is gated by the instance WRITE ACL
    /// ([`Self::may_write_instance`]): assignment mutates what the record
    /// contains, and readability of a page is not permission to add to it.
    ///
    /// A target that does not exist returns `false`, indistinguishable
    /// from "you may not write it" — the same no-existence-oracle rule
    /// [`Self::may_read_event`] records for the event side.
    pub async fn may_assign_event_target(
        &self,
        caller: &AclCaller<'_>,
        target_page_id: &str,
    ) -> Result<bool, IndexerError> {
        if caller.agent_write_denied(target_page_id) {
            return Ok(false);
        }
        if caller.is_admin {
            return Ok(true);
        }
        match self.expand(target_page_id, None, None).await? {
            Some(expanded) => {
                self.may_write_instance(
                    caller,
                    &expanded.page.skill,
                    Some(&expanded.frontmatter),
                    &expanded.frontmatter,
                )
                .await
            }
            None => Ok(false),
        }
    }

    /// The `chat-channel` mappings (#830) that cover `conv` on `channel`: the
    /// non-archived instances whose frontmatter parses and names it. Read
    /// fresh on every mint, like an agent profile, so an admin's unmapping
    /// binds the next turn. More than one is the caller's to refuse.
    pub async fn chat_channel_mappings(
        &self,
        channel: &str,
        conv: &escurel_types::chat_channel::ConversationRef,
    ) -> Result<Vec<escurel_types::chat_channel::ChatChannelMapping>, IndexerError> {
        use escurel_types::chat_channel::{CHAT_CHANNEL_SKILL, ChatChannelMapping};
        Ok(self
            .list_instances(CHAT_CHANNEL_SKILL, None, None, None, None, None)
            .await?
            .into_iter()
            .filter(|i| i.frontmatter.get("archived").and_then(Value::as_bool) != Some(true))
            .filter_map(|i| ChatChannelMapping::from_frontmatter(&i.frontmatter).ok())
            .filter(|m| m.covers(channel, conv))
            .collect())
    }

    /// The agent profile `agent_id` names (#823), read from its own page, or
    /// `None` when there is no such agent — an id no page can carry, no page,
    /// a page that is not an `agent` instance, or an archived one. The gateway
    /// refuses every call of a token whose agent is `None` here.
    ///
    /// Read fresh on every call rather than cached: one indexed lookup, and an
    /// admin's edit narrowing an agent binds its very next call, so there is no
    /// invalidation to get wrong.
    pub async fn agent_profile(
        &self,
        agent_id: &str,
    ) -> Result<Option<escurel_types::agent_profile::AgentProfile>, IndexerError> {
        use escurel_types::agent_profile::{
            AgentProfile, agent_page_id, is_usable_agent_page, is_valid_agent_id,
        };
        if !is_valid_agent_id(agent_id) {
            return Ok(None);
        }
        let Some(page) = self.expand(&agent_page_id(agent_id), None, None).await? else {
            return Ok(None);
        };
        if !is_usable_agent_page(
            &page.page.skill,
            page.page.page_kind == PageKind::Instance,
            &page.frontmatter,
        ) {
            return Ok(None);
        }
        Ok(Some(AgentProfile::from_frontmatter(
            agent_id,
            &page.frontmatter,
        )))
    }

    /// The caller's effective non-structural group set: `public` (always,
    /// for an authenticated caller) plus the token groups, minus any
    /// reserved name. The structural `owner` group is added by the calling
    /// verb method (it resolves differently for read vs create vs
    /// overwrite); `admin` is handled by the up-front bypass. DuckDB
    /// membership joins in here in a later PR.
    pub(crate) async fn caller_groups(
        &self,
        caller: &AclCaller<'_>,
    ) -> Result<HashSet<String>, IndexerError> {
        self.acl_metrics
            .caller_groups_queries
            .fetch_add(1, Ordering::Relaxed);
        let mut groups = HashSet::new();
        groups.insert("public".to_owned());
        for g in caller.token_groups {
            if !RESERVED_GROUPS.contains(&g.as_str()) {
                groups.insert(g.clone());
            }
        }
        // DuckDB-canonical membership. Reserved names are stripped here too
        // so a stray `group_members` row can never grant a structural group
        // (CR §8.2). The lookup takes the conn lock itself; `caller_groups`
        // is never called while the lock is held, so there is no re-entrancy.
        for g in self.duckdb_groups(caller.subject).await? {
            if !RESERVED_GROUPS.contains(&g.as_str()) {
                groups.insert(g);
            }
        }
        Ok(groups)
    }

    /// The group list that authorises `verb`, resolved down `chain` in
    /// priority order — most specific block first — per the §4.5
    /// resolution order extended by #351: the INSTANCE's own `acl:` block
    /// → the skill's declared verb (incl. legacy mapping folded in by
    /// [`crate::read::SkillInfo`]) → tenant default → an empty list
    /// (fail-closed; admin still bypasses upstream).
    ///
    /// Resolution is **per verb**, exactly as it already is between skill
    /// and tenant default: an instance block that declares only `read:`
    /// narrows reads and leaves `update`/`create` falling through to the
    /// skill. That is what makes an absent block a no-op and keeps every
    /// pre-#351 page behaving identically.
    async fn resolve_policy(
        &self,
        chain: &[Option<AclPolicy>],
        verb: Verb,
    ) -> Result<Vec<String>, IndexerError> {
        let defaults = self.tenant_acl_defaults().await?;
        Ok(resolve_policy_with(chain, verb, &defaults))
    }

    /// The tenant-wide default policy — the `acl_defaults:` block on the
    /// `escurel` meta-skill page when present, else the shipped default
    /// (open read, admin-only writes) which reproduces today's behaviour.
    /// Read fresh on each decision (no caching) so a meta-skill edit takes
    /// effect immediately; a single indexed row lookup.
    pub(crate) async fn tenant_acl_defaults(&self) -> Result<AclPolicy, IndexerError> {
        self.acl_metrics
            .tenant_defaults_queries
            .fetch_add(1, Ordering::Relaxed);
        let conn = self.conn.lock().await;
        let fm_json: Option<String> = conn
            .query_row(
                "SELECT frontmatter::VARCHAR FROM pages WHERE page_id = ? LIMIT 1",
                duckdb::params![META_SKILL_PAGE_ID],
                |row| row.get::<_, String>(0),
            )
            .ok();
        drop(conn);
        if let Some(json) = fm_json {
            let fm: Value = serde_json::from_str(&json)?;
            if let Some(policy) = crate::read::parse_named_acl(&fm, "acl_defaults") {
                return Ok(policy);
            }
        }
        Ok(shipped_tenant_default())
    }

    /// Strict validation for the workflow-produced instance write shortcut (P1-1).
    /// Returns `Ok(true)` ONLY when `page_id` + `parsed` is a legitimate step output
    /// of an active workflow run requested by `caller.subject`, declared in the run's
    /// `wf_skill` `produces` targets, and does not overwrite a page owned by another
    /// principal.
    async fn may_write_workflow_produced(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        parsed: &escurel_md::Page<'_>,
    ) -> Result<bool, IndexerError> {
        const WORKFLOW_RUN_SKILL: &str = "workflow-run";

        let Some((path_skill, stem)) = crate::backend::rows::split_instance_page_id(page_id) else {
            return Ok(false);
        };
        if !escurel_types::is_safe_skill_id(path_skill)
            || path_skill == WORKFLOW_RUN_SKILL
            || crate::system_skills::is_admin_only_skill(path_skill)
        {
            return Ok(false);
        }
        let declared_skill = parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(YamlValue::as_str);
        if declared_skill != Some(path_skill) {
            return Ok(false);
        }
        if caller
            .agent_skill
            .is_some_and(|scope| !scope.split(',').any(|allowed| allowed == path_skill))
        {
            return Ok(false);
        }

        let candidates = workflow_produced_candidates(stem);
        if candidates.is_empty() {
            return Ok(false);
        }

        let mut matched_active_plan = false;
        for (run_slug, phase) in candidates {
            let run_board = format!("markdown/instances/{WORKFLOW_RUN_SKILL}/{run_slug}.md");
            let Some(board) = self.expand(&run_board, None, None).await? else {
                continue;
            };
            if board.page.page_kind != PageKind::Instance || board.page.skill != WORKFLOW_RUN_SKILL
            {
                continue;
            }
            if board
                .frontmatter
                .get("requested_by")
                .and_then(Value::as_str)
                != Some(caller.subject)
            {
                continue;
            }
            if !self
                .is_workflow_run_board_active(&run_board, &board.frontmatter)
                .await?
            {
                continue;
            }
            let Some(wf_skill) = board
                .frontmatter
                .get("wf_skill")
                .and_then(Value::as_str)
                .filter(|s| escurel_types::is_safe_skill_id(s))
            else {
                continue;
            };
            let Some(plan_page_id) = self
                .skill_page_ids(wf_skill)
                .await?
                .into_iter()
                .find(|p| escurel_types::defines_skill(p))
            else {
                continue;
            };
            let Some(plan) = self.expand(&plan_page_id, None, None).await? else {
                continue;
            };
            if plan.page.page_kind != PageKind::Skill
                || plan
                    .frontmatter
                    .get("backend")
                    .and_then(|b| b.get("kind"))
                    .and_then(Value::as_str)
                    != Some("workflow")
            {
                continue;
            }
            if plan.frontmatter.get("run_skill").and_then(Value::as_str) == Some(path_skill) {
                continue;
            }
            if workflow_plan_produces(&plan.frontmatter, &plan.body, phase, path_skill) {
                matched_active_plan = true;
                break;
            }
        }
        if !matched_active_plan {
            return Ok(false);
        }

        let owner_field = self
            .skill_acl(path_skill)
            .await?
            .and_then(|(_, owner_field, _)| owner_field);
        if let Some(existing) = self.expand(page_id, None, None).await? {
            if existing.page.page_kind != PageKind::Instance || existing.page.skill != path_skill {
                return Ok(false);
            }
            let existing_owner = self
                .resolve_owner_subject(owner_field.as_deref(), &existing.frontmatter)
                .await?;
            let owned_by_caller = match existing_owner.as_deref() {
                Some(owner) => owner == caller.subject,
                None if owner_field.is_some() => false,
                None => existing.last_written_by.as_deref() == Some(caller.subject),
            };
            if !owned_by_caller {
                return Ok(false);
            }
        }
        if owner_field.is_some() {
            let incoming_fm: Value = serde_json::from_str(&crate::indexer::mapping_to_json(
                &parsed.frontmatter.fields,
            )?)?;
            if let Some(incoming_owner) = self
                .resolve_owner_subject(owner_field.as_deref(), &incoming_fm)
                .await?
                && incoming_owner != caller.subject
            {
                return Ok(false);
            }
        }

        Ok(true)
    }

    /// Whether a `workflow-run` board is currently active (eligible to accept
    /// step outputs). Rejects archived boards, boards with a terminal/non-active
    /// frontmatter `run_status`/`status` (e.g. `stopped`, `succeeded`, `failed`,
    /// `cancelled`), and boards whose latest `escurel:run-status` event reports
    /// a non-active status.
    async fn is_workflow_run_board_active(
        &self,
        run_board: &str,
        fm: &Value,
    ) -> Result<bool, IndexerError> {
        if fm.get("archived").and_then(Value::as_bool) == Some(true) {
            return Ok(false);
        }
        if let Some(status) = fm
            .get("run_status")
            .or_else(|| fm.get("status"))
            .and_then(Value::as_str)
            && !is_active_workflow_status(status)
        {
            return Ok(false);
        }
        if let Some(ev) = self
            .latest_labeled_event(run_board, escurel_types::OPERATION_STATUS_LABEL)
            .await?
            && let Some(status) = ev.provenance.get("run_status").and_then(Value::as_str)
            && !is_active_workflow_status(status)
        {
            return Ok(false);
        }
        Ok(true)
    }

    /// Resolve an instance's owning principal (`sub`) from its frontmatter
    /// and the skill's `owner_field`. A direct field value is the owner; a
    /// `[[skill::id]]` wikilink is resolved to the linked instance's
    /// `credential`. `None` when the field is absent or unresolvable.
    async fn resolve_owner_subject(
        &self,
        owner_field: Option<&str>,
        fm: &Value,
    ) -> Result<Option<String>, IndexerError> {
        let Some(field) = owner_field else {
            return Ok(None);
        };
        let Some(raw) = fm.get(field).and_then(Value::as_str) else {
            return Ok(None);
        };

        // Wikilink indirection: the owner is the linked instance's
        // `credential` (e.g. event_profile.member → community_member).
        if let Some(wl) = crate::read::first_wikilink_target(raw) {
            let resolved = self.resolve(&wl, None).await?;
            let Some(page) = resolved.page else {
                return Ok(None);
            };
            let owner = self.expand(&page.page_id, None, None).await?.and_then(|e| {
                e.frontmatter
                    .get(OWNER_CREDENTIAL_FIELD)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            });
            return Ok(owner);
        }

        // Direct value (e.g. community_member.credential) is the owner sub.
        Ok(Some(raw.to_owned()))
    }
    /// Snapshot of ACL-related DuckDB lookup counters since construction or the
    /// last [`Self::reset_acl_query_metrics`] call.
    #[must_use]
    pub fn acl_query_metrics(&self) -> AclQuerySnapshot {
        self.acl_metrics.snapshot()
    }

    /// Zero all ACL-related lookup counters (used by perf/N+1 regression tests).
    pub fn reset_acl_query_metrics(&self) {
        self.acl_metrics.reset();
    }
}

/// Atomic counters tracking DuckDB lookups performed on ACL read/filter paths.
#[derive(Default)]
pub(crate) struct AclQueryMetrics {
    pub(crate) acl_context_builds: AtomicU64,
    pub(crate) tenant_defaults_queries: AtomicU64,
    pub(crate) caller_groups_queries: AtomicU64,
    pub(crate) skill_acl_queries: AtomicU64,
    pub(crate) event_lookup_queries: AtomicU64,
    pub(crate) page_acl_queries: AtomicU64,
}

impl AclQueryMetrics {
    fn snapshot(&self) -> AclQuerySnapshot {
        AclQuerySnapshot {
            acl_context_builds: self.acl_context_builds.load(Ordering::Relaxed),
            tenant_defaults_queries: self.tenant_defaults_queries.load(Ordering::Relaxed),
            caller_groups_queries: self.caller_groups_queries.load(Ordering::Relaxed),
            skill_acl_queries: self.skill_acl_queries.load(Ordering::Relaxed),
            event_lookup_queries: self.event_lookup_queries.load(Ordering::Relaxed),
            page_acl_queries: self.page_acl_queries.load(Ordering::Relaxed),
        }
    }

    fn reset(&self) {
        self.acl_context_builds.store(0, Ordering::Relaxed);
        self.tenant_defaults_queries.store(0, Ordering::Relaxed);
        self.caller_groups_queries.store(0, Ordering::Relaxed);
        self.skill_acl_queries.store(0, Ordering::Relaxed);
        self.event_lookup_queries.store(0, Ordering::Relaxed);
        self.page_acl_queries.store(0, Ordering::Relaxed);
    }
}

/// Point-in-time snapshot of ACL DuckDB lookup counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AclQuerySnapshot {
    pub acl_context_builds: u64,
    pub tenant_defaults_queries: u64,
    pub caller_groups_queries: u64,
    pub skill_acl_queries: u64,
    pub event_lookup_queries: u64,
    pub page_acl_queries: u64,
}

type OwnerMemo = tokio::sync::Mutex<HashMap<String, Option<String>>>;

/// A per-request ACL snapshot for one caller; see [`Indexer::acl_context`].
/// Empty for an administrator (every decision short-circuits).
#[derive(Default)]
pub struct AclContext {
    skills: HashMap<String, (Option<AclPolicy>, Option<String>, bool)>,
    defaults: AclPolicy,
    groups: HashSet<String>,
    owners: OwnerMemo,
    all_skills_loaded: bool,
}

/// A per-batch ACL snapshot for evaluating [`Indexer::requires_private_event_acl_in`]
/// and [`Indexer::may_read_event_in`] over a slice of events in O(1) DuckDB queries.
#[derive(Default)]
pub struct EventAclContext {
    acl: Option<AclContext>,
    events: HashMap<String, crate::EventInfo>,
    prefetched_event_ids: HashSet<String>,
    pages: HashMap<String, (String, Value)>,
    prefetched_page_ids: HashSet<String>,
}

impl EventAclContext {
    /// Wrap an already-prefetched map of events (e.g. from batched draft
    /// improvement-request resolution) so [`Indexer::may_read_event_in`]
    /// reuses them with zero extra event lookups.
    #[must_use]
    pub fn from_prefetched_events(
        events: HashMap<String, crate::EventInfo>,
        prefetched_event_ids: HashSet<String>,
    ) -> Self {
        Self {
            acl: None,
            events,
            prefetched_event_ids,
            pages: HashMap::new(),
            prefetched_page_ids: HashSet::new(),
        }
    }

    /// Borrow the prefetched events map.
    #[must_use]
    pub fn prefetched_events(&self) -> &HashMap<String, crate::EventInfo> {
        &self.events
    }
}

/// The `acl:` block an INSTANCE declares in its own frontmatter (#351),
/// or `None` when it declares none — which is every page authored before
/// this existed, and the reason the change is a no-op for them.
///
/// Group ACL v1 put the block on the *skill*, so a group grant covered
/// every instance of that skill and only `owner` was instance-grained.
/// An instance-level block is what lets two records of one shared type be
/// readable by two different teams — the consultancy/account shape, where
/// the unit of access is the engagement and not the author. The frontmatter
/// already round-tripped this key; it was simply never consulted.
fn instance_acl(fm: &Value) -> Option<AclPolicy> {
    crate::read::parse_named_acl(fm, "acl")
}

/// Pure allow-list union check: does the caller's effective group set
/// intersect the verb's authorised group list? Empty intersection →
/// deny (fail-closed). No deny rules in v1.
fn intersects(policy: &[String], effective: &HashSet<String>) -> bool {
    policy.iter().any(|g| effective.contains(g))
}

/// Candidate `(run_slug, phase)` pairs for a workflow step's produced-instance
/// filename stem `<run_slug>-<phase>-<hash12>` (`hash12` = 12 ASCII hex chars).
///
/// Iterates right-to-left over `-` boundaries in `<run_slug>-<phase>` (capped
/// at 6 splits) so both single-segment YAML phases (`scope`) and hyphenated
/// phases such as prose-dialect `step-1` resolve to their exact run board while
/// keeping lookups bounded.
fn workflow_produced_candidates(stem: &str) -> Vec<(&str, &str)> {
    const MAX_SPLITS: usize = 6;
    let Some((prefix, hash12)) = stem.rsplit_once('-') else {
        return Vec::new();
    };
    if hash12.len() != 12 || !hash12.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (idx, _) in prefix.rmatch_indices('-').take(MAX_SPLITS) {
        let run_slug = &prefix[..idx];
        let phase = &prefix[idx + 1..];
        if !run_slug.is_empty()
            && !phase.is_empty()
            && run_slug != "."
            && run_slug != ".."
            && !run_slug.contains(['/', '\\'])
        {
            out.push((run_slug, phase));
        }
    }
    out
}

/// Whether `raw` names an active (non-terminal) workflow-run status.
fn is_active_workflow_status(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "pending" | "running" | "awaiting_human"
    )
}

/// Whether a `kind: workflow` skill page explicitly declares a `WriteMode::New`
/// phase with id `phase` whose `produces` target equals `target_skill`.
/// Supports both YAML `phases:` frontmatter and the numbered-prose workflow
/// dialect (`step-1`, `step-2`, ... with `[[skill::<id>]]`).
fn workflow_plan_produces(
    plan_fm: &Value,
    plan_body: &str,
    phase: &str,
    target_skill: &str,
) -> bool {
    if let Some(phases) = plan_fm.get("phases").and_then(Value::as_array) {
        return phases.iter().any(|p| {
            p.get("id").and_then(Value::as_str) == Some(phase)
                && p.get("produces").and_then(Value::as_str) == Some(target_skill)
                && p.get("writes").and_then(Value::as_str) != Some("existing")
        });
    }
    let mut step_num = 0usize;
    for line in plan_body.lines() {
        let t = line.trim_start();
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || t.as_bytes().get(digits) != Some(&b'.') {
            continue;
        }
        let rest = t[digits + 1..].trim_start();
        if rest.is_empty() {
            continue;
        }
        let lower = rest.to_ascii_lowercase();
        if lower.contains("human-in-the-loop")
            || lower.contains("a human approves")
            || lower.contains("a human reviews")
        {
            return false;
        }
        let Some(start) = rest.find("[[skill::") else {
            return false;
        };
        let after = &rest[start + "[[skill::".len()..];
        let Some(end) = after.find("]]") else {
            return false;
        };
        let skill_id = after[..end].trim();
        if skill_id.is_empty() {
            return false;
        }
        step_num += 1;
        if format!("step-{step_num}") == phase && skill_id == target_skill {
            return true;
        }
    }
    false
}

/// Whether split frontmatter declares `kind: skill`.
fn declares_skill(fields: &escurel_md::YamlMapping) -> bool {
    fields.get("kind").and_then(YamlValue::as_str) == Some("skill")
}
