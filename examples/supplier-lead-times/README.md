# supplier-lead-times

End-to-end showcase tenant combining Escurel's knowledge graph, live CSV `sql_view` backends,
human-review drafts, ADR-0010 expectation-drift provenance, German/English document ingestion,
and embedded **`anofox-visualization`** charts, KPI strips, and sparkline tables inside Markdown
pages.

Based on DataZoo's synthetic dataset from
`anofox-visualization/web/data/supplier-lead-times/` (seed 7, deterministic):
6 suppliers, 15 SKUs, 873 PO lines, 986 goods receipts, 7 disruptions, 854 CUSUM monitor rows,
and 110 recalibration proposals.

## Features Exercised

- **Live `csv_dir` `sql_view` rows (`instances: rows`):** `supplier`, `sku`, `po_history`,
  `po_receipt`, `disruptions_feed`, `lead_time_monitor`, `calibration_proposals`.
- **Embedded `anofox-visualization` Markdown reports:**
  - `dashboard/q3-2026-supplier-reliability.md` — KPI strip, reliability boxplot, promised vs
    actual range scatter, scorecard table with monthly sparklines, and King's safety-stock bar chart.
  - `dashboard/castings-drift-investigation.md` — rolling 8-week lead-time fan chart with
    nested 95/80/50% bands and disruption tracks, CUSUM alarm trajectory, and proposals table.
  - `supplier/SUP-04.md` — linked overlay on a live `sql_view` row using `getvariable('supplier_id')`.
- **ADR-0010 expectation drift:** `decision/castings-q1-reorder-policy` was motivated by
  `expectation/castings-lt-14d`, later superseded by `expectation/castings-lt-18d`.
- **Human-gated approvals (`autonomy: review`):** `decision`, `expectation`, `triage_drift_alarm`.
- **German & English document search:** `seed_docs/` includes UTF-8 and Windows-1252-compatible
  German inspection notes (`Prüfbericht`, `Übermaß`, `Ofen-Neuzustellung`, `€`).
