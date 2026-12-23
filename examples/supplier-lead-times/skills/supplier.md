---
kind: skill
id: supplier
title: Supplier
summary: Suppliers delivering raw materials and components, backed live by data/suppliers.csv.
description: Supplier master records backed read-only by data/suppliers.csv, with linked Markdown notes and per-supplier lead-time charts.
backend:
  kind: sql_view
  instances: rows
  key: [supplier_id]
  linked: true
  filterable: [region, name]
  searchable: [name, region]
  source:
    connector: csv_dir
    relation: data/suppliers.csv
  project:
    supplier_id: supplier_id
    name: name
    region: region
    promised_days: promised_days
optional_frontmatter: [supplier_id, name, region, promised_days]
---

# supplier

Live supplier master rows from `data/suppliers.csv` (`instances: rows`, `connector: csv_dir`).
Each row is addressable via `[[supplier::SUP-04]]` and may carry linked Markdown notes with
supplier-scoped `anofox-visualization` charts using `getvariable('supplier_id')`.
