//! The fenced-fields codec against files a remote store's web editor really
//! produced (`tests/fixtures/fenced/`):
//!
//! * `page.md`: a canonical page;
//! * `page.remote.md`: its remote form, as the mirror writes it;
//! * `page.after-editor.md`: that file after a person opened it in the
//!   store's web editor and appended to the last line;
//! * `page.fields-edited.md`: the same, with a line typed into the field
//!   block as well.

use escurel_mirror::{Codec, FencedFieldsCodec};

const PAGE: &str = include_str!("fixtures/fenced/page.md");
const REMOTE: &str = include_str!("fixtures/fenced/page.remote.md");
const AFTER_EDITOR: &str = include_str!("fixtures/fenced/page.after-editor.md");
const FIELDS_EDITED: &str = include_str!("fixtures/fenced/page.fields-edited.md");

const EDITED_LAST_LINE: &str = "Last line without a trailing blank. Edited in the web editor.";

/// The page with the person's change, as the proposal should hold it: every
/// block the editor only reformatted keeps the accepted bytes.
fn expected_after_edit() -> String {
    let body_start = PAGE.find("# ").unwrap();
    let (head, body) = PAGE.split_at(body_start);
    let body = body.replace(
        "<!-- a comment -->\nLast line without a trailing blank.\n",
        &format!("<!-- a comment -->\n\n{EDITED_LAST_LINE}\n"),
    );
    format!("{head}{body}")
}

#[test]
fn encode_gives_the_remote_form_byte_for_byte() {
    let encoded = FencedFieldsCodec.encode(PAGE).unwrap();
    assert_eq!(String::from_utf8(encoded).unwrap(), REMOTE);
}

#[test]
fn the_remote_form_decodes_to_the_page() {
    for accepted in [None, Some(PAGE)] {
        let d = FencedFieldsCodec
            .decode(REMOTE.as_bytes(), accepted)
            .unwrap();
        assert_eq!(d.content, PAGE);
        assert!(d.notices.is_empty());
    }
}

#[test]
fn the_editor_s_rewrites_are_undone_and_only_the_edit_remains() {
    let d = FencedFieldsCodec
        .decode(AFTER_EDITOR.as_bytes(), Some(PAGE))
        .unwrap();
    assert_eq!(d.content, expected_after_edit());
    assert!(d.notices.is_empty(), "{:?}", d.notices);
}

#[test]
fn a_file_the_editor_only_reformatted_decodes_to_the_accepted_page() {
    let reformatted = AFTER_EDITOR.replace(EDITED_LAST_LINE, "Last line without a trailing blank.");
    assert_ne!(reformatted.as_bytes(), REMOTE.as_bytes());
    let d = FencedFieldsCodec
        .decode(reformatted.as_bytes(), Some(PAGE))
        .unwrap();
    assert_eq!(d.content, PAGE);
    assert!(d.notices.is_empty());
}

#[test]
fn a_changed_field_block_keeps_the_accepted_fields_with_a_notice() {
    let d = FencedFieldsCodec
        .decode(FIELDS_EDITED.as_bytes(), Some(PAGE))
        .unwrap();
    assert_eq!(d.content, expected_after_edit());
    assert_eq!(d.notices, [escurel_mirror::NOTICE_FIELDS_CHANGED]);
}

#[test]
fn without_an_accepted_page_the_block_s_fields_are_taken() {
    let d = FencedFieldsCodec
        .decode(FIELDS_EDITED.as_bytes(), None)
        .unwrap();
    assert!(d.content.starts_with("---\nid: agent::test-agent\n"));
    assert!(d.content.contains("Purpose: \u{201c}Checks --\n"));
    assert!(
        d.content
            .contains("link to [[capability::sales-forecast]].")
    );
    assert!(d.notices.is_empty());
}
