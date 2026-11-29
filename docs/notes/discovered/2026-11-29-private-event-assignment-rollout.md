# Private event assignment during ACL rollout

`assign_event` previously skipped its read/target checks in Off mode and only
warned in Log mode. That let another tenant user claim an unassigned private
skill-improvement result or evaluation receipt, and probe an already assigned
request with an idempotent claim. Private read filtering still hid their content,
but assignment changed workflow state and could reveal existence.

Use the existing `requires_private_event_acl` predicate before either rollout
bypass, just as the read paths do. Private events retain the existing
`event_not_found` response for unauthorized claims, including the same message
shape as a missing event. Ordinary events preserve Off/Log behavior, and the
existing compare-and-set assignment and authorized idempotent retry are unchanged.

The real gateway tests `private_assignment_*` cover request roots, run results,
and evaluator receipts in both modes: stranger denial, missing-event equivalence,
owner assignment, and owner retry. The six tests failed on unauthorized successful
assignment before the fix.
