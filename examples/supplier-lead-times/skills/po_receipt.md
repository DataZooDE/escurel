---
kind: skill
id: po_receipt
role: helper
title: PO Receipt
summary: Goods receipts per PO line backed live by data/po_receipt.csv.
description: Goods receipt events matching purchase-order lines (WeightedMeanReceipt lead time).
backend:
  kind: sql_view
  instances: rows
  key: [receipt_id]
  filterable: [po_id, sku_id]
  source:
    connector: csv_dir
    relation: data/po_receipt.csv
optional_frontmatter: [po_id, line_id, sku_id, receipt_id, received_at, received_qty]
---

# po_receipt

Read-only goods receipt feed from `data/po_receipt.csv`.
