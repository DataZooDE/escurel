---
kind: instance
id: q3-2026-supplier-reliability
skill: dashboard
title: Q3 2026 Supplier Reliability & Safety Stock
period: Q3 2026
owner: Purchasing Lead
tags: [suppliers, lead-time, safety-stock, castings]
summary: Live supplier lead-time reliability, variability, and King's formula safety-stock exposure across 6 suppliers and 15 SKUs.
---

Every late or erratic delivery has to be covered by safety stock. Across **6 suppliers** and
**15 SKUs** (`po_history` / `po_receipt`, Jan 2025 – Sep 2026), this report highlights
[[supplier::SUP-04|Castings]] — hit by a [[disruption::castings-furnace-relining|furnace relining]] —
whose drift invalidated [[expectation::castings-lt-14d|the 14-day assumption]] behind
[[decision::castings-q1-reorder-policy|Q1 reorder policy]]. Current planning uses
[[expectation::castings-lt-18d|18.1 days]].

```{sql}
#| include: false
CREATE OR REPLACE TABLE lt_lines AS
SELECT *, datediff('day', ordered_at, promised_at) AS promised_lt,
       datediff('day', promised_at, closed_at) AS days_late
FROM (
  SELECT h.po_id,
         any_value(s.name) AS supplier,
         any_value(h.supplier_id) AS supplier_id,
         any_value(h.sku_id) AS sku_id,
         any_value(h.ordered_at) AS ordered_at,
         any_value(h.promised_at) AS promised_at,
         any_value(h.ordered_qty) AS ordered_qty,
         max(r.received_at) AS closed_at,
         count(*) AS receipts,
         round(sum(datediff('day', h.ordered_at, r.received_at) * r.received_qty) / sum(r.received_qty), 6) AS lead_time
  FROM po_history h
  JOIN po_receipt r USING (po_id, line_id)
  JOIN supplier s USING (supplier_id)
  WHERE h.status = 'received'
  GROUP BY h.po_id
);

CREATE OR REPLACE MACRO lt_today() AS (SELECT max(received_at) FROM po_receipt);
CREATE OR REPLACE MACRO lt_q0() AS date_trunc('quarter', lt_today())::DATE;
CREATE OR REPLACE MACRO lt_q1() AS (date_trunc('quarter', lt_today()) - INTERVAL 3 MONTH)::DATE;
CREATE OR REPLACE MACRO lt_pick(sup) AS CASE WHEN sup = 'Castings' THEN sup ELSE 'other suppliers' END;
CREATE OR REPLACE MACRO lt_z() AS 1.6449;

CREATE OR REPLACE MACRO lt_stats(d0, d1) AS TABLE
SELECT supplier, count(*) AS lines, avg(lead_time) AS mean_lt, stddev_samp(lead_time) AS sd_lt,
       stddev_samp(lead_time) / avg(lead_time) AS cv,
       quantile_cont(lead_time, 0.9) AS p90_lt, quantile_cont(lead_time, 0.5) AS p50_lt,
       avg((days_late <= 0)::INTEGER) AS on_time,
       avg(days_late) FILTER (WHERE days_late > 0) AS late_by,
       any_value(promised_lt) AS promised
FROM lt_lines WHERE closed_at >= d0 AND closed_at < d1 GROUP BY supplier;

CREATE OR REPLACE MACRO lt_ss(d0, d1) AS TABLE
WITH k AS (
  SELECT i.sku_id, i.description, s.supplier, i.demand_mean AS d, i.demand_std_dev AS sd_d,
         i.unit_cost, i.demand_mean * i.review_days AS q, s.mean_lt AS l, s.sd_lt AS sd_l,
         sqrt(s.mean_lt * i.demand_std_dev ^ 2 + i.demand_mean ^ 2 * s.sd_lt ^ 2) AS sd_ltd
  FROM sku i
  JOIN supplier p USING (supplier_id)
  JOIN lt_stats(d0, d1) s ON s.supplier = p.name
)
SELECT *, lt_z() * sd_d * sqrt(l) AS ss_fixed, lt_z() * sd_ltd AS ss_kings
FROM k;
```

## Castings Snapshot — Q3 2026

```{sql}
#| label: kpi-castings
#| height: 120
SELECT 'Castings, Q3 2026 vs Q2 2026'::GROUP;
SELECT 100 * a.on_time::PERCENT, 100 * b.on_time::DELTA,
       'abs'::DELTA_FORMAT, 'vs Q2 2026'::DELTA_LABEL,
       'On time %'::LABEL, '<80:bad; <90:warn; good'::THRESHOLDS
FROM lt_stats(lt_q0(), lt_today() + 1) a
JOIN lt_stats(lt_q1(), lt_q0()) b USING (supplier)
WHERE a.supplier = 'Castings';
SELECT round(a.mean_lt, 1)::METRIC, round(b.mean_lt, 1)::DELTA_LOWER_GOOD,
       'abs'::DELTA_FORMAT, 'vs Q2 2026'::DELTA_LABEL,
       ('Mean lead time, days (promised ' || a.promised || ')')::LABEL,
       ('>=' || round(1.2 * a.promised, 1) || ':bad; >' || a.promised || ':warn; good')::THRESHOLDS
FROM lt_stats(lt_q0(), lt_today() + 1) a
JOIN lt_stats(lt_q1(), lt_q0()) b USING (supplier)
WHERE a.supplier = 'Castings';
SELECT round(a.p90_lt, 1)::METRIC, round(b.p90_lt, 1)::DELTA_LOWER_GOOD,
       'abs'::DELTA_FORMAT, 'vs Q2 2026'::DELTA_LABEL,
       '90 % arrive within, days'::LABEL
FROM lt_stats(lt_q0(), lt_today() + 1) a
JOIN lt_stats(lt_q1(), lt_q0()) b USING (supplier)
WHERE a.supplier = 'Castings';
SELECT 100 * a.cv::PERCENT, 100 * b.cv::DELTA_LOWER_GOOD,
       'abs'::DELTA_FORMAT, 'vs Q2 2026'::DELTA_LABEL,
       'Variability (CV %)'::LABEL, '>=20:bad; >=10:warn; good'::THRESHOLDS
FROM lt_stats(lt_q0(), lt_today() + 1) a
JOIN lt_stats(lt_q1(), lt_q0()) b USING (supplier)
WHERE a.supplier = 'Castings';
SELECT (SELECT round(sum((ss_kings - ss_fixed) * unit_cost)) FROM lt_ss(lt_q0(), lt_today() + 1) WHERE supplier = 'Castings')::METRIC,
       (SELECT round(sum((ss_kings - ss_fixed) * unit_cost)) FROM lt_ss(lt_q1(), lt_q0()) WHERE supplier = 'Castings')::DELTA_LOWER_GOOD,
       'vs Q2 2026'::DELTA_LABEL,
       'Extra safety stock, EUR'::LABEL;
SELECT 1::ENDGROUP;
```

## Delivery Reliability (Last Two Quarters)

```{sql}
#| label: fig-reliability-boxplot
#| fig-cap: Days late (+) or early (−) against the promised lead time per closed PO line
#| height: 320
SELECT supplier::XAXIS, lt_pick(supplier)::CATEGORY, lead_time - promised_lt::BOXPLOT,
       0::REFLINE,
       'Days late (+) or early (−) vs promise (0)'::TITLE
FROM lt_lines WHERE closed_at >= lt_q1()
ORDER BY supplier;
```

```{sql}
#| label: fig-promised-vs-actual
#| fig-cap: Contracted lead time vs median actual lead time (10% – 90% quantile range)
#| height: 300
SELECT supplier::XAXIS, kind::CATEGORY, v::SCATTER, lo::YMIN, hi::YMAX, 1::FLIP,
       'Promised vs actual lead time (days)'::TITLE
FROM (
  SELECT supplier, 'promised' AS kind, promised::DOUBLE AS v, NULL::DOUBLE AS lo, NULL::DOUBLE AS hi
  FROM lt_stats(lt_q1(), lt_today() + 1)
  UNION ALL
  SELECT supplier, lt_pick(supplier), quantile_cont(lead_time, 0.5),
         quantile_cont(lead_time, 0.1), quantile_cont(lead_time, 0.9)
  FROM lt_lines WHERE closed_at >= lt_q1() GROUP BY supplier
)
ORDER BY supplier, kind;
```

## All-Supplier Scorecard

```{sql}
#| label: tbl-scorecard
#| tbl-cap: Q3 2026 performance across all six suppliers with monthly mean lead-time sparklines
#| height: 520
SELECT 'On time %: <80:bad; <90:warn; good | CV %: >=20:bad; >=10:warn; good'::THRESHOLDS;
SELECT a.supplier AS "Supplier"::TABLE,
       CASE WHEN a.supplier = 'Castings' THEN 'focus' END AS "Flag"::BADGE,
       s.region AS "Region",
       a.promised AS "Promised (d)",
       round(a.mean_lt, 1) AS "Mean (d)",
       round(a.p90_lt, 1) AS "p90 (d)",
       round(100 * a.cv) AS "CV %",
       round(100 * a.on_time) AS "On time %",
       round(100 * b.on_time) AS "Q2 on time %",
       a.lines AS "Lines",
       (SELECT list(m ORDER BY mo) FROM (
          SELECT date_trunc('month', closed_at) AS mo, round(avg(lead_time), 4) AS m
          FROM lt_lines l WHERE l.supplier = a.supplier GROUP BY 1
        )) AS "Trend"::SPARKLINE,
       'Supplier scorecard — Q3 2026'::TITLE
FROM lt_stats(lt_q0(), lt_today() + 1) a
JOIN lt_stats(lt_q1(), lt_q0()) b USING (supplier)
JOIN supplier s ON s.name = a.supplier
ORDER BY a.on_time, a.supplier;
```

## Safety-Stock Cost of Lead-Time Variability

```{sql}
#| label: fig-safety-stock-eur
#| fig-cap: Extra safety stock (King's formula minus fixed-lead-time formula) at 95% service level
#| height: 300
SELECT supplier::XAXIS, lt_pick(supplier)::CATEGORY,
       round(sum((ss_kings - ss_fixed) * unit_cost))::BARCHART,
       1::FLIP, '€'::YFORMAT,
       'Extra safety stock for lead-time variability at 95% (EUR)'::TITLE
FROM lt_ss(lt_q0(), lt_today() + 1)
GROUP BY ALL
ORDER BY supplier;
```
