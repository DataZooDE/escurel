---
kind: instance
id: castings-q1-reorder-policy
skill: decision
title: Keep Castings reorder points at 14 days for Q1
at: "2026-02-01T14:00:00Z"
status: active
supplier: "[[supplier::SUP-04]]"
decided_by: Purchasing Lead
motivated_by: "[[expectation::castings-lt-14d]]"
justified_by: "[[dashboard::q3-2026-supplier-reliability]]"
impact_eur: 12400
summary: Original Q1 safety-stock policy dimensioned for a 14-day Castings lead time; now drifting.
---

## Context

In February 2026, [[supplier::SUP-04|Castings]] averaged 13.3 days against a 14-day promise.
Reorder points and safety stock for `SKU-401`, `SKU-402`, and `SKU-403` were locked to the 14-day
baseline ([[expectation::castings-lt-14d]]).

## Drift Status

Because [[expectation::castings-lt-18d]] later superseded that baseline on 2026-06-03,
`provenance_report(kind: "drift")` flags this decision for review and recalibration.
