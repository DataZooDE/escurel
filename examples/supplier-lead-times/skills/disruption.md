---
kind: skill
id: disruption
title: Disruption
summary: Supplier outages, furnace relinings, shutdowns, and logistics bottlenecks.
description: Structured records for supplier disruptions linked to affected suppliers and ingested documents.
autonomy: auto
required_frontmatter: [title, supplier, start_date, disruption_type]
optional_frontmatter: [end_date, severity, source_doc, summary]
fields:
  - {name: title, kind: string, required: true}
  - {name: supplier, kind: link, to: supplier, required: true}
  - {name: start_date, kind: date, required: true}
  - {name: end_date, kind: date}
  - {name: disruption_type, kind: enum, values: [capacity, shutdown, port congestion, weather], required: true}
  - {name: severity, kind: enum, values: [low, medium, high, critical]}
  - {name: source_doc, kind: link, to: document}
---

# disruption

Narrative context for spikes visible on the `anofox-visualization` lead-time charts and tracks.
