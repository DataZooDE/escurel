#!/usr/bin/env python3
"""Realistic end-to-end test for Shared Pairing Link v=3 + CLI `--stdin`.

Runs the REAL built `escurel` CLI binary against the REAL built `escurel-gateway`
binary (zero mocks for CLI, gateway, crypto, SQLite, or pairing state machine).

Verifies:
1. N+1 emitters invariant: `escurel-gateway` `POST /api/pair` STILL emits legacy
   `escurel-pair://v2?...`, and `escurel mobile pair` STILL emits legacy `escurel://pair?...`.
2. `escurel gateway pair --stdin` with a `v=3` `escurel.node` link (`http://127.0.0.1:<port>/pair#v=3&...`
   using explicit `--allow-insecure-loopback`) completes full `/pair/claim` -> SAS match ->
   admin confirm -> `/pair/collect` -> `enrollment.json` saved.
3. Process argv privacy: inspects `/proc/<pid>/cmdline` of the live `escurel gateway pair --stdin`
   process while paused on `--confirm-flag` to prove `c` NEVER appears in argv!
4. Zero secret leaks: proves `c` NEVER appears in CLI stdout, CLI stderr, gateway logs,
   `pending.json`, `config.json`, or `enrollment.json`.
5. Legacy reader compatibility + deprecation notice: positional `escurel gateway pair <legacy-v2-uri>`
   emits a clear deprecation warning to stderr recommending `--stdin` and still pairs cleanly.
6. Universal handling refusals (non-zero exit, zero server claim):
   - `v=3` `escurel.companion` link -> polite refusal ("This link is for pairing a phone...")
   - legacy `escurel://pair?...` link -> polite refusal
   - unknown `v=4` and unknown `purpose=erpl.outpost` -> exact update message
     ("This link needs a newer version of Escurel.")

Usage:
  python3 tests/pairing_v3_cli_e2e.py <escurel-cli-bin> <escurel-gateway-bin>
"""

from __future__ import annotations

import base64
import hashlib
import http.server
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, utils


def b64u(b: bytes) -> str:
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode("ascii")


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def gen_p256_key() -> tuple[ec.EllipticCurvePrivateKey, bytes, dict, str]:
    sk = ec.generate_private_key(ec.SECP256R1())
    pem = sk.private_bytes(
        encoding=serialization.Encoding.PEM,
        format=serialization.PrivateFormat.PKCS8,
        encryption_algorithm=serialization.NoEncryption(),
    )
    nums = sk.public_key().public_numbers()
    x = b64u(nums.x.to_bytes(32, "big"))
    y = b64u(nums.y.to_bytes(32, "big"))
    jwk = {"kty": "EC", "crv": "P-256", "x": x, "y": y}
    canon = json.dumps({"crv": "P-256", "kty": "EC", "x": x, "y": y}, separators=(",", ":"), sort_keys=True)
    kid = b64u(hashlib.sha256(canon.encode("utf-8")).digest())
    return sk, pem, jwk, kid


def es256_sign_raw(sk: ec.EllipticCurvePrivateKey, msg: bytes) -> bytes:
    der = sk.sign(msg, ec.ECDSA(hashes.SHA256()))
    r, s = utils.decode_dss_signature(der)
    return r.to_bytes(32, "big") + s.to_bytes(32, "big")


def jws_encode_es256(sk: ec.EllipticCurvePrivateKey, typ: str, kid: str, payload: dict) -> str:
    hdr = b64u(json.dumps({"alg": "ES256", "typ": typ, "kid": kid}, separators=(",", ":")).encode("utf-8"))
    pay = b64u(json.dumps(payload, separators=(",", ":")).encode("utf-8"))
    sig = b64u(es256_sign_raw(sk, f"{hdr}.{pay}".encode("ascii")))
    return f"{hdr}.{pay}.{sig}"


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def http_req(
    url: str,
    method: str = "GET",
    body: bytes | None = None,
    headers: dict | None = None,
    timeout: float = 10.0,
) -> tuple[int, dict, bytes]:
    req = urllib.request.Request(url, data=body, method=method, headers=headers or {})
    opener = urllib.request.build_opener(NoRedirect())
    try:
        with opener.open(req, timeout=timeout) as resp:
            return resp.status, {k.lower(): v for k, v in resp.headers.items()}, resp.read()
    except urllib.error.HTTPError as e:
        return e.code, {k.lower(): v for k, v in e.headers.items()}, e.read()


def wait_ready(base: str, timeout: float = 15.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            st, _, _ = http_req(base + "/healthz", timeout=1.0)
            if st == 200:
                return
        except Exception:
            pass
        time.sleep(0.1)
    raise RuntimeError("escurel-gateway did not become healthy in time")


def start_mock_oidc_idp(port: int, idp_sk, idp_jwk: dict, idp_kid: str) -> http.server.ThreadingHTTPServer:
    issuer = f"http://127.0.0.1:{port}"
    jwk_with_kid = {**idp_jwk, "kid": idp_kid, "use": "sig", "alg": "ES256"}

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, fmt, *args):
            return

        def do_GET(self):
            if self.path == "/jwks.json":
                body = json.dumps({"keys": [jwk_with_kid]}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            self.send_response(404)
            self.end_headers()

        def do_POST(self):
            ln = int(self.headers.get("Content-Length", "0"))
            raw = self.rfile.read(ln).decode("utf-8", errors="replace")
            if self.path == "/token":
                qs = urllib.parse.parse_qs(raw)
                nonce = qs.get("code", [""])[0]
                now = int(time.time())
                id_tok = jws_encode_es256(
                    idp_sk,
                    "JWT",
                    idp_kid,
                    {
                        "iss": issuer,
                        "sub": "u_admin_e2e",
                        "aud": "e2e-client",
                        "email": "alice@e2e.test",
                        "name": "Alice Admin",
                        "nonce": nonce,
                        "iat": now,
                        "exp": now + 300,
                    },
                )
                body = json.dumps({"id_token": id_tok, "access_token": "idp_at", "token_type": "Bearer"}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            self.send_response(404)
            self.end_headers()

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    return srv


def mint_admin_session(origin: str, online_sk, online_kid: str) -> tuple[str, str]:
    """Mint a valid signed SSO session cookie using the gateway's own online signing key."""
    now_s = int(time.time())
    now_ms = now_s * 1000
    csrf = "csrf_" + os.urandom(8).hex()
    payload = {
        "sid": "sess_" + os.urandom(6).hex(),
        "csrf": csrf,
        "aid": "u_admin_e2e",
        "uid": "u_admin_e2e",
        "sub": "u_admin_e2e",
        "email": "alice@e2e.test",
        "name": "Alice Admin",
        "prov": "google",
        "role": "owner",
        "tid": "t_e2e",
        "tname": "E2E Org",
        "tstat": "active",
        "tshard": "esc-0",
        "iat_ms": now_ms,
        "exp": now_s + 3600,
    }
    tok = jws_encode_es256(online_sk, "epl-session+jwt", online_kid, payload)
    st, _, body = http_req(f"{origin}/api/me", headers={"Cookie": f"epl_s={tok}"})
    if st == 200:
        me = json.loads(body)
        return f"epl_s={tok}", me["csrf"]
    raise RuntimeError(f"Could not authenticate admin session against gateway /api/me (status={st}, body={body!r})")


def make_cli_env(data_dir: Path) -> dict[str, str]:
    env = dict(os.environ)
    env["ESCUREL_DATA_DIR"] = str(data_dir)
    env["XDG_DATA_HOME"] = str(data_dir / "xdg_data")
    env["XDG_CONFIG_HOME"] = str(data_dir / "xdg_config")
    env["HOME"] = str(data_dir / "home")
    (data_dir / "home").mkdir(parents=True, exist_ok=True)
    return env


def run_cli_pair_and_confirm(
    cli_bin: str,
    origin: str,
    admin_cookie: str,
    csrf: str,
    data_dir: Path,
    uri: str,
    use_stdin: bool,
    secret_sentinels: list[str],
) -> tuple[str, str]:
    confirm_flag = data_dir / "confirm.flag"
    cmd = [
        cli_bin,
        "gateway",
        "pair",
        "--json",
        "--allow-insecure-loopback",
        "--confirm-flag",
        str(confirm_flag),
        "--timeout-secs",
        "30",
    ]
    if use_stdin:
        cmd.append("--stdin")
    else:
        cmd.append(uri)

    proc = subprocess.Popen(
        cmd,
        env=make_cli_env(data_dir),
        stdin=subprocess.PIPE if use_stdin else subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        if use_stdin:
            assert proc.stdin is not None
            proc.stdin.write(uri + "\n")
            proc.stdin.flush()
            proc.stdin.close()

        assert proc.stdout is not None
        sas_line = proc.stdout.readline()
        if not sas_line:
            stderr_err = proc.stderr.read() if proc.stderr else ""
            raise RuntimeError(f"CLI exited before SAS event (rc={proc.poll()}): {stderr_err}")
        sas_ev = json.loads(sas_line)
        assert sas_ev["event"] == "sas_ready", sas_ev
        pairing_id = sas_ev["pairing_id"]
        sas_code = sas_ev["sas"]

        # Verify process argv does NOT contain any pairing secret when --stdin is used!
        proc_cmdline = Path(f"/proc/{proc.pid}/cmdline")
        if use_stdin and proc_cmdline.exists():
            argv_bytes = proc_cmdline.read_bytes().decode("utf-8", errors="replace")
            for sentinel in secret_sentinels:
                assert sentinel not in argv_bytes, f"SECRET LEAKED INTO /proc/pid/cmdline: {sentinel!r}"
            assert uri not in argv_bytes, "Full URI leaked into /proc/pid/cmdline"

        # Confirm on CLI side via confirm flag AND confirm on real gateway via admin API
        confirm_flag.write_text("ok", encoding="utf-8")
        st, _, cbody = http_req(
            f"{origin}/api/pair/{pairing_id}/confirm",
            method="POST",
            headers={
                "Cookie": admin_cookie,
                "X-CSRF-Token": csrf,
                "Content-Type": "application/json",
            },
            body=json.dumps({"sas": sas_code}).encode("utf-8"),
        )
        assert st == 200, f"admin confirm failed ({st}): {cbody}"

        rest_stdout, stderr_txt = proc.communicate(timeout=20)
        assert proc.returncode == 0, f"CLI pair failed rc={proc.returncode}: stderr={stderr_txt}"
        paired_ev = json.loads(rest_stdout.strip().splitlines()[-1])
        assert paired_ev["event"] == "paired", paired_ev
        assert paired_ev["gateway_origin"] == origin, paired_ev

        # Verify enrollment.json saved and ZERO secret sentinels leaked into stdout, stderr, or disk files!
        enr_files = list(data_dir.rglob("enrollment.json"))
        assert len(enr_files) == 1, f"expected exactly 1 enrollment.json under {data_dir}, found {enr_files}"
        full_stdout = sas_line + rest_stdout
        for sentinel in secret_sentinels:
            assert sentinel not in full_stdout, f"Secret leaked in CLI stdout: {sentinel!r}"
            assert sentinel not in stderr_txt, f"Secret leaked in CLI stderr: {sentinel!r}"
            for disk_file in data_dir.rglob("*.json"):
                content = disk_file.read_text(encoding="utf-8", errors="replace")
                assert sentinel not in content, f"Secret leaked in {disk_file}"

        return full_stdout, stderr_txt
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)


def main() -> int:
    if len(sys.argv) != 3:
        print(f"usage: {sys.argv[0]} <escurel-cli-bin> <escurel-gateway-bin>", file=sys.stderr)
        return 2
    cli_bin = sys.argv[1]
    gw_bin = sys.argv[2]

    tmp_base = os.environ.get("TMPDIR") or str(Path.home() / ".cache" / "escurel" / "pairing-e2e")
    Path(tmp_base).mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="pairing_v3_cli_e2e_", dir=tmp_base))
    gw_proc: subprocess.Popen | None = None
    idp_srv = None
    try:
        online_sk, online_pem, _, online_kid = gen_p256_key()
        _, root_pem, _, root_kid = gen_p256_key()
        idp_sk, _, idp_jwk, idp_kid = gen_p256_key()

        online_pem_path = work / "online.pem"
        root_pem_path = work / "root.pem"
        online_pem_path.write_bytes(online_pem)
        root_pem_path.write_bytes(root_pem)

        idp_port = pick_free_port()
        idp_srv = start_mock_oidc_idp(idp_port, idp_sk, idp_jwk, idp_kid)

        gw_port = pick_free_port()
        origin = f"http://127.0.0.1:{gw_port}"
        gw_db = work / "gw.db"
        gw_log = work / "gw.log"
        gw_env = {
            **os.environ,
            "ESCUREL_GW_PORT": str(gw_port),
            "ESCUREL_GW_BIND": "127.0.0.1",
            "ESCUREL_GW_ORIGIN": origin,
            "ESCUREL_GW_DB_PATH": str(gw_db),
            "ESCUREL_GW_SIGNER": "pem",
            "ESCUREL_GW_STORE": "sqlite",
            "ESCUREL_GW_SIGNING_KEY_PEM": str(online_pem_path),
            "ESCUREL_GW_TRUST_ROOT_PEM": str(root_pem_path),
            "ESCUREL_GW_SECURE_COOKIES": "false",
            "ESCUREL_OIDC_ISSUER": f"http://127.0.0.1:{idp_port}",
            "ESCUREL_OIDC_CLIENT_ID": "e2e-client",
            "ESCUREL_OIDC_CLIENT_SECRET": "e2e-secret",
            "ESCUREL_OIDC_AUTH_ENDPOINT": f"http://127.0.0.1:{idp_port}/authorize",
            "ESCUREL_OIDC_TOKEN_ENDPOINT": f"http://127.0.0.1:{idp_port}/token",
            "ESCUREL_OIDC_JWKS_URI": f"http://127.0.0.1:{idp_port}/jwks.json",
            "OIDC_USER_MAP_JSON": json.dumps(
                {"alice@e2e.test": {"tenant_id": "t_e2e", "tenant_name": "E2E Org", "role": "admin"}}
            ),
        }
        with open(gw_log, "w", encoding="utf-8") as log_fh:
            gw_proc = subprocess.Popen(
                [gw_bin],
                env=gw_env,
                stdout=log_fh,
                stderr=subprocess.STDOUT,
                text=True,
            )
        wait_ready(origin)

        # Authenticate admin session against real gateway
        admin_cookie, csrf = mint_admin_session(origin, online_sk, online_kid)

        # 1. Create pairing on real gateway -> assert N+1 emitter STILL emits legacy escurel-pair://v2?
        st, _, pbody = http_req(
            f"{origin}/api/pair",
            method="POST",
            headers={
                "Cookie": admin_cookie,
                "X-CSRF-Token": csrf,
                "Content-Type": "application/json",
            },
            body=json.dumps({"slug": "node-v3-stdin", "label": "E2E Desktop v3"}).encode("utf-8"),
        )
        assert st == 200, f"POST /api/pair failed ({st}): {pbody}"
        pair1 = json.loads(pbody)
        assert pair1["pairing_uri"].startswith("escurel-pair://v2?"), (
            f"N+1 violation: gateway must still emit legacy escurel-pair://v2?, got {pair1['pairing_uri']}"
        )

        # Construct canonical v=3 escurel.node link backed by the real gateway's pairing record
        exp_s = max(int(pair1["expires_at_ms"] // 1000), int(time.time()) + 60)
        c_v3 = f"{pair1['code']}.{pair1['pair_secret']}"
        v3_uri = (
            f"{origin}/pair#v=3&purpose=escurel.node&id={pair1['pairing_id']}"
            f"&c={c_v3}&k={pair1['trust_root_thumbprint']}&exp={exp_s}&ws=personal&name=E2E%20Node"
        )
        # Wrap with chat quotes + period to exercise paste trimming end-to-end too!
        wrapped_v3_uri = f'"{v3_uri}".'

        data_dir_v3 = work / "cli_v3"
        data_dir_v3.mkdir()
        run_cli_pair_and_confirm(
            cli_bin=cli_bin,
            origin=origin,
            admin_cookie=admin_cookie,
            csrf=csrf,
            data_dir=data_dir_v3,
            uri=wrapped_v3_uri,
            use_stdin=True,
            secret_sentinels=[pair1["code"], pair1["pair_secret"], c_v3],
        )
        print("[1/6] Real CLI `gateway pair --stdin` with v=3 escurel.node + /proc argv privacy: PASS")

        # 1b. Replay of already-used v=3 link from a second node fails cleanly with user-understandable message
        data_dir_replay = work / "cli_v3_replay"
        data_dir_replay.mkdir()
        r_replay = subprocess.run(
            [cli_bin, "gateway", "pair", "--stdin", "--allow-insecure-loopback", "--yes"],
            input=v3_uri + "\n",
            env=make_cli_env(data_dir_replay),
            capture_output=True,
            text=True,
            check=False,
        )
        assert r_replay.returncode != 0, "replaying an already-used v=3 link must fail"
        assert (
            "already used" in r_replay.stderr.lower()
            or "revoked" in r_replay.stderr.lower()
            or "expired" in r_replay.stderr.lower()
        ), f"Expected user-understandable reuse error, got: {r_replay.stderr!r}"
        for sentinel in [pair1["code"], pair1["pair_secret"], c_v3]:
            assert sentinel not in r_replay.stdout and sentinel not in r_replay.stderr

        # Empty stdin fails with clear user-understandable message
        r_empty = subprocess.run(
            [cli_bin, "gateway", "pair", "--stdin"],
            input="   \n",
            env=make_cli_env(data_dir_replay),
            capture_output=True,
            text=True,
            check=False,
        )
        assert r_empty.returncode != 0
        assert "no pairing uri received on stdin" in r_empty.stderr.lower(), r_empty.stderr
        print("[2/6] Already-used v=3 replay & empty stdin return user-understandable errors (zero leaks): PASS")

        # 2. Legacy positional `escurel gateway pair <uri>` emits deprecation warning & still succeeds
        st, _, pbody2 = http_req(
            f"{origin}/api/pair",
            method="POST",
            headers={
                "Cookie": admin_cookie,
                "X-CSRF-Token": csrf,
                "Content-Type": "application/json",
            },
            body=json.dumps({"slug": "node-legacy-pos", "label": "E2E Desktop v2"}).encode("utf-8"),
        )
        assert st == 200, f"POST /api/pair #2 failed ({st}): {pbody2}"
        pair2 = json.loads(pbody2)
        data_dir_v2 = work / "cli_v2"
        data_dir_v2.mkdir()
        _, stderr_v2 = run_cli_pair_and_confirm(
            cli_bin=cli_bin,
            origin=origin,
            admin_cookie=admin_cookie,
            csrf=csrf,
            data_dir=data_dir_v2,
            uri=pair2["pairing_uri"],
            use_stdin=False,
            secret_sentinels=[pair2["code"], pair2["pair_secret"]],
        )
        assert "deprecated" in stderr_v2.lower() and "--stdin" in stderr_v2, (
            f"Expected deprecation notice recommending --stdin on stderr, got: {stderr_v2!r}"
        )
        print("[3/6] Positional legacy `escurel-pair://v2` emits deprecation warning & succeeds: PASS")

        # 3. Companion refusal + unknown version/purpose refusal (non-zero exit, zero c leak)
        data_dir_ref = work / "cli_refuse"
        data_dir_ref.mkdir()
        comp_secret = "COMP_SECRET_NEVER_LEAK_777"
        comp_v3 = (
            f"https://mac.ts.net/pair#v=3&purpose=escurel.companion&id=comp_1"
            f"&c={comp_secret}&ok={'0123456789abcdef' * 4}&exp=4102444800&ws=personal"
        )
        r_comp = subprocess.run(
            [cli_bin, "gateway", "pair", "--stdin"],
            input=comp_v3 + "\n",
            env=make_cli_env(data_dir_ref),
            capture_output=True,
            text=True,
            check=False,
        )
        assert r_comp.returncode != 0, "escurel.companion must fail with non-zero exit"
        assert "This link is for pairing a phone. Scan it with the Escurel mobile app." in r_comp.stderr, r_comp.stderr
        assert comp_secret not in r_comp.stdout and comp_secret not in r_comp.stderr

        future_v4 = (
            f"https://gateway.escurel.io/pair#v=4&purpose=escurel.node&id=p_v4"
            f"&c={comp_secret}&k={root_kid}&exp=4102444800"
        )
        r_v4 = subprocess.run(
            [cli_bin, "gateway", "pair", "--stdin"],
            input=future_v4 + "\n",
            env=make_cli_env(data_dir_ref),
            capture_output=True,
            text=True,
            check=False,
        )
        assert r_v4.returncode != 0
        assert "This link needs a newer version of Escurel." in r_v4.stderr, r_v4.stderr
        assert comp_secret not in r_v4.stdout and comp_secret not in r_v4.stderr

        outpost_p = (
            f"https://gateway.escurel.io/pair#v=3&purpose=erpl.outpost&id=p_op"
            f"&c={comp_secret}&k={root_kid}&exp=4102444800"
        )
        r_op = subprocess.run(
            [cli_bin, "gateway", "pair", "--stdin"],
            input=outpost_p + "\n",
            env=make_cli_env(data_dir_ref),
            capture_output=True,
            text=True,
            check=False,
        )
        assert r_op.returncode != 0
        assert "This link needs a newer version of Escurel." in r_op.stderr, r_op.stderr
        print("[4/6] CLI refuses escurel.companion + unknown v/purpose cleanly with non-zero exit: PASS")

        # 4. N+1 Desktop/CLI emitter invariant: `escurel mobile pair` STILL emits legacy `escurel://pair?...`
        data_dir_mob = work / "cli_mobile"
        data_dir_mob.mkdir()
        r_mob = subprocess.run(
            [cli_bin, "mobile", "pair", "--url", "https://my-mac.ts.net", "--label", "Phone", "--json"],
            env=make_cli_env(data_dir_mob),
            capture_output=True,
            text=True,
            check=False,
        )
        assert r_mob.returncode == 0, f"escurel mobile pair failed: {r_mob.stderr}"
        mob_json = json.loads(r_mob.stdout)
        assert mob_json["pair_uri"].startswith("escurel://pair?"), (
            f"N+1 violation: desktop mobile pair must still emit legacy escurel://pair?, got {mob_json['pair_uri']}"
        )
        assert "token=" not in mob_json["pair_uri"], "legacy bearer token= must never be emitted"
        print("[5/6] N+1 emitter invariant (`escurel mobile pair` still emits legacy `escurel://pair?`): PASS")

        # 6. Gateway log privacy check (non-vacuous): real gateway wrote logs AND zero secrets leaked
        gw_log_txt = gw_log.read_text(encoding="utf-8", errors="replace")
        assert len(gw_log_txt.strip()) > 0, "escurel-gateway log file was empty (check would be vacuous)"
        for sentinel in [pair1["code"], pair1["pair_secret"], pair2["code"], pair2["pair_secret"], comp_secret]:
            assert sentinel not in gw_log_txt, f"Pairing secret leaked in escurel-gateway logs: {sentinel!r}"
        print("[6/6] Non-vacuous gateway log privacy check (zero pairing secrets in real logs): PASS")

        print("PAIRING_V3_CLI_E2E: ALL 6/6 PASS")
        return 0
    finally:
        if gw_proc is not None and gw_proc.poll() is None:
            gw_proc.terminate()
            try:
                gw_proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                gw_proc.kill()
        if idp_srv is not None:
            idp_srv.shutdown()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
