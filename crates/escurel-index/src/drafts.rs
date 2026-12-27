//! Held writes — a finished change that has not landed, waiting for a human.
//!
//! A skill page may declare `autonomy: review`, and `list_skills` publishes
//! that declaration, but until now nothing could act on it: an agent could
//! write or not write, and there was nowhere to put a change that is complete
//! and not yet wanted. Consumers filled the gap privately — heron modelled a
//! pending change as an ordinary instance of its own `proposal` skill — which
//! put a consumer-shaped object in the knowledge base and made "what is
//! waiting for me?" a question only that consumer could answer.
//!
//! **A draft is not a page.** It is never returned by `expand`, `search`,
//! `list_instances` or `neighbours`, so an unapproved change cannot be
//! mistaken for knowledge by a reader, by an agent gathering context, or by
//! the runner's cascade. Storing it outside `pages` makes that true by
//! construction instead of by an exclusion rule in every read path — the kind
//! of rule that is eventually forgotten in one of them.
//!
//! **Immutable after creation.** A revised draft is a new row. A human
//! approves specific bytes, and bytes that can change under an approval turn
//! the gate into decoration; [`DraftInfo::content_sha256`] is what promotion
//! compares against.
//!
//! Backed by the same three-variant storage the events surface uses, for the
//! same reason: a deployment whose replicas share one catalog must not keep a
//! draft in a file only one of them can see. `heron-escurel` runs with no
//! persistent local volume at all, so a `Local`-only draft would be lost on
//! every rollout — and a review queue that empties itself on deploy is worse
//! than no review queue, because nobody notices.

use crate::indexer::{Indexer, IndexerError};
use ulid::Ulid;

/// Table name for the shared attached-Postgres drafts table. Lives here —
/// `drafts.rs` owns the drafts concept — and `snapshot::drafts_pg` imports it
/// back for the `CREATE TABLE` DDL so the name is defined exactly once.
/// Mirrors [`crate::events::EVENTS_PG_TABLE_NAME`].
pub const DRAFTS_PG_TABLE_NAME: &str = "escurel_drafts";

/// Which physical table the drafts methods read and write. Mirrors
/// [`crate::events::EventsBackend`] exactly; see that type for why the
/// attached variants carry an explicit `tenant` column and the local one
/// does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftsBackend {
    /// The local per-tenant `drafts` table.
    Local,
    /// A read-write table in the lake.
    AttachedLake {
        /// The DuckDB `ATTACH` alias.
        alias: String,
    },
    /// An attached, read-write Postgres table shared by every replica.
    AttachedPostgres {
        /// The DuckDB `ATTACH` alias.
        alias: String,
    },
}

/// [`DraftInfo::origin`] of a draft a member (a person or an agent) filed.
pub const ORIGIN_MEMBER: &str = "member";
/// [`DraftInfo::origin`] of a store proposal: a direct edit found in the
/// remote store a mirrored page is kept in.
pub const ORIGIN_STORE: &str = "store";

/// A held write, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftInfo {
    /// Server-generated ULID.
    pub draft_id: String,
    /// The page this write is for. It need not exist yet — a draft that
    /// creates a page is the ordinary case for a capture being filed.
    pub target_page_id: String,
    /// The whole proposed markdown, frontmatter first.
    pub content: String,
    /// Hex sha256 of [`Self::content`] — the byte binding an approval is
    /// made against.
    pub content_sha256: String,
    /// The target's `content_sha256` when this was drafted; `None` when it
    /// was drafted as a create. Carried into the page CAS on promotion so a
    /// target that moved underneath conflicts instead of being clobbered.
    pub base_sha256: Option<String>,
    /// The subject that drafted it — an agent, normally.
    pub author: String,
    /// The inbox event this answers, when it answers one.
    pub event_id: Option<String>,
    /// `open` | `promoted` | `discarded`.
    pub status: String,
    /// Why it was discarded, when it was.
    pub reason: String,
    /// The subject that promoted or discarded it.
    pub decided_by: String,
    /// RFC 3339.
    pub created_at: String,
    /// The run that proposed this, when it proposed more than one page
    /// (#509 §1). `None` is an ungrouped draft — today's draft exactly.
    pub changeset_id: Option<String>,
    /// The target's CRDT version when this was drafted (#509 §2), so
    /// promotion can three-way-merge a head that moved instead of refusing on
    /// the byte CAS. `None` where there is no CRDT backend to merge against,
    /// which is meaningful rather than missing.
    pub base_version: Option<String>,
    /// The run that proposed this, from the caller's per-run token
    /// (workbench backend P1); `None` for a draft no run proposed.
    pub run_id: Option<String>,
    /// That run's lineage root event; `None` with `run_id`.
    pub root_event_id: Option<String>,
    /// Who the machine author acted for (the token's `act.sub`), stamped from the verified token; `None` for a
    /// draft no machine filed. Separation of duties treats it as an author.
    pub minted_by: Option<String>,
    /// The person who asked for the run an agent author worked in, resolved by the gateway when the draft was
    /// filed; `None` outside a run. Separation of duties treats them as an author.
    pub requested_by: Option<String>,
    /// [`ORIGIN_MEMBER`] or [`ORIGIN_STORE`]. At most one draft per origin and
    /// page is open, so a member's draft does not prevent a store proposal.
    pub origin: String,
    /// A store proposal's editors: the remote store's account ids of every
    /// version from the accepted to the observed one, and the verified
    /// identities of a member who filed it. Set by the gateway only; empty on
    /// a member draft.
    pub editors: Vec<String>,
    /// Every one of those versions was read with an author.
    pub editors_complete: bool,
    /// Every member who filed this store proposal under their own name
    /// (needed when its editors are not complete), in order; it only grows.
    /// Separation of duties treats each as an author.
    pub filed_by: Vec<String>,
    /// People separation of duties treats as authors of a store proposal
    /// although they did not edit the file and did not file this proposal:
    /// the people of a refused draft whose write landed late, and whoever
    /// filed a proposal this one replaced. Set by the gateway only.
    pub authors: Vec<String>,
    /// What decoding the observed version did that a reviewer should know
    /// (a changed or damaged field block replaced by the accepted fields, a
    /// file deleted in the store). Set by the gateway on a store proposal
    /// only; empty on a member draft.
    pub notices: Vec<String>,
}

impl DraftInfo {
    /// A store proposal (a direct edit in the remote store), not a member's draft.
    #[must_use]
    pub fn is_store_proposal(&self) -> bool {
        self.origin == ORIGIN_STORE
    }

    /// A store proposal for a NEW object: a file found in the remote store
    /// that no page here corresponds to (`base_sha256` is the create
    /// sentinel `""`). Who may see and decide it is judged from its kind.
    #[must_use]
    pub fn is_new_object_proposal(&self) -> bool {
        self.is_store_proposal() && self.base_sha256.as_deref() == Some("")
    }
}

/// A changeset as a queue row (#509 §1): the held writes of one run, counted
/// and summarised rather than listed. See [`Indexer::list_changesets`] for why
/// `status` is derived rather than stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangesetInfo {
    pub changeset_id: String,
    /// How many drafts are in it.
    pub drafts: usize,
    /// `open` | `promoted` | `discarded` | `mixed`.
    pub status: String,
    /// The subject that proposed it.
    pub author: String,
    /// RFC 3339, the oldest member's creation time.
    pub created_at: String,
    /// The run that proposed it (every member carries the same one).
    pub run_id: Option<String>,
    /// That run's lineage root event.
    pub root_event_id: Option<String>,
}

/// Input to [`Indexer::create_draft`].
#[derive(Debug, Clone, Default)]
pub struct NewDraft {
    /// The page this write is for.
    pub target_page_id: String,
    /// The whole proposed markdown.
    pub content: String,
    /// The target's hash at drafting time; `None` for a create.
    pub base_sha256: Option<String>,
    /// The drafting subject.
    pub author: String,
    /// The inbox event this answers, if any.
    pub event_id: Option<String>,
    /// The changeset this draft belongs to, when it is one of several from
    /// one run. `None` keeps it ungrouped, which is today's behaviour.
    pub changeset_id: Option<String>,
    /// The target's CRDT version at drafting time (#509 §2). `None` when the
    /// deployment has no CRDT backend.
    pub base_version: Option<String>,
    /// The run that proposes this, from the caller's token; server-set.
    pub run_id: Option<String>,
    /// That run's lineage root event; server-set.
    pub root_event_id: Option<String>,
    /// Who the machine author acted for (the token's `act.sub`); server-set.
    pub minted_by: Option<String>,
    /// The person who asked for the agent author's run; server-set.
    pub requested_by: Option<String>,
    /// `None` (a member's draft) or [`ORIGIN_STORE`]; server-set.
    pub origin: Option<String>,
    /// A store proposal's editors; server-set.
    pub editors: Vec<String>,
    /// Whether every editor is known; server-set.
    pub editors_complete: bool,
    /// Members who filed it (carried from a replaced proposal only when the
    /// bytes did not change); server-set.
    pub filed_by: Vec<String>,
    /// Further authors for separation of duties; server-set.
    pub authors: Vec<String>,
    /// A store proposal's notices for the reviewer; server-set.
    pub notices: Vec<String>,
}

/// Hex sha256 of a draft's bytes. Free function so the server can compute the
/// same value when checking a promotion's `draft_sha256` without holding an
/// `Indexer`.
#[must_use]
pub fn content_hash(content: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(content.as_bytes());
    format!("{:x}", h.finalize())
}

/// Whether a draft's target has moved since the draft was taken: the stored
/// page (`head_sha256`, `None` when it does not exist) is not the one the
/// draft names as its base.
///
/// The empty base `""` is the create sentinel and names "no page": it has
/// not moved while the page is absent, and has once the page exists. A draft
/// with no base at all (`None`) expects no page in the same way.
#[must_use]
pub fn base_moved(head_sha256: Option<&str>, base_sha256: Option<&str>) -> bool {
    head_sha256 != base_sha256.filter(|b| !b.is_empty())
}

fn row_to_draft(row: &duckdb::Row<'_>) -> duckdb::Result<DraftInfo> {
    Ok(DraftInfo {
        draft_id: row.get(0)?,
        target_page_id: row.get(1)?,
        content: row.get(2)?,
        content_sha256: row.get(3)?,
        base_sha256: row.get(4)?,
        author: row.get(5)?,
        event_id: row.get(6)?,
        status: row.get(7)?,
        reason: row.get(8)?,
        decided_by: row.get(9)?,
        created_at: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
        changeset_id: row.get(11)?,
        base_version: row.get(12)?,
        run_id: row.get(13)?,
        root_event_id: row.get(14)?,
        minted_by: row.get(15)?,
        requested_by: row.get(16)?,
        origin: row
            .get::<_, Option<String>>(17)?
            .unwrap_or_else(|| ORIGIN_MEMBER.to_owned()),
        editors: id_list_column(18, row.get(18)?)?,
        editors_complete: row.get::<_, Option<bool>>(19)?.unwrap_or(false),
        filed_by: filed_by_column(20, row.get(20)?)?,
        authors: id_list_column(21, row.get(21)?)?,
        notices: id_list_column(22, row.get(22)?)?,
    })
}

/// A JSON list column (`editors`, `authors`): `NULL` is empty; anything that
/// is not a JSON array of strings is a read error, never an empty list (an
/// empty `editors` list would let every reviewer through).
fn id_list_column(column: usize, raw: Option<String>) -> duckdb::Result<Vec<String>> {
    match raw {
        None => Ok(Vec::new()),
        Some(raw) => parse_id_list(&raw).ok_or_else(|| {
            duckdb::Error::FromSqlConversionFailure(
                column,
                duckdb::types::Type::Text,
                format!("not a JSON list of ids: {raw:?}").into(),
            )
        }),
    }
}

/// `filed_by`: a JSON list; a plain value (written before it became a list)
/// is a list of one.
fn filed_by_column(column: usize, raw: Option<String>) -> duckdb::Result<Vec<String>> {
    match raw {
        Some(raw) if !raw.trim_start().starts_with('[') => Ok(if raw.trim().is_empty() {
            Vec::new()
        } else {
            vec![raw]
        }),
        other => id_list_column(column, other),
    }
}

/// A JSON array of strings, or `None`.
#[must_use]
pub fn parse_id_list(raw: &str) -> Option<Vec<String>> {
    serde_json::from_str(raw).ok()
}

/// The editors list as stored: a JSON array, `NULL` for a member's draft.
fn editors_column(origin: Option<&str>, editors: &[String]) -> Option<String> {
    origin.map(|_| serde_json::to_string(editors).unwrap_or_else(|_| "[]".to_owned()))
}

fn select_cols(table: &str) -> String {
    format!(
        "SELECT draft_id, target_page_id, content, content_sha256, base_sha256, \
         author, event_id, status, reason, decided_by, \
         strftime(timezone('UTC', CAST(created_at AS TIMESTAMPTZ)), '%Y-%m-%dT%H:%M:%SZ'), changeset_id, base_version, \
         run_id, root_event_id, minted_by, requested_by, \
         origin, editors, editors_complete, filed_by, authors, notices \
         FROM {table}"
    )
}

impl Indexer {
    /// True when drafts live in a table every replica can reach — the gate a
    /// reader replica checks before serving the draft tools. Mirrors
    /// [`Indexer::has_shared_events`], including its lesson: match BOTH
    /// shared variants, or a DuckLake deployment wrongly rejects its own
    /// draft surface.
    #[must_use]
    pub fn has_shared_drafts(&self) -> bool {
        matches!(
            self.drafts_backend(),
            DraftsBackend::AttachedPostgres { .. } | DraftsBackend::AttachedLake { .. }
        )
    }

    fn drafts_table(&self) -> String {
        match self.drafts_backend() {
            DraftsBackend::Local => "drafts".to_owned(),
            DraftsBackend::AttachedPostgres { alias } | DraftsBackend::AttachedLake { alias } => {
                format!("{alias}.{DRAFTS_PG_TABLE_NAME}")
            }
        }
    }

    /// `Some(tenant)` when rows must be scoped by an explicit `tenant`
    /// column. Mirrors [`Indexer::events_tenant_scope`].
    fn drafts_tenant_scope(&self) -> Option<&str> {
        match self.drafts_backend() {
            DraftsBackend::Local => None,
            DraftsBackend::AttachedPostgres { .. } | DraftsBackend::AttachedLake { .. } => {
                Some(self.tenant())
            }
        }
    }

    /// Hold a proposed write. Returns it as stored, with its id and hash.
    ///
    /// Writes nothing to `pages`: the target is untouched until
    /// [`Indexer::promote_draft`]. The caller is responsible for having
    /// checked that this author may write the target — see the server's
    /// `create_draft`, which runs the same `may_write_instance` a direct
    /// write would, so a draft cannot be used to stage a write the author
    /// could never make.
    ///
    /// # Errors
    /// When the insert fails.
    pub async fn create_draft(&self, draft: NewDraft) -> Result<DraftInfo, IndexerError> {
        let draft_id = Ulid::new().to_string();
        let hash = content_hash(&draft.content);
        let editors = editors_column(draft.origin.as_deref(), &draft.editors);
        let editors_complete = draft.origin.as_ref().map(|_| draft.editors_complete);
        let filed_by = editors_column(draft.origin.as_deref(), &draft.filed_by);
        let authors = editors_column(draft.origin.as_deref(), &draft.authors);
        let notices = editors_column(draft.origin.as_deref(), &draft.notices);
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let conn = self.conn.lock().await;

        if let Some(t) = &tenant {
            conn.execute(
                &format!(
                    "INSERT INTO {table} \
                     (tenant, draft_id, target_page_id, content, content_sha256, base_sha256, \
                      author, event_id, changeset_id, base_version, run_id, root_event_id, minted_by, requested_by, \
                      origin, editors, editors_complete, filed_by, authors, notices, \
                      status, reason, decided_by, created_at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'open', '', '', CURRENT_TIMESTAMP)"
                ),
                duckdb::params![
                    t,
                    &draft_id,
                    &draft.target_page_id,
                    &draft.content,
                    &hash,
                    &draft.base_sha256,
                    &draft.author,
                    &draft.event_id,
                    &draft.changeset_id,
                    &draft.base_version,
                    &draft.run_id,
                    &draft.root_event_id,
                    &draft.minted_by,
                    &draft.requested_by,
                    &draft.origin,
                    &editors,
                    &editors_complete,
                    &filed_by,
                    &authors,
                    &notices,
                ],
            )?;
        } else {
            conn.execute(
                &format!(
                    "INSERT INTO {table} \
                     (draft_id, target_page_id, content, content_sha256, base_sha256, \
                      author, event_id, changeset_id, base_version, run_id, root_event_id, minted_by, requested_by, \
                      origin, editors, editors_complete, filed_by, authors, notices, \
                      status, reason, decided_by, created_at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'open', '', '', CURRENT_TIMESTAMP)"
                ),
                duckdb::params![
                    &draft_id,
                    &draft.target_page_id,
                    &draft.content,
                    &hash,
                    &draft.base_sha256,
                    &draft.author,
                    &draft.event_id,
                    &draft.changeset_id,
                    &draft.base_version,
                    &draft.run_id,
                    &draft.root_event_id,
                    &draft.minted_by,
                    &draft.requested_by,
                    &draft.origin,
                    &editors,
                    &editors_complete,
                    &filed_by,
                    &authors,
                    &notices,
                ],
            )?;
        }
        drop(conn);
        // A draft is a change a subscriber must be able to see (#474).
        //
        // escurel has two notions of "something happened": a bus event, and an
        // INDEX mutation — and a draft is a row, not a page, so it was neither.
        // Consumers therefore never woke for one. That mattered the moment
        // drafts became the main producer: `escurel-runner` drafts every
        // sorted-in capture, and heron's review feed subscribes to exactly
        // these two signals, so the queue grew in silence and the consultant's
        // screen read "nothing waiting" — indistinguishable from a runner that
        // never ran.
        //
        // The epoch is the right lever precisely because a wake is a SIGNAL,
        // not data: every subscriber re-reads its own scoped query and decides
        // for itself whether anything it cares about moved. The cost of a
        // spurious wake is one read; the cost of a missing one is a queue
        // nobody is told about.
        self.bump_mutation_epoch();

        self.get_draft(&draft_id)
            .await?
            // Not a `NotFound` — the row was just inserted, so its absence
            // is a storage fault, not a missing draft. Reported as one.
            .ok_or_else(|| {
                IndexerError::InvalidCursor(format!("draft {draft_id} vanished after insert"))
            })
    }

    /// One draft by id, whatever its status.
    ///
    /// # Errors
    /// When the query fails.
    pub async fn get_draft(&self, draft_id: &str) -> Result<Option<DraftInfo>, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let conn = self.conn.lock().await;
        let (sql, params): (String, Vec<String>) = match &tenant {
            Some(t) => (
                format!("{} WHERE tenant = ? AND draft_id = ?", select_cols(&table)),
                vec![t.clone(), draft_id.to_owned()],
            ),
            None => (
                format!("{} WHERE draft_id = ?", select_cols(&table)),
                vec![draft_id.to_owned()],
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query_map(duckdb::params_from_iter(params.iter()), row_to_draft)?;
        rows.next().transpose().map_err(Into::into)
    }

    /// The OPEN draft against `target_page_id`, if there is one.
    ///
    /// Exists so a second draft against a page that already has one can be
    /// refused at draft time rather than discovered at review time: promoting
    /// either of two open drafts moves the page, which makes the other's
    /// `base_sha256` stale for ever. See `tool_create_draft`.
    ///
    /// Deliberately unfiltered by reader, like [`Self::list_drafts`]: the
    /// question is "does this page already have one?", which is a fact about
    /// the page and not about who is asking. The caller has already been
    /// admitted to WRITE this page by the time it asks.
    ///
    /// # Errors
    /// When the query fails.
    pub async fn open_draft_for_page(
        &self,
        target_page_id: &str,
    ) -> Result<Option<DraftInfo>, IndexerError> {
        self.open_draft_for_page_of(target_page_id, ORIGIN_MEMBER)
            .await
    }

    /// Every OPEN draft of `origin` ([`ORIGIN_MEMBER`] or [`ORIGIN_STORE`])
    /// against `target_page_id`, newest first: normally at most one per
    /// origin and page.
    ///
    /// # Errors
    /// When the query fails.
    pub async fn open_drafts_for_page_of(
        &self,
        target_page_id: &str,
        origin: &str,
    ) -> Result<Vec<DraftInfo>, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let conn = self.conn.lock().await;
        let (sql, params): (String, Vec<String>) = match &tenant {
            Some(t) => (
                format!(
                    "{} WHERE tenant = ? AND target_page_id = ? AND status = 'open' \
                     AND COALESCE(origin, '{ORIGIN_MEMBER}') = ? \
                     ORDER BY created_at DESC, draft_id DESC",
                    select_cols(&table)
                ),
                vec![t.clone(), target_page_id.to_owned(), origin.to_owned()],
            ),
            None => (
                format!(
                    "{} WHERE target_page_id = ? AND status = 'open' \
                     AND COALESCE(origin, '{ORIGIN_MEMBER}') = ? \
                     ORDER BY created_at DESC, draft_id DESC",
                    select_cols(&table)
                ),
                vec![target_page_id.to_owned(), origin.to_owned()],
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(params.iter()), row_to_draft)?;
        rows.collect::<duckdb::Result<Vec<_>>>().map_err(Into::into)
    }

    /// The newest open draft of `origin` for `target_page_id`, if any. A
    /// store proposal is normally the only one; after a crash between filing
    /// a replacement and closing the replaced one there can be two
    /// ([`Self::open_drafts_for_page_of`] lists them).
    ///
    /// # Errors
    /// When the query fails.
    pub async fn open_draft_for_page_of(
        &self,
        target_page_id: &str,
        origin: &str,
    ) -> Result<Option<DraftInfo>, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let conn = self.conn.lock().await;
        let (sql, params): (String, Vec<String>) = match &tenant {
            Some(t) => (
                format!(
                    "{} WHERE tenant = ? AND target_page_id = ? AND status = 'open' \
                     AND COALESCE(origin, '{ORIGIN_MEMBER}') = ? \
                     ORDER BY created_at DESC, draft_id DESC LIMIT 1",
                    select_cols(&table)
                ),
                vec![t.clone(), target_page_id.to_owned(), origin.to_owned()],
            ),
            None => (
                format!(
                    "{} WHERE target_page_id = ? AND status = 'open' \
                     AND COALESCE(origin, '{ORIGIN_MEMBER}') = ? \
                     ORDER BY created_at DESC, draft_id DESC LIMIT 1",
                    select_cols(&table)
                ),
                vec![target_page_id.to_owned(), origin.to_owned()],
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query_map(duckdb::params_from_iter(params.iter()), row_to_draft)?;
        rows.next().transpose().map_err(Into::into)
    }

    /// Every draft still waiting, newest first.
    ///
    /// Deliberately unfiltered by reader: a draft carries no owner column,
    /// and who may see one is decided from the proposed CONTENT's own
    /// frontmatter at the server, exactly as it would be for the page the
    /// draft becomes. Two places that answer "who may read this?" from two
    /// different sources eventually disagree.
    ///
    /// # Errors
    /// When the query fails.
    pub async fn list_drafts(&self, limit: Option<usize>) -> Result<Vec<DraftInfo>, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let cap = limit.map(|n| format!(" LIMIT {n}")).unwrap_or_default();
        let conn = self.conn.lock().await;
        let (sql, params): (String, Vec<String>) = match &tenant {
            Some(t) => (
                format!(
                    "{} WHERE tenant = ? AND status = 'open' ORDER BY created_at DESC{cap}",
                    select_cols(&table)
                ),
                vec![t.clone()],
            ),
            None => (
                format!(
                    "{} WHERE status = 'open' ORDER BY created_at DESC{cap}",
                    select_cols(&table)
                ),
                vec![],
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(params.iter()), row_to_draft)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Every draft, whatever its status, under a lineage root (the run that
    /// proposed it was triggered somewhere under `root_event_id`), oldest
    /// first — the drafts half of a lineage tree. One indexed read.
    ///
    /// # Errors
    /// When the query fails.
    pub async fn list_drafts_for_root(
        &self,
        root_event_id: &str,
    ) -> Result<Vec<DraftInfo>, IndexerError> {
        self.drafts_where("root_event_id = ?", root_event_id).await
    }

    /// Every draft in one changeset, oldest first — the order the run
    /// proposed them, which is the order a reviewer reads them in and the
    /// order promotion applies them in.
    ///
    /// Unfiltered by reader for the same reason [`Self::list_drafts`] is: who
    /// may see a draft is decided from its CONTENT at the server.
    ///
    /// # Errors
    /// When the query fails.
    pub async fn drafts_in_changeset(
        &self,
        changeset_id: &str,
    ) -> Result<Vec<DraftInfo>, IndexerError> {
        self.drafts_where("changeset_id = ?", changeset_id).await
    }

    /// The shared query behind the two listings above: one bound predicate,
    /// tenant-scoped on the shared backends, oldest first.
    async fn drafts_where(
        &self,
        predicate: &str,
        value: &str,
    ) -> Result<Vec<DraftInfo>, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let conn = self.conn.lock().await;
        let (sql, params): (String, Vec<String>) = match &tenant {
            Some(t) => (
                format!(
                    "{} WHERE tenant = ? AND {predicate} ORDER BY created_at ASC",
                    select_cols(&table)
                ),
                vec![t.clone(), value.to_owned()],
            ),
            None => (
                format!(
                    "{} WHERE {predicate} ORDER BY created_at ASC",
                    select_cols(&table)
                ),
                vec![value.to_owned()],
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(params.iter()), row_to_draft)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Every changeset, newest first, as a queue row rather than as its
    /// member drafts: how many are in it, who proposed it, when, and where it
    /// stands.
    ///
    /// `status` is derived, not stored — a changeset has no row of its own, so
    /// there is nowhere for a stored status to drift from its members. It is
    /// `open` while any member is open, `promoted` when every member promoted,
    /// `discarded` when every member was discarded, and `mixed` when members
    /// were decided individually (promoting a member unlinks it from the group
    /// decision, and a reviewer must be able to see that happened).
    ///
    /// # Errors
    /// When the query fails.
    pub async fn list_changesets(
        &self,
        limit: Option<usize>,
    ) -> Result<Vec<ChangesetInfo>, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let cap = limit.map(|n| format!(" LIMIT {n}")).unwrap_or_default();
        let conn = self.conn.lock().await;
        let where_tenant = if tenant.is_some() {
            "WHERE tenant = ? AND changeset_id IS NOT NULL"
        } else {
            "WHERE changeset_id IS NOT NULL"
        };
        let sql = format!(
            "SELECT changeset_id, COUNT(*), \
                    COUNT(*) FILTER (WHERE status = 'open'), \
                    COUNT(*) FILTER (WHERE status = 'promoted'), \
                    COUNT(*) FILTER (WHERE status = 'discarded'), \
                    MIN(author), \
                    strftime(timezone('UTC', CAST(MIN(created_at) AS TIMESTAMPTZ)), '%Y-%m-%dT%H:%M:%SZ') AS created, \
                    MIN(run_id), MIN(root_event_id) \
             FROM {table} {where_tenant} \
             GROUP BY changeset_id ORDER BY created DESC{cap}"
        );
        let params: Vec<String> = tenant.into_iter().collect();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(params.iter()), |row| {
            let drafts: i64 = row.get(1)?;
            let open: i64 = row.get(2)?;
            let promoted: i64 = row.get(3)?;
            let discarded: i64 = row.get(4)?;
            Ok(ChangesetInfo {
                changeset_id: row.get(0)?,
                drafts: usize::try_from(drafts).unwrap_or(0),
                status: if open > 0 {
                    "open"
                } else if promoted == drafts {
                    "promoted"
                } else if discarded == drafts {
                    "discarded"
                } else {
                    "mixed"
                }
                .to_owned(),
                author: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                created_at: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                run_id: row.get(7)?,
                root_event_id: row.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Mark a draft decided. `status` is `promoted` or `discarded`.
    ///
    /// The row is kept, never deleted: "did I already deal with that?" must
    /// stay answerable, which is the same reason the event store has no
    /// delete either.
    ///
    /// Returns `false` when no OPEN draft with that id existed — so a second
    /// promotion of the same draft is a no-op the caller can detect rather
    /// than a second write of the same content.
    ///
    /// # Errors
    /// When the update fails.
    /// Replace an OPEN draft's proposed bytes (#594 PR-1: a live personal
    /// draft edited over CRDT ops and committed back here).
    ///
    /// `base_sha256` and `base_version` are deliberately untouched: they
    /// record what the draft was made AGAINST, and editing the proposal does
    /// not change what it would land on top of — the promote CAS must still
    /// refuse a target that moved. `content_sha256` is recomputed, because it
    /// is the byte binding a reviewer approves.
    ///
    /// Returns the updated row, or `None` when no OPEN draft with that id
    /// exists — a decided draft is not editable, and the caller needs to tell
    /// that apart from a successful write.
    ///
    /// # Errors
    /// When the update or the read-back fails.
    pub async fn set_draft_content(
        &self,
        draft_id: &str,
        content: &str,
    ) -> Result<Option<DraftInfo>, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let hash = content_hash(content);
        let n = {
            let conn = self.conn.lock().await;
            match &tenant {
                Some(t) => conn.execute(
                    &format!(
                        "UPDATE {table} SET content = ?, content_sha256 = ? \
                         WHERE tenant = ? AND draft_id = ? AND status = 'open'"
                    ),
                    duckdb::params![content, hash, t, draft_id],
                )?,
                None => conn.execute(
                    &format!(
                        "UPDATE {table} SET content = ?, content_sha256 = ? \
                         WHERE draft_id = ? AND status = 'open'"
                    ),
                    duckdb::params![content, hash, draft_id],
                )?,
            }
        };
        if n == 0 {
            return Ok(None);
        }
        // The queue changed shape: a reviewer looking at this draft on another
        // device is looking at bytes that no longer exist (#474).
        self.bump_mutation_epoch();
        self.get_draft(draft_id).await
    }

    /// A member files an OPEN store proposal under their own name: they join
    /// `filed_by` (nobody is removed from it), and `add_editors` (the member's verified identities) join its
    /// editors; nobody is removed. Returns the updated row, or `None` when no
    /// open store proposal with that id exists.
    ///
    /// # Errors
    /// When the update or the read-back fails.
    pub async fn file_store_draft(
        &self,
        draft_id: &str,
        filed_by: &str,
        add_editors: &[String],
    ) -> Result<Option<DraftInfo>, IndexerError> {
        let Some(current) = self
            .get_draft(draft_id)
            .await?
            .filter(|d| d.status == "open" && d.is_store_proposal())
        else {
            return Ok(None);
        };
        let mut editors = current.editors.clone();
        for e in add_editors {
            if !editors.contains(e) {
                editors.push(e.clone());
            }
        }
        let editors = serde_json::to_string(&editors).unwrap_or_else(|_| "[]".to_owned());
        // Every member who filed stays: the list only grows.
        let mut filers = current.filed_by.clone();
        if !filers.iter().any(|f| f == filed_by) {
            filers.push(filed_by.to_owned());
        }
        let filed_by = serde_json::to_string(&filers).unwrap_or_else(|_| "[]".to_owned());
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let n = {
            let conn = self.conn.lock().await;
            match &tenant {
                Some(t) => conn.execute(
                    &format!(
                        "UPDATE {table} SET filed_by = ?, editors = ? \
                         WHERE tenant = ? AND draft_id = ? AND status = 'open' \
                         AND origin = '{ORIGIN_STORE}'"
                    ),
                    duckdb::params![&filed_by, editors, t, draft_id],
                )?,
                None => conn.execute(
                    &format!(
                        "UPDATE {table} SET filed_by = ?, editors = ? \
                         WHERE draft_id = ? AND status = 'open' AND origin = '{ORIGIN_STORE}'"
                    ),
                    duckdb::params![&filed_by, editors, draft_id],
                )?,
            }
        };
        if n == 0 {
            return Ok(None);
        }
        self.bump_mutation_epoch();
        self.get_draft(draft_id).await
    }

    pub async fn close_draft(
        &self,
        draft_id: &str,
        status: &str,
        decided_by: &str,
        reason: &str,
    ) -> Result<bool, IndexerError> {
        let table = self.drafts_table();
        let tenant = self.drafts_tenant_scope().map(str::to_owned);
        let conn = self.conn.lock().await;
        let n = match &tenant {
            Some(t) => conn.execute(
                &format!(
                    "UPDATE {table} SET status = ?, decided_by = ?, reason = ?, \
                     decided_at = CURRENT_TIMESTAMP \
                     WHERE tenant = ? AND draft_id = ? AND status = 'open'"
                ),
                duckdb::params![status, decided_by, reason, t, draft_id],
            )?,
            None => conn.execute(
                &format!(
                    "UPDATE {table} SET status = ?, decided_by = ?, reason = ?, \
                     decided_at = CURRENT_TIMESTAMP \
                     WHERE draft_id = ? AND status = 'open'"
                ),
                duckdb::params![status, decided_by, reason, draft_id],
            )?,
        };
        // Same signal on the way out (#474). A queue that shrinks unannounced
        // is the mirror of one that grows unannounced: two reviewers on two
        // devices, and the card the other one just decided stays on your
        // screen until something unrelated moves the index.
        if n > 0 {
            self.bump_mutation_epoch();
        }
        Ok(n > 0)
    }
}

/// Whether proposed page content carries `archived: true`, i.e. landing it
/// archives the page.
#[must_use]
pub fn content_is_archived(content: &str) -> bool {
    crate::indexer::is_archived(content)
}

#[cfg(test)]
mod base_moved_tests {
    use super::base_moved;

    #[test]
    fn the_empty_base_names_no_page_and_every_other_base_names_its_head() {
        let cases = [
            (None, None, false),
            (None, Some(""), false),
            (Some("h"), Some(""), true),
            (Some("h"), Some("h"), false),
            (Some("h"), Some("x"), true),
            (None, Some("x"), true),
            (Some("h"), None, true),
        ];
        for (head, base, moved) in cases {
            assert_eq!(
                base_moved(head, base),
                moved,
                "head {head:?}, base {base:?}"
            );
        }
    }
}

#[cfg(test)]
mod id_list_tests {
    use super::{filed_by_column, id_list_column};

    #[test]
    fn a_malformed_editors_list_is_a_read_error_not_an_empty_list() {
        assert_eq!(id_list_column(18, None).unwrap(), Vec::<String>::new());
        assert_eq!(
            id_list_column(18, Some(r#"["store:a"]"#.to_owned())).unwrap(),
            ["store:a"]
        );
        assert!(id_list_column(18, Some("store:a".to_owned())).is_err());
        assert!(id_list_column(18, Some("[1, 2]".to_owned())).is_err());
    }

    #[test]
    fn filed_by_reads_a_list_and_an_older_single_value() {
        assert_eq!(
            filed_by_column(20, Some(r#"["user:a","user:b"]"#.to_owned())).unwrap(),
            ["user:a", "user:b"]
        );
        assert_eq!(
            filed_by_column(20, Some("user:a".to_owned())).unwrap(),
            ["user:a"]
        );
        assert!(filed_by_column(20, None).unwrap().is_empty());
        assert!(filed_by_column(20, Some("[broken".to_owned())).is_err());
    }
}

#[cfg(test)]
mod utc_timestamp_tests {
    use std::sync::Arc;

    use chrono::{DateTime, Utc};
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_storage::{FsStore, LaneStore};

    use super::NewDraft;
    use crate::{Indexer, Migrator};

    #[tokio::test]
    async fn draft_and_changeset_created_at_are_real_utc() {
        let store_dir = tempfile::TempDir::new().unwrap();
        let db_dir = tempfile::TempDir::new().unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let conn = duckdb::Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let idx = Indexer::new(store, embedder, conn, "acme").unwrap();

        let before = Utc::now();
        let draft = idx
            .create_draft(NewDraft {
                target_page_id: "markdown/instances/note/utc.md".to_owned(),
                content: "---\nkind: instance\nskill: note\nid: utc\ntitle: UTC\n---\n\nbody\n"
                    .to_owned(),
                base_sha256: None,
                author: "tester".to_owned(),
                event_id: None,
                changeset_id: Some("cs-utc".to_owned()),
                base_version: None,
                run_id: None,
                root_event_id: None,
                minted_by: None,
                requested_by: None,
                origin: None,
                editors: Vec::new(),
                editors_complete: true,
                filed_by: Vec::new(),
                authors: Vec::new(),
                notices: Vec::new(),
            })
            .await
            .unwrap();
        let after = Utc::now();

        let parsed_draft = DateTime::parse_from_rfc3339(&draft.created_at)
            .expect("draft.created_at must be valid RFC3339 UTC")
            .with_timezone(&Utc);
        let delta_draft = (parsed_draft - before).num_seconds();
        assert!(
            delta_draft >= -2 && parsed_draft <= after + chrono::Duration::seconds(2),
            "draft.created_at ({}) is not real UTC (expected between {} and {}, delta={}s)",
            draft.created_at,
            before.to_rfc3339(),
            after.to_rfc3339(),
            delta_draft
        );

        let changesets = idx.list_changesets(None).await.unwrap();
        assert_eq!(changesets.len(), 1);
        let parsed_cs = DateTime::parse_from_rfc3339(&changesets[0].created_at)
            .expect("changeset.created_at must be valid RFC3339 UTC")
            .with_timezone(&Utc);
        let delta_cs = (parsed_cs - before).num_seconds();
        assert!(
            delta_cs >= -2 && parsed_cs <= after + chrono::Duration::seconds(2),
            "changeset.created_at ({}) is not real UTC (expected between {} and {}, delta={}s)",
            changesets[0].created_at,
            before.to_rfc3339(),
            after.to_rfc3339(),
            delta_cs
        );
    }
}
