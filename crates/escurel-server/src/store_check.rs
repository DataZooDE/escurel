//! `escurel-server store-check`: may this deployment use the remote folder
//! its `ESCUREL_MIRROR_*` settings name? Run by a deployment tool before it
//! switches a deployment to a remote store.
//!
//! Reads the same `ESCUREL_MIRROR_*` environment as the server (and
//! `ESCUREL_TENANT`, `ESCUREL_SERVER_DATA_DIR` only to find the default
//! instance file), builds the store client, and runs
//! [`escurel_mirror::check_folder`]: it needs no tenant data directory, opens
//! no ledger and claims no marker. It answers exactly one JSON line on
//! stdout:
//!
//! ```json
//! {"ok":true,"target":"…","folder":"empty","foreign_files":0,"probe":"passed","code":"ready","message":"…"}
//! ```
//!
//! `folder` is `empty`, `ours`, `other_owner`, `foreign_files` or `unknown`;
//! `probe` `passed`, `failed` or `skipped`; `code` `ready`, `other_owner`,
//! `foreign_files`, `store_unavailable`, `store_refused`, `probe_failed`, or
//! `config` / `usage` (exit 2). Exit `0` when the folder is usable (empty or
//! ours, and the probe passed), `1` when it is not, `2` for a usage or
//! configuration error. `message` is written for an end user.

use std::time::Duration;

use serde_json::{Value, json};

use crate::config::{
    EnvSource, mirror_config_alone, mirror_instance_id_if_any, mirror_remote_client,
};

/// Each remote call of the check may take this long.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The check for `args` (the arguments after `store-check`) and `env`: the
/// exit code and the one JSON line.
pub async fn run(args: &[String], env: &dyn EnvSource) -> (u8, Value) {
    if let Some(extra) = args.first() {
        return (
            2,
            failure(
                "",
                "usage",
                &format!(
                    "store-check takes no arguments (got `{extra}`); it reads the \
                     ESCUREL_MIRROR_* settings from the environment"
                ),
            ),
        );
    }
    let cfg = match mirror_config_alone(env) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => {
            return (
                2,
                failure(
                    "",
                    "config",
                    "No storage is configured (ESCUREL_MIRROR_REMOTE is not set).",
                ),
            );
        }
        Err(e) => return (2, failure("", "config", &settings_invalid(&e))),
    };
    let tenant = env
        .get("ESCUREL_TENANT")
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "default".to_owned());
    let data_dir = env
        .get("ESCUREL_SERVER_DATA_DIR")
        .map(|d| d.trim().to_owned())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/data".to_owned());
    let remote = match mirror_remote_client(&cfg, &tenant) {
        Ok(r) => r,
        Err(e) => return (2, failure("", "config", &settings_invalid(&e))),
    };
    let instance = match mirror_instance_id_if_any(&cfg, std::path::Path::new(&data_dir)) {
        Ok(id) => id,
        Err(e) => {
            return (
                2,
                failure(&remote.target(), "config", &settings_invalid(&e)),
            );
        }
    };
    let checked =
        escurel_mirror::check_folder(remote.as_ref(), &tenant, instance.as_deref(), TIMEOUT).await;
    let code = u8::from(!checked.ok);
    let out = serde_json::to_value(&checked).unwrap_or_else(|e| {
        failure(
            &checked.target,
            "internal",
            &format!("the result cannot be written: {e}"),
        )
    });
    (code, out)
}

fn settings_invalid(e: &crate::ConfigError) -> String {
    format!("The storage settings are incomplete or invalid: {e}.")
}

fn failure(target: &str, code: &str, message: &str) -> Value {
    json!({
        "ok": false,
        "target": target,
        "folder": "unknown",
        "foreign_files": 0,
        "probe": "skipped",
        "code": code,
        "message": message,
    })
}
