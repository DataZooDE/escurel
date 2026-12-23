---
kind: skill
id: decision
title: Decision
summary: Purchasing and safety-stock recalibration decisions requiring human approval.
description: Human-in-the-loop planning decisions linked to motivating expectations and supporting evidence.
autonomy: review
required_frontmatter: [title, at, status]
optional_frontmatter: [supplier, decided_by, motivated_by, justified_by, impact_eur, summary]
fields:
  - {name: title, kind: string, required: true}
  - {name: at, kind: date, required: true}
  - {name: status, kind: enum, values: [proposed, approved, active, superseded, orphaned], required: true}
  - {name: supplier, kind: link, to: supplier}
  - {name: decided_by, kind: string}
  - {name: motivated_by, kind: link, to: expectation}
  - {name: justified_by, kind: link, to: [dashboard, disruption, document]}
  - {name: impact_eur, kind: float, render: money}
---

# decision

Purchasing and inventory planning decisions. Because `autonomy: review` is enabled, agent writes
create pending drafts displayed with the 5-second Approval Card before anything is applied.
