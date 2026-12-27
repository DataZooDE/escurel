//! Build script for `escurel-cli`.
//!
//! When `ESCUREL_EMBED_VSIX` is set (by release CI after packaging
//! `editors/vscode`), embeds that `.vsix` file directly into the `escurel`
//! binary so `escurel connect vscode` works completely offline. In normal
//! dev builds where `ESCUREL_EMBED_VSIX` is unset or empty, emits `None` so
//! `escurel connect vscode` falls back to `--vsix` or `editors/vscode/*.vsix`.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=ESCUREL_EMBED_VSIX");

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR must be set"));
    let generated = out_dir.join("embedded_vsix.rs");

    let vsix_env = std::env::var_os("ESCUREL_EMBED_VSIX")
        .map(|s| s.to_string_lossy().trim().to_owned())
        .filter(|s| !s.is_empty());

    let code = match vsix_env {
        Some(raw_path) => {
            let src = PathBuf::from(&raw_path);
            assert!(
                src.is_file(),
                "ESCUREL_EMBED_VSIX points to missing or non-file path: {}",
                src.display()
            );
            println!("cargo:rerun-if-changed={}", src.display());
            let dst = out_dir.join("embedded.vsix");
            std::fs::copy(&src, &dst).unwrap_or_else(|e| {
                panic!(
                    "failed to copy ESCUREL_EMBED_VSIX from {} to {}: {e}",
                    src.display(),
                    dst.display()
                )
            });
            "/// Embedded VS Code extension archive compiled from `ESCUREL_EMBED_VSIX`.\n\
             pub const EMBEDDED_VSIX: Option<&[u8]> = Some(include_bytes!(concat!(env!(\"OUT_DIR\"), \"/embedded.vsix\")));\n"
        }
        None => {
            "/// No `.vsix` was embedded at build time (`ESCUREL_EMBED_VSIX` unset).\n\
             pub const EMBEDDED_VSIX: Option<&[u8]> = None;\n"
        }
    };

    std::fs::write(&generated, code).expect("write embedded_vsix.rs");
}
