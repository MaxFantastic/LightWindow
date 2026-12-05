use plugin_host::RpcError;
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs},
};
use url::Url;
use windows::{
    core::PCWSTR,
    Win32::Networking::WinHttp::{
        WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE,
        WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_CONTENT_TYPE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    },
};

pub struct HttpResponse {
    pub status: u16,
    pub content_type: String,
    pub body: String,
}

pub struct FetchSpec {
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

struct WinHttpHandle(*mut c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ipv4(v4);
            }
            is_public_ipv6(v6)
        }
    }
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    if ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        || o[0] == 0
    {
        return false;
    }
    true
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    let seg = ip.segments();
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg[0] & 0xfe00) == 0xfc00
        || (seg[0] & 0xffc0) == 0xfe80
        || (seg[0] == 0x2001 && seg[1] == 0x0db8))
}

fn verify_public_host(host: &str, port: u16) -> Result<(), String> {
    if host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.parse::<IpAddr>().is_ok()
    {
        return Err("禁止请求本地或 IP 直连地址".into());
    }
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("域名解析失败：{e}"))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|addr| !is_public_ip(addr.ip())) {
        return Err("目标地址解析到非公网 IP，已拒绝连接".into());
    }
    Ok(())
}

pub fn https_request(
    url: &str,
    method: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    max_bytes: usize,
    timeout_ms: i32,
    allow_redirects: bool,
) -> Result<HttpResponse, String> {
    let parsed = Url::parse(url).map_err(|_| "无效的 HTTPS URL".to_string())?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("仅支持不含凭据的 HTTPS 请求".into());
    }
    let host = parsed.host_str().ok_or("缺少目标主机名")?;
    let port = parsed.port_or_known_default().unwrap_or(443);
    verify_public_host(host, port)?;

    let mut path = parsed.path().to_owned();
    if path.is_empty() {
        path.push('/');
    }
    if let Some(query) = parsed.query() {
        path.push('?');
        path.push_str(query);
    }

    let agent = wide(&format!("LightWindow/{}", env!("CARGO_PKG_VERSION")));
    let session = WinHttpHandle(unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err("无法初始化 WinHTTP 会话".into());
    }
    unsafe {
        WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms, timeout_ms, timeout_ms)
            .map_err(|e| format!("设置请求超时失败：{e}"))?;
    }
    let w_host = wide(host);
    let connect =
        WinHttpHandle(unsafe { WinHttpConnect(session.0, PCWSTR(w_host.as_ptr()), port, 0) });
    if connect.0.is_null() {
        return Err("连接目标服务器失败".into());
    }
    let w_method = wide(method);
    let w_path = wide(&path);
    let request = WinHttpHandle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            PCWSTR(w_method.as_ptr()),
            PCWSTR(w_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return Err("创建 HTTPS 请求失败".into());
    }
    let policy = if allow_redirects {
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
    } else {
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER
    };
    unsafe {
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy.to_ne_bytes()),
        )
        .map_err(|e| format!("配置重定向策略失败：{e}"))?;
    }
    for (k, v) in headers {
        let line: Vec<u16> = format!("{k}: {v}\r\n").encode_utf16().collect();
        unsafe {
            WinHttpAddRequestHeaders(
                request.0,
                &line,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            )
            .map_err(|e| format!("添加请求头失败：{e}"))?;
        }
    }

    let body_len = body.map(|b| b.len() as u32).unwrap_or(0);
    let body_ptr = body.map(|b| b.as_ptr().cast::<c_void>());
    unsafe {
        WinHttpSendRequest(request.0, None, body_ptr, body_len, body_len, 0)
            .map_err(|e| format!("发送请求失败：{e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| format!("接收响应失败：{e}"))?;
    }

    let mut status_code: u32 = 0;
    let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("读取状态码失败：{e}"))?;
    }

    let mut ct_buf = vec![0u16; 256];
    let mut ct_bytes = (ct_buf.len() * 2) as u32;
    let content_type = unsafe {
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_TYPE,
            PCWSTR::null(),
            Some(ct_buf.as_mut_ptr().cast()),
            &mut ct_bytes,
            std::ptr::null_mut(),
        )
        .is_ok()
        {
            String::from_utf16_lossy(&ct_buf[..(ct_bytes as usize / 2)])
        } else {
            String::new()
        }
    };

    let mut data = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )
            .map_err(|e| format!("读取响应体失败：{e}"))?;
        }
        if read == 0 {
            break;
        }
        if data.len() + read as usize > max_bytes {
            return Err(format!("响应体超过 {} KiB 上限", max_bytes / 1024));
        }
        data.extend_from_slice(&chunk[..read as usize]);
    }

    let body = String::from_utf8(data).map_err(|_| "响应体不是有效的 UTF-8 文本".to_string())?;
    Ok(HttpResponse {
        status: status_code.min(u16::MAX as u32) as u16,
        content_type,
        body,
    })
}

pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn has_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

pub fn check_github_updates(current: &str) -> Result<Value, String> {
    let headers = vec![
        ("Accept".into(), "application/vnd.github+json".into()),
        ("X-GitHub-Api-Version".into(), "2022-11-28".into()),
    ];
    let resp = https_request(
        "https://api.github.com/repos/MaxFantastic/LightWindow/releases/latest",
        "GET",
        &headers,
        None,
        256 * 1024,
        12_000,
        true,
    )?;
    if resp.status == 404 {
        return Ok(json!({
            "currentVersion": current,
            "latestVersion": current,
            "hasUpdate": false,
            "releaseName": "",
            "url": "https://github.com/MaxFantastic/LightWindow/releases",
        }));
    }
    if !(200..300).contains(&resp.status) {
        return Err(format!("GitHub 返回状态码 {}", resp.status));
    }
    let data: Value =
        serde_json::from_str(&resp.body).map_err(|e| format!("解析发布信息失败：{e}"))?;
    let tag = data["tag_name"].as_str().unwrap_or(current);
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    let url = data["html_url"]
        .as_str()
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or("https://github.com/MaxFantastic/LightWindow/releases");
    let release_name = data["name"].as_str().unwrap_or(tag);
    Ok(json!({
        "currentVersion": current,
        "latestVersion": latest,
        "hasUpdate": has_newer_version(current, tag),
        "releaseName": release_name,
        "url": url,
    }))
}

pub fn validate_plugin_fetch(
    allowed_hosts: &[String],
    params: &Value,
) -> Result<FetchSpec, RpcError> {
    let url = params["url"]
        .as_str()
        .ok_or_else(|| RpcError::new("E_SCHEMA", "缺少 url"))?;
    let parsed = Url::parse(url).map_err(|_| RpcError::new("E_SCHEMA", "url 格式无效"))?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(RpcError::new(
            "E_SCHEMA",
            "net.fetch 仅支持不含凭据的 HTTPS URL",
        ));
    }
    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .ok_or_else(|| RpcError::new("E_SCHEMA", "url 缺少主机名"))?;
    if !allowed_hosts.iter().any(|allowed| allowed == &host) {
        return Err(RpcError::new(
            "E_PERMISSION_DENIED",
            format!("目标域名 {host} 不在插件 allowedHosts 白名单中"),
        ));
    }
    let method = params
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_ascii_uppercase();
    if !matches!(method.as_str(), "GET" | "POST") {
        return Err(RpcError::new("E_SCHEMA", "method 仅支持 GET 或 POST"));
    }
    let mut headers = Vec::new();
    if let Some(obj) = params.get("headers") {
        let map = obj
            .as_object()
            .ok_or_else(|| RpcError::new("E_SCHEMA", "headers 必须为对象"))?;
        if map.len() > 16 {
            return Err(RpcError::new("E_QUOTA", "请求头数量超过 16 个上限"));
        }
        for (k, v) in map {
            let val = v
                .as_str()
                .ok_or_else(|| RpcError::new("E_SCHEMA", "请求头值必须为字符串"))?;
            if k.is_empty()
                || k.len() > 64
                || val.len() > 1024
                || k.bytes().any(|b| !b.is_ascii_graphic() || b == b':')
                || val.chars().any(char::is_control)
            {
                return Err(RpcError::new("E_SCHEMA", "请求头名称或内容包含非法字符"));
            }
            if matches!(
                k.to_ascii_lowercase().as_str(),
                "host" | "content-length" | "transfer-encoding" | "connection"
            ) {
                return Err(RpcError::new(
                    "E_PERMISSION_DENIED",
                    "禁止覆盖受保护的请求头",
                ));
            }
            headers.push((k.clone(), val.to_owned()));
        }
    }
    let body = if let Some(b) = params.get("body") {
        if method == "GET" && !b.is_null() {
            return Err(RpcError::new("E_SCHEMA", "GET 请求不支持 body"));
        }
        if b.is_null() {
            None
        } else if let Some(s) = b.as_str() {
            if s.len() > 64 * 1024 {
                return Err(RpcError::new("E_QUOTA", "请求体超过 64 KiB 上限"));
            }
            Some(s.as_bytes().to_vec())
        } else {
            return Err(RpcError::new("E_SCHEMA", "body 必须为字符串"));
        }
    } else {
        None
    };
    Ok(FetchSpec {
        url: parsed.into(),
        method,
        headers,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_prerelease() {
        assert!(has_newer_version("0.3.3", "v0.4.0"));
        assert!(has_newer_version("0.4.0", "0.4.1"));
        assert!(!has_newer_version("0.4.0", "v0.4.0"));
        assert!(!has_newer_version("0.4.0", "v0.3.3"));
        assert!(!has_newer_version("0.4.0", "bad"));
    }

    #[test]
    fn public_ip_filter_rejects_loopback_private_and_link_local() {
        for bad in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.5.4",
            "192.168.1.1",
            "169.254.10.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public_ip(bad.parse().unwrap()), "{bad}");
        }
        for good in ["140.82.114.6", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public_ip(good.parse().unwrap()), "{good}");
        }
    }

    #[test]
    fn plugin_fetch_enforces_exact_allowed_host_and_safe_headers() {
        let allowed = vec!["api.github.com".to_string()];
        assert!(validate_plugin_fetch(
            &allowed,
            &json!({"url":"https://api.github.com/repos/MaxFantastic/LightWindow"})
        )
        .is_ok());
        assert_eq!(
            validate_plugin_fetch(&allowed, &json!({"url":"https://evil.com/data"}))
                .err()
                .unwrap()
                .code,
            "E_PERMISSION_DENIED"
        );
        assert_eq!(
            validate_plugin_fetch(&allowed, &json!({"url":"http://api.github.com/repos"}))
                .err()
                .unwrap()
                .code,
            "E_SCHEMA"
        );
        assert_eq!(
            validate_plugin_fetch(
                &allowed,
                &json!({"url":"https://api.github.com/repos","headers":{"Host":"evil.com"}})
            )
            .err()
            .unwrap()
            .code,
            "E_PERMISSION_DENIED"
        );
    }
}
