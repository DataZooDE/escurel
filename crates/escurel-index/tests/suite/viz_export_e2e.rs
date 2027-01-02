//! Realistic end-to-end integration test for `export_page_html` (P2-9):
//! real `FsStore` + real DuckDB `Indexer` + real `anofox-visualization` SVG
//! rendering + standalone HTML export with Markdown images & full GFM parity.

use std::sync::Arc;

use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::acl::AclCaller;
use escurel_index::viz::{VizRenderOptions, VizTheme};
use escurel_index::viz_export::export_page_html;
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, Key, LaneStore};
use tempfile::TempDir;

const TENANT: &str = "acme";

const SKILL_SUPPLIER: (&str, &str) = (
    "markdown/skills/supplier.md",
    "---\n\
     kind: skill\n\
     id: supplier\n\
     description: External supplier record.\n\
     ---\n\
     # supplier\n",
);

const INSTANCE_ACME: (&str, &str) = (
    "markdown/instances/supplier/acme.md",
    "---\n\
     kind: instance\n\
     skill: supplier\n\
     id: acme\n\
     title: Acme GmbH\n\
     ---\n\
     # Acme GmbH\n\
     \n\
     Key European supplier.\n",
);

const SKILL_REPORT: (&str, &str) = (
    "markdown/skills/report.md",
    "---\n\
     kind: skill\n\
     id: report\n\
     description: Architecture and supplier review report.\n\
     ---\n\
     # report\n",
);

const INSTANCE_REVIEW_REPORT: (&str, &str) = (
    "markdown/instances/report/q4-architecture-review.md",
    r#"---
kind: instance
skill: report
id: q4-architecture-review
title: Q4 Architecture & Supplier Review
---
# Q4 Architecture & Supplier Review

![diagram](https://example.com/arch.png)

![xss](javascript:alert(1))

> [!WARNING]
> Do not skip ~~strike~~ _em_ checks on snake_case_id before approving [[supplier::acme|Acme GmbH]].

Checklist:

- [ ] Audit deployment graph
- [x] Verify supplier [[supplier::acme|Acme GmbH]]
  - [x] Confirm ISO certificate
  - [ ] Archive signed addendum

Nested structure:

- Phase 1
  - Collect telemetry
    - Verify `snake_case_id` metrics
  1. Export HTML report
  2. Share with stakeholders
- Phase 2

```{sql}
#| label: quarterly-score
#| fig-cap: "Supplier quarterly score"
SELECT 'Q1'::XAXIS, 88::BARCHART
UNION ALL
SELECT 'Q2'::XAXIS, 94::BARCHART;
```
"#,
);

#[tokio::test]
async fn realistic_e2e_export_page_html_gfm_images_and_real_viz() {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let duckdb_path = db_dir.path().join("escurel.duckdb");

    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(&duckdb_path).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap();

    for (path, md) in [
        SKILL_SUPPLIER,
        INSTANCE_ACME,
        SKILL_REPORT,
        INSTANCE_REVIEW_REPORT,
    ] {
        let key = Key::new(TENANT, path.to_owned()).unwrap();
        store
            .write(&key, Bytes::from_static(md.as_bytes()))
            .await
            .unwrap();
        indexer.update_page(path, md).await.unwrap();
    }

    // Read the stored page back through the real Indexer::expand path.
    let expanded = indexer
        .expand(
            "markdown/instances/report/q4-architecture-review.md",
            None,
            None,
        )
        .await
        .expect("expand stored report")
        .expect("report page exists");
    let title = expanded
        .frontmatter
        .get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Q4 Architecture & Supplier Review");

    // Render the real {sql} chart block through anofox-visualization + DuckDB sandbox.
    let caller = AclCaller {
        subject: "owner",
        is_admin: true,
        ..AclCaller::default()
    };
    let viz_opts = VizRenderOptions {
        width: 760,
        theme: VizTheme::Light,
    };
    let rendered = indexer
        .render_page_viz(&expanded.body, &expanded.frontmatter, &caller, &viz_opts)
        .await;
    assert_eq!(rendered.len(), 1, "expected 1 rendered viz block");
    assert!(
        rendered[0].error.is_none(),
        "real anofox-visualization render failed: {:?}",
        rendered[0].error
    );

    // Export standalone HTML via export_page_html.
    let html =
        export_page_html(title, &expanded.body, &rendered, VizTheme::Light).expect("html export");

    // 1. Safe Markdown image rendered properly; malicious javascript: image neutralized (zero XSS).
    assert!(!html.contains("!<a "), "image must not be mangled into !<a");
    assert!(
        html.contains(r#"<img src="https://example.com/arch.png" alt="diagram" loading="lazy">"#)
    );
    assert!(
        !html.to_ascii_lowercase().contains("javascript:"),
        "javascript: scheme must never appear in exported HTML"
    );
    assert!(!html.to_ascii_lowercase().contains("<script"));
    assert!(html.contains(
        "default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';"
    ));

    // 2. GFM alert callout, strikethrough, underscore emphasis + intra-word underscore preservation.
    assert!(html.contains(r#"<div class="md-alert md-alert-warning" role="note">"#));
    assert!(html.contains(r#"<div class="md-alert-title">Warning</div>"#));
    assert!(html.contains("<del>strike</del>"));
    assert!(html.contains("<em>em</em>"));
    assert!(html.contains("snake_case_id"));
    assert!(!html.contains("<em>case</em>"));

    // 3. Escurel wikilink rendered as styled semantic chip.
    assert!(html.contains(
        r#"<span class="wikilink" data-wikilink="supplier::acme" title="supplier::acme">Acme GmbH</span>"#
    ));

    // 4. Task lists with accessible disabled checkboxes.
    assert!(html.contains(r#"<ul class="has-tasks">"#));
    assert!(html.contains(r#"<li class="task-item">"#));
    assert!(html.contains(r#"type="checkbox" class="task-checkbox" disabled"#));
    assert!(html.contains(r#"disabled checked aria-label="Completed:"#));

    // 5. Nested lists (<ul> inside <li>, <ol> inside <li>).
    assert!(html.contains(
        "<li>Phase 1<ul><li>Collect telemetry<ul><li>Verify <code>snake_case_id</code> metrics</li></ul></li></ul><ol><li>Export HTML report</li><li>Share with stakeholders</li></ol></li>"
    ));

    // 6. Real DuckDB-rendered SVG embedded as validated data URI.
    assert!(html.contains(r#"<figure class="anofox-viz">"#));
    assert!(html.contains("data:image/svg+xml;base64,"));
    assert!(html.contains("<figcaption>Supplier quarterly score</figcaption>"));
}
