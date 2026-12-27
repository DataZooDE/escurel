//! Transport-neutral tar+gz helpers for tenant export/import.
//!
//! These were originally inline in `grpc.rs`; they were lifted here
//! so the (then gRPC `EscurelAdmin`, now MCP-over-HTTP)
//! `tenant_export` / `tenant_import` tools share one
//! transport-neutral implementation.
//!
//! An archive holds regular files and directories only. A link in one would
//! make the tenant folder point at a file of the HOST, and the next export
//! would hand that file to the tenant's admin: import refuses links, export
//! does not follow them. `tar` itself rejects `..` segments (see
//! [`escurel_admin::validate_tenant_id`] for the tenant-id half of the same
//! defence).

use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;

/// Build a gzip-framed tar of `root`'s contents and feed it through
/// `sink` in `chunk` byte slices. Runs synchronously — the caller
/// hosts it on a blocking thread.
///
/// `sink` returns `Err` when the consumer has hung up; we surface
/// that as `io::Error` to abort the tar stream.
pub(crate) fn tar_gz_into_chunks(
    root: &Path,
    chunk: usize,
    mut sink: impl FnMut(Vec<u8>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let writer = ChunkSink {
        chunk,
        buf: Vec::with_capacity(chunk),
        emit: &mut sink,
    };
    let gz = GzEncoder::new(writer, Compression::default());
    let mut tar = tar::Builder::new(gz);
    // Append everything under `root` as the archive root — i.e.
    // entries are stored as their path *relative to* `root`. On
    // import the consumer extracts back into another `root`, so
    // names round-trip without nesting.
    tar.follow_symlinks(false);
    for entry in walkdir::WalkDir::new(root).min_depth(1).follow_links(false) {
        let entry = entry?;
        let kind = entry.file_type();
        if !kind.is_file() && !kind.is_dir() {
            tracing::warn!(path = %entry.path().display(), "tenant export: link or device skipped");
            continue;
        }
        let name = entry
            .path()
            .strip_prefix(root)
            .map_err(std::io::Error::other)?;
        tar.append_path_with_name(entry.path(), name)?;
    }
    let gz = tar.into_inner()?;
    let mut writer = gz.finish()?;
    writer.flush_remaining()
}

/// Sink used by [`tar_gz_into_chunks`] — accumulates writes into a
/// reusable buffer and forwards full `chunk`-byte slices through
/// `emit`. The trailing fragment is emitted by `flush_remaining`.
pub(crate) struct ChunkSink<'a> {
    chunk: usize,
    buf: Vec<u8>,
    emit: &'a mut dyn FnMut(Vec<u8>) -> std::io::Result<()>,
}

impl ChunkSink<'_> {
    fn flush_remaining(&mut self) -> std::io::Result<()> {
        if !self.buf.is_empty() {
            let out = std::mem::take(&mut self.buf);
            (self.emit)(out)?;
        }
        Ok(())
    }
}

impl std::io::Write for ChunkSink<'_> {
    fn write(&mut self, mut data: &[u8]) -> std::io::Result<usize> {
        let total = data.len();
        while !data.is_empty() {
            let want = self.chunk - self.buf.len();
            let take = data.len().min(want);
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() >= self.chunk {
                let out = std::mem::take(&mut self.buf);
                self.buf.reserve(self.chunk);
                (self.emit)(out)?;
            }
        }
        Ok(total)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Inverse of [`tar_gz_into_chunks`]: decode `bytes` as gzip+tar
/// and extract every entry under `dest`. Runs synchronously — the
/// caller hosts it on a blocking thread.
///
/// The archive is read once in full before anything is written: a link, a
/// device, or more data or entries than [`Limits`] allows refuses it whole.
pub(crate) fn untar_gz_into(bytes: &[u8], dest: &Path) -> std::io::Result<()> {
    untar_gz_within(bytes, dest, Limits::TENANT)
}

/// How much an archive may unpack to. Its compressed size says nothing about it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Decompressed bytes, tar framing included.
    pub bytes: u64,
    pub entries: usize,
}

impl Limits {
    /// Far above any markdown corpus.
    const TENANT: Self = Self {
        bytes: 2 * 1024 * 1024 * 1024,
        entries: 500_000,
    };

    /// The decompressed stream, cut one byte past the limit.
    pub(crate) fn reader<R: std::io::Read>(self, gz: R) -> std::io::Take<R> {
        gz.take(self.bytes.saturating_add(1))
    }
}

fn untar_gz_within(bytes: &[u8], dest: &Path, limits: Limits) -> std::io::Result<()> {
    let refuse = |why: String| std::io::Error::new(std::io::ErrorKind::InvalidData, why);
    let mut archive = tar::Archive::new(limits.reader(flate2::read::GzDecoder::new(bytes)));
    let mut entries = 0usize;
    let mut total = 0u64;
    for entry in archive.entries()? {
        let entry = entry?;
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() {
            return Err(refuse(format!(
                "archive entry `{}` is a link or device; only files and directories are accepted",
                entry.path()?.display()
            )));
        }
        entries += 1;
        total = total.saturating_add(entry.size());
        if entries > limits.entries || total > limits.bytes {
            return Err(refuse(format!(
                "archive unpacks to more than {} entries or {} bytes",
                limits.entries, limits.bytes
            )));
        }
    }
    std::fs::create_dir_all(dest)?;
    let mut archive = tar::Archive::new(limits.reader(flate2::read::GzDecoder::new(bytes)));
    archive.unpack(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(entries: &[(&str, tar::EntryType, &str)]) -> Vec<u8> {
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
        for (name, kind, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(*kind);
            h.set_mode(0o644);
            if kind.is_file() {
                h.set_size(data.len() as u64);
                tar.append_data(&mut h, name, data.as_bytes()).unwrap();
            } else {
                h.set_size(0);
                tar.append_link(&mut h, name, data).unwrap();
            }
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn export(root: &Path) -> Vec<u8> {
        let mut out = Vec::new();
        tar_gz_into_chunks(root, 1024, |c| {
            out.extend_from_slice(&c);
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn an_export_round_trips() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::create_dir_all(a.path().join("skills/empty")).unwrap();
        std::fs::write(a.path().join("skills/note.md"), "body").unwrap();
        untar_gz_into(&export(a.path()), b.path()).unwrap();
        let read = std::fs::read_to_string(b.path().join("skills/note.md")).unwrap();
        assert_eq!(read, "body");
        assert!(b.path().join("skills/empty").is_dir());
    }

    #[test]
    fn an_archive_with_a_link_is_refused_whole() {
        for kind in [tar::EntryType::Symlink, tar::EntryType::Link] {
            let dest = tempfile::tempdir().unwrap();
            let bytes = archive(&[
                ("ok.md", tar::EntryType::Regular, "fine"),
                ("x.md", kind, "/etc/hostname"),
            ]);
            let err = untar_gz_into(&bytes, dest.path()).unwrap_err();
            assert!(err.to_string().contains("link"), "{err}");
            assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_export_does_not_disclose_a_linked_host_file() {
        let (host, root, back) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        std::fs::write(host.path().join("secret"), "host secret").unwrap();
        std::fs::write(root.path().join("ok.md"), "fine").unwrap();
        std::os::unix::fs::symlink(host.path().join("secret"), root.path().join("x.md")).unwrap();
        std::os::unix::fs::symlink(host.path(), root.path().join("dir")).unwrap();
        untar_gz_into(&export(root.path()), back.path()).unwrap();
        let names: Vec<_> = std::fs::read_dir(back.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["ok.md"]);
    }

    #[test]
    fn an_archive_over_the_limits_is_refused() {
        let dest = tempfile::tempdir().unwrap();
        let big = "x".repeat(10_000);
        let bytes = archive(&[
            ("a.md", tar::EntryType::Regular, &big),
            ("b.md", tar::EntryType::Regular, "b"),
        ]);
        for limits in [
            Limits {
                bytes: 9_000,
                entries: 10,
            },
            Limits {
                bytes: 1 << 20,
                entries: 1,
            },
        ] {
            assert!(untar_gz_within(&bytes, dest.path(), limits).is_err());
        }
        assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);
    }
}
