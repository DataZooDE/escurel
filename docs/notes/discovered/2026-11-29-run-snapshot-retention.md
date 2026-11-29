# Skill instructions must survive attempts independently of lifecycle events

The runner selected a skill's harness/model once but expanded its instructions
again in every automatic attempt. Editing the skill during a timed-out attempt
could therefore pair old model selection with new instructions and autonomy.

Dispatch now reads the skill once and stores its policy in the existing DuckDB
ledger before invoking a harness. Automatic attempts use the captured instructions;
fresh tokens and current gateway ACL checks still apply. Lifecycle events project
only revision metadata, because they are best-effort and visible more widely than
the private instruction body. The snapshot is retained for the ledger's lifetime.
Explicit retry/requeue retains the old policy and links the new run to it. Restart
recovery retains its pre-existing reconcile-or-start-a-new-run semantics.

Two traps matter when extending this:

- Protect the parent directory, not just the database file: DuckDB also writes a
  WAL. Capture refuses Unix parents accessible to group/other; it never chmods a
  shared existing directory. Fresh parents are created mode 0700.
- A gateway's stored-Markdown SHA and a fallback hash of expanded content are
  different hash domains. `hash_kind` makes that distinction explicit; the
  extension compares only matching stored hashes, or available version strings.

The live retry regression uses the echo subprocess's existing sleep-once switch:
the first attempt times out, an actual gateway write changes confirm to auto, and
the second attempt still creates a draft using the original revision.
