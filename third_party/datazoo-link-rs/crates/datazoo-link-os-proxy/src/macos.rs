#![allow(unsafe_code)]

use std::ffi::{c_char, c_void, CStr};
use std::ptr;
use std::time::{Duration, Instant};

use core_foundation_sys::array::{
    CFArrayGetCount, CFArrayGetTypeID, CFArrayGetValueAtIndex, CFArrayRef,
};
use core_foundation_sys::base::{kCFAllocatorDefault, CFEqual, CFGetTypeID, CFRelease, CFTypeRef};
use core_foundation_sys::dictionary::{
    CFDictionaryGetTypeID, CFDictionaryGetValue, CFDictionaryRef,
};
use core_foundation_sys::error::CFErrorRef;
use core_foundation_sys::number::{kCFNumberSInt64Type, CFNumberGetTypeID, CFNumberGetValue};
use core_foundation_sys::runloop::{
    CFRunLoopAddSource, CFRunLoopGetCurrent, CFRunLoopRemoveSource, CFRunLoopRunInMode,
    CFRunLoopSourceInvalidate, CFRunLoopSourceRef,
};
use core_foundation_sys::string::{
    kCFStringEncodingUTF8, CFStringCreateWithBytes, CFStringCreateWithCStringNoCopy,
    CFStringGetCString, CFStringGetLength, CFStringGetMaximumSizeForEncoding, CFStringGetTypeID,
    CFStringRef,
};
use core_foundation_sys::url::{CFURLCreateWithString, CFURLRef};
use datazoo_link_core::{parse_url, ErrorCode, LinkError, Result};
use system_configuration_sys::dynamic_store_copy_specific::SCDynamicStoreCopyProxies;
use system_configuration_sys::schema_definitions::{
    kSCPropNetProxiesExceptionsList, kSCPropNetProxiesExcludeSimpleHostnames,
    kSCPropNetProxiesHTTPSEnable, kSCPropNetProxiesHTTPSPort, kSCPropNetProxiesHTTPSProxy,
    kSCPropNetProxiesProxyAutoConfigEnable, kSCPropNetProxiesProxyAutoConfigURLString,
    kSCPropNetProxiesProxyAutoDiscoveryEnable, kSCPropNetProxiesSOCKSEnable,
};

use crate::{
    normalize_macos_exception, proxy_bypass, proxy_source_label, ProxyEndpoint, ProxyOrigin,
    ProxyResolution, ProxyRoute, ProxySource, ProxyWarningCode,
};

#[repr(C)]
struct CFStreamClientContext {
    version: isize,
    info: *mut c_void,
    retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<extern "C" fn(*const c_void)>,
    copy_description: Option<extern "C" fn(*const c_void) -> CFStringRef>,
}

type CFProxyAutoConfigurationResultCallback =
    extern "C" fn(client: *mut c_void, proxy_list: CFArrayRef, error: CFErrorRef);

#[link(name = "CFNetwork", kind = "framework")]
extern "C" {
    static kCFProxyTypeKey: CFStringRef;
    static kCFProxyTypeNone: CFStringRef;
    static kCFProxyTypeHTTP: CFStringRef;
    static kCFProxyTypeHTTPS: CFStringRef;
    static kCFProxyTypeSOCKS: CFStringRef;
    static kCFProxyHostNameKey: CFStringRef;
    static kCFProxyPortNumberKey: CFStringRef;

    fn CFNetworkExecuteProxyAutoConfigurationURL(
        proxy_auto_config_url: CFURLRef,
        target_url: CFURLRef,
        cb: CFProxyAutoConfigurationResultCallback,
        client_context: *mut CFStreamClientContext,
    ) -> CFRunLoopSourceRef;
}

struct CfGuard(CFTypeRef);

impl Drop for CfGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Owns a +1 CoreFoundation reference obtained from a Create/Copy API.
            unsafe {
                CFRelease(self.0);
            }
        }
    }
}

struct RunLoopSourceGuard {
    src: CFRunLoopSourceRef,
    mode: CFStringRef,
}

impl Drop for RunLoopSourceGuard {
    fn drop(&mut self) {
        if !self.src.is_null() {
            // SAFETY: Source was added to the current run loop and holds a +1 reference.
            unsafe {
                CFRunLoopSourceInvalidate(self.src);
                CFRunLoopRemoveSource(CFRunLoopGetCurrent(), self.src, self.mode);
                CFRelease(self.src.cast());
            }
        }
    }
}

fn cfstring_to_rust(s: CFStringRef) -> String {
    if s.is_null() {
        return String::new();
    }
    // SAFETY: Valid CFStringRef checked non-null.
    unsafe {
        let len = CFStringGetLength(s);
        let max_size = CFStringGetMaximumSizeForEncoding(len, kCFStringEncodingUTF8) + 1;
        if max_size <= 0 {
            return String::new();
        }
        let mut buf = vec![0u8; max_size as usize];
        if CFStringGetCString(
            s,
            buf.as_mut_ptr().cast::<c_char>(),
            max_size,
            kCFStringEncodingUTF8,
        ) == 0
        {
            return String::new();
        }
        CStr::from_ptr(buf.as_ptr().cast::<c_char>())
            .to_string_lossy()
            .into_owned()
    }
}

fn cfdict_int(dict: CFDictionaryRef, key: CFStringRef) -> Option<i64> {
    if dict.is_null() || key.is_null() {
        return None;
    }
    // SAFETY: Valid CFDictionaryRef and CFStringRef key.
    unsafe {
        let val = CFDictionaryGetValue(dict, key.cast());
        if val.is_null() || CFGetTypeID(val) != CFNumberGetTypeID() {
            return None;
        }
        let mut out = 0i64;
        if CFNumberGetValue(
            val.cast::<_>(),
            kCFNumberSInt64Type,
            (&mut out as *mut i64).cast(),
        ) {
            Some(out)
        } else {
            None
        }
    }
}

fn cfdict_string(dict: CFDictionaryRef, key: CFStringRef) -> String {
    if dict.is_null() || key.is_null() {
        return String::new();
    }
    // SAFETY: Valid CFDictionaryRef and CFStringRef key.
    unsafe {
        let val = CFDictionaryGetValue(dict, key.cast());
        if val.is_null() || CFGetTypeID(val) != CFStringGetTypeID() {
            return String::new();
        }
        cfstring_to_rust(val.cast())
    }
}

struct PacCallbackState {
    done: bool,
    routes: Vec<ProxyRoute>,
    saw_socks_only: bool,
    failed: bool,
}

extern "C" fn pac_result_callback(client: *mut c_void, proxy_list: CFArrayRef, error: CFErrorRef) {
    // SAFETY: `client` points to the stack-pinned `PacCallbackState` for the duration of the run loop.
    let state = unsafe { &mut *client.cast::<PacCallbackState>() };
    state.done = true;
    if !error.is_null() || proxy_list.is_null() {
        state.failed = true;
        return;
    }
    // SAFETY: `proxy_list` is a valid CFArrayRef for the callback duration.
    let count = unsafe { CFArrayGetCount(proxy_list) };
    let mut saw_socks = false;
    for i in 0..count {
        // SAFETY: Index `i` is in `0..count`.
        unsafe {
            let item = CFArrayGetValueAtIndex(proxy_list, i);
            if item.is_null() || CFGetTypeID(item) != CFDictionaryGetTypeID() {
                continue;
            }
            let dict: CFDictionaryRef = item.cast();
            let type_val = CFDictionaryGetValue(dict, kCFProxyTypeKey.cast());
            if type_val.is_null() || CFGetTypeID(type_val) != CFStringGetTypeID() {
                continue;
            }
            if CFEqual(type_val, kCFProxyTypeNone.cast()) != 0 {
                state.routes.push(ProxyRoute::Direct);
            } else if CFEqual(type_val, kCFProxyTypeHTTP.cast()) != 0
                || CFEqual(type_val, kCFProxyTypeHTTPS.cast()) != 0
            {
                let host = cfdict_string(dict, kCFProxyHostNameKey);
                if let Some(port) = cfdict_int(dict, kCFProxyPortNumberKey) {
                    if !host.is_empty() && (1..=65535).contains(&port) {
                        state.routes.push(ProxyRoute::Via(ProxyEndpoint {
                            host,
                            port: port as u16,
                            origin: ProxyOrigin::Pac,
                        }));
                    }
                }
            } else if CFEqual(type_val, kCFProxyTypeSOCKS.cast()) != 0 {
                saw_socks = true;
            }
        }
    }
    if state.routes.is_empty() && saw_socks {
        state.saw_socks_only = true;
    }
}

fn evaluate_macos_pac(
    target_url: &str,
    pac_url_str: &str,
    source: ProxySource,
    origin: ProxyOrigin,
) -> Result<ProxyResolution> {
    // SAFETY: Creating CFStringRef and CFURLRef from UTF-8 slices; freed by CfGuard.
    let (target_url_ref, pac_url_ref, _t_guard, _p_guard) = unsafe {
        let t_str = CFStringCreateWithBytes(
            kCFAllocatorDefault,
            target_url.as_ptr(),
            target_url.len() as isize,
            kCFStringEncodingUTF8,
            0,
        );
        let t_str_g = CfGuard(t_str.cast());
        let p_str = CFStringCreateWithBytes(
            kCFAllocatorDefault,
            pac_url_str.as_ptr(),
            pac_url_str.len() as isize,
            kCFStringEncodingUTF8,
            0,
        );
        let p_str_g = CfGuard(p_str.cast());
        if t_str.is_null() || p_str.is_null() {
            return Ok(ProxyResolution::direct(
                ProxySource::DirectFallback,
                false,
                ProxyWarningCode::PacFallbackDirect,
                Some("Failed to parse PAC URL; fell back to direct connection.".to_owned()),
            ));
        }
        let t_url = CFURLCreateWithString(kCFAllocatorDefault, t_str, ptr::null());
        let t_url_g = CfGuard(t_url.cast());
        let p_url = CFURLCreateWithString(kCFAllocatorDefault, p_str, ptr::null());
        let p_url_g = CfGuard(p_url.cast());
        drop(t_str_g);
        drop(p_str_g);
        if t_url.is_null() || p_url.is_null() {
            return Ok(ProxyResolution::direct(
                ProxySource::DirectFallback,
                false,
                ProxyWarningCode::PacFallbackDirect,
                Some("Invalid PAC URL; fell back to direct connection.".to_owned()),
            ));
        }
        (t_url, p_url, t_url_g, p_url_g)
    };

    let mut state = PacCallbackState {
        done: false,
        routes: Vec::new(),
        saw_socks_only: false,
        failed: false,
    };
    let mut ctx = CFStreamClientContext {
        version: 0,
        info: (&mut state as *mut PacCallbackState).cast(),
        retain: None,
        release: None,
        copy_description: None,
    };

    // SAFETY: Valid CFURLs, callback, and stack-pinned context outliving the RunLoopSourceGuard.
    let raw_src = unsafe {
        CFNetworkExecuteProxyAutoConfigurationURL(
            pac_url_ref,
            target_url_ref,
            pac_result_callback,
            &mut ctx,
        )
    };
    if raw_src.is_null() {
        return Ok(ProxyResolution::direct(
            ProxySource::DirectFallback,
            false,
            ProxyWarningCode::PacFallbackDirect,
            Some("Could not evaluate PAC script; fell back to direct connection.".to_owned()),
        ));
    }

    const MODE_CSTR: &[u8] = b"datazoo.link.pac\0";
    // SAFETY: Static NUL-terminated ASCII mode name.
    let mode_cf = unsafe {
        CFStringCreateWithCStringNoCopy(
            kCFAllocatorDefault,
            MODE_CSTR.as_ptr().cast(),
            kCFStringEncodingUTF8,
            core_foundation_sys::base::kCFAllocatorNull,
        )
    };
    let _mode_guard = CfGuard(mode_cf.cast());
    let run_guard = RunLoopSourceGuard {
        src: raw_src,
        mode: mode_cf,
    };

    // SAFETY: Adds source to current run loop and pumps boundedly up to 5 seconds.
    unsafe {
        CFRunLoopAddSource(CFRunLoopGetCurrent(), run_guard.src, run_guard.mode);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !state.done && Instant::now() < deadline {
            CFRunLoopRunInMode(run_guard.mode, 0.1, 1);
        }
    }
    drop(run_guard);

    if !state.done || state.failed {
        if origin == ProxyOrigin::Discovered {
            return Ok(ProxyResolution::direct(
                ProxySource::OsMacosWpad,
                false,
                ProxyWarningCode::WpadCredentialsBlocked,
                Some(
                    "macOS WPAD auto-discovery is enabled, but automatic discovery failed or \
                     timed out. Ask your IT admin for the proxy address and enter it under \
                     Settings -> Network -> Manual, or configure a PAC URL."
                        .to_owned(),
                ),
            ));
        }
        return Ok(ProxyResolution::direct(
            ProxySource::DirectFallback,
            false,
            ProxyWarningCode::PacFallbackDirect,
            Some("PAC evaluation timed out or failed; fell back to direct connection.".to_owned()),
        ));
    }
    if state.saw_socks_only {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "SOCKS proxies are not supported yet; use an HTTP proxy (http://host:port) or Direct",
        ));
    }
    if state.routes.is_empty() {
        return Ok(ProxyResolution::direct(
            ProxySource::DirectFallback,
            false,
            ProxyWarningCode::None,
            None,
        ));
    }
    if state.routes.iter().all(ProxyRoute::is_direct) {
        return Ok(ProxyResolution::direct(
            source,
            false,
            ProxyWarningCode::None,
            None,
        ));
    }
    for r in &mut state.routes {
        if let ProxyRoute::Via(ep) = r {
            ep.origin = origin;
        }
    }
    let (warning_code, warning) = if origin == ProxyOrigin::Discovered {
        (
            ProxyWarningCode::WpadCredentialsBlocked,
            Some(
                "Your network auto-detected a proxy (WPAD) that asked to sign in. For your \
                 security, automatic sign-in is blocked for auto-detected proxies. Ask your IT \
                 admin for the proxy address and enter it under Settings -> Network -> Manual, \
                 or configure an administrator PAC URL."
                    .to_owned(),
            ),
        )
    } else {
        (ProxyWarningCode::None, None)
    };
    Ok(ProxyResolution {
        routes: state.routes,
        source,
        source_label: proxy_source_label(source),
        origin: Some(origin),
        bypass_matched: false,
        sspi_allowed: false, // macOS never uses Windows SSPI
        warning_code,
        warning,
    })
}

pub(crate) fn resolve_macos_system_proxy(url: &str) -> Result<ProxyResolution> {
    let u = parse_url(url)?;
    let port = u.port_u16().unwrap_or(443);
    if proxy_bypass(&u.host, port, "") {
        return Ok(ProxyResolution::direct(
            ProxySource::LoopbackBypass,
            true,
            ProxyWarningCode::None,
            None,
        ));
    }

    // SAFETY: SCDynamicStoreCopyProxies returns a +1 CFDictionaryRef or NULL.
    let settings = unsafe { SCDynamicStoreCopyProxies(ptr::null()) };
    if settings.is_null() {
        return Ok(ProxyResolution::direct(
            ProxySource::DirectFallback,
            false,
            ProxyWarningCode::None,
            None,
        ));
    }
    let _settings_guard = CfGuard(settings.cast());

    // SAFETY: Constants are valid CFStringRef keys provided by SystemConfiguration framework.
    unsafe {
        if cfdict_int(settings, kSCPropNetProxiesExcludeSimpleHostnames) == Some(1)
            && !u.host.contains('.')
            && !u.host.contains(':')
        {
            return Ok(ProxyResolution::direct(
                ProxySource::OsBypass,
                true,
                ProxyWarningCode::None,
                None,
            ));
        }

        let exc_val = CFDictionaryGetValue(settings, kSCPropNetProxiesExceptionsList.cast());
        if !exc_val.is_null() && CFGetTypeID(exc_val) == CFArrayGetTypeID() {
            let arr: CFArrayRef = exc_val.cast();
            let count = CFArrayGetCount(arr);
            for i in 0..count {
                let item = CFArrayGetValueAtIndex(arr, i);
                if item.is_null() || CFGetTypeID(item) != CFStringGetTypeID() {
                    continue;
                }
                let entry = normalize_macos_exception(&cfstring_to_rust(item.cast()));
                if !entry.is_empty() && proxy_bypass(&u.host, port, &entry) {
                    return Ok(ProxyResolution::direct(
                        ProxySource::OsBypass,
                        true,
                        ProxyWarningCode::None,
                        None,
                    ));
                }
            }
        }

        if cfdict_int(settings, kSCPropNetProxiesHTTPSEnable) == Some(1) {
            let host = cfdict_string(settings, kSCPropNetProxiesHTTPSProxy);
            if let Some(p) = cfdict_int(settings, kSCPropNetProxiesHTTPSPort) {
                if !host.is_empty() && (1..=65535).contains(&p) {
                    return Ok(ProxyResolution {
                        routes: vec![ProxyRoute::Via(ProxyEndpoint {
                            host,
                            port: p as u16,
                            origin: ProxyOrigin::Configured,
                        })],
                        source: ProxySource::OsMacosManual,
                        source_label: proxy_source_label(ProxySource::OsMacosManual),
                        origin: Some(ProxyOrigin::Configured),
                        bypass_matched: false,
                        sspi_allowed: false,
                        warning_code: ProxyWarningCode::None,
                        warning: None,
                    });
                }
            }
        }

        if cfdict_int(settings, kSCPropNetProxiesProxyAutoConfigEnable) == Some(1) {
            let pac_url = cfdict_string(settings, kSCPropNetProxiesProxyAutoConfigURLString);
            if !pac_url.is_empty() {
                return evaluate_macos_pac(
                    url,
                    &pac_url,
                    ProxySource::OsMacosPac,
                    ProxyOrigin::Pac,
                );
            }
        }

        if cfdict_int(settings, kSCPropNetProxiesProxyAutoDiscoveryEnable) == Some(1) {
            return evaluate_macos_pac(
                url,
                "http://wpad/wpad.dat",
                ProxySource::OsMacosWpad,
                ProxyOrigin::Discovered,
            );
        }

        if cfdict_int(settings, kSCPropNetProxiesSOCKSEnable) == Some(1) {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "SOCKS proxies are not supported yet; use an HTTP proxy (http://host:port) or Direct",
            ));
        }
    }

    Ok(ProxyResolution::direct(
        ProxySource::DirectFallback,
        false,
        ProxyWarningCode::None,
        None,
    ))
}
