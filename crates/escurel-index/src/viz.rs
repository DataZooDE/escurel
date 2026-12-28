//! Embedded `anofox-visualization` rendering for Markdown pages.
//!
//! Recognises explicit visualization fences (`{sql}`, `{sql ...}`, `viz`,
//! `anofox-viz`, `anofox`) inside Markdown bodies — never plain ```` ```sql ````
//! blocks — and renders them to drawing-only SVG `data:image/svg+xml;base64,...`
//! URIs using [`anofox_visualization::embed`].
//!
//! ## Security boundary
//!
//! Every SQL visualization executes inside a fresh, ephemeral in-memory DuckDB
//! connection containing ONLY ACL-authorised copies of the `sql_view` tables
//! referenced by the page (and optionally an ACL-filtered `corpus_pages`
//! snapshot). Before any user SQL runs, external access is disabled and
//! configuration is locked:
//!
//! ```sql
//! SET enable_external_access = false;
//! SET lock_configuration = true;
//! ```
//!
//! A wall-clock [`SessionWatchdog`] interrupts runaway queries after
//! [`VIZ_TIMEOUT`]. Returned SVGs are validated against active content
//! (`<script`, `<foreignObject`, `javascript:`, inline event handlers, external
//! `url(...)`) before being base64-encoded for `<img>` display.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use anofox_visualization::embed::{
    DashboardOptions, DataProvider, RenderLimits, Role, Value as VizValue, Variant,
    is_directive_panel, plan as viz_plan, render_dashboard_svg, render_spec_checked,
};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::DateTime;
use duckdb::types::{TimeUnit, Value as DuckValue};
use duckdb::{Connection, ToSql, params_from_iter};
use serde::{Deserialize, Serialize};

use crate::backend::sql_view::{describe, is_managed_view, is_valid_identifier, quote_ident};
use crate::quack_session::SessionWatchdog;
use crate::{AclCaller, BackendKind, Indexer};

/// Maximum rows copied from any single authorised view into the ephemeral sandbox.
const MAX_VIZ_HYDRATE_ROWS: usize = 50_000;
/// Maximum rows returned by any single panel query inside `DataProvider::query`.
const MAX_PANEL_ROWS: usize = 20_000;
/// Wall-clock timeout for all visualization chunks on a single page render.
const VIZ_TIMEOUT: Duration = Duration::from_secs(5);
/// Default pixel width when a client omits `viz_width`.
pub const DEFAULT_VIZ_WIDTH: u32 = 760;
/// Default panel height when a chunk omits `#| height:`.
const DEFAULT_PANEL_HEIGHT: u32 = 320;

const DEFAULT_LIGHT_THEME: &str = r##"{"extends":"light","palette":["#0d7377","#94a3b8","#d97706","#2563eb","#dc2626","#16a34a"],"dark":{"palette":["#2dd4bf","#64748b","#f59e0b","#60a5fa","#f87171","#4ade80"]}}"##;

/// Theme variant requested for rendered visualizations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizTheme {
    #[default]
    Light,
    Dark,
}

impl VizTheme {
    /// Parse `"light"` / `"dark"`, falling back to [`VizTheme::Light`].
    #[must_use]
    pub fn from_wire(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("dark") => Self::Dark,
            _ => Self::Light,
        }
    }

    fn variant(self) -> Variant {
        match self {
            Self::Light => Variant::Light,
            Self::Dark => Variant::Dark,
        }
    }
}

/// Host options for [`Indexer::render_page_viz`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VizRenderOptions {
    pub width: u32,
    pub theme: VizTheme,
}

impl Default for VizRenderOptions {
    fn default() -> Self {
        Self {
            width: DEFAULT_VIZ_WIDTH,
            theme: VizTheme::Light,
        }
    }
}

/// One extracted visualization fenced block from a Markdown body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VizBlock {
    /// Visible-block ordinal (setup-only blocks keep `None` or sequential index).
    pub index: usize,
    pub label: String,
    pub caption: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub theme: Option<VizTheme>,
    pub setup_only: bool,
    pub is_json_spec: bool,
    pub content: String,
}

/// One rendered visualization returned by `expand(render_viz: true)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderedVizBlock {
    pub index: usize,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Whether a fenced code block info string selects `anofox-visualization`.
/// Plain `sql` fences deliberately return `false`.
#[must_use]
pub fn is_viz_lang(lang: &str) -> bool {
    let t = lang.trim().to_ascii_lowercase();
    t == "{sql}"
        || (t.starts_with("{sql") && t.ends_with('}') && {
            let rest = &t[4..t.len() - 1];
            rest.is_empty() || rest.starts_with([' ', '\t', ','])
        })
        || matches!(t.as_str(), "anofox-viz" | "anofox" | "viz")
}

/// Fast check whether a Markdown body contains any visualization fence.
#[must_use]
pub fn has_viz_blocks(body: &str) -> bool {
    extract_viz_blocks(body).iter().any(|b| !b.setup_only)
}

/// Extract all visualization fenced blocks from a Markdown body.
#[must_use]
pub fn extract_viz_blocks(body: &str) -> Vec<VizBlock> {
    let normalized = body.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut visible_idx = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        let leading_spaces = line.len() - trimmed.len();
        if leading_spaces <= 3
            && let Some((fence_char, fence_len, info)) = parse_fence_open(trimmed)
        {
            i += 1;
            let mut inner = Vec::new();
            while i < lines.len() {
                let close = lines[i].trim_start();
                let count = close.chars().take_while(|&c| c == fence_char).count();
                if count >= fence_len && close[count..].trim().is_empty() {
                    i += 1;
                    break;
                }
                inner.push(lines[i]);
                i += 1;
            }
            if is_viz_lang(info) {
                let raw = inner.join("\n");
                let (opts, content) = parse_chunk_directives(&raw);
                let setup_only = opts
                    .get("include")
                    .is_some_and(|v| v.eq_ignore_ascii_case("false"));
                let index = if setup_only {
                    0
                } else {
                    let cur = visible_idx;
                    visible_idx += 1;
                    cur
                };
                let label = opts.get("label").cloned().unwrap_or_else(|| {
                    if setup_only {
                        format!("setup-{}", out.len())
                    } else {
                        format!("viz-{index}")
                    }
                });
                let caption = opts
                    .get("fig-cap")
                    .or_else(|| opts.get("tbl-cap"))
                    .or_else(|| opts.get("caption"))
                    .cloned()
                    .filter(|s| !s.is_empty());
                let width = opts
                    .get("width")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .map(|w| w.clamp(240, 1600));
                let height = opts
                    .get("height")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .map(|h| h.clamp(120, 1200));
                let theme = opts.get("theme").map(|t| VizTheme::from_wire(Some(t)));
                let is_json_spec = content.trim_start().starts_with('{');
                out.push(VizBlock {
                    index,
                    label,
                    caption,
                    width,
                    height,
                    theme,
                    setup_only,
                    is_json_spec,
                    content,
                });
            }
            continue;
        }
        i += 1;
    }

    out
}

fn parse_fence_open(trimmed: &str) -> Option<(char, usize, &str)> {
    let ch = trimmed.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|&c| c == ch).count();
    if len < 3 {
        return None;
    }
    let info = trimmed[len..].trim();
    Some((ch, len, info))
}

fn unquote_directive(raw: &str) -> String {
    let t = raw.trim();
    for q in ['"', '\''] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return t[1..t.len() - 1].to_owned();
        }
    }
    t.to_owned()
}

fn parse_chunk_directives(raw: &str) -> (BTreeMap<String, String>, String) {
    let mut opts = BTreeMap::new();
    let mut body = Vec::new();
    let mut in_head = true;
    for line in raw.lines() {
        if in_head {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix("#|") {
                if let Some((k, v)) = rest.split_once(':') {
                    opts.insert(k.trim().to_ascii_lowercase(), unquote_directive(v));
                }
                continue;
            }
            if t.is_empty() && opts.is_empty() {
                continue;
            }
            in_head = false;
        }
        body.push(line);
    }
    (opts, body.join("\n"))
}

struct HydratedTable {
    aliases: Vec<String>,
    columns: Vec<(String, String)>,
    rows: Vec<Vec<DuckValue>>,
}

/// Extract ASCII SQL identifiers referenced anywhere in the visualization blocks.
fn referenced_identifiers(blocks: &[VizBlock]) -> HashSet<String> {
    let mut ids = HashSet::new();
    for b in blocks {
        if b.is_json_spec {
            continue;
        }
        let mut cur = String::new();
        for ch in b.content.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                cur.push(ch.to_ascii_lowercase());
            } else if !cur.is_empty() {
                ids.insert(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            ids.insert(cur);
        }
    }
    ids
}

fn is_safe_svg(svg: &str) -> bool {
    let trimmed = svg.trim_start();
    if !trimmed.starts_with("<svg") && !trimmed.starts_with("<?xml") {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "<foreignobject",
        "javascript:",
        "vbscript:",
        "@import",
        "expression(",
    ] {
        if lower.contains(forbidden) {
            return false;
        }
    }
    // Reject inline event-handler attributes (`onload=`, `onclick=`, ...).
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'o'
            && bytes[i + 1] == b'n'
            && i > 0
            && (bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'"' || bytes[i - 1] == b'\'')
        {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > i + 2 {
                let mut k = j;
                while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < bytes.len() && bytes[k] == b'=' {
                    return false;
                }
            }
        }
        i += 1;
    }
    // Reject url(...) pointing outside same-document #fragment.
    let mut rest = lower.as_str();
    while let Some(pos) = rest.find("url(") {
        let after = &rest[pos + 4..];
        let end = after.find(')').unwrap_or(after.len());
        let inner = after[..end].trim().trim_matches(['"', '\'']);
        if !inner.starts_with('#') {
            return false;
        }
        rest = &after[end.min(after.len())..];
    }
    true
}

fn encode_svg_data_uri(svg: &str) -> Result<String, String> {
    if !is_safe_svg(svg) {
        return Err("rendered SVG failed safety check".to_owned());
    }
    Ok(format!(
        "data:image/svg+xml;base64,{}",
        BASE64.encode(svg.as_bytes())
    ))
}

fn classify_block_kind(sql: &str) -> String {
    let panels = viz_plan(sql);
    let mut visible_count = 0usize;
    let mut has_table = false;
    let mut has_kpi = false;
    let mut has_chart = false;
    for p in &panels {
        if p.setup {
            continue;
        }
        if is_directive_panel(&p.roles) {
            continue;
        }
        visible_count += 1;
        for (_, r) in &p.roles {
            match r {
                Role::Table | Role::PagedTable => has_table = true,
                Role::Metric(_) => has_kpi = true,
                Role::Value(_) => has_chart = true,
                _ => {}
            }
        }
    }
    if visible_count > 1 && !has_chart && !has_table && has_kpi {
        "kpi".to_owned()
    } else if visible_count > 1 {
        "dashboard".to_owned()
    } else if has_table {
        "table".to_owned()
    } else if has_kpi && !has_chart {
        "kpi".to_owned()
    } else {
        "chart".to_owned()
    }
}

fn is_multi_panel_script(sql: &str) -> bool {
    let panels = viz_plan(sql);
    let has_group_or_col = panels.iter().any(|p| {
        !p.setup
            && p.roles.iter().any(|(_, r)| {
                matches!(
                    r,
                    Role::GroupStart | Role::Span | Role::Columns | Role::Tab | Role::SubTab
                )
            })
    });
    let drawable = panels
        .iter()
        .filter(|p| {
            !p.setup
                && p.roles.iter().any(|(_, r)| {
                    matches!(
                        r,
                        Role::Value(_)
                            | Role::Metric(_)
                            | Role::Table
                            | Role::PagedTable
                            | Role::Record
                            | Role::Label
                    )
                })
        })
        .count();
    has_group_or_col || drawable > 1
}

fn duck_value_to_json(v: &DuckValue) -> serde_json::Value {
    use serde_json::{Number, Value as JsonValue};
    match v {
        DuckValue::Null => JsonValue::Null,
        DuckValue::Boolean(b) => JsonValue::Bool(*b),
        DuckValue::TinyInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::SmallInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::Int(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::BigInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::HugeInt(n) => JsonValue::String(n.to_string()),
        DuckValue::UTinyInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::USmallInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::UInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::UBigInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::Float(f) => Number::from_f64(f64::from(*f))
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        DuckValue::Double(f) => Number::from_f64(*f)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        DuckValue::Decimal(d) => d
            .to_string()
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(JsonValue::Number)
            .unwrap_or_else(|| JsonValue::String(d.to_string())),
        DuckValue::Text(s) => JsonValue::String(s.clone()),
        DuckValue::Date32(days) => match DateTime::from_timestamp(i64::from(*days) * 86_400, 0) {
            Some(dt) => JsonValue::String(dt.format("%Y-%m-%d").to_string()),
            None => JsonValue::Null,
        },
        DuckValue::Timestamp(unit, v) => {
            let (secs, nanos) = unit_to_secs_nanos(*unit, *v);
            match DateTime::from_timestamp(secs, nanos) {
                Some(dt) => JsonValue::String(dt.to_rfc3339()),
                None => JsonValue::Null,
            }
        }
        DuckValue::List(items) | DuckValue::Array(items) => {
            JsonValue::Array(items.iter().map(duck_value_to_json).collect())
        }
        DuckValue::Struct(fields) => {
            let mut map = serde_json::Map::new();
            for (k, fv) in fields.iter() {
                map.insert(k.clone(), duck_value_to_json(fv));
            }
            JsonValue::Object(map)
        }
        DuckValue::Map(entries) => {
            let mut map = serde_json::Map::new();
            for (k, mv) in entries.iter() {
                let key = match k {
                    DuckValue::Text(s) => s.clone(),
                    other => duck_value_to_json(other).to_string(),
                };
                map.insert(key, duck_value_to_json(mv));
            }
            JsonValue::Object(map)
        }
        DuckValue::Enum(s) => JsonValue::String(s.clone()),
        other => JsonValue::String(format!("{other:?}")),
    }
}

fn unit_to_secs_nanos(unit: TimeUnit, v: i64) -> (i64, u32) {
    let (per_sec, nanos_per): (i64, i64) = match unit {
        TimeUnit::Second => (1, 1_000_000_000),
        TimeUnit::Millisecond => (1_000, 1_000_000),
        TimeUnit::Microsecond => (1_000_000, 1_000),
        TimeUnit::Nanosecond => (1_000_000_000, 1),
    };
    (
        v.div_euclid(per_sec),
        (v.rem_euclid(per_sec) * nanos_per) as u32,
    )
}

fn duck_to_viz(v: DuckValue) -> VizValue {
    match v {
        DuckValue::Null => VizValue::Na,
        DuckValue::Boolean(b) => VizValue::Bool(b),
        DuckValue::TinyInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::SmallInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::Int(n) => VizValue::Integer(i64::from(n)),
        DuckValue::BigInt(n) => VizValue::Integer(n),
        DuckValue::HugeInt(n) => VizValue::Float(n as f64),
        DuckValue::UTinyInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::USmallInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::UInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::UBigInt(n) => {
            if n <= i64::MAX as u64 {
                VizValue::Integer(n as i64)
            } else {
                VizValue::Float(n as f64)
            }
        }
        DuckValue::Float(f) => {
            if f.is_finite() {
                VizValue::Float(f64::from(f))
            } else {
                VizValue::Na
            }
        }
        DuckValue::Double(f) => {
            if f.is_finite() {
                VizValue::Float(f)
            } else {
                VizValue::Na
            }
        }
        DuckValue::Decimal(d) => d
            .to_string()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(VizValue::Float)
            .unwrap_or(VizValue::Na),
        DuckValue::Date32(days) => match DateTime::from_timestamp(i64::from(days) * 86_400, 0) {
            Some(dt) => VizValue::Str(dt.format("%Y-%m-%d").to_string()),
            None => VizValue::Na,
        },
        DuckValue::Timestamp(unit, v) => {
            let (secs, nanos) = unit_to_secs_nanos(unit, v);
            match DateTime::from_timestamp(secs, nanos) {
                Some(dt) => VizValue::Str(dt.to_rfc3339()),
                None => VizValue::Na,
            }
        }
        DuckValue::Text(s) | DuckValue::Enum(s) => VizValue::Str(s),
        // Sparklines & sparkbars consume JSON array strings via `kpi::spark_values` / `spark_pairs`.
        other @ (DuckValue::List(_)
        | DuckValue::Array(_)
        | DuckValue::Struct(_)
        | DuckValue::Map(_)) => VizValue::Str(duck_value_to_json(&other).to_string()),
        other => VizValue::Str(format!("{other:?}")),
    }
}

struct DuckVizProvider<'a> {
    conn: &'a Connection,
    errors: Vec<String>,
}

impl DataProvider for DuckVizProvider<'_> {
    fn execute(&mut self, sql: &str) -> Result<(), String> {
        self.conn.execute_batch(sql).map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })
    }

    fn query(&mut self, sql: &str) -> Result<Vec<(String, Vec<VizValue>)>, String> {
        let mut stmt = self.conn.prepare(sql).map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })?;
        let mut rows_iter = stmt.query([]).map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })?;
        let col_names: Vec<String> = match rows_iter.as_ref() {
            None => return Ok(Vec::new()),
            Some(s) => (0..s.column_count())
                .map(|i| s.column_name(i).map(ToOwned::to_owned).unwrap_or_default())
                .collect(),
        };
        let mut cols: Vec<(String, Vec<VizValue>)> =
            col_names.into_iter().map(|n| (n, Vec::new())).collect();
        let mut count = 0usize;
        while let Some(row) = rows_iter.next().map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })? {
            if count >= MAX_PANEL_ROWS {
                break;
            }
            for (i, (_, values)) in cols.iter_mut().enumerate() {
                let dv: DuckValue = row.get(i).map_err(|e| {
                    let msg = e.to_string();
                    self.errors.push(msg.clone());
                    msg
                })?;
                values.push(duck_to_viz(dv));
            }
            count += 1;
        }
        Ok(cols)
    }
}

fn sql_literal_for_frontmatter(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => {
            if s.contains('\0') {
                return None;
            }
            Some(format!("'{}'", s.replace('\'', "''")))
        }
        serde_json::Value::Number(n) => {
            let s = n.to_string();
            s.parse::<f64>().ok().filter(|f| f.is_finite()).map(|_| s)
        }
        serde_json::Value::Bool(b) => Some(if *b { "TRUE" } else { "FALSE" }.to_owned()),
        _ => None,
    }
}

fn run_sandboxed_blocks(
    blocks: &[VizBlock],
    tables: Vec<HydratedTable>,
    frontmatter: &serde_json::Value,
    opts: VizRenderOptions,
) -> Vec<RenderedVizBlock> {
    let conn = match Connection::open_in_memory() {
        Ok(c) => c,
        Err(e) => {
            return blocks
                .iter()
                .filter(|b| !b.setup_only)
                .map(|b| RenderedVizBlock {
                    index: b.index,
                    label: b.label.clone(),
                    caption: b.caption.clone(),
                    kind: "chart".to_owned(),
                    src: None,
                    error: Some(format!("viz sandbox init failed: {e}")),
                })
                .collect();
        }
    };

    // Hydrate authorised tables preserving exact DuckDB types (DATE, DOUBLE, BIGINT, ...).
    for table in &tables {
        if table.aliases.is_empty() || table.columns.is_empty() {
            continue;
        }
        let primary = &table.aliases[0];
        let col_defs = table
            .columns
            .iter()
            .map(|(n, ty)| format!("{} {ty}", quote_ident(n)))
            .collect::<Vec<_>>()
            .join(", ");
        let create_sql = format!("CREATE TABLE {} ({col_defs})", quote_ident(primary));
        if let Err(e) = conn.execute_batch(&create_sql) {
            tracing::warn!(target: "escurel", table = primary, error = %e, "failed to create viz sandbox table");
            continue;
        }
        if !table.rows.is_empty() {
            let placeholders = vec!["?"; table.columns.len()].join(", ");
            let insert_sql = format!(
                "INSERT INTO {} VALUES ({placeholders})",
                quote_ident(primary)
            );
            if let Ok(mut stmt) = conn.prepare(&insert_sql) {
                let in_tx = conn.execute_batch("BEGIN TRANSACTION;").is_ok();
                let mut failed = 0usize;
                for row in &table.rows {
                    let params: Vec<&dyn ToSql> = row.iter().map(|v| v as &dyn ToSql).collect();
                    if let Err(e) = stmt.execute(params_from_iter(params.iter())) {
                        failed += 1;
                        if failed == 1 {
                            tracing::warn!(target: "escurel", table = primary, error = %e, "viz sandbox row insert failed");
                        }
                    }
                }
                if in_tx {
                    let _ = conn.execute_batch("COMMIT;");
                }
                if failed > 1 {
                    tracing::warn!(target: "escurel", table = primary, failed, "viz sandbox skipped additional rows");
                }
            }
        }
        for alias in table.aliases.iter().skip(1) {
            let view_sql = format!(
                "CREATE VIEW {} AS SELECT * FROM {}",
                quote_ident(alias),
                quote_ident(primary)
            );
            let _ = conn.execute_batch(&view_sql);
        }
    }

    // Bind scalar page frontmatter values as session variables for `getvariable('...')`.
    if let Some(obj) = frontmatter.as_object() {
        for (k, v) in obj {
            if is_valid_identifier(k)
                && let Some(lit) = sql_literal_for_frontmatter(v)
            {
                let _ = conn.execute_batch(&format!("SET VARIABLE {k} = {lit};"));
            }
        }
    }

    // Lock down the sandbox BEFORE executing any page-authored SQL.
    if let Err(e) =
        conn.execute_batch("SET enable_external_access = false; SET lock_configuration = true;")
    {
        return blocks
            .iter()
            .filter(|b| !b.setup_only)
            .map(|b| RenderedVizBlock {
                index: b.index,
                label: b.label.clone(),
                caption: b.caption.clone(),
                kind: "chart".to_owned(),
                src: None,
                error: Some(format!("viz sandbox lock failed: {e}")),
            })
            .collect();
    }

    let mut watchdog = SessionWatchdog::arm(
        {
            let h = conn.interrupt_handle();
            move || h.interrupt()
        },
        VIZ_TIMEOUT,
    );

    let mut setup_error: Option<String> = None;
    for b in blocks.iter().filter(|b| b.setup_only && !b.is_json_spec) {
        if let Err(e) = conn.execute_batch(&b.content) {
            setup_error = Some(if watchdog.fired() {
                format!("setup chunk `{}` timed out", b.label)
            } else {
                format!("setup chunk `{}` failed: {e}", b.label)
            });
            break;
        }
    }

    let mut results = Vec::new();
    for b in blocks.iter().filter(|b| !b.setup_only) {
        if b.is_json_spec {
            let rendered = render_spec_checked(&b.content, &RenderLimits::default())
                .and_then(|svg| encode_svg_data_uri(&svg));
            results.push(match rendered {
                Ok(src) => RenderedVizBlock {
                    index: b.index,
                    label: b.label.clone(),
                    caption: b.caption.clone(),
                    kind: "chart".to_owned(),
                    src: Some(src),
                    error: None,
                },
                Err(err) => RenderedVizBlock {
                    index: b.index,
                    label: b.label.clone(),
                    caption: b.caption.clone(),
                    kind: "chart".to_owned(),
                    src: None,
                    error: Some(err),
                },
            });
            continue;
        }

        if let Some(err) = &setup_error {
            results.push(RenderedVizBlock {
                index: b.index,
                label: b.label.clone(),
                caption: b.caption.clone(),
                kind: classify_block_kind(&b.content),
                src: None,
                error: Some(err.clone()),
            });
            continue;
        }

        let multi = is_multi_panel_script(&b.content);
        let explicit_columns = viz_plan(&b.content)
            .iter()
            .any(|p| !p.setup && p.roles.iter().any(|(_, r)| matches!(r, Role::Columns)));
        let dash_opts = DashboardOptions {
            width: b.width.unwrap_or(opts.width).clamp(240, 1600),
            columns: if explicit_columns { 2 } else { 1 },
            panel_height: b.height.unwrap_or(DEFAULT_PANEL_HEIGHT).clamp(120, 1200),
            gap: 14,
            theme: Some(DEFAULT_LIGHT_THEME.to_owned()),
            variant: b.theme.unwrap_or(opts.theme).variant(),
            single: !multi,
            ..DashboardOptions::default()
        };
        let mut provider = DuckVizProvider {
            conn: &conn,
            errors: Vec::new(),
        };
        let rendered =
            render_dashboard_svg(&b.content, &mut provider, &dash_opts).and_then(|svg| {
                if !provider.errors.is_empty() {
                    return Err(provider.errors.join("; "));
                }
                encode_svg_data_uri(&svg)
            });
        let kind = classify_block_kind(&b.content);
        results.push(match rendered {
            Ok(src) => RenderedVizBlock {
                index: b.index,
                label: b.label.clone(),
                caption: b.caption.clone(),
                kind,
                src: Some(src),
                error: None,
            },
            Err(err) => RenderedVizBlock {
                index: b.index,
                label: b.label.clone(),
                caption: b.caption.clone(),
                kind,
                src: None,
                error: Some(if watchdog.fired() {
                    format!("visualization `{}` timed out", b.label)
                } else {
                    err
                }),
            },
        });
    }

    watchdog.disarm();
    results
}

impl Indexer {
    /// Render all embedded `anofox-visualization` blocks in a Markdown page body
    /// inside an ephemeral, locked-down in-memory DuckDB sandbox containing only
    /// ACL-authorised views referenced by the page.
    pub async fn render_page_viz(
        &self,
        body: &str,
        frontmatter: &serde_json::Value,
        caller: &AclCaller<'_>,
        opts: &VizRenderOptions,
    ) -> Vec<RenderedVizBlock> {
        let blocks = extract_viz_blocks(body);
        if !blocks.iter().any(|b| !b.setup_only) {
            return Vec::new();
        }
        let refs = referenced_identifiers(&blocks);
        let mut tables: Vec<HydratedTable> = Vec::new();
        let mut seen_aliases: HashSet<String> = HashSet::new();

        // 1. Hydrate referenced `sql_view` skills with `instances: rows`.
        if let Ok(skills) = self.list_skills().await {
            for s in skills {
                if s.backend.kind != BackendKind::SqlView || s.backend.rows.is_none() {
                    continue;
                }
                let Ok(Some(src)) = self.rows_source(&s.id).await else {
                    continue;
                };
                let skill_lc = s.id.to_ascii_lowercase();
                let view_lc = src.view.to_ascii_lowercase();
                if !refs.contains(&skill_lc) && !refs.contains(&view_lc) {
                    continue;
                }
                if let Err(err) =
                    crate::backend::sql_view::materialise_view_on(self, &src.view, &src.sql, false)
                        .await
                {
                    tracing::warn!(
                        target: "escurel",
                        skill = %s.id,
                        view = %src.view,
                        error = %err,
                        "viz sandbox skipped sql_view skill materialisation"
                    );
                    continue;
                }
                let Ok((columns, raw_rows)) =
                    read_view_typed(self, &src.view, MAX_VIZ_HYDRATE_ROWS).await
                else {
                    continue;
                };
                // Enforce per-row ACL fail-closed before copying into the sandbox.
                // Admin callers skip per-row checks for fast bulk hydration (e.g. ~2,700 CSV rows).
                let allowed_rows = if caller.is_admin {
                    raw_rows
                } else {
                    let mut filtered = Vec::with_capacity(raw_rows.len());
                    for row in raw_rows {
                        let mut fm = serde_json::Map::new();
                        for ((col_name, _), val) in columns.iter().zip(row.iter()) {
                            let key = src
                                .project
                                .get(col_name)
                                .map(String::as_str)
                                .unwrap_or(col_name.as_str());
                            fm.insert(key.to_owned(), duck_value_to_json(val));
                        }
                        let ok = self
                            .may_read_instance(caller, &src.skill, &serde_json::Value::Object(fm))
                            .await
                            .unwrap_or(false);
                        if ok {
                            filtered.push(row);
                        }
                    }
                    filtered
                };
                let mut aliases = Vec::new();
                for cand in [s.id.clone(), src.view.clone()] {
                    let lc = cand.to_ascii_lowercase();
                    if seen_aliases.insert(lc) {
                        aliases.push(cand);
                    }
                }
                if !aliases.is_empty() {
                    tables.push(HydratedTable {
                        aliases,
                        columns,
                        rows: allowed_rows,
                    });
                }
            }
        }

        // 2. Hydrate referenced whole-view `sql_view` overlay instances.
        let overlay_candidates: Vec<(String, String, Option<String>, String, serde_json::Value)> = {
            let conn = self.conn.lock().await;
            let sql = "SELECT page_id, skill, slug, json_extract_string(frontmatter, '$.backend_ref.view'), frontmatter::VARCHAR \
                       FROM pages WHERE page_type = 'instance' \
                       AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view'";
            conn.prepare(sql)
                .and_then(|mut stmt| {
                    let rows = stmt
                        .query_map([], |r| {
                            let page_id: String = r.get(0)?;
                            let skill: String = r.get(1)?;
                            let slug: Option<String> = r.get(2)?;
                            let view: Option<String> = r.get(3)?;
                            let fm_s: String = r.get(4)?;
                            Ok((page_id, skill, slug, view, fm_s))
                        })?
                        .filter_map(Result::ok)
                        .filter_map(|(page_id, skill, slug, view, fm_s)| {
                            let view = view?;
                            if !is_managed_view(&view) {
                                return None;
                            }
                            let fm = serde_json::from_str::<serde_json::Value>(&fm_s).ok()?;
                            Some((page_id, skill, slug, view, fm))
                        })
                        .collect();
                    Ok(rows)
                })
                .unwrap_or_default()
        };
        for (page_id, skill, slug, view, fm) in overlay_candidates {
            let view_lc = view.to_ascii_lowercase();
            let slug_lc = slug.as_deref().map(str::to_ascii_lowercase);
            let matched =
                refs.contains(&view_lc) || slug_lc.as_deref().is_some_and(|sl| refs.contains(sl));
            if !matched {
                continue;
            }
            if !self
                .is_owned_sql_view(&page_id, &skill, &view)
                .await
                .unwrap_or(false)
            {
                continue;
            }
            if !self
                .may_read_instance(caller, &skill, &fm)
                .await
                .unwrap_or(false)
            {
                continue;
            }
            let Ok((columns, rows)) = read_view_typed(self, &view, MAX_VIZ_HYDRATE_ROWS).await
            else {
                continue;
            };
            let mut aliases = Vec::new();
            if let Some(sl) = slug
                && seen_aliases.insert(sl.to_ascii_lowercase())
            {
                aliases.push(sl);
            }
            if seen_aliases.insert(view_lc) {
                aliases.push(view);
            }
            if !aliases.is_empty() {
                tables.push(HydratedTable {
                    aliases,
                    columns,
                    rows,
                });
            }
        }

        // 3. Optional ACL-filtered `corpus_pages` snapshot.
        if refs.contains("corpus_pages") {
            let raw_pages: Vec<(String, String, String, String, serde_json::Value)> = {
                let conn = self.conn.lock().await;
                conn.prepare(
                    "SELECT page_id, skill, coalesce(slug, ''), frontmatter::VARCHAR \
                     FROM pages WHERE page_type = 'instance' LIMIT 5000",
                )
                .and_then(|mut stmt| {
                    let rows = stmt
                        .query_map([], |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, String>(2)?,
                                r.get::<_, String>(3)?,
                            ))
                        })?
                        .filter_map(Result::ok)
                        .filter_map(|(pid, skill, slug, fm_s)| {
                            let fm = serde_json::from_str::<serde_json::Value>(&fm_s).ok()?;
                            let title = fm
                                .get("title")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or(&slug)
                                .to_owned();
                            Some((pid, skill, slug, title, fm))
                        })
                        .collect();
                    Ok(rows)
                })
                .unwrap_or_default()
            };
            let mut rows = Vec::new();
            for (pid, skill, slug, title, fm) in raw_pages {
                if self
                    .may_read_instance(caller, &skill, &fm)
                    .await
                    .unwrap_or(false)
                {
                    let status = fm
                        .get("status")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let fm_text = fm.to_string();
                    rows.push(vec![
                        DuckValue::Text(pid),
                        DuckValue::Text(skill),
                        DuckValue::Text(slug),
                        DuckValue::Text(title),
                        DuckValue::Text(status),
                        DuckValue::Text(fm_text),
                    ]);
                }
            }
            if seen_aliases.insert("corpus_pages".to_owned()) {
                tables.push(HydratedTable {
                    aliases: vec!["corpus_pages".to_owned()],
                    columns: vec![
                        ("page_id".to_owned(), "VARCHAR".to_owned()),
                        ("skill".to_owned(), "VARCHAR".to_owned()),
                        ("slug".to_owned(), "VARCHAR".to_owned()),
                        ("title".to_owned(), "VARCHAR".to_owned()),
                        ("status".to_owned(), "VARCHAR".to_owned()),
                        ("frontmatter".to_owned(), "VARCHAR".to_owned()),
                    ],
                    rows,
                });
            }
        }

        let fm_owned = frontmatter.clone();
        let opts_owned = *opts;
        tokio::task::spawn_blocking(move || {
            run_sandboxed_blocks(&blocks, tables, &fm_owned, opts_owned)
        })
        .await
        .unwrap_or_else(|e| {
            vec![RenderedVizBlock {
                index: 0,
                label: "viz-0".to_owned(),
                caption: None,
                kind: "chart".to_owned(),
                src: None,
                error: Some(format!("viz worker failed: {e}")),
            }]
        })
    }
}

async fn read_view_typed(
    indexer: &Indexer,
    view: &str,
    limit: usize,
) -> Result<(Vec<(String, String)>, Vec<Vec<DuckValue>>), String> {
    if !is_managed_view(view) {
        return Err(format!("refusing non-managed view {view:?}"));
    }
    let conn = indexer.conn.lock().await;
    let columns = describe(&conn, view).map_err(|e| e.to_string())?;
    if columns.is_empty() {
        return Ok((columns, Vec::new()));
    }
    let sql = format!("SELECT * FROM {view} LIMIT {limit}");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows_iter = stmt.query([]).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    while let Some(row) = rows_iter.next().map_err(|e| e.to_string())? {
        let mut vals = Vec::with_capacity(columns.len());
        for i in 0..columns.len() {
            let v: DuckValue = row.get(i).map_err(|e| e.to_string())?;
            vals.push(v);
        }
        rows.push(vals);
    }
    Ok((columns, rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Migrator;
    use crate::backend::{SqlConnector, SqlViewBackend, SqlViewBinding};
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_storage::{FsStore, LaneStore};
    use std::sync::Arc;

    fn test_indexer() -> (Arc<Indexer>, tempfile::TempDir) {
        let store_dir = tempfile::tempdir().unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let conn = Connection::open_in_memory().unwrap();
        Migrator::up(&conn).unwrap();
        let idx = Arc::new(Indexer::new(store, embedder, conn, "test").unwrap());
        (idx, store_dir)
    }

    fn decode_data_svg(uri: &str) -> String {
        let b64 = uri
            .strip_prefix("data:image/svg+xml;base64,")
            .expect("svg data uri");
        let bytes = BASE64.decode(b64).expect("valid base64");
        String::from_utf8(bytes).expect("utf8 svg")
    }

    #[test]
    fn extracts_viz_blocks_and_ignores_plain_sql() {
        let md = r#"
# Report

```sql
SELECT * FROM plain_example;
```

```{sql}
#| include: false
CREATE TEMP TABLE t AS SELECT 'a' AS k, 3 AS v;
```

```{sql}
#| label: fig-bars
#| fig-cap: "Bars by key"
#| height: 280
SELECT k::XAXIS, v::BARCHART FROM t;
```

```anofox-viz
#| tbl-cap: Summary table
SELECT 'Fasteners' AS "Supplier"::TABLE, 92 AS "On time %";
```
"#;
        let blocks = extract_viz_blocks(md);
        assert_eq!(blocks.len(), 3, "plain sql must be ignored");
        assert!(blocks[0].setup_only);
        assert!(!blocks[1].setup_only);
        assert_eq!(blocks[1].index, 0);
        assert_eq!(blocks[1].label, "fig-bars");
        assert_eq!(blocks[1].caption.as_deref(), Some("Bars by key"));
        assert_eq!(blocks[1].height, Some(280));
        assert_eq!(blocks[2].index, 1);
        assert_eq!(blocks[2].caption.as_deref(), Some("Summary table"));
    }

    #[tokio::test]
    async fn renders_bar_kpi_and_sparkline_table_to_safe_svg() {
        let (idx, _dir) = test_indexer();
        let md = r#"
```{sql}
#| label: fig-sales
SELECT k::XAXIS, v::BARCHART, 'Units'::TITLE
FROM (VALUES ('Fasteners', 10), ('Castings', 24)) t(k, v);
```

```{sql}
#| label: kpi-strip
SELECT 'Summary'::GROUP;
SELECT 92::PERCENT, 88::DELTA, 'On time'::LABEL, '<80:bad; <90:warn; good'::THRESHOLDS;
SELECT 14.5::METRIC, 13.0::DELTA_LOWER_GOOD, 'Mean LT'::LABEL;
SELECT 1::ENDGROUP;
```

```{sql}
#| label: tbl-score
SELECT supplier AS "Supplier"::TABLE,
       status AS "Status"::BADGE,
       trend AS "Monthly"::SPARKLINE
FROM (VALUES ('Castings', 'late', [13.5, 14.2, 16.0, 19.4])) t(supplier, status, trend);
```
"#;
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let rendered = idx
            .render_page_viz(
                md,
                &serde_json::json!({}),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(rendered.len(), 3);
        for r in &rendered {
            assert!(r.error.is_none(), "block {} failed: {:?}", r.label, r.error);
            let svg = decode_data_svg(r.src.as_deref().expect("src"));
            assert!(svg.contains("<svg"), "{}: missing <svg", r.label);
            assert!(!svg.to_ascii_lowercase().contains("<script"));
        }
        assert_eq!(rendered[0].kind, "chart");
        assert_eq!(rendered[1].kind, "kpi");
        assert_eq!(rendered[2].kind, "table");
        let tbl_svg = decode_data_svg(rendered[2].src.as_deref().unwrap());
        assert!(tbl_svg.contains("Castings"), "table missing row label");
        assert!(
            tbl_svg.contains("polyline") || tbl_svg.contains("path"),
            "sparkline missing stroke"
        );
    }

    #[tokio::test]
    async fn hydrates_authorized_csv_rows_and_runs_setup_macros() {
        let (idx, dir) = test_indexer();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            data_dir.join("suppliers.csv"),
            "supplier_id,name,promised_days\nSUP-01,Fasteners,7\nSUP-04,Castings,14\n",
        )
        .unwrap();
        idx.set_workspace_data_root(data_dir);
        let skill_md = r#"---
kind: skill
id: suppliers
description: Suppliers CSV
backend:
  kind: sql_view
  instances: rows
  key: [supplier_id]
  source:
    connector: csv_dir
    relation: data/suppliers.csv
---
Suppliers
"#;
        idx.update_page("markdown/skills/suppliers.md", skill_md)
            .await
            .unwrap();
        let md = r#"
```{sql}
#| include: false
CREATE OR REPLACE MACRO doubled(x) AS x * 2;
```

```{sql}
#| label: fig-sup
SELECT name::XAXIS, doubled(promised_days)::BARCHART, 'Promised x2'::TITLE
FROM suppliers ORDER BY name;
```
"#;
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let out = idx
            .render_page_viz(
                md,
                &serde_json::json!({ "supplier_id": "SUP-04" }),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(out.len(), 1);
        assert!(out[0].error.is_none(), "err: {:?}", out[0].error);
        let svg = decode_data_svg(out[0].src.as_deref().unwrap());
        assert!(svg.contains("Castings") && svg.contains("Fasteners"));
    }

    #[tokio::test]
    async fn sandbox_blocks_external_access_and_internal_tables() {
        let (idx, dir) = test_indexer();
        let secret = dir.path().join("secret.csv");
        std::fs::write(&secret, "k,v\nsecret,1\n").unwrap();
        let md = format!(
            r#"
```{{sql}}
#| label: escape-csv
SELECT k::XAXIS, v::BARCHART FROM read_csv('{}');
```

```{{sql}}
#| label: internal-creds
SELECT name::XAXIS, 1::BARCHART FROM external_credentials;
```

```{{sql}}
#| label: reenable-external
SET enable_external_access = true;
SELECT 'x'::XAXIS, 1::BARCHART;
```
"#,
            secret.display().to_string().replace('\\', "/")
        );
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let out = idx
            .render_page_viz(
                &md,
                &serde_json::json!({}),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(out.len(), 3);
        for r in &out {
            assert!(r.src.is_none(), "{} must not render", r.label);
            assert!(r.error.is_some(), "{} must return error", r.label);
        }
    }

    #[tokio::test]
    async fn acl_denied_sql_view_is_not_hydrated() {
        let (idx, dir) = test_indexer();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(data_dir.join("priv.csv"), "k,v\nsecret,42\n").unwrap();
        idx.set_workspace_data_root(data_dir);
        let backend = SqlViewBackend::new(Arc::clone(&idx));
        let binding = SqlViewBinding {
            connector: SqlConnector::CsvDir,
            attach: None,
            relation: "data/priv.csv".to_owned(),
            filter: None,
            project: BTreeMap::new(),
            search_text: Vec::new(),
        };
        backend
            .create_instance("secret_feed", &binding, "private_rows", "restricted")
            .await
            .unwrap();
        // Set owner-private ACL on the overlay page.
        let pid = "markdown/instances/secret_feed/private_rows.md";
        let md_page = idx.read_page_markdown(pid).await.unwrap().unwrap();
        let updated = md_page.replacen("---\n", "---\nacl:\n  read: [alice]\n", 1);
        idx.update_page(pid, &updated).await.unwrap();

        let md = r#"
```{sql}
#| label: peek
SELECT k::XAXIS, v::BARCHART FROM private_rows;
```
"#;
        let bob = AclCaller {
            subject: "bob",
            is_admin: false,
            ..Default::default()
        };
        let out = idx
            .render_page_viz(
                md,
                &serde_json::json!({}),
                &bob,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(out.len(), 1);
        assert!(out[0].src.is_none(), "bob must not read alice's view");
        assert!(out[0].error.is_some(), "bob must see error");
    }
}
