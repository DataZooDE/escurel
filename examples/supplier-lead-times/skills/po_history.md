---
kind: skill
id: po_history
role: helper
title: PO History
summary: Purchase-order lines (inventory-rs contract v1) backed live by data/po_history.csv.
description: Purchase-order lines from Jan 2025 to Sep 2026 in inventory-rs contract v1 layout.
backend:
  kind: sql_view
  instances: rows
  key: [po_id, line_id]
  filterable: [supplier_id, sku_id, status]
  source:
    connector: csv_dir
    relation: data/po_history.csv
optional_frontmatter: [po_id, line_id, supplier_id, sku_id, ordered_at, promised_at, ordered_qty, status]
---

# po_history

Read-only purchase-order line feed from `data/po_history.csv`.
