---
kind: skill
id: lead_time_monitor
role: helper
title: Lead-Time Monitor
summary: One-sided CUSUM drift monitor output backed live by data/lead_time_monitor.csv.
description: Per-line lead-time error and CUSUM alarm states emitted by inventory-monitor simulation.
backend:
  kind: sql_view
  instances: rows
  key: [supplier_id, po_id]
  filterable: [supplier_id, state]
  source:
    connector: csv_dir
    relation: data/lead_time_monitor.csv
optional_frontmatter: [supplier_id, po_id, closed_at, lead_time_days, assumed_lead_time, cusum, state]
---

# lead_time_monitor

Read-only CUSUM drift monitor feed from `data/lead_time_monitor.csv`.
