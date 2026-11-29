---
kind: skill
id: escurel-evaluation-suite
description: An owner-reviewed acceptance and regression suite for text-only skill evaluation.
visibility: owner
owner_field: owner
required_frontmatter: [owner]
instance_acl: false
acl:
  read: [owner, admin]
  create: [admin]
  update: [admin]
  delete: [admin]
---
# Evaluation suite

An instance's body is JSON with `cases` and `acceptance`. Each case has a unique
`id`, an `input` string and a nonempty `contains` array of expected literal text.
Use at most twenty cases. Include the selected correction and unrelated
regression cases. The fixed acceptance policy is
`{"candidate_passes_all":true,"no_regressions":true}`.

A human owner reviews the suite before selecting it for an improvement request.
The gateway binds its exact bytes. The proposer cannot read its cases; only the
isolated evaluator receives them. Editing the suite invalidates prior results.
One sample per baseline/candidate is an acceptance check, not statistical proof
that a stochastic model will improve future tasks.
