//! How a page is held in a remote store: the **codec**.
//!
//! The working copy holds a page in its canonical form (YAML front matter,
//! then the markdown body). A remote store may hold it in another form: one
//! whose web editor does not keep front matter holds the fields in a fenced
//! code block instead ([`FencedFieldsCodec`]). The mirror journals both forms
//! of every write (`canonical` and `encoded`, with the encoded form's hash),
//! writes the encoded form, and decodes every observed version before it
//! becomes a store proposal.
//!
//! * [`Codec::encode`] turns canonical bytes into the remote form. It is
//!   total for every page the codec accepts and refuses the others
//!   ([`CodecError`]); the write is then refused before anything is
//!   reserved.
//! * [`Codec::decode`] turns an observed version back into a canonical page,
//!   against the accepted page when there is one. What the store's editor
//!   rewrote without the person meaning it (escaping, list and table layout)
//!   is undone where it can be told apart from a real change; what the person
//!   may not change in this store is kept from the accepted page and named in
//!   [`Decoded::notices`]. Bytes that cannot be a page are an error: the page
//!   becomes a problem.
//!
//! The invariant every codec keeps: `decode(encode(p), Some(p)) == p` and
//! `decode(encode(p), None) == p` for every page `p` that `encode` accepts.

use std::fmt;

mod fenced;

pub use fenced::{
    FencedFieldsCodec, NOTICE_FIELDS_CHANGED, NOTICE_FIELDS_DAMAGED, NOTICE_FIELDS_MISSING,
};

/// Why bytes cannot be encoded or decoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CodecError {
    /// The bytes are not UTF-8.
    #[error("the file is not UTF-8 text")]
    NotUtf8,
    /// The page has no field block (front matter, or the remote form's
    /// block), and the codec needs one.
    #[error("the page has no readable field block")]
    NoFields,
}

/// An observed version, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    /// The canonical page.
    pub content: String,
    /// What the decoding did that a reviewer should know: a changed or
    /// damaged field block replaced by the accepted fields. Empty when the
    /// version decoded as it stands.
    pub notices: Vec<String>,
}

/// See the module documentation.
pub trait Codec: Send + Sync + fmt::Debug {
    /// A short name for logs and status (`"plain"`, `"fenced-fields"`).
    fn name(&self) -> &'static str;

    /// The remote form of `canonical`.
    ///
    /// # Errors
    ///
    /// The page cannot be held in this form ([`CodecError::NoFields`]).
    fn encode(&self, canonical: &str) -> Result<Vec<u8>, CodecError>;

    /// The canonical page held in `remote`, decoded against `accepted` (the
    /// page the working copy holds) when there is one.
    ///
    /// # Errors
    ///
    /// The bytes cannot be a page.
    fn decode(&self, remote: &[u8], accepted: Option<&str>) -> Result<Decoded, CodecError>;
}

/// The remote form is the canonical form, byte for byte. For stores whose
/// editors keep the file as it is.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlainCodec;

impl Codec for PlainCodec {
    fn name(&self) -> &'static str {
        "plain"
    }

    fn encode(&self, canonical: &str) -> Result<Vec<u8>, CodecError> {
        Ok(canonical.as_bytes().to_vec())
    }

    fn decode(&self, remote: &[u8], _accepted: Option<&str>) -> Result<Decoded, CodecError> {
        let content = std::str::from_utf8(remote).map_err(|_| CodecError::NotUtf8)?;
        Ok(Decoded {
            content: content.to_owned(),
            notices: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plain_codec_is_the_identity() {
        let page = "---\nid: a\n---\n# A\n";
        let c = PlainCodec;
        assert_eq!(c.encode(page).unwrap(), page.as_bytes());
        assert_eq!(c.decode(page.as_bytes(), None).unwrap().content, page);
        assert_eq!(c.decode(&[0xff, 0xfe], None), Err(CodecError::NotUtf8));
    }
}
