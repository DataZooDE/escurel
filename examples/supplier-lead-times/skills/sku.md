---
kind: skill
id: sku
title: SKU
summary: Purchased items and demand/cost parameters backed live by data/items.csv.
description: Item master rows from data/items.csv used for King's safety-stock formula and supplier exposure analysis.
backend:
  kind: sql_view
  instances: rows
  key: [sku_id]
  linked: true
  filterable: [supplier_id]
  searchable: [description]
  source:
    connector: csv_dir
    relation: data/items.csv
  project:
    sku_id: sku_id
    supplier_id: supplier_id
    description: description
    demand_mean: demand_mean
    demand_std_dev: demand_std_dev
    unit_cost: unit_cost
    review_days: review_days
optional_frontmatter: [sku_id, supplier_id, description, demand_mean, demand_std_dev, unit_cost, review_days]
---

# sku

Live item master rows from `data/items.csv`. Referenced by `po_history`, `po_receipt`, and
King's safety-stock calculations in the `dashboard` analytics reports.
