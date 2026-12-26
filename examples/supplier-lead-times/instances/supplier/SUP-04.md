---
kind: instance
id: SUP-04
skill: supplier
---

EU castings supplier delivering pump housings (`SKU-401`), impeller covers (`SKU-402`), and
bearing brackets (`SKU-403`). Contracted lead time is **14 days**.

See the full [[dashboard::castings-drift-investigation|drift investigation]], the
[[disruption::castings-furnace-relining|furnace relining record]], and the current planning
assumption [[expectation::castings-lt-18d|18.1-day lead-time expectation]].

```{sql}
#| label: fig-sup-orders
#| fig-cap: Closed PO lines for this supplier (days from order to weighted mean receipt)
#| height: 280
SELECT h.ordered_at::XAXIS,
       CASE WHEN datediff('day', h.promised_at, max(r.received_at)) > 0 THEN 'late' ELSE 'on time' END::CATEGORY,
       round(sum(datediff('day', h.ordered_at, r.received_at) * r.received_qty) / sum(r.received_qty), 2)::SCATTER,
       14::REFLINE, 'promised'::REFLINE_LABEL,
       (coalesce(getvariable('name'), 'Supplier') || ': lead time per PO line (days)')::TITLE
FROM po_history h
JOIN po_receipt r USING (po_id, line_id)
WHERE h.status = 'received' AND h.supplier_id = getvariable('supplier_id')
GROUP BY h.po_id, h.ordered_at, h.promised_at
ORDER BY h.ordered_at, h.po_id;
```
