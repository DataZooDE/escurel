---
kind: instance
id: castings-drift-investigation
skill: dashboard
title: Castings (SUP-04) Drift Investigation
period: 2025 – Q3 2026
owner: Purchasing Lead
tags: [castings, cusum, drift, furnace-relining]
summary: Weekly lead-time fan chart with disruption tracks, CUSUM alarm trajectory, and recalibration proposals for Castings (SUP-04).
---

Following the [[disruption::castings-furnace-relining|furnace relining]] from 16 Mar to 31 Jul 2026,
[[supplier::SUP-04|Castings]] drifted from ~13.5 days to >20 days. The CUSUM monitor raised
alarms in late April and May, escalating the jump from **14.6 → 18.1 days** for planner approval.

```{sql}
#| include: false
CREATE OR REPLACE TABLE c_lines AS
SELECT *, datediff('day', ordered_at, promised_at) AS promised_lt,
       datediff('day', promised_at, closed_at) AS days_late
FROM (
  SELECT h.po_id, any_value(s.name) AS supplier, any_value(h.supplier_id) AS supplier_id,
         any_value(h.sku_id) AS sku_id, any_value(h.ordered_at) AS ordered_at,
         any_value(h.promised_at) AS promised_at, max(r.received_at) AS closed_at,
         round(sum(datediff('day', h.ordered_at, r.received_at) * r.received_qty) / sum(r.received_qty), 6) AS lead_time
  FROM po_history h
  JOIN po_receipt r USING (po_id, line_id)
  JOIN supplier s USING (supplier_id)
  WHERE h.status = 'received' AND h.supplier_id = 'SUP-04'
  GROUP BY h.po_id
);

CREATE OR REPLACE MACRO lt_today() AS (SELECT max(received_at) FROM po_receipt);
CREATE OR REPLACE MACRO lt_q1() AS (date_trunc('quarter', lt_today()) - INTERVAL 3 MONTH)::DATE;
```

## Weekly Lead-Time Trajectory & Disruption Tracks

```{sql}
#| label: fig-castings-fan
#| fig-cap: Rolling 8-week median lead time with 95/80/50% bands vs planning assumption and promised 14 days
#| height: 360
WITH wk AS (SELECT unnest(generate_series(DATE '2025-03-03', lt_today(), INTERVAL 7 DAY))::DATE AS wk),
fan AS (
  SELECT w.wk,
         quantile_cont(l.lead_time, 0.5) AS p50,
         quantile_cont(l.lead_time, 0.025) AS lo95, quantile_cont(l.lead_time, 0.975) AS hi95,
         quantile_cont(l.lead_time, 0.1) AS lo80, quantile_cont(l.lead_time, 0.9) AS hi80,
         quantile_cont(l.lead_time, 0.25) AS lo50, quantile_cont(l.lead_time, 0.75) AS hi50
  FROM wk w
  JOIN c_lines l ON l.closed_at > w.wk - 49 AND l.closed_at <= w.wk + 6
  GROUP BY w.wk HAVING count(*) >= 5
),
plan AS (
  SELECT w.wk,
         (SELECT arg_max(m.assumed_lead_time, m.closed_at)
          FROM lead_time_monitor m
          WHERE m.supplier_id = 'SUP-04' AND m.closed_at <= w.wk + 6) AS assumed
  FROM wk w
)
SELECT f.wk::XAXIS, 'actual (median)'::CATEGORY, f.p50::LINECHART,
       f.lo95::BAND_LOWER, f.hi95::BAND_UPPER,
       f.lo80::BAND_LOWER, f.hi80::BAND_UPPER,
       f.lo50::BAND_LOWER, f.hi50::BAND_UPPER,
       'solid'::LINESTYLE,
       14::REFLINE, 'promised'::REFLINE_LABEL,
       'Castings: rolling 8-week lead time (days)'::TITLE
FROM fan f
UNION ALL
SELECT p.wk, 'assumed by planning', p.assumed,
       NULL, NULL, NULL, NULL, NULL, NULL,
       'dashed', NULL, NULL, NULL
FROM plan p WHERE p.wk >= (SELECT min(wk) FROM fan) AND p.assumed IS NOT NULL
ORDER BY 2, 1;
SELECT closed_at::XAXIS, 'Late lines'::TRACK,
       po_id || ' (' || sku_id || '): ' || days_late || ' days late'::LABEL
FROM c_lines WHERE days_late > 0 AND closed_at >= DATE '2025-03-03'
ORDER BY closed_at, po_id;
SELECT w.wk::XAXIS, d.kind::CATEGORY, 1::HEATMAP, d.what::LABEL, 'Disruptions'::TRACK
FROM (SELECT unnest(generate_series(DATE '2025-03-03', lt_today(), INTERVAL 7 DAY))::DATE AS wk) w
JOIN disruptions_feed d ON d.start_date <= w.wk + 6 AND d.end_date >= w.wk
WHERE d.supplier_id = 'SUP-04'
ORDER BY w.wk;
SELECT date_trunc('week', m.closed_at)::DATE::XAXIS,
       CASE max(m.state) WHEN 'warning' THEN '#e8a23b' ELSE '#d64545' END::CATEGORY,
       1::HEATMAP,
       'drift ' || max(m.state) || ': CUSUM ' || round(max(m.cusum), 1)::LABEL,
       'Drift monitor'::TRACK
FROM lead_time_monitor m
WHERE m.supplier_id = 'SUP-04' AND m.state <> 'ok' AND m.closed_at >= DATE '2025-03-03'
GROUP BY 1 ORDER BY 1;
```

## CUSUM Drift Monitor

```{sql}
#| label: fig-castings-cusum
#| fig-cap: One-sided CUSUM of lead-time error (shaded regions are in alarm state)
#| height: 260
SELECT m.closed_at::XAXIS, m.cusum::LINECHART,
       CASE m.closed_at WHEN f.d0 THEN m.warning_threshold WHEN f.d1 THEN m.alarm_threshold END::REFLINE,
       CASE m.closed_at WHEN f.d0 THEN 'warning' WHEN f.d1 THEN 'alarm' END::REFLINE_LABEL,
       CASE WHEN m.state = 'alarm' THEN m.closed_at END::MARKAREA,
       'Castings: lead-time CUSUM drift monitor'::TITLE
FROM lead_time_monitor m,
     (SELECT min(closed_at) AS d0,
             min(closed_at) FILTER (WHERE closed_at > (SELECT min(closed_at) FROM lead_time_monitor x WHERE x.supplier_id = 'SUP-04')) AS d1
      FROM lead_time_monitor WHERE supplier_id = 'SUP-04') f
WHERE m.supplier_id = 'SUP-04'
ORDER BY m.closed_at, m.po_id;
```

## Calibration Proposals

```{sql}
#| label: tbl-castings-proposals
#| tbl-cap: Automatic and planner-approved recalibration proposals for Castings (SUP-04)
#| height: 460
SELECT 'status = escalated'::FLAG;
SELECT strftime(p.ds, '%Y-%m-%d') AS "Day"::TABLE,
       CASE p.parameter WHEN 'supplier.lead_time_mean' THEN 'Lead time' ELSE 'Spread' END AS "Parameter",
       round(p.old_num, 1) AS "Before (d)",
       round(p.new_num, 1) AS "After (d)",
       p.sample_size AS "Lines",
       p.trigger AS "Trigger",
       p.status AS "Status"::BADGE,
       coalesce(strftime(p.decided_at, '%Y-%m-%d'), '—') AS "Effective",
       'Castings recalibration history'::TITLE
FROM calibration_proposals p
WHERE p.supplier_id = 'SUP-04' AND (p.trigger = 'alarm' OR p.status <> 'applied' OR p.ds >= lt_q1())
ORDER BY p.ds DESC, p.parameter;
```
