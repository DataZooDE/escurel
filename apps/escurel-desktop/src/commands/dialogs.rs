//! Desktop native file/folder picker dialogs and safe path reveal commands.

use std::path::PathBuf;

use tauri::{AppHandle, Manager as _};
use tauri_plugin_dialog::{DialogExt as _, FilePath};
use tauri_plugin_opener::OpenerExt as _;

use super::{LocalDataDirCache, resolve_bin, resolve_data_dir_from_cache};
use crate::cli_bridge::{self, ProcessEnv, TargetOs};

/// Paths the user chose in a native dialog or got back from a backup. The
/// WebView may reveal these in addition to the known Escurel folders.
#[derive(Default)]
pub(crate) struct UserPickedPaths(std::sync::Mutex<Vec<PathBuf>>);

impl UserPickedPaths {
    pub(crate) fn remember(&self, path: PathBuf) {
        if let Ok(mut paths) = self.0.lock()
            && !paths.contains(&path)
        {
            paths.push(path);
        }
    }

    pub(crate) fn snapshot(&self) -> Vec<PathBuf> {
        self.0.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

fn file_path_to_string(fp: FilePath) -> String {
    fp.as_path()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| fp.to_string())
}

#[tauri::command]
pub(crate) async fn pick_folder_cmd(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file().set_title("Choose Folder");
    if let Some(p) = default_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded = cli_bridge::expand_tilde(p, &ProcessEnv);
        if expanded.is_dir() {
            dialog = dialog.set_directory(expanded);
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_folder(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("folder dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

#[tauri::command]
pub(crate) async fn pick_files_cmd(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Vec<String>, String> {
    let mut dialog = app.dialog().file().set_title("Choose Files").add_filter(
        "Documents",
        &["pdf", "docx", "pptx", "xlsx", "md", "markdown", "txt"],
    );
    if let Some(p) = default_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded = cli_bridge::expand_tilde(p, &ProcessEnv);
        if expanded.is_dir() {
            dialog = dialog.set_directory(expanded);
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_files(move |choices| {
        let _ = tx.send(choices);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("file dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter().flatten() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked
        .unwrap_or_default()
        .into_iter()
        .map(file_path_to_string)
        .collect())
}

#[tauri::command]
pub(crate) async fn pick_ca_bundle_file_cmd(app: AppHandle) -> Result<Option<String>, String> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Choose Additional Root Certificate")
        .add_filter("PEM Certificates", &["pem", "crt", "cer"]);
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_file(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("certificate file dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

#[tauri::command]
pub(crate) async fn pick_key_file_cmd(app: AppHandle) -> Result<Option<String>, String> {
    let dialog = app.dialog().file().set_title("Choose API Key File");
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_file(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("key file dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

#[tauri::command]
pub(crate) async fn pick_backup_archive_cmd(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Choose Backup Archive")
        .add_filter("Backup Archives", &["gz", "tgz"]);
    if let Some(p) = default_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded = cli_bridge::expand_tilde(p, &ProcessEnv);
        if expanded.is_dir() {
            dialog = dialog.set_directory(expanded);
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_file(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("backup dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

/// Expand a WebView-supplied path and list the locations it may point into.
async fn openable_path_request(
    app: &AppHandle,
    path: &str,
) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("path is empty".to_owned());
    }
    let expanded = cli_bridge::expand_tilde(trimmed, &ProcessEnv);
    let cached_dir = app
        .state::<LocalDataDirCache>()
        .0
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let picked = app.state::<UserPickedPaths>().snapshot();
    tauri::async_runtime::spawn_blocking(move || {
        let status = resolve_bin()
            .ok()
            .and_then(|bin| cli_bridge::run_status(&bin).ok());
        let data_dir = resolve_data_dir_from_cache(cached_dir).ok();
        let mut roots = cli_bridge::openable_roots(
            data_dir.as_deref(),
            status.as_ref(),
            TargetOs::current(),
            &ProcessEnv,
        );
        roots.extend(picked);
        (expanded, roots)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))
}

#[tauri::command]
pub(crate) async fn reveal_path_cmd(app: AppHandle, path: String) -> Result<(), String> {
    let (requested, roots) = openable_path_request(&app, &path).await?;
    let existing = cli_bridge::resolve_openable_path(&requested, &roots)?;
    let opener = app.opener();
    if existing == requested && opener.reveal_item_in_dir(&existing).is_ok() {
        return Ok(());
    }
    // Only ever open a folder: opening a file could run it.
    let folder = if existing.is_dir() {
        existing.as_path()
    } else {
        existing.parent().unwrap_or(&existing)
    };
    opener
        .open_path(folder.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("failed to open folder: {e}"))
}
