# Empty path segments named a mirrored file a second time

`Key::validate_path` refused `.` and `..` segments but accepted empty ones. A
page id such as `markdown/instances/customer//acme.md` was therefore a valid
key, and `FsStore` resolved it to the same file as
`markdown/instances/customer/acme.md` (the OS collapses `//`). The remote store
mirror's scope parses the id literally: the file part `/acme.md` contains a
`/`, so the alias was not a mirrored page. `SequencedLaneStore`, `mirror_for`
and the operation refusals all let it through, and an `update_page` with the
alias changed the mirrored working copy with no journal entry and no remote
write; the index also gained a second page row for the same file.

`Key::new` now refuses empty segments everywhere (one trailing `/` stays
allowed, for `list` prefixes). The full suite found no caller that built such
keys. `SequencedLaneStore` additionally fails closed: it asks the mirror's
predicate about the key as the filesystem resolves it (empty segments and a
trailing `/` dropped), so `acme.md/` is refused as well, and only the exact key
is let through inside the sequence.

Regression tests: `escurel-storage/tests/sequenced.rs`
(`a_key_with_an_empty_path_segment_is_refused`,
`an_alias_of_a_mirrored_key_is_refused_outside_the_sequence`) and the gateway's
`mirror_write::an_alias_of_a_mirrored_page_with_an_empty_segment_is_refused`.
All three failed before the fix.
