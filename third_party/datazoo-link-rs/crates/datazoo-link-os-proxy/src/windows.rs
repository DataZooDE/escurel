#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use datazoo_link_core::parse_url;
use windows_sys::Win32::Foundation::{
    CloseHandle, GlobalFree, HANDLE, HGLOBAL, SEC_E_OK, SEC_I_CONTINUE_NEEDED,
};
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpGetDefaultProxyConfiguration, WinHttpGetIEProxyConfigForCurrentUser,
    WinHttpGetProxyForUrl, WinHttpOpen, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
    WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_AUTOPROXY_AUTO_DETECT, WINHTTP_AUTOPROXY_CONFIG_URL,
    WINHTTP_AUTOPROXY_OPTIONS, WINHTTP_AUTO_DETECT_TYPE_DHCP, WINHTTP_AUTO_DETECT_TYPE_DNS_A,
    WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_PROXY_INFO,
};
use windows_sys::Win32::Security::Authentication::Identity::{
    AcquireCredentialsHandleW, DeleteSecurityContext, FreeContextBuffer, FreeCredentialsHandle,
    InitializeSecurityContextW, SecBuffer, SecBufferDesc, ISC_REQ_ALLOCATE_MEMORY,
    ISC_REQ_CONNECTION, SECBUFFER_TOKEN, SECBUFFER_VERSION, SECPKG_CRED_OUTBOUND,
    SECURITY_NATIVE_DREP,
};
use windows_sys::Win32::Security::Credentials::SecHandle;
use windows_sys::Win32::Security::{
    CreateWellKnownSid, EqualSid, GetTokenInformation, TokenGroups, TokenUser, WinLocalServiceSid,
    WinLocalSystemSid, WinNetworkServiceSid, WinServiceSid, SECURITY_MAX_SID_SIZE, TOKEN_GROUPS,
    TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    make_origin_guarded_sspi_auth, parse_winhttp_proxy_list, proxy_bypass, proxy_source_label,
    ProxyAuthenticator, ProxyEndpoint, ProxyOrigin, ProxyResolution, ProxyRoute, ProxySource,
    ProxyWarningCode,
};

const WPAD_WARNING_TEXT: &str =
    "Your network auto-detected a proxy (WPAD) that asked to sign in. For your security, \
     automatic sign-in is blocked for auto-detected proxies. Ask your IT admin for the proxy \
     address and enter it under Settings -> Network -> Manual, or configure an administrator PAC URL.";

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// # Safety
/// `p` must be either null or a valid NUL-terminated UTF-16 string.
unsafe fn wide_ptr_to_string(p: *mut u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

struct GlobalFreeGuard(*mut u16);

impl Drop for GlobalFreeGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: WinHTTP allocates returned strings with GlobalAlloc and requires GlobalFree.
            unsafe {
                let _ = GlobalFree(self.0 as HGLOBAL);
            }
        }
    }
}

struct WinHttpSessionGuard(*mut c_void);

impl Drop for WinHttpSessionGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle was returned by WinHttpOpen and has not been closed yet.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid process token handle opened by OpenProcessToken.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub(crate) fn detect_windows_service_account() -> Option<String> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing; OpenProcessToken
    // writes a valid handle into `token` on success, guarded by HandleGuard.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let _tg = HandleGuard(token);

    let mut size = 0u32;
    // SAFETY: Querying required buffer length with null output buffer.
    unsafe {
        let _ = GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut size);
    }
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: `buf` is 8-byte aligned and at least `size` bytes long.
    if unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size, &mut size) }
        == 0
    {
        return None;
    }
    // SAFETY: `GetTokenInformation(TokenUser)` populated a valid `TOKEN_USER` at the start of `buf`.
    let user_sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };

    for (sid_type, name) in [
        (WinLocalSystemSid, "LocalSystem"),
        (WinLocalServiceSid, "LocalService"),
        (WinNetworkServiceSid, "NetworkService"),
    ] {
        let mut sid_buf = [0u8; SECURITY_MAX_SID_SIZE as usize];
        let mut sid_size = SECURITY_MAX_SID_SIZE;
        // SAFETY: `sid_buf` has capacity SECURITY_MAX_SID_SIZE and `user_sid` is valid while `buf` lives.
        if unsafe {
            CreateWellKnownSid(
                sid_type,
                ptr::null_mut(),
                sid_buf.as_mut_ptr().cast(),
                &mut sid_size,
            ) != 0
                && EqualSid(user_sid, sid_buf.as_mut_ptr().cast()) != 0
        } {
            return Some(name.to_owned());
        }
    }

    // Check SERVICE group SID (S-1-5-6) for domain service accounts / gMSA.
    let mut grp_size = 0u32;
    // SAFETY: Querying required buffer length for TokenGroups.
    unsafe {
        let _ = GetTokenInformation(token, TokenGroups, ptr::null_mut(), 0, &mut grp_size);
    }
    if grp_size > 0 {
        let mut grp_buf = vec![0u64; (grp_size as usize).div_ceil(8)];
        let mut svc_sid = [0u8; SECURITY_MAX_SID_SIZE as usize];
        let mut svc_sid_size = SECURITY_MAX_SID_SIZE;
        // SAFETY: `grp_buf` is 8-byte aligned and sized per GetTokenInformation; `svc_sid` fits SECURITY_MAX_SID_SIZE.
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenGroups,
                grp_buf.as_mut_ptr().cast(),
                grp_size,
                &mut grp_size,
            ) != 0
                && CreateWellKnownSid(
                    WinServiceSid,
                    ptr::null_mut(),
                    svc_sid.as_mut_ptr().cast(),
                    &mut svc_sid_size,
                ) != 0
        };
        if ok {
            // SAFETY: `grp_buf` contains a valid `TOKEN_GROUPS` header followed by `GroupCount` elements.
            unsafe {
                let groups_ptr = grp_buf.as_ptr().cast::<TOKEN_GROUPS>();
                let group_count = ptr::addr_of!((*groups_ptr).GroupCount).read() as usize;
                let first_group = ptr::addr_of!((*groups_ptr).Groups)
                    .cast::<windows_sys::Win32::Security::SID_AND_ATTRIBUTES>();
                let slice = std::slice::from_raw_parts(first_group, group_count);
                for g in slice {
                    if EqualSid(g.Sid, svc_sid.as_mut_ptr().cast()) != 0 {
                        return Some("ServiceAccount".to_owned());
                    }
                }
            }
        }
    }

    // Fallback: session 0 indicates a non-interactive Windows service session.
    let mut session_id = 0u32;
    // SAFETY: GetCurrentProcessId and ProcessIdToSessionId write into `session_id`.
    if unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session_id) } != 0
        && session_id == 0
    {
        return Some("Session0Service".to_owned());
    }
    None
}

fn service_account_warning(svc_account: Option<&str>) -> String {
    match svc_account {
        Some(name) => format!(
            "Running as Windows service account ({name}); current-user (HKCU) proxy settings \
             are unavailable. Using WinHTTP default proxy (configure with `netsh winhttp set proxy`)."
        ),
        None => "Current-user (HKCU) proxy settings are unavailable. Using WinHTTP default proxy \
                 (configure with `netsh winhttp set proxy`)."
            .to_owned(),
    }
}

fn make_win_routes_resolution(
    routes: Vec<ProxyRoute>,
    source: ProxySource,
    origin: ProxyOrigin,
    warning_code: ProxyWarningCode,
    warning: Option<String>,
) -> ProxyResolution {
    let all_direct = routes.is_empty() || routes.iter().all(ProxyRoute::is_direct);
    if all_direct {
        return ProxyResolution::direct(ProxySource::OsBypass, true, warning_code, warning);
    }
    ProxyResolution {
        routes,
        source,
        source_label: proxy_source_label(source),
        origin: Some(origin),
        bypass_matched: false,
        sspi_allowed: origin.allows_sspi(),
        warning_code,
        warning,
    }
}

fn resolve_winhttp_service_default(
    norm_scheme: &str,
    host: &str,
    svc_account: Option<&str>,
) -> datazoo_link_core::Result<ProxyResolution> {
    let mut def = WINHTTP_PROXY_INFO::default();
    // SAFETY: `def` is a valid zero-initialized WINHTTP_PROXY_INFO out parameter.
    if unsafe { WinHttpGetDefaultProxyConfiguration(&mut def) } != 0 {
        let _g1 = GlobalFreeGuard(def.lpszProxy);
        let _g2 = GlobalFreeGuard(def.lpszProxyBypass);
        if def.dwAccessType == WINHTTP_ACCESS_TYPE_NAMED_PROXY && !def.lpszProxy.is_null() {
            // SAFETY: WinHTTP populated NUL-terminated UTF-16 strings guarded by GlobalFreeGuard.
            let (proxy_str, bypass_str) = unsafe {
                (
                    wide_ptr_to_string(def.lpszProxy),
                    wide_ptr_to_string(def.lpszProxyBypass),
                )
            };
            if !proxy_str.is_empty() {
                let routes = parse_winhttp_proxy_list(
                    &proxy_str,
                    &bypass_str,
                    norm_scheme,
                    host,
                    ProxyOrigin::Configured,
                )?;
                return Ok(make_win_routes_resolution(
                    routes,
                    ProxySource::OsWindowsServiceDefault,
                    ProxyOrigin::Configured,
                    ProxyWarningCode::WindowsServiceAccountNote,
                    Some(service_account_warning(svc_account)),
                ));
            }
        }
    }
    if svc_account.is_some() {
        return Ok(ProxyResolution::direct(
            ProxySource::DirectFallback,
            false,
            ProxyWarningCode::WindowsServiceAccountNote,
            Some(service_account_warning(svc_account)),
        ));
    }
    Ok(ProxyResolution::direct(
        ProxySource::DirectFallback,
        false,
        ProxyWarningCode::None,
        None,
    ))
}

fn normalize_scheme(scheme: &str) -> &str {
    match scheme {
        "wss" => "https",
        "ws" => "http",
        other => other,
    }
}

pub(crate) fn resolve_windows_system_proxy(
    url: &str,
) -> datazoo_link_core::Result<ProxyResolution> {
    let u = parse_url(url)?;
    if proxy_bypass(&u.host, 0, "") {
        return Ok(ProxyResolution::direct(
            ProxySource::LoopbackBypass,
            true,
            ProxyWarningCode::None,
            None,
        ));
    }
    let norm_scheme = normalize_scheme(&u.scheme);
    let norm_url = format!("{norm_scheme}://{}:{}{}", u.host, u.port, u.target);
    let svc_account = detect_windows_service_account();

    let mut ie = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    // SAFETY: `ie` is zero-initialized and populated by WinHttpGetIEProxyConfigForCurrentUser.
    if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut ie) } == 0 {
        return resolve_winhttp_service_default(norm_scheme, &u.host, svc_account.as_deref());
    }
    let _g_pac = GlobalFreeGuard(ie.lpszAutoConfigUrl);
    let _g_px = GlobalFreeGuard(ie.lpszProxy);
    let _g_bp = GlobalFreeGuard(ie.lpszProxyBypass);

    // SAFETY: WinHTTP populated NUL-terminated UTF-16 strings guarded by GlobalFreeGuard.
    let (proxy_str, bypass_str, pac_str) = unsafe {
        (
            wide_ptr_to_string(ie.lpszProxy),
            wide_ptr_to_string(ie.lpszProxyBypass),
            wide_ptr_to_string(ie.lpszAutoConfigUrl),
        )
    };
    if !proxy_str.is_empty() {
        let routes = parse_winhttp_proxy_list(
            &proxy_str,
            &bypass_str,
            norm_scheme,
            &u.host,
            ProxyOrigin::Configured,
        )?;
        return Ok(make_win_routes_resolution(
            routes,
            ProxySource::OsWindowsManual,
            ProxyOrigin::Configured,
            ProxyWarningCode::None,
            None,
        ));
    }

    let has_pac = !pac_str.is_empty();
    let auto_detect = ie.fAutoDetect != 0;
    if has_pac || auto_detect {
        let agent = to_wide_null("epl-link/0.1");
        // SAFETY: Opening a stateless WinHTTP session handle with NO_PROXY.
        let raw_sess = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
        if !raw_sess.is_null() {
            let sess = WinHttpSessionGuard(raw_sess);
            let mut opts = WINHTTP_AUTOPROXY_OPTIONS::default();
            let (origin, source) = if has_pac {
                opts.dwFlags = WINHTTP_AUTOPROXY_CONFIG_URL;
                opts.lpszAutoConfigUrl = ie.lpszAutoConfigUrl;
                (ProxyOrigin::Pac, ProxySource::OsWindowsPac)
            } else {
                opts.dwFlags = WINHTTP_AUTOPROXY_AUTO_DETECT;
                opts.dwAutoDetectFlags =
                    WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A;
                (ProxyOrigin::Discovered, ProxySource::OsWindowsWpad)
            };
            opts.fAutoLogonIfChallenged = 0;

            let mut info = WINHTTP_PROXY_INFO::default();
            let wurl = to_wide_null(&norm_url);
            // SAFETY: Valid session handle, NUL-terminated URL, valid options & out struct.
            if unsafe { WinHttpGetProxyForUrl(sess.0, wurl.as_ptr(), &mut opts, &mut info) } != 0 {
                let _ip = GlobalFreeGuard(info.lpszProxy);
                let _ib = GlobalFreeGuard(info.lpszProxyBypass);
                if info.dwAccessType == WINHTTP_ACCESS_TYPE_NAMED_PROXY && !info.lpszProxy.is_null()
                {
                    // SAFETY: WinHTTP populated NUL-terminated UTF-16 strings guarded by GlobalFreeGuard.
                    let (info_px, info_bp) = unsafe {
                        (
                            wide_ptr_to_string(info.lpszProxy),
                            wide_ptr_to_string(info.lpszProxyBypass),
                        )
                    };
                    let routes =
                        parse_winhttp_proxy_list(&info_px, &info_bp, norm_scheme, &u.host, origin)?;
                    if origin == ProxyOrigin::Discovered {
                        return Ok(make_win_routes_resolution(
                            routes,
                            source,
                            origin,
                            ProxyWarningCode::WpadCredentialsBlocked,
                            Some(WPAD_WARNING_TEXT.to_owned()),
                        ));
                    }
                    return Ok(make_win_routes_resolution(
                        routes,
                        source,
                        origin,
                        ProxyWarningCode::None,
                        None,
                    ));
                }
                return Ok(ProxyResolution::direct(
                    source,
                    false,
                    ProxyWarningCode::None,
                    None,
                ));
            }
            if has_pac {
                return Ok(ProxyResolution::direct(
                    ProxySource::DirectFallback,
                    false,
                    ProxyWarningCode::PacFallbackDirect,
                    Some(
                        "PAC script evaluation failed; fell back to direct connection.".to_owned(),
                    ),
                ));
            }
        }
    }

    if svc_account.is_some() {
        return resolve_winhttp_service_default(norm_scheme, &u.host, svc_account.as_deref());
    }
    Ok(ProxyResolution::direct(
        ProxySource::DirectFallback,
        false,
        ProxyWarningCode::None,
        None,
    ))
}

struct FreeContextBufGuard {
    ptr: *mut c_void,
    len: usize,
}

impl Drop for FreeContextBufGuard {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: Pointer was allocated by InitializeSecurityContextW with ISC_REQ_ALLOCATE_MEMORY
            // and covers `len` writable bytes. Zeroize token bytes before releasing the buffer.
            unsafe {
                if self.len > 0 {
                    std::slice::from_raw_parts_mut(self.ptr.cast::<u8>(), self.len).zeroize();
                }
                let _ = FreeContextBuffer(self.ptr);
            }
        }
    }
}

struct Win32SspiAuthenticator {
    cred: SecHandle,
    ctx: SecHandle,
    has_cred: bool,
    has_ctx: bool,
    completed: bool,
    scheme: String,
    declined: String,
}

impl Default for Win32SspiAuthenticator {
    fn default() -> Self {
        Self {
            cred: SecHandle {
                dwLower: usize::MAX,
                dwUpper: usize::MAX,
            },
            ctx: SecHandle {
                dwLower: usize::MAX,
                dwUpper: usize::MAX,
            },
            has_cred: false,
            has_ctx: false,
            completed: false,
            scheme: String::new(),
            declined: String::new(),
        }
    }
}

impl Drop for Win32SspiAuthenticator {
    fn drop(&mut self) {
        // SAFETY: Handles are released once if and only if acquired/initialized successfully.
        unsafe {
            if self.has_ctx {
                let _ = DeleteSecurityContext(&self.ctx);
            }
            if self.has_cred {
                let _ = FreeCredentialsHandle(&self.cred);
            }
        }
    }
}

fn split_challenge_scheme(challenge: &str) -> (&str, &str) {
    match challenge.find([' ', '\t']) {
        Some(idx) => (challenge[..idx].trim(), challenge[idx + 1..].trim()),
        None => (challenge.trim(), ""),
    }
}

impl ProxyAuthenticator for Win32SspiAuthenticator {
    fn respond(
        &mut self,
        proxy: &ProxyEndpoint,
        challenges: &[String],
    ) -> Option<Zeroizing<String>> {
        if !proxy.origin.allows_sspi() {
            self.declined =
                "proxy was auto-discovered via WPAD; SSPI credentials refused".to_owned();
            return None;
        }
        if self.completed {
            self.declined = "SSPI handshake already completed and was rejected by proxy".to_owned();
            return None;
        }

        let mut challenge_tok = "";
        if self.scheme.is_empty() {
            for c in challenges {
                let (s, tok) = split_challenge_scheme(c);
                if s.eq_ignore_ascii_case("Negotiate") {
                    self.scheme = "Negotiate".to_owned();
                    challenge_tok = tok;
                    break;
                }
                if s.eq_ignore_ascii_case("NTLM") {
                    self.scheme = "NTLM".to_owned();
                    challenge_tok = tok;
                }
            }
            if self.scheme.is_empty() {
                return None;
            }
        } else {
            let mut matched = false;
            for c in challenges {
                let (s, tok) = split_challenge_scheme(c);
                if s.eq_ignore_ascii_case(&self.scheme) {
                    matched = true;
                    challenge_tok = tok;
                    break;
                }
            }
            if !matched {
                self.declined = "proxy did not continue active SSPI scheme".to_owned();
                return None;
            }
        }

        if !self.has_cred {
            let pkg = to_wide_null(&self.scheme);
            let mut ts = 0i64;
            // SAFETY: Requesting outbound default credentials handle for Negotiate/NTLM package.
            let st = unsafe {
                AcquireCredentialsHandleW(
                    ptr::null(),
                    pkg.as_ptr(),
                    SECPKG_CRED_OUTBOUND,
                    ptr::null(),
                    ptr::null(),
                    None,
                    ptr::null(),
                    &mut self.cred,
                    &mut ts,
                )
            };
            if st != SEC_E_OK {
                self.declined = "AcquireCredentialsHandleW failed".to_owned();
                return None;
            }
            self.has_cred = true;
        }

        let mut decoded_in = Zeroizing::new(Vec::new());
        let mut in_buf = if !challenge_tok.is_empty() {
            let Ok(bytes) = B64.decode(challenge_tok.as_bytes()) else {
                self.declined = "invalid SSPI challenge base64".to_owned();
                return None;
            };
            *decoded_in = bytes;
            Some(SecBuffer {
                cbBuffer: decoded_in.len() as u32,
                BufferType: SECBUFFER_TOKEN,
                pvBuffer: decoded_in.as_mut_ptr().cast(),
            })
        } else {
            None
        };
        let mut in_desc = in_buf.as_mut().map(|buf| SecBufferDesc {
            ulVersion: SECBUFFER_VERSION,
            cBuffers: 1,
            pBuffers: buf,
        });
        let p_in = match in_desc.as_mut() {
            Some(desc) => desc as *const SecBufferDesc,
            None => ptr::null(),
        };

        let mut out_buf = SecBuffer {
            cbBuffer: 0,
            BufferType: SECBUFFER_TOKEN,
            pvBuffer: ptr::null_mut(),
        };
        let mut out_desc = SecBufferDesc {
            ulVersion: SECBUFFER_VERSION,
            cBuffers: 1,
            pBuffers: &mut out_buf,
        };

        let spn_host = proxy
            .host
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(&proxy.host);
        let spn = to_wide_null(&format!("HTTP/{spn_host}"));
        let mut ctx_attr = 0u32;
        let mut ts = 0i64;
        let cur_ctx = if self.has_ctx {
            &self.ctx as *const SecHandle
        } else {
            ptr::null()
        };
        // SAFETY: Valid credential handle, optional prior context, NUL-terminated SPN, and output buffer
        // freed via FreeContextBufGuard.
        let st = unsafe {
            InitializeSecurityContextW(
                &self.cred,
                cur_ctx,
                spn.as_ptr(),
                ISC_REQ_ALLOCATE_MEMORY | ISC_REQ_CONNECTION,
                0,
                SECURITY_NATIVE_DREP,
                p_in,
                0,
                &mut self.ctx,
                &mut out_desc,
                &mut ctx_attr,
                &mut ts,
            )
        };
        let _out_guard = FreeContextBufGuard {
            ptr: out_buf.pvBuffer,
            len: out_buf.cbBuffer as usize,
        };
        if st == SEC_E_OK || st == SEC_I_CONTINUE_NEEDED {
            self.has_ctx = true;
            if st == SEC_E_OK {
                self.completed = true;
            }
            if out_buf.pvBuffer.is_null() || out_buf.cbBuffer == 0 {
                return None;
            }
            // SAFETY: InitializeSecurityContextW wrote `cbBuffer` bytes into `pvBuffer`.
            let token_bytes = unsafe {
                std::slice::from_raw_parts(out_buf.pvBuffer.cast::<u8>(), out_buf.cbBuffer as usize)
            };
            let b64 = Zeroizing::new(B64.encode(token_bytes));
            return Some(Zeroizing::new(format!("{} {}", self.scheme, *b64)));
        }
        self.declined = format!("InitializeSecurityContextW failed (0x{:08x})", st as u32);
        None
    }

    fn scheme(&self) -> &str {
        &self.scheme
    }

    fn declined_reason(&self) -> &str {
        &self.declined
    }
}

pub(crate) fn make_win32_sspi_proxy_auth() -> Box<dyn ProxyAuthenticator> {
    make_origin_guarded_sspi_auth(
        Box::new(Win32SspiAuthenticator::default()),
        "Negotiate/NTLM",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn w1_winhttp_system_proxy_smoke_and_list_parsing() {
        let res = resolve_windows_system_proxy("https://gw.example.test/mcp")
            .expect("resolve_windows_system_proxy should not panic or fail on clean runner");
        assert!(!res.routes.is_empty());
        assert!(!res.source_label.is_empty());

        let routes = parse_winhttp_proxy_list(
            "ftp=ftp://ftp.corp:21 http=p1.corp:8080 https=p2.corp:8443",
            "<local>",
            "https",
            "gw.example.test",
            ProxyOrigin::Configured,
        )
        .unwrap();
        assert_eq!(
            routes,
            vec![ProxyRoute::Via(ProxyEndpoint {
                host: "p2.corp".to_owned(),
                port: 8443,
                origin: ProxyOrigin::Configured,
            })]
        );
    }

    #[test]
    fn w2_winhttp_pac_local_server_evaluation() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_srv = stop.clone();
        let pac_body = concat!(
            "function FindProxyForURL(url, host) {\n",
            "  if (host === \"pac-proxied.example.test\") return \"PROXY 127.0.0.1:3128\";\n",
            "  return \"DIRECT\";\n",
            "}\n"
        );
        let srv = std::thread::spawn(move || {
            while !stop_srv.load(std::sync::atomic::Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let _ = s.set_write_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 1024];
                        let _ = s.read(&mut buf);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ns-proxy-autoconfig\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            pac_body.len(),
                            pac_body
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let pac_url = to_wide_null(&format!("http://127.0.0.1:{port}/wpad.pac"));
        let agent = to_wide_null("epl-link-test/0.1");
        let raw_sess = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
        assert!(!raw_sess.is_null());
        let sess = WinHttpSessionGuard(raw_sess);
        let mut opts = WINHTTP_AUTOPROXY_OPTIONS {
            dwFlags: WINHTTP_AUTOPROXY_CONFIG_URL,
            lpszAutoConfigUrl: pac_url.as_ptr(),
            fAutoLogonIfChallenged: 0,
            ..Default::default()
        };

        let target1 = to_wide_null("https://pac-proxied.example.test/mcp");
        let mut info1 = WINHTTP_PROXY_INFO::default();
        let ok1 = unsafe { WinHttpGetProxyForUrl(sess.0, target1.as_ptr(), &mut opts, &mut info1) };
        assert_ne!(
            ok1, 0,
            "WinHttpGetProxyForUrl failed for proxied PAC target"
        );
        let _g1 = GlobalFreeGuard(info1.lpszProxy);
        let _g2 = GlobalFreeGuard(info1.lpszProxyBypass);
        assert_eq!(info1.dwAccessType, WINHTTP_ACCESS_TYPE_NAMED_PROXY);
        let routes1 = parse_winhttp_proxy_list(
            unsafe { &wide_ptr_to_string(info1.lpszProxy) },
            unsafe { &wide_ptr_to_string(info1.lpszProxyBypass) },
            "https",
            "pac-proxied.example.test",
            ProxyOrigin::Pac,
        )
        .unwrap();
        assert_eq!(
            routes1,
            vec![ProxyRoute::Via(ProxyEndpoint {
                host: "127.0.0.1".to_owned(),
                port: 3128,
                origin: ProxyOrigin::Pac,
            })]
        );

        let target2 = to_wide_null("https://direct.example.test/mcp");
        let mut info2 = WINHTTP_PROXY_INFO::default();
        let ok2 = unsafe { WinHttpGetProxyForUrl(sess.0, target2.as_ptr(), &mut opts, &mut info2) };
        assert_ne!(ok2, 0, "WinHttpGetProxyForUrl failed for direct PAC target");
        let _g3 = GlobalFreeGuard(info2.lpszProxy);
        let _g4 = GlobalFreeGuard(info2.lpszProxyBypass);
        assert_eq!(info2.dwAccessType, WINHTTP_ACCESS_TYPE_NO_PROXY);

        stop.store(true, std::sync::atomic::Ordering::Release);
        let _ = srv.join();
    }

    #[test]
    fn w3_winhttp_service_default_smoke() {
        let res = resolve_winhttp_service_default("https", "gw.example.test", Some("LocalSystem"))
            .expect("service fallback must succeed");
        assert_eq!(
            res.warning_code,
            ProxyWarningCode::WindowsServiceAccountNote
        );
        assert!(res.warning.as_deref().unwrap_or("").contains("LocalSystem"));
    }

    #[test]
    fn w4_sspi_ntlm_type1_type2_type3_and_wpad_guard() {
        // Negative check: Discovered (WPAD) MUST be refused before acquiring credentials.
        let mut auth_wpad = make_win32_sspi_proxy_auth();
        let wpad_ep = ProxyEndpoint {
            host: "wpad.local".to_owned(),
            port: 3128,
            origin: ProxyOrigin::Discovered,
        };
        assert!(auth_wpad.respond(&wpad_ep, &["NTLM".to_owned()]).is_none());
        assert!(auth_wpad.wpad_denied());

        // Real SSPI NTLM Type-1 -> synthetic Type-2 -> Type-3.
        let mut auth = make_win32_sspi_proxy_auth();
        let ep = ProxyEndpoint {
            host: "proxy.example.test".to_owned(),
            port: 3128,
            origin: ProxyOrigin::Configured,
        };
        let t1_hdr = auth
            .respond(&ep, &["NTLM".to_owned()])
            .expect("SSPI should emit NTLM Type-1 token");
        let t1_b64 = t1_hdr
            .strip_prefix("NTLM ")
            .expect("Type-1 header must start with 'NTLM '");
        let t1 = B64.decode(t1_b64.as_bytes()).expect("valid Type-1 base64");
        assert!(
            t1.starts_with(b"NTLMSSP\0\x01\x00\x00\x00"),
            "expected NTLM Type-1 message"
        );

        // Construct a valid MS-NLMP Type-2 CHALLENGE_MESSAGE with TargetName + TargetInfo AV_PAIRs
        // (required by Windows NTLMv2 / default LMCompatibilityLevel >= 3).
        let target_name: Vec<u8> = "TEST".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let nb_computer: Vec<u8> = "HOST".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut target_info = Vec::new();
        // MsvAvNbDomainName (2)
        target_info.extend_from_slice(&2u16.to_le_bytes());
        target_info.extend_from_slice(&(target_name.len() as u16).to_le_bytes());
        target_info.extend_from_slice(&target_name);
        // MsvAvNbComputerName (1)
        target_info.extend_from_slice(&1u16.to_le_bytes());
        target_info.extend_from_slice(&(nb_computer.len() as u16).to_le_bytes());
        target_info.extend_from_slice(&nb_computer);
        // MsvAvEOL (0)
        target_info.extend_from_slice(&0u16.to_le_bytes());
        target_info.extend_from_slice(&0u16.to_le_bytes());

        let header_len = 56u32;
        let target_info_offset = header_len + target_name.len() as u32;
        let mut type2 =
            Vec::with_capacity(header_len as usize + target_name.len() + target_info.len());
        type2.extend_from_slice(b"NTLMSSP\0");
        type2.extend_from_slice(&2u32.to_le_bytes()); // MessageType = CHALLENGE (2)
                                                      // TargetNameFields (len, max_len, offset)
        type2.extend_from_slice(&(target_name.len() as u16).to_le_bytes());
        type2.extend_from_slice(&(target_name.len() as u16).to_le_bytes());
        type2.extend_from_slice(&header_len.to_le_bytes());
        // NegotiateFlags: UNICODE | REQUEST_TARGET | NTLM | ALWAYS_SIGN | TARGET_TYPE_SERVER | ESS | TARGET_INFO | VERSION
        let flags: u32 = 0x028A_8205;
        type2.extend_from_slice(&flags.to_le_bytes());
        // ServerChallenge (8 bytes) + Reserved (8 bytes)
        type2.extend_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
        type2.extend_from_slice(&[0u8; 8]);
        // TargetInfoFields (len, max_len, offset)
        type2.extend_from_slice(&(target_info.len() as u16).to_le_bytes());
        type2.extend_from_slice(&(target_info.len() as u16).to_le_bytes());
        type2.extend_from_slice(&target_info_offset.to_le_bytes());
        // Version (Windows 10.0, NTLMSSP_REVISION_W2K3 = 15)
        type2.extend_from_slice(&[10, 0, 0, 0, 0, 0, 0, 15]);
        // Payload
        type2.extend_from_slice(&target_name);
        type2.extend_from_slice(&target_info);

        let t2_challenge = format!("NTLM {}", B64.encode(&type2));
        let t3_hdr = auth.respond(&ep, &[t2_challenge]).unwrap_or_else(|| {
            panic!(
                "SSPI should emit NTLM Type-3 token: {}",
                auth.declined_reason()
            )
        });
        let t3_b64 = t3_hdr
            .strip_prefix("NTLM ")
            .expect("Type-3 header must start with 'NTLM '");
        let t3 = B64.decode(t3_b64.as_bytes()).expect("valid Type-3 base64");
        assert!(
            t3.starts_with(b"NTLMSSP\0\x03\x00\x00\x00"),
            "expected NTLM Type-3 message"
        );
    }
}
