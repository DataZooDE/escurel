# Storage — single DuckDB store, CRDT persistence, audit/rebuild

The storage layer carries three concerns:

1. **Canonical markdown** — the source of truth; everything
   else is derivable from it.
2. **The single per-tenant DuckDB 2.0.1 store** —
   relational metadata + the typed link graph + block-level
   retrieval (vector search via the `duckir` `DUCKIR_VSS`
   extension when a semantic embedder is active, BM25 via the
   `fts` extension on the same `blocks` table) + the Loro
   CRDT op log + the frontmatter index.
3. **External attached data** — read-only DuckLake catalogs
   mounted as `external.ducklake` for the origin axis, via
   DuckDB's `ATTACH` mechanism. *(Spec concept, not yet built —*
   *do not confuse with the DuckLake **storage backend** below,*
   *which is a different, shipped feature: escurel's own derived*
   *index living in DuckLake, not a foreign read-only source.)*

All three sit behind one trait, `LaneStore`, so the
filesystem-backed default and the S3-backed variant share the
upper layers verbatim. The Rust port preserves the 28 end-to-end
assertions and the spike outcomes T1–T6 from the Python prototype
as the acceptance baseline for indexer behaviour.

## Per-tenant directory layout

```
${ESCUREL_SERVER_DATA_DIR}/tenants/<tenant_id>/
├── manifest.toml              # tenant metadata, quotas, embedding provider
├── markdown/                  # canonical source
│   ├── skills/
│   │   ├── customer.md
│   │   ├── meeting.md         # event-typed skill
│   │   └── escurel.md         # the mandatory meta-skill
│   └── instances/
│       ├── customer/
│       │   └── acme-corp.md
│       └── meeting/           # event instances live here, not in a separate "events/"
│           └── 2026-04-12-acme-qbr.md
├── escurel.duckdb             # single DuckDB 2.0.1 file: pages, links, blocks
│                              # (with duckir + fts indexes), crdt_ops,
│                              # crdt_snapshots,
│                              # external_credentials (sql_view secrets)
├── mirror/                    # only with a remote store mirror (§Remote store mirror):
│   ├── mirror.duckdb          #   ledger + journal (not derivable; not the index)
│   └── observations/          #   saved remote versions; never indexed
├── blobs/                     # document-backend canonical originals (sha256-keyed)
│   ├── inbox/                 # deposited-but-not-yet-processed uploads
│   └── <sha256>               # ingested originals (PDF/DOCX/…); chunks derive from these
├── external/                  # DuckLake / Iceberg / Delta catalog mount-points
│   └── ducklake.config        # ATTACH parameters per attached catalog
└── cache/
    ├── embeddings/            # warm cache for re-embed parallel
    └── compacted/             # staging for `compact_lanes`
```

This layout is *the export format*: `tenant_export` produces a
deterministic tarball of the above directory minus `cache/`. The `blobs/`
subtree **is** part of the canonical corpus (a document instance's chunks are
re-derivable from its blob, but the blob itself is not), so it is included in
the export. The `external_credentials` table holds `sql_view` secrets and is
exported with the DuckDB file. `tenant_import` is the inverse.

Under the S3 LaneStore the same tree maps to S3 keys via:

```
s3://<bucket>/<prefix>/tenants/<tenant_id>/
├── manifest.toml
├── markdown/skills/customer.md
├── markdown/instances/customer/acme-corp.md
├── escurel.duckdb
└── external/ducklake.config
```

The `cache/` subtree is per-node and never lives on S3 (model
weights cache and embedding-recompute staging are local).
Spool (`spool/<tenant_id>/`) is similarly local and never
synced — see the S3-backend-unavailable row in the
crash-recovery summary.

## The `LaneStore` trait

```rust
#[async_trait]
pub trait LaneStore: Send + Sync + 'static {
    /// Plain byte read; used for markdown files and small artefacts.
    async fn read(&self, key: &Key) -> Result<Bytes>;

    /// Atomic write-then-publish. Returns the new content version.
    async fn write(&self, key: &Key, body: Bytes) -> Result<Version>;

    /// Enumerate keys under a prefix. Used by audit + tenant_export.
    async fn list(&self, prefix: &Key) -> Result<Vec<Key>>;

    /// Used by `compact_lanes` and tenant_delete.
    async fn delete(&self, key: &Key) -> Result<()>;

    /// Object-store URL form, suitable for handing to DuckDB
    /// (`httpfs`) without copying through this process.
    fn url(&self, key: &Key) -> Result<Url>;

    // Content-addressed blobs for the Document/RAG backend ride on the
    // primitives above (see §"Instance backends" below):
    //   put_blob(tenant, body, max_bytes) -> BlobId, put_inbox_blob,
    //   get_blob, get_inbox_blob, promote_inbox_blob, delete_blob,
    //   list_blobs.
}

// **Not yet implemented.** A streaming `open_writer(key) ->
// AsyncWrite` handle (a `tokio::fs::File` for FS, a drop-flushing
// multipart writer for S3) is intentionally absent from the trait
// until a caller actually needs it; today all writes go through the
// buffered `write`.
```

`Key` is a tenant-scoped relative path
(`Key::new(tenant_id, "markdown/skills/customer.md")`); the
implementation maps it to a filesystem path or an S3 object
key.

Three implementations ship:

- **`FsStore`**. `${ESCUREL_SERVER_DATA_DIR}/tenants/<tenant>/<rest>`.
  Writes go to `<rest>.tmp` and `rename(2)` to publish (atomic
  on POSIX same-filesystem). `url()` returns `file://...`.
- **`S3Store`**. Backed by the official `aws-sdk-s3` crate (not
  `object_store`), with an explicit endpoint override, static
  credentials and forced path-style addressing — no ambient AWS
  credential chain is consulted. Keys are S3 paths under a
  configured prefix. `url()` returns `s3://...`, consumed by
  DuckDB's `httpfs` extension when reading or by DuckLake when an
  external catalog is attached. Writes are a single atomic
  `PutObject` (S3 is atomic at the object level, so no
  temp-then-rename dance is needed and no multipart is used);
  the returned `Version` is the object's version-id, falling
  back to its etag. `delete()` HEADs first because S3
  DeleteObject is idempotent and would otherwise not honour the
  trait's `NotFound` contract. The S3 backend assumes only basic S3 semantics
  (GET/PUT/DELETE/list/multipart-upload, path-style addressing,
  no STS, no presigned URLs, no AWS-S3-Tables-or-Vectors
  specific APIs). Verified backends: AWS S3, Hetzner
  Object Storage, RustFS (the live tests run against it in CI; MinIO was
  verified earlier, until it stopped publishing images). **Critical**: the S3 endpoint hostname
  returned by `S3Store::url()` must equal the hostname the
  LaneStore is configured against — DuckDB `httpfs` honours
  the secret's `ENDPOINT` field literally, so a hostname
  mismatch between the LaneStore config and the DuckDB
  ATTACH/secret produces silent unsigned PUTs and 403s on
  writes. On cattle nodes, `/etc/hosts` rewrites are not an
  acceptable workaround; configure the LaneStore against the
  object-store hostname directly.

- **`GcsStore`**. Backed by the official `google-cloud-storage`
  crate. Same object layout as `S3Store`
  (`{prefix}/tenants/{tenant}/{path}`), so one bucket is readable
  by either backend and a migration is a copy rather than a
  rewrite. `url()` returns `gs://...`. Credentials are
  **Application Default Credentials**: the metadata server /
  workload identity on GCP, or a service-account key file
  (`ESCUREL_STORAGE_GCS_CREDENTIALS_PATH`) off it. Writes are a
  single atomic object write; the `Version` is the object's
  generation. Unlike S3, `delete()` on a missing key is already a
  404, so no HEAD-first dance is needed.

  *Residency note*: the DataZoo substrate's SPEC §5 keeps
  app/customer data on Hetzner Object Storage and only
  recovery/integrity-critical data on GCP, so `GcsStore` is a
  portability backend for GCP-hosted deployments — substrate
  tenant lanes must not be pointed at it.

DuckDB happily operates against an object-store URL via
`httpfs`; we do not need to round-trip data through the
server process. The S3 and GCS backends are gated behind the
`s3` and `gcs` Cargo features respectively; the published
container image and the release binaries build both.

### Adding a backend

Implement the five required `LaneStore` methods (`read`, `write`,
`list`, `delete`, `url`) and override `backend()` and `size()`;
the blob layer rides on the defaults. Then run the shared
contract — `crates/escurel-storage/tests/conformance/` —
against it. Backend-specific behaviour (URL scheme, client
construction, atomicity mechanism) stays in the per-backend test
file; everything the trait owes any backend belongs in the shared
suite so the implementations cannot drift apart.

## Indexer

The indexer is the Rust port of the Python prototype's
~430-LOC script. It has two entry points — `update_page`
(steady state) and `rebuild` (recovery).

### `update_page(tenant, page_id, content)`

Per-tenant write lock held throughout. Steps:

1. **Parse markdown.** Frontmatter, body, blocks (`^blk-...`
   anchors auto-synthesised if absent).
2. **Parse wikilinks** using the regex-plus-code-region-stripping
   parser (do **not** use a markdown AST library — they
   fragment text on `[`). Wikilinks are extracted from the **body**
   *and* from **frontmatter field values** (e.g. `about:`,
   `derived_from:`, `primary_sponsor:`); a frontmatter value that
   YAML parses as a nested flow sequence (`about: [[skill::id]]`) is
   rendered back to its raw `[[…]]` markup before parsing. Frontmatter
   links carry their originating field in `links.src_field`
   (`frontmatter.<key>`); body links leave it `NULL`. This makes a
   relationship an instance declares only in frontmatter (e.g. an
   event whose `about:` points at its entity) reachable via
   `neighbours`.
3. **Validate** (the four index-time checks plus
   required-frontmatter check; events get the extra check that
   `at:` parses as RFC 3339).
4. **Embed** new/changed blocks (candle EmbeddingGemma).
5. **Publish** the markdown via `LaneStore::write`. Only now, after
   everything that can refuse the content or fail on a remote
   service (parse, validation, the embedder) has succeeded, so a
   failure in steps 1-4 leaves both the markdown and the index at
   the previous version. The markdown is canonical and written
   first; the index is derived from it.
6. **One DuckDB transaction.** Upsert into `pages`; delete +
   insert into `links` (with `link_skill` and `link_version`
   populated); delete + insert into `blocks` for changed
   blocks (populating `dense_vec`, `body`, denormalised
   `skill`/`page_type`/`at_ts`); insert any new `crdt_ops`
   rows from a live session that closed in this call;
   refresh the `vss` HNSW index for the affected rows
   (`PRAGMA hnsw_compact_index` or per-row update — see
   "VSS index maintenance" below); refresh the `fts` index
   (`PRAGMA refresh_fts_index('blocks')` per the FTS
   extension semantics). Commit. A failure here (or the
   process dying between steps 5 and 6) leaves the markdown
   ahead of the index: `rebuild` repairs it, and a writer that
   retries and finds its bytes already in the lane re-indexes
   the page when the indexed `body_hash` differs
   (`Indexer::reindex_if_stale`; `promote_draft` does this on
   its `already_applied` path).
7. **Emit issues** (warnings) and return.

### `rebuild(tenant, scope=None)`

Per-tenant write lock held throughout. Drops the affected
rows for `scope` (one page, one skill's instances or the
whole tenant) inside a DuckDB transaction and runs
`update_page` for every markdown file in canonical order.
Cost on the prototype was approximately 32 ms per page; the
single-store path is at least as fast because the write is
one DuckDB transaction. Streams progress events to the admin
client.

### `audit(tenant, scope=None)`

Read-only. Per-tenant *read* lock; concurrent reads are fine.
Compares two sets: markdown files on disk and page rows in
DuckDB. Returns the two asymmetric differences as the `audit`
admin response. `audit` also reconciles the external backends:
managed `vw_` views ⟂ `sql_view` `backend_ref`s (no orphan views) and
`blobs/` ⟂ `document` `backend_ref`s / inbox ⟂ ingest Events (no orphan
blobs).

## Remote store mirror

A deployment can keep a tenant's **accepted pages** of chosen instance kinds
in a **remote store** that people also edit directly (a document library, a
shared drive). The lane store stays the **working copy**: every page, the
index, drafts, sessions and backups stay where they are. Without
`ESCUREL_MIRROR_REMOTE` nothing of this section is active and every write path
is unchanged.

The pieces (crates `escurel-storage` and `escurel-mirror`):

- **`RemoteStore`** (`escurel_storage::remote`): the narrow trait a remote store
  client implements. `stat(path)`, `create(path, body)` (refuses an existing
  path), `replace(file, body, expected_version)` (conditional), `read(file)`,
  `versions(file)` (oldest first, each with its SHA-256 and editor),
  `read_version(file, version)`, `delete(file, expected_version)`, and for
  the sync job `change_token()`, `changes(token)` (or `Expired`),
  `list_folder()`, `lookup(id)` (gone, outside the folder, or its path),
  `rename(file, to)` (by id, refused as *changed* onto a taken name),
  `target()` (what the client is attached to, for the start check) and
  `halted()` / `halt(why)` / `clear_halt()`. Files are addressed by path when
  created and by the store's file id afterwards. A version's `sha256` is the
  hex SHA-256 of its bytes, or the **empty string** (or another marker that
  is no hex digest) when the client did not hash it (above its read limit,
  of unknown size): it equals no real hash, so such a version never counts
  as matching any bytes. Errors: `StoreError::Changed` (the precondition
  failed, nothing written), `StoreError::NotFound` (gone),
  `StoreError::Unavailable` (unreachable, throttled or timed out —
  **ambiguous for a write**: it may have landed), `StoreError::Slipped`
  (our replace landed, but other versions lie between the expected one and
  ours: the store did not honour the precondition; the call names ours and
  the slipped versions, and the client refuses every further write until
  `clear_halt`).
  `remote::fake::FakeRemoteStore` is the in-process implementation for tests:
  versions, direct edits, injected `Changed`/`Unavailable`/throttling, lost
  replies, late commits (the caller is told *unavailable*, the write commits
  afterwards), hanging reads, held writes, and a directory mode that outlives
  the process.
- **Graph client** (`escurel_storage::remote::graph`, feature `graph-store`;
  `ESCUREL_MIRROR_REMOTE=graph` with `ESCUREL_MIRROR_GRAPH_*`): a document
  library reached through Microsoft Graph, one drive and folder (`{tenant}`
  in the folder is the tenant), signed in as an app with a certificate
  (recommended for production) or a client secret
  (`ESCUREL_MIRROR_GRAPH_CLIENT_SECRET_FILE`, exactly one of the two; the
  key or secret file, mode 600, is read at each sign-in and never logged;
  the token is cached).
  A version is Graph's version id; a metadata edit in the library adds one
  with the same bytes. `replace` checks the newest version id, then commits
  through an upload session opened with `If-Match: <cTag>` (a plain
  conditional `PUT` is not atomic under contention and is never used); a
  commit refused because the file changed answers 404, read as *changed*
  unless the item is gone. `create` is an upload session with conflict
  behaviour `fail`. The SHA-256 of a version is computed from its bytes
  (cached per version; above `ESCUREL_MIRROR_MAX_FILE_BYTES` it is not
  downloaded and carries a marker that equals no hash); `size` is the
  version's, absent stays `None`. The editor is the version's user object id
  as `<ESCUREL_MIRROR_IDENTITY_NAMESPACE>:<tenant id>:<object id>`; app-only
  writes, the gateway's own included, carry no user id and have no editor,
  so they are nobody's edit without `ESCUREL_MIRROR_SERVICE_EDITOR`. 429 and
  503 are retried after `Retry-After` within about 8 s, then *unavailable*;
  the request that commits a write is never repeated after an unclear answer.
  `remote::graph::mock` is an HTTP mock with the same behaviour; the mirror's
  scenarios run against it in `crates/escurel-mirror/tests/graph_sequence.rs`.
  A live test (`crates/escurel-storage/tests/remote_graph_live.rs`, ignored;
  its module documentation names the settings) runs against a real library.
- **`DriveStore`** (`escurel_storage::remote::drive`, cargo feature
  `drive-store`; `ESCUREL_MIRROR_REMOTE=drive`): a folder of a shared drive
  through the Google Drive API, signed in as a service account (JWT
  assertion, token cached; the key file is never logged). Versions are
  revisions; a replace or delete is conditional through the API's previous
  version (`If-Match` with the file's `etag`), and the revisions are read
  again after a replace: a version found between the expected one and ours
  answers `Slipped` (the mirror saves its bytes and files it as a direct
  edit) and stops every further write until an operator clears it
  (`store_resume`). The change feed is `changes` with `driveId`. Editors are the canonical
  identity `<namespace>:<address>`, the address taken from the drive's member
  list by `permissionId`; a revision without a known author has none. Sizes
  come from the metadata (absent: `None`). Native documents of the store are
  not mirrored files. Delete moves to the trash. The module documentation has
  the full mapping; `remote::drive::mock` (feature `drive-mock`) is a local
  server speaking the same API subset, for tests.
- **Codec** (`escurel_mirror::Codec`, `MirrorOptions::codec`): how a page is
  held in the remote store. The journal's `encoded` bytes and hash are the
  codec's encoding of the canonical bytes; every observed version is decoded
  (against the accepted page, `WorkingCopy::accepted`) before it becomes a
  store proposal, and the proposal carries the decoding's notices. A page the
  codec cannot hold is refused before anything is reserved
  (`MirrorError::Codec`); bytes it cannot decode make the page a problem.
  `PlainCodec` (the default) is the identity. `FencedFieldsCodec` (the drive)
  holds the fields in a fenced `yaml` block at the top instead of front
  matter, because the drive's web editor flattens front matter but keeps a
  code block; a direct edit there changes the text only. Decoding undoes what
  that editor rewrites without the person meaning it (escaped `[[links]]`,
  list markers and indentation, table spacing and alignment marks, `&nbsp;`
  lines, trailing blanks), outside code only, block by block: a block equal
  to an accepted one in that normal form keeps the accepted bytes. A changed,
  damaged or missing field block keeps the accepted fields, with a notice
  (the notices are stored on the store proposal, `notices`, and returned with
  it). A version that decodes to the accepted page (reformatted, a metadata
  edit with the same bytes, or an edit undone before anyone decided it)
  while no store proposal of the page is open moves the ledger's write base
  to it, and nothing is proposed. Accepting a store proposal
  unchanged writes nothing unless the proposal's remote form differs from the
  observed bytes; then the clean form is written back, conditional on the
  observed version (the entry becomes a `proposal` entry). The ledger keeps
  the decoded hash of the observed version (`observed_decoded_sha256`): a
  decision on a store proposal is admitted only for a draft holding it.
- **Scope** (`MirrorScope`): only `markdown/instances/<kind>/<id>.md` of the
  kinds listed in `ESCUREL_MIRROR_KINDS` is mirrored, at `<kind>/<id>.md` in
  the remote store. Skill pages, system pages, branch overlays
  (`<id>@<branch>.md`), pack layers, operation boards, transcripts and every
  other file stay local. The original files of document instances of the
  kinds listed in `ESCUREL_MIRROR_ORIGINAL_KINDS` (default none) go to
  `originals/<name>` when they are uploaded (§Original files).
- **Sequencing guard** (`SequencedLaneStore`): wraps the working copy's
  `LaneStore` when a mirror is configured and refuses `write`,
  `create_if_absent` and `delete` of a mirrored key with
  `StoreError::Unsequenced` unless the call runs inside the finalise step of
  that key's sequence. An operation that is not on the sequence therefore
  fails (`store_unsequenced`) instead of changing the working copy behind the
  remote store's back. It fails closed for aliases: a key the filesystem
  resolves to a mirrored key (a trailing `/`) counts as mirrored and is
  refused even inside the sequence, and `Key::new` refuses empty path
  segments (`customer//acme.md`) everywhere, so no second name of a mirrored
  file reaches the lane. A page in a sub-folder of a mirrored kind
  (`markdown/instances/customer/sub/x.md`) is guarded too and never let
  through: the indexer would treat it as an instance of that kind, but it has
  no remote path, so it would be a local-only page of a mirrored kind
  (`MirrorScope::guards`, installed with `MirrorScope::lane_guard`).
- **Ledger and journal**: `<tenant>/mirror/mirror.duckdb`, a database of their
  own, because the index can be dropped and these cannot be rebuilt.
- **Observations**: `<tenant>/mirror/observations/`, saved remote versions
  nobody accepted yet, one directory per page and remote file id (version ids
  restart for a file that was deleted and created again), written through a
  uniquely named temporary. Saved before the write gate is taken. Outside
  `markdown/**`: never listed, indexed, searched or read by a rebuild. A
  remote version larger than `ESCUREL_MIRROR_MAX_FILE_BYTES` (default 8 MiB,
  from `RemoteMeta::size`) is not read: its page becomes `problem` and
  nothing is saved. A version whose size the store does not report
  (`RemoteMeta::size` is `None`; a store client never maps an absent size to
  0) counts as above the limit: fail closed.

Errors of the mirror crate are `MirrorError`: `Store` carries the answers a
caller acts on (`Changed`, `NotFound`, `Unavailable`, and `Reserved` while
another write of the page is in flight); `Codec` (a page the store's codec
cannot hold, such as one without front matter for the fenced-fields codec)
is answered as `store_codec` (`-32000`, not retryable); `StartRefused` (the
start check, adopt, take over or detach refused) as `store_refused` from the
operator tools; `NotMirrored`, `Ledger`, `Io` and `WorkingCopy` are the
mirror's own failures, which the gateway answers as internal errors
(`-32603`).

### The write sequence

`update_page` (and through it `promote_draft`, `promote_changeset`, which
promotes its members one by one, and the edits of `merge_branch`) and
`close_session` call `mirror_write::write_page` where they called
`Indexer::update_page_as`. For a mirrored page:

1. **Reserve**, under `update_page_gate`: the caller's checks have run on the
   final bytes; `Indexer::prepare_page` parses and embeds them. The mirror
   compares the working-copy page the caller's write was checked against
   with the ledger (its accepted hash must match, its state must be
   `in_step`), takes the expected remote version from that ledger row,
   writes the journal entry and reserves the page **for that entry**. The
   gate is released.
2. **Remote**, with no lock held: `create` (no ledger row) or `replace`
   conditional on the expected version, with a 10 s timeout per call. A first
   attempt answered *changed* or *gone* wrote nothing. Any other answer may
   have landed and is resolved by reading the file's versions, within the
   same 10 s: ours directly after the expected version is success; the
   expected version still on top means not written (retried with backoff
   within a 10 s budget, then answered `store_unavailable`); anything else is
   *changed*. Once an attempt was unclear, a later *changed* or *gone* may be
   that attempt landing late, so it is resolved the same way rather than
   taken as a refusal. If the versions cannot be read, or do not answer in
   time, the outcome is **unknown**: the entry and the reservation stay, the
   caller gets `store_unavailable`, and recovery settles it.
3. **Finalise**, under the gate again: `Indexer::apply_prepared` writes the
   working copy and the index (inside the sequencing guard), then the draft
   decision of a promotion (below), then the ledger row, then the journal
   entry is closed and the entry's reservation released. No authority
   decision is made here.

When the remote write is refused as *changed*, the mirror reads what the file
holds instead: the head is saved as an observation, the ledger row becomes
`edited` and the edit is filed as a store proposal (below), so the next write
of the page is refused at the reserve step without a round trip to the remote
store. A create that finds a file someone else made
at the path records a `problem` row for the page (until the problem list
exists), and the page answers `store_changed`.

**What `store_unavailable` means here.** For a mirrored page it does not mean
that nothing was written: the outcome may be unknown (the store applied the
write and the reply was lost) or the write may land late within the day, and
recovery then finishes it. The client reads the page again before retrying.

**Drafts in flight.** While a promotion's entry holds its page (the remote
step, or waiting for recovery), the draft it decides is reserved:
`discard_draft` and `discard_changeset` take `update_page_gate` and answer
`store_changed`. A promotion re-reads its draft under the gate before every
reservation (`WorkingCopy::draft_open`), also after it settled an earlier
write of the page with the gate released, so a draft discarded before that is
not written. `discard_changeset` with a lease fence uses the fence's guard of
`update_page_gate` for this check (the gate is not reentrant), and both
discards publish their review events after they released the gate.

Lock order: `update_page_gate`, then `Indexer::write_lock`; no lock is held
across a remote call. Another write of a reserved page is answered
`store_changed`, naming the pending operation. `promote_draft` of a mirrored
page never merges on `base_version`: an out-of-date draft is refused with
`conflict`.

**The expected base.** The design says the expected version comes from what
the caller read. `write_page` takes the base as the page the working copy
holds when the mirror reserves, read under `update_page_gate`. That is the
same page: every caller has held the gate since its own base check
(`update_page`'s `base_sha256` or `base_version`, `close_session`'s hash
recorded at `open_session`, `promote_draft`'s draft base), and no other write
of the page can land while the gate is held. A write of a mirrored page
without any base is refused (`update_page` answers `base_required`; a
promotion of a draft without a base is the same write): the writer must name
the page it read (`""` to create one).

`merge_branch` writes every page (mirrored and local alike) against the
branch's recorded fork point in `branch_page_bases`, captured atomically under
`update_page_gate` on the branch's first succeeding write (or delete) to that
page: the page's CRDT `base_version` when a CRDT backend is active and the
page existed at fork time, and always its content hash `base_sha256` (`""`
when no page existed yet on the base). When the caller supplies `base_sha256`
on that first branch write or delete, it is checked against the base page and
refused with `conflict` on mismatch; omitting it records the base page as it
stands at that first write. With a CRDT backend, edits land with
`base_version` (while still checking `base_sha256` if HLC did not advance, as
can happen on mirrored drift) and branch creates or members without a `v…`
fork version land with `base_sha256`. Without a CRDT backend, pre-flight
checks every member against its recorded `base_sha256` before anything lands
and each applied write or delete sends that `base_sha256` under
`update_page_gate`: concurrent base edits, deletions, both-sides creates, or
mid-flight changes between pre-flight and apply are refused with `conflict`
instead of blind-writing. On gateways without a CRDT backend (and for any
member lacking a usable `v…` CRDT fork version), legacy branch members without
a recorded `base_sha256` fail closed with `conflict` (subsequent branch edits
or re-deletes of an untracked member never fabricate a fresh fork point;
pre-upgrade CRDT rows carrying a `v…` fork version continue to merge normally);
base-page renames via `move_page` preserve the member's original fork hash;
already-landed members and already-deleted tombstones on a partial-merge
re-run complete durable lake publication rather than counting as moved.

**Relation targets are not reserved yet.** The design reserves the page and
the pages its relations need. Only the written page is reserved today: while
a write of page A that links to B is in its remote step, a write of B (which
validates against the working copy without A's new link) can complete. The
validation that reads relation targets does so inside `Indexer::validate`, which
does not hand the targets out, and a target may be a local page whose writes
never pass the mirror. A live write enforces relations only for `required`
link fields (`relation_cycle` applies to draft batches, which land member by
member through the sequence). Pinned by
`relation_targets_are_not_reserved_yet` in `crates/escurel-mirror/tests/sequence.rs`;
to be built with the operations that need it.

**Draft decisions.** `promote_draft` passes the draft id, the hash of the
draft's content, the deciding subject and the operation (`accept`, or
`accept_with_changes` for a corrected promotion) into the journal entry. The
finalise step closes that draft as `promoted` before the journal entry is
deleted, and only if it is still open and still has that content hash (a `reject` closes
the store proposal as `discarded` with the reviewer's reason); it is
idempotent, so recovery closes the draft of a promotion a crash interrupted
after the remote write, and `promote_draft` itself finds it closed. A draft
that was closed another way (discarded) when the promotion lands is a
conflict: the online write answers an error instead of success, and recovery
finalises the landed bytes and logs the conflict rather than holding the page.
Only a verified conflict counts (`WorkingCopy::decide` answers
`Decided::Conflict` with the draft's status). A decision that fails
operationally (the draft table cannot be read or written) is an error in both
paths: the journal entry stays with its reviewer and reason, the page stays
reserved for recovery, and the next recovery records the decision. The
finalise step that records a decision also announces it: the review event
(`draft-promoted`, `draft-discarded`) and, for an acceptance, the assignment of
the draft's inbox event to the page (`WorkingCopy::announce`, called after
`decide` answered recorded). Both are idempotent, so a decision that recovery
finished is announced like one `promote_draft` answered, and the online path
announcing again changes nothing. A decision recorded before a crash and not
yet announced is announced by recovery (the draft already holds it). A failure
to store the review event or the assignment does not fail the write: the page
and the decision stand, the write answers `announced: false`, and the journal
entry stays as `decided` (holding no page) until recovery has announced it
(an inbox event that is gone, or assigned to another page, is only logged:
trying again cannot change it).

**Journal entry** (one row per write in flight): `entry_id`, `page_id`,
`operation` (`create`, `update`, `accept`, `accept_with_changes`, `reject`,
`restore`, `archive`, `move`, `original`; this release writes `create`,
`update`, `accept`, `accept_with_changes`, `reject` and `original`), `kind` (`write`: the
remote write expects the ledger's write base; `proposal`: a decision on a
store proposal, the remote write expects the observed version the reviewer
saw; `adopt`: accepting a store proposal unchanged, no remote write, the entry
is born `remote_done` with the observed version as its result; a journal
written before the column existed reads as `write`), `canonical` (the full bytes),
`encoded` and `encoded_sha256` (the remote form; identical to the canonical
form until the store codecs exist), `remote_path`, `remote_id` and
`expected_version` (both null for a create), `draft_id`, `draft_sha256`,
`reviewer`, `reason`, `editors`, `principal`, `stage` (`reserved`,
`remote_done`, `abandoned`, `decided`: finished except that announcing its
draft decision failed, holds no page, recovery announces and deletes it),
`result_id` and `result_version` (for an
abandoned entry: the version that overtook it, both empty when the file is
gone, null while the write may still land late), timestamps. A finished
entry is deleted; an abandoned one is kept for a day.

**Ledger row** (one per mirrored file): `page_id`, `remote_id`,
`remote_path`, `accepted_sha256` and `accepted_version`, `write_base` (the
version the next write expects), `observed_version` and `observed_sha256`,
`editors` of the versions after the accepted one and `editors_complete`
(every one of them was read with an author), `authors` (people who count as
authors of the undecided edit without having edited the file: the people of a
refused draft whose write landed late), `state` (`in_step`, `edited`,
`problem`, `missing`), `open_proposal` (the draft id of the page's store
proposal). A file that is `edited` (an undecided direct edit) refuses every
write of its page with `store_changed`. While a row stays `edited`, the
editors of every further version are added to its list (nobody is dropped)
and `editors_complete` stays false once one version had no author. Bytes that
are not text, or that cannot be a page, make the row `problem`.

**Editors are identities.** An editor is recorded in the canonical identity
form `<namespace>:<value>` (`escurel_mirror::Identity`): the namespace is 1 to
64 ASCII letters, digits, `.`, `_` or `-` and is lowercased; the value has no
whitespace or control characters and is lowercased unless its namespace is
listed in `ESCUREL_MIRROR_IDENTITY_CASE_SENSITIVE` (lowercasing an id that is
in fact case-sensitive can only make two accounts compare equal, which refuses
a reviewer, never lets an editor through); at most 256 bytes. A version whose
editor is not an identity, or is the gateway's own account in the remote store
(`ESCUREL_MIRROR_SERVICE_EDITOR`; the fake's own account by default), counts
as a version with no author: the gateway's own writes are nobody's edit.

### Store proposals

A direct edit is decided in review like any other proposal: a **store
proposal** is a draft of `origin` `store` (a member's draft has `origin`
`member`; at most one draft per origin and page is open, so a colleague's
draft does not prevent a store proposal). Its `content` is the observed
bytes, its author `escurel:remote-store`, its base the accepted page, its
`editors` and `editors_complete` the ledger's (set by the gateway only), its
`authors` (people separation of duties treats as authors although they did not
edit the file) and `filed_by` (every member who filed it, a list that only
grows), and the ledger's `open_proposal` names it.

**Who may see it.** A store proposal is shown to whoever may read the
ACCEPTED page, judged from the accepted page's frontmatter, never from the
edit: an edit that widens its own `acl.read` exposes nothing. A proposal for
a new object has no accepted page: it is shown to whoever may review pages of
its kind (author decision, 2026-12-05): the kind's write grant by group
(`acl.update` and `acl.create` on the skill page of the kind its path names;
the per-page `owner` group never counts), judged without any page, so
the proposed bytes' owner field and `acl:` block grant nothing; an admin
always. Any other store proposal without an accepted page only an admin sees.

**Authority-bearing fields** (author decision, 2026-12-05). A direct edit that
changes `acl` or `owner` is an ordinary store proposal: it is decided like any
other, under the one four-eyes rule, by a reviewer who may write the page. It
is not put on the problem list and does not need an admin. The reviewer sees
the change in the proposal's diff; the visibility rule above keeps the edit
from exposing itself.

**Filing.** `Mirror::file_proposal` (the internal entry point the sync job
will call; the online paths call it whenever they record a direct edit: a
write refused as *changed*, a write that finds later versions on top of its
own, recovery that finds the head moved) reads the saved observation of the
`edited` row and files it through `WorkingCopy::file_proposal`, under the
gate and never while a write holds the page. Everyone involved is carried
forward and nobody is dropped: the editors, `authors` and `filed_by` of every
open store proposal of the page, and the ledger's editors and authors. An open
proposal that already holds the same bytes, these editors and authors and the
same completeness is answered again (idempotent); otherwise a new proposal is
filed: the same bytes saved again by someone new (an edit and its revert) or
by a version with no author replace it as well. The new proposal is created
FIRST and the open ones are closed `discarded` ("superseded") after it, so a
crash in between leaves two open proposals (the next filing settles them into
one), never none with the people only in memory. Whoever filed a replaced
proposal stays in `filed_by` when the bytes did not change and moves to
`authors` when they did (they took on other bytes): the new bytes need a new
filing. The recovery sweep also files every `edited` row whose store proposal
is missing or no longer open (a filing that failed, a process that died after
the row became `edited`), so a page never stays locked with nothing to
decide.
Bytes whose header cannot be read, whose `id` or `skill` changed, or that
have a blocking validation issue (a required field deleted) are not filed:
the row becomes `problem` and the page stays locked. A version that is not
saved as an observation is left for the sync job.

**Accepting** (`promote_draft`). Unchanged, the working copy takes the
observed version over and nothing is written to the remote store (it holds
those bytes): an `adopt` entry, finalised under the gate it was reserved
under; the ledger's accepted version and write base become the observed
version. With changes (`content`), the correction is written back through the
write sequence, conditional on the observed version the reviewer saw (a
`proposal` entry). The reserve step admits a decision on a store proposal
only while the row is `edited`, its `open_proposal` is that draft, the
working copy still holds the accepted page and the draft still holds the
observed bytes; anything else is `store_changed`.

**Rejecting** (`discard_draft` of a store proposal, `mirror_write::reject_proposal`)
writes the accepted version (what the working copy holds) back through the
write sequence, conditional on the observed version the reviewer saw (a
`reject` operation, `proposal` entry); the finalise step closes the proposal
`discarded` with the reviewer's reason and unlocks the page. If the write
back fails, the proposal stays open. A newer version found instead of the
observed one is recorded like any direct edit and replaces the proposal; the
decision answers `store_changed`. `discard_changeset` never meets a store
proposal (it has no changeset).

**Who may decide** (the one four-eyes rule). Whoever edited may not accept
the edit: the caller's verified identities come in a signed claim of the
token (`ESCUREL_AUTH_IDENTITIES_CLAIM`, default `verified_identities`, an
array of identities), and none of them may be one of the proposal's
`editors`.

- **The claim.** The primary issuer may assert it; an additional issuer
  (`ESCUREL_AUTH_OIDC_ISSUER_<N>`) only when listed in
  `ESCUREL_AUTH_IDENTITIES_ISSUERS` (any other issuer's claim is ignored, the
  token stays valid). The claim may not be named after a claim the gateway
  reads for something else (`sub`, `roles`, `same_person`, the tenant, admin
  or groups claim, the run and agent claims): refused at start. A malformed
  claim is an invalid token; an entry that is not an identity drops the whole
  claim (the caller then has none, never a shorter list). The entries are
  compared in canonical form (above), so a difference only in case or in the
  namespace's spelling does not hide an editor.
- **The store's namespace.** Accepting and filing need at least one verified
  identity in the remote store's namespace (`ESCUREL_MIRROR_IDENTITY_NAMESPACE`),
  otherwise `identities_required`; without a configured namespace no store
  proposal can be accepted or filed. An identity in another namespace cannot
  be matched against the store's editors, so it proves nothing.
- **Who is credited.** A store proposal is decided (accepted, rejected,
  filed) under the caller's own subject: `decided_by` may name only the
  caller (`decided_by_not_caller`), except for a built-in service credential,
  which names the person it acts for. Such a credential's verified identities
  must then be those of the person in `decided_by`: the identities compared
  are the token's, so they must belong to the person credited with the
  decision. An admin vouching for someone else is refused, because the
  identities checked would be the admin's.
- **Incomplete editors.** An edit whose editors are not all known
  (`editors_complete` false) cannot be accepted directly: a member who may
  review the page files it under their own name (`file_store_proposal`, which
  needs a verified identity in the store's namespace: their identities join
  `editors`, they join `filed_by`, nobody is removed from either), and
  another member accepts it.
- **Everyone involved.** Separation of duties treats the draft's author, the
  minter and requester, every member in `filed_by` and every person in
  `authors` as authors. A member's draft that a reviewer refused after its
  promotion's write went unclear, and whose write then lands late, becomes a
  store proposal (below, §Recovery): the refused draft's people (author,
  minter, requester, filers) and the write's principal are its `authors`,
  the gateway's own write is nobody's edit, and its editors are never
  complete, so a member has to file it and another member accept it.
- **Members only** (optional). A remote store can be edited by people who are
  not members of the deployment. With an identity directory configured
  (`ESCUREL_MIRROR_DIRECTORY_URL`, `ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE`,
  mode 600), accepting a store proposal nobody filed (`filed_by` empty) first
  asks it whether every editor is a member: `POST <url>` with
  `{"identities": [<canonical ids>]}` and the bearer token from the file
  (read at each question, never logged; no redirects followed), answered
  `{"members": {"<id>": true | false}}` within 5 s. An editor who is not a
  member refuses the acceptance (`store_editor_not_member`): a member files
  the edit under their own name, then another member accepts it. A directory
  that cannot answer for every editor (unreachable, not 2xx, a malformed
  answer, an editor missing from it, no answer in time) refuses it as
  `store_directory_unavailable` (retryable): fail closed. A proposal someone
  filed is not asked about (a member took it on). The URL is `https`, or
  plain `http` to a loopback or private IP address; a host name over plain
  `http` is refused at start. Unset, nobody is asked.

The rule (self-review over everyone involved, then the identities) is checked
when `promote_draft` starts and again under the gate at the write, on the
draft as it is then. Rejecting is not an acceptance: anyone who may review the
page (its write ACL as it stands) may restore its accepted version, an editor
too. A draft session on a store proposal is refused.

### Recovery

At boot, before anything is served, and on the 30 s sweep while entries are
pending, `Mirror::recover` reads each entry's remote versions (no lock, within
the remote timeout) and finishes or abandons it through the same finalise
step (under the gate):

| Remote state found | Recovery |
|---|---|
| Still the expected version (or no file, for a create) | Abandon; the entry is kept for a day, marked abandoned, and watched for a late landing |
| Our bytes directly after the expected version | Finalise |
| Our bytes, with later versions on top | Finalise ours; the head is saved as an observation and the row is `edited` |
| Something else | Abandon; the head is saved as an observation and the row is `edited` |
| The store cannot be read, or does not answer in time | Keep the entry and the reservation; the next write of the page or the sweep tries again |

**Who may act on an entry.** A reservation belongs to one journal entry. From
reserve to finalise or abandon, the call that reserved it owns the entry
(*live*): recovery never settles it, whether the write waits for its reply or
for its next retry. An entry whose outcome stayed unknown is handed to
recovery, and its page stays reserved as `recovery`; so is the entry of a write
whose future was dropped (a client that disconnected) before it settled.
Entry ids are never reused (a high-water row). Recovery works from a list it
reads once, so each claim re-reads the journal row under the reservation lock
and skips an entry whose row is gone or is no longer the listed one (id, page,
creation time, hash, stage); a claim is released when the recovery ends or is
dropped. Two recoveries (the sweep and the settling before a write of the
page) never settle one entry twice, and the row is read again under the gate
before anything is finalised or abandoned. Finalising, abandoning and
releasing drop a reservation only if the entry holds it.

**Never backwards.** Recovery finalises an entry only while the ledger still
stands at the entry's base (a create: no row; a replace: the same file at the
expected write base) or already at the entry's own result (a finalise that
failed part-way). Otherwise a newer state was accepted since, and the entry is
abandoned as overtaken.

**Late landings.** A write the remote store committed after we gave up on it
(the request timed out on our side and committed on the store's side) is
finalised when it is found within the day, directly after its expected
version: the bytes were approved, whoever wrote them. Recovery therefore also
looks at abandoned entries that are younger than a day, were not overtaken,
and whose page still stands where the write expected it (a create: no ledger
row; a replace: the same file at the same write base). It finalises one only
while no other write holds the page and the ledger still stands at that base,
so a newer accepted state is never moved backwards. A late landing takes the
page before it is finalised and keeps it if finalising fails part-way, so no
other write can land in between. Right after it takes the page, recovery
moves the entry out of `abandoned` (to `remote_done`), so an entry that holds
its page never expires; every other exit releases the page, and expiring an
abandoned entry releases a page it should still hold. Expiry does not take
the gate, and two recoveries can run at once on separate worker threads (the
sweep's task and the settling before a write of any page, which also expires).
So a row checked under the gate can still be expired before it is moved: the
move then updates no row, and the late landing releases the page and stops
instead of holding it for a row that is gone. A late landing of an entry whose
draft was rejected or discarded meanwhile is **not** finalised: the landed
version (and any on top) is recorded as a direct edit and filed as a store
proposal, and the entry is abandoned as overtaken. Whether the draft is still
open is asked under the gate, after the landed bytes were saved as an
observation, so a discard that holds the gate meanwhile wins over the late
landing. The refused draft's people become the proposal's `authors` and its
editors are not complete (§"Who may decide"). A late landing of a
`proposal` entry (accept with changes, reject) is watched while the row is
still observed at the version it expected. Once the page moved on,
the version after the expected one is someone else's, and the entry is no
longer looked at. Such an entry costs one versions read per sweep while it is
watched.

The sweep counts the entries recovery has to look at with a count query (no
bytes read), and the `edited` ledger rows that have no store proposal, and
runs recovery in a task of its own, one at a time, so a slow remote store does
not hold up the other work of the 30 s tick.

An `adopt` entry (accepting a store proposal unchanged) is finished without a
remote read while the ledger still stands at that proposal (or already at its
result), and abandoned as overtaken otherwise.

The `kill -9` tests (`crates/escurel-server/tests/suite/mirror_sigkill.rs`)
stop the real server at each step — after the reserve, before and after the
remote store applies the write, after the remote step, after the working
copy, after the draft decision is recorded (`after-decide`) — for `update_page`, for `promote_draft` and for a `close_session` commit, and for
accepting (unchanged, with changes) and rejecting a store proposal, and check the restarted
gateway against this table, the draft's decision, its review event and its inbox event.

**Not on the sequence yet, refused with `store_unsequenced` before anything is
written:** `delete_page` (archive), `move_page` when either end is mirrored,
`purge_page`, a `merge_branch` whose branch deletes a mirrored page (refused
before any of the branch lands), `migrate_kind --apply` and `tenant_import`
(both refused whenever a mirror is configured; a `migrate_kind` dry run only
reads). Document materialisation and the admin instance tools have no check
of their own: when they would write a mirrored page, the sequencing guard
refuses their lane write. Pack import writes layer pages only, which are
never mirrored. The offline loader
(`escurel-loader` `transfer`) refuses a tenant that has a `mirror/`
directory; a tenant configured for a mirror that never booted has none yet,
so the check passes until its first boot. The admin `rebuild` truncates only
the index's `pages`, `blocks` and `links` and reads the lane; it keeps drafts
and writes no page, so it is not refused (unlike
`ESCUREL_REBUILD_INDEX_ON_BOOT=always`, which drops the whole index file with
its drafts).

**Start-up refusals.** `ESCUREL_MIRROR_REMOTE` is refused at start with a
lane other than `fs`, the DuckLake index, `ESCUREL_REBUILD_INDEX_ON_BOOT=always`,
without a token verifier (`ESCUREL_AUTH_OIDC_ISSUER`), or with
`ESCUREL_WRITE_ACL` other than `enforce`.

### The sync job

`Mirror::sync` runs every `ESCUREL_MIRROR_SYNC_SECS` (default 60; `0` turns
the timer off) on a task of its own, one run at a time, and on request
(`store_sync`). Remote reads happen without the gate; every ledger change
takes it, and a page a write holds is left for the next run.

1. **The marker** (below) is read again. Not readable: the store is
   *unavailable*, not empty, and the run stops (the breaker opens). Not ours:
   every change is refused (`not_owner`).
2. **The feed.** From the store row's token: `changes` with `driveId` on a
   shared drive, `delta` on the folder for Graph. Without a token, or with an
   expired one, the folder is listed in full; the new token is taken before
   the listing, so nothing changed during it is missed. The token advances
   only when every changed file was settled.
3. **Changed files** of ledger rows, by file id:
   - A new version is saved as an observation at once and recorded: the row
     becomes `edited` (the page is locked from the first sight), its editors
     accumulate over every version since the accepted one (a gap in the
     history makes them incomplete), and `observed_ms` notes when it was
     first seen. It is filed as a store proposal
     (`WorkingCopy::file_proposal`) once it has stood still for
     `ESCUREL_MIRROR_SETTLE_SECS` (default 300), because editors save while
     people type; a newer version before that replaces it silently.
   - Versions with the bytes the file was in step with (a metadata edit, a
     Graph version that only changed a column), and a version whose decoded
     content is the accepted page (a reformatting, an edit undone before
     anyone decided it), are no edit: the write base advances, nothing is
     filed. The same rule holds when a write meets such versions.
   - A version that is not UTF-8, cannot be decoded, has an unreadable
     header, a changed `id` or `skill`, or a blocking validation issue, or is
     larger than the read limit: the row is `problem` with its reason; the
     page stays locked until the file is corrected (a later version is looked
     at like any other) or an administrator or anyone who may review the page
     (its write ACL, as for rejecting a proposal) restores the accepted
     version (`store_restore_page`: written back conditional on the observed
     version, the page's open store proposal closed; anyone else is refused
     `forbidden`).
   - Renamed or moved inside the folder: the same page (by file id); its name
     is put back (`rename` by id) with a notice.
   - A version that slipped in between the version our accepted write
     expected and our write (`accepted_base`, checked while the row is in
     step): saved, filed as a direct edit, and the client is halted. A halt
     is kept in the store row and restored at start, and every change is
     refused before it is reserved until `store_resume`.
   - The decoded hash of the observed version is recorded only together
     with the proposal that holds it, so a supersede that failed or was
     killed half-way is filed again by the next run.
4. **Gone files.** A file the feed reports deleted, trashed or moved out
   counts as gone only when a full listing and a lookup by id agree. When at
   least `mass_deletion_min` (5) files and more than a quarter of the
   mirrored files are gone in one run, or every one of at least two, the
   sync **pauses** (status `paused`, an error in the log) and files nothing
   until an operator resumes it (`store_resume`; with
   `accept_deletions: true` the next run files those archive proposals,
   once). A folder this account can no longer see (no file and no marker)
   is *unavailable*, never empty: revoked access files nothing. Otherwise each gone page is `missing` and gets a store
   proposal to archive it (the accepted page with `archived: true`, editors
   never complete, a notice). Accepting it archives the page and writes
   nothing to the store (the ledger row is dropped); rejecting it writes the
   accepted page back as a new file (a deleted file gets a new id).
5. **New files** at a page path (`<kind>/<name>.md` of a mirrored kind)
   that no ledger row knows become **proposals for a new object** (author
   decision, 2026-12-05), described below.
6. **Other files** are ignored and counted: documents in the store's own
   formats, files that are not markdown, `archive/`, and files under
   `originals/` that no originals row knows. A change to a recorded original
   is a notice only; the copy here stays (§Original files). A page of a kind that is
   not mirrored and a second file at a mirrored page's path are on the
   problem list of the run.

### Proposals for a new object

A file that appears in the remote folder at a page path and that no ledger
row knows is proposed as a new object:

- **Found.** Its newest version is saved as an observation and a ledger row
  of state `new` is recorded (no accepted version; the page is locked from
  the first sight, so nobody creates the page here meanwhile). Its editors
  are those of every version of the file (`editors_complete` only when each
  names its author). It is filed once it stood still for the settle time,
  like a direct edit; a newer version before or after that supersedes the
  proposal with every editor kept.
- **Filed.** The version is decoded without an accepted page and filed
  through `WorkingCopy::file_proposal` with `new_object: true`: a store
  proposal (`origin` `store`, author `escurel:remote-store`) whose
  `base_sha256` is the create sentinel `""`. The gateway's validation of a
  page applies as for any store proposal.
- **Collisions** are on the problem list of the run with their reason, and
  nothing is filed (no ledger row is kept): a page already at that path
  here, a header whose `id` is not the file's name (as for every page here,
  `<kind>/<id>.md`: so two files cannot claim one id, and an id that exists
  here is a page at that path), a header whose kind (`skill`) is not mirrored
  or is not the kind of its folder, no header or no `id`, a file that cannot
  be decoded, or a file above the read limit. The header is read with the
  page parser the gateway validates with. A later version is looked at
  again. A newer version of a file already proposed that has such a problem
  keeps the open proposal (it can be rejected, not accepted) and shows the
  reason in the status.
- **Who decides.** The one four-eyes rule (§"Who may decide") holds
  unchanged: none of the editors may accept. Whoever may review pages of
  its kind (the kind's write grant, §"Who may see it"; author decision
  2026-12-05) sees the proposal and may decide it, not only an admin:
  accepting and rejecting are judged by that grant, not by the create rule
  of a page (whose owner field would come from the edit). The grant needs
  both `acl.update` and `acl.create`, so accepting never makes a page the
  reviewer could not create on a group grant.
- **Accept** (`promote_draft`) creates the page in the working copy and the
  ledger row **adopts the existing remote file** (same file id, its observed
  version becomes the accepted one): no second file, and no remote write
  unless the codec's canonical form differs from the observed bytes (then
  the canonical form is written over it, conditional on the observed
  version).
- **Reject** (`discard_draft`, a `dismiss` journal entry, operation
  `reject`) moves the file by id to `archive/<its path>` (to
  `archive/<stem> (<id>).md` when that name is taken), conditional on the
  observed version the reviewer saw: the proposal must still hold the
  observed version (a newer version, also one still settling, answers
  `store_changed`; the sync job files it), unless that newer version has a
  problem (it can only be rejected, and is archived with it). The stores'
  move has no precondition, so an edit that lands between the version check
  and the move is archived too; the rejection records the version the
  reviewer saw, so the next run proposes that edit again (below). Where the store cannot move files,
  the file is deleted (into the store's trash), conditional on that version.
  The decision is recorded on the draft (`discarded` with the reason), the
  ledger row dropped and the file recorded as a **rejected new file**. Its
  `on_discard` says so before the reviewer decides.
- **A later edit** of a rejected new file (in `archive/` or moved back) with
  other bytes than the version rejected is proposed again: it is moved back
  to its page path (a problem if that path is taken) and filed like a new
  file. Moving it back unchanged proposes nothing. A rejected file that is
  deleted or moved out is forgotten. The record of a rejected file is kept
  until it is back at its page path, so a run that cannot move it back
  tries again next run.
- **Gone before a decision.** A new file confirmed gone (a full listing and a
  lookup agree) withdraws its proposal (`WorkingCopy::withdraw_proposal`,
  closed `discarded`) and drops its ledger row. It never counts towards a
  mass deletion.
- **Recovery** of a dismissal looks the file up by id: in `archive/`,
  outside the folder or gone means the move (or the delete) landed, and the
  decision is finished; still in the folder's live part means it did not,
  and the entry is abandoned (the proposal stays open). A move that lands
  after that is put back by the next sync run like any rename inside the
  folder; it is not watched for a late landing. Accepting is an `adopt`
  entry, finished by recovery from the reservation on.

After an index rebuild, recovery and every sync run re-file each `edited`
row without an open store proposal from its saved observation.

**Status** (`Mirror::status`, the admin tool `store_status`): access
(`writable`, `unavailable`, `not_owner`, `unclaimed`, `seeding`, `detached`)
and why,
whether the store answered, the generation of the claim, the last sync, a
pause, a halted client, the direct edits and new objects waiting (page,
proposal, editors, `new_object`),
the problem list (problem and missing pages with their reason), the first
copy's progress while it runs (`seeding: {done, total, stopped?}`), and the
last run's ignored counts, notices and folder problems, and the originals
(`originals: {files, changed, deleted, moved, notices}`, §Original files). In
English; the product translates.

### Original files

A document instance (`backend: document`) keeps the uploaded file as its
retained blob. For the kinds listed in `ESCUREL_MIRROR_ORIGINAL_KINDS`
(comma list, default empty: no originals, behaviour as before) the mirror
writes that file to the remote store too, so the customer's folder holds the
document people uploaded next to the pages. The page itself
(`markdown/instances/<kind>/doc-<hash>.md`) stays local: a kind listed in
both `ESCUREL_MIRROR_KINDS` and `ESCUREL_MIRROR_ORIGINAL_KINDS` is refused at
start (by the configuration, and by `Mirror::open` for any embedder).

- **Store first.** `/ingest/upload` and `ingest_upload` write the original
  after the caller's rights are checked and a reused idempotency key
  (`event_id`) was checked, and before the ingest event is recorded: an
  upload the store refuses records no event and keeps no document, and a
  refused reuse of a key writes nothing. This is the only place an original
  is written. What the mirror can tell without asking the store (the size, a
  store known to be down, not writable) is refused before the bytes are
  deposited; a refusal found while writing (the names taken, the store not
  answering) leaves the deposited inbox blob behind, unreferenced (inbox
  blobs are content-addressed and shared, so it is not removed; the repeated
  upload reuses it). A document that exists already (kept before the switch,
  or a retried failed extraction of one) gets no original, so its retry
  does not depend on the store. Refusals:
  above `ESCUREL_MIRROR_MAX_FILE_BYTES` → 413 `store_file_too_large` (with
  `max_bytes`); unreachable, breaker open, not the owner, unclaimed, seeding
  or detached → 503 `store_unavailable` (`retryable: true`); the name and its
  second name taken by other files, or a write of the page in flight → 409
  `store_changed`; any other failure → 500 `store_original_failed`. The MCP
  tool returns the same codes in `issues[].code`. An upload by `/ingest`
  (a blob already in the inbox) is checked the same way before processing.
- **Path.** `originals/<name>`: the upload's title, else the instance id,
  with `/`, `\`, control characters and the store's forbidden characters
  replaced, trailing dots trimmed, at most 120 characters (the extension
  kept), and the extension of its media type added when it has none (a
  Graph library derives the type from it). A different file at that path
  moves the original to `originals/<stem> (<first 8 hex digits of its
  SHA-256>).<ext>`. A file with exactly these bytes is taken as the
  original only when the journal shows our own write to that path (this
  write's reply was lost, or an earlier attempt of the same page's original
  landed late), so nothing of ours is copied twice; the same bytes put
  there by someone else are not taken, and the second name is used. A file
  recorded as the original of another page is never taken: one file is the
  original of one page only, checked again under the write gate when the
  row is recorded, so a notice always belongs to one page. Both names taken
  by other files: refused as above.
- **Journalled.** One journal entry (`operation` `original`) per write:
  reserved under the write gate, created without a lock (Drive: in the
  `originals` sub-folder, made when missing, with the media type; Graph: a
  simple upload or an upload session), finalised under the gate into the
  **originals table** (`page_id`, `blob_id`, `remote_id`, `remote_path`,
  `version`, `sha256`, `size`, `content_type`, `created_ms`, and the notice
  columns). The entry carries no bytes; the blob is in the working copy's
  inbox until the document is kept. Recovery looks at the entry's path: our
  bytes there are recorded (also when the write landed after it was given
  up, within the day an abandoned entry is kept); the file a finished write
  made (`result_id`), edited since, is recorded at the version we wrote, so
  the next sync run raises the edit as a notice; no file abandons the
  entry, someone else's file abandons it for good. So a crash at any step
  leaves no file or one recorded file. A crash after the row is recorded
  and before the document is kept leaves the file recorded and no page:
  the repeated upload finds the row and keeps the document without a second
  file; without one the file stays in the folder. The same holds when the
  extraction itself fails with an error after the original was written. The
  same bytes uploaded again for the same page write nothing.
- **Changes in the store** are **notices**, never proposals, and nothing is
  written back: the working copy's original stays in force. Each sync run
  checks the recorded originals in the change feed (all of them on a full
  listing): another version → `changed`; gone or trashed → `deleted`;
  another path, inside the folder or out of it → `moved` (with the new path
  when it is inside). `store_status.originals` has the counts and the first
  50 notices (`page_id`, `remote_path`, `notice`, `path`, `since_ms`); a
  run's report lists the pages it noted (`originals`). A notice clears by
  itself when the file is back to the recorded bytes at the recorded path,
  or with the admin tool `store_original_ack { page_id }`. Acknowledging
  reads the file again and takes the store's state at that moment: a file
  that is gone or outside the folder is no longer tracked, a moved one is
  tracked at its new path, a changed one at its newest version (a client's
  marker for a version it did not hash is never kept as the hash). It
  answers `store_unavailable` when the store cannot be read and
  `store_changed` when the row changed meanwhile; the notice then stays. Unknown files under
  `originals/` are ignored and counted (`ignored.originals`).
- **Not done.** Archiving or deleting the document page leaves its original
  in the folder; the mirror never deletes a file in the store. The first
  copy copies pages only (below). `store-check` and the start probe do
  not look at `originals/`.

### Store down

Reading and searching never depend on the remote store. After
`MirrorOptions::breaker_after` (3) writes in a row found it unreachable, the
**breaker** opens: every change of a mirrored page is refused at once with
`store_unavailable`, workshop entries and decisions included, until a sync
run reaches the store (the marker is read) and closes it.

### Ownership, start check, adopt, take over, detach

Each deployment has a random **instance id** in
`ESCUREL_MIRROR_INSTANCE_FILE` (`<data dir>/mirror-instance-id` by default,
mode 600), outside every tenant directory and so outside the backup bundle.
The folder holds an **ownership marker** (`escurel-owner.json`: instance id,
generation), claimed with a conditional write before recovery, probes or
sync, read again on each sync run and before a write when it was last found
ours more than a minute ago. Every claim takes a new generation, so of two
processes with the same instance id (a copy restored with its instance
file) only the later one stays owner. A marker above 4 KiB is not read and
counts as foreign. When the marker is gone and the folder shows files,
someone removed it (`not_owner`); when it shows nothing, the account lost
access (`unavailable`). A marker that names another instance, a higher
generation, or is gone makes the mirror read only (`not_owner`). A restored
copy of a system therefore finds a foreign owner and writes nothing.

The **start check** (`Mirror::start`, at boot before recovery): the remote
store's `target()` is the one the ledger was written for; the marker is ours
(claimed again), or, at a first start, the folder is empty and the marker is
created; then a **probe** in `escurel-probe/` creates a test file, reads it
back, replaces it if unchanged, is refused when replacing an old version,
moves it by id and deletes it (leftovers of a probe a killed process left are
removed first). Wrong credentials, a different target, or a store that
applies a write conditional on an old version **stop the start**
(`ESCUREL_MIRROR_REMOTE` refused). The probe's file has a random name. A
store that is only unreachable starts
**read only** when a ledger exists (and not at all at a first start); the
sync job runs the whole start check again once it answers. A first start
with files in the folder starts read only (`unclaimed`) until an operator
adopts it. Recovery runs only once the folder is ours.

**First copy into an empty folder.** A first start (no ledger) that finds the
folder empty (only the mirror's own files) while the working copy holds
mirrored pages records the intent of a copy (`seeding`, the number of pages)
in the store row **before** it creates the marker, and keeps it when it
records the claim. A row with the intent and no claim still counts as a first
start (also for `store_adopt`, which clears the intent: an adopted folder is
taken in, not copied into). A first start that is refused (another deployment
claimed the folder at the same time, or owns it) or finds files in the folder
clears the intent, and so does a take-over of a folder for which no claim was
recorded: no copy goes into a folder that is not the one claimed empty. A start that finds the marker ours and no claim recorded (a crash or a
lost reply between the create and recording) takes the intent over, or works
it out again from the working copy, so the pages are copied either way. The
gateway listens at once (`/readyz` does not wait); the access is `seeding`
(with `done`, `total` and, once stopped, why): reading and searching go on,
every change of a mirrored page is refused. In the background the copy reads
the marker (the folder must still be ours); then, for each mirrored page
without a ledger row, it looks at the marker again (its version; a full read
when it changed) and stops at once, writing nothing more, when the folder is
not ours any more (`not_owner`); it encodes the page with the codec, creates
its file, reads it back and compares the SHA-256 with the encoded bytes, and
records the ledger row in step. A file already at the path (a copy killed between
creating and recording) is recorded when its newest version holds exactly
the encoded bytes; anything else there stops the copy with the reason (kept
in the store row and shown in the access and in `store_status`), until it is
removed. The reason says whether the file looks like a leftover of an earlier
copy or was saved by somebody else (the folder may be in use: choose an empty
folder, or detach and adopt this one, rather than removing their file). The
copy ends only when the pages listed again from the working copy (outside
the write gate) all have a ledger row, checked under the gate with no write
in flight: while the copy runs a mirrored page changes only through the
mirror's own write sequence, which records a ledger row, so the ledger is the
change signal. Pages that came in during the copy are copied in a further
round (at most five; then the copy stops, naming them, and the next sync run
resumes it), and `seed_total` follows the list. A page the working copy lists
but cannot read stops the copy with its name. A resumed copy lists the folder
first: files this deployment did not write (not its own, not in the ledger,
not at the path of a page still to copy), as after a take-over of a folder
another deployment used meanwhile, stop it with a pointer to detaching and
adopting; nothing is written next to them. Then `seeding` is
cleared, the change token dropped (the next sync run lists in full) and the
mirror becomes writable. The copy covers exactly what the mirror scope covers
for normal writes: every page at `<kind>/<id>.md` of a mirrored kind,
archived pages included (they stay at their path); pack-layer pages and
branch overlays (`@` in the name) are never mirrored.
The copy and the sync job never run at the same time: while `seeding` is set,
every sync run resumes the copy instead of syncing (after the start check
again, when the remote store was not reachable at start), and `store_seed`
resumes it at once; a second copy or a sync run during one answers that a
copy is in progress, and adopt and take-over wait for it. Once a copy finished,
the folder was adopted, or it was claimed empty while the working copy held
no page, no first copy is owed any more (`seed_settled` in the store row): a
page without a ledger row then has no file on purpose (a deletion accepted
from the store) or gets one with its next write. `store_seed` starts a copy
for a deployment that claimed its folder before first copies existed (not
settled): it copies the mirrored pages without a ledger row, when the folder
holds only the mirror's own files and files the ledger records. It records
the intent and switches the access to `seeding` together, under the write
gate, and only while no write is in flight (otherwise it changes nothing and
says to try again; the retry copies what is still missing). Its answer carries
`skipped` with the reason when it copied nothing: no copy owed (`finished`
true), or none possible (not ours, unclaimed, unavailable, a write in
flight). Only pages are copied: original files kept before the mirror was
attached stay local, and only originals uploaded after the switch are in the
store. Files the originals table records count as recorded, so they never
keep a first copy from starting.

**Checking a folder before switching to it** (`escurel-server store-check`).
A deployment tool asks the binary, with the same `ESCUREL_MIRROR_*`
environment, whether the folder is usable before it switches a deployment to
it. The check builds the store client only: no tenant data directory, no
ledger, no claim. It lists the folder, reads the marker and compares it with
the instance id in `ESCUREL_MIRROR_INSTANCE_FILE` (a missing file: no
instance yet), and runs the probe above in `escurel-probe/` under a random
name (removing only the file it created, recognised by its id, also when it
fails part-way). It prints exactly one JSON line,
`{"ok", "target", "folder", "foreign_files", "probe", "code", "message"}`:
`folder` is `empty`, `ours` (the marker names this instance id; the check
cannot tell a restored copy with the same instance file from the original),
`other_owner` (any marker not naming this instance), `foreign_files` (files
and no marker) or `unknown` (not listed); for `other_owner` and
`foreign_files` the probe is skipped, so the check never writes into a folder
it would not use; `probe` `passed`, `failed` or `skipped`; `code` `ready`,
`other_owner`, `foreign_files`, `store_unavailable`, `store_refused`,
`probe_failed`, or `config` / `usage`; `message` is written for an end user.
Exit 0 when the folder is empty or ours and the probe passed, 1 otherwise, 2
for a usage or configuration error.

- **Adopt** (`store_adopt`, only without a ledger, or to finish an
  adoption that stopped part-way: the mirror stays `unclaimed` until it is
  done, and files already taken in are skipped): claim, probe, take the
  token, list the folder, and take every file of a mirrored page into the
  ledger: equal to the working copy (after decoding) → in step; different →
  a store proposal (nothing is accepted silently); a page the working copy
  does not have, or an unreadable file → problem.
- **Take over** (`store_take_over`, `confirm_stopped: true`): the marker gets
  this instance and the next generation, conditional on the version read;
  the probe runs. The other deployment's next sync or write finds the marker
  changed and stops. Its process must be stopped: an upload session it
  issued before may still commit (not tested).
- **Detach** (`store_detach`, `confirm: "detach"`): only when no page is
  edited, a problem or missing and no write is unfinished. From the check
  on every change is refused and no sync run starts; a failure puts the
  access back. The marker is
  deleted, the ledger, journal and store row are cleared, and every change
  of a mirrored page is refused until the gateway restarts without the
  mirror. The files stay in the folder, the original files too; the originals
  table is cleared and nothing is deleted in the store. Detaching is allowed while a first
  copy is unfinished (stopped or stuck), so the owner can go back to
  hosted: the folder then holds the pages copied so far and no marker, and
  must be emptied or adopted before the next attach (a start finds files
  and stays `unclaimed`).

The store row (`store` table of the ledger database) holds the target, the
instance id and generation, the marker's id and version, the change token,
the last sync and its report, and a pause.

**Clients.** A URL that carries tokens, assertions or document bytes (the
drive API base, the key file's `token_uri`, the Graph and login URLs, a
Graph upload URL) must be `https` (plain `http` only to a loopback test
server), and a private key file readable by other users is refused (mode
600). Graph `delta` replies may leave `parentReference.path` out (a live
library measured on 2026-12-05 did carry it): a changed file without one is
read by id for its path, and the folder is listed by `children`; a folder
that does not exist yet lists as empty (Graph answers 404). The shared-drive
client sends `Content-Length: 0` on its body-less `trash` call (the service
answers 411 otherwise).
The fenced-fields codec compares an indented code block byte for byte.

**Tests.** `crates/escurel-mirror/tests/sync.rs` runs these rules against
the fake (with dropped futures at `sync-observed`, `sync-noted`,
`marker-claimed` and `probe-created`; the first copy with a file created and
not recorded, a lost reply to the marker's create, a takeover in the middle
of the copy, a foreign file at a page's path, a store that refuses, a copy
started on request for a folder claimed empty before), the
first copy against both store clients, and the edit, metadata, deletion,
reformatting, rename and new-object cases against both store clients and
their local test servers. `mirror_sigkill.rs` kills the real server with
`kill -9` inside the sync job (`sync-observed`, `sync-noted`), during
`store_restore_page`, accepting and rejecting an archive proposal,
accepting and rejecting a proposal for a new object, after a write whose
version slipped (recovery finds our bytes above the slipped version,
finalises ours, files the slipped one and keeps the halt), and in the start
probe (`marker-claimed`, `probe-created`; the next start serves writes and
leaves no probe file), between creating the marker and recording the claim at
a first start with pages (`marker-created`; the next start still copies them),
and in the first copy right after a file was created (`seed-created`; the next
start records that file, copies the rest and serves writes). `crates/escurel-mirror/tests/check.rs` and `store_check_cmd.rs` run
the folder check against the fake (through the binary) and both clients'
local test servers; `mirror_sync.rs` covers who may restore a page and the
identity directory. The live tests of both clients
(`crates/escurel-storage/tests/remote_{graph,drive}_live.rs`, run together by
`scripts/remote-store-live.sh`) stay ignored without credentials; they cover
conditional writes, versions, the change feed, a rename by id and the start
probe, and a binary original above 5 MB written into `originals/`.
`crates/escurel-mirror/tests/originals.rs` runs the original files against the
fake (a repeated upload, a taken name, refusals, a lost reply, a late commit,
dropped futures at `after-reserve`, `after-remote` and `original-recorded`,
edits, deletions and renames as notices, acknowledging, detach) and against
both clients' local test servers; `mirror_originals.rs` runs them through
the gateway (`/ingest/upload` and `ingest_upload` refusals, `store_status`,
`store_original_ack`, originals kept before the switch, no listed kinds);
`mirror_sigkill.rs` kills an upload at `after-reserve`, `remote-before-apply`,
`remote-after-apply`, `after-remote` and `original-recorded` (one file,
recorded, the repeated upload keeps the document).

## Instance backends — storage & indexing

Instance backends (markdown | `sql_view` | `document`, plus the `rows` and remote `openapi`/`mcp` modes) are
plain modules in `escurel-index::backend`, reached by probe from the server's read tools; there is no
dispatcher trait (the planned `InstanceBackend`/`BackendRegistry` seam was never wired and was deleted).
The indexer's read/search/write methods stay put. Markdown is bit-identical to pre-feature behaviour.

**`sql_view`.** `create_instance` runs under the per-tenant write lock:
`INSTALL`/`LOAD` the connector, `ATTACH … (READ_ONLY)` (the engine rejects
write-back — no app-level enforcement needed), `CREATE VIEW vw_<deterministic>`,
then a `SELECT … LIMIT 0` to capture a `source_schema_fingerprint` stored in the
overlay's `backend_ref`. Secrets resolve from the `external_credentials` table
(DuckDB `CREATE SECRET`), never from markdown. `rebuild` re-`ATTACH`es +
re-`CREATE VIEW`s from each `backend_ref`; `validate_bindings` re-probes and
fingerprint-compares, marking drift `binding_degraded` (reads fail closed).
Only `vw_`-prefixed managed views are ever projected, and source identifiers /
`filter` fragments pass injection guards. ERPL is unsigned, so its connection is
opened with `allow_unsigned_extensions` **only** behind an admin opt-in.

**`document`.** `LaneStore` gains a content-addressed area —
`put_blob(tenant, body, max_bytes) -> BlobId(sha256)`, `put_inbox_blob`,
`get_blob`, `get_inbox_blob`, `promote_inbox_blob`, `delete_blob`,
`list_blobs` (default-impl'd on the trait over read/write/list, so `FsStore`
+ S3 get them for free) — backing `blobs/` and `blobs/inbox/`. `max_bytes`
is the per-blob size quota (oversize bodies are rejected before any write);
`delete_blob` is used by `rebuild` to reclaim orphan blobs. Ingestion is two-phase to keep the write lock
short: the `DocumentIngestWorker` **extracts off the lock** (an `Extractor`:
`PlainTextExtractor` for `text/*`; `KreuzbergExtractor` for PDF/DOCX/PPTX/XLSX,
compiled in by default — see [platform.md](platform.md)), then **materialises
under a brief lock** — chunks become N `blocks` rows under one `page_id`,
embedded via the `Embedder`, structurally identical to a markdown
page-with-blocks for retrieval/ACL. A `DocumentProcessor` seam lets a future
LLM-driven processor swap in without touching intake/materialise (v1 is
deterministic). `rebuild` re-extracts → re-chunks → re-embeds from the retained
blob; the FTS reindex is debounced/batched (dense HNSW is live on append, only
BM25 lags).

## DuckLake storage backend (writer/reader replicas)

Shipped feature ([ADR-0009](../adr/0009-ducklake-postgres-catalog.md),
design summary [`docs/notes/2026-07-18-ducklake-architecture.md`](../notes/2026-07-18-ducklake-architecture.md)) —
distinct from the read-only `external.ducklake` origin-axis concept above,
which remains unimplemented. This backend lets the derived index (the
"single per-tenant DuckDB store" described earlier in this doc) run as
stateless read replicas sharing one corpus, instead of one single-writer
DuckDB file.

Selected via `ESCUREL_INDEX_BACKEND=single-file` (default, today's
behaviour, byte-identical) or `ducklake`. When `ducklake`,
`ESCUREL_ROLE=writer` (default) keeps a local single-file DuckDB as before
and additionally attaches a DuckLake catalog — Postgres for metadata
(`ESCUREL_DUCKLAKE_CATALOG_DSN`), Parquet on GCS/S3/local dir for data
(`ESCUREL_DUCKLAKE_DATA_PATH`) — to publish snapshots on demand or on a
timer. `ESCUREL_ROLE=reader` has **no local DuckDB file**: it adopts the
latest published snapshot into an in-memory DuckDB at boot and polls for
new ones every `ESCUREL_SNAPSHOT_REFRESH_SECS` (default 30s), hot-swapping
the serving `Indexer` with no restart and no torn in-flight requests.

**`ESCUREL_ROLE=writer` is single-instance, and enforced.** Two writers
against one catalog each publish their own snapshot of the whole lake and
prune parquet the other just committed — acknowledged writes silently
disappear over the following minutes (#371). A writer therefore takes a
**single-writer lease** at boot: a Postgres advisory lock on the catalog
database, held on a dedicated session for the process lifetime. A second
writer finding it held fails its boot loudly; the lock releases with the
holder's session (clean stop or crash alike), so the Kamal STOP-FIRST
redeploy hands over without operator action. `ESCUREL_WRITER_LEASE=off`
disables the guard for operators who guarantee a single writer some other
way (the lease client speaks plain TCP, so a TLS-only catalog needs
this). HA is one writer + N readers, never N writers.

`pages`/`links`/`blocks` (+ the `group_members`/`external_endpoints`/
`pack_subscriptions` registries) are the shared corpus mirrored into the
lake; `external_credentials` never leaves the writer. Three per-user data
classes that need strong consistency instead of eventual — `chat_messages`,
`events`, and `crdt_ops`/`crdt_snapshots` — are re-homed to shared Postgres
tables in the same Cloud SQL database (`chat_pg`/`events_pg`/`crdt_pg`),
attached **read-write** from every replica including readers; see the
design note for the full per-table breakdown and the CRDT scope boundary
(durable storage is shared across replicas; live cross-replica session
failover is not).

### Routing chat and events to the lake instead

`chat_messages` and `events` can each be pointed at a table in the **lake**
rather than the catalog's database — `ESCUREL_CHAT_BACKEND` /
`ESCUREL_EVENTS_BACKEND` = `postgres` (default) | `ducklake`, set
independently. The surface, row shape, ordering (`(ts, msg_id)` with ULID
tiebreakers) and cursor format are identical; only where the payload
physically lives changes. That matters when the catalog and the object
store fall under different data-residency rules: on the lake, the payload
follows `DATA_PATH`.

`crdt_ops`/`crdt_snapshots` have no lake variant and stay on Postgres.

Three properties the Postgres tables get from the schema, and how the lake
variant keeps them (all measured — see
`docs/notes/discovered/2026-07-25-ducklake-multiwriter-and-compaction.md`):

- **Every replica writes.** The lake is attached a SECOND time, read-write,
  under its own alias, alongside the corpus attach — which stays
  `READ_ONLY` on a reader. Concurrent read-write attaches from independent
  processes lose no writes. So readers still serve `append_message` /
  `capture_event`, exactly as with the Postgres variant.
- **Cross-replica read-your-writes.** Appends commit per call, so a
  separate replica sees a row immediately — no publish/adopt cycle. This is
  why appends are NOT batched into a flush window: batching would have cut
  the file count but delayed visibility by the flush interval, breaking the
  property the surface exists to provide.
- **`capture_event` idempotency.** DuckLake enforces no PRIMARY KEY and has
  no `ON CONFLICT`, so first-writer-wins is enforced by an anti-join in the
  INSERT instead. Note this is weaker than a PK: two *simultaneous*
  captures of one id could both insert. The runner's own SQLite ledger is
  what makes exactly-one-run-per-event a hard invariant.

**The cost, stated plainly.** Data inlining must stay off (inlined rows
live in the catalog, which defeats the point), so **every append writes its
own Parquet object**. ducklake's own compaction calls
(`ducklake_merge_adjacent_files`, `ducklake_rewrite_data_files`, both
overloads) are silent no-ops on this shape. What works is the pattern
`publish_lake` already uses for the corpus — `CREATE OR REPLACE TABLE t AS
SELECT * FROM t` — followed by snapshot expiry and cleanup, which is what
actually frees the superseded objects. Measured: 40 files → 41 after the
rewrite → **1** after GC.

The publish task runs that pair periodically. Because it is what bounds
object growth, a lake-backed surface makes the task non-optional: when
`ESCUREL_SNAPSHOT_PUBLISH_SECS` is unset it defaults to **300s** instead of
staying disabled. An **explicit `0` still disables it** — the operator's
retention math (`ESCUREL_SNAPSHOT_KEEP × interval`) is never overridden
silently; the server logs a warning that appends will not be compacted.

**Volume ceiling.** Object count between compactions is
*(compaction interval × append rate)*; at the documented 120 writes/min
per-tenant quota and the 300s default, that is ≤ ~600 objects. Compaction
itself is O(rows) — it rewrites the whole table — so *retention*
(`delete_chat_history(before_ts)`) is what bounds compaction cost, and the
interval is the knob trading object count against rewrite volume. A
deployment with a chat firehose, or one that never prunes history, should
stay on the Postgres variant: the spec's answer for multi-million-row event
volume is still an external read-only lake attached for the origin axis,
not this operational table.

## DuckDB schema

```sql
-- Pages: one row per markdown file.
CREATE TABLE pages (
  page_id        VARCHAR PRIMARY KEY,    -- ULID
  slug           VARCHAR,                 -- mutable, indexed but not unique
  skill          VARCHAR NOT NULL,
  page_type      VARCHAR NOT NULL,       -- 'skill' | 'instance' (the wire and frontmatter say `kind`/`page_kind`; this derived-index column keeps its name)
  frontmatter    JSON NOT NULL,
  body_hash      VARCHAR NOT NULL,       -- WHAT changed (audit); see last_written_by for WHO
  at_ts          TIMESTAMP,              -- mirrored from frontmatter.at (NULL for non-events)
  last_written_by VARCHAR,               -- server-stamped principal of the LAST write (#357/CR-6);
                                         -- the verified token subject, never a caller-supplied
                                         -- field. NULL for pages last written before the column
                                         -- existed. Read back via `expand.page.last_written_by`.
  created_at     TIMESTAMP NOT NULL,
  updated_at     TIMESTAMP NOT NULL
);
CREATE INDEX pages_slug      ON pages(slug);
CREATE INDEX pages_skill     ON pages(skill);
CREATE INDEX pages_skill_at  ON pages(skill, at_ts);   -- event-log scan support

-- Links: one row per wikilink occurrence.
CREATE TABLE links (
  src_page     VARCHAR NOT NULL,
  src_anchor   VARCHAR,
  src_field    VARCHAR,                  -- `frontmatter.<key>` if the link came from a frontmatter value; NULL for body links
  dst_page     VARCHAR NOT NULL,
  dst_anchor   VARCHAR,
  link_skill   VARCHAR NOT NULL,         -- the skill segment of the typed link
  link_version VARCHAR,                  -- the @version segment (NULL if unpinned)
  -- dst_anchor is NOT NULL DEFAULT '' in the live schema: DuckDB
  -- primary keys forbid NULL columns, so "no anchor" is stored as ''
  -- and readers project it back to NULL.
  PRIMARY KEY (src_page, src_anchor, dst_page, dst_anchor, link_skill)
);
CREATE INDEX links_dst_skill ON links(dst_page, link_skill);   -- backlinks
CREATE INDEX links_src_skill ON links(src_page, link_skill);   -- forward links

-- Blocks: one row per markdown block.
CREATE TABLE blocks (
  block_id    VARCHAR PRIMARY KEY,        -- "<page_id>:<anchor>"
  page_id     VARCHAR NOT NULL,
  anchor      VARCHAR,
  ordinal     INT,
  body        VARCHAR NOT NULL,           -- the block's markdown text, VERBATIM (display + provenance)
  context     VARCHAR,                    -- structural situating prefix "[title › headings › p.N]" (GH #216);
                                          -- concatenated with body only at embed/FTS/rerank time; NULL for
                                          -- ordinary page blocks and contextualize=off
  dense_vec   FLOAT[768],                 -- EmbeddingGemma default; vss HNSW-indexed; embeds context+"\n"+body
  -- denormalised for filtered retrieval (single-SQL push-down):
  skill       VARCHAR,
  page_type   VARCHAR,
  at_ts       TIMESTAMP                   -- mirrored from frontmatter.at if present
);
CREATE INDEX blocks_page    ON blocks(page_id);
CREATE INDEX blocks_skill   ON blocks(skill);
CREATE INDEX blocks_at      ON blocks(at_ts);

-- vss + fts indexes are created via extension DDL after the table:
INSTALL vss; LOAD vss;
CREATE INDEX hnsw_blocks_vec ON blocks USING HNSW (dense_vec)
  WITH (metric = 'cosine', ef_construction = 128, ef_search = 64, M = 16);
INSTALL fts; LOAD fts;
PRAGMA create_fts_index('blocks', 'block_id', 'body', 'context',
                        stemmer = 'porter', stopwords = 'english',
                        ignore = '(\.|[^a-z])+', lower = 1);
```

Beyond the tables above, later migrations add a few additive tables
this section does not detail: `chat_messages`, `group_members`,
`external_credentials`, and `external_endpoints`.

### Write attribution

`pages.last_written_by` and `crdt_ops.principal` (escurel#357 / CR-6) are
**server-owned**: the gateway writes the subject it verified on the call and
ignores every caller-supplied field of any name, exactly as `capture_event`
does for `events.provenance.captured_by`. A caller cannot assert its own
authorship on any of the three.

Both columns are **NULLable**, deliberately. They are added to already-
populated tables via `ADD COLUMN IF NOT EXISTS`, which `NOT NULL` forbids;
and a `NOT NULL DEFAULT '<sentinel>'` would attribute every historical row
to a principal that did not write it. NULL means "written before the gateway
recorded who", which is the truth.

`last_written_by` is last-writer-wins, like `updated_at` — it is not a
history. It survives `rebuild`, which re-derives `pages` from the markdown
lane: the lane stores content and no principal, so the rebuild carries the
recorded writer across the truncate rather than blanking every page. A
per-write history (the issue's "fuller" shape — a separate write-audit
table) is not built.

The `at_ts` column on `pages` plus the `pages_skill_at`
composite index is the event-log scan support:
`list_instances('meeting', filter={at: {">=": "2026-04-01"}},
order_by='at desc')` becomes `SELECT * FROM pages WHERE
skill='meeting' AND at_ts >= '2026-04-01' ORDER BY at_ts DESC
LIMIT 50` — index-served, sub-millisecond even at 100 k event
instances per skill.

The denormalised `skill`, `page_type` and `at_ts` columns on
`blocks` make filtered vector search a single SQL statement:
a query of the form "return the top-10 closest blocks to vector V
whose skill is `meeting` and whose `at_ts` is at least 2026-04-01"
expresses as one SQL with a `vss_search()` call against `dense_vec`
joined with the relational predicates.

Every other filterable frontmatter key (`status`, `tier`, `risk`,
etc.) is matched directly over the canonical `pages.frontmatter`
JSON — `list_instances` filters with
`json_extract_string(frontmatter, '$.<key>') = ?` rather than
consulting a separate index. This needs no schema migration when a
new skill adds a new field, at the cost of a scan over the
`skill`-filtered `pages` rows rather than an index seek.

## CRDT persistence

The Loro engine — the in-memory adapter and `LiveDoc` actor —
persists into two DuckDB tables that share the per-tenant store
and the per-write transaction:

```sql
CREATE TABLE crdt_ops (
  page_id       VARCHAR NOT NULL,
  op_id         VARCHAR NOT NULL,        -- Loro op id (HLC-ordered)
  hlc           BIGINT NOT NULL,         -- the HLC value for monotonic sort
  parent_op_id  VARCHAR,                 -- chain parent (NULL for genesis)
  op_bytes      BLOB NOT NULL,           -- raw Loro op
  applied_at    TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  principal     VARCHAR,                 -- server-stamped author of THIS op (#357/CR-6).
                                         -- NOT the Loro peer id inside op_bytes: a peer id
                                         -- identifies a device, so two people editing from one
                                         -- browser tab share it. Read back via `list_op_authors`.
  PRIMARY KEY (page_id, op_id)
);
CREATE INDEX crdt_ops_page_hlc ON crdt_ops(page_id, hlc);

CREATE TABLE crdt_snapshots (
  page_id        VARCHAR NOT NULL,
  snapshot_hlc   BIGINT NOT NULL,        -- the HLC at which the snapshot was taken
  snapshot_bytes BLOB NOT NULL,          -- raw Loro export_snapshot
  taken_at       TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (page_id, snapshot_hlc)
);

-- events: the global inbox / event store (M7 — Event-sourcing surface).
-- An event is the dynamic input; `label_skill` links to the SKILL that
-- knows how to process it, `instance_page_id` to the INSTANCE it belongs
-- to once an (external) agent has processed it. `status='inbox'` until
-- assigned. Events are NOT pages and are not in the `links` graph; their
-- surface is capture_event / list_inbox / list_events / assign_event.
--
-- `kind` splits work from bookkeeping: a 'user' event is the above; a
-- 'system' event is written by the runner or the gateway ABOUT a run
-- (`escurel:run`, `escurel:review`, …), skips the inbox (captured with a
-- target page it is stored 'processed' at once) and is hidden from the
-- list surfaces unless asked (`include_system`). `root_event_id` / `run_id`
-- are promoted from `provenance.runner` so a lineage ("everything under
-- root event E1") and a run's own events are one indexed equality each; a
-- user event is its own root. Existing files gain the three columns via
-- `Migrator::ensure_events_lineage` (0016; presence-checked + CHECKPOINTed,
-- see docs/notes/discovered/2026-09-16-alter-on-a-defaulted-table-poisons-the-wal.md).
CREATE TABLE events (
  event_id          VARCHAR PRIMARY KEY,
  at_ts             TIMESTAMP,                        -- event time (`at` is a DuckDB keyword)
  source            VARCHAR NOT NULL DEFAULT '',      -- ingest source, e.g. gmail / meet
  mime              VARCHAR NOT NULL DEFAULT '',      -- content type, e.g. message/rfc822
  label_skill       VARCHAR NOT NULL DEFAULT '',      -- skill id: how to process this event type
  instance_page_id  VARCHAR,                          -- assigned instance (NULL = inbox)
  status            VARCHAR NOT NULL DEFAULT 'inbox', -- 'inbox' | 'processed'
  title             VARCHAR NOT NULL DEFAULT '',
  body              VARCHAR NOT NULL DEFAULT '',
  provenance        JSON,
  created_at        TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
  kind              VARCHAR DEFAULT 'user',           -- 'user' (work) | 'system' (run bookkeeping)
  root_event_id     VARCHAR,                          -- lineage root (a user event is its own)
  run_id            VARCHAR,                          -- the run a system event belongs to
  seq               BIGINT                            -- ingestion position: label / lineage / run listings page by it (H3)
);
CREATE INDEX events_status_at   ON events(status, at_ts);          -- the inbox view
CREATE INDEX events_instance_at ON events(instance_page_id, at_ts);-- an instance's event history
CREATE INDEX events_root_at     ON events(root_event_id, at_ts);   -- a lineage tree
CREATE INDEX events_run_at      ON events(run_id, at_ts);          -- a run's own events
CREATE INDEX events_seq         ON events(seq);                     -- tail order (0018_events_seq.sql)

-- One row per /mcp call made with a run-bound bearer (0019_run_tool_calls.sql;
-- workbench backend P3-1). Sizes only, never payloads. Local DuckDB only.
CREATE TABLE run_tool_calls (
  seq             BIGINT PRIMARY KEY,                -- ingestion order, the cursor
  run_id          VARCHAR NOT NULL,
  root_event_id   VARCHAR,
  tool            VARCHAR NOT NULL,
  status          VARCHAR NOT NULL,                  -- 'ok' | 'error'
  error_code      VARCHAR,
  duration_ms     DOUBLE NOT NULL,
  request_bytes   BIGINT NOT NULL DEFAULT 0,
  response_bytes  BIGINT NOT NULL DEFAULT 0,
  subject         VARCHAR NOT NULL DEFAULT '',
  at_ts           TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX run_tool_calls_run ON run_tool_calls(run_id, seq);
```

**Demo seeding (M7).** `seed_from_dir` (the `ESCUREL_SEED_DIR`
bootstrap) loads, alongside the markdown pages, two optional files in
the seed dir: `events.json` (an array of events captured into the inbox;
an entry with `status: "processed"` and an `instance` is also assigned
to that instance's event history) and `history.json` (an array of
`{page_id, states:[{taken_at, markdown}]}` CRDT snapshot timelines). Both
are idempotent (skipped if events/snapshots already exist), so the
demo's event stream + per-instance state history is real backend data,
not a frontend fixture.

The `LiveDoc` actor for a page is one Tokio task that accepts
ops from the open session(s), feeds them to the in-memory
Loro engine and on each accepted op runs a write transaction
that inserts the op row. The transaction is small (one row,
no index rebuild) and commits in under a millisecond on the
local FS backend.

Snapshots are taken on session close (`commit=true`) and
periodically during long-lived sessions (default every 256
ops or 60 s). After a snapshot inserts into `crdt_snapshots`,
the ops with `hlc <= snapshot.snapshot_hlc` for the same page
are eligible for compaction (see "Compaction" below).

**Query-time historical state (M7).** Beyond crash recovery,
`crdt_snapshots` is also a read-time API: `expand(page_id,
as_of = T)` loads the snapshot with the greatest `taken_at <=
T`, materializes its `"body"` text container back to markdown
(`escurel_crdt::body_from_snapshot`), and re-parses it —
returning the instance's frontmatter+body **as it was at T**
(the projection of its events up to T). A page with no snapshot
at-or-before T falls through to the current-state path (the
`at_ts` birth filter), so this is additive. Snapshot histories
can be authored server-side via `Indexer::seed_snapshot_history`
(deterministic Loro export, `escurel_crdt::snapshot_bytes_from_markdown`)
— how the demo gives an instance a real state-over-time history.

On server restart, opening a page that has CRDT rows replays
the latest `crdt_snapshots` row for the page, then any
`crdt_ops` rows with `hlc > snapshot_hlc`, yielding the exact
state at crash. If the markdown file on disk is *newer* than
the snapshot's reflected state (external edit happened), the
two-stage reconciler runs: snapshot wins for cited instances;
external edit wins for new pages and uncited pages.

CRDT state is *not* part of `tenant_export` — the canonical
markdown is. On import into a different server, all live
sessions reset to the markdown head. This is by design: CRDT
state is a runtime concern, not a corpus artefact.

## Event volume — scaling beyond ~1 M events

The single DuckDB store clears 100 k instances at typed-backlink
5.21 ms p95 and extrapolates to 1 M at ~13 ms p95 for the
backlink path. The vector + skill-filter path is targeted at
≤ 50 ms p95 at 100 k, pending the pre-deployment gate in
[`../adr/0001-duckdb-only-storage.md`](../adr/0001-duckdb-only-storage.md).
Above ~1 M events — multi-million-event corpora such as a
chat-message firehose or a CDC stream of CRM activity — the
recommended path is:

1. Author **one** `[[table::messages]]` skill instance whose
   body describes the schema and the `catalog`/`schema`/`name`
   fields.
2. Land the events in an external DuckLake (or Iceberg) table.
3. Attach the catalog read-only via `attach_external`.
4. Author one or more `[[query::*]]` instances that wrap
   typical timeline queries (`messages-for-customer`,
   `recent-incidents-affecting-project`).
5. Agents reach individual events through `run_stored_query`
   rather than through `list_instances`.

The origin-axis path is the volume escape hatch for events.
Markdown is reserved for the events that have curation or
authoring value (meetings, key decisions, postmortems); bulk
event streams stay where they came from. Both look identical
to the agent — the dispatcher hides the lane.

## Vector index maintenance (DuckIR)

The vector index on `blocks.dense_vec` (and `chat_messages`) is built
on **DuckDB 2.0.1** with the **DuckIR** community extension
(`INSTALL duckir FROM community; LOAD duckir;`, loaded offline-first
when pre-installed) using `CREATE INDEX … USING DUCKIR_VSS` whenever
`ESCUREL_INDEX_VECTOR=duckir` (the default) and a semantic embedder is
active (`Embedder::is_semantic()`). DuckIR replaced DuckDB's legacy
experimental `vss` HNSW extension (see
`docs/notes/discovered/2026-05-24-vss-hnsw-experimental-persistence.md`):
it supports transactional persistence across delete+insert page updates
and restarts, plus native predicate pushdown. When running with the
`zero` embedder or `ESCUREL_INDEX_VECTOR=none`, vector indexing is
skipped cleanly and retrieval falls back to pure BM25 FTS
(`retrieval_mode: "fts_only"`).

### DuckIR persistence model

The DuckIR index lives inside the DuckDB file alongside the
`blocks` table. Opening an intact DuckDB file loads the existing index
as-is; the index is **not** reconstructed per open. After a crash
mid-write the DuckDB transaction is rolled back (no partial index
state), so on the next open the index is consistent with the
committed `blocks` rows without further work.

If the DuckDB file is missing or corrupt while the canonical markdown
is intact on the LaneStore — the cattle-node-loss or local self-heal
case — the server detects it on open and runs `rebuild` automatically
from canonical `markdown/` + `blobs/` before serving requests.

This recovery property is what makes the per-tenant / per-workspace
`escurel.duckdb` file *cattle* rather than *pet*: canonical markdown
is the source of truth, and the DuckDB file (including the DuckIR and
FTS indexes) is a rebuildable derivative.

## Compaction

DuckDB compaction is implicit (`CHECKPOINT` runs after the
write transaction completes); file rewrites happen during the
regular write path. A `compact_lanes` admin endpoint forces a
`CHECKPOINT` plus a `VACUUM` plus a `PRAGMA
hnsw_compact_index` for any tenant whose store size grows
above a configurable watermark. The `crdt_ops` table also
benefits from periodic truncation: ops older than the most
recent `crdt_snapshots` row for the same page are eligible
for deletion, controlled by `crdt.ops.retain_post_snapshot`
(default keep the most recent 1024 ops per page for one-step
replay margin).

For S3 backends, compaction also coalesces many small
DuckDB checkpoint files into fewer larger ones (vendored
behaviour).

## Crash recovery summary

| failure | recovery |
|---|---|
| Process killed or embedder failing before the markdown write | Nothing changed: the markdown and the index stay at the previous version, because parse, validation and embedding all run before the lane write |
| Process killed mid-transaction | DuckDB rolls back the transaction; pages, links, blocks (with vss/fts updates), crdt_ops all revert together. The markdown already holds the new version (it is written first), so the index is behind it until repaired as in the next row |
| Process killed after the markdown write, before the DuckDB commit | The lane holds the new markdown, the index the old rows (`body_hash` differs). `rebuild` reconciles from the markdown; a retried write that finds its bytes already in the lane re-indexes the page (`promote_draft`'s `already_applied` path) |
| Markdown rename(2) crashed mid-write | The pre-existing markdown is intact (`.tmp` orphans cleaned on startup) |
| External edit mid-session (live mode) | Two-stage reconciler: for cited pages the CRDT snapshot wins; for new or uncited pages the external edit wins |
| DuckDB file corruption (rare) | Auto-suspend tenant (`status: suspended_corrupt`); admin runs `rebuild --tenant <id>` to recreate from canonical markdown |
| `vss` or `fts` index corruption | `PRAGMA drop_index` plus rebuild — the index is derivable from `blocks.dense_vec` and `blocks.body` without re-embedding |
| S3 backend timeout | Local spool under `${ESCUREL_SERVER_DATA_DIR}/spool/<tenant>/` — **host-local, not synced to the LaneStore**; queue flushes on reconnect. On a host recreate the previous host's spool is lost; the markdown source-of-truth is preserved (a failed markdown write leaves the index at the previous version too, because the DuckDB transaction runs only after the markdown write succeeds; a store that stays unreachable through the retry budget answers the write with `store_unavailable`, see `protocol.md` §Error `data`), so recovery is a client re-submit |
| Cattle node destroyed; `escurel.duckdb` gone; markdown intact on LaneStore | First request to the tenant triggers automatic `rebuild` from canonical markdown on the LaneStore (~32 ms/page; ~32 s for 1000 pages); transparent to agent except for one-time first-request latency |

The two recovery primitives (`audit`, `rebuild`) are the full
playbook. Operators do not need to know the internal storage
mechanics to recover, and the playbook is bounded because there
is one index to reconcile.
