#!/usr/bin/env bash
# Run the live tests of both remote store clients and the mirror's start
# check against the real stores, in one go:
#
#   crates/escurel-storage/tests/remote_graph_live.rs   (Graph document library)
#   crates/escurel-storage/tests/remote_drive_live.rs   (shared drive)
#   crates/escurel-mirror/tests/live_start.rs           (start check, both)
#   crates/escurel-mirror/tests/live_originals.rs       (original files, both)
#
# Settings come from the environment (see the test files). Secrets are never
# passed as values: only paths to files that hold them, which must be mode
# 600. This script prints variable NAMES and file PATHS, never a value read
# from a secret file.
#
#   Graph:  ESCUREL_GRAPH_LIVE_TENANT_ID, _CLIENT_ID, _DRIVE_ID, _FOLDER and
#           either _CERT_FILE + _KEY_FILE or _CLIENT_SECRET_FILE
#   Drive:  ESCUREL_DRIVE_LIVE_DRIVE_ID, _KEY_FILE and _FOLDER_ID or _FOLDER
#
# Optionally REMOTE_STORE_LIVE_ENV names a file of `export VAR=...` lines
# (mode 600) of those settings, read first (parsed, not sourced); it should
# hold paths, not secrets.
#
# A store whose settings are missing is skipped (said so). Exit status: that
# of the first failing suite, 0 when all ran (or were skipped) cleanly.
#
# Usage: scripts/remote-store-live.sh [graph|drive|all]   (default: all)
set -euo pipefail
set +x # never trace: a traced line could show a value

which="${1:-all}"
case "$which" in
graph | drive | all) ;;
*)
	echo "usage: $0 [graph|drive|all]" >&2
	exit 2
	;;
esac

mode_of() { stat -c '%a' "$1" 2>/dev/null || stat -f '%Lp' "$1"; }

secret_file_ok() {
	local var="$1" path="${!1:-}"
	if [[ -z "$path" ]]; then
		return 0
	fi
	if [[ ! -r "$path" ]]; then
		echo "error: $var names a file that cannot be read: $path" >&2
		return 1
	fi
	local mode
	mode="$(mode_of "$path")"
	if [[ "${mode: -2}" != "00" ]]; then
		echo "error: $var ($path) has mode $mode; give it mode 600" >&2
		return 1
	fi
}

# Read, never sourced: only `[export ]NAME=value` lines whose NAME is one of
# the live settings (`ESCUREL_GRAPH_LIVE_*`, `ESCUREL_DRIVE_LIVE_*`) are taken;
# anything else is refused by line number (the line itself is not shown).
load_env_file() {
	local file="$1" n=0 line name value
	while IFS= read -r line || [[ -n "$line" ]]; do
		n=$((n + 1))
		[[ "$line" =~ ^[[:space:]]*(#.*)?$ ]] && continue
		if [[ "$line" =~ ^[[:space:]]*(export[[:space:]]+)?((ESCUREL_GRAPH_LIVE|ESCUREL_DRIVE_LIVE)_[A-Z0-9_]+)=(.*)$ ]]; then
			name="${BASH_REMATCH[2]}"
			value="${BASH_REMATCH[4]}"
			if [[ "$value" =~ ^\"(.*)\"$ || "$value" =~ ^\'(.*)\'$ ]]; then
				value="${BASH_REMATCH[1]}"
			fi
			export "$name=$value"
		else
			echo "error: $file line $n is not a live setting (\`[export ]ESCUREL_{GRAPH,DRIVE}_LIVE_*=...\`)" >&2
			return 1
		fi
	done <"$file"
}

if [[ -n "${REMOTE_STORE_LIVE_ENV:-}" ]]; then
	secret_file_ok REMOTE_STORE_LIVE_ENV
	load_env_file "$REMOTE_STORE_LIVE_ENV"
fi

for v in ESCUREL_GRAPH_LIVE_KEY_FILE ESCUREL_GRAPH_LIVE_CLIENT_SECRET_FILE ESCUREL_DRIVE_LIVE_KEY_FILE; do
	secret_file_ok "$v"
done

have_graph() {
	[[ -n "${ESCUREL_GRAPH_LIVE_TENANT_ID:-}" && -n "${ESCUREL_GRAPH_LIVE_CLIENT_ID:-}" &&
		-n "${ESCUREL_GRAPH_LIVE_DRIVE_ID:-}" && -n "${ESCUREL_GRAPH_LIVE_FOLDER:-}" ]] &&
		{ [[ -n "${ESCUREL_GRAPH_LIVE_CLIENT_SECRET_FILE:-}" ]] ||
			[[ -n "${ESCUREL_GRAPH_LIVE_CERT_FILE:-}" && -n "${ESCUREL_GRAPH_LIVE_KEY_FILE:-}" ]]; }
}
have_drive() {
	[[ -n "${ESCUREL_DRIVE_LIVE_DRIVE_ID:-}" && -n "${ESCUREL_DRIVE_LIVE_KEY_FILE:-}" ]] &&
		{ [[ -n "${ESCUREL_DRIVE_LIVE_FOLDER_ID:-}" ]] || [[ -n "${ESCUREL_DRIVE_LIVE_FOLDER:-}" ]]; }
}

status=0
run() {
	local name="$1"
	shift
	echo "== $name"
	if ! "$@"; then
		echo "== $name: FAILED" >&2
		[[ $status -ne 0 ]] || status=1
	fi
}

cd "$(dirname "$0")/.."
# Single-threaded: the suites share one scratch folder each, and the output
# stays readable.
opts=(--ignored --nocapture --test-threads=1)

if [[ "$which" == graph || "$which" == all ]]; then
	if have_graph; then
		run "graph client" cargo test -p escurel-storage --features graph-store \
			--test remote_graph_live -- "${opts[@]}"
		run "graph start check" cargo test -p escurel-mirror --test live_start -- \
			graph_ "${opts[@]}"
		run "graph originals" cargo test -p escurel-mirror --test live_originals -- \
			graph_ "${opts[@]}"
	else
		echo "== graph: skipped (ESCUREL_GRAPH_LIVE_* incomplete)"
	fi
fi
if [[ "$which" == drive || "$which" == all ]]; then
	if have_drive; then
		run "drive client" cargo test -p escurel-storage --features drive-store \
			--test remote_drive_live -- "${opts[@]}"
		run "drive start check" cargo test -p escurel-mirror --test live_start -- \
			drive_ "${opts[@]}"
		run "drive originals" cargo test -p escurel-mirror --test live_originals -- \
			drive_ "${opts[@]}"
	else
		echo "== drive: skipped (ESCUREL_DRIVE_LIVE_* incomplete)"
	fi
fi
exit "$status"
