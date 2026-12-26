---
kind: skill
id: expectation
title: Expectation
summary: Revisable planning assumptions (lead times, SLA tolerances) tracked for ADR-0010 drift.
description: "A concrete planning assumption whose supersession chain lets provenance_report(kind: 'drift') flag stale decisions."
autonomy: review
required_frontmatter: [at, statement, status]
optional_frontmatter: [title, supplier, supersedes, confidence]
fields:
  - {name: title, kind: string}
  - {name: at, kind: date, required: true}
  - {name: statement, kind: string, required: true}
  - {name: status, kind: enum, values: [current, superseded, withdrawn], required: true}
  - {name: supplier, kind: link, to: supplier}
  - {name: supersedes, kind: link, to: expectation}
  - {name: confidence, kind: enum, values: [high, medium, low]}
---

# expectation

Tracks contracted and planned lead-time assumptions. When real delivery performance drifts and a
new expectation `supersedes` an older one, `provenance_report(kind: "drift")` surfaces every
decision still `motivated_by` the superseded assumption.
