---
kind: skill
id: triage_drift_alarm
title: Triage Drift Alarm
role: process
summary: Investigate a CUSUM lead-time drift alarm and propose a recalibration decision draft.
description: Runner-executable triage workflow triggered when a supplier CUSUM crosses its alarm threshold.
autonomy: review
harness: claude
required_frontmatter: [supplier]
optional_frontmatter: [po_id, cusum]
---

# triage_drift_alarm

When a `lead_time_monitor` CUSUM alarm event arrives in the Inbox:

1. Expand the affected `[[supplier::*]]` page and `[[dashboard::castings-drift-investigation]]`.
2. Search ingested `document` notices (German & English) for root causes (e.g. furnace relining,
   port congestion, quality deviations).
3. Draft a `decision` update proposing revised `lead_time_mean` / `lead_time_std_dev` and safety
   stock impact in EUR — held for human approval via `autonomy: review`.
