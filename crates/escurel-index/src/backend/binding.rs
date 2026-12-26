//! Parsing the per-skill `backend:` frontmatter block.
//!
//! A skill page MAY declare a `backend:` block selecting which backend materialises and reads its
//! instances. A skill with no `backend:` block — every skill in the corpus
//! today — defaults to [`BackendKind::Markdown`], so this is fully
//! backward-compatible (REQ-BK-01).
//!
//! PR-1 recognised only `kind: markdown`; PR-2 adds the `sql_view` arm and
//! its `source` / `project` / `search_text` configuration (REQ-SQL-01). The
//! `document` arm lands with its backend. Unknown kinds fall back to
//! markdown here (read-path lenience); the create/validate path rejects a
//! malformed binding with a typed `Issue` instead.

use std::collections::BTreeMap;

use super::BackendKind;

/// The parsed `backend:` block off a skill page's frontmatter.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BackendBinding {
    pub kind: BackendKind,
    /// Present (and `kind == SqlView`) when the skill declares a
    /// `backend.source` SQL-view binding (REQ-SQL-01).
    pub sql_view: Option<SqlViewBinding>,
    /// Present (and `kind == Document`) when the skill declares a
    /// `backend.accepts` document binding (REQ-DOC-01).
    pub document: Option<DocumentBinding>,
    /// Present (and `kind ∈ {OpenApi, Mcp}`) when the skill declares a live
    /// remote (proxy) backend — an `endpoint` + `read`/`write` op + `project`
    /// map (REQ-REMOTE-01). `None` for a remote kind whose block is missing
    /// required fields, so the create/validate path fails closed rather than
    /// the read path panicking (mirrors `sql_view`).
    pub remote: Option<RemoteBinding>,
    /// `sql_view` read cap: the maximum rows `expand` renders in the bounded
    /// projection (`backend.projection_limit`). `None` ⇒ the server default.
    pub projection_limit: Option<usize>,
    /// Present when a `sql_view` skill declares `instances: rows`: every ROW
    /// of the source relation is an instance (see [`RowsConfig`]).
    pub rows: Option<RowsConfig>,
}

/// `backend.instances: rows` (stage 3 of the OKF/knowledge program): one
/// instance per row of a `sql_view` source, instead of the whole relation
/// as ONE instance (`instances: view`, the default and today's behaviour).
///
/// The rows are VIRTUAL — no stored page per row. A row's identity is its
/// `key` column(s); the stored overlay page at the same page id (created
/// lazily by the first write, when `linked`) is the row's optional linked
/// markdown, merged into one instance on read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowsConfig {
    /// Identity column(s). More than one ⇒ a composite key, joined by `-`
    /// in declared order to form the instance id.
    pub key: Vec<String>,
    /// Whether a row may have a stored companion markdown page.
    pub linked: bool,
    /// Source columns the list filter may target (bound parameters only).
    pub filterable: Vec<String>,
    /// RESERVED for write-back (stage 4c); parsed, never acted on yet.
    pub writable_columns: Vec<String>,
    /// DISPLAY columns `search` may match besides the key and the `filterable:` ones (a customer
    /// name, say). Declared, never inferred: a column the skill did not list is never searched.
    pub searchable: Vec<String>,
}

/// Which remote-proxy protocol a `RemoteBinding` speaks. Mirrors the
/// `BackendKind` remote arms, kept local so [`RemoteOp`] parsing is
/// self-describing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteKind {
    /// REST/HTTP endpoint described by an OpenAPI document.
    OpenApi,
    /// Upstream MCP server (escurel is the client).
    Mcp,
}

impl RemoteKind {
    /// The registry `kind` string this maps to (`external_endpoints.kind`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenApi => "openapi",
            Self::Mcp => "mcp",
        }
    }
}

/// A single remote operation — how a `read` or `write` reaches the upstream.
/// The variant is selected by the binding's [`RemoteKind`]: `openapi` uses
/// [`RemoteOp::Http`]; `mcp` uses [`RemoteOp::McpTool`] or
/// [`RemoteOp::McpResource`].
#[derive(Debug, Clone, PartialEq)]
pub enum RemoteOp {
    /// OpenAPI/REST: an HTTP `method` + `path` template + optional request
    /// `body` template. `{name}` placeholders in the path (and in the body
    /// template) are filled from the overlay instance id (`{id}`) and, on a
    /// write, the payload's scalar fields (dotted, e.g. `{customer.tier}`).
    /// When `body` is `None` the write payload is sent verbatim as the JSON
    /// body (see `docs/spec/protocol.md` §"Remote backends").
    Http {
        method: String,
        path: String,
        body: Option<serde_json::Value>,
    },
    /// MCP: call a tool by `name` (arguments are the write payload / id map).
    McpTool { name: String },
    /// MCP: read a resource by `uri` template.
    McpResource { uri: String },
}

/// A live remote (proxy) backend's binding (REQ-REMOTE-01): the
/// admin-registered `endpoint` name (the base URL + auth live server-side,
/// never in markdown — the SSRF / secrets-in-markdown guard), the `read` op
/// that fetches the projection, an optional `write` op for write-back, and a
/// `project` map from response JSON (dotted `$.a.b` path or bare top-level
/// key) to overlay frontmatter field.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteBinding {
    pub kind: RemoteKind,
    /// Admin-registered endpoint name (`backend.endpoint`) — resolved to a
    /// base URL + auth via the `external_endpoints` registry. NOT a raw URL.
    pub endpoint: String,
    /// How `expand` fetches the live projection.
    pub read: RemoteOp,
    /// How `write_instance` forwards a write upstream. `None` ⇒ read-only.
    pub write: Option<RemoteOp>,
    /// Response field → overlay frontmatter field. Value is a dotted JSON
    /// path (`$.a.b`) or a bare top-level key.
    pub project: BTreeMap<String, String>,
    /// How `list_instances` enumerates the upstream's objects (`instances: rows`). `None` for a
    /// per-instance skill (today's behaviour).
    pub list: Option<RemoteList>,
    /// The argument an MCP write tool takes its idempotency key in (`write: {tool, idempotency_arg}`).
    /// `None`: the tool is not idempotent, so a write-back to it is at-most-once. (REST always sends
    /// an `Idempotency-Key` header.)
    pub write_idempotency_arg: Option<String>,
    /// A REST write op the skill DECLARES safe to repeat (`write: {…, idempotent: true}`): the upstream honours
    /// the `Idempotency-Key` header (or the call is naturally repeatable). Without it a write-back is
    /// at-most-once; a `PUT` is repeatable by the HTTP contract and needs no declaration.
    pub write_idempotent: bool,
}

/// The `list:` op of a remote `instances: rows` skill (stage 4a/4b): which call enumerates the
/// upstream's objects, where the items are in the response, and how the upstream pages.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteList {
    /// The call: an HTTP `GET path` (openapi) or an MCP `tool` (mcp).
    pub op: RemoteOp,
    /// JSON path of the items array in the response (`$` when the response IS the array).
    pub items: String,
    /// The upstream's page-size parameter / argument, when it has one.
    pub limit_param: Option<String>,
    /// How the upstream's cursor is sent and found. `None` for an upstream that does not page.
    pub cursor: Option<RemoteCursor>,
}

/// Cursor mapping: send the previous page's cursor as `param` (a query parameter for REST, a tool
/// argument for MCP); the NEXT cursor is read from the response at the JSON path `from`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCursor {
    pub param: String,
    pub from: String,
}

/// A `document` skill's intake config (REQ-DOC-01). `accepts` is the
/// MIME-dispatch key (REQ-DOC-06): an inbox arrival's content type selects
/// which document skill handles it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocumentBinding {
    /// MIME types this skill handles, e.g. `["application/pdf", "text/plain"]`.
    pub accepts: Vec<String>,
    /// Chunk sizing (`chunk.max_chars` / `chunk.overlap`); defaults applied
    /// by the worker when absent.
    pub max_chars: Option<usize>,
    pub overlap: Option<usize>,
    /// `duckdb` (default) | `lance` (per-skill escape hatch; v1 = duckdb).
    pub retrieval: Option<String>,
    /// Read cap: the maximum chunk lead `expand` returns (`backend.lead_chunks`).
    /// `None` ⇒ the server default. The full text always lives in the blob.
    pub lead_chunks: Option<usize>,
    /// `backend.retain`: MIME types (exact or `type/*`) kept as original bytes
    /// without extraction or chunks. For formats the consumer reads itself.
    pub retain: Vec<String>,
    /// `backend.event_kind`: the kind of the ingest event an upload into this
    /// skill records. `system` keeps technical intake out of the work inbox;
    /// `None` means the default (`user`).
    pub event_kind: Option<crate::events::EventKind>,
    /// `backend.settle_event`: once the document is materialised, assign the
    /// ingest event to it, so the event leaves the inbox as `processed`. An
    /// interrupted upload leaves the event open for a retry.
    pub settle_event: bool,
}

/// How strongly an `accepts:` list claims a MIME. The order is the
/// preference order: a skill naming the MIME exactly always beats one that
/// claimed the whole type with a wildcard, so adding a wildcard skill can
/// never divert an upload away from the skill that asked for it by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MimeClaim {
    Exact,
    Wildcard,
}

/// Whether (and how strongly) a `document` skill's `accepts:` list claims
/// `mime` (REQ-DOC-06).
///
/// Two forms are recognised:
///
/// * an **exact** MIME — `application/pdf`, `text/plain`. This is the only
///   form v1 had, and its behaviour is unchanged.
/// * a **type wildcard** — `audio/*`, claiming every subtype of one type
///   (GH #356). `audio/` in particular has a long tail (`audio/mpeg`,
///   `audio/mp4`, `audio/aac`, `audio/ogg`, `audio/webm`, `audio/x-m4a`, …)
///   and whichever one an operator forgets is the recording that silently
///   parks with `no_handler`. Matching is on the type part, so a MIME
///   carrying parameters (`audio/mp4; codecs=mp4a.40.2`) is still claimed.
///
/// `*/*` is deliberately NOT a wildcard: a catch-all skill would swallow
/// every future content type, including ones it cannot handle, which is the
/// opposite of the fail-closed `no_handler` park.
#[must_use]
pub fn mime_claim(accepts: &[String], mime: &str) -> Option<MimeClaim> {
    // Parameters describe the representation, not a different media type.
    // Retain the caller's original MIME on the ingest event and blob.
    let media_type = mime.split(';').next()?.trim();
    accepts
        .iter()
        .filter_map(|pattern| {
            if pattern == media_type {
                return Some(MimeClaim::Exact);
            }
            let ty = pattern.strip_suffix("/*")?;
            (!ty.is_empty() && ty != "*" && media_type.split('/').next() == Some(ty))
                .then_some(MimeClaim::Wildcard)
        })
        .min()
}

/// Which external source a `sql_view` skill materialises a read-only view
/// over (REQ-SQL-02).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlConnector {
    Postgres,
    Mysql,
    Sqlite,
    /// SAP via the ERPL community extension (unsigned — admin opt-in).
    Erpl,
    /// `read_json_auto` over a directory glob (core DuckDB, no extension).
    JsonDir,
    /// `read_parquet` over a directory glob (core DuckDB, no extension).
    ParquetDir,
    /// `read_csv_auto` over a directory glob or single CSV file (core DuckDB, no extension).
    CsvDir,
}

/// The connector values the gateway refuses outright (case-insensitive): see [`SqlConnector::from_wire`].
#[must_use]
pub fn is_unsupported_connector(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "mysql" | "mariadb")
}

impl SqlConnector {
    /// Parse the `connector:` wire value.
    #[must_use]
    pub fn from_wire(s: &str) -> Option<Self> {
        Some(match s {
            "postgres" => Self::Postgres,
            // MySQL / MariaDB are NOT a supported connector (owner decision 2026-10-09: no test, no
            // timeouts, never DNS-pinned): the wire value parses to nothing, so no binding forms and
            // nothing attaches. The `Mysql` variant stays only so removing it later is one deletion.
            "sqlite" => Self::Sqlite,
            "erpl" => Self::Erpl,
            "json_dir" => Self::JsonDir,
            "parquet_dir" => Self::ParquetDir,
            "csv_dir" => Self::CsvDir,
            _ => return None,
        })
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
            Self::Mysql => "mysql",
            Self::Sqlite => "sqlite",
            Self::Erpl => "erpl",
            Self::JsonDir => "json_dir",
            Self::ParquetDir => "parquet_dir",
            Self::CsvDir => "csv_dir",
        }
    }

    /// Directory-glob connectors read core DuckDB table functions and need
    /// no `ATTACH` and no registered credential. The database connectors
    /// (`postgres`/`mysql`/`sqlite`/`erpl`) `ATTACH` an external source and
    /// dereference an admin-registered credential (REQ-SQL-05).
    #[must_use]
    pub fn is_directory(self) -> bool {
        matches!(self, Self::JsonDir | Self::ParquetDir | Self::CsvDir)
    }
}

/// A `sql_view` skill's `backend.source` + projection (REQ-SQL-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlViewBinding {
    pub connector: SqlConnector,
    /// Admin-registered credential name (`source.attach`) — NOT a DSN
    /// (REQ-SQL-05). `None` for directory connectors.
    pub attach: Option<String>,
    /// The source relation: `schema.table` for DB connectors, or a
    /// directory path/glob for `json_dir` / `parquet_dir`.
    pub relation: String,
    /// Optional `WHERE` clause spliced into the view (`source.filter`).
    pub filter: Option<String>,
    /// Source column → overlay frontmatter field (`project`).
    pub project: BTreeMap<String, String>,
    /// Columns whose text enters late-materialised FTS (`search_text`).
    pub search_text: Vec<String>,
}

impl BackendBinding {
    /// Parse the `backend:` block from a skill page's frontmatter JSON.
    ///
    /// Absent block / absent `kind:` ⇒ markdown. `kind: sql_view` parses
    /// the `source` / `project` / `search_text` sub-block into
    /// [`SqlViewBinding`]; a `sql_view` kind whose `source` is missing or
    /// has an unknown connector yields `kind = SqlView` with `sql_view =
    /// None`, so the create/validate path fails closed rather than the read
    /// path panicking. An unrecognised kind falls back to markdown.
    #[must_use]
    pub fn parse(fm: &serde_json::Value) -> Self {
        let Some(block) = fm.get("backend").and_then(serde_json::Value::as_object) else {
            return Self::default();
        };
        let read_usize = |key: &str| -> Option<usize> {
            block
                .get(key)
                .and_then(serde_json::Value::as_u64)
                .map(|n| n as usize)
        };
        match block.get("kind").and_then(serde_json::Value::as_str) {
            Some("markdown") | None => Self::default(),
            Some("sql_view") => Self {
                kind: BackendKind::SqlView,
                sql_view: parse_sql_view(block),
                document: None,
                remote: None,
                projection_limit: read_usize("projection_limit"),
                rows: parse_rows(block),
            },
            Some("document") => Self {
                kind: BackendKind::Document,
                sql_view: None,
                document: Some(parse_document(block)),
                remote: None,
                projection_limit: None,
                rows: None,
            },
            Some("openapi") => Self {
                kind: BackendKind::OpenApi,
                sql_view: None,
                document: None,
                remote: parse_remote(block, RemoteKind::OpenApi),
                projection_limit: read_usize("projection_limit"),
                rows: parse_rows(block),
            },
            Some("mcp") => Self {
                kind: BackendKind::Mcp,
                sql_view: None,
                document: None,
                remote: parse_remote(block, RemoteKind::Mcp),
                projection_limit: read_usize("projection_limit"),
                rows: parse_rows(block),
            },
            // A workflow plan skill is markdown-file-backed; the index only
            // records the kind. The `phases:`/`verify:` orchestration spec is
            // parsed by the `escurel-runner-workflow` reducer, not here.
            Some("workflow") => Self {
                kind: BackendKind::Workflow,
                sql_view: None,
                document: None,
                remote: None,
                projection_limit: None,
                rows: None,
            },
            // Unknown kind: lenient on the read path (markdown); the
            // create/validate path is where a bad binding is rejected.
            Some(_) => Self::default(),
        }
    }
}

/// `instances: rows` + `key` / `linked` / `filterable` / `writable_columns`.
/// `None` for the default (`instances: view` or absent). A rows skill with no
/// usable `key` still parses (empty `key`), so the read path can say exactly
/// what is missing instead of silently behaving as a whole-view skill.
fn parse_rows(block: &serde_json::Map<String, serde_json::Value>) -> Option<RowsConfig> {
    if block.get("instances").and_then(serde_json::Value::as_str) != Some("rows") {
        return None;
    }
    let strings = |key: &str| -> Vec<String> {
        match block.get(key) {
            Some(serde_json::Value::String(s)) => vec![s.clone()],
            Some(serde_json::Value::Array(a)) => a
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        }
    };
    let linked = match block.get("linked") {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s == "markdown" || s == "true",
        _ => false,
    };
    Some(RowsConfig {
        key: strings("key"),
        linked,
        filterable: strings("filterable"),
        writable_columns: strings("writable_columns"),
        searchable: strings("searchable"),
    })
}

fn parse_document(block: &serde_json::Map<String, serde_json::Value>) -> DocumentBinding {
    let accepts = block
        .get("accepts")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let chunk = block.get("chunk").and_then(serde_json::Value::as_object);
    let usize_field = |key: &str| -> Option<usize> {
        chunk
            .and_then(|c| c.get(key))
            .and_then(serde_json::Value::as_u64)
            .map(|n| n as usize)
    };
    DocumentBinding {
        accepts,
        max_chars: usize_field("max_chars").or_else(|| usize_field("max_tokens")),
        overlap: usize_field("overlap"),
        retrieval: block
            .get("retrieval")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        lead_chunks: block
            .get("lead_chunks")
            .and_then(serde_json::Value::as_u64)
            .map(|n| n as usize),
        retain: block
            .get("retain")
            .and_then(serde_json::Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        event_kind: block
            .get("event_kind")
            .and_then(serde_json::Value::as_str)
            .and_then(crate::events::EventKind::parse),
        settle_event: block
            .get("settle_event")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    }
}

/// Parse the `endpoint` / `read` / `write` / `project` block of a live
/// remote backend. Returns `None` (fail-closed at create) when `endpoint` is
/// absent or the required `read` op cannot be parsed for the given kind.
fn parse_remote(
    block: &serde_json::Map<String, serde_json::Value>,
    kind: RemoteKind,
) -> Option<RemoteBinding> {
    let endpoint = block
        .get("endpoint")
        .and_then(serde_json::Value::as_str)?
        .to_owned();
    let read = block
        .get("read")
        .and_then(serde_json::Value::as_object)
        .and_then(|op| parse_remote_op(op, kind, /* is_write */ false))?;
    let write = block
        .get("write")
        .and_then(serde_json::Value::as_object)
        .and_then(|op| parse_remote_op(op, kind, /* is_write */ true));
    let project = block
        .get("project")
        .and_then(serde_json::Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let list = block
        .get("list")
        .and_then(serde_json::Value::as_object)
        .and_then(|op| parse_remote_list(op, kind));
    let write_idempotency_arg = block
        .get("write")
        .and_then(serde_json::Value::as_object)
        .and_then(|w| w.get("idempotency_arg"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let write_idempotent = block
        .get("write")
        .and_then(serde_json::Value::as_object)
        .and_then(|w| w.get("idempotent"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Some(RemoteBinding {
        kind,
        endpoint,
        read,
        write,
        project,
        list,
        write_idempotency_arg,
        write_idempotent,
    })
}

/// Parse `list: { path|tool, items, limit_param?, cursor: { param|arg, from } }`.
fn parse_remote_list(
    op: &serde_json::Map<String, serde_json::Value>,
    kind: RemoteKind,
) -> Option<RemoteList> {
    let call = parse_remote_op(op, kind, /* is_write */ false)?;
    let get_str = |m: &serde_json::Map<String, serde_json::Value>, k: &str| {
        m.get(k)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let cursor = op
        .get("cursor")
        .and_then(serde_json::Value::as_object)
        .and_then(|c| {
            Some(RemoteCursor {
                param: get_str(c, "param").or_else(|| get_str(c, "arg"))?,
                from: get_str(c, "from")?,
            })
        });
    Some(RemoteList {
        op: call,
        items: get_str(op, "items").unwrap_or_else(|| "$".to_owned()),
        limit_param: get_str(op, "limit_param"),
        cursor,
    })
}

/// Parse one `read:` / `write:` op object into a [`RemoteOp`] for `kind`.
/// `openapi` needs a `path` (method defaults `GET` for read, `POST` for
/// write); `mcp` needs a `tool` or `resource`.
fn parse_remote_op(
    op: &serde_json::Map<String, serde_json::Value>,
    kind: RemoteKind,
    is_write: bool,
) -> Option<RemoteOp> {
    let get_str = |k: &str| op.get(k).and_then(serde_json::Value::as_str);
    match kind {
        RemoteKind::OpenApi => {
            let path = get_str("path")?.to_owned();
            let method = get_str("method")
                .map(str::to_ascii_uppercase)
                .unwrap_or_else(|| {
                    if is_write {
                        "POST".into()
                    } else {
                        "GET".into()
                    }
                });
            // Optional request-body template (writes). `None` ⇒ send the
            // payload verbatim.
            let body = op.get("body").cloned();
            Some(RemoteOp::Http { method, path, body })
        }
        RemoteKind::Mcp => {
            if let Some(tool) = get_str("tool") {
                Some(RemoteOp::McpTool {
                    name: tool.to_owned(),
                })
            } else {
                get_str("resource").map(|uri| RemoteOp::McpResource {
                    uri: uri.to_owned(),
                })
            }
        }
    }
}

fn parse_sql_view(block: &serde_json::Map<String, serde_json::Value>) -> Option<SqlViewBinding> {
    let source = block.get("source").and_then(serde_json::Value::as_object)?;
    let connector = SqlConnector::from_wire(
        source
            .get("connector")
            .and_then(serde_json::Value::as_str)?,
    )?;
    let relation = source
        .get("relation")
        .and_then(serde_json::Value::as_str)?
        .to_owned();
    let attach = source
        .get("attach")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let filter = source
        .get("filter")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let project = block
        .get("project")
        .and_then(serde_json::Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let search_text = block
        .get("search_text")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Some(SqlViewBinding {
        connector,
        attach,
        relation,
        filter,
        project,
        search_text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_document_skill_parses_retain_event_kind_and_settlement() {
        let fm = json!({"backend": {
            "kind": "document", "accepts": ["text/xml"],
            "retain": ["application/pdf", "image/*"],
            "event_kind": "system", "settle_event": true
        }});
        let d = BackendBinding::parse(&fm).document.expect("document");
        assert_eq!(
            d.retain,
            vec!["application/pdf".to_owned(), "image/*".to_owned()]
        );
        assert_eq!(d.event_kind, Some(crate::events::EventKind::System));
        assert!(d.settle_event);
        // Absent or unknown values mean the defaults.
        let fm = json!({"backend": {"kind": "document", "accepts": ["text/xml"],
            "event_kind": "bogus"}});
        let d = BackendBinding::parse(&fm).document.expect("document");
        assert!(d.retain.is_empty() && d.event_kind.is_none() && !d.settle_event);
    }

    #[test]
    fn a_rest_rows_skill_parses_list_key_cursor_and_rows_config() {
        let fm = json!({
            "backend": {
                "kind": "openapi",
                "endpoint": "crm_rest",
                "instances": "rows",
                "key": "$.id",
                "linked": true,
                "list": {
                    "path": "/customers",
                    "items": "$.data",
                    "limit_param": "limit",
                    "cursor": { "param": "after", "from": "$.paging.next" }
                },
                "read": { "path": "/customers/{id}" },
                "project": { "display_name": "$.name" }
            }
        });
        let b = BackendBinding::parse(&fm);
        let rows = b.rows.expect("a remote rows skill carries a RowsConfig");
        assert_eq!(rows.key, vec!["$.id".to_owned()]);
        assert!(rows.linked);
        let l = b.remote.expect("remote").list.expect("list op");
        assert_eq!(
            l.op,
            RemoteOp::Http {
                method: "GET".into(),
                path: "/customers".into(),
                body: None
            }
        );
        assert_eq!(l.items, "$.data");
        assert_eq!(l.limit_param.as_deref(), Some("limit"));
        let c = l.cursor.expect("cursor mapping");
        assert_eq!(
            (c.param.as_str(), c.from.as_str()),
            ("after", "$.paging.next")
        );
    }

    #[test]
    fn an_mcp_rows_skill_parses_a_list_tool_with_a_cursor_argument() {
        let fm = json!({
            "backend": {
                "kind": "mcp",
                "endpoint": "kb",
                "instances": "rows",
                "key": "$.slug",
                "list": { "tool": "listArticles", "items": "$.articles",
                          "cursor": { "arg": "after", "from": "$.next" } },
                "read": { "tool": "getArticle" }
            }
        });
        let b = BackendBinding::parse(&fm);
        let l = b.remote.expect("remote").list.expect("list op");
        assert_eq!(
            l.op,
            RemoteOp::McpTool {
                name: "listArticles".into()
            }
        );
        assert_eq!(l.cursor.expect("cursor").param, "after");
        assert_eq!(b.rows.expect("rows").key, vec!["$.slug".to_owned()]);
    }

    #[test]
    fn an_mcp_write_tool_may_declare_its_idempotency_argument() {
        let with = json!({ "backend": { "kind": "mcp", "endpoint": "kb",
            "read": { "tool": "g" },
            "write": { "tool": "put", "idempotency_arg": "idempotency_key" } } });
        assert_eq!(
            BackendBinding::parse(&with)
                .remote
                .unwrap()
                .write_idempotency_arg
                .as_deref(),
            Some("idempotency_key")
        );
        let without = json!({ "backend": { "kind": "mcp", "endpoint": "kb",
            "read": { "tool": "g" }, "write": { "tool": "put" } } });
        assert_eq!(
            BackendBinding::parse(&without)
                .remote
                .unwrap()
                .write_idempotency_arg,
            None
        );
    }

    #[test]
    fn a_remote_skill_without_instances_rows_has_no_rows_config_and_a_list_is_optional() {
        let fm = json!({
            "backend": { "kind": "openapi", "endpoint": "e", "read": { "path": "/x/{id}" } }
        });
        let b = BackendBinding::parse(&fm);
        assert!(b.rows.is_none());
        assert!(b.remote.expect("remote").list.is_none());
    }

    #[test]
    fn parse_backend_binding_absent_block_is_markdown() {
        assert_eq!(
            BackendBinding::parse(&json!({"kind": "skill", "id": "customer"})),
            BackendBinding::default()
        );
    }

    #[test]
    fn parse_backend_binding_explicit_markdown() {
        assert_eq!(
            BackendBinding::parse(&json!({"backend": {"kind": "markdown"}})),
            BackendBinding::default()
        );
    }

    #[test]
    fn parse_backend_binding_workflow_kind() {
        // A `kind: workflow` skill is markdown-file-backed (its body is the
        // per-phase instructions) but labelled `workflow` so the runner can
        // recognise a plan skill. The `phases:`/`verify:` frontmatter is parsed
        // by the `escurel-runner-workflow` crate, not here — the index only
        // needs the kind.
        let fm = json!({
            "backend": { "kind": "workflow" },
            "phases": [{ "id": "scope", "produces": "research-angle" }]
        });
        let b = BackendBinding::parse(&fm);
        assert_eq!(b.kind, BackendKind::Workflow);
        assert!(b.sql_view.is_none());
        assert!(b.document.is_none());
        assert!(b.remote.is_none());
    }

    #[test]
    fn parse_backend_binding_unknown_kind_falls_back_to_markdown() {
        assert_eq!(
            BackendBinding::parse(&json!({"backend": {"kind": "wormhole"}})),
            BackendBinding::default()
        );
    }

    #[test]
    fn parse_sql_view_binding_full() {
        let fm = json!({
            "backend": {
                "kind": "sql_view",
                "source": {
                    "connector": "postgres",
                    "attach": "crm_pg",
                    "relation": "public.customers",
                    "filter": "region = 'EU'"
                },
                "project": { "name": "company_name", "tier": "account_tier" },
                "search_text": ["company_name", "notes"]
            }
        });
        let b = BackendBinding::parse(&fm);
        assert_eq!(b.kind, BackendKind::SqlView);
        let sv = b.sql_view.expect("sql_view binding present");
        assert_eq!(sv.connector, SqlConnector::Postgres);
        assert_eq!(sv.attach.as_deref(), Some("crm_pg"));
        assert_eq!(sv.relation, "public.customers");
        assert_eq!(sv.filter.as_deref(), Some("region = 'EU'"));
        assert_eq!(
            sv.project.get("name").map(String::as_str),
            Some("company_name")
        );
        assert_eq!(sv.search_text, vec!["company_name", "notes"]);
    }

    #[test]
    fn parse_sql_view_dir_connector_needs_no_attach() {
        let fm = json!({
            "backend": {
                "kind": "sql_view",
                "source": { "connector": "json_dir", "relation": "/data/customers" }
            }
        });
        let b = BackendBinding::parse(&fm);
        assert_eq!(b.kind, BackendKind::SqlView);
        let sv = b.sql_view.unwrap();
        assert_eq!(sv.connector, SqlConnector::JsonDir);
        assert!(sv.connector.is_directory());
        assert!(sv.attach.is_none());
    }

    #[test]
    fn parse_sql_view_missing_source_keeps_kind_but_no_binding() {
        // kind present but source absent → fail-closed at create, not here.
        let fm = json!({ "backend": { "kind": "sql_view" } });
        let b = BackendBinding::parse(&fm);
        assert_eq!(b.kind, BackendKind::SqlView);
        assert!(b.sql_view.is_none());
    }

    #[test]
    fn parse_openapi_binding_full_read_write_project() {
        let fm = json!({
            "backend": {
                "kind": "openapi",
                "endpoint": "crm_rest",
                "read":  { "operationId": "getCustomer", "path": "/customers/{id}" },
                "write": { "method": "patch", "path": "/customers/{id}" },
                "project": { "display_name": "$.name", "tier": "$.account_tier" }
            }
        });
        let b = BackendBinding::parse(&fm);
        assert_eq!(b.kind, BackendKind::OpenApi);
        let r = b.remote.expect("remote binding present");
        assert_eq!(r.kind, RemoteKind::OpenApi);
        assert_eq!(r.endpoint, "crm_rest");
        // read defaults to GET
        assert_eq!(
            r.read,
            RemoteOp::Http {
                method: "GET".into(),
                path: "/customers/{id}".into(),
                body: None,
            }
        );
        // write method is upper-cased
        assert_eq!(
            r.write,
            Some(RemoteOp::Http {
                method: "PATCH".into(),
                path: "/customers/{id}".into(),
                body: None,
            })
        );
        assert_eq!(
            r.project.get("display_name").map(String::as_str),
            Some("$.name")
        );
    }

    #[test]
    fn parse_openapi_write_carries_path_and_body_templates() {
        let fm = json!({
            "backend": {
                "kind": "openapi",
                "endpoint": "crm_rest",
                "read":  { "path": "/customers/{id}" },
                "write": {
                    "method": "POST",
                    "path": "/customers/{id}/orders/{order_id}",
                    "body": { "sku": "{sku}", "qty": "{qty}", "via": "escurel" }
                },
                "project": { "id": "$.id" }
            }
        });
        let r = BackendBinding::parse(&fm).remote.expect("remote binding");
        assert_eq!(
            r.write,
            Some(RemoteOp::Http {
                method: "POST".into(),
                path: "/customers/{id}/orders/{order_id}".into(),
                body: Some(json!({ "sku": "{sku}", "qty": "{qty}", "via": "escurel" })),
            })
        );
    }

    #[test]
    fn parse_mcp_binding_resource_read_only() {
        let fm = json!({
            "backend": {
                "kind": "mcp",
                "endpoint": "upstream_kb",
                "read": { "resource": "kb://article/{id}" },
                "project": { "title": "$.title" }
            }
        });
        let b = BackendBinding::parse(&fm);
        assert_eq!(b.kind, BackendKind::Mcp);
        let r = b.remote.expect("remote binding present");
        assert_eq!(r.kind, RemoteKind::Mcp);
        assert_eq!(
            r.read,
            RemoteOp::McpResource {
                uri: "kb://article/{id}".into()
            }
        );
        assert!(r.write.is_none(), "no write op ⇒ read-only");
    }

    #[test]
    fn parse_mcp_binding_tool_read_and_write() {
        let fm = json!({
            "backend": {
                "kind": "mcp",
                "endpoint": "upstream_kb",
                "read":  { "tool": "getArticle" },
                "write": { "tool": "putArticle" }
            }
        });
        let r = BackendBinding::parse(&fm).remote.expect("remote binding");
        assert_eq!(
            r.read,
            RemoteOp::McpTool {
                name: "getArticle".into()
            }
        );
        assert_eq!(
            r.write,
            Some(RemoteOp::McpTool {
                name: "putArticle".into()
            })
        );
    }

    #[test]
    fn parse_remote_missing_endpoint_keeps_kind_but_no_binding() {
        // kind present but endpoint absent → fail-closed at create, not here.
        let fm = json!({ "backend": { "kind": "openapi", "read": { "path": "/x" } } });
        let b = BackendBinding::parse(&fm);
        assert_eq!(b.kind, BackendKind::OpenApi);
        assert!(b.remote.is_none());
    }

    #[test]
    fn workflow_kind_is_markdown_like_writable_page() {
        // The workflow plan page is a normal editable markdown page — you
        // steer the workflow by editing it — so its capabilities mirror
        // markdown: writable, block-grain, hybrid search, CRDT-co-authored.
        let c = super::super::Capabilities::for_kind(BackendKind::Workflow);
        let md = super::super::Capabilities::for_kind(BackendKind::Markdown);
        assert_eq!(c, md);
        assert!(c.writable, "the plan page is edited to steer the workflow");
        assert_eq!(BackendKind::Workflow.as_str(), "workflow");
        assert!(!BackendKind::Workflow.is_remote());
    }

    #[test]
    fn remote_kinds_are_read_only_page_grain_no_search_lane() {
        // The capability contract the wire surface reports for remote backends.
        for kind in [BackendKind::OpenApi, BackendKind::Mcp] {
            let c = super::super::Capabilities::for_kind(kind);
            assert!(!c.writable, "remote overlay is not update_page-writable");
            assert!(!c.supports_crdt, "remote body is not CRDT-co-authored");
            assert_eq!(c.search, super::super::SearchMode::None);
            assert!(kind.is_remote());
        }
    }

    /// The exact form v1 had, unchanged — every shipped fixture uses it.
    #[test]
    fn an_exact_accepts_entry_claims_only_that_mime() {
        let accepts = vec!["application/pdf".to_owned(), "text/plain".to_owned()];
        assert_eq!(
            mime_claim(&accepts, "application/pdf"),
            Some(MimeClaim::Exact)
        );
        assert_eq!(mime_claim(&accepts, "text/plain"), Some(MimeClaim::Exact));
        assert_eq!(mime_claim(&accepts, "text/markdown"), None);
        assert_eq!(mime_claim(&accepts, "audio/mpeg"), None);
        assert_eq!(
            mime_claim(&accepts, "text/plain; charset=UTF-8"),
            Some(MimeClaim::Exact)
        );
    }

    /// A type wildcard claims the whole type — including subtypes nobody
    /// thought to enumerate, and MIMEs carrying parameters.
    #[test]
    fn a_type_wildcard_claims_every_subtype_of_that_type() {
        let accepts = vec!["audio/*".to_owned()];
        for mime in [
            "audio/mpeg",
            "audio/mp4",
            "audio/aac",
            "audio/ogg",
            "audio/x-m4a",
            "audio/mp4; codecs=mp4a.40.2",
        ] {
            assert_eq!(
                mime_claim(&accepts, mime),
                Some(MimeClaim::Wildcard),
                "`audio/*` must claim `{mime}`"
            );
        }
        // …and nothing outside its type. Without this the wildcard would be
        // a catch-all, and uploads would land in skills that never asked.
        for mime in ["video/mp4", "application/pdf", "text/plain"] {
            assert_eq!(mime_claim(&accepts, mime), None, "must not claim `{mime}`");
        }
    }

    /// `*/*` is not a wildcard: a skill cannot opt into every content type
    /// that will ever exist, so an unhandled MIME still parks `no_handler`.
    #[test]
    fn a_bare_catch_all_is_not_a_wildcard() {
        assert_eq!(mime_claim(&["*/*".to_owned()], "audio/mpeg"), None);
        assert_eq!(mime_claim(&["/*".to_owned()], "audio/mpeg"), None);
    }

    /// The preference order routing relies on: exact beats wildcard, so a
    /// broad collection can never divert an upload from a skill that named
    /// the MIME.
    #[test]
    fn exact_outranks_wildcard() {
        assert!(MimeClaim::Exact < MimeClaim::Wildcard);
        let both = vec!["audio/*".to_owned(), "audio/mpeg".to_owned()];
        assert_eq!(mime_claim(&both, "audio/mpeg"), Some(MimeClaim::Exact));
        assert_eq!(mime_claim(&both, "audio/ogg"), Some(MimeClaim::Wildcard));
    }

    #[test]
    fn csv_dir_connector_parses_and_is_directory() {
        let c = SqlConnector::from_wire("csv_dir").expect("csv_dir");
        assert_eq!(c, SqlConnector::CsvDir);
        assert_eq!(c.as_str(), "csv_dir");
        assert!(c.is_directory());
    }
}
