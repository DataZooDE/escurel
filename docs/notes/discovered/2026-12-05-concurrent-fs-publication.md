# Concurrent filesystem publication (#897)

Two simultaneous `/ingest/upload` requests with identical bytes and `event_id`
could produce one successful page and one `deposit: io error: No such file or
directory`. `FsStore::write` staged both writers at the same `<key>.tmp`: one
rename consumed the other's temporary file. Different bodies could also share
that file and publish incomplete or incorrect bytes.

Each write now stages in an exclusively created sibling, using the existing
process-ID/sequence naming convention from `create_if_absent`. Both operations
share the helper. It flushes the complete body before publication, skips stale
name collisions, and preserves `.md.tmp` for the existing Markdown startup sweep.
Rename or hard-link remains the atomic publication boundary.

The write's modification-time version is read from its private temporary before
rename. Reading destination metadata afterward was a second race: another writer
could replace it, or ingestion could promote and remove the inbox copy before
metadata was read. No missing-file errors are suppressed.

Regression coverage lives in storage's shared conformance suite (same-key writes
with identical and different bodies) and the server's `document_ingestion` suite
(concurrent identical HTTP uploads resolve to the same page and canonical bytes).
Both reproduced ENOENT on the old implementation before the fix. Existing
per-document ingestion serialization is retained; no additional lock or retry
mechanism is needed in the upload handler.

The full suite also exposed a migration test that used `read_page_markdown`
(a raw lane read) to assert an orphan was absent from the index. It passed only
because rewriting its sibling consumed the old fixed-name temporary. The test
now uses `expand` to check the index, covers both old and unique temporary names,
and verifies that the startup sweep removes them. Normal publication must not
consume another writer's temporary as incidental cleanup.
