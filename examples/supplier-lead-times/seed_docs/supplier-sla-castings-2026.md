# Supplier SLA — Castings (SUP-04), 2026

- **Contracted lead time (`promised_days`):** 14 calendar days (EXW EU).
- **Weighted-mean receipt rule:** Quantity-weighted mean receipt day minus order day.
- **On-time definition:** Last receipt arrives on or before `promised_at`.
- **Drift escalation policy:** Automated recalibration applies mean shifts up to 10 %; larger
  shifts escalate to the purchasing lead via human-gated `decision` approval.
- **Quality clause:** German inspection reports (*Prüfberichte*) with deviations > 0,1 mm
  must be attached as `document` instances for traceability.
