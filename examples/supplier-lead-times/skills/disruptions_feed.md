---
kind: skill
id: disruptions_feed
role: helper
title: Disruptions Feed
summary: Supplier disruption windows backed live by data/disruptions.csv.
description: Operational shutdowns, capacity outages, port congestion, and weather windows from data/disruptions.csv.
backend:
  kind: sql_view
  instances: rows
  key: [supplier_id, start_date]
  filterable: [supplier_id, kind]
  searchable: [what, kind]
  source:
    connector: csv_dir
    relation: data/disruptions.csv
optional_frontmatter: [supplier_id, start_date, end_date, kind, what]
---

# disruptions_feed

Read-only disruption calendar feed from `data/disruptions.csv`.
