//! Operator-surface commands (the admin-gated MCP tools). All require
//! an admin-role bearer except `health`. The long-running ops
//! (`rebuild`, `compact-lanes`, `tenant export`/`import`) are one-shot
//! over the MCP transport: they return the terminal result directly
//! rather than a progress stream.

use anyhow::{Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use escurel_client::{
    AdminClient, AttachExternalRequest, AuditRequest, CompactLanesRequest,
    DeleteChatHistoryRequest, EmbeddingReloadRequest, ExportPackRequest, HealthRequest,
    MigrateKindRequest, PurgeEventsRequest, QuotaGetRequest, RebuildRequest, TenantCreateRequest,
    TenantDeleteRequest, TenantExportRequest, TenantGetRequest, TenantListRequest, TenantSpec,
    TenantUpdateRequest,
};
use serde_json::{Value, json};

use crate::convert::opt;

#[derive(Subcommand, Debug)]
pub enum AdminCmd {
    /// Substrate liveness probe + gateway version (no admin role).
    Health,
    /// Tenant lifecycle.
    #[command(subcommand)]
    Tenant(TenantCmd),
    /// Markdown ↔ DuckDB drift report.
    Audit {
        #[arg(long)]
        tenant: String,
        #[arg(long, default_value = "")]
        scope: String,
    },
    /// Per-tenant remaining quota snapshot.
    Quota {
        #[arg(long)]
        tenant: String,
    },
    /// GDPR erasure / retention prune of chat history. Empty filters
    /// compose with AND; all empty = full-tenant wipe.
    DeleteChatHistory(DeleteChatArgs),
    /// Purge one label's events by age and/or count (event-bus retention).
    /// A dry run unless `--apply`; give `--before` and/or `--keep-latest`
    /// (`--keep-latest 0` purges the whole label).
    PurgeEvents(PurgeEventsArgs),
    /// Attach an external read-only source to a tenant.
    AttachExternal {
        #[arg(long)]
        tenant: String,
        #[arg(long)]
        source_url: String,
    },
    /// Hot-reload the embedding model.
    EmbeddingReload,
    /// Rebuild a tenant's index. Returns the terminal `{done, total}`.
    Rebuild {
        #[arg(long)]
        tenant: String,
        #[arg(long, default_value = "")]
        scope: String,
        /// Give up waiting after this many seconds (default: wait as long as it takes). The
        /// rebuild runs in a server task and CONTINUES after the CLI gives up or is killed (a
        /// publish is refused until it finishes); re-run to wait for it.
        #[arg(long)]
        timeout_secs: Option<u64>,
    },
    /// Compact a tenant's CRDT op lanes. Returns the terminal
    /// `{ops_compacted, bytes_reclaimed}`.
    CompactLanes {
        #[arg(long)]
        tenant: String,
    },
    /// Rewrite a tenant's pages, open drafts and historical CRDT snapshots from the removed
    /// `type:` page-kind key to `kind:`. A DRY RUN unless `--apply` is given: it reports what it
    /// would change and writes nothing. Pages with both keys are conflicts and are never
    /// auto-fixed; signed pack pages are skipped (the publisher re-exports).
    MigrateKind {
        #[arg(long)]
        tenant: String,
        /// Write the changes (default: dry run).
        #[arg(long)]
        apply: bool,
        /// Give up waiting after this many seconds (default: wait as long as it takes). The
        /// migration runs in a server task and CONTINUES after the CLI gives up or is killed;
        /// re-run the command to wait for it, or watch `/readyz`.
        #[arg(long)]
        timeout_secs: Option<u64>,
        /// Print every page path (default: the first 10 of each long list plus its total; at 20,000
        /// pages the full list is megabytes). `conflicts` is always printed in full.
        #[arg(long)]
        verbose: bool,
        /// Rename the tenant's OWN top-level frontmatter field that collides with the page-kind key,
        /// inside this migration (repeatable): `--rename-field kind=system_kind`. Applies to pages that
        /// still carry the legacy `type:` and to the `optional_frontmatter`/`required_frontmatter` of
        /// the skills that declare the field; other mentions of the old name are only reported
        /// (`rename_warnings`). Without it such a page is a conflict and blocks the apply.
        #[arg(long = "rename-field", value_name = "OLD=NEW")]
        rename_field: Vec<String>,
    },
    /// OFFLINE `type:` -> `kind:` migration of a directory tree of page files (skills/instances
    /// kept as markdown in git). The file twin of `migrate-kind`: a dry run unless `--apply`, one
    /// frontmatter line changes per page, conflicts and pages the engine cannot parse are
    /// reported and never rewritten. Needs no gateway.
    MigrateKindFiles(crate::kindfix::MigrateKindFilesArgs),
    /// Skill packs — the versioned, signed unit of distribution
    /// between escurel nodes.
    #[command(subcommand)]
    Pack(PackCmd),
}

#[derive(Subcommand, Debug)]
pub enum PackCmd {
    /// Import a signed skill pack (tarball + manifest files) as this
    /// tenant's pinned, read-only base layer. Works from an offline
    /// tarball — the air-gapped transport is the same call.
    Import {
        #[arg(long)]
        tenant: String,
        /// Input pack tarball file path.
        #[arg(long = "in")]
        input: String,
        /// Path to `pack.manifest.json` (defaults to
        /// `<in>.manifest.json`).
        #[arg(long)]
        manifest: Option<String>,
        /// Explicitly permit subscribing across verticals.
        #[arg(long)]
        allow_vertical_mismatch: bool,
    },
    /// Reviewed upgrade of a subscribed pack (the only operation that
    /// moves a version pin). Conflicts block unless acknowledged.
    Rebase {
        #[arg(long)]
        tenant: String,
        /// Input pack tarball (the NEW version).
        #[arg(long = "in")]
        input: String,
        /// Path to its manifest (defaults to `<in>.manifest.json`).
        #[arg(long)]
        manifest: Option<String>,
        /// Apply despite rebase_conflict Issues (the human review).
        #[arg(long)]
        acknowledge_conflicts: bool,
        /// Plan only: run the full validation + conflict scan on the
        /// server, apply nothing, report {would_import, would_remove}.
        #[arg(long)]
        dry_run: bool,
    },
    /// Verify a pack's signature + content hash LOCALLY — no server
    /// call. Reads the shared pack secret from `ESCUREL_PACK_SECRET`;
    /// the receiving half of the air-gapped transport, before anything
    /// is imported.
    Verify {
        /// Input pack tarball file path.
        #[arg(long = "in")]
        input: String,
        /// Path to its manifest (defaults to `<in>.manifest.json`).
        #[arg(long)]
        manifest: Option<String>,
    },
    /// Drop a pack subscription: removes its base pages + version pin.
    Unsubscribe {
        #[arg(long)]
        tenant: String,
        #[arg(long)]
        id: String,
    },
    /// The subscribed skill packs and their pinned versions.
    List {
        /// Optional and ignored: kept for symmetry with the other pack
        /// commands; the gateway is single-tenant, so the value is not sent
        /// anywhere.
        #[arg(long)]
        tenant: Option<String>,
    },
    /// Propose a scrubbed pack candidate from this node's promotable
    /// skills (the L2→L3 harvest); writes the candidate tarball + its
    /// manifest to files for hub review. Default-deny + fail-closed;
    /// every submission is audit-evented server-side.
    SubmitPromotion {
        #[arg(long)]
        tenant: String,
        /// Candidate pack identity for hub review. (`--candidate-id`
        /// remains as a hidden back-compat alias.)
        #[arg(long, alias = "candidate-id")]
        id: String,
        /// The vertical the candidate belongs to.
        #[arg(long)]
        vertical: String,
        /// Promotable skill ids to harvest (repeatable).
        #[arg(long = "skill", required = true)]
        skills: Vec<String>,
        /// Output file path for the candidate tarball.
        #[arg(long)]
        out: String,
        /// Output file path for the manifest (defaults to
        /// `<out>.manifest.json`).
        #[arg(long)]
        manifest_out: Option<String>,
    },
    /// Build a versioned, HMAC-signed skill pack from a tenant's
    /// corpus; writes the tarball and its manifest to files.
    Export {
        #[arg(long)]
        tenant: String,
        /// Pack identity, e.g. `logistics-midmarket`.
        #[arg(long)]
        id: String,
        /// Monotonic pack version.
        #[arg(long)]
        version: u32,
        /// The vertical this pack belongs to.
        #[arg(long)]
        vertical: String,
        /// Publisher identity, e.g. `hub.stuttgart-ai`.
        #[arg(long)]
        publisher: String,
        /// Skill ids whose pages form the pack subtree (repeatable).
        #[arg(long = "skill", required = true)]
        skills: Vec<String>,
        /// Also bundle each skill's instance pages.
        #[arg(long)]
        include_instances: bool,
        /// Output file path for the pack tarball.
        #[arg(long)]
        out: String,
        /// Output file path for `pack.manifest.json` (defaults to
        /// `<out>.manifest.json`).
        #[arg(long)]
        manifest_out: Option<String>,
    },
}

/// Tenant lifecycle status. A closed set, so a typo cannot reactivate a tenant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TenantStatusArg {
    Active,
    Suspended,
}

#[derive(Subcommand, Debug)]
pub enum TenantCmd {
    Create {
        #[arg(long)]
        id: String,
        #[arg(long, default_value = "")]
        name: String,
    },
    List,
    Get {
        #[arg(long)]
        id: String,
    },
    Update {
        #[arg(long)]
        id: String,
        /// New display name (optional — partial update, #247).
        #[arg(long)]
        name: Option<String>,
        /// Lifecycle status (#247).
        #[arg(long, value_enum)]
        status: Option<TenantStatusArg>,
        /// Embedding provider override: `zero` | `gemini` | `embeddinggemma`
        /// (#247). Changing it requires a `rebuild` to re-embed.
        #[arg(long)]
        embedding_provider: Option<String>,
        /// Days this tenant's run transcripts are kept, over the gateway's
        /// `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS` (#827); `0` keeps them forever.
        #[arg(long, conflicts_with = "clear_transcript_retention")]
        transcript_retention_days: Option<u32>,
        /// Drop the tenant's own transcript retention: it takes the gateway's
        /// `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS` again.
        #[arg(long)]
        clear_transcript_retention: bool,
    },
    Delete {
        #[arg(long)]
        id: String,
    },
    /// Export a tenant as a tar+gz stream to a file.
    Export {
        #[arg(long)]
        id: String,
        /// Output file path for the tarball bytes.
        #[arg(long)]
        out: String,
    },
    /// Import a tenant from a tar+gz file.
    Import {
        #[arg(long)]
        id: String,
        /// Input tarball file path.
        #[arg(long = "in")]
        input: String,
    },
}

#[derive(Args, Debug)]
pub struct PurgeEventsArgs {
    #[arg(long)]
    pub tenant: String,
    /// The label whose events are purged, e.g. `escurel:runner-status`.
    #[arg(long)]
    pub label: String,
    /// Only events older than this (RFC 3339).
    #[arg(long)]
    pub before: Option<String>,
    /// Keep the newest N events of the label whatever their age.
    #[arg(long)]
    pub keep_latest: Option<u32>,
    /// Delete for real (default: count only).
    #[arg(long)]
    pub apply: bool,
    /// Allow purging an audit label (`escurel:write-back`, ...).
    #[arg(long)]
    pub allow_protected: bool,
}

#[derive(Args, Debug)]
pub struct DeleteChatArgs {
    #[arg(long)]
    pub tenant: String,
    #[arg(long)]
    pub group: Option<String>,
    #[arg(long)]
    pub before_ts: Option<String>,
    #[arg(long)]
    pub author: Option<String>,
}

/// `pack verify`, purely LOCAL: check the manifest HMAC then the
/// tarball content hash with the shared secret from
/// `ESCUREL_PACK_SECRET`. Takes no client — main.rs dispatches it
/// BEFORE any transport is constructed, so a bogus `ESCUREL_SERVER` /
/// malformed `ESCUREL_TOKEN` cannot block an offline verification.
pub fn verify_pack_local(input: &str, manifest: Option<String>) -> Result<Value> {
    let secret = std::env::var("ESCUREL_PACK_SECRET").map_err(|_| {
        anyhow::anyhow!(
            "ESCUREL_PACK_SECRET is not set — `pack verify` checks the manifest \
             HMAC locally and needs the shared pack secret in the environment"
        )
    })?;
    let manifest_path = manifest.unwrap_or_else(|| format!("{input}.manifest.json"));
    let manifest: escurel_client::PackManifest = serde_json::from_slice(
        &std::fs::read(&manifest_path)
            .with_context(|| format!("reading manifest {manifest_path}"))?,
    )
    .with_context(|| format!("parsing manifest {manifest_path}"))?;
    let tarball = std::fs::read(input).with_context(|| format!("reading pack {input}"))?;
    escurel_types::pack::verify_pack(&manifest, &tarball, &secret)
        .map_err(|reason| anyhow::anyhow!(reason))?;
    Ok(json!({
        "ok": true,
        "pack": manifest.id,
        "version": manifest.version,
        "content_hash": manifest.content_hash,
    }))
}

fn tenant_json(s: Option<TenantSpec>) -> Value {
    match s {
        Some(s) => json!({
            "tenant_id": s.tenant_id,
            "display_name": opt(&s.display_name),
            "status": s.status,
            "quotas": s.quotas,
            "embedding_provider": s.embedding_provider,
            "transcript_retention_days": s.transcript_retention_days,
        }),
        None => Value::Null,
    }
}

pub async fn run(client: &AdminClient, cmd: AdminCmd) -> Result<Value> {
    match cmd {
        AdminCmd::Health => {
            let r = client.health(HealthRequest::default()).await?;
            Ok(json!({ "status": r.status, "version": r.version }))
        }
        AdminCmd::Tenant(t) => tenant(client, t).await,
        AdminCmd::Audit { tenant, scope } => {
            let r = client
                .audit(AuditRequest {
                    tenant_id: tenant,
                    scope,
                })
                .await?;
            Ok(json!({
                "markdown_not_in_duckdb": r.markdown_not_in_duckdb,
                "indexed_but_no_markdown": r.indexed_but_no_markdown,
            }))
        }
        AdminCmd::Quota { tenant } => {
            let r = client
                .quota_get(QuotaGetRequest { tenant_id: tenant })
                .await?;
            Ok(json!({
                "queries_remaining": r.queries_remaining,
                "writes_remaining": r.writes_remaining,
                "embeds_remaining": r.embeds_remaining,
                "concurrent_sessions": r.concurrent_sessions,
            }))
        }
        AdminCmd::DeleteChatHistory(a) => {
            let r = client
                .delete_chat_history(DeleteChatHistoryRequest {
                    tenant_id: a.tenant,
                    chat_group_id: a.group.unwrap_or_default(),
                    before_ts: a.before_ts.unwrap_or_default(),
                    author: a.author.unwrap_or_default(),
                })
                .await?;
            Ok(json!({ "deleted": r.deleted }))
        }
        AdminCmd::PurgeEvents(a) => {
            let r = client
                .purge_events(PurgeEventsRequest {
                    tenant_id: a.tenant,
                    label_skill: a.label,
                    before_ts: a.before.unwrap_or_default(),
                    keep_latest: a.keep_latest,
                    apply: a.apply,
                    allow_protected: a.allow_protected,
                })
                .await?;
            Ok(json!({
                "label_skill": r.label_skill,
                "total": r.total,
                "matched": r.matched,
                "kept": r.kept,
                "deleted": r.deleted,
                "dry_run": r.dry_run,
                "audit_event_id": r.audit_event_id,
            }))
        }
        AdminCmd::AttachExternal { tenant, source_url } => {
            let r = client
                .attach_external(AttachExternalRequest {
                    tenant_id: tenant,
                    source_url,
                })
                .await?;
            Ok(json!({ "source_id": r.source_id }))
        }
        AdminCmd::EmbeddingReload => {
            let r = client
                .embedding_reload(EmbeddingReloadRequest::default())
                .await?;
            Ok(json!({ "model_revision": r.model_revision }))
        }
        AdminCmd::Rebuild {
            tenant,
            scope,
            timeout_secs: _,
        } => {
            let p = client
                .rebuild(RebuildRequest {
                    tenant_id: tenant,
                    scope,
                })
                .await?;
            Ok(json!({ "done": p.done, "total": p.total }))
        }
        AdminCmd::MigrateKind {
            tenant,
            apply,
            timeout_secs,
            verbose,
            rename_field,
        } => {
            let started = std::time::Instant::now();
            let call = client.migrate_kind(MigrateKindRequest {
                tenant_id: tenant,
                apply,
                rename_fields: rename_field,
            });
            tokio::pin!(call);
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
            tick.tick().await;
            let r = loop {
                tokio::select! {
                    r = &mut call => break r,
                    _ = tick.tick() => eprintln!(
                        "migrate-kind: still running on the server ({}s elapsed)",
                        started.elapsed().as_secs()
                    ),
                }
            };
            match r {
                Ok(r) => {
                    let mut v = serde_json::to_value(r)?;
                    if !verbose {
                        summarise_lists(&mut v, 10);
                    }
                    Ok(v)
                }
                Err(escurel_client::Error::Transport(e)) if apply && e.is_timeout() => {
                    anyhow::bail!(
                        "migrate-kind: gave up waiting after {}s; the migration is still running \
                         and continues on the server (it is not cancelled). Re-run the same \
                         command to wait for it, or watch /readyz until `quarantined` clears",
                        timeout_secs.unwrap_or_default()
                    )
                }
                Err(e) => Err(e.into()),
            }
        }
        AdminCmd::CompactLanes { tenant } => {
            let p = client
                .compact_lanes(CompactLanesRequest { tenant_id: tenant })
                .await?;
            Ok(json!({
                "ops_compacted": p.ops_compacted,
                "bytes_reclaimed": p.bytes_reclaimed,
            }))
        }
        AdminCmd::Pack(PackCmd::Import {
            tenant,
            input,
            manifest,
            allow_vertical_mismatch,
        }) => {
            let manifest_path = manifest.unwrap_or_else(|| format!("{input}.manifest.json"));
            let manifest: escurel_client::PackManifest = serde_json::from_slice(
                &std::fs::read(&manifest_path)
                    .with_context(|| format!("reading manifest {manifest_path}"))?,
            )
            .with_context(|| format!("parsing manifest {manifest_path}"))?;
            let bytes = std::fs::read(&input).with_context(|| format!("reading pack {input}"))?;
            let r = client
                .import_pack(&tenant, &manifest, bytes, allow_vertical_mismatch)
                .await?;
            Ok(r)
        }
        AdminCmd::Pack(PackCmd::Rebase {
            tenant,
            input,
            manifest,
            acknowledge_conflicts,
            dry_run,
        }) => {
            let manifest_path = manifest.unwrap_or_else(|| format!("{input}.manifest.json"));
            let manifest: escurel_client::PackManifest = serde_json::from_slice(
                &std::fs::read(&manifest_path)
                    .with_context(|| format!("reading manifest {manifest_path}"))?,
            )
            .with_context(|| format!("parsing manifest {manifest_path}"))?;
            let bytes = std::fs::read(&input).with_context(|| format!("reading pack {input}"))?;
            let r = if dry_run {
                client
                    .rebase_pack_dry_run(&tenant, &manifest, bytes, acknowledge_conflicts)
                    .await
            } else {
                client
                    .rebase_pack(&tenant, &manifest, bytes, acknowledge_conflicts)
                    .await
            };
            r.map_err(Into::into)
        }
        // Normally intercepted in main.rs BEFORE any client exists (the
        // command is purely local); kept here so the dispatch stays total.
        AdminCmd::Pack(PackCmd::Verify { input, manifest }) => verify_pack_local(&input, manifest),
        AdminCmd::MigrateKindFiles(args) => crate::kindfix::run(args),
        AdminCmd::Pack(PackCmd::Unsubscribe { tenant, id }) => client
            .call_raw(
                "unsubscribe_pack",
                json!({ "tenant_id": tenant, "pack_id": id }),
            )
            .await
            .map_err(Into::into),
        AdminCmd::Pack(PackCmd::List { tenant }) => {
            let _ = tenant; // single-tenant gateway; kept for symmetry
            client.list_packs().await.map_err(Into::into)
        }
        AdminCmd::Pack(PackCmd::SubmitPromotion {
            tenant,
            id,
            vertical,
            skills,
            out,
            manifest_out,
        }) => {
            let (manifest, bytes, event_id) = client
                .submit_promotion(&tenant, &id, &vertical, &skills)
                .await?;
            let manifest_path = manifest_out.unwrap_or_else(|| format!("{out}.manifest.json"));
            let n = bytes.len();
            std::fs::write(&out, bytes).with_context(|| format!("writing candidate to {out}"))?;
            std::fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)
                .with_context(|| format!("writing manifest to {manifest_path}"))?;
            Ok(json!({
                "bytes_exported": n,
                "path": out,
                "manifest_path": manifest_path,
                "event_id": event_id,
                "candidate": manifest.id,
            }))
        }
        AdminCmd::Pack(PackCmd::Export {
            tenant,
            id,
            version,
            vertical,
            publisher,
            skills,
            include_instances,
            out,
            manifest_out,
        }) => {
            let (manifest, bytes) = client
                .export_pack(ExportPackRequest {
                    tenant_id: tenant,
                    id,
                    version,
                    vertical,
                    publisher,
                    skills,
                    include_instances,
                })
                .await?;
            let manifest_path = manifest_out.unwrap_or_else(|| format!("{out}.manifest.json"));
            let n = bytes.len();
            std::fs::write(&out, bytes).with_context(|| format!("writing pack to {out}"))?;
            std::fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)
                .with_context(|| format!("writing manifest to {manifest_path}"))?;
            Ok(json!({
                "bytes_exported": n,
                "path": out,
                "manifest_path": manifest_path,
                "content_hash": manifest.content_hash,
                "pack": format!("{}@v{}", manifest.id, manifest.version),
            }))
        }
    }
}

async fn tenant(client: &AdminClient, cmd: TenantCmd) -> Result<Value> {
    match cmd {
        TenantCmd::Create { id, name } => {
            let r = client
                .tenant_create(TenantCreateRequest {
                    spec: Some(TenantSpec {
                        tenant_id: id,
                        display_name: name,
                        ..Default::default()
                    }),
                })
                .await?;
            Ok(json!({ "tenant": tenant_json(r.spec) }))
        }
        TenantCmd::List => {
            let r = client.tenant_list(TenantListRequest::default()).await?;
            Ok(json!({
                "tenants": r.tenants.into_iter().map(|s| json!({
                    "tenant_id": s.tenant_id,
                    "display_name": opt(&s.display_name),
                })).collect::<Vec<_>>(),
            }))
        }
        TenantCmd::Get { id } => {
            let r = client
                .tenant_get(TenantGetRequest { tenant_id: id })
                .await?;
            Ok(json!({ "tenant": tenant_json(r.spec) }))
        }
        TenantCmd::Update {
            id,
            name,
            status,
            embedding_provider,
            transcript_retention_days,
            clear_transcript_retention,
        } => {
            // Get-modify-put (#247): fetch the current spec, apply only the
            // provided flags, write it back — so a partial update never
            // clobbers unspecified fields.
            let current = client
                .tenant_get(TenantGetRequest {
                    tenant_id: id.clone(),
                })
                .await?
                .spec
                .unwrap_or_else(|| TenantSpec {
                    tenant_id: id.clone(),
                    ..Default::default()
                });
            let mut spec = current;
            if let Some(n) = name {
                spec.display_name = n;
            }
            if let Some(s) = status {
                spec.status = match s {
                    TenantStatusArg::Suspended => escurel_client::TenantStatus::Suspended,
                    TenantStatusArg::Active => escurel_client::TenantStatus::Active,
                };
            }
            if let Some(p) = embedding_provider {
                spec.embedding_provider = Some(escurel_client::EmbeddingSpec {
                    provider: p,
                    ..Default::default()
                });
            }
            if let Some(days) = transcript_retention_days {
                spec.transcript_retention_days = Some(days);
            }
            let r = client
                .tenant_update(TenantUpdateRequest {
                    spec: Some(spec),
                    clear_transcript_retention,
                })
                .await?;
            Ok(json!({ "tenant": tenant_json(r.spec), "rebuild_required": r.rebuild_required }))
        }
        TenantCmd::Delete { id } => {
            // The operator naming the tenant on the command line is the
            // confirmation the server's destructive-delete guard requires.
            let r = client
                .tenant_delete(TenantDeleteRequest {
                    confirm: Some(id.clone()),
                    tenant_id: id,
                })
                .await?;
            Ok(json!({ "deleted": r.deleted }))
        }
        TenantCmd::Export { id, out } => {
            let bytes = client
                .tenant_export(TenantExportRequest { tenant_id: id })
                .await?;
            let n = bytes.len();
            std::fs::write(&out, &bytes).with_context(|| format!("write export to {out}"))?;
            Ok(json!({ "bytes_exported": n, "path": out }))
        }
        TenantCmd::Import { id, input } => {
            let bytes =
                std::fs::read(&input).with_context(|| format!("read import from {input}"))?;
            let imported = client.tenant_import(&id, bytes).await?;
            Ok(json!({ "bytes_imported": imported }))
        }
    }
}

/// Keep the first `keep` entries of the report's long path lists and say how many there are:
/// `<key>_total` and `<key>_more` accompany a truncated list. `conflicts` is never truncated.
fn summarise_lists(report: &mut serde_json::Value, keep: usize) {
    const LISTS: [&str; 5] = [
        "pages_to_migrate",
        "run_status_renamed",
        "not_a_page_kind",
        "skipped_pack_base",
        "drafts",
    ];
    let Some(obj) = report.as_object_mut() else {
        return;
    };
    for key in LISTS {
        let Some(list) = obj.get_mut(key).and_then(serde_json::Value::as_array_mut) else {
            continue;
        };
        let total = list.len();
        if total <= keep {
            continue;
        }
        list.truncate(keep);
        obj.insert(format!("{key}_total"), json!(total));
        obj.insert(
            format!("{key}_more"),
            json!(format!("{} more not shown (use --verbose)", total - keep)),
        );
    }
}
