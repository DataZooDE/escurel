# The lane write comes after the embed, and a landed retry re-indexes

**Date:** 2026-12-05
**Scope:** `escurel-index::Indexer::update_page_inner`, `promote_draft`'s `already_applied` path

## Symptom

An embedder failure during a page write left the markdown lane at the new
text and the index (search, `expand`) at the old one. The writer's retry saw
its own bytes in the lane: `update_page` refused its stale `base_sha256`, and
`promote_draft` treated the refusal as `already_applied` and closed the draft.
Nothing re-indexed the page; search served the old text until a rebuild.

## Cause

`update_page_inner` wrote the lane right after parsing, then embedded, then ran
the index transaction. Anything that failed after the lane write, the embedder
first among them, split the two stores. The interrupted-promotion recovery
(#489) only checked that the lane held the draft's bytes, not that the index
did. `docs/spec/storage.md` described yet another order (DuckDB commit before
the markdown write), so the spec did not reveal the gap either.

## Fix

- Parse, derive the row values and embed first; write the lane only after
  all of them succeeded; then the index transaction. A failure before the lane
  write changes nothing.
- `Indexer::reindex_if_stale(page_id)` compares the lane's bytes with the
  indexed `body_hash` under the write lock and re-indexes from the lane
  (without writing it again) when they differ. `promote_draft` calls it on its
  `already_applied` path, so the retry after a failure between the lane write
  and the index commit repairs search.

Pinned by `crates/escurel-index/tests/suite/write_order.rs` and
`crates/escurel-server/tests/suite/drafts.rs::an_interrupted_promotion_re_indexes_a_page_the_index_never_saw`.

## How to recognise next time

A write that touches two stores must do every step that can refuse or fail on
a remote service before the first irreversible write. A recovery that decides
"already done" by looking at one store must check (or repair) the other.
