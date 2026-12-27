# examples/

Top-level home for tenants that document escurel by example. Each
subdirectory is a self-contained tenant — `skills/` declaring page
types, `instances/` carrying memories — that escurel parses, indexes,
and serves like any other tenant.

Use these to:

- Drive integration tests against real markdown (no fixtures derived
  from synthetic shapes).
- Seed local demos and UI fixture suites so clients ship with a
  working corpus.
- Reach for as starting points when modelling a new domain — copy a
  tenant, rename, edit.

## Tenants

- [`chat/`](chat/) — the chat corpus (`conversation` + `chat` skills) for
  the governed chat agent; seed with `ESCUREL_SEED_DIR=examples/chat/seed`.
- [`crm-demo/`](crm-demo/) — a five-instance sales-lifecycle chain
  (engagement → lead → opportunity → project) plus the supporting
  customer and contact skills. Companion to the
  [skill-based CRM UX brief](../docs/notes/) — see scenario A
  (Hoffmann) for the chain modelled here.
- [`personal-kb/`](personal-kb/) — a minimal 5-skill starter pack
  (`note`, `project`, `decision`, `person`, and `document` accepting
  PDF/DOCX/PPTX/XLSX/MD/TXT) for personal second brains and small teams.
- [`project-memory/`](project-memory/) — a 15-skill hypothesis-centric
  and expectation-aware provenance graph starter pack (Stakeholder, Goal,
  Expectation, Constraint, Hypothesis, Analysis, Result, Decision, …)
  companion to [ADR-0010](../docs/adr/0010-project-memory-provenance-graph.md).
- [`supplier-lead-times/`](supplier-lead-times/) — end-to-end supply-chain
  scenario combining live `csv_dir` `sql_view` rows (6 suppliers, 15 SKUs,
  873 PO lines, 986 receipts, CUSUM monitor), embedded `anofox-visualization`
  charts/KPIs/sparkline tables in Markdown pages, ADR-0010 expectation drift,
  German/English document ingestion, and human-gated approval decisions.
