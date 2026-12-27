---
kind: skill
id: dashboard
role: report
title: Dashboard
summary: Markdown analytics reports with embedded anofox-visualization charts, KPIs, and tables.
description: Executive and operational Markdown pages embedding live SQL chunks rendered to SVG by anofox-visualization.
autonomy: auto
required_frontmatter: [title]
optional_frontmatter: [summary, owner, period, tags]
fields:
  - {name: title, kind: string, required: true}
  - {name: period, kind: string}
  - {name: owner, kind: string}
  - {name: tags, kind: string}
---

# dashboard

Markdown analytics reports that embed `{sql}` / `anofox-viz` chunks rendered server-side to
drawing-only SVGs by `anofox-visualization`. Setup chunks (`#| include: false`) run silently in
the ephemeral DuckDB sandbox before visible KPI, chart, and table panels render.
