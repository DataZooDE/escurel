---
kind: skill
id: escurel-skill-improvement
description: Propose an instruction change from selected run evidence and evaluate it before human review.
autonomy: review
requires:
  labels: ["escurel:skill-improvement-v1"]
instance_acl: false
acl:
  read: [admin]
  create: [admin]
  update: [admin]
  delete: [admin]
---
# Improve an existing skill

Process a gateway-bound request using the runner's retained source policy.
Generate one instruction-only candidate. Preserve its complete frontmatter.
A failed run is evidence to investigate, not proof of an instruction defect.
Do not change a skill to work around unavailable tools, permissions, or services.

The runner evaluates the captured baseline and candidate with the bound model
and an owner-reviewed suite. Evaluation is text-only and has no callable tools.
Private acceptance cases never enter the proposer context. Unsupported or
missing evidence is unavailable, never a pass. Store a held draft and an
evaluation result; a separate human reviewer decides whether to promote it.
