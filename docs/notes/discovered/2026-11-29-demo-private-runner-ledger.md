# Demo runner needs a private ledger directory

After retaining exact run instructions in the ledger, the Evolve VS Code CI job
stalled before opening the window: `demo/driver.mjs` timed out waiting for the
first changeset. The runner was alive but each `run-finished` event reported
`preparation_error`: its ledger parent was the demo home, created with mode 0755.
Retaining private instructions correctly requires an owner-only parent.

`demo/run.sh` now places the ledger in `runner-private/ledger.duckdb` beneath the
demo home. It leaves that new parent for `Ledger::open` to create with mode 0700;
the shared demo directory does not need broader permission changes. Real demo
startup again creates and promotes the first changeset and leaves a second draft
awaiting review. Inspect failed run event bodies when the demo runner is alive
but no changesets appear; its process log alone may show only repeated admission.
