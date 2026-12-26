---
kind: skill
id: calibration_proposals
role: helper
title: Calibration Proposals
summary: Lead-time mean and spread recalibration proposals backed live by data/proposals.csv.
description: Guarded-auto and planner-escalated lead-time recalibration proposals from data/proposals.csv.
backend:
  kind: sql_view
  instances: rows
  key: [id]
  filterable: [supplier_id, status, trigger]
  searchable: [reason, status]
  source:
    connector: csv_dir
    relation: data/proposals.csv
optional_frontmatter: [id, supplier_id, ds, parameter, old_num, new_num, status, trigger, reason]
---

# calibration_proposals

Read-only recalibration proposal feed from `data/proposals.csv`.
